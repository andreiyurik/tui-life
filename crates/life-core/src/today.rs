use crate::goal::{self, GoalNow, Reached};
pub use crate::habit::HabitToday;
use crate::habit::every_habit;
use crate::hours::minute_in;
use crate::library::{ItemState, Library};
use crate::money::{Book, TransactionType};
use crate::occurrence::{Course, series_and_day, settle};
use crate::project::{DECISION, FACT};
use crate::rank;
use crate::remind::{Reminder, moment_text};
use crate::repeat::Repeat;
use crate::series::{self, Series};
use crate::store::{Record, Store};
use jiff::ToSpan;
use jiff::civil::{Date, DateTime, Time};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize, Serializer};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryType {
    Event,
    Task,
    Note,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum EntryState {
    Open,
    Done,
    Dropped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    High,
    Medium,
    Low,
}

impl Priority {
    pub const ALL: [Self; 3] = [Self::High, Self::Medium, Self::Low];

    pub fn name(self) -> &'static str {
        match self {
            Self::High => "high",
            Self::Medium => "medium",
            Self::Low => "low",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    #[serde(rename = "ref", default)]
    pub reference: String,
    #[serde(rename = "type")]
    pub entry_type: EntryType,
    pub text: String,
    pub state: EntryState,
    #[serde(default)]
    pub day: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_day: Option<Date>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub month: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    #[serde(default)]
    pub top: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub remind: Vec<Reminder>,
    #[serde(default, skip_serializing_if = "Option::is_none", serialize_with = "as_moment")]
    pub snooze: Option<DateTime>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub order: String,
    #[serde(default, skip_deserializing, skip_serializing_if = "Option::is_none")]
    pub series: Option<String>,
    #[serde(default, skip_deserializing, skip_serializing_if = "std::ops::Not::not")]
    pub expected: bool,
    #[serde(skip)]
    pub(crate) course: Option<Course>,
    #[serde(default)]
    pub moves: u32,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<Entry>,
}

fn as_moment<S: Serializer>(moment: &Option<DateTime>, serializer: S) -> Result<S::Ok, S::Error> {
    moment.map(moment_text).serialize(serializer)
}

pub const MOVED_OFTEN: u32 = 2;

impl Entry {
    pub fn moved_often_told(&self) -> Option<String> {
        (self.moves >= MOVED_OFTEN).then(|| format!("moved {} times", self.moves))
    }

    pub fn is_open_task(&self) -> bool {
        self.entry_type == EntryType::Task && self.state == EntryState::Open
    }

    pub fn is_repeating(&self) -> bool {
        self.repeat.is_some() && self.day.is_some() && self.state == EntryState::Open
    }

    pub fn comes_from_a_series(&self) -> bool {
        self.is_repeating() || self.series.is_some()
    }

    pub fn has_date(&self) -> bool {
        self.day.is_some() || self.month.is_some()
    }

    pub fn final_day(&self) -> Option<Date> {
        self.last_day.or(self.day)
    }

    pub fn is_on(&self, day: Date) -> bool {
        let days = self.day.zip(self.final_day());
        days.is_some_and(|(first, last)| (first..=last).contains(&day))
    }

    pub fn day_nearest(&self, today: Date) -> Option<Date> {
        self.day.zip(self.final_day()).map(|(first, last)| today.clamp(first, last))
    }

    pub fn waits_for_a_day(&self, today: Date) -> bool {
        self.is_open_task()
            && match (self.final_day(), &self.month) {
                (Some(planned), _) => planned < today,
                (None, Some(month)) => *month <= today.strftime("%Y-%m").to_string(),
                (None, None) => true,
            }
    }

    pub fn is_kept_for_a_project(&self) -> bool {
        let is_kept = |tag: &String| [DECISION, FACT].contains(&tag.as_str());
        self.entry_type == EntryType::Note && self.list.is_some() && self.tags.iter().any(is_kept)
    }

    pub fn stands_alone(&self) -> bool {
        self.parent.is_none() || self.has_date()
    }

    pub fn subtasks_done_and_total(&self) -> (usize, usize) {
        let done = self.subtasks.iter().filter(|subtask| subtask.state == EntryState::Done);
        (done.count(), self.subtasks.len())
    }

    pub fn starts_at(&self) -> Option<Time> {
        self.time.as_deref()?.parse().ok()
    }

    pub fn ends_at(&self) -> Option<String> {
        let end = self.starts_at()?.wrapping_add(i64::from(self.minutes?).minutes());
        Some(end.strftime("%H:%M").to_string())
    }
}

pub fn every_entry(store: &Store, today: Date) -> Vec<Entry> {
    let mut records: Vec<&Record> = store.records("entry").collect();
    records.sort_by(|left, right| left.created.cmp(&right.created));
    let read = |record: &Record| {
        let mut entry: Entry = record.read()?;
        entry.reference.clone_from(&record.reference);
        entry.moves = record.moves;
        let is_one_day = entry.repeat.is_some() || entry.last_day <= entry.day || entry.day.is_none();
        entry.last_day = entry.last_day.filter(|_| !is_one_day);
        if entry.order.is_empty() && entry.entry_type == EntryType::Task {
            entry.order = rank::of_creation(&record.created);
        }
        Some(entry)
    };
    let mut entries = settle(records.into_iter().filter_map(read).collect(), today);
    let parents: BTreeMap<String, Option<String>> =
        entries.iter().map(|entry| (entry.reference.clone(), entry.parent.clone())).collect();
    for entry in entries.iter_mut().filter(|entry| entry.parent.is_some()) {
        entry.parent = topmost_parent(&entry.reference, &parents);
    }
    let is_known = |list: &String| store.record("list", list).is_some();
    for entry in entries.iter_mut().filter(|entry| !entry.list.as_ref().is_none_or(is_known)) {
        entry.list = None;
        entry.section = None;
    }
    let named: BTreeSet<&str> = entries.iter().filter_map(|entry| entry.parent.as_deref()).collect();
    let places: BTreeMap<String, (Option<String>, Option<String>)> = entries
        .iter()
        .filter(|entry| named.contains(entry.reference.as_str()))
        .map(|entry| (entry.reference.clone(), (entry.list.clone(), entry.section.clone())))
        .collect();
    let let_go: BTreeSet<String> = entries
        .iter()
        .filter(|entry| entry.state == EntryState::Dropped && named.contains(entry.reference.as_str()))
        .map(|entry| entry.reference.clone())
        .collect();
    let mut subtasks: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    for entry in &mut entries {
        let Some(parent) = entry.parent.clone() else { continue };
        if entry.is_open_task() && let_go.contains(&parent) {
            if let Some((list, section)) = places.get(&parent).filter(|_| entry.list.is_none()) {
                entry.list.clone_from(list);
                entry.section.clone_from(section);
            }
            entry.parent = None;
            continue;
        }
        if let Some((list, section)) = places.get(&parent) {
            entry.list.clone_from(list);
            entry.section.clone_from(section);
        }
        if entry.state != EntryState::Dropped {
            subtasks.entry(parent).or_default().push(entry.clone());
        }
    }
    for inside in subtasks.values_mut() {
        inside.sort_by(|one, other| one.order.cmp(&other.order));
    }
    for entry in &mut entries {
        entry.subtasks = subtasks.remove(&entry.reference).unwrap_or_default();
    }
    entries
}

pub fn find_entry(store: &Store, reference: &str, today: Date) -> Option<Entry> {
    find_among(&every_entry(store, today), reference, today)
}

pub fn find_among(entries: &[Entry], reference: &str, today: Date) -> Option<Entry> {
    if let Some(entry) = entries.iter().find(|entry| entry.reference == reference) {
        return Some(entry.clone());
    }
    let (series, day) = series_and_day(reference)?;
    let series = entries.iter().find(|entry| entry.reference == series)?;
    if series.day == Some(day) {
        return Some(series.clone());
    }
    let is_ahead = series.dates_between(day, day).contains(&day);
    is_ahead.then(|| series.occurrence_on(day, today))
}

fn topmost_parent(reference: &str, parents: &BTreeMap<String, Option<String>>) -> Option<String> {
    let mut seen = BTreeSet::from([reference]);
    let mut at = reference;
    while let Some(Some(parent)) = parents.get(at) {
        if !parents.contains_key(parent) {
            break;
        }
        if !seen.insert(parent) {
            return None;
        }
        at = parent;
    }
    (at != reference).then(|| at.to_owned())
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Reading {
    pub title: String,
    pub by: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Today {
    pub day: Date,
    pub entries: Vec<Entry>,
    pub leftovers: Vec<Entry>,
    #[serde(skip)]
    pub from_last_night: Vec<Entry>,
    pub goals: Vec<GoalNow>,
    #[serde(skip)]
    pub reached: Vec<Reached>,
    pub habits: Vec<HabitToday>,
    #[serde(skip)]
    pub resting: Vec<HabitToday>,
    pub reading: Vec<Reading>,
    pub spent: Vec<(String, Decimal)>,
}

impl Today {
    pub fn of(store: &Store, day: Date) -> Self {
        Self::with(store, &every_entry(store, day), &series::measures(store), &Book::of(store), day)
    }

    pub fn with(
        store: &Store,
        entries: &[Entry],
        measures: &BTreeMap<String, Series>,
        book: &Book,
        day: Date,
    ) -> Self {
        let (habits, resting) = every_habit(store, day).into_iter().partition(HabitToday::is_active);
        Self {
            day,
            entries: entries_on(entries, day, day),
            leftovers: leftovers(entries, day),
            from_last_night: from_last_night(entries, day),
            goals: goal::active(store, measures, book, day),
            reached: goal::reached(store, measures, book, day),
            habits,
            resting,
            reading: Library::of(store, day)
                .in_state(ItemState::Now)
                .map(|item| Reading { title: item.title.clone(), by: item.by.clone() })
                .collect(),
            spent: spent(book, day),
        }
    }

    pub fn tasks_done_and_total(&self) -> (usize, usize) {
        let tasks = self.entries.iter().filter(|entry| entry.entry_type == EntryType::Task);
        tasks.fold((0, 0), |(done, total), entry| {
            (done + usize::from(entry.state == EntryState::Done), total + 1)
        })
    }

    pub fn main_thing(&self) -> Option<&Entry> {
        let mut tops = self.entries.iter().filter(|entry| entry.top);
        let is_task = |entry: &&Entry| entry.entry_type == EntryType::Task;
        tops.clone().find(|entry| entry.is_open_task()).or_else(|| tops.find(is_task))
    }

    pub fn habit(&self, reference: &str) -> Option<&HabitToday> {
        self.habits.iter().chain(&self.resting).find(|habit| habit.reference == reference)
    }

    pub fn goal_title(&self, reference: &str) -> Option<&str> {
        self.goals.iter().find(|goal| goal.reference == reference).map(|goal| goal.title.as_str())
    }
}

pub(crate) fn entries_on(entries: &[Entry], day: Date, today: Date) -> Vec<Entry> {
    let mut found = Vec::new();
    for entry in entries.iter().filter(|entry| entry.state != EntryState::Dropped) {
        if entry.is_on(day) {
            found.push(entry.clone());
        }
        let others = entry.other_days(day, day, today);
        found.extend(others.into_iter().map(|day| entry.occurrence_on(day, today)));
    }
    found.sort_by(|left, right| {
        importance(left).cmp(&importance(right)).then_with(|| left.order.cmp(&right.order))
    });
    found
}

fn from_last_night(entries: &[Entry], day: Date) -> Vec<Entry> {
    const MINUTES_IN_A_DAY: u32 = 24 * 60;
    let Ok(yesterday) = day.yesterday() else { return Vec::new() };
    let goes_on = |entry: &Entry| {
        let start = entry.time.as_deref().and_then(minute_in);
        let end = start.zip(entry.minutes).map(|(start, minutes)| start + minutes);
        entry.entry_type == EntryType::Event && end.is_some_and(|end| end > MINUTES_IN_A_DAY)
    };
    entries_on(entries, yesterday, day).into_iter().filter(goes_on).collect()
}

fn leftovers(entries: &[Entry], day: Date) -> Vec<Entry> {
    let this_month = day.strftime("%Y-%m").to_string();
    let is_left = |entry: &&Entry| match (entry.final_day(), &entry.month) {
        (Some(planned), _) => planned < day && entry.is_open_task(),
        (None, Some(month)) => *month <= this_month && entry.state == EntryState::Open,
        (None, None) => false,
    };
    let mut found: Vec<Entry> = entries.iter().filter(is_left).cloned().collect();
    found.sort_by_key(|entry| entry.day);
    found
}

pub(crate) fn importance(entry: &Entry) -> (EntryType, bool, bool, &str, u8, &str) {
    let time = entry.time.as_deref().unwrap_or("99:99");
    let (event_time, task_time) = match entry.entry_type {
        EntryType::Event => (time, ""),
        EntryType::Task => ("", time),
        EntryType::Note => ("", ""),
    };
    let priority = entry.priority.map_or(u8::MAX, |priority| priority as u8);
    let comes_last = entry.expected && entry.entry_type == EntryType::Task;
    (entry.entry_type, comes_last, !entry.top, event_time, priority, task_time)
}

fn spent(book: &Book, day: Date) -> Vec<(String, Decimal)> {
    let mut totals: BTreeMap<String, Decimal> = BTreeMap::new();
    for (_, transaction) in &book.transactions {
        if transaction.day == day && transaction.transaction_type == TransactionType::Expense {
            *totals.entry(transaction.currency.clone()).or_default() += transaction.amount;
        }
    }
    totals.into_iter().collect()
}
