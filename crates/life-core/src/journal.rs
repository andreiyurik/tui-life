use crate::store::{Record, Store};
use crate::today::{Entry, EntryState, EntryType, entries_on, every_entry};
use jiff::civil::Date;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Journal {
    pub day: Date,
    pub entries: Vec<Entry>,
    pub later: Vec<Entry>,
}

impl Journal {
    pub fn of(store: &Store, day: Date, today: Date) -> Self {
        Self::with(&every_entry(store, today), day, today)
    }

    pub fn with(entries: &[Entry], day: Date, today: Date) -> Self {
        let this_month = today.strftime("%Y-%m").to_string();
        let mut later = Vec::new();
        for entry in entries {
            let is_ahead = match (entry.day, &entry.month) {
                (Some(planned), _) => planned > today,
                (None, Some(month)) => *month > this_month,
                (None, None) => entry.entry_type == EntryType::Task && entry.parent.is_none(),
            };
            if is_ahead && entry.state == EntryState::Open {
                later.push(entry.clone());
            }
        }
        later.sort_by_key(when);
        Self { day, entries: entries_on(entries, day, today), later }
    }
}

fn when(entry: &Entry) -> (String, Option<String>) {
    match (&entry.day, &entry.month) {
        (Some(day), _) => (day.to_string(), entry.time.clone()),
        (None, month) => (format!("{}-99", month.as_deref().unwrap_or("9999-12")), None),
    }
}

pub fn earliest_day(store: &Store) -> Option<Date> {
    store.records("entry").filter_map(Record::read::<Entry>).filter_map(|entry| entry.day).min()
}
