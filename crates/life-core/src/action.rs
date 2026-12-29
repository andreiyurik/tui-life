use crate::calendar::day_to_go;
use crate::error::{Error, Result};
use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::habit::{fill, undone};
use crate::hours::{clock_time, minute_in};
use crate::library::{Item, ItemState};
use crate::money::Bill;
use crate::occurrence::{following_ref, occurrence_ref, same_distance, series_and_day};
use crate::project::as_a_whole_move;
use crate::repeat::Repeat;
use crate::schema::{self, FieldType};
use crate::series::days_between;
use crate::store::{Record, Store};
use crate::today::{Entry, EntryState, EntryType, HabitToday, every_entry};
use jiff::civil::Date;
use std::ops::RangeBounds;

const MOST_CHECKED_ONE_BY_ONE: usize = 100;

pub fn on_day(day: Date) -> Fields {
    fields! { "day": day, "month": Value::Null }
}

fn finished_on(entry: &Entry, day: Date) -> Fields {
    let mut fields = on_day(day);
    if entry.last_day.is_some() {
        fields.extend(fields! { "last_day": Value::Null });
    }
    fields
}

pub fn finish_or_reopen(entry: &Entry, today: Date) -> Vec<Change> {
    if entry.entry_type == EntryType::Note || is_too_early(entry, today) {
        return Vec::new();
    }
    let done = entry.state != EntryState::Done;
    if let Some(changes) = finish_occurrence(entry, entry.day.unwrap_or(today).min(today), today) {
        return changes;
    }
    let mut fields = fields! { "state": if done { "done" } else { "open" } };
    let is_only_a_step = !entry.stands_alone();
    if done && !is_only_a_step && entry.day.is_none_or(|planned| planned > today) {
        fields.extend(finished_on(entry, today));
    }
    let mut changes = if done { finish_subtasks(entry) } else { Vec::new() };
    changes.push(Change::set("entry", &entry.reference, fields));
    changes
}

pub fn is_too_early(entry: &Entry, today: Date) -> bool {
    let is_event_ahead = entry.entry_type == EntryType::Event && entry.day.is_some_and(|day| day > today);
    entry.expected || (entry.is_repeating() && is_event_ahead)
}

pub fn finish_leftover(entry: &Entry, today: Date) -> Vec<Change> {
    if let Some(changes) = finish_occurrence(entry, today, today) {
        return changes;
    }
    let mut fields = finished_on(entry, today);
    fields.extend(fields! { "state": "done" });
    let mut changes = finish_subtasks(entry);
    changes.push(Change::set("entry", &entry.reference, fields));
    changes
}

fn series_of(entry: &Entry) -> Option<(&Repeat, Date)> {
    entry.repeat.as_ref().zip(entry.day).filter(|_| entry.is_repeating())
}

fn finish_occurrence(entry: &Entry, finished: Date, today: Date) -> Option<Vec<Change>> {
    let (repeat, day) = series_of(entry)?;
    let done = Change::set("entry", occurrence_ref(&entry.reference, day), fields! { "state": "done" });
    if entry.entry_type == EntryType::Event {
        return Some(vec![done]);
    }
    let next = repeat.after_finishing(day, finished, today)?;
    let mut changes = vec![done];
    if let Some(Change::Set { fields, .. }) = changes.first_mut().filter(|_| finished != day) {
        fields.extend(fields! { "day": finished });
    }
    changes.extend(move_on(entry, day, next));
    Some(changes)
}

fn move_on(entry: &Entry, day: Date, (next, repeat): (Date, Repeat)) -> Vec<Change> {
    let mut changes = Vec::new();
    for subtask in &entry.subtasks {
        let mut fields = Fields::new();
        if subtask.state != EntryState::Open {
            fields.extend(fields! { "state": "open" });
        }
        if let Some(planned) = subtask.day {
            fields.extend(fields! { "day": same_distance(planned, day, next) });
        }
        if !fields.is_empty() {
            changes.push(Change::set("entry", &subtask.reference, fields));
        }
    }
    let mut fields = fields! { "day": next };
    if entry.repeat.as_ref() != Some(&repeat) {
        fields.extend(fields! { "repeat": repeat });
    }
    if entry.snooze.is_some() {
        fields.extend(fields! { "snooze": Value::Null });
    }
    if entry.top {
        fields.extend(fields! { "top": false });
    }
    changes.push(Change::set("entry", &entry.reference, fields));
    changes
}

pub fn skip(entry: &Entry, today: Date) -> Vec<Change> {
    let dropped = |reference: &str| vec![Change::set("entry", reference, fields! { "state": "dropped" })];
    match series_of(entry) {
        Some((_, day)) if entry.entry_type == EntryType::Event => {
            dropped(&occurrence_ref(&entry.reference, day))
        }
        Some((repeat, day)) => match repeat.after_skipping(day, today) {
            Some(next) => move_on(entry, day, next),
            None => dropped(&entry.reference),
        },
        None if entry.series.is_some() && entry.state == EntryState::Open => dropped(&entry.reference),
        None => Vec::new(),
    }
}

pub fn move_this_one(entry: &Entry, to: Date, today: Date) -> Vec<Change> {
    let here = || vec![Change::set("entry", &entry.reference, on_day(to))];
    let Some((repeat, day)) = series_of(entry) else { return here() };
    if to == day {
        return Vec::new();
    }
    let is_event = entry.entry_type == EntryType::Event;
    if to > day && repeat.falls_on(day, to) {
        return if is_event { skip(entry, today) } else { here() };
    }
    if repeat.is_after_finishing() && !is_event {
        return here();
    }
    change_this_one(entry, fields! { "day": to }, today)
}

pub fn change_this_one(entry: &Entry, mut fields: Fields, today: Date) -> Vec<Change> {
    let Some((repeat, day)) = series_of(entry) else {
        return vec![Change::set("entry", &entry.reference, fields)];
    };
    let own = occurrence_ref(&entry.reference, day);
    if entry.entry_type == EntryType::Event {
        return vec![Change::set("entry", own, fields)];
    }
    match repeat.after_skipping(day, today) {
        Some(next) => {
            std::iter::once(Change::set("entry", own, fields)).chain(move_on(entry, day, next)).collect()
        }
        None => {
            fields.extend(fields! { "repeat": Value::Null });
            vec![Change::set("entry", &entry.reference, fields)]
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    pub day: Date,
    pub last_day: Option<Date>,
    pub minute: Option<u32>,
    pub minutes: Option<u32>,
}

impl When {
    pub fn of(entry: &Entry) -> Option<Self> {
        let minute = entry.time.as_deref().and_then(minute_in);
        Some(Self { day: entry.day?, last_day: entry.last_day, minute, minutes: entry.minutes })
    }

    fn differing_from(self, entry: &Entry) -> Fields {
        let mut fields = Fields::new();
        if entry.day != Some(self.day) {
            fields.extend(on_day(self.day));
        }
        let own_length = entry.day.zip(entry.last_day).map(|(day, last)| days_between(day, last));
        let length = self.last_day.map(|last| days_between(self.day, last));
        if own_length != length {
            fields.extend(fields! { "last_day": self.last_day });
        }
        if entry.time.as_deref().and_then(minute_in) != self.minute {
            fields.extend(fields! { "time": self.minute.map(clock_time) });
        }
        if entry.minutes != self.minutes {
            fields.extend(fields! { "minutes": self.minutes });
        }
        fields
    }
}

pub fn put_this_one(entry: &Entry, when: When, today: Date) -> Vec<Change> {
    let fields = when.differing_from(entry);
    match () {
        () if fields.is_empty() => Vec::new(),
        () if fields == on_day(when.day) => move_this_one(entry, when.day, today),
        () => change_this_one(entry, fields, today),
    }
}

pub fn put_every_one(store: &Store, series: &Entry, one: &Entry, when: When) -> Vec<Change> {
    let mut fields = when.differing_from(one);
    if let Some((from, day)) = one.day.zip(series.day).filter(|_| fields.contains_key("day")) {
        fields.extend(on_day(same_distance(day, from, when.day)));
    }
    if fields.is_empty() { Vec::new() } else { change_every_one(store, series, fields) }
}

pub fn without_a_day(entry: &Entry) -> Vec<Change> {
    if entry.comes_from_a_series() {
        return Vec::new();
    }
    let nothing = Value::Null;
    let mut fields = fields! { "day": nothing, "month": nothing };
    if entry.time.is_some() {
        fields.extend(fields! { "time": nothing });
    }
    vec![Change::set("entry", &entry.reference, fields)]
}

pub fn move_every_one(store: &Store, series: &Entry, from: Date, to: Date) -> Vec<Change> {
    let Some((_, day)) = series_of(series).filter(|_| from != to) else { return Vec::new() };
    change_every_one(store, series, on_day(same_distance(day, from, to)))
}

pub fn change_every_one(store: &Store, series: &Entry, mut fields: Fields) -> Vec<Change> {
    let has_other_dates = fields.contains_key("day") || fields.contains_key("repeat");
    let Some((repeat, day)) = series_of(series).filter(|_| has_other_dates) else {
        return vec![Change::set("entry", &series.reference, fields)];
    };
    let named = |name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
    let (wanted_day, wanted_rule) = (named("day"), named("repeat"));
    if !fields.contains_key("repeat")
        && let Some(wanted) = wanted_day.and_then(|wanted| wanted.parse().ok())
    {
        fields.extend(fields! { "repeat": repeat.shifted(day, wanted) });
    }
    if !fields.contains_key("day") {
        let rule = wanted_rule.and_then(|rule| Repeat::parse(&rule));
        fields.extend(fields! { "day": rule.map_or(day, |rule| rule.first_on_or_after(day)) });
    }
    if series.snooze.is_some() {
        fields.extend(fields! { "snooze": Value::Null });
    }
    let wanted = fields.get("day").and_then(Value::as_str).and_then(|wanted| wanted.parse().ok());
    let wanted: Date = wanted.unwrap_or(day);
    let mut changes = changed_ones_ahead(store, &series.reference, wanted.min(day)..day);
    let keeps_its_past = series.entry_type == EntryType::Event && series.has_passed_before();
    let Some(record) = store.record("entry", &series.reference).filter(|_| keeps_its_past) else {
        changes.extend(changed_ones_ahead(store, &series.reference, day..));
        changes.push(Change::set("entry", &series.reference, fields));
        return changes;
    };
    let mut following = record.fields.clone();
    following.extend(fields! { "repeat": repeat });
    following.extend(fields);
    following.retain(|_, value| !value.is_null());
    changes.extend(stop(store, series));
    changes.push(Change::set("entry", following_ref(&series.reference, day), following));
    changes
}

fn changed_ones_ahead(store: &Store, series: &str, days: impl RangeBounds<Date>) -> Vec<Change> {
    let is_open = |record: &&Record| record.fields.get("state").and_then(Value::as_str) == Some("open");
    let is_ahead = |record: &&Record| {
        series_and_day(&record.reference).is_some_and(|(name, day)| name == series && days.contains(&day))
    };
    let changed = store.records("entry").filter(is_open).filter(is_ahead);
    changed.map(|record| Change::set("entry", &record.reference, fields! { "state": "dropped" })).collect()
}

pub fn stop(store: &Store, series: &Entry) -> Vec<Change> {
    let mut changes = match series_of(series) {
        Some((_, day)) => changed_ones_ahead(store, &series.reference, day..),
        None => Vec::new(),
    };
    let past =
        series_of(series).filter(|_| series.entry_type == EntryType::Event && series.has_passed_before());
    let fields = match past.and_then(|(repeat, day)| Some(repeat.until(day.yesterday().ok()?))) {
        Some(until) => fields! { "repeat": until, "day": series.first_day() },
        None => fields! { "state": "dropped" },
    };
    changes.push(Change::set("entry", &series.reference, fields));
    changes
}

pub fn let_go(store: &Store, entry: &Entry) -> Vec<Change> {
    if entry.is_repeating() {
        return stop(store, entry);
    }
    let open = entry.subtasks.iter().filter(|subtask| subtask.is_open_task());
    let all = open.chain([entry]);
    all.map(|one| Change::set("entry", &one.reference, fields! { "state": "dropped" })).collect()
}

struct Usual {
    kind: &'static str,
    values: &'static [(&'static str, &'static str)],
    today: &'static [&'static str],
}

const USUAL_WHEN_NEW: &[Usual] = &[
    Usual { kind: "entry", values: &[("state", "open"), ("type", "task")], today: &[] },
    Usual { kind: "goal", values: &[("state", "active")], today: &["begin"] },
    Usual { kind: "big_goal", values: &[("state", "active")], today: &["begin"] },
    Usual { kind: "milestone", values: &[("state", "open")], today: &[] },
    Usual { kind: "habit", values: &[("state", "active")], today: &["since"] },
    Usual { kind: "list", values: &[("state", "active")], today: &[] },
    Usual { kind: "countdown", values: &[("state", "active")], today: &[] },
    Usual { kind: "item", values: &[("state", "want")], today: &["added"] },
];

fn with_usual_values(change: Change, today: Date) -> Change {
    let Change::Set { kind, reference, mut fields } = change else { return change };
    for field in schema::kind(&kind).map_or(&[][..], |kind| kind.fields) {
        let Some(Value::String(text)) = fields.get(field.name) else { continue };
        let read = match field.field_type {
            FieldType::Day if text.starts_with(char::is_alphabetic) => {
                day_to_go(text, today, today).map(|day| day.to_string())
            }
            FieldType::ClockTime => {
                minute_in(&format!("0{text}")).filter(|_| text.len() == 4).map(clock_time)
            }
            _ => None,
        };
        if let Some(read) = read {
            fields.insert(field.name.to_owned(), Value::String(read));
        }
    }
    let usual = USUAL_WHEN_NEW.iter().find(|usual| reference.is_none() && usual.kind == kind);
    if let Some(Usual { values, today: days, .. }) = usual {
        for (name, value) in *values {
            fields.entry((*name).to_owned()).or_insert_with(|| Value::String((*value).to_owned()));
        }
        for name in *days {
            fields.entry((*name).to_owned()).or_insert_with(|| Value::String(today.to_string()));
        }
    }
    Change::Set { kind, reference, fields }
}

pub fn as_meant_or_told(store: &Store, given: Vec<Change>, today: Date) -> Result<Vec<Change>> {
    let given: Vec<Change> = given.into_iter().map(|change| with_usual_values(change, today)).collect();
    let meant = as_meant(store, given.clone(), today);
    let Err(Error::Invalid(problems)) = store.validate(&meant) else { return Ok(meant) };
    if given.len() < 2 || given.len() > MOST_CHECKED_ONE_BY_ONE {
        return Err(Error::Invalid(problems));
    }
    let seen: Vec<Vec<String>> = (1..=given.len())
        .map(|count| match store.validate(&as_meant(store, given[..count].to_vec(), today)) {
            Err(Error::Invalid(problems)) => problems,
            _ => Vec::new(),
        })
        .collect();
    let numbered = problems.into_iter().map(|problem| {
        let at = seen.iter().position(|seen| seen.contains(&problem));
        at.map_or_else(|| problem.clone(), |at| format!("change {}: {problem}", at + 1))
    });
    Err(Error::Invalid(numbered.collect()))
}

pub fn as_meant(store: &Store, changes: Vec<Change>, today: Date) -> Vec<Change> {
    let changes: Vec<Change> = changes.into_iter().map(|change| as_a_whole_move(store, change)).collect();
    let is_about_an_entry =
        |change: &Change| matches!(change, Change::Set { kind, reference: Some(_), .. } if kind == "entry");
    if !changes.iter().any(is_about_an_entry) {
        return changes;
    }
    let entries = every_entry(store, today);
    let find = |reference: &str| entries.iter().find(|entry| entry.reference == reference);
    let meant = |change: Change| {
        let Change::Set { reference: Some(reference), fields, .. } = &change else { return vec![change] };
        if !is_about_an_entry(&change) {
            return vec![change];
        }
        let finishes = fields.get("state").and_then(Value::as_str) == Some("done");
        if finishes && !fields.contains_key("repeat") {
            let current = find(reference).or_else(|| {
                let (series, day) = series_and_day(reference)?;
                find(series).filter(|series| series.day == Some(day))
            });
            return current.and_then(|series| finish_with(series, fields, today)).unwrap_or(vec![change]);
        }
        let has_other_dates = |series: &&Entry| {
            let is_event = series.entry_type == EntryType::Event;
            let has_other_dates = fields.contains_key("repeat") || (is_event && fields.contains_key("day"));
            has_other_dates && !fields.contains_key("state")
        };
        match find(reference).filter(|series| series.is_repeating()).filter(has_other_dates) {
            Some(series) => change_every_one(store, series, fields.clone()),
            None => vec![change],
        }
    };
    changes.into_iter().flat_map(meant).collect()
}

fn main_day(day: Option<Date>, today: Date) -> Option<Date> {
    day.map(|day| day.max(today))
}

struct Star {
    last_change: usize,
    day: Date,
    is_asked: bool,
    is_moved: bool,
}

fn stars_in(changes: &[Change], entries: &[Entry], today: Date) -> Vec<Star> {
    let named = |change: &Change| match change {
        Change::Set { kind, reference, .. } if kind == "entry" => Some(reference.clone()),
        _ => None,
    };
    let mut stars = Vec::new();
    for (at, change) in changes.iter().enumerate() {
        let Some(reference) = named(change) else { continue };
        let is_same = |other: &Change| reference.is_some() && named(other).as_ref() == Some(&reference);
        if changes[at + 1..].iter().any(is_same) {
            continue;
        }
        let mut fields = Fields::new();
        for earlier in changes[..at].iter().filter(|other| is_same(other)).chain([change]) {
            if let Change::Set { fields: written, .. } = earlier {
                fields.extend(written.clone());
            }
        }
        let own = entries.iter().find(|entry| Some(&entry.reference) == reference.as_ref());
        let is_asked = fields.get("top") == Some(&Value::Bool(true));
        let is_top = is_asked || (!fields.contains_key("top") && own.is_some_and(|own| own.top));
        let is_open = match fields.get("state").and_then(Value::as_str) {
            Some(state) => state == "open",
            None => own.is_none_or(|own| own.state == EntryState::Open),
        };
        let is_task = match fields.get("type").and_then(Value::as_str) {
            Some(kind) => kind == "task",
            None => own.is_none_or(|own| own.entry_type == EntryType::Task),
        };
        let before = own.and_then(|own| own.day);
        let day = match fields.get("day") {
            Some(day) => day.as_str().and_then(|day| day.parse().ok()),
            None => before,
        };
        if let Some(day) = main_day(day, today).filter(|_| is_top && is_open && is_task) {
            let is_moved = main_day(before, today) != Some(day);
            stars.push(Star { last_change: at, day, is_asked, is_moved });
        }
    }
    stars
}

pub fn one_star_a_day(store: &Store, mut changes: Vec<Change>, today: Date) -> Vec<Change> {
    let touches_a_star = |change: &Change| {
        matches!(change, Change::Set { kind, fields, .. }
            if kind == "entry" && (fields.get("top") == Some(&Value::Bool(true)) || fields.contains_key("day")))
    };
    if !changes.iter().any(touches_a_star) {
        return changes;
    }
    let entries = every_entry(store, today);
    let is_named = |entry: &Entry| {
        changes.iter().any(|change| {
            matches!(change, Change::Set { kind, reference: Some(reference), .. }
                if kind == "entry" && *reference == entry.reference)
        })
    };
    let others: Vec<&Entry> =
        entries.iter().filter(|entry| entry.top && entry.is_open_task() && !is_named(entry)).collect();
    let others_on =
        |day: Date| others.iter().filter(move |entry| main_day(entry.day, today) == Some(day)).copied();
    let stars = stars_in(&changes, &entries, today);
    let mut cleared: Vec<Change> = Vec::new();
    for (at, star) in stars.iter().enumerate() {
        let of_day = || stars.iter().enumerate().filter(|(_, other)| other.day == star.day);
        let asked = of_day().rfind(|(_, other)| other.is_asked);
        let stays = of_day().find(|(_, other)| !other.is_moved);
        let keeper = match asked {
            Some(asked) => Some(asked),
            None if others_on(star.day).next().is_some() => None,
            None => stays.or_else(|| of_day().next_back()),
        };
        if keeper.is_none_or(|(kept, _)| kept != at) {
            if let Change::Set { fields, .. } = &mut changes[star.last_change] {
                fields.extend(fields! { "top": false });
            }
        } else if star.is_asked {
            let clear = |other: &Entry| Change::set("entry", &other.reference, fields! { "top": false });
            cleared.extend(others_on(star.day).map(clear));
        }
    }
    cleared.extend(changes);
    cleared
}

fn finish_with(series: &Entry, fields: &Fields, today: Date) -> Option<Vec<Change>> {
    let (_, day) = series_of(series)?;
    let named = fields.get("day").and_then(Value::as_str).and_then(|day| day.parse::<Date>().ok());
    let finished = named.unwrap_or(day).min(today);
    let Some(mut changes) = finish_occurrence(series, finished, today) else {
        return Some(vec![Change::set("entry", &series.reference, fields.clone())]);
    };
    if let Some(Change::Set { fields: own, .. }) = changes.first_mut() {
        let more = fields.iter().filter(|(name, _)| !own.contains_key(*name));
        let more: Fields = more.map(|(name, value)| (name.clone(), value.clone())).collect();
        own.extend(more);
    }
    Some(changes)
}

fn finish_subtasks(entry: &Entry) -> Vec<Change> {
    let open = entry.subtasks.iter().filter(|subtask| subtask.is_open_task());
    open.map(|subtask| Change::set("entry", &subtask.reference, fields! { "state": "done" })).collect()
}

pub fn check_or_uncheck(store: &Store, habit: &HabitToday, day: Date) -> Vec<Change> {
    if habit.on(day).is_done() { undone(store, habit, day) } else { fill(habit, day) }
}

pub fn pay(bill: &Bill, today: Date) -> Vec<Change> {
    let mut payment = fields! {
        "type": "expense", "text": bill.title, "amount": bill.amount.to_string(),
        "currency": bill.currency, "day": today,
    };
    if let Some(category) = &bill.category {
        payment.extend(fields! { "category": category });
    }
    if let Some(account) = &bill.account {
        payment.extend(fields! { "account": account });
    }
    vec![
        Change::create("transaction", payment),
        Change::set("bill", &bill.reference, fields! { "next": bill.after_payment() }),
    ]
}

pub fn put_item(item: &Item, state: ItemState, today: Date) -> Change {
    let mut fields = fields! { "state": state };
    match state {
        ItemState::Done => fields.extend(fields! { "finished": today }),
        ItemState::Now | ItemState::Want if item.finished.is_some() => {
            fields.extend(fields! { "finished": Value::Null });
        }
        ItemState::Now | ItemState::Want => {}
    }
    Change::set("item", &item.reference, fields)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Author, Snapshot, Store};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn store_with(changes: Vec<Change>) -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "phone").unwrap();
        store.commit(Author::Me, changes).unwrap();
        (folder, store)
    }

    fn entry(kind: &str, day: Date, state: &str) -> Change {
        Change::create("entry", fields! { "type": kind, "text": "Write", "day": day, "state": state })
    }

    fn shown(store: &Store, day: Date) -> Vec<Entry> {
        Snapshot::of(store, TODAY, day).journal.entries
    }

    #[test]
    fn a_task_finished_early_moves_to_today_and_can_be_reopened() {
        let ahead = date(2026, 12, 30);
        let (_folder, mut store) = store_with(vec![entry("task", ahead, "open")]);
        store.commit(Author::Me, finish_or_reopen(&shown(&store, ahead)[0], TODAY)).unwrap();
        let finished = shown(&store, TODAY)[0].clone();
        assert_eq!((finished.state, finished.day), (EntryState::Done, Some(TODAY)));
        store.commit(Author::Me, finish_or_reopen(&finished, TODAY)).unwrap();
        assert_eq!(shown(&store, TODAY)[0].state, EntryState::Open);
    }

    fn starred(text: &str, day: Date) -> Change {
        Change::create(
            "entry",
            fields! { "type": "task", "text": text, "day": day, "state": "open", "top": true },
        )
    }

    fn stars(store: &Store) -> Vec<(String, Date)> {
        let entries = every_entry(store, TODAY).into_iter().filter(|entry| entry.top);
        let mut stars: Vec<_> = entries.filter_map(|entry| Some((entry.text, entry.day?))).collect();
        stars.sort();
        stars
    }

    #[test]
    fn the_last_star_of_a_day_in_one_save_keeps_it() {
        let ahead = date(2026, 12, 30);
        let (_folder, mut store) = store_with(vec![starred("Zero", TODAY)]);
        let asked = vec![starred("One", TODAY), starred("Two", TODAY), starred("Three", ahead)];
        let changes = one_star_a_day(&store, asked, TODAY);
        assert_eq!(changes.len(), 4);
        store.commit(Author::Me, changes).unwrap();
        assert_eq!(stars(&store), [("Three".to_owned(), ahead), ("Two".to_owned(), TODAY)]);
    }

    #[test]
    fn stars_that_move_to_one_day_in_one_save_leave_one() {
        let days = [date(2026, 12, 29), date(2026, 12, 30), date(2026, 12, 31)];
        let (_folder, mut store) = store_with(vec![starred("One", days[0]), starred("Two", days[1])]);
        let move_all = |store: &Store, day: Date| {
            let entries = every_entry(store, TODAY);
            let moves = entries.iter().map(|entry| Change::set("entry", &entry.reference, on_day(day)));
            one_star_a_day(store, moves.collect(), TODAY)
        };
        let to_a_free_day = move_all(&store, days[2]);
        assert_eq!(to_a_free_day.len(), 2);
        store.commit(Author::Me, to_a_free_day).unwrap();
        assert_eq!(stars(&store).len(), 1);
    }

    #[test]
    fn a_star_named_in_the_same_save_for_another_reason_still_gives_way() {
        let (_folder, mut store) = store_with(vec![starred("One", TODAY)]);
        let one = every_entry(&store, TODAY)[0].reference.clone();
        let renamed = Change::set("entry", one, fields! { "text": "Renamed" });
        let changes = one_star_a_day(&store, vec![renamed, starred("Two", TODAY)], TODAY);
        store.commit(Author::Me, changes).unwrap();
        assert_eq!(stars(&store), [("Two".to_owned(), TODAY)]);
    }

    #[test]
    fn a_task_of_the_past_stays_on_its_day_unless_it_was_left_over() {
        let before = date(2026, 12, 20);
        let (_folder, store) = store_with(vec![entry("task", before, "open")]);
        let task = &shown(&store, before)[0];
        let fields = |changes: Vec<Change>| match changes.into_iter().next_back() {
            Some(Change::Set { fields, .. }) => fields,
            _ => Fields::new(),
        };
        assert!(!fields(finish_or_reopen(task, TODAY)).contains_key("day"));
        assert_eq!(fields(finish_leftover(task, TODAY))["day"], "2026-12-27");
    }

    #[test]
    fn several_days_move_as_a_whole_and_grow_at_either_end() {
        let first = date(2026, 12, 30);
        let trip = fields! {
            "type": "task", "text": "Trip", "day": first, "last_day": date(2027, 1, 1), "state": "open",
        };
        let put = |day: Date, last_day: Option<Date>| {
            let (_folder, mut store) = store_with(vec![Change::set("entry", "trip", trip.clone())]);
            let one = shown(&store, first)[0].clone();
            let when = When { day, last_day, minute: None, minutes: None };
            let changes = put_this_one(&one, when, TODAY);
            store.commit(Author::Me, changes.clone()).unwrap();
            let moved = crate::today::find_entry(&store, "trip", TODAY).unwrap();
            assert_eq!((moved.day, moved.last_day), (Some(day), last_day));
            changes
        };
        let whole = put(date(2027, 1, 2), Some(date(2027, 1, 4)));
        assert_eq!(whole, [Change::set("entry", "trip", on_day(date(2027, 1, 2)))]);
        put(date(2026, 12, 28), Some(date(2027, 1, 1)));
        put(date(2026, 12, 31), Some(date(2027, 1, 1)));
        put(first, Some(date(2027, 1, 3)));
        put(first, None);
        put(date(2027, 1, 1), None);
    }

    #[test]
    fn a_new_time_and_length_change_only_what_differs_and_only_one_date() {
        let monday = date(2026, 12, 28);
        let meeting = fields! {
            "type": "event", "text": "Plan", "day": monday, "time": "11:00", "state": "open",
            "repeat": "every week", "minutes": 60,
        };
        let (_folder, mut store) = store_with(vec![Change::set("entry", "plan", meeting)]);
        let one = shown(&store, monday)[0].clone();
        let now = When::of(&one).unwrap();
        assert_eq!(now, When { day: monday, last_day: None, minute: Some(660), minutes: Some(60) });
        assert_eq!(put_this_one(&one, now, TODAY), []);
        let later = When { minute: Some(675), ..now };
        store.commit(Author::Me, put_this_one(&one, later, TODAY)).unwrap();
        let times = |store: &Store| -> Vec<(Option<String>, Option<u32>)> {
            let on = |day| shown(store, day).first().map(|one| (one.time.clone(), one.minutes));
            [monday, date(2027, 1, 4)].into_iter().filter_map(on).collect()
        };
        assert_eq!(times(&store), [(Some("11:15".into()), Some(60)), (Some("11:00".into()), Some(60))]);
        store.undo(Author::Me).unwrap();
        let next = shown(&store, date(2027, 1, 4))[0].clone();
        assert!(next.expected);
        let series = crate::today::find_entry(&store, "plan", TODAY).unwrap();
        let tuesday = When { day: date(2027, 1, 5), minute: Some(720), minutes: Some(90), ..now };
        store.commit(Author::Me, put_every_one(&store, &series, &next, tuesday)).unwrap();
        let first = shown(&store, date(2026, 12, 29))[0].clone();
        assert_eq!((first.time.as_deref(), first.minutes), (Some("12:00"), Some(90)));
        assert!(shown(&store, monday).is_empty());
        assert_eq!(shown(&store, date(2027, 1, 5)).len(), 1);
    }

    #[test]
    fn a_task_put_back_loses_its_day_and_time_but_one_that_repeats_stays() {
        let task = fields! { "type": "task", "text": "Call", "day": TODAY, "time": "09:00", "state": "open" };
        let mut daily = task.clone();
        daily.extend(fields! { "repeat": "every day" });
        let (_folder, mut store) =
            store_with(vec![Change::set("entry", "call", task), Change::set("entry", "daily", daily)]);
        let find = |store: &Store, name: &str| crate::today::find_entry(store, name, TODAY).unwrap();
        store.commit(Author::Me, without_a_day(&find(&store, "call"))).unwrap();
        let call = find(&store, "call");
        assert_eq!((call.day, call.time), (None, None));
        assert_eq!(without_a_day(&find(&store, "daily")), []);
    }

    #[test]
    fn a_note_cannot_be_finished() {
        let (_folder, store) = store_with(vec![entry("note", TODAY, "open")]);
        assert_eq!(finish_or_reopen(&shown(&store, TODAY)[0], TODAY), Vec::new());
    }

    #[test]
    fn a_finished_task_finishes_its_subtasks_and_a_finished_subtask_stays_inside() {
        let task = |reference: &str, more: Fields| {
            let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
            fields.extend(more);
            Change::set("entry", reference, fields)
        };
        let (_folder, mut store) = store_with(vec![
            task("trip", fields! { "day": TODAY }),
            task("tickets", fields! { "parent": "trip" }),
            task("hotel", fields! { "parent": "trip" }),
        ]);
        let trip = shown(&store, TODAY)[0].clone();
        store.commit(Author::Me, finish_or_reopen(&trip.subtasks[0], TODAY)).unwrap();
        assert_eq!(shown(&store, TODAY).len(), 1, "a finished subtask gets no day of its own");
        assert_eq!(shown(&store, TODAY)[0].subtasks_done_and_total(), (1, 2));
        store.commit(Author::Me, finish_or_reopen(&shown(&store, TODAY)[0], TODAY)).unwrap();
        assert_eq!(shown(&store, TODAY)[0].subtasks_done_and_total(), (2, 2));
        store.undo(Author::Me).unwrap();
        assert_eq!(shown(&store, TODAY)[0].subtasks_done_and_total(), (1, 2));
    }

    #[test]
    fn a_dropped_task_takes_its_open_subtasks_with_it() {
        let task = |reference: &str, more: Fields| {
            let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
            fields.extend(more);
            Change::set("entry", reference, fields)
        };
        let (_folder, mut store) = store_with(vec![
            task("trip", fields! { "day": TODAY }),
            task("tickets", fields! { "parent": "trip", "state": "done", "day": TODAY }),
            task("hotel", fields! { "parent": "trip", "day": date(2026, 12, 30) }),
        ]);
        let trip = shown(&store, TODAY).into_iter().find(|entry| entry.text == "trip").unwrap();
        store.commit(Author::Me, let_go(&store, &trip)).unwrap();
        assert_eq!(shown(&store, TODAY).len(), 1, "what is done stays");
        assert_eq!(shown(&store, date(2026, 12, 30)), []);
    }

    #[test]
    fn an_item_put_back_on_the_list_is_no_longer_finished() {
        let (_folder, mut store) = store_with(vec![Change::create(
            "item",
            fields! { "type": "book", "title": "Dune", "state": "want", "added": TODAY },
        )]);
        for (state, finished) in
            [(ItemState::Now, None), (ItemState::Done, Some(TODAY)), (ItemState::Want, None)]
        {
            let item = Snapshot::of(&store, TODAY, TODAY).library.items[0].clone();
            store.commit(Author::Me, vec![put_item(&item, state, TODAY)]).unwrap();
            let item = Snapshot::of(&store, TODAY, TODAY).library.items[0].clone();
            assert_eq!((item.state, item.finished), (state, finished));
        }
    }
}
