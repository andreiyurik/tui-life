use crate::arrange::{Arrangement, groups};
use crate::event::Fields;
use crate::filter::Filter;
use crate::snapshot::Snapshot;
use crate::store::Record;
use serde::Serialize;
use serde_json::{Value, json};

pub const AREAS: &[&str] =
    &["tasks", "goals", "health", "money", "library", "review", "journal", "calendar", "needs"];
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
    use crate::{Store, demo};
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
}
