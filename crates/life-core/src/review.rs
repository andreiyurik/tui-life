use crate::big_goal::Leads;
use crate::focus::{Focus, Sum};
use crate::goal::GoalNow;
use crate::library::{ItemState, Library};
use crate::lifetime::Plan;
use crate::money::{Book, Transaction, TransactionType};
use crate::series::{Point, Series};
use crate::store::{Record, Store};
use crate::today::{Entry, EntryState, EntryType, Today};
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const DAYS: usize = 7;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewNote {
    pub week: Date,
    pub went_well: Option<String>,
    pub change: Option<String>,
    pub focus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HabitWeek {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub done: usize,
    pub per_week: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GoalWeek {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub unit: String,
    pub before: f64,
    pub after: f64,
    pub on_track: bool,
    pub is_progress: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CountedIn {
    Minutes,
    #[default]
    Tasks,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Effort {
    pub counted_in: CountedIn,
    pub on_goals: [u32; DAYS],
    pub rest: [u32; DAYS],
    pub goals_without: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub by_big_goal: Vec<(String, u32)>,
}

impl Effort {
    pub fn total_on_goals(&self) -> u32 {
        self.on_goals.iter().sum()
    }

    pub fn total_rest(&self) -> u32 {
        self.rest.iter().sum()
    }

    pub fn is_empty(&self) -> bool {
        self.total_on_goals() + self.total_rest() == 0
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Review {
    pub week: Date,
    pub last_day: Date,
    pub tasks_by_day: Vec<(Date, usize, usize)>,
    pub effort: Effort,
    pub habits: Vec<HabitWeek>,
    pub goals: Vec<GoalWeek>,
    pub weight_change: Option<f64>,
    pub income: Decimal,
    pub spent: Decimal,
    pub currency: String,
    pub without_rate: Vec<(String, Decimal)>,
    pub finished: Vec<String>,
    pub focus: Sum,
    pub focus_before: Sum,
    pub note: Option<ReviewNote>,
    pub earlier: Vec<ReviewNote>,
    pub is_due: bool,
}

pub struct Sources<'a> {
    pub store: &'a Store,
    pub entries: &'a [Entry],
    pub measures: &'a BTreeMap<String, Series>,
    pub book: &'a Book,
    pub today: &'a Today,
    pub library: &'a Library,
    pub focus: &'a Focus,
    pub leads: &'a Leads,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Totals {
    tasks: [(usize, usize); DAYS],
    minutes: Split,
    finished: Split,
    income: Decimal,
    spent: Decimal,
    without_rate: BTreeMap<String, Decimal>,
    read: Vec<String>,
    focus: Sum,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Split {
    on_goals: [u32; DAYS],
    rest: [u32; DAYS],
    goals: BTreeSet<String>,
    big_goals: BTreeMap<String, u32>,
}

impl Split {
    fn add(&mut self, day: usize, goal: Option<&str>, big_goal: Option<&str>, amount: u32) {
        if let Some(big_goal) = big_goal {
            *self.big_goals.entry(big_goal.to_owned()).or_default() += amount;
        }
        let side = if goal.or(big_goal).is_some() { &mut self.on_goals } else { &mut self.rest };
        side[day] += amount;
        self.goals.extend(goal.map(str::to_owned));
    }

    fn total(&self) -> u32 {
        self.on_goals.iter().chain(&self.rest).sum()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Weeks {
    pub under_review: Date,
    pub running: Date,
    pub born: Option<Date>,
    pub years: i16,
    today: Date,
    currency: String,
    totals: BTreeMap<Date, Totals>,
    notes: BTreeMap<Date, ReviewNote>,
    weight: Vec<Point>,
}

fn finished_on(store: &Store, entry: &Entry) -> Option<Date> {
    store.record("entry", &entry.reference)?.finished.as_ref()?.at.day()
}

pub fn monday_of(day: Date) -> Date {
    day.saturating_sub(i64::from(day.weekday().to_monday_zero_offset()).days())
}

fn day_in_week(day: Date) -> usize {
    day.weekday().to_monday_zero_offset() as usize
}

impl Weeks {
    pub fn of(sources: &Sources<'_>) -> Self {
        let Sources { store, entries, measures, book, today, library, focus, leads } = sources;
        let mut totals: BTreeMap<Date, Totals> = BTreeMap::new();
        let place_of: BTreeMap<&str, (Option<&str>, Option<&str>)> = entries
            .iter()
            .filter(|entry| entry.goal.is_some() || entry.list.is_some())
            .map(|entry| (entry.reference.as_str(), (entry.list.as_deref(), entry.goal.as_deref())))
            .collect();
        for entry in entries.iter().filter(|entry| entry.state != EntryState::Dropped) {
            let is_done = entry.state == EntryState::Done;
            let finished = || finished_on(store, entry).filter(|_| is_done && entry.last_day.is_some());
            let day = entry.final_day().map(|last| finished().map_or(last, |day| day.min(last)));
            let Some(day) = day.filter(|_| entry.entry_type == EntryType::Task) else { continue };
            let week = totals.entry(monday_of(day)).or_default();
            let at = day_in_week(day);
            week.tasks[at].1 += 1;
            if is_done {
                let parent = entry.parent.as_deref().and_then(|parent| place_of.get(parent));
                let (list, goal) = parent.copied().unwrap_or_default();
                let big_goal = leads.of_task(entry).or_else(|| leads.from(list, goal));
                week.tasks[at].0 += 1;
                week.finished.add(at, entry.goal.as_deref().or(goal), big_goal, 1);
            }
        }
        for session in &focus.sessions {
            let week = totals.entry(monday_of(session.day)).or_default();
            let goal = session.goal.as_deref();
            let big_goal = leads.from(session.list_reference.as_deref(), goal);
            week.minutes.add(day_in_week(session.day), goal, big_goal, session.minutes);
            week.focus.minutes += session.minutes;
            week.focus.rounds += u32::from(session.round);
        }
        for (_, transaction) in book.transactions.iter().filter(|(_, one)| one.day <= today.day) {
            let Transaction { amount, currency, day, .. } = transaction;
            let counted = book.convert(*amount, currency, &book.currency, *day);
            let week = totals.entry(monday_of(*day)).or_default();
            match (transaction.transaction_type, counted) {
                (TransactionType::Transfer, _) => {}
                (_, None) => *week.without_rate.entry(currency.clone()).or_default() += *amount,
                (TransactionType::Income, Some(amount)) => week.income += amount,
                (TransactionType::Expense, Some(amount)) => week.spent += amount,
            }
        }
        for item in library.in_state(ItemState::Done) {
            if let Some(day) = item.finished {
                totals.entry(monday_of(day)).or_default().read.push(item.title.clone());
            }
        }
        let weight: Vec<Point> =
            measures.get("weight").map(|weight| weight.until(today.day).collect()).unwrap_or_default();
        let kept = today.habits.iter().chain(&today.resting).flat_map(|habit| habit.days.keys());
        for day in kept.chain(weight.iter().map(|(day, _)| day)) {
            totals.entry(monday_of(*day)).or_default();
        }
        let notes = store.records("review").filter_map(Record::read::<ReviewNote>);
        let plan = Plan::of(store);
        Self {
            under_review: week_to_review(today.day),
            running: monday_of(today.day),
            born: plan.born.filter(|born| *born <= today.day),
            years: plan.years,
            today: today.day,
            currency: book.currency.clone(),
            totals,
            notes: notes.map(|note| (note.week, note)).collect(),
            weight,
        }
    }

    pub fn is_written(&self, week: Date) -> bool {
        self.totals.contains_key(&week) || self.notes.contains_key(&week)
    }

    pub fn has_note(&self, week: Date) -> bool {
        self.notes.contains_key(&week)
    }

    pub fn written(&self) -> impl DoubleEndedIterator<Item = Date> {
        let weeks: BTreeSet<Date> = self.totals.keys().chain(self.notes.keys()).copied().collect();
        weeks.into_iter().filter(|week| *week <= self.running)
    }

    pub fn minutes_on_goals(&self, week: Date) -> u32 {
        self.totals.get(&week).map_or(0, |totals| totals.minutes.on_goals.iter().sum())
    }

    pub fn most_minutes_on_goals(&self) -> u32 {
        self.written().map(|week| self.minutes_on_goals(week)).max().unwrap_or_default()
    }

    fn effort(&self, totals: &Totals, goals: &[GoalNow], last_day: Date) -> Effort {
        let (counted_in, split) = match totals.minutes.total() {
            0 => (CountedIn::Tasks, &totals.finished),
            _ => (CountedIn::Minutes, &totals.minutes),
        };
        let is_without = |goal: &&GoalNow| goal.begin <= last_day && !split.goals.contains(&goal.reference);
        let without = goals.iter().filter(is_without).filter(|_| split.total() > 0);
        Effort {
            counted_in,
            on_goals: split.on_goals,
            rest: split.rest,
            goals_without: without.map(|goal| goal.title.clone()).collect(),
            by_big_goal: split.big_goals.clone().into_iter().collect(),
        }
    }

    fn weight_change(&self, week: Date, last_day: Date) -> Option<f64> {
        let latest = |limit: Date| self.weight.iter().rev().find(|(day, _)| *day <= limit);
        let (_, before) = latest(week.yesterday().ok()?)?;
        let (day, after) = latest(last_day)?;
        (*day >= week).then_some(after - before)
    }

    pub fn review(&self, week: Date, today: &Today) -> Review {
        let last_day = week.saturating_add(6.days());
        let empty = Totals::default();
        let totals = self.totals.get(&week).unwrap_or(&empty);
        let before = self.totals.get(&week.saturating_sub(7.days())).unwrap_or(&empty);
        let days = week.series(1.day()).zip(totals.tasks);
        let habits = today.habits.iter().map(|habit| (habit, habit.done_between(week, last_day)));
        Review {
            week,
            last_day,
            tasks_by_day: days.map(|(day, (done, total))| (day, done, total)).collect(),
            effort: self.effort(totals, &today.goals, last_day),
            habits: habits
                .filter(|(habit, done)| *done > 0 || habit.since <= last_day)
                .map(|(habit, done)| HabitWeek {
                    reference: habit.reference.clone(),
                    title: habit.title.clone(),
                    done,
                    per_week: habit.per_week,
                })
                .collect(),
            goals: today
                .goals
                .iter()
                .filter(|goal| goal.begin <= last_day)
                .map(|goal| goal_week(goal, week, last_day))
                .collect(),
            weight_change: self.weight_change(week, last_day),
            income: totals.income,
            spent: totals.spent,
            currency: self.currency.clone(),
            without_rate: totals.without_rate.clone().into_iter().collect(),
            finished: totals.read.clone(),
            focus: totals.focus,
            focus_before: before.focus,
            is_due: false,
            note: self.notes.get(&week).cloned(),
            earlier: self.notes.range(..week).rev().map(|(_, note)| note.clone()).collect(),
        }
    }

    pub fn review_now(&self, today: &Today, entries: &[Entry]) -> Review {
        let review = self.review(self.under_review, today);
        let is_past = |day: Date| day < self.today && (review.week..=review.last_day).contains(&day);
        let has_history = entries.iter().any(|entry| {
            let days = entry.other_days(review.week, review.last_day, self.today);
            days.into_iter().chain(entry.day).any(is_past)
        });
        Review { is_due: review.note.is_none() && has_history, ..review }
    }
}

impl Review {
    pub fn tasks_done_and_total(&self) -> (usize, usize) {
        self.tasks_by_day.iter().fold((0, 0), |(done, total), day| (done + day.1, total + day.2))
    }

    pub fn goals_moved(&self) -> usize {
        self.goals.iter().filter(|goal| goal.is_progress).count()
    }
}

pub fn week_to_review(today: Date) -> Date {
    let this_week = monday_of(today);
    match today.weekday() {
        Weekday::Friday | Weekday::Saturday | Weekday::Sunday => this_week,
        _ => this_week.saturating_sub(7.days()),
    }
}

fn goal_week(goal: &GoalNow, week: Date, last_day: Date) -> GoalWeek {
    let at = |limit: Date| {
        goal.points.iter().rev().find(|(day, _)| *day <= limit).map_or(goal.start, |point| point.1)
    };
    let (before, after) = (at(week.yesterday().unwrap_or(week)), at(last_day));
    GoalWeek {
        reference: goal.reference.clone(),
        title: goal.title.clone(),
        unit: goal.unit.clone(),
        before,
        after,
        on_track: goal.on_track(),
        is_progress: (after - before) * (goal.target - goal.start) > 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn from_friday_on_the_review_is_about_the_current_week() {
        assert_eq!(week_to_review(date(2026, 12, 27)), date(2026, 12, 21));
        assert_eq!(week_to_review(date(2026, 12, 25)), date(2026, 12, 21));
        assert_eq!(week_to_review(date(2026, 12, 28)), date(2026, 12, 21));
        assert_eq!(week_to_review(date(2026, 12, 31)), date(2026, 12, 21));
        assert_eq!(week_to_review(date(2027, 1, 1)), date(2026, 12, 28));
    }
}
