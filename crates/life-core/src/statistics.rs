use crate::event::Value;
use crate::focus::{self, Period, Sum};
use crate::habit::{HabitDay, HabitToday};
use crate::occurrence::series_and_day;
use crate::series::days_between;
use crate::snapshot::Snapshot;
use crate::store::{Record, Store};
use crate::tasks::{INBOX, Tasks};
use crate::today::Priority;
use jiff::civil::{Date, DateTime, Time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use serde::Serialize;
use std::collections::BTreeMap;

const NO_PRIORITY: &str = "No priority";
const DAYS_IN_A_WEEK: f64 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Punctual {
    #[serde(rename = "on time")]
    OnTime,
    #[serde(rename = "late")]
    Late,
    #[serde(rename = "without a date")]
    WithoutADate,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FinishedTask {
    #[serde(rename = "ref")]
    pub reference: String,
    pub text: String,
    pub day: Date,
    pub was: Punctual,
    #[serde(skip)]
    pub days_late: i64,
    #[serde(skip)]
    at: DateTime,
    #[serde(skip)]
    list: Option<(String, String)>,
    #[serde(skip)]
    tags: Vec<String>,
    #[serde(skip)]
    priority: Option<Priority>,
}

fn planned_until(text: &str) -> Option<Date> {
    text.parse().ok().or_else(|| Some(format!("{text}-01").parse::<Date>().ok()?.last_of_month()))
}

impl FinishedTask {
    pub fn is_in(&self, list: &str) -> bool {
        self.list.as_ref().is_some_and(|(_, reference)| reference == list)
    }

    fn read(record: &Record, tasks: &Tasks, zone: &TimeZone) -> Option<Self> {
        let finished = record.finished.as_ref()?;
        let text = |name: &str| record.fields.get(name).and_then(Value::as_str);
        if text("type") != Some("task") || record.fields.contains_key("parent") {
            return None;
        }
        let written = Timestamp::from_millisecond(finished.at.millis).ok()?.to_zoned(zone.clone()).datetime();
        let own_day = || text("day")?.parse::<Date>().ok().filter(|day| *day < written.date());
        let occurrence = series_and_day(&record.reference).map(|(_, day)| day);
        let named_day = match occurrence {
            Some(planned) if finished.was_new => own_day().filter(|day| *day != planned),
            None if finished.was_new => own_day(),
            _ => None,
        };
        let at = named_day.map_or(written, |day| day.to_datetime(Time::midnight()));
        let planned = match occurrence {
            Some(planned) if finished.was_new => Some(planned),
            _ => finished.was_planned.as_deref().and_then(planned_until),
        };
        let list = text("list").and_then(|list| tasks.list(list));
        let tags = record.fields.get("tags").and_then(Value::as_array);
        Some(Self {
            reference: record.reference.clone(),
            text: text("text").unwrap_or_default().to_owned(),
            day: at.date(),
            days_late: planned.map_or(0, |planned| days_between(planned, at.date()).max(0)),
            was: match planned {
                None => Punctual::WithoutADate,
                Some(planned) if at.date() <= planned => Punctual::OnTime,
                Some(_) => Punctual::Late,
            },
            at,
            list: list.map(|list| (list.title.clone(), list.reference.clone())),
            tags: tags.into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect(),
            priority: record
                .fields
                .get("priority")
                .and_then(|priority| serde_json::from_value(priority.clone()).ok()),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Finishes {
    tasks: Vec<FinishedTask>,
    places: BTreeMap<String, usize>,
}

impl Finishes {
    pub fn of(store: &Store, tasks: &Tasks, zone: &TimeZone) -> Self {
        let read = |record: &Record| FinishedTask::read(record, tasks, zone);
        let mut finished: Vec<FinishedTask> = store.records("entry").filter_map(read).collect();
        finished.sort_by(|one, other| (one.at, &one.reference).cmp(&(other.at, &other.reference)));
        let places = finished.iter().enumerate().map(|(at, task)| (task.reference.clone(), at)).collect();
        Self { tasks: finished, places }
    }

    pub fn of_task(&self, reference: &str) -> Option<&FinishedTask> {
        self.tasks.get(*self.places.get(reference)?)
    }

    pub fn between(&self, first: Date, last: Date) -> &[FinishedTask] {
        let from = self.tasks.partition_point(|task| task.day < first);
        let to = self.tasks.partition_point(|task| task.day <= last);
        &self.tasks[from..to.max(from)]
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Counted {
    pub title: String,
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    pub count: usize,
}

fn counted(names: impl Iterator<Item = (String, Option<String>)>) -> Vec<Counted> {
    let mut counts: BTreeMap<(String, Option<String>), usize> = BTreeMap::new();
    for name in names {
        *counts.entry(name).or_default() += 1;
    }
    let mut counts: Vec<Counted> =
        counts.into_iter().map(|((title, reference), count)| Counted { title, reference, count }).collect();
    counts.sort_by(|one, other| (other.count, &one.title).cmp(&(one.count, &other.title)));
    counts
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TasksSeen {
    pub finished: usize,
    pub finished_before: usize,
    pub on_time: usize,
    pub late: usize,
    pub without_a_date: usize,
    pub lists: Vec<Counted>,
    pub tags: Vec<Counted>,
    pub priorities: Vec<Counted>,
    #[serde(skip)]
    pub bars: Vec<(Date, usize)>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HabitSeen {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub days_done: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days_asked: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount: Option<String>,
    #[serde(skip)]
    pub days: Vec<HabitDay>,
}

impl HabitSeen {
    pub fn is_kept(&self) -> bool {
        self.days_asked.is_some_and(|asked| self.days_done >= asked)
    }

    fn of(habit: &HabitToday, period: Period, (first, last): (Date, Date), today: Date) -> Option<Self> {
        let days: Vec<HabitDay> = habit.days.range(first..=last).map(|(_, day)| *day).collect();
        let days_done = days.iter().filter(|day| day.is_done()).count();
        let days_asked = habit.is_active().then(|| asked(habit, period, (first, last), today)).flatten();
        if days.is_empty() && days_asked.is_none_or(|asked| asked == 0) {
            return None;
        }
        let amount =
            habit.daily.as_ref().map(|daily| daily.told_part(days.iter().map(|day| day.amount).sum()));
        Some(Self {
            reference: habit.reference.clone(),
            title: habit.title.clone(),
            days_done,
            days_asked,
            amount,
            days,
        })
    }
}

fn asked(habit: &HabitToday, period: Period, (first, last): (Date, Date), today: Date) -> Option<usize> {
    let since = habit.days.keys().next().copied().map_or(habit.since, |day| day.min(habit.since));
    if since > last || first > today {
        return None;
    }
    if period == Period::Day {
        return (habit.per_week >= DAYS_IN_A_WEEK).then_some(1);
    }
    let from = first.max(since);
    if period == Period::Week && from == first {
        return Some(habit.per_week.round() as usize);
    }
    let is_waiting = last >= today && !habit.done_today;
    let until = if is_waiting { today.yesterday().unwrap_or(today) } else { last.min(today) };
    let days = crate::series::days_between(from, until) + 1;
    Some((habit.per_week * days.max(0) as f64 / DAYS_IN_A_WEEK).round() as usize)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Statistics {
    pub period: Period,
    pub first: Date,
    pub last: Date,
    pub is_compared_by_now: bool,
    pub tasks: TasksSeen,
    pub habits: Vec<HabitSeen>,
    pub focus: focus::Statistics,
}

impl Statistics {
    pub fn of(snapshot: &Snapshot, period: Period, day: Date, now: DateTime) -> Self {
        let focus = snapshot.focus.statistics(period, day, now);
        let (first, last, today) = (focus.first, focus.last, snapshot.today.day);
        let habits = snapshot.today.habits.iter().chain(&snapshot.today.resting);
        let habits = habits.filter_map(|habit| HabitSeen::of(habit, period, (first, last), today)).collect();
        Self {
            period,
            first,
            last,
            is_compared_by_now: focus.is_compared_by_now,
            tasks: tasks_seen(&snapshot.finishes, &focus, now),
            habits,
            focus,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.tasks.finished == 0
            && self.focus.total == Sum::default()
            && self.habits.iter().all(|habit| habit.days.is_empty())
    }

    pub fn days_kept(&self) -> Option<(usize, usize)> {
        let asked = self.habits.iter().filter_map(|habit| Some((habit.days_done, habit.days_asked?)));
        let sum = asked.fold((0, 0), |sum, (done, asked)| (sum.0 + done.min(asked), sum.1 + asked));
        (sum.1 > 0).then_some(sum)
    }
}

fn tasks_seen(finishes: &Finishes, focus: &focus::Statistics, now: DateTime) -> TasksSeen {
    let (period, first, last) = (focus.period, focus.first, focus.last);
    let tasks = finishes.between(first, last);
    let first_before = period.step(first, -1);
    let passed = first.to_datetime(Time::midnight()).duration_until(now);
    let until = first_before.to_datetime(Time::midnight()).saturating_add(passed);
    let before = finishes.between(first_before, first.saturating_sub(1.day())).iter();
    let count = |was: Punctual| tasks.iter().filter(|task| task.was == was).count();
    let bars = focus.bars.iter().map(|(from, _)| {
        let to = if period == Period::Year { from.last_of_month() } else { *from };
        (*from, finishes.between(*from, to).len())
    });
    let mut priorities: Vec<Counted> = Priority::ALL
        .into_iter()
        .map(Some)
        .chain([None])
        .map(|priority| Counted {
            title: priority
                .map_or(NO_PRIORITY.to_owned(), |priority| crate::money::capitalized(priority.name())),
            reference: None,
            count: tasks.iter().filter(|task| task.priority == priority).count(),
        })
        .collect();
    priorities.retain(|priority| priority.count > 0);
    if priorities.iter().all(|priority| priority.title == NO_PRIORITY) {
        priorities.clear();
    }
    TasksSeen {
        finished: tasks.len(),
        finished_before: before.filter(|task| !focus.is_compared_by_now || task.at < until).count(),
        on_time: count(Punctual::OnTime),
        late: count(Punctual::Late),
        without_a_date: count(Punctual::WithoutADate),
        lists: counted(tasks.iter().map(|task| match &task.list {
            Some((title, reference)) => (title.clone(), Some(reference.clone())),
            None => (INBOX.to_owned(), None),
        })),
        tags: counted(tasks.iter().flat_map(|task| {
            let told = |tag: &String| (format!("#{tag}"), Some(tag.clone()));
            task.tags.iter().map(told)
        })),
        priorities,
        bars: bars.collect(),
    }
}
