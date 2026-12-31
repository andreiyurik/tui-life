use super::{Store, confirmed};
use crate::clock::Stamp;
use crate::error::Result;
use crate::event::{Action, Author, Event};
use crate::schema;
use crate::text::shortened;
use std::collections::{BTreeMap, BTreeSet};
use std::hash::{BuildHasher, RandomState};

const LEAST_LEAP: u32 = 1 << 20;
const RANGE_OF_LEAPS: u64 = 1 << 28;
const LETTERS_OF_A_TITLE: usize = 50;
const TITLES: [&str; 3] = ["text", "title", "name"];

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

fn unforeseeable_leap() -> u32 {
    let chance = RandomState::new().hash_one(std::time::SystemTime::now()) % RANGE_OF_LEAPS;
    LEAST_LEAP + u32::try_from(chance).unwrap_or_default()
}

impl Store {
    fn undo_keys(&self) -> BTreeSet<&Stamp> {
        self.events.values().filter(|event| !event.is_undo()).map(Event::undo_key).collect()
    }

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

    pub(crate) fn way_back_to(&self, copy: &Self, before: &Self) -> Vec<Stamp> {
        let (in_copy, known_before) = (copy.undo_keys(), before.undo_keys());
        let undos = self.working_undos();
        let mut targets = BTreeSet::new();
        for key in self.undo_keys() {
            let should_be_undone = match in_copy.contains(key) {
                true => copy.undone.contains(key),
                false if known_before.contains(key) => true,
                false => continue,
            };
            match (should_be_undone, self.undone.contains(key)) {
                (true, false) => {
                    targets.insert(key.clone());
                }
                (false, true) => {
                    targets.extend(undos.get(key).into_iter().flatten().map(|undo| (*undo).clone()));
                }
                _ => {}
            }
        }
        targets.into_iter().rev().collect()
    }

    pub(crate) fn go_back_to(&mut self, copy: &Self, before: &Self) -> Result<usize> {
        let _lock = self.lock()?;
        self.refresh()?;
        let targets = self.way_back_to(copy, before);
        let now = (self.clock)().as_millisecond();
        let seen_by_others = confirmed(&self.root, &self.device)?;
        let latest = self.events.keys().next_back().max(seen_by_others.as_ref());
        let fresh_start = Stamp::far_after(now, latest, &self.device, unforeseeable_leap());
        let mut latest = fresh_start.clone();
        let mut events = vec![undo_of(fresh_start.clone(), fresh_start)];
        for target in &targets {
            latest = Stamp::next(now, Some(&latest), &self.device);
            events.push(undo_of(latest.clone(), target.clone()));
        }
        self.append(&events)?;
        self.refresh()?;
        Ok(targets.len())
    }

    pub(crate) fn lacks_changes_of(&self, copy: &Self) -> usize {
        copy.events.keys().filter(|id| !self.events.contains_key(id)).count()
    }

    pub(crate) fn differences_to(&self, copy: &Self) -> Differences {
        let mut told = Differences::default();
        for kind in schema::KINDS {
            let title = |store: &Self, reference: &str| store.title_told(kind.name, reference);
            for record in copy.records(kind.name) {
                match self.record(kind.name, &record.reference) {
                    None => told.come_back.push(title(copy, &record.reference)),
                    Some(now) if now.fields != record.fields => {
                        told.change_back.push(title(self, &record.reference));
                    }
                    Some(_) => {}
                }
            }
            let is_new = |reference: &str| copy.record(kind.name, reference).is_none();
            let new = self.records(kind.name).filter(|record| is_new(&record.reference));
            told.go_away.extend(new.map(|record| title(self, &record.reference)));
        }
        told
    }

    fn title_told(&self, kind: &str, reference: &str) -> String {
        let fields = self.record(kind, reference).map(|record| &record.fields);
        let title = fields.and_then(|fields| TITLES.iter().find_map(|name| fields.get(*name)?.as_str()));
        match title {
            Some(title) => format!("\"{}\"", shortened(title, LETTERS_OF_A_TITLE)),
            None => format!("{} {reference}", kind.replace('_', " ")),
        }
    }
}

fn undo_of(id: Stamp, target: Stamp) -> Event {
    Event { id, by: Author::Me, batch: None, origin: None, action: Action::Undo { target } }
}
