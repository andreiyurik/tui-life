use super::{Reverted, Store, fold, undone_targets};
use crate::big_goal::BIG_GOAL;
use crate::clock::Stamp;
use crate::error::Result;
use crate::event::{Action, Author, Change, Event, Fields, Origin, Value};
use crate::occurrence::{origin, series_and_day};
use crate::schema::{self, FieldType};
use crate::text::shortened;
use jiff::SignedDuration;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Bound::{Excluded, Unbounded};

const LETTERS_OF_A_TITLE: usize = 50;
const MOST_NAMED: usize = 2;
const WHAT_A_SERIES_COUNTS_FROM: [&str; 2] = ["repeat", "day"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyItStays {
    ChangedByThePerson,
    ChangedByAnAssistant,
    NeededByAnother,
}

impl WhyItStays {
    fn told(self, is_done_again: bool) -> &'static str {
        match self {
            Self::ChangedByThePerson => "you changed it after",
            Self::ChangedByAnAssistant => "an assistant changed it after",
            Self::NeededByAnother if is_done_again => "what it belongs to is gone",
            Self::NeededByAnother => "something newer needs it",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Staying {
    pub change: Reverted,
    pub why: WhyItStays,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TakenBack {
    pub changed: Vec<Reverted>,
    pub stays: Vec<Staying>,
    pub is_done_again: bool,
}

impl TakenBack {
    pub fn is_nothing(&self) -> bool {
        self.changed.is_empty() && self.stays.is_empty()
    }

    pub fn told(&self) -> String {
        let (done, failed) = match self.is_done_again {
            true => ("Done again", "Nothing was done again"),
            false => ("Taken back", "Nothing was taken back"),
        };
        if self.is_nothing() {
            let verb = if self.is_done_again { "do again" } else { "take back" };
            return format!("There is nothing to {verb}");
        }
        let changed: usize = self.changed.iter().map(|change| change.count).sum();
        let all = changed + self.stays.iter().map(|staying| staying.change.count).sum::<usize>();
        let begins = match (self.changed.as_slice(), self.stays.is_empty()) {
            ([], _) => failed.to_owned(),
            ([only], true) if only.count == 1 => format!("{done}: {}", name_of(only)),
            (_, true) => format!("{done}: all {all}"),
            (_, false) => format!("{done}: {changed} of {all}"),
        };
        let more = self.stays.len().saturating_sub(MOST_NAMED);
        let staying = self.stays.iter().take(MOST_NAMED).map(|staying| {
            let with_it = match staying.change.count {
                ..=1 => "stays".to_owned(),
                count => format!("and {} more saved with it stay", count - 1),
            };
            format!("{} {with_it}, {}", name_of(&staying.change), staying.why.told(self.is_done_again))
        });
        let more = (more > 0).then(|| format!("{more} more stay"));
        std::iter::once(begins).chain(staying).chain(more).collect::<Vec<_>>().join(". ")
    }
}

fn name_of(change: &Reverted) -> String {
    shortened(&change.text, LETTERS_OF_A_TITLE)
}

type Key = (String, String);
type States = BTreeMap<Key, Option<Fields>>;

struct Step {
    targets: Vec<Stamp>,
    brings_about: Stamp,
    last: Stamp,
    subject: Stamp,
}

enum Extent {
    Whole,
    Only(BTreeSet<String>),
}

struct Touched(BTreeMap<Key, Extent>);

fn key_of(event: &Event) -> Option<(&str, &str)> {
    match &event.action {
        Action::Set { kind, reference, .. } | Action::Drop { kind, reference } => Some((kind, reference)),
        Action::Undo { .. } => None,
    }
}

impl Event {
    fn is_of(&self, said: &str) -> bool {
        self.origin.as_ref().and_then(|origin| origin.said.as_deref()) == Some(said)
    }
}

fn is_taken_back_by(event: &Event) -> bool {
    event.is_undo() && event.by == Author::Me
}

fn edits_of_nothing<'a>(events: impl Iterator<Item = &'a Event>) -> BTreeSet<String> {
    let mut present = BTreeSet::new();
    let mut edits = BTreeSet::new();
    for event in events {
        match &event.action {
            Action::Set { kind, reference, fields } => {
                let mut whole = fields.clone();
                whole.retain(|_, value| !value.is_null());
                let is_new = present.insert((kind, reference));
                if is_new && !schema::problems(kind, &whole).is_empty() {
                    edits.insert(format!("{} changes {kind} {reference}, which is not there", event.id));
                }
            }
            Action::Drop { kind, reference } => {
                present.remove(&(kind, reference));
            }
            Action::Undo { .. } => {}
        }
    }
    edits
}

impl Touched {
    fn overlaps(&self, later: &Event) -> bool {
        let Some((kind, reference)) = key_of(later) else { return false };
        let extent_of = |reference: &str| self.0.get(&(kind.to_owned(), reference.to_owned()));
        let is_the_same = match (extent_of(reference), &later.action) {
            (Some(Extent::Only(names)), Action::Set { fields, .. }) => {
                names.iter().any(|name| fields.contains_key(name))
            }
            (extent, _) => extent.is_some(),
        };
        let series = origin(reference).filter(|_| kind == "entry").and_then(extent_of);
        is_the_same
            || series.is_some_and(|extent| match extent {
                Extent::Whole => true,
                Extent::Only(names) => WHAT_A_SERIES_COUNTS_FROM.iter().any(|name| names.contains(*name)),
            })
    }
}

impl Store {
    pub fn changed_for(&self, said: &str) -> Vec<(Change, String)> {
        let own = self.events.values().filter(|event| event.is_of(said));
        let changed = own.filter_map(|event| match &event.action {
            Action::Set { kind, reference, fields } => {
                Some((Change::set(kind, reference.clone(), fields.clone()), reference.clone()))
            }
            Action::Drop { .. } | Action::Undo { .. } => None,
        });
        changed.collect()
    }

    pub fn count_saved_without_a_yes(&self, said: &str) -> usize {
        self.events.values().filter(|event| event.is_of(said) && self.stands_without_a_yes(event)).count()
    }

    pub fn count_saved_lately_without_a_yes(&self, from: &str, within: SignedDuration) -> usize {
        let since = ((self.clock)() - within).as_millisecond();
        let is_from = |event: &Event| event.origin.as_ref().is_some_and(|origin| origin.from == from);
        let lately = self.events.values().rev().take_while(|event| event.id.millis >= since);
        lately.filter(|event| is_from(event) && self.stands_without_a_yes(event)).count()
    }

    fn stands_without_a_yes(&self, event: &Event) -> bool {
        let is_approved = event.origin.as_ref().is_some_and(|origin| origin.approved);
        event.by == Author::Llm && !event.is_undo() && !is_approved && !self.undone.contains(event.undo_key())
    }

    pub fn still_saved_for(&self, said: &str) -> Vec<&Action> {
        let own = self.events.values().filter(|event| event.is_of(said) && !event.is_undo());
        own.filter(|event| !self.undone.contains(event.undo_key())).map(|event| &event.action).collect()
    }

    pub fn has_saved_for(&self, said: &str) -> bool {
        !self.steps_of(said, false).is_empty()
    }

    pub fn has_taken_back_for(&self, said: &str) -> bool {
        !self.steps_of(said, true).is_empty()
    }

    pub fn has_a_step_back_after(&self, said: &str, known: Option<&Stamp>) -> bool {
        let is_of_it =
            |event: &Event| event.origin.as_ref().and_then(|origin| origin.said.as_deref()) == Some(said);
        let is_new = |event: &Event| known.is_none_or(|known| event.id > *known);
        self.own_events().any(|event| event.is_undo() && is_of_it(event) && is_new(event))
    }

    pub fn undo_said(&mut self, said: &str) -> Result<TakenBack> {
        self.step_through(said, false)
    }

    pub fn redo_said(&mut self, said: &str) -> Result<TakenBack> {
        self.step_through(said, true)
    }

    fn step_through(&mut self, said: &str, is_done_again: bool) -> Result<TakenBack> {
        let _lock = self.lock()?;
        self.refresh()?;
        let origin = Some(Origin::default().said_in(Some(said)));
        let mut told = TakenBack { is_done_again, ..TakenBack::default() };
        let mut undos: Vec<Event> = Vec::new();
        let mut affected = BTreeSet::new();
        let mut now = self.undone.clone();
        for step in self.steps_of(said, is_done_again) {
            let mut latest = undos.last().map(|undo| &undo.id).or(self.events.keys().next_back()).cloned();
            let mut own = Vec::new();
            for target in step.targets.iter().cloned() {
                let id = Stamp::next((self.clock)().as_millisecond(), latest.as_ref(), &self.device);
                latest = Some(id.clone());
                let (origin, action) = (origin.clone(), Action::Undo { target });
                own.push(Event { id, by: Author::Me, batch: None, origin, action });
            }
            let earlier = undos.iter().rev().chain(self.events.values().rev());
            let after = undone_targets(own.iter().rev().chain(earlier));
            let change = self.describe(&step.subject);
            let touched = self.touched_by(&step, &now);
            let with_this: BTreeSet<Key> = affected.iter().chain(touched.0.keys()).cloned().collect();
            let why = self
                .changed_later(&step, &touched, &now)
                .or_else(|| self.breaks_something(&with_this, &now, &after));
            match why {
                Some(why) => told.stays.push(Staying { change, why }),
                None => {
                    affected = with_this;
                    now = after;
                    undos.append(&mut own);
                    told.changed.push(change);
                }
            }
        }
        self.append(&undos)?;
        self.refresh()?;
        Ok(told)
    }

    fn is_done_again_by(&self, event: &Event) -> bool {
        let Action::Undo { target } = &event.action else { return false };
        self.events.get(target).is_some_and(is_taken_back_by)
    }

    fn undoes_a_part_of(&self, said: &str, event: &Event) -> bool {
        let Action::Undo { target } = &event.action else { return false };
        let mut own = self.events.range(target.clone()..).map(|(_, event)| event);
        own.find(|event| event.id == *target || event.undo_key() == target)
            .is_some_and(|event| event.is_of(said))
    }

    fn steps_of(&self, said: &str, is_done_again: bool) -> Vec<Step> {
        let mut steps: Vec<Step> = Vec::new();
        for event in self.events.values().rev().filter(|event| event.is_of(said)) {
            let is_wanted = match is_done_again {
                true => is_taken_back_by(event) && !self.is_done_again_by(event),
                false => !is_taken_back_by(event) && !self.undoes_a_part_of(said, event),
            };
            let target = if event.is_undo() { &event.id } else { event.undo_key() };
            if !is_wanted || self.undone.contains(target) {
                continue;
            }
            let brings_about = match &event.action {
                Action::Undo { target } if is_done_again => target,
                _ => target,
            };
            match steps.iter_mut().find(|step| step.brings_about == *brings_about) {
                Some(step) if is_done_again => {
                    step.targets.push(target.clone());
                    step.last = event.id.clone();
                }
                Some(_) => {}
                None => steps.push(Step {
                    targets: vec![target.clone()],
                    brings_about: brings_about.clone(),
                    last: event.id.clone(),
                    subject: self.first_changed_by(event).clone(),
                }),
            }
        }
        steps
    }

    fn touched_by(&self, step: &Step, undone: &BTreeSet<Stamp>) -> Touched {
        let mut touched = BTreeMap::new();
        let own = self.events.range(step.subject.clone()..).map(|(_, event)| event);
        for event in own.filter(|event| *event.undo_key() == step.subject) {
            let Some(key) = key_of(event) else { continue };
            let extent = touched
                .entry((key.0.to_owned(), key.1.to_owned()))
                .or_insert_with(|| Extent::Only(BTreeSet::new()));
            let mut before = self.events.range(..step.subject.clone()).rev().map(|(_, event)| event);
            let before = before
                .find(|event| key_of(event) == Some(key) && !undone.contains(event.undo_key()))
                .map(|event| &event.action);
            match (&event.action, before, extent) {
                (Action::Set { fields, .. }, Some(Action::Set { .. }), Extent::Only(names)) => {
                    names.extend(fields.keys().cloned());
                }
                (_, _, extent) => *extent = Extent::Whole,
            }
        }
        Touched(touched)
    }

    fn changed_later(&self, step: &Step, touched: &Touched, undone: &BTreeSet<Stamp>) -> Option<WhyItStays> {
        let later = self.events.range((Excluded(&step.last), Unbounded)).rev().map(|(_, event)| event);
        let mut later = later.filter(|event| !undone.contains(event.undo_key()));
        later.find(|event| touched.overlaps(event)).map(|event| match event.by {
            Author::Me => WhyItStays::ChangedByThePerson,
            Author::Llm => WhyItStays::ChangedByAnAssistant,
        })
    }

    fn breaks_something(
        &self,
        keys: &BTreeSet<Key>,
        now: &BTreeSet<Stamp>,
        after: &BTreeSet<Stamp>,
    ) -> Option<WhyItStays> {
        let [now, after] = [now, after].map(|undone| self.problems_when(keys, undone));
        (!after.is_subset(&now)).then_some(WhyItStays::NeededByAnother)
    }

    fn problems_when(&self, keys: &BTreeSet<Key>, undone: &BTreeSet<Stamp>) -> BTreeSet<String> {
        let is_about = |event: &Event| {
            key_of(event).is_some_and(|(kind, own)| keys.contains(&(kind.to_owned(), own.to_owned())))
        };
        let live =
            || self.events.values().filter(|event| !undone.contains(event.undo_key()) && is_about(event));
        let records = fold(live());
        let record_of = |(kind, own): &Key| records.get(kind).and_then(|records| records.get(own));
        let state_of =
            |key: &Key| record_of(key).filter(|record| !record.dropped).map(|record| record.fields.clone());
        let states: States = keys.iter().map(|key| (key.clone(), state_of(key))).collect();
        let mut problems = edits_of_nothing(live());
        for ((kind, own), fields) in &states {
            let fields = fields.iter().filter(|_| schema::kind(kind).is_some());
            let of_it = fields.flat_map(|fields| schema::problems(kind, fields));
            problems.extend(of_it.map(|problem| format!("{kind} {own}: {problem}")));
        }
        problems.extend(self.dangling_references(&states));
        problems.extend(self.nesting_problems(&states));
        problems.extend(self.too_many_links(&states));
        let never_was = keys.iter().filter(|key| record_of(key).is_none());
        problems.extend(never_was.flat_map(|key| self.who_needs(key, &states)));
        problems
    }

    fn who_needs(&self, (needed_kind, needed): &Key, states: &States) -> Vec<String> {
        let names_it = |kind: &str, field: &schema::Field, value: &Value| match field.field_type {
            FieldType::RefTo(target) if target == needed_kind => value.as_str().is_some_and(|own| {
                own == needed || series_and_day(own).is_some_and(|(series, _)| series == needed)
            }),
            FieldType::Slugs if kind == BIG_GOAL && field.name == "accounts" && needed_kind == "account" => {
                value.as_array().is_some_and(|names| names.iter().any(|name| name == needed))
            }
            _ => false,
        };
        let mut all = Vec::new();
        for kind in schema::KINDS {
            for record in self.records(kind.name) {
                let is_settled = states.contains_key(&(kind.name.to_owned(), record.reference.clone()));
                let mut fields = kind.fields.iter();
                let needs_it = fields.any(|field| {
                    record.fields.get(field.name).is_some_and(|value| names_it(kind.name, field, value))
                });
                if needs_it && !is_settled {
                    all.push(format!("{} {} needs {needed_kind} {needed}", kind.name, record.reference));
                }
            }
        }
        all
    }
}
