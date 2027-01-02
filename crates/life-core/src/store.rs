mod going_back;
mod one_request;

pub use going_back::Differences;
pub use one_request::{Staying, TakenBack, WhyItStays};

use crate::big_goal::{BIG_GOAL, unclear_accounts, unclear_size};
use crate::clock::{Stamp, is_device_name};
use crate::error::{Error, Result};
use crate::event::{Action, Author, Change, Event, Fields, Origin};
use crate::link::{LINK, MOST_LINKS, TOO_MANY, host_of};
use crate::location::locked;
use crate::matrix::Quarter;
use crate::occurrence::{Spelled, series_and_day, spelled_out};
use crate::project::PROJECT;
use crate::schema;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const CLOCK_TOLERANCE_MILLIS: i64 = 10 * 60 * 1000;
const HALF_A_DAY_MILLIS: i64 = 12 * 60 * 60 * 1000;
const CONFIRMED: &str = ".confirmed";
const GONE: [&str; 3] = ["dropped", "stopped", "closed"];
const TITLES: [&str; 3] = ["text", "title", "name"];
const ACTIONS: &[&str] = &["set", "drop", "undo"];

#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub reference: String,
    pub fields: Fields,
    pub created: Stamp,
    pub changed: Stamp,
    pub moves: u32,
    pub finished: Option<Finished>,
    pub state_changed: Option<Stamp>,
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetAside {
    pub lines: usize,
    pub place: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reverted {
    pub kind: String,
    pub reference: String,
    pub text: String,
    pub count: usize,
    pub was_gone: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Unsent {
    pub change: Reverted,
    pub is_undo: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BroughtBack {
    pub changes: usize,
    pub days_ahead: i64,
}

impl BroughtBack {
    pub fn told(&self, whose: &str) -> String {
        let ahead = match self.days_ahead {
            ..2 => "more than a day".to_owned(),
            days @ 2..60 => format!("{days} days"),
            days @ 60..330 => format!("about {} months", (days + 15) / 30),
            330..548 => "about a year".to_owned(),
            days => format!("about {} years", (days + 182) / 365),
        };
        let changes = match self.changes {
            1 => "1 change from then now counts".to_owned(),
            count => format!("{count} changes from then now count"),
        };
        format!("The clock of this {whose} was {ahead} ahead. {changes} as made today.")
    }
}

#[derive(Default)]
struct LogFile {
    length: u64,
    modified: Option<SystemTime>,
    events: Vec<Event>,
    issues: Vec<Issue>,
    damaged: usize,
    from_newer: Vec<LineOfANewerLife>,
}

type Records = BTreeMap<String, BTreeMap<String, Record>>;

pub struct Store {
    root: PathBuf,
    device: String,
    clock: fn() -> Timestamp,
    files: BTreeMap<PathBuf, LogFile>,
    events: BTreeMap<Stamp, Event>,
    undone: BTreeSet<Stamp>,
    kept_from_undo: Option<Stamp>,
    records: Records,
    records_of_a_newer_life: usize,
    clocks_ahead: BTreeSet<String>,
    issues: Vec<Issue>,
}

const DEVICE_OF_THE_WATCH: &str = "-watch";
const LONGEST_DEVICE_BEFORE_THE_WATCH: usize = 34;

pub fn device_of_the_watch(device: &str) -> String {
    let device: String = device.chars().take(LONGEST_DEVICE_BEFORE_THE_WATCH).collect();
    format!("{device}{DEVICE_OF_THE_WATCH}")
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
            kept_from_undo: None,
            records: Records::new(),
            records_of_a_newer_life: 0,
            clocks_ahead: BTreeSet::new(),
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
        let kept = kept.filter(|event| !event.id.device.ends_with(DEVICE_OF_THE_WATCH));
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

    pub fn names_ever_used(&self, kind: &str) -> impl Iterator<Item = &str> {
        self.records.get(kind).into_iter().flat_map(BTreeMap::keys).map(String::as_str)
    }

    pub fn record(&self, kind: &str, reference: &str) -> Option<&Record> {
        self.records.get(kind)?.get(reference).filter(|record| !record.dropped)
    }

    pub fn damaged_lines(&self) -> usize {
        self.files.values().map(|file| file.damaged).sum()
    }

    pub fn lines_of_a_newer_life(&self) -> usize {
        self.lines_not_understood().count() + self.records_of_a_newer_life
    }

    fn lines_not_understood(&self) -> impl Iterator<Item = &LineOfANewerLife> {
        self.files.values().flat_map(|file| &file.from_newer)
    }

    pub fn devices_with_a_clock_ahead(&self) -> &BTreeSet<String> {
        &self.clocks_ahead
    }

    fn check_it_is_still_there(&self) -> Result<()> {
        let is_gone = !self.files.is_empty() && !self.root.join("events").is_dir();
        if is_gone { Err(Error::Gone(self.root.clone())) } else { Ok(()) }
    }

    pub fn refresh(&mut self) -> Result<bool> {
        self.check_it_is_still_there()?;
        let mut found = BTreeSet::new();
        let mut changed = false;
        for path in log_paths(&self.root)? {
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
        self.commit_from(author, None, |_| Ok(changes))
    }

    pub fn commit_from(
        &mut self,
        author: Author,
        origin: Option<Origin>,
        choose: impl FnOnce(&Self) -> Result<Vec<Change>>,
    ) -> Result<Vec<String>> {
        let _lock = self.lock()?;
        self.refresh()?;
        let changes = choose(self)?;
        let (mut events, references) = self.draft(author, changes)?;
        events.iter_mut().for_each(|event| event.origin.clone_from(&origin));
        self.append(&events)?;
        self.refresh()?;
        Ok(references)
    }

    pub fn set_damaged_lines_aside(&mut self) -> Result<Vec<SetAside>> {
        let mut all = Vec::new();
        for path in log_paths(&self.root)? {
            let Some(folder) = path.parent() else { continue };
            let _lock = locked(&folder.join(".lock"))?;
            let device = device_of(&path);
            let is_damaged = |line: &[u8]| matches!(LogLine::read(line, &device), LogLine::Damaged(_));
            if let Some((aside, lines)) = set_aside(&path, "damaged", is_damaged)? {
                all.push(SetAside { lines, place: self.relative(&aside) });
            }
        }
        self.refresh()?;
        Ok(all)
    }

    pub fn put_right_after_a_wrong_clock(&mut self) -> Result<Option<BroughtBack>> {
        let now = (self.clock)().as_millisecond();
        let is_newest_ahead = self.events.keys().next_back().is_some_and(|id| id.is_too_far_ahead(now));
        if !is_newest_ahead {
            return Ok(None);
        }
        let own = self.devices_of_this_clock();
        let is_an_earlier_line_known = self.events.keys().next().is_some_and(|id| !id.is_too_far_ahead(now));
        let is_another_ahead = self
            .events
            .keys()
            .rev()
            .take_while(|id| id.is_too_far_ahead(now))
            .any(|id| !own.contains(&id.device));
        match is_an_earlier_line_known && !is_another_ahead {
            true => self.bring_own_lines_back_in_time(),
            false => Ok(None),
        }
    }

    pub fn bring_own_lines_back_in_time(&mut self) -> Result<Option<BroughtBack>> {
        let now = (self.clock)().as_millisecond();
        if confirmed(&self.root, &self.device)?.is_some_and(|known| known.is_too_far_ahead(now)) {
            return Ok(None);
        }
        let mut all: Option<BroughtBack> = None;
        for device in self.devices_of_this_clock() {
            let Some(back) = self.bring_lines_back(&device, now)? else { continue };
            all = Some(match all {
                Some(known) => BroughtBack {
                    changes: known.changes + back.changes,
                    days_ahead: known.days_ahead.max(back.days_ahead),
                },
                None => back,
            });
        }
        Ok(all)
    }

    pub fn devices_of_this_clock(&self) -> [String; 2] {
        [self.device.clone(), device_of_the_watch(&self.device)]
    }

    fn bring_lines_back(&mut self, device: &str, now: i64) -> Result<Option<BroughtBack>> {
        let folder = self.root.join("events").join(device);
        if !folder.is_dir() {
            return Ok(None);
        }
        let _lock = locked(&folder.join(".lock"))?;
        self.refresh()?;
        let stamp_ahead =
            |line: &[u8]| LogLine::read(line, device).stamp().filter(|id| id.is_too_far_ahead(now));
        let own = log_paths(&self.root)?.into_iter().filter(|path| device_of(path) == device);
        let own: Vec<PathBuf> = own.collect();
        let mut ahead = BTreeMap::new();
        for path in &own {
            let bytes = fs::read(path).map_err(Error::io(path))?;
            for line in lines_of(&bytes) {
                if let (Some(id), Ok(said)) = (stamp_ahead(line), serde_json::from_slice::<Value>(line)) {
                    ahead.insert(id, said);
                }
            }
        }
        let Some(last) = ahead.keys().next_back() else { return Ok(None) };
        let days_ahead = (last.millis - now + HALF_A_DAY_MILLIS) / (2 * HALF_A_DAY_MILLIS);
        let changes: BTreeSet<&str> =
            ahead.values().filter_map(|said| said.get("batch").or(said.get("id"))?.as_str()).collect();
        let back = BroughtBack { changes: changes.len(), days_ahead };
        let latest = self.events.keys().rfind(|id| !id.is_too_far_ahead(now)).cloned();
        if let Some((month, lines)) = stamped_again(ahead, now, latest, device)? {
            append_lines(&folder.join(format!("{month}.jsonl")), lines.as_bytes())?;
        }
        for path in &own {
            set_aside(path, "ahead", |line| stamp_ahead(line).is_some())?;
        }
        self.refresh()?;
        Ok(Some(back))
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

    pub fn next_undo_origin(&self) -> Option<&Origin> {
        self.last_change()?.origin.as_ref()
    }

    pub fn requests_answered(&self) -> BTreeSet<&str> {
        self.events.values().filter_map(|event| event.origin.as_ref()?.request.as_deref()).collect()
    }

    pub fn answers_to(&self, request: &str) -> Vec<&Event> {
        let is_it = |event: &&Event| {
            event.origin.as_ref().and_then(|origin| origin.request.as_deref()) == Some(request)
        };
        self.events.values().filter(is_it).collect()
    }

    pub fn is_undone(&self, event: &Event) -> bool {
        self.undone.contains(event.undo_key())
    }

    pub fn keep_everything_so_far(&mut self) {
        self.kept_from_undo = self.events.keys().next_back().cloned();
    }

    fn last_change(&self) -> Option<&Event> {
        let is_kept = |event: &Event| self.kept_from_undo.as_ref().is_some_and(|kept| event.id <= *kept);
        let mut events = self.own_events().rev().take_while(|event| !is_kept(event));
        events.find(|event| !event.is_undo() && !self.undone.contains(event.undo_key()))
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
                    let mut checked = merged.clone();
                    checked.retain(|name, _| fields.contains_key(name) || schema::has_field(&kind, name));
                    let mut found = schema::problems(&kind, &checked);
                    if let (Some(last), Some(hint)) =
                        (found.last_mut(), schema::meant_as_a_stage(&kind, &reference, &fields))
                    {
                        *last = format!("{last}: {hint}");
                    }
                    problems.extend(found);
                    problems.extend(schema::unclear_parts(&kind, &checked));
                    problems.extend(schema::unknown_words(&kind, &fields));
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
                    references.extend(is_asked.then(|| reference.clone()));
                    Action::Drop { kind, reference }
                }
            };
            events.push(Event { id, by: author, batch: batch.clone(), origin: None, action });
        }
        problems.extend(self.dangling_references(&pending));
        problems.extend(self.nesting_problems(&pending));
        problems.extend(self.too_many_links(&pending));
        if !problems.is_empty() {
            return Err(Error::Invalid(problems));
        }
        Ok((events, references))
    }

    pub fn undo(&mut self, author: Author) -> Result<Option<Reverted>> {
        self.undo_if(author, |_| Ok(()))
    }

    pub fn undo_if(
        &mut self,
        author: Author,
        may: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<Option<Reverted>> {
        self.undo_from(author, None, may)
    }

    pub fn undo_from(
        &mut self,
        author: Author,
        origin: Option<Origin>,
        may: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<Option<Reverted>> {
        self.revert(author, origin, |store| {
            may(store)?;
            Ok(store.last_change().map(|event| (event.undo_key().clone(), event.undo_key().clone())))
        })
    }

    pub fn changes_after(&self, known: Option<&Stamp>) -> Vec<Unsent> {
        let is_new = |id: &Stamp| known.is_none_or(|known| id > known);
        let mut told = BTreeSet::new();
        let mut unsent = Vec::new();
        for event in
            self.own_events().filter(|event| is_new(&event.id) && !self.undone.contains(event.undo_key()))
        {
            let subject = self.first_changed_by(event);
            let is_known_to_nobody_else = subject.device == self.device && is_new(subject);
            if event.is_undo() && is_known_to_nobody_else {
                continue;
            }
            if told.insert(subject) {
                let is_undo = self.undone.contains(subject);
                unsent.push(Unsent { change: self.describe(subject), is_undo });
            }
        }
        unsent
    }

    fn first_changed_by<'a>(&'a self, event: &'a Event) -> &'a Stamp {
        let mut event = event;
        while let Action::Undo { target } = &event.action {
            match self.events.get(target).filter(|earlier| earlier.id < event.id) {
                Some(earlier) => event = earlier,
                None => return target,
            }
        }
        event.undo_key()
    }

    pub fn undo_word(&self) -> Option<String> {
        self.last_change().map(|event| event.undo_key().short_code())
    }

    pub fn redo(&mut self, author: Author) -> Result<Option<Reverted>> {
        self.redo_if(author, |_| Ok(()))
    }

    pub fn redo_if(
        &mut self,
        author: Author,
        may: impl FnOnce(&Self) -> Result<()>,
    ) -> Result<Option<Reverted>> {
        self.revert(author, None, |store| {
            may(store)?;
            Ok(store.last_undo())
        })
    }

    pub fn redo_word(&self) -> Option<String> {
        self.last_undo().map(|(undo, _)| undo.short_code())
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
        origin: Option<Origin>,
        choose: impl FnOnce(&Self) -> Result<Option<(Stamp, Stamp)>>,
    ) -> Result<Option<Reverted>> {
        let _lock = self.lock()?;
        self.refresh()?;
        let Some((target, subject)) = choose(self)? else {
            return Ok(None);
        };
        let reverted = self.describe(&subject);
        let latest = self.events.keys().next_back();
        let id = Stamp::next((self.clock)().as_millisecond(), latest, &self.device);
        self.append(&[Event { id, by: author, batch: None, origin, action: Action::Undo { target } }])?;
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
        let written = |name: &str| {
            self.events.range(subject.clone()..).find_map(|(_, event)| match &event.action {
                Action::Set { reference: known, fields, .. } if known == reference => {
                    fields.get(name)?.as_str()
                }
                _ => None,
            })
        };
        let text = self.name_told(kind, reference, written);
        let state = self.record(kind, reference).map(|record| record.fields.get("state"));
        let is_set_aside = |state: &Value| GONE.iter().any(|gone| state == gone);
        let was_gone = state.is_none_or(|state| state.is_some_and(is_set_aside));
        Reverted {
            kind: kind.to_owned(),
            reference: reference.to_owned(),
            text,
            count: changed.len(),
            was_gone,
        }
    }

    fn name_told<'a>(
        &'a self,
        kind: &str,
        reference: &str,
        written: impl Fn(&str) -> Option<&'a str>,
    ) -> String {
        let known = |name: &str| self.once_known(kind, reference)?.fields.get(name)?.as_str();
        let title = |kind: &str, reference: &str| {
            let fields = &self.once_known(kind, reference)?.fields;
            TITLES.iter().find_map(|name| fields.get(*name)?.as_str()).map(str::to_owned)
        };
        match kind {
            "focus" => {
                let entry = || title("entry", known("entry")?);
                let habit = || title("habit", known("habit")?);
                let note = || known("note").map(str::to_owned);
                entry().or_else(habit).or_else(note).unwrap_or_else(|| "no task".to_owned())
            }
            "check" | "portion" => {
                let habit = known("habit").or_else(|| written("habit"));
                habit.and_then(|habit| title("habit", habit)).unwrap_or_else(|| "a habit".to_owned())
            }
            "matrix" => {
                let usual = || Quarter::named(reference).map(|quarter| quarter.usual_title().to_owned());
                title(kind, reference).or_else(usual).unwrap_or_else(|| reference.to_owned())
            }
            "project" => title("list", reference).unwrap_or_else(|| reference.to_owned()),
            "attachment" => {
                let path = || reference.split_once('/').map(|(_, path)| path);
                known("path").or_else(path).unwrap_or(reference).to_owned()
            }
            "tie" => {
                let tied = reference.split_once('/').and_then(|(kind, own)| title(kind, own));
                tied.unwrap_or_else(|| reference.to_owned())
            }
            "link" => {
                let host = || host_of(known("url")?);
                title(kind, reference).or_else(host).unwrap_or_else(|| reference.to_owned())
            }
            _ => {
                let written_title = || TITLES.iter().find_map(|name| written(name)).map(str::to_owned);
                title(kind, reference).or_else(written_title).unwrap_or_else(|| reference.to_owned())
            }
        }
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
                if exists {
                    continue;
                }
                problems.push(match kind_name.as_str() {
                    PROJECT => {
                        format!("there is no project \"{reference}\": {}", self.lists_to_choose_from())
                    }
                    _ => format!("{kind_name}.{}: there is no {target} \"{reference}\"", field.name),
                });
            }
        }
        problems.extend(self.unclear_big_goals(pending));
        problems
    }

    fn unclear_big_goals(&self, pending: &BTreeMap<(String, String), Option<Fields>>) -> Vec<String> {
        let is_an_account = |name: &str| match pending.get(&("account".to_owned(), name.to_owned())) {
            Some(fields) => fields.is_some(),
            None => self.record("account", name).is_some(),
        };
        let goals = pending.iter().filter(|((kind, _), _)| kind == BIG_GOAL);
        let mut problems = Vec::new();
        for ((_, reference), fields) in goals {
            let Some(fields) = fields else { continue };
            let had = self.record(BIG_GOAL, reference).and_then(|record| record.fields.get("accounts"));
            let is_changed = fields.get("accounts") != had;
            problems.extend(unclear_accounts(fields, is_an_account).filter(|_| is_changed));
            problems.extend(unclear_size(fields));
        }
        problems
    }

    fn lists_to_choose_from(&self) -> String {
        let is_active = |record: &&Record| record.fields.get("state").is_some_and(|state| state == "active");
        let names: Vec<&str> =
            self.records("list").filter(is_active).map(|record| record.reference.as_str()).collect();
        match names.as_slice() {
            [] => "there is no list yet, add project <name> makes one".to_owned(),
            _ => format!("use one of {}", names.join(", ")),
        }
    }

    fn too_many_links(&self, pending: &BTreeMap<(String, String), Option<Fields>>) -> Option<String> {
        let owner_of = |fields: &Fields| {
            let owner = |name: &str| Some((name.to_owned(), fields.get(name)?.as_str()?.to_owned()));
            owner("list").or_else(|| owner("big_goal"))
        };
        let of_links = || pending.iter().filter(|((kind, _), _)| kind == LINK);
        let is_pending = |record: &&Record| of_links().any(|((_, name), _)| *name == record.reference);
        let kept = self.records(LINK).filter(|record| !is_pending(record)).map(|record| &record.fields);
        let written = || of_links().filter_map(|(_, fields)| fields.as_ref());
        let is_new = |name: &str| self.record(LINK, name).is_none();
        let added =
            of_links().filter(|((_, name), _)| is_new(name)).filter_map(|(_, fields)| fields.as_ref());
        let touched: BTreeSet<_> = added.filter_map(owner_of).collect();
        let mut counts: BTreeMap<_, usize> = BTreeMap::new();
        for owner in kept.chain(written()).filter_map(owner_of).filter(|owner| touched.contains(owner)) {
            *counts.entry(owner).or_default() += 1;
        }
        counts.values().any(|count| *count > MOST_LINKS).then(|| TOO_MANY.to_owned())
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
        self.clocks_ahead.clear();
        for (path, file) in &self.files {
            self.issues.extend(file.issues.iter().cloned());
            for event in &file.events {
                if event.id.millis > horizon && self.clocks_ahead.insert(event.id.device.clone()) {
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
        self.undone = undone_targets(self.events.values().rev());
        self.records = fold(self.events.values().filter(|event| !self.undone.contains(event.undo_key())));
        self.records_of_a_newer_life = 0;
        for (kind, records) in &mut self.records {
            records.retain(|reference, record| {
                let newer = schema::newer_parts(kind, &record.fields);
                let is_kind_known = schema::kind(kind).is_some();
                let problems = match () {
                    () if !is_kind_known => Vec::new(),
                    () if newer.is_empty() => schema::problems(kind, &record.fields),
                    () => {
                        let mut known = record.fields.clone();
                        known.retain(|name, _| schema::has_field(kind, name));
                        schema::problems(kind, &known)
                    }
                };
                let problem = match () {
                    () if !problems.is_empty() => Some(problems.join("; ")),
                    () if !is_kind_known => Some(from_newer(kind)),
                    () if !newer.is_empty() => Some(from_newer(&newer.join(", "))),
                    () => None,
                };
                let is_valid = problems.is_empty();
                if let Some(problem) = problem.filter(|_| !record.dropped) {
                    self.records_of_a_newer_life += usize::from(is_valid);
                    self.issues.push(Issue { place: format!("{kind} {reference}"), problem });
                }
                is_valid
            });
        }
    }

    fn read_log(&self, path: &Path, modified: Option<SystemTime>) -> Result<LogFile> {
        let bytes = fs::read(path).map_err(Error::io(path))?;
        let device = device_of(path);
        let mut file = LogFile { length: bytes.len() as u64, modified, ..LogFile::default() };
        for (index, line) in lines_of(&bytes).enumerate() {
            let problem = match LogLine::read(line, &device) {
                LogLine::Empty => continue,
                LogLine::Holds(event) => {
                    file.events.push(*event);
                    continue;
                }
                LogLine::FromNewerLife(line, problem) => {
                    file.from_newer.push(line);
                    problem
                }
                LogLine::Damaged(problem) => {
                    file.damaged += 1;
                    problem
                }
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
        self.check_it_is_still_there()?;
        let folder = self.device_folder();
        fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
        locked(&folder.join(".lock"))
    }

    fn append(&self, events: &[Event]) -> Result<()> {
        let Some(first) = events.first() else { return Ok(()) };
        let month = first.id.month().map_err(|error| Error::invalid(error.to_string()))?;
        let path = self.device_folder().join(format!("{month}.jsonl"));
        let mut lines = String::new();
        for event in events {
            lines.push_str(&serde_json::to_string(event).map_err(Error::Encode)?);
            lines.push('\n');
        }
        append_lines(&path, lines.as_bytes()).map(|_| ())
    }
}

fn confirmed(root: &Path, device: &str) -> Result<Option<Stamp>> {
    let path = root.join("events").join(device).join(CONFIRMED);
    match fs::read_to_string(&path) {
        Ok(text) => Ok(text.trim().parse().ok()),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::io(&path)(error)),
    }
}

pub fn confirm(root: &Path, device: &str, has: &Stamp) -> Result<()> {
    if has.device != device || confirmed(root, device)?.is_some_and(|known| known >= *has) {
        return Ok(());
    }
    let folder = root.join("events").join(device);
    fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
    let _lock = locked(&folder.join(".lock"))?;
    let (path, fresh) = (folder.join(CONFIRMED), folder.join(".confirmed.new"));
    fs::write(&fresh, has.to_string()).and_then(|()| fs::rename(&fresh, &path)).map_err(Error::io(&path))
}

pub(crate) fn append_lines(path: &Path, lines: &[u8]) -> Result<u64> {
    let mut file =
        OpenOptions::new().create(true).read(true).append(true).open(path).map_err(Error::io(path))?;
    let length_before = file.metadata().map_err(Error::io(path))?.len();
    let mut text =
        if ends_mid_line(&mut file).map_err(Error::io(path))? { b"\n".to_vec() } else { Vec::new() };
    text.extend(lines);
    if let Err(error) = file.write_all(&text).and_then(|()| file.sync_data()) {
        let _ = file.set_len(length_before).and_then(|()| file.sync_data());
        return Err(Error::io(path)(error));
    }
    Ok(text.len() as u64)
}

fn device_of(log: &Path) -> String {
    let folder = log.parent().and_then(Path::file_name);
    folder.map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

fn from_newer(words: &str) -> String {
    format!("\"{words}\" was written by a newer Life, update this one")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LineOfANewerLife {
    id: Stamp,
    batch: Option<Stamp>,
}

impl LineOfANewerLife {
    fn undo_key(&self) -> &Stamp {
        self.batch.as_ref().unwrap_or(&self.id)
    }
}

pub(crate) enum LogLine {
    Empty,
    Holds(Box<Event>),
    FromNewerLife(LineOfANewerLife, String),
    Damaged(String),
}

#[derive(Deserialize)]
struct Envelope {
    id: Stamp,
    by: String,
    #[serde(rename = "do")]
    action: String,
    #[serde(default)]
    batch: Option<Value>,
}

impl Envelope {
    fn line(&self) -> LineOfANewerLife {
        let batch = self.batch.as_ref().and_then(Value::as_str).and_then(|batch| batch.parse().ok());
        LineOfANewerLife { id: self.id.clone(), batch }
    }

    fn unknown_word(&self) -> Option<&str> {
        let is_known_author = Author::deserialize(Value::from(self.by.as_str())).is_ok();
        let is_known_action = ACTIONS.contains(&self.action.as_str());
        match (is_known_action, is_known_author) {
            (false, _) => Some(&self.action),
            (true, false) => Some(&self.by),
            (true, true) => None,
        }
    }
}

impl LogLine {
    pub(crate) fn stamp(self) -> Option<Stamp> {
        match self {
            Self::Holds(event) => Some(event.id),
            Self::FromNewerLife(line, _) => Some(line.id),
            Self::Empty | Self::Damaged(_) => None,
        }
    }

    pub(crate) fn read(line: &[u8], device: &str) -> Self {
        let line = String::from_utf8_lossy(line);
        let line = line.trim_end_matches(['\n', '\r']);
        if line.trim().is_empty() {
            return Self::Empty;
        }
        let of_another = |id: &Stamp| {
            Self::Damaged(format!("an event of \"{}\" is in the folder of another device", id.device))
        };
        let error = match serde_json::from_str::<Event>(line) {
            Ok(event) if event.id.device == device => return Self::Holds(Box::new(event)),
            Ok(event) => return of_another(&event.id),
            Err(error) => error,
        };
        let envelope = serde_json::from_str::<Envelope>(line).ok();
        match envelope.as_ref().and_then(|envelope| Some((envelope, envelope.unknown_word()?))) {
            Some((envelope, _)) if envelope.id.device != device => of_another(&envelope.id),
            Some((envelope, word)) => Self::FromNewerLife(envelope.line(), from_newer(word)),
            None => Self::Damaged(format!("this line is not a valid event: {error}")),
        }
    }
}

fn lines_of(log: &[u8]) -> impl Iterator<Item = &[u8]> {
    log.split_inclusive(|byte| *byte == b'\n')
}

fn stamped_again(
    lines: BTreeMap<Stamp, Value>,
    now: i64,
    mut latest: Option<Stamp>,
    device: &str,
) -> Result<Option<(String, String)>> {
    let mut month = None;
    let mut new_stamps = BTreeMap::new();
    let mut text = String::new();
    for (old, mut line) in lines {
        let stamp = Stamp::next(now, latest.as_ref(), device);
        if month.is_none() {
            month = Some(stamp.month().map_err(|error| Error::invalid(error.to_string()))?);
        }
        new_stamps.insert(old, stamp.to_string());
        for name in ["id", "batch", "target"] {
            let old = line.get(name).and_then(Value::as_str).and_then(|text| text.parse().ok());
            if let Some(new) = old.and_then(|old: Stamp| new_stamps.get(&old)) {
                line[name] = Value::from(new.as_str());
            }
        }
        text.push_str(&serde_json::to_string(&line).map_err(Error::Encode)?);
        text.push('\n');
        latest = Some(stamp);
    }
    Ok(month.map(|month| (month, text)))
}

fn set_aside(
    log: &Path,
    extension: &str,
    is_meant: impl Fn(&[u8]) -> bool,
) -> Result<Option<(PathBuf, usize)>> {
    let bytes = fs::read(log).map_err(Error::io(log))?;
    let (meant, fine): (Vec<&[u8]>, Vec<&[u8]>) = lines_of(&bytes).partition(|line| is_meant(line));
    if meant.is_empty() {
        return Ok(None);
    }
    let aside = log.with_extension(extension);
    append_lines(&aside, &meant.concat())?;
    match fine.is_empty() {
        true => fs::remove_file(log),
        false => replace_log(log, &fine.concat()),
    }
    .map_err(Error::io(log))?;
    Ok(Some((aside, meant.len())))
}

fn replace_log(log: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let fresh = log.with_extension("fresh");
    let mut file = File::create(&fresh)?;
    file.set_permissions(fs::metadata(log)?.permissions())?;
    file.write_all(bytes)?;
    file.sync_all()?;
    fs::rename(&fresh, log)
}

pub(crate) fn log_paths(root: &Path) -> Result<Vec<PathBuf>> {
    let mut paths = Vec::new();
    for folder in list(&root.join("events"))? {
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

fn undone_targets<'a>(newest_first: impl Iterator<Item = &'a Event>) -> BTreeSet<Stamp> {
    let mut undone = BTreeSet::new();
    for event in newest_first {
        if let Action::Undo { target } = &event.action
            && *target < event.id
            && !undone.contains(&event.id)
        {
            undone.insert(target.clone());
        }
    }
    undone
}

fn fold<'a>(events: impl Iterator<Item = &'a Event>) -> Records {
    let mut records = Records::new();
    for event in events {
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
                            state_changed: None,
                            dropped: false,
                        }
                    });
                let day_before = record.fields.get("day").cloned();
                let is_new = record.fields.is_empty();
                let has_state = kind == "entry" && fields.contains_key("state");
                let was_done = has_state && is_done(&record.fields);
                let was_planned = if has_state { planned_until(&record.fields) } else { None };
                let state_before = record.fields.get("state").cloned();
                merge(&mut record.fields, fields);
                if state_before.as_ref() != record.fields.get("state") {
                    record.state_changed = Some(event.id.clone());
                }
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
