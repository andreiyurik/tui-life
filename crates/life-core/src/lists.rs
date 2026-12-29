use crate::big_goal::{Tied, untie};
use crate::event::{Change, Value};
use crate::fields;
use crate::link::{self, Owner};
use crate::money::capitalized;
use crate::project::{detach_all, drop_record};
use crate::rank;
use crate::schema::slug;
use crate::store::{Record, Store};
use crate::tasks::{List, ListState, Tasks, new_list};

pub fn list_named(title: &str, tasks: &Tasks) -> Option<(String, Vec<Change>)> {
    let title = capitalized(title.trim());
    if slug(&title).is_empty() {
        return None;
    }
    let same_title = |list: &&List| slug(&list.title) == slug(&title);
    if let Some(list) = tasks.lists.iter().find(same_title) {
        let wakes = (!list.is_active()).then(|| put_in_state(&list.reference, ListState::Active));
        return Some((list.reference.clone(), wakes.into_iter().collect()));
    }
    let is_free = |reference: &String| tasks.list(reference).is_none();
    let numbered = (2..).map(|number| format!("{}-{number}", slug(&title)));
    let reference = std::iter::once(slug(&title)).chain(numbered).find(is_free)?;
    let change = match new_list(&title, &[]) {
        Change::Set { kind, fields, .. } => Change::Set { kind, reference: Some(reference.clone()), fields },
        change @ Change::Drop { .. } => change,
    };
    Some((reference, vec![change]))
}

pub fn beside(places: &[(&str, &str)], own: &str, target: &str, is_after: bool) -> Option<String> {
    let others: Vec<&(&str, &str)> = places.iter().filter(|(name, _)| *name != own).collect();
    let place = others.iter().position(|(name, _)| *name == target)? + usize::from(is_after);
    let order = |index: usize| others.get(index).map(|(_, order)| *order);
    let above = place.checked_sub(1).and_then(order);
    Some(match order(place) {
        Some(below) => rank::between(above, Some(below), own),
        None => rank::at_the_end(above, own),
    })
}

pub fn put_in_state(list: &str, state: ListState) -> Change {
    Change::set("list", list, fields! { "state": state })
}

pub fn drop_list(store: &Store, list: &str) -> Vec<Change> {
    let inside = store.records("entry").filter(|record| text_of(record, "list") == Some(list));
    let cleared = |record: &Record| {
        let mut fields = fields! { "list": Value::Null };
        if record.fields.contains_key("section") {
            fields.extend(fields! { "section": Value::Null });
        }
        Change::set("entry", &record.reference, fields)
    };
    let nothing = Value::Null;
    let emptied = fields! { "sections": nothing, "folder": nothing, "color": nothing, "order": nothing };
    let last = [Change::set("list", list, emptied), Change::drop("list", list)];
    let project = drop_record(store, list);
    let tie = untie(store, Tied::List(list));
    let links = link::drop_all(store, Owner::List(list));
    let own = detach_all(store, list).chain(tie).chain(links).chain(project);
    inside.map(cleared).chain(own).chain(last).collect()
}

pub fn add_section(list: &List, title: &str) -> Option<Change> {
    let title = capitalized(title.trim());
    if slug(&title).is_empty() || list.section(&title).is_some() {
        return None;
    }
    Some(with_sections(list, list.sections.iter().cloned().chain([title]).collect()))
}

pub fn rename_section(store: &Store, list: &List, from: &str, to: &str) -> Vec<Change> {
    let to = to.trim();
    if to.is_empty() || to == from {
        return Vec::new();
    }
    let mut sections = list.sections.clone();
    let is_joined = sections.iter().any(|section| section == to);
    if is_joined {
        sections.retain(|section| section != from);
    } else if let Some(section) = sections.iter_mut().find(|section| *section == from) {
        to.clone_into(section);
    }
    let mut changes = vec![with_sections(list, sections)];
    changes.extend(in_section(store, &list.reference, from, &Value::from(to)));
    changes
}

pub fn remove_section(store: &Store, list: &List, section: &str) -> Vec<Change> {
    let sections = list.sections.iter().filter(|one| *one != section).cloned().collect();
    let mut changes = vec![with_sections(list, sections)];
    changes.extend(in_section(store, &list.reference, section, &Value::Null));
    changes
}

pub fn move_section(list: &List, section: &str, to: usize) -> Option<Change> {
    let from = list.sections.iter().position(|one| one == section)?;
    let mut sections = list.sections.clone();
    let moved = sections.remove(from);
    sections.insert(to.min(sections.len()), moved);
    (sections != list.sections).then(|| with_sections(list, sections))
}

fn with_sections(list: &List, sections: Vec<String>) -> Change {
    Change::set("list", &list.reference, fields! { "sections": sections })
}

fn in_section(store: &Store, list: &str, section: &str, to: &Value) -> Vec<Change> {
    let is_inside = |record: &&Record| {
        text_of(record, "list") == Some(list) && text_of(record, "section") == Some(section)
    };
    let inside = store.records("entry").filter(is_inside);
    inside.map(|record| Change::set("entry", &record.reference, fields! { "section": to })).collect()
}

fn text_of<'a>(record: &'a Record, field: &str) -> Option<&'a str> {
    record.fields.get(field).and_then(Value::as_str)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::today::every_entry;
    use crate::{Author, Fields};
    use jiff::civil::date;

    struct Home {
        _folder: tempfile::TempDir,
        store: Store,
    }

    impl Home {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let mut store = Store::open(folder.path(), "desktop").unwrap();
            let task = |reference: &str, more: Fields| {
                let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
                fields.extend(more);
                Change::set("entry", reference, fields)
            };
            let sections = ["To do", "Waiting"];
            let work = fields! { "title": "Work", "state": "active", "sections": sections };
            let changes = vec![
                Change::set("list", "work", work),
                task("a", fields! { "list": "work", "section": "To do" }),
                task("b", fields! { "list": "work", "section": "To do", "state": "done" }),
                task("c", fields! { "list": "work" }),
                task("d", fields! {}),
            ];
            store.commit(Author::Me, changes).unwrap();
            Self { _folder: folder, store }
        }

        fn save(&mut self, changes: Vec<Change>) {
            self.store.commit(Author::Me, changes).unwrap();
        }

        fn tasks(&self) -> Tasks {
            Tasks::of(&self.store, &every_entry(&self.store, date(2026, 12, 27)))
        }

        fn place(&self, reference: &str) -> String {
            let tasks = self.tasks();
            tasks.place_of(tasks.find(reference).unwrap()).unwrap_or_else(|| "Inbox".to_owned())
        }
    }

    #[test]
    fn a_renamed_section_keeps_its_tasks_in_one_change() {
        let mut home = Home::new();
        home.save(rename_section(&home.store, &home.tasks().lists[0], "To do", "Now"));
        assert_eq!(home.tasks().lists[0].sections, ["Now", "Waiting"]);
        assert_eq!(["a", "b", "c"].map(|name| home.place(name)), ["Work / Now", "Work / Now", "Work"]);
        home.store.undo(Author::Me).unwrap();
        assert_eq!((home.place("a"), home.place("b")), ("Work / To do".into(), "Work / To do".into()));
        home.save(rename_section(&home.store, &home.tasks().lists[0], "To do", "Waiting"));
        assert_eq!(home.tasks().lists[0].sections, ["Waiting"], "two sections of one name become one");
        assert_eq!(home.place("a"), "Work / Waiting");
    }

    #[test]
    fn sections_are_added_moved_and_removed_without_losing_a_task() {
        let mut home = Home::new();
        let work = home.tasks().lists[0].clone();
        assert_eq!(add_section(&work, "to do"), None, "it is there already");
        home.save(vec![add_section(&work, "ideas").unwrap()]);
        home.save(vec![move_section(&home.tasks().lists[0], "Ideas", 0).unwrap()]);
        assert_eq!(home.tasks().lists[0].sections, ["Ideas", "To do", "Waiting"]);
        assert_eq!(move_section(&home.tasks().lists[0], "Waiting", 9), None);
        home.save(remove_section(&home.store, &home.tasks().lists[0], "To do"));
        assert_eq!(home.tasks().lists[0].sections, ["Ideas", "Waiting"]);
        assert_eq!(home.place("a"), "Work");
    }

    #[test]
    fn a_dropped_list_leaves_its_tasks_in_the_inbox_and_comes_back_with_undo() {
        let mut home = Home::new();
        home.save(drop_list(&home.store, "work"));
        assert!(home.tasks().lists.is_empty());
        assert_eq!(home.tasks().open.len(), 3);
        assert_eq!(["a", "b", "c"].map(|name| home.place(name)), ["Inbox", "Inbox", "Inbox"]);
        home.store.undo(Author::Me).unwrap();
        assert_eq!((home.place("a").as_str(), home.tasks().lists[0].sections.len()), ("Work / To do", 2));
    }

    #[test]
    fn a_new_list_never_takes_the_place_of_another_one() {
        let mut home = Home::new();
        let (reference, changes) = list_named("side project", &home.tasks()).unwrap();
        assert_eq!(reference, "side-project");
        home.save(changes);
        assert_eq!(home.tasks().lists[1].title, "Side project");
        assert_eq!(list_named("WORK", &home.tasks()), Some(("work".to_owned(), vec![])));
        home.save(vec![Change::set("list", "work", fields! { "title": "Day job" })]);
        let (reference, changes) = list_named("Work", &home.tasks()).unwrap();
        assert_eq!(reference, "work-2");
        home.save(changes);
        assert_eq!(home.tasks().lists.iter().filter(|list| list.is_active()).count(), 3);
        home.save(vec![put_in_state("work-2", ListState::Archived)]);
        let (reference, changes) = list_named("Work", &home.tasks()).unwrap();
        assert_eq!((reference.as_str(), changes.len()), ("work-2", 1), "an archived list comes back");
        assert_eq!(list_named(" ~ ", &home.tasks()), None);
    }

    #[test]
    fn a_dropped_list_can_be_made_again() {
        let mut home = Home::new();
        home.save(drop_list(&home.store, "work"));
        let (reference, changes) = list_named("Work", &home.tasks()).unwrap();
        home.save(changes);
        assert_eq!((reference.as_str(), home.tasks().lists[0].sections.len()), ("work", 0));
    }
}
