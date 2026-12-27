use crate::event::Change;
use crate::fields;
use crate::schema::slug;
use crate::store::{Record, Store};
use crate::today::{Entry, EntryState, EntryType};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const INBOX: &str = "Inbox";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ListState {
    Active,
    Archived,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct List {
    #[serde(rename = "ref", default)]
    pub reference: String,
    pub title: String,
    pub state: ListState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default)]
    pub sections: Vec<String>,
    #[serde(default)]
    pub open: usize,
}

impl List {
    pub fn is_active(&self) -> bool {
        self.state == ListState::Active
    }

    pub fn section(&self, typed: &str) -> Option<&str> {
        let typed = slug(typed);
        self.sections.iter().find(|section| slug(section) == typed).map(String::as_str)
    }

    pub fn is_named(&self, typed: &str) -> bool {
        let typed = slug(typed);
        !typed.is_empty() && (self.reference == typed || slug(&self.title) == typed)
    }
}

pub fn new_list(title: &str, sections: &[String]) -> Change {
    let mut fields = fields! { "title": title, "state": ListState::Active };
    if !sections.is_empty() {
        fields.extend(fields! { "sections": sections });
    }
    Change::set("list", slug(title), fields)
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Tasks {
    pub lists: Vec<List>,
    pub tags: BTreeMap<String, usize>,
    pub open: Vec<Entry>,
}

impl Tasks {
    pub fn of(store: &Store, entries: &[Entry]) -> Self {
        let mut records: Vec<&Record> = store.records("list").collect();
        records.sort_by(|left, right| left.created.cmp(&right.created));
        let read =
            |record: &Record| Some(List { reference: record.reference.clone(), ..record.read::<List>()? });
        let mut tasks = Self { lists: records.into_iter().filter_map(read).collect(), ..Self::default() };
        for entry in entries {
            if entry.state == EntryState::Dropped {
                continue;
            }
            for tag in entry.tags.iter().filter(|_| entry.series.is_none()) {
                *tasks.tags.entry(tag.clone()).or_default() += 1;
            }
            let list = entry
                .list
                .as_ref()
                .and_then(|reference| tasks.lists.iter_mut().find(|list| list.reference == *reference));
            if let Some(list) = list {
                if let Some(section) = &entry.section
                    && !list.sections.contains(section)
                {
                    list.sections.push(section.clone());
                }
                list.open += usize::from(entry.is_open_task());
            }
            if entry.is_open_task() && entry.stands_alone() {
                tasks.open.push(entry.clone());
            }
        }
        tasks
    }

    pub fn list(&self, reference: &str) -> Option<&List> {
        self.lists.iter().find(|list| list.reference == reference)
    }

    pub fn place_of(&self, entry: &Entry) -> Option<String> {
        let list = self.list(entry.list.as_deref()?)?;
        Some(match &entry.section {
            Some(section) => format!("{} / {section}", list.title),
            None => list.title.clone(),
        })
    }

    pub fn in_inbox(&self) -> impl Iterator<Item = &Entry> {
        self.open.iter().filter(|entry| entry.entry_type == EntryType::Task && entry.list.is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Author;
    use crate::today::every_entry;
    use jiff::civil::date;

    fn tasks_in(store: &Store) -> Tasks {
        Tasks::of(store, &every_entry(store, date(2026, 12, 27)))
    }

    fn store_with(changes: Vec<Change>) -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        store.commit(Author::Me, changes).unwrap();
        (folder, store)
    }

    fn work() -> Change {
        Change::set("list", "work", fields! { "title": "Work", "state": "active", "sections": ["To do"] })
    }

    fn task(reference: &str, more: crate::Fields) -> Change {
        let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
        fields.extend(more);
        Change::set("entry", reference, fields)
    }

    #[test]
    fn lists_count_their_open_tasks_and_learn_sections_that_only_tasks_name() {
        let (_folder, store) = store_with(vec![
            work(),
            task("a", fields! { "list": "work", "section": "To do", "tags": ["deep"] }),
            task("b", fields! { "list": "work", "section": "Waiting", "tags": ["deep", "calls"] }),
            task("c", fields! { "list": "work", "state": "done" }),
            task("d", fields! { "tags": ["deep"], "state": "dropped" }),
            task("e", fields! {}),
        ]);
        let tasks = tasks_in(&store);
        let list = tasks.list("work").unwrap();
        assert_eq!((list.open, list.sections.join(", ")), (2, "To do, Waiting".to_owned()));
        assert_eq!(tasks.tags, BTreeMap::from([("calls".to_owned(), 1), ("deep".to_owned(), 2)]));
        assert_eq!(tasks.in_inbox().map(|entry| entry.text.as_str()).collect::<Vec<_>>(), ["e"]);
        assert_eq!(tasks.place_of(&tasks.open[1]).unwrap(), "Work / Waiting");
    }

    #[test]
    fn subtasks_live_inside_their_task_until_they_get_their_own_day() {
        let (_folder, store) = store_with(vec![
            task("trip", fields! {}),
            task("tickets", fields! { "parent": "trip", "state": "done" }),
            task("hotel", fields! { "parent": "trip", "day": "2026-12-30" }),
            task("cancelled", fields! { "parent": "trip", "state": "dropped" }),
        ]);
        let tasks = tasks_in(&store);
        let texts: Vec<&str> = tasks.open.iter().map(|entry| entry.text.as_str()).collect();
        assert_eq!(texts, ["trip", "hotel"]);
        let subtasks: Vec<&str> = tasks.open[0].subtasks.iter().map(|entry| entry.text.as_str()).collect();
        assert_eq!(subtasks, ["tickets", "hotel"]);
        assert_eq!(tasks.open[0].subtasks_done_and_total(), (1, 2));
    }

    #[test]
    fn a_list_is_found_by_its_title_after_it_was_renamed() {
        let (_folder, mut store) = store_with(vec![work()]);
        store.commit(Author::Me, vec![Change::set("list", "work", fields! { "title": "Day job" })]).unwrap();
        let tasks = tasks_in(&store);
        assert!(tasks.lists[0].is_named("day-job") && tasks.lists[0].is_named("Work"));
        assert_eq!(tasks.lists[0].section("to-do"), Some("To do"));
    }
}
