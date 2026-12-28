use crate::clock::{Stamp, is_device_name};
use crate::error::{Error, Result};
use crate::event::{Action, Author, Change, Event, Fields};
use crate::matrix::Quarter;
use crate::occurrence::{Spelled, series_and_day, spelled_out};
use crate::schema;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const CLOCK_TOLERANCE_MILLIS: i64 = 10 * 60 * 1000;

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub reference: String,
    pub fields: Fields,
    pub created: Stamp,
    pub changed: Stamp,
    pub moves: u32,
    pub finished: Option<Finished>,
    dropped: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Finished {
    pub at: Stamp,
    pub was_planned: Option<String>,
    pub was_new: bool,
}

fn is_done(fields: &Fields) -> bool {
    fields.get("state").and_then(Value::as_str) == Some("done")
}

fn planned_until(fields: &Fields) -> Option<String> {
    ["last_day", "day", "month"].iter().find_map(|name| fields.get(*name)?.as_str()).map(str::to_owned)
}

impl Record {
    pub fn read<T: DeserializeOwned>(&self) -> Option<T> {
        T::deserialize(&self.fields).ok()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub place: String,
    pub problem: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reverted {
    pub kind: String,
    pub text: String,
    pub count: usize,
}

#[derive(Default)]
struct LogFile {
    length: u64,
    modified: Option<SystemTime>,
    events: Vec<Event>,
    issues: Vec<Issue>,
}

type Records = BTreeMap<String, BTreeMap<String, Record>>;

pub struct Store {
    root: PathBuf,
    device: String,
    clock: fn() -> Timestamp,
    files: BTreeMap<PathBuf, LogFile>,
    events: BTreeMap<Stamp, Event>,
    undone: BTreeSet<Stamp>,
    records: Records,
    issues: Vec<Issue>,
}

impl Store {
    pub fn open(root: impl Into<PathBuf>, device: &str) -> Result<Self> {
        if !is_device_name(device) {
            return Err(Error::DeviceName(device.to_owned()));
        }
        let mut store = Self {
            root: root.into(),
            device: device.to_owned(),
            clock: Timestamp::now,
            files: BTreeMap::new(),
            events: BTreeMap::new(),
            undone: BTreeSet::new(),
            records: Records::new(),
            issues: Vec::new(),
        };
        store.refresh()?;
        Ok(store)
    }

    pub fn with_clock(self, clock: fn() -> Timestamp) -> Self {
        Self { clock, ..self }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn device(&self) -> &str {
        &self.device
    }

    pub fn issues(&self) -> &[Issue] {
        &self.issues
    }

    pub fn event_count(&self) -> usize {
        self.events.len()
    }

    pub fn saved_by_day(&self) -> BTreeMap<Date, usize> {
        let zone = TimeZone::system();
        let kept =
            self.events.values().filter(|event| !event.is_undo() && !self.undone.contains(event.undo_key()));
        let batches: BTreeSet<&Stamp> = kept.map(Event::undo_key).collect();
        let mut days = BTreeMap::new();
        for stamp in batches {
            if let Ok(at) = Timestamp::from_millisecond(stamp.millis) {
                *days.entry(at.to_zoned(zone.clone()).date()).or_default() += 1;
            }
        }
        days
    }

    pub fn records(&self, kind: &str) -> impl Iterator<Item = &Record> {
        self.records.get(kind).into_iter().flat_map(BTreeMap::values).filter(|record| !record.dropped)
    }

    pub fn record(&self, kind: &str, reference: &str) -> Option<&Record> {
        self.records.get(kind)?.get(reference).filter(|record| !record.dropped)
    }

    pub fn refresh(&mut self) -> Result<bool> {
        let mut found = BTreeSet::new();
        let mut changed = false;
        for path in self.log_paths()? {
            let metadata = match fs::metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == ErrorKind::NotFound => continue,
                Err(error) => return Err(Error::io(&path)(error)),
            };
            let modified = metadata.modified().ok();
            let known = self.files.get(&path);
            if known.is_none_or(|file| file.length != metadata.len() || file.modified != modified) {
                let file = self.read_log(&path, modified)?;
                self.files.insert(path.clone(), file);
                changed = true;
            }
            found.insert(path);
        }
        let before = self.files.len();
        self.files.retain(|path, _| found.contains(path));
        changed |= self.files.len() != before;
        if changed {
            self.rebuild();
        }
        Ok(changed)
    }

    pub fn commit(&mut self, author: Author, changes: Vec<Change>) -> Result<Vec<String>> {
        if changes.is_empty() {
            return Ok(Vec::new());
        }
        let _lock = self.lock()?;
        self.refresh()?;
        let (events, references) = self.draft(author, changes)?;
        self.append(&events)?;
        self.refresh()?;
        Ok(references)
    }

    pub fn validate(&self, changes: &[Change]) -> Result<()> {
        self.draft(Author::default(), changes.to_vec()).map(|_| ())
    }

    pub fn next_undo(&self) -> Option<(Author, BTreeSet<&str>)> {
        let last = self.last_change()?;
        let together = self.own_events().filter(|event| event.undo_key() == last.undo_key());
        let kinds = together.filter_map(|event| match &event.action {
            Action::Set { kind, .. } | Action::Drop { kind, .. } => Some(kind.as_str()),
            Action::Undo { .. } => None,
        });
        Some((last.by, kinds.collect()))
    }

    fn last_change(&self) -> Option<&Event> {
        self.own_events().rev().find(|event| !event.is_undo() && !self.undone.contains(event.undo_key()))
    }

    fn draft(&self, author: Author, changes: Vec<Change>) -> Result<(Vec<Event>, Vec<String>)> {
        let changes = spelled_out(self, changes)?;
        let mut latest = self.events.keys().next_back().cloned();
        let now = (self.clock)().as_millisecond();
        let mut stamps = Vec::with_capacity(changes.len());
        for _ in &changes {
            let stamp = Stamp::next(now, latest.as_ref(), &self.device);
            latest = Some(stamp.clone());
            stamps.push(stamp);
        }
        let batch = (changes.len() > 1).then(|| stamps[0].clone());
        let mut pending: BTreeMap<(String, String), Option<Fields>> = BTreeMap::new();
        let mut problems = Vec::new();
        let mut references = Vec::new();
        let mut events = Vec::new();
        for (Spelled { change, is_asked }, id) in changes.into_iter().zip(stamps) {
            let action = match change {
                Change::Set { kind, reference, fields } => {
                    let reference = reference
                        .or_else(|| schema::fixed_reference(&kind, &fields))
                        .unwrap_or_else(|| id.short_code());
                    let key = (kind.clone(), reference.clone());
                    let mut merged = match pending.get(&key) {
                        Some(fields) => fields.clone().unwrap_or_default(),
                        None => self
                            .record(&kind, &reference)
                            .map(|record| record.fields.clone())
                            .unwrap_or_default(),
                    };
                    merge(&mut merged, &fields);
                    problems.extend(schema::problems(&kind, &merged));
                    problems.extend(schema::unclear_parts(&kind, &merged));
                    if schema::fixed_reference(&kind, &merged).is_some_and(|fixed| fixed != reference) {
                        problems
                            .push(format!("{kind} \"{reference}\" cannot take the values of another {kind}"));
                    }
                    pending.insert(key, Some(merged));
                    references.extend(is_asked.then(|| reference.clone()));
                    Action::Set { kind, reference, fields }
                }
                Change::Drop { kind, reference } => {
                    let key = (kind.clone(), reference.clone());
                    let exists = match pending.get(&key) {
                        Some(fields) => fields.is_some(),
                        None => self.record(&kind, &reference).is_some(),
                    };
                    if !exists {
                        problems.push(format!("there is no {kind} \"{reference}\""));
                    }
                    pending.insert(key, None);
                    references.push(reference.clone());
                    Action::Drop { kind, reference }
                }
            };
            events.push(Event { id, by: author, batch: batch.clone(), action });
        }
        problems.extend(self.dangling_references(&pending));
        problems.extend(self.nesting_problems(&pending));
        if !problems.is_empty() {
            return Err(Error::Invalid(problems));
        }
        Ok((events, references))
    }

    pub fn undo(&mut self, author: Author) -> Result<Option<Reverted>> {
        self.revert(author, |store| {
            store.last_change().map(|event| (event.undo_key().clone(), event.undo_key().clone()))
        })
    }

    pub fn redo(&mut self, author: Author) -> Result<Option<Reverted>> {
        self.revert(author, Self::last_undo)
    }

    pub fn can_undo(&self) -> bool {
        self.last_change().is_some()
    }

    pub fn can_redo(&self) -> bool {
        self.last_undo().is_some()
    }

    fn last_undo(&self) -> Option<(Stamp, Stamp)> {
        let undone = self.own_events().rev().take_while(|event| event.is_undo());
        undone.filter(|event| !self.undone.contains(&event.id)).find_map(|event| match &event.action {
            Action::Undo { target } if !self.events.get(target).is_some_and(Event::is_undo) => {
                Some((event.id.clone(), target.clone()))
            }
            _ => None,
        })
    }

    fn revert(
        &mut self,
        author: Author,
        choose: impl FnOnce(&Self) -> Option<(Stamp, Stamp)>,
    ) -> Result<Option<Reverted>> {
        let _lock = self.lock()?;
        self.refresh()?;
        let Some((target, subject)) = choose(self) else {
            return Ok(None);
        };
        let reverted = self.describe(&subject);
        let latest = self.events.keys().next_back();
        let id = Stamp::next((self.clock)().as_millisecond(), latest, &self.device);
        self.append(&[Event { id, by: author, batch: None, action: Action::Undo { target } }])?;
        self.refresh()?;
        Ok(Some(reverted))
    }

    fn describe(&self, subject: &Stamp) -> Reverted {
        let changed: Vec<(&str, &str)> = self
            .events
            .range(subject.clone()..)
            .filter(|(_, event)| event.undo_key() == subject)
            .filter_map(|(_, event)| match &event.action {
                Action::Set { kind, reference, .. } | Action::Drop { kind, reference } => {
                    Some((kind.as_str(), reference.as_str()))
                }
                Action::Undo { .. } => None,
            })
            .collect();
        let is_subtask = |(kind, reference): &&(&str, &str)| {
            let record = self.records.get(*kind).and_then(|records| records.get(*reference));
            record.is_some_and(|record| record.fields.contains_key("parent"))
        };
        let (kind, reference) = changed
            .iter()
            .find(|change| !is_subtask(change))
            .or(changed.first())
            .copied()
            .unwrap_or(("change", ""));
        let title = |kind: &str, reference: &str| {
            let fields = &self.once_known(kind, reference)?.fields;
            let text = ["text", "title", "name"].iter().find_map(|name| fields.get(*name)?.as_str())?;
            Some(text.to_owned())
        };
        let about_focus = || {
            let text = |name: &str| self.once_known("focus", reference)?.fields.get(name)?.as_str();
            let entry = || title("entry", text("entry")?);
            let habit = || title("habit", text("habit")?);
            entry().or_else(habit).or_else(|| text("note").map(str::to_owned))
        };
        let about_habit = || {
            let written = self.events.range(subject.clone()..).find_map(|(_, event)| match &event.action {
                Action::Set { reference: known, fields, .. } if known == reference => fields.get("habit"),
                _ => None,
            });
            let known = || self.once_known(kind, reference)?.fields.get("habit");
            title("habit", known().or(written)?.as_str()?)
        };
        let text = match kind {
            "focus" => about_focus().unwrap_or_else(|| "no task".to_owned()),
            "check" | "portion" => about_habit().unwrap_or_else(|| "a habit".to_owned()),
            "matrix" => {
                let usual = || Quarter::named(reference).map(|quarter| quarter.usual_title().to_owned());
                title(kind, reference).or_else(usual).unwrap_or_else(|| reference.to_owned())
            }
            _ => title(kind, reference).unwrap_or_else(|| reference.to_owned()),
        };
        Reverted { kind: kind.to_owned(), text, count: changed.len() }
    }

    fn own_events(&self) -> impl DoubleEndedIterator<Item = &Event> {
        self.events.values().filter(|event| event.id.device == self.device)
    }

    pub fn once_known(&self, kind: &str, reference: &str) -> Option<&Record> {
        let records = self.records.get(kind)?;
        records.get(reference).or_else(|| {
            let (series, _) = series_and_day(reference).filter(|_| kind == "entry")?;
            records.get(series).filter(|record| record.fields.contains_key("repeat"))
        })
    }

    fn dangling_references(&self, pending: &BTreeMap<(String, String), Option<Fields>>) -> Vec<String> {
        let mut problems = Vec::new();
        for ((kind_name, _), fields) in pending {
            let (Some(kind), Some(fields)) = (schema::kind(kind_name), fields) else { continue };
            for field in kind.fields {
                let schema::FieldType::RefTo(target) = field.field_type else { continue };
                let Some(reference) = fields.get(field.name).and_then(Value::as_str) else { continue };
                let exists = match pending.get(&(target.to_owned(), reference.to_owned())) {
                    Some(fields) => fields.is_some(),
                    None if kind_name == "focus" => self.once_known(target, reference).is_some(),
                    None => self.record(target, reference).is_some(),
                };
                if !exists {
                    problems
                        .push(format!("{kind_name}.{}: there is no {target} \"{reference}\"", field.name));
                }
            }
        }
        problems
    }

    fn nesting_problems(&self, pending: &BTreeMap<(String, String), Option<Fields>>) -> Vec<String> {
        let parent_in = |fields: &Fields| fields.get("parent").and_then(Value::as_str).map(str::to_owned);
        let parent_of = |reference: &str| match pending.get(&("entry".to_owned(), reference.to_owned())) {
            Some(fields) => fields.as_ref().and_then(parent_in),
            None => self.record("entry", reference).and_then(|record| parent_in(&record.fields)),
        };
        let mut problems = Vec::new();
        for ((kind, reference), fields) in pending {
            let Some(parent) = fields.as_ref().filter(|_| kind == "entry").and_then(parent_in) else {
                continue;
            };
            let has_subtasks = || {
                let known = self.records("entry").map(|record| record.reference.as_str());
                let added =
                    pending.keys().filter(|(kind, _)| kind == "entry").map(|(_, added)| added.as_str());
                known.chain(added).any(|other| parent_of(other).as_deref() == Some(reference))
            };
            if parent == *reference || parent_of(&parent).is_some() || has_subtasks() {
                problems.push(format!("entry.parent: \"{reference}\" cannot go inside another subtask"));
            }
        }
        problems
    }

    fn rebuild(&mut self) {
        self.events.clear();
        self.issues.clear();
        let horizon = (self.clock)().as_millisecond() + CLOCK_TOLERANCE_MILLIS;
        let mut fast_clocks = BTreeSet::new();
        for (path, file) in &self.files {
            self.issues.extend(file.issues.iter().cloned());
            for event in &file.events {
                if event.id.millis > horizon && fast_clocks.insert(event.id.device.clone()) {
                    self.issues.push(Issue {
                        place: self.relative(path),
                        problem: format!(
                            "the clock of \"{}\" was ahead when it wrote {}",
                            event.id.device, event.id
                        ),
                    });
                }
                if self.events.get(&event.id).is_some_and(|known| known != event) {
                    self.issues.push(Issue {
                        place: self.relative(path),
                        problem: format!("two different events share the id {}", event.id),
                    });
                    continue;
                }
                self.events.insert(event.id.clone(), event.clone());
            }
        }
        self.undone = undone_targets(&self.events);
        self.records = fold(&self.events, &self.undone);
        for (kind, records) in &mut self.records {
            records.retain(|reference, record| {
                let problems = schema::problems(kind, &record.fields);
                let valid = problems.is_empty();
                if !valid && !record.dropped {
                    self.issues
                        .push(Issue { place: format!("{kind} {reference}"), problem: problems.join("; ") });
                }
                valid
            });
        }
    }

    fn log_paths(&self) -> Result<Vec<PathBuf>> {
        let mut paths = Vec::new();
        for folder in list(&self.root.join("events"))? {
            if folder.is_dir() {
                paths.extend(list(&folder)?.into_iter().filter(|path| {
                    path.extension().is_some_and(|extension| extension == "jsonl")
                        && !path.file_name().is_some_and(|name| name.to_string_lossy().starts_with('.'))
                }));
            }
        }
        paths.sort();
        Ok(paths)
    }

    fn read_log(&self, path: &Path, modified: Option<SystemTime>) -> Result<LogFile> {
        let bytes = fs::read(path).map_err(Error::io(path))?;
        let text = String::from_utf8_lossy(&bytes);
        let folder = path.parent().and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned());
        let mut file = LogFile { length: bytes.len() as u64, modified, ..LogFile::default() };
        for (index, line) in text.lines().enumerate() {
            if line.trim().is_empty() {
                continue;
            }
            let problem = match serde_json::from_str::<Event>(line) {
                Ok(event) if folder.as_deref() == Some(event.id.device.as_str()) => {
                    file.events.push(event);
                    continue;
                }
                Ok(event) => {
                    format!("an event of \"{}\" is in the folder of another device", event.id.device)
                }
                Err(error) => format!("this line is not a valid event: {error}"),
            };
            file.issues.push(Issue { place: format!("{}:{}", self.relative(path), index + 1), problem });
        }
        Ok(file)
    }

    fn relative(&self, path: &Path) -> String {
        path.strip_prefix(&self.root).unwrap_or(path).display().to_string()
    }

    fn device_folder(&self) -> PathBuf {
        self.root.join("events").join(&self.device)
    }

    fn lock(&self) -> Result<File> {
        let folder = self.device_folder();
        fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
        let path = folder.join(".lock");
        let file = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(Error::io(&path))?;
        file.lock().map_err(Error::io(&path))?;
        Ok(file)
    }

    fn append(&self, events: &[Event]) -> Result<()> {
        let Some(first) = events.first() else { return Ok(()) };
        let month = Timestamp::from_millisecond(first.id.millis)
            .map(|time| time.to_zoned(TimeZone::UTC).strftime("%Y-%m").to_string())
            .map_err(|error| Error::invalid(error.to_string()))?;
        let path = self.device_folder().join(format!("{month}.jsonl"));
        let mut file =
            OpenOptions::new().create(true).read(true).append(true).open(&path).map_err(Error::io(&path))?;
        let mut lines = String::new();
        if ends_mid_line(&mut file).map_err(Error::io(&path))? {
            lines.push('\n');
        }
        for event in events {
            lines.push_str(&serde_json::to_string(event).map_err(Error::Encode)?);
            lines.push('\n');
        }
        file.write_all(lines.as_bytes()).and_then(|()| file.sync_data()).map_err(Error::io(&path))
    }
}

fn list(folder: &Path) -> Result<Vec<PathBuf>> {
    match fs::read_dir(folder) {
        Ok(entries) => {
            entries.map(|entry| entry.map(|entry| entry.path()).map_err(Error::io(folder))).collect()
        }
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(Error::io(folder)(error)),
    }
}

fn ends_mid_line(file: &mut File) -> std::io::Result<bool> {
    if file.seek(SeekFrom::End(0))? == 0 {
        return Ok(false);
    }
    file.seek(SeekFrom::End(-1))?;
    let mut last = [0];
    file.read_exact(&mut last)?;
    Ok(last != *b"\n")
}

fn merge(fields: &mut Fields, changes: &Fields) {
    for (name, value) in changes {
        if value.is_null() {
            fields.remove(name);
        } else {
            fields.insert(name.clone(), value.clone());
        }
    }
}

fn undone_targets(events: &BTreeMap<Stamp, Event>) -> BTreeSet<Stamp> {
    let mut undone = BTreeSet::new();
    for event in events.values().rev() {
        if let Action::Undo { target } = &event.action
            && *target < event.id
            && !undone.contains(&event.id)
        {
            undone.insert(target.clone());
        }
    }
    undone
}

fn fold(events: &BTreeMap<Stamp, Event>, undone: &BTreeSet<Stamp>) -> Records {
    let mut records = Records::new();
    for event in events.values().filter(|event| !undone.contains(event.undo_key())) {
        match &event.action {
            Action::Set { kind, reference, fields } => {
                let record =
                    records.entry(kind.clone()).or_default().entry(reference.clone()).or_insert_with(|| {
                        Record {
                            reference: reference.clone(),
                            fields: Fields::new(),
                            created: event.id.clone(),
                            changed: event.id.clone(),
                            moves: 0,
                            finished: None,
                            dropped: false,
                        }
                    });
                let day_before = record.fields.get("day").cloned();
                let is_new = record.fields.is_empty();
                let has_state = kind == "entry" && fields.contains_key("state");
                let was_done = has_state && is_done(&record.fields);
                let was_planned = if has_state { planned_until(&record.fields) } else { None };
                merge(&mut record.fields, fields);
                if has_state && !is_done(&record.fields) {
                    record.finished = None;
                } else if has_state && !(was_done && record.finished.is_some()) {
                    let was_planned = if is_new { planned_until(&record.fields) } else { was_planned };
                    record.finished = Some(Finished { at: event.id.clone(), was_planned, was_new: is_new });
                }
                if day_before.is_some() && day_before.as_ref() != record.fields.get("day") {
                    record.moves = if record.fields.contains_key("repeat") { 0 } else { record.moves + 1 };
                }
                record.changed = event.id.clone();
                record.dropped = false;
            }
            Action::Drop { kind, reference } => {
                if let Some(record) = records.get_mut(kind).and_then(|records| records.get_mut(reference)) {
                    record.dropped = true;
                    record.changed = event.id.clone();
                }
            }
            Action::Undo { .. } => {}
        }
    }
    records
}
