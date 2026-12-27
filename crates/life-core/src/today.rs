use crate::goal::{self, GoalNow};
use crate::habit;
use crate::library::{ItemState, Library};
use crate::money::{Book, TransactionType};
use crate::occurrence::{Course, series_and_day, settle};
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

pub const RECENT_DAYS: i64 = 14;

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

impl Entry {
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
    let mut subtasks: BTreeMap<String, Vec<Entry>> = BTreeMap::new();
    for entry in &mut entries {
        let Some(parent) = entry.parent.clone() else { continue };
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

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Habit {
    title: String,
    per_week: f64,
    since: Date,
    state: String,
    cue: Option<String>,
    goal: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Check {
    habit: String,
    day: Date,
    done: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HabitToday {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub cue: Option<String>,
    pub per_week: f64,
    pub done_today: bool,
    pub done_this_week: usize,
    pub strength: f64,
    pub recent: Vec<bool>,
    pub goal: Option<String>,
    #[serde(skip)]
    pub days: BTreeSet<Date>,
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
    pub goals: Vec<GoalNow>,
    pub habits: Vec<HabitToday>,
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
        Self {
            day,
            entries: entries_on(entries, day, day),
            leftovers: leftovers(entries, day),
            goals: goal::active(store, measures, book, day),
            habits: habits(store, day),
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

fn habits(store: &Store, day: Date) -> Vec<HabitToday> {
    let mut done: BTreeMap<String, BTreeSet<Date>> = BTreeMap::new();
    for check in store.records("check").filter_map(Record::read::<Check>).filter(|check| check.done) {
        done.entry(check.habit).or_default().insert(check.day);
    }
    let mut records: Vec<&Record> = store.records("habit").collect();
    records.sort_by(|left, right| left.created.cmp(&right.created));
    let none = BTreeSet::new();
    records
        .into_iter()
        .filter_map(|record| Some((record, record.read::<Habit>()?)))
        .filter(|(_, habit)| habit.state == "active")
        .map(|(record, habit)| {
            let days = done.get(&record.reference).unwrap_or(&none);
            HabitToday {
                reference: record.reference.clone(),
                done_today: days.contains(&day),
                done_this_week: habit::done_in_week_ending(days, day),
                strength: habit::strength(days, habit.since, day, habit.per_week),
                recent: (0..RECENT_DAYS)
                    .rev()
                    .map(|back| days.contains(&day.saturating_sub(back.days())))
                    .collect(),
                title: habit.title,
                cue: habit.cue,
                per_week: habit.per_week,
                goal: habit.goal,
                days: days.clone(),
            }
        })
        .collect()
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
