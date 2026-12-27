use crate::event::Fields;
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
