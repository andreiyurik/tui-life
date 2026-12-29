use crate::event::Change;
use crate::fields;
use crate::matrix::Matrix;
use crate::own_filter::OwnFilter;
use crate::rank;
use crate::schema::slug;
use crate::store::{Record, Store};
use crate::today::{Entry, EntryState, EntryType};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub order: String,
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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub filters: Vec<OwnFilter>,
    pub tags: BTreeMap<String, usize>,
    pub open: Vec<Entry>,
    #[serde(skip)]
    pub done: Vec<Entry>,
    #[serde(skip)]
    pub matrix: Matrix,
}

impl Tasks {
    pub fn of(store: &Store, entries: &[Entry]) -> Self {
        let read = |record: &Record| {
            let mut list: List = record.read()?;
            list.reference.clone_from(&record.reference);
            if list.order.is_empty() {
                list.order = rank::of_creation(&record.created);
            }
            Some(list)
        };
        let mut lists: Vec<List> = store.records("list").filter_map(read).collect();
        lists.sort_by(|one, other| (&one.order, &one.reference).cmp(&(&other.order, &other.reference)));
        let filters = OwnFilter::every(store, &lists);
        let mut tasks = Self { lists, filters, matrix: Matrix::of(store), ..Self::default() };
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
            if let Some(list) = list
                && let Some(section) = &entry.section
                && !list.sections.contains(section)
            {
                list.sections.push(section.clone());
            }
            if entry.entry_type == EntryType::Task && entry.stands_alone() {
                let is_open = entry.state == EntryState::Open;
                if is_open { &mut tasks.open } else { &mut tasks.done }.push(entry.clone());
            }
        }
        let open: BTreeSet<&str> = tasks.open.iter().map(|entry| entry.reference.as_str()).collect();
        let is_inside = |entry: &Entry| entry.parent.as_deref().is_some_and(|parent| open.contains(parent));
        for list in &mut tasks.lists {
            let own = tasks.open.iter().filter(|entry| entry.list.as_ref() == Some(&list.reference));
            list.open = own.filter(|entry| !is_inside(entry)).count();
        }
        tasks
    }

    pub fn all(&self) -> impl Iterator<Item = &Entry> {
        self.open.iter().chain(&self.done)
    }

    pub fn find(&self, reference: &str) -> Option<&Entry> {
        self.all().find(|entry| entry.reference == reference).or_else(|| {
            self.all().flat_map(|entry| &entry.subtasks).find(|subtask| subtask.reference == reference)
        })
    }

    pub fn to_plan(&self, today: Date) -> Vec<(Option<&List>, Vec<&Entry>)> {
        let mut waiting: Vec<&Entry> =
            self.open.iter().filter(|entry| entry.waits_for_a_day(today)).collect();
        waiting.sort_by(|one, other| {
            let days = one.day.is_none().cmp(&other.day.is_none()).then(one.day.cmp(&other.day));
            days.then_with(|| one.order.cmp(&other.order))
        });
        let places = std::iter::once(None).chain(self.lists.iter().map(Some));
        places
            .map(|list| {
                let own = list.map(|list| &list.reference);
                let inside = waiting.iter().copied().filter(|entry| entry.list.as_ref() == own);
                (list, inside.collect::<Vec<_>>())
            })
            .filter(|(_, tasks)| !tasks.is_empty())
            .collect()
    }

    pub fn list(&self, reference: &str) -> Option<&List> {
        self.lists.iter().find(|list| list.reference == reference)
    }

    pub fn filter(&self, reference: &str) -> Option<&OwnFilter> {
        self.filters.iter().find(|filter| filter.reference == reference)
    }

    pub fn place_of(&self, entry: &Entry) -> Option<String> {
        let list = self.list(entry.list.as_deref()?)?;
        Some(match &entry.section {
            Some(section) => format!("{} / {section}", list.title),
            None => list.title.clone(),
        })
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
        assert_eq!(tasks.done.iter().map(|entry| entry.text.as_str()).collect::<Vec<_>>(), ["c"]);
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
    fn a_subtask_is_always_in_the_list_of_its_task() {
        let (_folder, store) = store_with(vec![
            work(),
            task("trip", fields! { "list": "work", "section": "To do" }),
            task("hotel", fields! { "parent": "trip", "day": "2026-12-30" }),
        ]);
        let tasks = tasks_in(&store);
        assert_eq!(tasks.place_of(tasks.find("hotel").unwrap()).unwrap(), "Work / To do");
        assert_eq!(tasks.lists[0].open, 1, "the subtask is counted with its task");
    }

    #[test]
    fn a_task_whose_list_is_gone_is_in_the_inbox() {
        let (_folder, mut store) = store_with(vec![work(), task("a", fields! { "list": "work" })]);
        store.commit(Author::Me, vec![Change::drop("list", "work")]).unwrap();
        assert_eq!(tasks_in(&store).open[0].list, None);
    }

    #[test]
    fn lists_stand_in_the_order_a_person_gave_them() {
        let list = |name: &str| new_list(name, &[]);
        let (_folder, mut store) = store_with(vec![list("Work"), list("Home"), list("Garden")]);
        let titles = |store: &Store| {
            tasks_in(store).lists.into_iter().map(|list| list.title).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(titles(&store), "Work Home Garden");
        let first = tasks_in(&store).lists[0].order.clone();
        let order = rank::between(None, Some(&first), "garden");
        store.commit(Author::Me, vec![Change::set("list", "garden", fields! { "order": order })]).unwrap();
        assert_eq!(titles(&store), "Garden Work Home");
    }

    #[test]
    fn what_waits_for_a_day_is_left_over_or_has_no_date_and_stands_by_list() {
        let (_folder, store) = store_with(vec![
            work(),
            task("idea", fields! {}),
            task("quote", fields! { "list": "work" }),
            task("late", fields! { "list": "work", "day": "2026-12-20" }),
            task("trip", fields! { "day": "2026-12-20", "last_day": "2026-12-28" }),
            task("planned", fields! { "day": "2026-12-27" }),
            task("this month", fields! { "month": "2026-12" }),
            task("in spring", fields! { "month": "2027-03" }),
            task("finished", fields! { "state": "done" }),
        ]);
        let tasks = tasks_in(&store);
        let shown: Vec<(Option<&str>, Vec<&str>)> = tasks
            .to_plan(date(2026, 12, 27))
            .into_iter()
            .map(|(list, tasks)| {
                let texts = tasks.iter().map(|entry| entry.text.as_str()).collect();
                (list.map(|list| list.title.as_str()), texts)
            })
            .collect();
        assert_eq!(shown, [(None, vec!["idea", "this month"]), (Some("Work"), vec!["late", "quote"])]);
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
