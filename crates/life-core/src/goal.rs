use crate::health::is_about_the_body;
use crate::money::Book;
use crate::private::Private;
use crate::series::{self, Point, Series, days_between};
use crate::store::{Record, Store};
use crate::tracked::TRACKED;
use crate::vital::converted_for;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use serde_json::Value;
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
    #[serde(skip)]
    pub is_about_the_body: bool,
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

    pub fn days_late(&self) -> Option<i64> {
        self.per_week?;
        Some(days_between(self.due, self.reaches_on?))
    }

    pub fn is_reached(&self) -> bool {
        self.progress >= 1.0
    }

    fn share_of(&self, value: f64) -> f64 {
        (value - self.start) / (self.target - self.start)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reached {
    pub goal: GoalNow,
    pub on: Date,
}

pub(crate) fn is_health(store: &Store, measure: &str, unit: &str) -> bool {
    is_about_the_body(measure, unit) || store.record(TRACKED, measure).is_some()
}

fn in_state<'a>(store: &'a Store, state: &'a str) -> impl Iterator<Item = (&'a Record, GoalRecord)> {
    let goals = store.records("goal").filter_map(|record| Some((record, record.read::<GoalRecord>()?)));
    goals.filter(move |(_, goal)| goal.state == state)
}

pub fn private_ones(
    store: &Store,
    measures: &BTreeMap<String, Series>,
    book: &Book,
) -> BTreeMap<String, Private> {
    let private = |record: &Record| {
        let measure = record.fields.get("measure")?.as_str()?;
        let follows_money = !measures.contains_key(measure) && book.is_a_measure(measure);
        let kind = match follows_money {
            true => Private::Money,
            false => {
                let unit = record.fields.get("unit").and_then(Value::as_str).unwrap_or_default();
                is_health(store, measure, unit).then_some(Private::Health)?
            }
        };
        Some((record.reference.clone(), kind))
    };
    store.records("goal").filter_map(private).collect()
}

pub fn reached(store: &Store, measures: &BTreeMap<String, Series>, book: &Book, today: Date) -> Vec<Reached> {
    let closed = |(record, goal): (&Record, GoalRecord)| {
        let mut goal = describe(store, &record.reference, goal, measures, book, today);
        let day_of_target = goal.points.iter().find(|(_, value)| goal.share_of(*value) >= 1.0);
        let on = day_of_target
            .map(|(day, _)| *day)
            .or(record.state_changed.as_ref().unwrap_or(&record.changed).day())
            .unwrap_or(today)
            .min(today);
        goal.points.retain(|(day, _)| *day <= on);
        goal.current = goal.points.last().map_or(goal.target, |(_, value)| *value);
        goal.progress = 1.0;
        Reached { goal, on }
    };
    let mut goals: Vec<Reached> = in_state(store, "reached").map(closed).collect();
    goals.sort_by(|one, other| other.on.cmp(&one.on).then_with(|| one.goal.title.cmp(&other.goal.title)));
    goals
}

pub fn active(store: &Store, measures: &BTreeMap<String, Series>, book: &Book, today: Date) -> Vec<GoalNow> {
    let now = |(record, goal): (&Record, GoalRecord)| {
        describe(store, &record.reference, goal, measures, book, today)
    };
    let mut goals: Vec<GoalNow> = in_state(store, "active").map(now).collect();
    goals.sort_by(|left, right| left.due.cmp(&right.due).then_with(|| left.title.cmp(&right.title)));
    goals
}

fn describe(
    store: &Store,
    reference: &str,
    goal: GoalRecord,
    measures: &BTreeMap<String, Series>,
    book: &Book,
    today: Date,
) -> GoalNow {
    let own = measures.get(&goal.measure).map(|series| {
        let units = series.unit.as_deref().zip(goal.unit.as_deref());
        let in_unit = |value| {
            units.and_then(|(own, wanted)| converted_for(&goal.measure, value, own, wanted)).unwrap_or(value)
        };
        series.until(today).map(|(day, value)| (day, in_unit(value))).collect::<Vec<Point>>()
    });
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
        is_about_the_body: is_health(store, &goal.measure, goal.unit.as_deref().unwrap_or_default()),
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
