use crate::goal::{self, GoalNow};
use crate::habit;
use crate::library::{ItemState, Library};
use crate::money::{Book, TransactionType};
use crate::series::{self, Series};
use crate::store::{Record, Store};
use jiff::ToSpan;
use jiff::civil::Date;
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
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
    pub month: Option<String>,
    #[serde(default)]
    pub time: Option<String>,
    #[serde(default)]
    pub top: bool,
    #[serde(default)]
    pub goal: Option<String>,
    #[serde(default)]
    pub moves: u32,
}

impl Entry {
    pub fn is_open_task(&self) -> bool {
        self.entry_type == EntryType::Task && self.state == EntryState::Open
    }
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
        Self::with(store, &series::measures(store), &Book::of(store), day)
    }

    pub fn with(store: &Store, measures: &BTreeMap<String, Series>, book: &Book, day: Date) -> Self {
        let (entries, leftovers) = entries(store, day);
        Self {
            day,
            entries,
            leftovers,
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

pub(crate) fn entries(store: &Store, day: Date) -> (Vec<Entry>, Vec<Entry>) {
    let mut records: Vec<&Record> = store.records("entry").collect();
    records.sort_by(|left, right| left.created.cmp(&right.created));
    let mut entries = Vec::new();
    let mut leftovers = Vec::new();
    for record in records {
        let Some(mut entry) = record.read::<Entry>() else { continue };
        entry.reference = record.reference.clone();
        entry.moves = record.moves;
        let month_has_come =
            entry.month.as_deref().is_some_and(|month| *month <= *day.strftime("%Y-%m").to_string());
        match entry.day {
            _ if entry.state == EntryState::Dropped => {}
            Some(planned) if planned == day => entries.push(entry),
            Some(planned) if planned < day && entry.is_open_task() => leftovers.push(entry),
            None if month_has_come && entry.state == EntryState::Open => leftovers.push(entry),
            _ => {}
        }
    }
    entries.sort_by(|left, right| rank(left).cmp(&rank(right)));
    leftovers.sort_by_key(|entry| entry.day);
    (entries, leftovers)
}

pub(crate) fn rank(entry: &Entry) -> (EntryType, bool, &str) {
    let time = match entry.entry_type {
        EntryType::Event => entry.time.as_deref().unwrap_or("99:99"),
        EntryType::Task | EntryType::Note => "",
    };
    (entry.entry_type, !entry.top, time)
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
