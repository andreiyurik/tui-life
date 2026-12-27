use crate::focus::{Focus, Sum};
use crate::goal::GoalNow;
use crate::library::{ItemState, Library};
use crate::money::{Book, TransactionType};
use crate::series::Series;
use crate::store::{Record, Store};
use crate::today::{Entry, EntryState, EntryType, HabitToday};
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ReviewNote {
    pub week: Date,
    pub went_well: Option<String>,
    pub change: Option<String>,
    pub focus: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HabitWeek {
    pub title: String,
    pub done: usize,
    pub per_week: f64,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GoalWeek {
    pub title: String,
    pub unit: String,
    pub before: f64,
    pub after: f64,
    pub on_track: bool,
    pub is_progress: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Review {
    pub week: Date,
    pub last_day: Date,
    pub tasks_by_day: Vec<(Date, usize, usize)>,
    pub habits: Vec<HabitWeek>,
    pub goals: Vec<GoalWeek>,
    pub weight_change: Option<f64>,
    pub income: Decimal,
    pub spent: Decimal,
    pub currency: String,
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
    pub goals: &'a [GoalNow],
    pub habits: &'a [HabitToday],
    pub library: &'a Library,
    pub focus: &'a Focus,
}

impl Review {
    pub fn of(sources: &Sources<'_>, today: Date) -> Self {
        let Sources { store, entries, measures, book, goals, habits, library, focus } = sources;
        let week = week_to_review(today);
        let last_day = week.saturating_add(6.days());
        let in_week = |day: Date| day >= week && day <= last_day;
        let mut tasks_by_day: Vec<(Date, usize, usize)> =
            week.series(1.day()).take(7).map(|day| (day, 0, 0)).collect();
        for entry in *entries {
            if entry.entry_type == EntryType::Task
                && entry.state != EntryState::Dropped
                && let Some(slot) =
                    tasks_by_day.iter_mut().find(|(day, _, _)| Some(*day) == entry.final_day())
            {
                slot.1 += usize::from(entry.state == EntryState::Done);
                slot.2 += 1;
            }
        }
        let flow = |wanted: TransactionType| -> Decimal {
            book.transactions
                .iter()
                .map(|(_, transaction)| transaction)
                .filter(|transaction| transaction.transaction_type == wanted && in_week(transaction.day))
                .filter_map(|transaction| {
                    book.convert(transaction.amount, &transaction.currency, &book.currency, transaction.day)
                })
                .sum()
        };
        let mut notes: Vec<ReviewNote> = store.records("review").filter_map(Record::read).collect();
        notes.sort_by_key(|note| std::cmp::Reverse(note.week));
        let note = notes.iter().find(|note| note.week == week).cloned();
        let has_history = entries.iter().any(|entry| {
            let days = entry.other_days(week, last_day, today).into_iter().chain(entry.day);
            days.into_iter().any(|day| day < today && in_week(day))
        });
        Self {
            week,
            last_day,
            tasks_by_day,
            habits: habits
                .iter()
                .map(|habit| HabitWeek {
                    title: habit.title.clone(),
                    done: habit.days.iter().filter(|day| in_week(**day)).count(),
                    per_week: habit.per_week,
                })
                .collect(),
            goals: goals.iter().map(|goal| goal_week(goal, week, last_day)).collect(),
            weight_change: measures.get("weight").and_then(|weight| {
                let before = weight.latest(week.yesterday().ok()?)?.1;
                let (day, after) = weight.latest(last_day.min(today))?;
                in_week(day).then_some(after - before)
            }),
            income: flow(TransactionType::Income),
            spent: flow(TransactionType::Expense),
            currency: book.currency.clone(),
            finished: library
                .in_state(ItemState::Done)
                .filter(|item| item.finished.is_some_and(in_week))
                .map(|item| item.title.clone())
                .collect(),
            focus: focus.sum(week, last_day),
            focus_before: focus.sum(week.saturating_sub(7.days()), week.saturating_sub(1.day())),
            is_due: note.is_none() && has_history,
            note,
            earlier: notes.into_iter().filter(|note| note.week < week).collect(),
        }
    }

    pub fn tasks_done_and_total(&self) -> (usize, usize) {
        self.tasks_by_day.iter().fold((0, 0), |(done, total), day| (done + day.1, total + day.2))
    }
}

pub fn week_to_review(today: Date) -> Date {
    let since_monday = i64::from(today.weekday().to_monday_zero_offset());
    let this_week = today.saturating_sub(since_monday.days());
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
