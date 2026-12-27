use crate::money::Book;
use crate::series::{self, Point, Series, days_between};
use crate::store::Store;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const ON_TRACK_MARGIN: f64 = 0.05;

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct GoalRecord {
    title: String,
    measure: String,
    start: f64,
    target: f64,
    begin: Date,
    due: Date,
    state: String,
    unit: Option<String>,
    why: Option<String>,
    plan: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GoalNow {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub measure: String,
    pub unit: String,
    pub start: f64,
    pub target: f64,
    pub current: f64,
    pub progress: f64,
    pub expected: f64,
    pub days_left: i64,
    pub per_week: Option<f64>,
    pub needed_per_week: f64,
    pub reaches_on: Option<Date>,
    pub follows_money: bool,
    pub why: Option<String>,
    pub plan: Option<String>,
    pub begin: Date,
    pub due: Date,
    pub points: Vec<Point>,
}

impl GoalNow {
    pub fn on_track(&self) -> bool {
        self.progress + ON_TRACK_MARGIN >= self.expected
    }

    pub fn is_reached(&self) -> bool {
        self.progress >= 1.0
    }
}

pub fn active(store: &Store, measures: &BTreeMap<String, Series>, book: &Book, today: Date) -> Vec<GoalNow> {
    let mut goals: Vec<GoalNow> = store
        .records("goal")
        .filter_map(|record| Some((&record.reference, record.read::<GoalRecord>()?)))
        .filter(|(_, goal)| goal.state == "active")
        .map(|(reference, goal)| describe(reference, goal, measures, book, today))
        .collect();
    goals.sort_by(|left, right| left.due.cmp(&right.due).then_with(|| left.title.cmp(&right.title)));
    goals
}

fn describe(
    reference: &str,
    goal: GoalRecord,
    measures: &BTreeMap<String, Series>,
    book: &Book,
    today: Date,
) -> GoalNow {
    let own = measures.get(&goal.measure).map(|series| series.until(today).collect::<Vec<Point>>());
    let from_money = if own.is_none() { book.values_of(&goal.measure, today) } else { None };
    let follows_money = from_money.is_some();
    let money_unit = from_money.as_ref().map(|(currency, _)| currency.clone());
    let mut points = own.or(from_money.map(|(_, points)| points)).unwrap_or_default();
    points.retain(|(day, _)| *day >= goal.begin);
    let current = points.last().map_or(goal.start, |(_, value)| *value);
    let whole = days_between(goal.begin, goal.due).max(1) as f64;
    let days_left = days_between(today, goal.due);
    let mut from_start = vec![(goal.begin, goal.start)];
    from_start.extend(points.iter().filter(|(day, _)| *day > goal.begin));
    let per_week = series::per_week(&from_start, today);
    GoalNow {
        reference: reference.to_owned(),
        progress: ((current - goal.start) / (goal.target - goal.start)).clamp(0.0, 1.0),
        expected: (days_between(goal.begin, today) as f64 / whole).clamp(0.0, 1.0),
        days_left,
        needed_per_week: (goal.target - current) / days_left.max(1) as f64 * 7.0,
        reaches_on: per_week.and_then(|pace| series::reaches_on(current, goal.target, pace, today)),
        per_week,
        follows_money,
        title: goal.title,
        measure: goal.measure,
        unit: goal.unit.or(money_unit).unwrap_or_default(),
        start: goal.start,
        target: goal.target,
        current,
        why: goal.why,
        plan: goal.plan,
        begin: goal.begin,
        due: goal.due,
        points,
    }
}
