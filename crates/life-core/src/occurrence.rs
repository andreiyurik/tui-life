use crate::error::{Error, Result};
use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::project;
use crate::repeat::Repeat;
use crate::store::{Record, Store};
use crate::today::{Entry, EntryState, EntryType};
use jiff::civil::Date;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

const FOLLOWING: &str = "-from-";
const ONLY_FOR_THE_SERIES: &[&str] = &["repeat", "snooze", "month"];

#[derive(Clone, Debug, PartialEq)]
pub struct Course {
    first: Date,
    rule: Repeat,
    apart: BTreeSet<Date>,
}

pub fn occurrence_ref(series: &str, day: Date) -> String {
    format!("{series}/{day}")
}

pub fn series_and_day(reference: &str) -> Option<(&str, Date)> {
    let (series, day) = reference.rsplit_once('/')?;
    let day = day.parse().ok().filter(|_| day.len() == 10)?;
    (!series.is_empty()).then_some((series, day))
}

pub(crate) fn following_ref(series: &str, day: Date) -> String {
    format!("{}{FOLLOWING}{day}", series.split(FOLLOWING).next().unwrap_or(series))
}

pub fn origin(reference: &str) -> Option<&str> {
    let one_date = series_and_day(reference).map(|(series, _)| series);
    one_date.or_else(|| reference.split_once(FOLLOWING).map(|(series, _)| series))
}

pub(crate) fn settle(entries: Vec<Entry>, today: Date) -> Vec<Entry> {
    let repeating: BTreeSet<String> =
        entries.iter().filter(|entry| entry.repeat.is_some()).map(|entry| entry.reference.clone()).collect();
    let mut apart: BTreeMap<String, BTreeSet<Date>> = BTreeMap::new();
    for entry in &entries {
        if let Some((series, day)) =
            series_and_day(&entry.reference).filter(|(series, _)| repeating.contains(*series))
        {
            apart.entry(series.to_owned()).or_default().insert(day);
        }
    }
    let settled = |mut entry: Entry| {
        if let Some((series, _)) =
            series_and_day(&entry.reference).filter(|(series, _)| repeating.contains(*series))
        {
            entry.series = Some(series.to_owned());
        }
        if entry.state != EntryState::Open {
            return Some(entry);
        }
        let (Some(rule), Some(first)) = (entry.repeat.clone(), entry.day) else { return Some(entry) };
        let course = Course { first, rule, apart: apart.remove(&entry.reference).unwrap_or_default() };
        let (passed, day) = course.current(entry.entry_type, today)?;
        entry.day = Some(day);
        entry.repeat = Some(course.rule.after_times(passed));
        entry.course = Some(course);
        Some(entry)
    };
    entries.into_iter().filter_map(settled).collect()
}

impl Course {
    fn free_dates(&self) -> impl Iterator<Item = (usize, Date)> {
        self.rule.dates(self.first).enumerate().filter(|(_, day)| !self.apart.contains(day))
    }

    fn current(&self, entry_type: EntryType, today: Date) -> Option<(usize, Date)> {
        if entry_type != EntryType::Event {
            return self.free_dates().next();
        }
        let ahead = self.free_dates().find(|(_, day)| *day >= today);
        ahead.or_else(|| self.free_dates().last())
    }
}

impl Entry {
    pub fn has_passed_before(&self) -> bool {
        self.course.as_ref().is_some_and(|course| Some(course.first) != self.day)
    }

    pub(crate) fn first_day(&self) -> Option<Date> {
        self.course.as_ref().map(|course| course.first).or(self.day)
    }

    pub(crate) fn dates_between(&self, from: Date, to: Date) -> Vec<Date> {
        let (Some(course), Some(current)) = (&self.course, self.day) else { return Vec::new() };
        let is_event = self.entry_type == EntryType::Event;
        if course.rule.is_after_finishing() && !is_event {
            return Vec::new();
        }
        let dates = course.free_dates().map(|(_, day)| day);
        dates
            .skip_while(|day| *day < from)
            .take_while(|day| *day <= to)
            .filter(|day| if is_event { *day != current } else { *day > current })
            .collect()
    }

    pub fn other_days(&self, from: Date, to: Date, today: Date) -> Vec<Date> {
        let mut days = self.dates_between(from, to);
        days.retain(|day| self.entry_type == EntryType::Event || *day > today);
        days
    }

    pub fn occurrence_on(&self, day: Date, today: Date) -> Entry {
        Entry {
            reference: occurrence_ref(&self.reference, day),
            series: Some(self.reference.clone()),
            day: Some(day),
            expected: day > today,
            repeat: None,
            course: None,
            snooze: None,
            subtasks: Vec::new(),
            ..self.clone()
        }
    }
}

pub(crate) struct Spelled {
    pub change: Change,
    pub is_asked: bool,
}

pub(crate) fn spelled_out(store: &Store, changes: Vec<Change>) -> Result<Vec<Spelled>> {
    let mut spelled = Vec::with_capacity(changes.len());
    let as_asked = |change: Change| Spelled { change, is_asked: true };
    let mut created = BTreeSet::new();
    for (change, is_asked) in project::with_clean_starts(store, changes) {
        let change = with_its_length(store, change);
        if !is_asked {
            spelled.push(Spelled { change, is_asked });
            continue;
        }
        let Change::Set { kind, reference: Some(reference), fields } = &change else {
            spelled.push(as_asked(change));
            continue;
        };
        if kind == "entry" && forgets_where_to_start(store.record("entry", reference), fields) {
            return Err(Error::invalid(
                "a repeating event with another \"repeat\" needs a \"day\" too: the date from which it counts",
            ));
        }
        let is_known = store.record("entry", reference).is_some() || created.contains(reference);
        let series =
            series_and_day(reference).filter(|_| kind == "entry" && !is_known).and_then(|(series, day)| {
                let series = store.record("entry", series)?;
                let repeat = Repeat::parse(series.fields.get("repeat")?.as_str()?)?;
                Some((series, day, repeat))
            });
        match series {
            Some((series, day, repeat)) => {
                let first = day_of(&series.fields);
                if !first.is_some_and(|first| repeat.falls_on(first, day)) {
                    return Err(Error::invalid(format!(
                        "entry \"{}\" has nothing on {day}: it repeats {repeat}, next on {}",
                        series.reference,
                        first.map(|day| day.to_string()).unwrap_or_default()
                    )));
                }
                let mut own = own_records(store, series, day, fields);
                let last = own.pop().map(as_asked);
                spelled.extend(own.into_iter().map(|change| Spelled { change, is_asked: false }));
                spelled.extend(last);
                created.insert(reference.clone());
            }
            None => spelled.push(as_asked(change)),
        }
    }
    Ok(spelled)
}

fn with_its_length(store: &Store, mut change: Change) -> Change {
    let Change::Set { kind, reference: Some(reference), fields } = &mut change else { return change };
    let Some(known) = store.record(kind, reference).map(|record| &record.fields) else { return change };
    if kind != "entry" || fields.contains_key("last_day") {
        return change;
    }
    let Some(last) = named_day(known, "last_day") else { return change };
    let first = named_day(known, "day").filter(|first| *first <= last && !known.contains_key("repeat"));
    let moved = match (first, fields.get("day")) {
        (Some(_), None) => return change,
        (Some(first), Some(_)) => named_day(fields, "day").map(|day| same_distance(last, first, day)),
        (None, _) => None,
    };
    fields.extend(fields! { "last_day": moved });
    change
}

fn forgets_where_to_start(record: Option<&Record>, wanted: &Fields) -> bool {
    let Some(known) = record.map(|record| &record.fields) else { return false };
    let is_event = known.get("type").and_then(Value::as_str) == Some("event");
    let rule = wanted.get("repeat").filter(|rule| !rule.is_null());
    let is_other_rule = rule.is_some_and(|rule| known.get("repeat").is_some_and(|known| known != rule));
    is_event && is_other_rule && !wanted.contains_key("day")
}

fn day_of(fields: &Fields) -> Option<Date> {
    named_day(fields, "day")
}

fn named_day(fields: &Fields, name: &str) -> Option<Date> {
    fields.get(name)?.as_str()?.parse().ok()
}

fn own_records(store: &Store, series: &Record, day: Date, wanted: &Fields) -> Vec<Change> {
    let reference = occurrence_ref(&series.reference, day);
    let is_current = day_of(&series.fields) == Some(day);
    let mut own = series.fields.clone();
    own.retain(|name, _| !ONLY_FOR_THE_SERIES.contains(&name.as_str()));
    own.extend(fields! { "day": day, "state": "open" });
    let mut changed = own.clone();
    changed.extend(wanted.clone());
    changed.retain(|_, value| !value.is_null());
    let state = changed.get("state").and_then(Value::as_str).unwrap_or("open").to_owned();
    let mut changes = Vec::new();
    if state != "dropped" {
        let is_inside = |record: &&Record| {
            record.fields.get("parent").and_then(Value::as_str) == Some(&series.reference)
                && record.fields.get("state").and_then(Value::as_str) != Some("dropped")
        };
        for subtask in store.records("entry").filter(is_inside) {
            let mut fields = subtask.fields.clone();
            fields.retain(|name, _| !ONLY_FOR_THE_SERIES.contains(&name.as_str()));
            fields.extend(fields! { "parent": reference });
            if state == "done" || !is_current {
                fields.extend(fields! { "state": state });
            }
            for name in ["day", "last_day"] {
                if let (Some(planned), Some(first)) = (named_day(&fields, name), day_of(&series.fields)) {
                    fields.insert(name.to_owned(), json!(same_distance(planned, first, day)));
                }
            }
            changes.push(Change::set("entry", occurrence_ref(&subtask.reference, day), fields));
        }
    }
    let is_moved = state == "open" && changed.get("day") != own.get("day");
    if is_moved {
        changes.push(Change::set("entry", &reference, own));
        changes.push(Change::set("entry", &reference, wanted.clone()));
    } else {
        changes.push(Change::set("entry", &reference, changed));
    }
    changes
}

pub(crate) fn same_distance(planned: Date, before: Date, after: Date) -> Date {
    planned.checked_add(after - before).unwrap_or(after)
}
