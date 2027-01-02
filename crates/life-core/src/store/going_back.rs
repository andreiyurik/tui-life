use super::{LineOfANewerLife, LogFile, Records, Store, confirmed};
use crate::clock::Stamp;
use crate::error::Result;
use crate::event::{Action, Author, Event, Value};
use crate::schema;
use crate::text::shortened;
use jiff::civil::Date;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;

const LEAST_LEAP: u32 = 1 << 20;
const RANGE_OF_LEAPS: u64 = 1 << 28;
const LETTERS_OF_A_TITLE: usize = 50;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Differences {
    pub come_back: Vec<String>,
    pub go_away: Vec<String>,
    pub change_back: Vec<String>,
}

impl Differences {
    pub fn is_nothing(&self) -> bool {
        self.come_back.is_empty() && self.go_away.is_empty() && self.change_back.is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WayBack {
    targets: Vec<Stamp>,
    pub not_understood_and_stays: usize,
    pub not_understood_and_goes: usize,
}

impl WayBack {
    pub fn is_walked(&self) -> bool {
        self.targets.is_empty()
    }

    pub fn steps(&self) -> usize {
        self.targets.len()
    }
}

#[derive(Default)]
struct Understanding {
    has_a_known_kind: bool,
    has_newer_parts: bool,
}

fn unforeseeable_leap() -> u32 {
    let chance = RandomState::new().hash_one(std::time::SystemTime::now()) % RANGE_OF_LEAPS;
    LEAST_LEAP + u32::try_from(chance).unwrap_or_default()
}

impl Store {
    fn working_undos(&self) -> BTreeMap<&Stamp, Vec<&Stamp>> {
        let mut undos: BTreeMap<&Stamp, Vec<&Stamp>> = BTreeMap::new();
        for event in self.events.values() {
            if let Action::Undo { target } = &event.action
                && *target < event.id
                && !self.undone.contains(&event.id)
            {
                undos.entry(target).or_default().push(&event.id);
            }
        }
        undos
    }

    fn understanding(&self) -> BTreeMap<&Stamp, Understanding> {
        let mut all: BTreeMap<&Stamp, Understanding> = BTreeMap::new();
        for event in self.events.values() {
            let (kind, has_newer_fields) = match &event.action {
                Action::Set { kind, fields, .. } => (kind, !schema::newer_parts(kind, fields).is_empty()),
                Action::Drop { kind, .. } => (kind, false),
                Action::Undo { .. } => continue,
            };
            let is_known = schema::kind(kind).is_some();
            let one = all.entry(event.undo_key()).or_default();
            one.has_a_known_kind |= is_known;
            one.has_newer_parts |= has_newer_fields || !is_known;
        }
        for line in self.lines_not_understood() {
            all.entry(line.undo_key()).or_default().has_newer_parts = true;
        }
        all
    }

    pub(crate) fn way_back_to(&self, copy: &Self, before: &Self) -> WayBack {
        let (in_copy, known_before) = (copy.understanding(), before.understanding());
        let undos = self.working_undos();
        let mut targets = BTreeSet::new();
        let mut way = WayBack::default();
        for (key, understood) in self.understanding() {
            let should_be_undone = match in_copy.contains_key(key) {
                true => copy.undone.contains(key),
                false if known_before.contains_key(key) => true,
                false => continue,
            };
            if should_be_undone == self.undone.contains(key) {
                continue;
            }
            if !understood.has_a_known_kind {
                way.not_understood_and_stays += 1;
            } else if should_be_undone {
                way.not_understood_and_goes += usize::from(understood.has_newer_parts);
                targets.insert(key.clone());
            } else {
                targets.extend(undos.get(key).into_iter().flatten().map(|undo| (*undo).clone()));
            }
        }
        way.targets = targets.into_iter().rev().collect();
        way
    }

    fn undos_of(&self, way: &WayBack, seen_by_others: Option<&Stamp>) -> Vec<Event> {
        let now = (self.clock)().as_millisecond();
        let latest = self.events.keys().next_back().max(seen_by_others);
        let fresh_start = Stamp::far_after(now, latest, &self.device, unforeseeable_leap());
        let mut latest = fresh_start.clone();
        let mut events = vec![undo_of(fresh_start.clone(), fresh_start)];
        for target in &way.targets {
            latest = Stamp::next(now, Some(&latest), &self.device);
            events.push(undo_of(latest.clone(), target.clone()));
        }
        events
    }

    pub(crate) fn go_back_to(&mut self, copy: &Self, before: &Self) -> Result<()> {
        let _lock = self.lock()?;
        self.refresh()?;
        let way = self.way_back_to(copy, before);
        self.append(&self.undos_of(&way, confirmed(&self.root, &self.device)?.as_ref()))?;
        self.refresh()?;
        Ok(())
    }

    fn holding(&self, events: Vec<Event>, from_newer: Vec<LineOfANewerLife>) -> Self {
        let file = LogFile { events, from_newer, ..LogFile::default() };
        let mut store = Self {
            root: self.root.clone(),
            device: self.device.clone(),
            clock: self.clock,
            files: BTreeMap::from([(PathBuf::new(), file)]),
            events: BTreeMap::new(),
            undone: BTreeSet::new(),
            kept_from_undo: None,
            records: Records::new(),
            records_of_a_newer_life: 0,
            clocks_ahead: BTreeSet::new(),
            issues: Vec::new(),
        };
        store.rebuild();
        store
    }

    pub(crate) fn foreseen(&self, copy: &Self) -> (Self, WayBack) {
        let mut events: Vec<Event> = self.events.values().chain(copy.events.values()).cloned().collect();
        let newer: Vec<LineOfANewerLife> =
            self.lines_not_understood().chain(copy.lines_not_understood()).cloned().collect();
        let joined = self.holding(events.clone(), newer.clone());
        let way = joined.way_back_to(copy, self);
        events.extend(joined.undos_of(&way, None));
        (self.holding(events, newer), way)
    }

    pub(crate) fn lacks_changes_of(&self, copy: &Self) -> usize {
        let known: BTreeSet<&Stamp> = self.lines_not_understood().map(|line| &line.id).collect();
        let is_missing = |id: &&Stamp| !self.events.contains_key(id) && !known.contains(id);
        copy.events.keys().chain(copy.lines_not_understood().map(|line| &line.id)).filter(is_missing).count()
    }

    pub(crate) fn differences_to(&self, later: &Self) -> Differences {
        let mut told = Differences::default();
        for kind in schema::KINDS {
            for record in later.records(kind.name) {
                match self.record(kind.name, &record.reference) {
                    None => told.come_back.push(later.told_in_a_list(kind.name, &record.reference)),
                    Some(now) if now.fields != record.fields => {
                        told.change_back.push(self.told_in_a_list(kind.name, &record.reference));
                    }
                    Some(_) => {}
                }
            }
            let is_gone = |reference: &str| later.record(kind.name, reference).is_none();
            let gone = self.records(kind.name).filter(|record| is_gone(&record.reference));
            told.go_away.extend(gone.map(|record| self.told_in_a_list(kind.name, &record.reference)));
        }
        told
    }

    fn told_in_a_list(&self, kind: &str, reference: &str) -> String {
        let known = |name: &str| self.record(kind, reference)?.fields.get(name).and_then(Value::as_str);
        let name = self.name_told(kind, reference, |_| None);
        let name = match known("category") {
            Some(category) if name == reference => category.to_owned(),
            _ => name,
        };
        let (name, day_in_the_name) = match name.rsplit_once('/') {
            Some((name, day)) if day.parse::<Date>().is_ok() => (name.to_owned(), Some(day.to_owned())),
            _ => (name, None),
        };
        let name = format!("\"{}\"", shortened(&name, LETTERS_OF_A_TITLE));
        let what = match kind {
            "entry" => return name,
            "attachment" => "path of a project",
            "check" => "habit done",
            "focus" => "time in Monk mode",
            "portion" => "part of a habit",
            "review" => "review of the week",
            "tie" => "step to a big goal",
            "transaction" => "expense or income",
            _ => &kind.replace('_', " "),
        };
        match known("day").map(str::to_owned).or(day_in_the_name) {
            Some(day) => format!("{name} ({what}, {day})"),
            None => format!("{name} ({what})"),
        }
    }
}

fn undo_of(id: Stamp, target: Stamp) -> Event {
    Event { id, by: Author::Me, batch: None, origin: None, action: Action::Undo { target } }
}
