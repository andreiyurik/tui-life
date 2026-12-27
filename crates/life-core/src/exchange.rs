use crate::arrange::{Arrangement, Group, GroupKey, Grouping, columns, groups};
use crate::calendar::{Plan, day_to_go, period_from_text};
use crate::event::Fields;
use crate::filter::Filter;
use crate::focus::{Period, Share};
use crate::hours::{EVENING, LEAST_FREE, MORNING, UNKNOWN_LENGTH, clock, free_on};
use crate::matrix::Quarter;
use crate::series::days_between;
use crate::snapshot::Snapshot;
use crate::store::Record;
use crate::text::length_text;
use crate::today::Entry;
use crate::views::TasksView;
use jiff::ToSpan;
use jiff::civil::{Date, Time};
use serde::Serialize;
use serde_json::{Value, json};

pub const AREAS: &[&str] = &[
    "tasks", "board", "matrix", "timeline", "goals", "health", "money", "library", "review", "journal",
    "calendar", "focus", "needs",
];
pub const AREAS_WITH_A_CHOICE: &[&str] = &["tasks", "board", "matrix", "timeline", "calendar", "focus"];
pub const PERIODS: &str =
    "days like 2026-12-28..2027-01-03, mon..fri, tomorrow, next or 2027-01, at most 3 months";
pub const FOCUS_PERIODS: &str = "today, week, month, year, last week, or week 2026-12-20";
pub const COLUMNS: &str = "section, date, priority, list or tag";
const DAYS_ON_THE_TIMELINE: i64 = 14;
pub const LINES_GUIDE: &str = include_str!("guide/lines.md");
pub const HELP_GUIDE: &str = include_str!("guide/help.md");

pub fn show(snapshot: &Snapshot, name: &str, which: Option<&str>) -> Result<Value, String> {
    let Some(which) = which.map(str::trim).filter(|_| AREAS_WITH_A_CHOICE.contains(&name)) else {
        return area(snapshot, name)
            .ok_or_else(|| format!("unknown area \"{name}\": use one of {}", AREAS.join(", ")));
    };
    let (shown, problem) = match name {
        "calendar" => (calendar(snapshot, which), format!("unclear days \"{which}\": use {PERIODS}")),
        "timeline" => (timeline(snapshot, which), format!("unclear days \"{which}\": use {PERIODS}")),
        "focus" => (focus(snapshot, which), format!("unclear period \"{which}\": use {FOCUS_PERIODS}")),
        "board" => (
            board(snapshot, which),
            format!(
                "unknown board \"{which}\": use one of {}, and after it, if needed, \"by\" with {COLUMNS}",
                Filter::NAMES
            ),
        ),
        name => (
            if name == "matrix" { matrix(snapshot, which) } else { tasks(snapshot, which) },
            format!("unknown list \"{which}\": use one of {}", Filter::NAMES),
        ),
    };
    shown.ok_or(problem)
}

fn area(snapshot: &Snapshot, name: &str) -> Option<Value> {
    Some(match name {
        "tasks" => as_json(&snapshot.tasks),
        "board" => board(snapshot, "all")?,
        "matrix" => matrix(snapshot, "all")?,
        "timeline" => timeline_between(snapshot, snapshot.today.day, DAYS_ON_THE_TIMELINE - 1),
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

pub fn board(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (tasks, day) = (&snapshot.tasks, snapshot.today.day);
    let (which, by) = which.rsplit_once(" by ").map_or((which, None), |(which, by)| (which, Some(by.trim())));
    let filter = Filter::read(which.trim(), tasks)?;
    let usual = TasksView::Board.arranged(Arrangement::usual(&filter, tasks));
    let group = match by {
        Some(by) => Grouping::named(by).filter(|group| Grouping::offered(&filter, tasks).contains(group))?,
        None => usual.group,
    };
    let columns: Vec<Value> = columns(tasks, &filter, Arrangement { group, ..usual }, day)
        .into_iter()
        .map(|column| json!({ "column": column.title, "tasks": column.tasks }))
        .collect();
    let by = group.title().to_lowercase();
    Some(json!({ "which": filter.name(), "title": filter.title(tasks), "by": by, "columns": columns }))
}

pub fn matrix(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (tasks, day) = (&snapshot.tasks, snapshot.today.day);
    let filter = Filter::read(which, tasks)?;
    let arrangement = TasksView::Matrix.arranged(Arrangement::usual(&filter, tasks));
    let mut groups = groups(tasks, &filter, arrangement, day);
    let mut held_by = |quarter: Option<Quarter>| -> Vec<&Entry> {
        let group: Option<&mut Group<'_>> =
            groups.iter_mut().find(|group| group.key == GroupKey::Quarter(quarter));
        group.map(|group| std::mem::take(&mut group.tasks)).unwrap_or_default()
    };
    let fields: Vec<Value> = tasks
        .matrix
        .rules
        .iter()
        .map(|rule| {
            json!({
                "place": rule.quarter, "title": rule.title, "is_the_usual_rule": rule.is_usual(),
                "rule": {
                    "priorities": rule.priorities, "date": rule.date, "lists": rule.lists, "tags": rule.tags,
                },
                "tasks": held_by(Some(rule.quarter)),
            })
        })
        .collect();
    let left_out = held_by(None);
    Some(json!({
        "which": filter.name(), "title": filter.title(tasks), "fields": fields, "in_no_field": left_out,
    }))
}

pub fn timeline(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (first, last) = period_from_text(which, snapshot.today.day)?;
    Some(timeline_between(snapshot, first, days_between(first, last)))
}

fn timeline_between(snapshot: &Snapshot, first: Date, days: i64) -> Value {
    let (tasks, today) = (&snapshot.tasks, snapshot.today.day);
    let last = first.saturating_add(days.days());
    let every_task = || Filter::All.tasks(tasks, today).into_iter();
    let mut bars: Vec<(Date, Date, &Entry)> =
        every_task().filter_map(|entry| Some((entry.day?, entry.final_day()?, entry))).collect();
    bars.sort_by_key(|(from, to, _)| (*from, *to));
    let shown: Vec<Value> = bars
        .iter()
        .filter(|(from, to, _)| *from <= last && *to >= first)
        .map(|(from, to, entry)| {
            json!({
                "ref": entry.reference, "text": entry.text, "day": from, "last_day": to,
                "days": days_between(*from, *to) + 1,
                "list": entry.list.as_ref().and_then(|list| tasks.list(list)).map(|list| &list.title),
                "section": entry.section, "priority": entry.priority, "repeat": entry.repeat,
                "is_late": *to < today,
            })
        })
        .collect();
    json!({
        "from": first, "to": last, "today": today, "tasks": shown,
        "open_before": bars.iter().filter(|(_, to, _)| *to < first).count(),
        "open_after": bars.iter().filter(|(from, ..)| *from > last).count(),
        "without_a_date": every_task().filter(|entry| entry.day.is_none()).count(),
    })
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
    fn the_board_the_matrix_and_the_timeline_answer_in_plain_words() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let day = date(2026, 12, 27);
        demo::fill(&mut store, day).unwrap();
        let snapshot = Snapshot::of(&store, day, day);
        let shown = |area: &str, which: Option<&str>| show(&snapshot, area, which).unwrap();
        let named = |shown: &Value, groups: &str, title: &str| -> Vec<String> {
            let groups = shown[groups].as_array().unwrap().iter();
            groups.map(|group| group[title].as_str().unwrap().to_owned()).collect()
        };
        let work = shown("board", Some("~work"));
        assert_eq!(named(&work, "columns", "column"), ["Website", "Clients", "Done"]);
        let by_priority = shown("board", Some("~work by priority"));
        assert_eq!(by_priority["by"], "priority");
        assert_eq!(named(&by_priority, "columns", "column")[..2], ["High priority", "Medium priority"]);
        let matrix = shown("matrix", None);
        assert_eq!(named(&matrix, "fields", "place"), ["important-urgent", "important", "urgent", "neither"]);
        let first = &matrix["fields"][0];
        assert_eq!(first["rule"]["date"], "within 2 days");
        assert_eq!(first["rule"]["priorities"], json!(["high", "medium", "top"]));
        assert!(matrix["fields"].as_array().unwrap().iter().all(|field| field["tasks"][0].is_object()));
        assert_eq!(matrix["in_no_field"], json!([]));
        assert_eq!(shown("matrix", Some("~work"))["title"], "Work");
        let timeline = shown("timeline", None);
        assert_eq!((&timeline["from"], &timeline["to"]), (&json!("2026-12-27"), &json!("2027-01-09")));
        let long = |task: &&Value| task["days"].as_i64() > Some(1);
        assert!(timeline["tasks"].as_array().unwrap().iter().filter(long).count() > 1, "{timeline:#}");
        assert!(timeline["open_before"].as_u64() > Some(0) && timeline["without_a_date"].as_u64() > Some(0));
        assert_eq!(shown("timeline", Some("2027-01"))["to"], "2027-01-31");
        for (area, which, told) in [
            ("board", "~nothing", "unknown board"),
            ("board", "~work by mood", "section, date, priority"),
            ("matrix", "~nothing", "unknown list"),
            ("timeline", "sometimes", "unclear days"),
            ("mood", "today", "unknown area"),
        ] {
            let problem = show(&snapshot, area, Some(which)).unwrap_err();
            assert!(problem.contains(told), "{problem}");
        }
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
