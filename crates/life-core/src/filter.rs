use crate::tasks::{INBOX, List, Tasks};
use crate::today::{Entry, EntryState};
use jiff::ToSpan;
use jiff::civil::Date;
use std::collections::BTreeSet;

pub const DAYS_AHEAD: i64 = 6;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Filter {
    Today,
    Tomorrow,
    NextDays,
    Inbox,
    All,
    Done,
    List(String),
    Tag(String),
}

impl Filter {
    pub const SMART: [Self; 6] =
        [Self::Today, Self::Tomorrow, Self::NextDays, Self::Inbox, Self::All, Self::Done];
    pub const NAMES: &str = "today, tomorrow, next, inbox, all, done, a list like ~work or a tag like #calls";

    pub fn read(text: &str, tasks: &Tasks) -> Option<Self> {
        let text = text.trim();
        if let Some(tag) = text.strip_prefix('#') {
            let tag = crate::schema::slug(tag);
            return tasks.tags.contains_key(&tag).then_some(Self::Tag(tag));
        }
        let smart = Self::SMART.into_iter().find(|filter| filter.name().eq_ignore_ascii_case(text));
        smart.or_else(|| {
            let typed = text.strip_prefix('~').unwrap_or(text);
            let named = || tasks.lists.iter().filter(|list| list.is_named(typed));
            let list = named().find(|list| list.is_active()).or_else(|| named().next())?;
            Some(Self::List(list.reference.clone()))
        })
    }

    pub fn name(&self) -> String {
        match self {
            Self::Today => "today".to_owned(),
            Self::Tomorrow => "tomorrow".to_owned(),
            Self::NextDays => "next".to_owned(),
            Self::Inbox => "inbox".to_owned(),
            Self::All => "all".to_owned(),
            Self::Done => "done".to_owned(),
            Self::List(list) => format!("~{list}"),
            Self::Tag(tag) => format!("#{tag}"),
        }
    }

    pub fn title(&self, tasks: &Tasks) -> String {
        match self {
            Self::Today => "Today".to_owned(),
            Self::Tomorrow => "Tomorrow".to_owned(),
            Self::NextDays => "Next 7 days".to_owned(),
            Self::Inbox => INBOX.to_owned(),
            Self::All => "All".to_owned(),
            Self::Done => "Done".to_owned(),
            Self::List(list) => tasks.list(list).map_or_else(|| list.clone(), |list| list.title.clone()),
            Self::Tag(tag) => format!("#{tag}"),
        }
    }

    pub fn list<'a>(&self, tasks: &'a Tasks) -> Option<&'a List> {
        let Self::List(list) = self else { return None };
        tasks.list(list)
    }

    pub fn is_there(&self, tasks: &Tasks) -> bool {
        match self {
            Self::List(list) => tasks.list(list).is_some(),
            Self::Tag(tag) => tasks.tags.contains_key(tag),
            _ => true,
        }
    }

    pub fn is_about_days(&self) -> bool {
        matches!(self, Self::Today | Self::Tomorrow | Self::NextDays)
    }

    pub fn holds(&self, entry: &Entry, today: Date) -> bool {
        match self {
            Self::Done => entry.state == EntryState::Done,
            Self::Today => is_for(entry, today),
            Self::Tomorrow => entry.is_on(today.saturating_add(1.day())),
            Self::NextDays => {
                let last = today.saturating_add(DAYS_AHEAD.days());
                entry.day_nearest(today).is_some_and(|day| (today..=last).contains(&day))
            }
            Self::Inbox => entry.list.is_none(),
            Self::All => true,
            Self::List(list) => entry.list.as_ref() == Some(list),
            Self::Tag(tag) => entry.tags.contains(tag),
        }
    }

    pub fn tasks<'a>(&self, tasks: &'a Tasks, today: Date) -> Vec<&'a Entry> {
        let from = if *self == Self::Done { &tasks.done } else { &tasks.open };
        self.among(from, EntryState::Open, today)
    }

    pub fn finished<'a>(&self, tasks: &'a Tasks, today: Date) -> Vec<&'a Entry> {
        match self {
            Self::Today => tasks.done.iter().filter(|entry| entry.is_on(today)).collect(),
            Self::Inbox | Self::List(_) | Self::Tag(_) => {
                let mut finished = self.among(&tasks.done, EntryState::Done, today);
                finished.sort_by_key(|entry| std::cmp::Reverse(entry.day));
                finished
            }
            Self::Tomorrow | Self::NextDays | Self::All | Self::Done => Vec::new(),
        }
    }

    fn among<'a>(&self, from: &'a [Entry], state: EntryState, today: Date) -> Vec<&'a Entry> {
        let mut found: Vec<&Entry> = from.iter().filter(|entry| self.holds(entry, today)).collect();
        if !matches!(self, Self::Inbox | Self::List(_) | Self::Tag(_)) {
            return found;
        }
        if matches!(self, Self::Tag(_)) {
            let is_hidden = |subtask: &&Entry| !subtask.has_date() && subtask.state == state;
            let inside = from.iter().flat_map(|entry| &entry.subtasks).filter(is_hidden);
            found.extend(inside.filter(|subtask| self.holds(subtask, today)));
        }
        let shown: BTreeSet<&str> = found.iter().map(|entry| entry.reference.as_str()).collect();
        found.retain(|entry| entry.parent.as_deref().is_none_or(|parent| !shown.contains(parent)));
        found
    }
}

fn is_for(entry: &Entry, today: Date) -> bool {
    match (entry.day, &entry.month) {
        (Some(day), _) => day <= today,
        (None, Some(month)) => *month <= today.strftime("%Y-%m").to_string(),
        (None, None) => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::today::every_entry;
    use crate::{Author, Change, Fields, Store, fields};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn tasks() -> Tasks {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let task = |reference: &str, more: Fields| {
            let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
            fields.extend(more);
            Change::set("entry", reference, fields)
        };
        let changes = vec![
            Change::set("list", "work", fields! { "title": "Day job", "state": "active" }),
            Change::set("list", "attic", fields! { "title": "Attic", "state": "archived" }),
            task("late", fields! { "day": "2026-12-20" }),
            task("this-month", fields! { "month": "2026-12" }),
            task("now", fields! { "day": TODAY, "list": "work" }),
            task("tomorrow", fields! { "day": "2026-12-28", "tags": ["calls"] }),
            task("weekend", fields! { "day": "2027-01-02" }),
            task("next-week", fields! { "day": "2027-01-03" }),
            task("trip", fields! { "list": "work", "tags": ["calls"] }),
            task("tickets", fields! { "parent": "trip", "day": "2026-12-28", "tags": ["calls"] }),
            task("someday", fields! {}),
            task("a-call-inside", fields! { "parent": "someday", "tags": ["calls"] }),
            task("finished", fields! { "state": "done", "day": TODAY, "list": "work" }),
            task("finished-before", fields! { "state": "done", "day": "2026-12-01" }),
            task("dropped", fields! { "state": "dropped", "day": TODAY }),
            Change::create(
                "entry",
                fields! { "type": "event", "text": "Dentist", "state": "open", "day": TODAY },
            ),
        ];
        store.commit(Author::Me, changes).unwrap();
        Tasks::of(&store, &every_entry(&store, TODAY))
    }

    fn texts(entries: Vec<&Entry>) -> Vec<&str> {
        entries.into_iter().map(|entry| entry.text.as_str()).collect()
    }

    #[test]
    fn every_filter_holds_the_tasks_a_person_expects() {
        let tasks = tasks();
        let work = Filter::List("work".to_owned());
        let calls = Filter::Tag("calls".to_owned());
        for (filter, open, finished) in [
            (Filter::Today, &["late", "this-month", "now"][..], &["finished"][..]),
            (Filter::Tomorrow, &["tomorrow", "tickets"], &[]),
            (Filter::NextDays, &["now", "tomorrow", "weekend", "tickets"], &[]),
            (
                Filter::Inbox,
                &["late", "this-month", "tomorrow", "weekend", "next-week", "someday"],
                &["finished-before"],
            ),
            (Filter::Done, &["finished", "finished-before"], &[]),
            (work, &["now", "trip"], &["finished"]),
            (calls, &["tomorrow", "trip", "a-call-inside"], &[]),
        ] {
            assert_eq!(texts(filter.tasks(&tasks, TODAY)), open, "{filter:?}");
            assert_eq!(texts(filter.finished(&tasks, TODAY)), finished, "{filter:?}");
        }
        assert_eq!(Filter::All.tasks(&tasks, TODAY).len(), tasks.open.len());
    }

    #[test]
    fn a_filter_is_named_the_way_a_person_types_it() {
        let tasks = tasks();
        for (typed, name, title) in [
            ("Today", "today", "Today"),
            ("next", "next", "Next 7 days"),
            ("inbox", "inbox", "Inbox"),
            ("~work", "~work", "Day job"),
            ("day job", "~work", "Day job"),
            ("attic", "~attic", "Attic"),
            ("#Calls", "#calls", "#calls"),
        ] {
            let filter = Filter::read(typed, &tasks).unwrap();
            assert_eq!((filter.name().as_str(), filter.title(&tasks).as_str()), (name, title));
            assert_eq!(Filter::read(&filter.name(), &tasks), Some(filter));
        }
        for typed in ["", "~nothing", "#nothing", "someday"] {
            assert_eq!(Filter::read(typed, &tasks), None, "{typed}");
        }
    }
}
