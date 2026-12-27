use crate::arrange::{Arrangement, groups};
use crate::calendar::{Plan, day_to_go, period_from_text};
use crate::event::Fields;
use crate::filter::Filter;
use crate::focus::{Period, Share};
use crate::hours::{EVENING, LEAST_FREE, MORNING, UNKNOWN_LENGTH, clock, free_on};
use crate::snapshot::Snapshot;
use crate::store::Record;
use crate::text::length_text;
use jiff::ToSpan;
use jiff::civil::Time;
use serde::Serialize;
use serde_json::{Value, json};

pub const AREAS: &[&str] =
    &["tasks", "goals", "health", "money", "library", "review", "journal", "calendar", "focus", "needs"];
pub const PERIODS: &str =
    "days like 2026-12-28..2027-01-03, mon..fri, tomorrow, next or 2027-01, at most 3 months";
pub const FOCUS_PERIODS: &str = "today, week, month, year, last week, or week 2026-12-20";
pub const LINES_GUIDE: &str = include_str!("guide/lines.md");
pub const HELP_GUIDE: &str = include_str!("guide/help.md");

pub fn area(snapshot: &Snapshot, name: &str) -> Option<Value> {
    Some(match name {
        "tasks" => as_json(&snapshot.tasks),
        "goals" => as_json(&snapshot.today.goals),
        "health" => as_json(&snapshot.health),
        "money" => as_json(&snapshot.money),
        "library" => as_json(&snapshot.library),
        "review" => as_json(&snapshot.review),
        "journal" => as_json(&snapshot.journal),
        "calendar" => as_json(&snapshot.calendar.around(snapshot.today.day)),
        "focus" => focus(snapshot, "week")?,
        "needs" => as_json(&snapshot.needs),
        _ => return None,
    })
}

pub fn tasks(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (tasks, day) = (&snapshot.tasks, snapshot.today.day);
    let filter = Filter::read(which, tasks)?;
    let groups: Vec<Value> = groups(tasks, &filter, Arrangement::usual(&filter, tasks), day)
        .into_iter()
        .map(|group| match group.title.as_str() {
            "" => json!({ "tasks": group.tasks }),
            title => json!({ "group": title, "tasks": group.tasks }),
        })
        .collect();
    Some(json!({ "which": filter.name(), "title": filter.title(tasks), "groups": groups }))
}

pub fn calendar(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (first, last) = period_from_text(which, snapshot.today.day)?;
    let days: Vec<Value> = first
        .series(1.day())
        .take_while(|day| *day <= last)
        .map(|day| {
            let mut things: Vec<&Plan> = snapshot.calendar.on(day).iter().collect();
            things.sort_by_key(|plan| (plan.starts().is_none(), plan.starts()));
            json!({
                "day": day,
                "weekday": day.strftime("%A").to_string(),
                "things": things,
                "free": free_on(&snapshot.calendar, day),
            })
        })
        .collect();
    let counted = json!({
        "from": clock(MORNING), "until": clock(EVENING), "least_minutes": LEAST_FREE,
        "minutes_of_a_thing_without_a_length": UNKNOWN_LENGTH,
    });
    Some(json!({ "from": first, "to": last, "free_is_counted": counted, "days": days }))
}

pub fn focus(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let today = snapshot.today.day;
    let words: Vec<&str> = which.split_whitespace().collect();
    let (period, day) = match words.as_slice() {
        [period] => match Period::read(period) {
            Some(period) => (period, today),
            None => (Period::Day, day_to_go(period, today, today)?),
        },
        ["last", period] => {
            let period = Period::read(period)?;
            (period, period.step(today, -1))
        }
        [period, day] => (Period::read(period)?, day_to_go(day, today, today)?),
        _ => return None,
    };
    let seen = snapshot.focus.statistics(period, day, today.to_datetime(Time::MAX));
    let told = |minutes: u32| length_text(minutes);
    let shares = |shares: &[Share]| -> Vec<Value> {
        let one = |share: &Share| {
            let mut shown = as_json(share);
            shown["time"] = json!(told(share.minutes));
            shown
        };
        shares.iter().map(one).collect()
    };
    let bars = seen.bars.iter().filter(|(_, minutes)| *minutes > 0);
    let bars: Vec<Value> = bars.map(|(from, minutes)| json!({ "from": from, "minutes": minutes })).collect();
    Some(json!({
        "period": period, "from": seen.first, "to": seen.last,
        "minutes": seen.total.minutes, "time": told(seen.total.minutes), "rounds": seen.total.rounds,
        "period_before": { "minutes": seen.before.minutes, "rounds": seen.before.rounds },
        "lists": shares(&seen.lists), "tasks": shares(&seen.tasks), "tags": shares(&seen.tags),
        "by_day_or_month": bars,
        "busiest_hours": seen.busiest_hours().map(|(from, to)| format!("{from:02}:00-{to:02}:00")),
        "records": snapshot.focus.between(seen.first, seen.last).collect::<Vec<_>>(),
    }))
}

pub fn today(snapshot: &Snapshot) -> Value {
    let mut today = as_json(&snapshot.today);
    today["needs"] = as_json(&snapshot.needs);
    today
}

pub fn record(record: &Record) -> Value {
    let mut fields = Fields::new();
    fields.insert("ref".to_owned(), json!(record.reference));
    fields.extend(record.fields.clone());
    Value::Object(fields)
}

fn as_json(view: &impl Serialize) -> Value {
    serde_json::to_value(view).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Author, Change, Store, demo, fields};
    use jiff::civil::date;

    #[test]
    fn a_list_a_tag_and_a_day_are_shown_by_name() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let day = date(2026, 12, 27);
        demo::fill(&mut store, day).unwrap();
        let snapshot = Snapshot::of(&store, day, day);
        let work = tasks(&snapshot, "~work").unwrap();
        assert_eq!((&work["title"], &work["groups"][0]["group"]), (&json!("Work"), &json!("Website")));
        assert_eq!(work["groups"][0]["tasks"][0]["text"], "Finish the pricing page");
        assert_eq!(tasks(&snapshot, "#calls").unwrap()["which"], "#calls");
        assert_eq!(tasks(&snapshot, "today").unwrap()["groups"][0]["group"], "Left from earlier");
        assert_eq!(tasks(&snapshot, "~nothing"), None);
    }

    #[test]
    fn some_days_are_shown_with_their_things_and_the_free_time_between_them() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let day = date(2026, 12, 27);
        let entry = |text: &str, more: Fields| {
            let mut fields = fields! { "type": "task", "text": text, "state": "open" };
            fields.extend(more);
            Change::create("entry", fields)
        };
        let changes = vec![
            entry("Write", fields! { "day": "2026-12-28", "time": "09:00", "minutes": 120 }),
            entry("Trip", fields! { "day": "2026-12-28", "last_day": "2026-12-30" }),
        ];
        store.commit(Author::Me, changes).unwrap();
        let snapshot = Snapshot::of(&store, day, day);
        let shown = calendar(&snapshot, "2026-12-28..2026-12-30").unwrap();
        let days = shown["days"].as_array().unwrap();
        assert_eq!((days.len(), &days[0]["weekday"]), (3, &json!("Monday")));
        let texts = |day: usize| -> Vec<&str> {
            let things = days[day]["things"].as_array().unwrap().iter();
            things.map(|thing| thing["text"].as_str().unwrap()).collect()
        };
        assert_eq!((texts(0), texts(1), texts(2)), (vec!["Write", "Trip"], vec!["Trip"], vec!["Trip"]));
        assert_eq!(days[0]["things"][0]["until"], "11:00");
        assert_eq!(days[2]["things"][0]["last_day"], "2026-12-30");
        assert_eq!(
            days[0]["free"],
            json!([
                { "from": "07:00", "until": "09:00", "minutes": 120 },
                { "from": "11:00", "until": "21:00", "minutes": 600 },
            ])
        );
        for which in ["today", "tomorrow", "next", "mon..fri", "2027-01", "01-05", "2026-12-20..2026-12-22"] {
            assert!(calendar(&snapshot, which).is_some(), "{which}");
        }
        for which in ["", "soon", "2026-12-30..2026-12-28", "2026-01-01..2027-01-01"] {
            assert_eq!(calendar(&snapshot, which), None, "{which}");
        }
    }
}
