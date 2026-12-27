use crate::event::{Fields, Value};
use crate::fields;
use crate::filter::{DAYS_AHEAD, Filter};
use crate::rank;
use crate::tasks::Tasks;
use crate::today::{Entry, Priority, importance};
use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::cmp::Ordering;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Grouping {
    Section,
    Date,
    Priority,
    List,
    Tag,
    None,
}

impl Grouping {
    pub fn title(self) -> &'static str {
        match self {
            Self::Section => "Section",
            Self::Date => "Date",
            Self::Priority => "Priority",
            Self::List => "List",
            Self::Tag => "Tag",
            Self::None => "No groups",
        }
    }

    pub fn offered(filter: &Filter, tasks: &Tasks) -> Vec<Self> {
        let has_sections = filter.list(tasks).is_some_and(|list| !list.sections.is_empty());
        let has_tags = !tasks.tags.is_empty() && !matches!(filter, Filter::Tag(_));
        let has_lists = !tasks.lists.is_empty() && !matches!(filter, Filter::List(_) | Filter::Inbox);
        [
            (has_sections, Self::Section),
            (*filter != Filter::Tomorrow, Self::Date),
            (*filter != Filter::Done, Self::Priority),
            (has_lists, Self::List),
            (has_tags, Self::Tag),
            (true, Self::None),
        ]
        .into_iter()
        .filter_map(|(is_offered, grouping)| is_offered.then_some(grouping))
        .collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sorting {
    Hand,
    Date,
    Priority,
    Title,
}

impl Sorting {
    pub const ALL: [Self; 4] = [Self::Hand, Self::Date, Self::Priority, Self::Title];

    pub fn title(self) -> &'static str {
        match self {
            Self::Hand => "By hand",
            Self::Date => "Date",
            Self::Priority => "Priority",
            Self::Title => "Title",
        }
    }

    pub fn leaves_to_the_hand(self, one: &Entry, other: &Entry) -> bool {
        self.compare(one, other).is_eq()
    }

    fn compare(self, one: &Entry, other: &Entry) -> Ordering {
        match self {
            Self::Hand => Ordering::Equal,
            Self::Date => {
                date_of(one).cmp(&date_of(other)).then_with(|| importance(one).cmp(&importance(other)))
            }
            Self::Priority => {
                let level =
                    |entry: &Entry| (entry.priority.map_or(u8::MAX, |priority| priority as u8), !entry.top);
                level(one).cmp(&level(other)).then_with(|| date_of(one).cmp(&date_of(other)))
            }
            Self::Title => one.text.to_lowercase().cmp(&other.text.to_lowercase()),
        }
    }
}

fn date_of(entry: &Entry) -> (bool, Option<Date>, Option<&str>) {
    let month = entry.month.as_deref().filter(|_| entry.day.is_none());
    let last_of_month =
        month.and_then(|month| Some(format!("{month}-01").parse::<Date>().ok()?.last_of_month()));
    (!entry.has_date(), entry.day.or(last_of_month), month)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Arrangement {
    pub group: Grouping,
    pub sort: Sorting,
}

impl Arrangement {
    pub fn usual(filter: &Filter, tasks: &Tasks) -> Self {
        let (group, sort) = match filter {
            Filter::List(_) if Grouping::offered(filter, tasks).contains(&Grouping::Section) => {
                (Grouping::Section, Sorting::Hand)
            }
            Filter::List(_) => (Grouping::None, Sorting::Hand),
            Filter::Inbox => (Grouping::Date, Sorting::Hand),
            _ => (Grouping::Date, Sorting::Date),
        };
        Self { group, sort }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Span {
    Earlier,
    Today,
    Tomorrow,
    NextDays,
    ThisMonth,
    Later,
    Someday,
}

impl Span {
    const ALL: [Self; 7] = [
        Self::Earlier,
        Self::Today,
        Self::Tomorrow,
        Self::NextDays,
        Self::ThisMonth,
        Self::Later,
        Self::Someday,
    ];

    pub fn of(entry: &Entry, today: Date) -> Self {
        let month = today.strftime("%Y-%m").to_string();
        match (entry.day_nearest(today), &entry.month) {
            (Some(day), _) if day < today => Self::Earlier,
            (Some(day), _) if day == today => Self::Today,
            (Some(day), _) if day == today.saturating_add(1.day()) => Self::Tomorrow,
            (Some(day), _) if day <= today.saturating_add(DAYS_AHEAD.days()) => Self::NextDays,
            (Some(_), _) => Self::Later,
            (None, Some(planned)) => match planned.cmp(&month) {
                Ordering::Less => Self::Earlier,
                Ordering::Equal => Self::ThisMonth,
                Ordering::Greater => Self::Later,
            },
            (None, None) => Self::Someday,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Earlier => "Left from earlier",
            Self::Today => "Today",
            Self::Tomorrow => "Tomorrow",
            Self::NextDays => "Next 7 days",
            Self::ThisMonth => "This month",
            Self::Later => "Later",
            Self::Someday => "Without a date",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GroupKey {
    Everything,
    Section(Option<String>),
    Span(Span),
    Day(Option<Date>),
    Priority(Option<Priority>),
    List(Option<String>),
    Tag(Option<String>),
    Finished,
}

impl GroupKey {
    pub fn name(&self) -> String {
        let named = |kind: &str, name: Option<&str>| format!("{kind} {}", name.unwrap_or("none"));
        match self {
            Self::Everything => "everything".to_owned(),
            Self::Section(section) => named("section", section.as_deref()),
            Self::Span(span) => named("date", Some(span.title())),
            Self::Day(day) => named("day", day.map(|day| day.to_string()).as_deref()),
            Self::Priority(priority) => named("priority", priority.map(Priority::name)),
            Self::List(list) => named("list", list.as_deref()),
            Self::Tag(tag) => named("tag", tag.as_deref()),
            Self::Finished => "finished".to_owned(),
        }
    }

    pub fn title(&self, tasks: &Tasks, today: Date) -> String {
        match self {
            Self::Everything => String::new(),
            Self::Section(section) => section.clone().unwrap_or_else(|| "Without a section".to_owned()),
            Self::Span(span) => span.title().to_owned(),
            Self::Day(None) => "Without a date".to_owned(),
            Self::Day(Some(day)) => day_title(*day, today),
            Self::Priority(None) => "Without a priority".to_owned(),
            Self::Priority(Some(priority)) => {
                format!("{} priority", crate::money::capitalized(priority.name()))
            }
            Self::List(None) => crate::tasks::INBOX.to_owned(),
            Self::List(Some(list)) => {
                tasks.list(list).map_or_else(|| list.clone(), |list| list.title.clone())
            }
            Self::Tag(None) => "Without tags".to_owned(),
            Self::Tag(Some(tag)) => format!("#{tag}"),
            Self::Finished => "Done".to_owned(),
        }
    }

    pub fn joining(&self, entry: &Entry, today: Date) -> Option<Fields> {
        let on = |day: Date| fields! { "day": day, "month": Value::Null };
        let fields = match self {
            Self::Everything => Fields::new(),
            Self::Section(section) => fields! { "section": section },
            Self::Span(Span::Today) => on(today),
            Self::Span(Span::Tomorrow) => on(today.saturating_add(1.day())),
            Self::Span(Span::ThisMonth) => {
                fields! { "day": Value::Null, "month": today.strftime("%Y-%m").to_string() }
            }
            Self::Span(Span::Someday) | Self::Day(None) => {
                fields! { "day": Value::Null, "month": Value::Null }
            }
            Self::Day(Some(day)) => on(*day),
            Self::Priority(priority) => fields! { "priority": priority },
            Self::List(list) if *list == entry.list => Fields::new(),
            Self::List(list) => fields! { "list": list, "section": Value::Null },
            Self::Tag(None) => fields! { "tags": Value::Null },
            Self::Tag(Some(tag)) => {
                let others = entry.tags.iter().skip(1).filter(|other| *other != tag);
                fields! { "tags": std::iter::once(tag).chain(others).collect::<Vec<_>>() }
            }
            Self::Span(Span::Earlier | Span::NextDays | Span::Later) | Self::Finished => return None,
        };
        Some(fields)
    }
}

pub fn day_title(day: Date, today: Date) -> String {
    let name = day.strftime("%A, %-d %B").to_string();
    match (day.duration_since(today).as_hours() / 24, day.year() == today.year()) {
        (0, _) => format!("Today, {}", day.strftime("%-d %B")),
        (1, _) => format!("Tomorrow, {}", day.strftime("%-d %B")),
        (-1, _) => format!("Yesterday, {}", day.strftime("%-d %B")),
        (_, true) => name,
        (_, false) => format!("{name} {}", day.year()),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group<'a> {
    pub key: GroupKey,
    pub title: String,
    pub tasks: Vec<&'a Entry>,
}

pub fn groups<'a>(
    tasks: &'a Tasks,
    filter: &Filter,
    arrangement: Arrangement,
    today: Date,
) -> Vec<Group<'a>> {
    let Arrangement { group, sort } = arrangement;
    let is_by_day = matches!(filter, Filter::NextDays | Filter::Done);
    let place = |entry: &Entry| -> (usize, GroupKey) {
        let last = usize::MAX;
        match group {
            Grouping::Section => {
                let sections = filter.list(tasks).map_or(&[][..], |list| &list.sections);
                let at = entry.section.as_ref().and_then(|own| sections.iter().position(|one| one == own));
                (at.map_or(0, |at| at + 1), GroupKey::Section(entry.section.clone()))
            }
            Grouping::Date if is_by_day => {
                let day = if *filter == Filter::Done { entry.day } else { entry.day_nearest(today) };
                let days = day.map(|day| day.duration_since(today).as_hours() / 24);
                let nearest = |days: i64| if *filter == Filter::Done { -days } else { days };
                let at = days.map_or(last, |days| (nearest(days) + i64::from(i32::MAX)) as usize);
                (at, GroupKey::Day(day))
            }
            Grouping::Date => {
                let is_tomorrow = *filter == Filter::Tomorrow;
                let span = if is_tomorrow { Span::Tomorrow } else { Span::of(entry, today) };
                (Span::ALL.iter().position(|one| *one == span).unwrap_or(last), GroupKey::Span(span))
            }
            Grouping::Priority => (
                entry.priority.map_or(last, |priority| priority as usize),
                GroupKey::Priority(entry.priority),
            ),
            Grouping::List => {
                let at = entry.list.as_ref();
                let at = at.and_then(|own| tasks.lists.iter().position(|list| list.reference == *own));
                (at.map_or(0, |at| at + 1), GroupKey::List(entry.list.clone()))
            }
            Grouping::Tag => {
                let tag = entry.tags.first().cloned();
                (if tag.is_some() { 0 } else { 1 }, GroupKey::Tag(tag))
            }
            Grouping::None => (0, GroupKey::Everything),
        }
    };
    let mut found: BTreeMap<(usize, GroupKey), Vec<&Entry>> = BTreeMap::new();
    if group == Grouping::Section
        && let Some(list) = filter.list(tasks)
    {
        for (at, section) in list.sections.iter().enumerate() {
            found.insert((at + 1, GroupKey::Section(Some(section.clone()))), Vec::new());
        }
    }
    for entry in filter.tasks(tasks, today) {
        found.entry(place(entry)).or_default().push(entry);
    }
    let mut groups: Vec<Group<'_>> = found
        .into_iter()
        .map(|((_, key), mut inside)| {
            inside.sort_by(|one, other| sort.compare(one, other).then_with(|| one.order.cmp(&other.order)));
            Group { title: key.title(tasks, today), key, tasks: inside }
        })
        .collect();
    let finished = filter.finished(tasks, today);
    if !finished.is_empty() {
        let key = GroupKey::Finished;
        groups.push(Group { title: key.title(tasks, today), key, tasks: finished });
    }
    groups
}

pub fn between(above: Option<&Entry>, below: Option<&Entry>, moved: &[&Entry]) -> Vec<String> {
    let order = |entry: Option<&'_ Entry>| entry.map(|entry| entry.order.clone());
    let (above, below) = (order(above), order(below));
    rank::several(above.as_deref(), below.as_deref(), moved.iter().map(|entry| entry.reference.as_str()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::today::every_entry;
    use crate::{Author, Change, Store};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    struct Home {
        _folder: tempfile::TempDir,
        store: Store,
    }

    impl Home {
        fn with(changes: Vec<Change>) -> Self {
            let folder = tempfile::tempdir().unwrap();
            let mut store = Store::open(folder.path(), "desktop").unwrap();
            store.commit(Author::Me, changes).unwrap();
            Self { _folder: folder, store }
        }

        fn tasks(&self) -> Tasks {
            Tasks::of(&self.store, &every_entry(&self.store, TODAY))
        }
    }

    fn task(reference: &str, more: Fields) -> Change {
        let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
        fields.extend(more);
        Change::set("entry", reference, fields)
    }

    fn work() -> Change {
        let sections = ["To do", "Waiting", "Ideas"];
        Change::set("list", "work", fields! { "title": "Work", "state": "active", "sections": sections })
    }

    fn told(tasks: &Tasks, filter: &Filter, arrangement: Arrangement) -> Vec<String> {
        groups(tasks, filter, arrangement, TODAY)
            .into_iter()
            .map(|group| {
                let texts: Vec<&str> = group.tasks.iter().map(|entry| entry.text.as_str()).collect();
                format!("{}: {}", group.title, texts.join(" ")).trim_end().to_owned()
            })
            .collect()
    }

    #[test]
    fn a_list_with_sections_shows_them_in_their_order_also_when_they_are_empty() {
        let home = Home::with(vec![
            work(),
            task("a", fields! { "list": "work", "section": "Waiting" }),
            task("b", fields! { "list": "work" }),
            task("c", fields! { "list": "work", "section": "To do" }),
            task("d", fields! { "list": "work", "section": "To do", "state": "done" }),
        ]);
        let (tasks, work) = (home.tasks(), Filter::List("work".to_owned()));
        let usual = Arrangement::usual(&work, &tasks);
        assert_eq!(
            told(&tasks, &work, usual),
            ["Without a section: b", "To do: c", "Waiting: a", "Ideas:", "Done: d"]
        );
        let flat = Arrangement { group: Grouping::None, sort: Sorting::Title };
        assert_eq!(told(&tasks, &work, flat), [": a b c", "Done: d"]);
    }

    #[test]
    fn dates_are_grouped_from_the_past_to_someday() {
        let home = Home::with(vec![
            task("someday", fields! {}),
            task("spring", fields! { "month": "2027-04" }),
            task("month", fields! { "month": "2026-12" }),
            task("later", fields! { "day": "2027-01-20" }),
            task("week", fields! { "day": "2027-01-01" }),
            task("noon", fields! { "day": TODAY, "time": "12:00" }),
            task("early", fields! { "day": TODAY, "time": "08:00" }),
            task("tomorrow", fields! { "day": "2026-12-28" }),
            task("late", fields! { "day": "2026-12-25" }),
            task("later-than-late", fields! { "day": "2026-12-26" }),
        ]);
        let tasks = home.tasks();
        assert_eq!(
            told(&tasks, &Filter::All, Arrangement::usual(&Filter::All, &tasks)),
            [
                "Left from earlier: late later-than-late",
                "Today: early noon",
                "Tomorrow: tomorrow",
                "Next 7 days: week",
                "This month: month",
                "Later: later spring",
                "Without a date: someday",
            ]
        );
        assert_eq!(
            told(&tasks, &Filter::NextDays, Arrangement::usual(&Filter::NextDays, &tasks)),
            [
                "Today, 27 December: early noon",
                "Tomorrow, 28 December: tomorrow",
                "Friday, 1 January 2027: week"
            ]
        );
    }

    #[test]
    fn finished_tasks_stand_by_day_from_the_newest() {
        let done = |reference: &str, day: &str| task(reference, fields! { "state": "done", "day": day });
        let home = Home::with(vec![
            done("old", "2026-11-02"),
            done("now", "2026-12-27"),
            done("before", "2026-12-26"),
            task("undated", fields! { "state": "done" }),
        ]);
        let tasks = home.tasks();
        assert_eq!(
            told(&tasks, &Filter::Done, Arrangement::usual(&Filter::Done, &tasks)),
            [
                "Today, 27 December: now",
                "Yesterday, 26 December: before",
                "Monday, 2 November: old",
                "Without a date: undated",
            ]
        );
    }

    #[test]
    fn the_same_tasks_can_be_grouped_by_priority_list_and_tag() {
        let home = Home::with(vec![
            work(),
            task("a", fields! { "priority": "low", "list": "work" }),
            task("b", fields! { "priority": "high", "tags": ["deep", "calls"] }),
            task("c", fields! { "tags": ["calls"] }),
        ]);
        let tasks = home.tasks();
        let by = |group| told(&tasks, &Filter::All, Arrangement { group, sort: Sorting::Hand });
        assert_eq!(by(Grouping::Priority), ["High priority: b", "Low priority: a", "Without a priority: c"]);
        assert_eq!(by(Grouping::List), ["Inbox: b c", "Work: a"]);
        assert_eq!(by(Grouping::Tag), ["#calls: c", "#deep: b", "Without tags: a"]);
    }

    #[test]
    fn a_task_that_joins_a_group_gets_its_fields() {
        let home = Home::with(vec![task("a", fields! { "tags": ["deep", "calls"] })]);
        let tasks = home.tasks();
        let entry = &tasks.open[0];
        let joined = |key: GroupKey| key.joining(entry, TODAY);
        assert_eq!(joined(GroupKey::Section(Some("Ideas".into()))), Some(fields! { "section": "Ideas" }));
        assert_eq!(joined(GroupKey::Priority(None)), Some(fields! { "priority": Value::Null }));
        assert_eq!(joined(GroupKey::Tag(Some("calls".into()))), Some(fields! { "tags": ["calls"] }));
        assert_eq!(joined(GroupKey::List(None)), Some(Fields::new()));
        let tomorrow = fields! { "day": "2026-12-28", "month": Value::Null };
        assert_eq!(joined(GroupKey::Span(Span::Tomorrow)), Some(tomorrow));
        for key in [GroupKey::Finished, GroupKey::Span(Span::Later), GroupKey::Span(Span::Earlier)] {
            assert_eq!(joined(key), None);
        }
    }

    #[test]
    fn a_task_moved_by_hand_changes_one_record_and_two_devices_agree() {
        let mut home = Home::with(["a", "b", "c", "d"].map(|name| task(name, Fields::new())).to_vec());
        let by_hand = Arrangement { group: Grouping::None, sort: Sorting::Hand };
        let tasks = home.tasks();
        let (first, second, last) = (&tasks.open[0], &tasks.open[1], &tasks.open[3]);
        let ranks = between(Some(first), Some(second), &[last]);
        let change = Change::set("entry", "d", fields! { "order": ranks[0] });
        home.store.commit(Author::Me, vec![change]).unwrap();
        assert_eq!(told(&home.tasks(), &Filter::All, by_hand), [": a d b c"]);
        let mut phone = Store::open(home.store.root(), "phone").unwrap();
        let (on_desktop, on_phone) =
            (between(Some(first), Some(second), &[&tasks.open[2]]), between(None, Some(first), &[second]));
        home.store
            .commit(Author::Me, vec![Change::set("entry", "c", fields! { "order": on_desktop[0] })])
            .unwrap();
        phone.commit(Author::Me, vec![Change::set("entry", "b", fields! { "order": on_phone[0] })]).unwrap();
        home.store.refresh().unwrap();
        phone.refresh().unwrap();
        let shown = told(&home.tasks(), &Filter::All, by_hand);
        let phone = Tasks::of(&phone, &every_entry(&phone, TODAY));
        assert_eq!(shown, told(&phone, &Filter::All, by_hand));
        assert!(shown[0].starts_with(": b a"), "{shown:?}");
    }

    #[test]
    fn a_task_added_after_a_move_to_the_end_is_the_last_one() {
        let mut home = Home::with(["a", "b", "c"].map(|name| task(name, Fields::new())).to_vec());
        let by_hand = Arrangement { group: Grouping::None, sort: Sorting::Hand };
        let tasks = home.tasks();
        let ranks = between(tasks.open.last(), None, &[&tasks.open[0], &tasks.open[1]]);
        let changes = ["a", "b"].iter().zip(ranks);
        let changes =
            changes.map(|(name, rank)| Change::set("entry", *name, fields! { "order": rank })).collect();
        home.store.commit(Author::Me, changes).unwrap();
        home.store.commit(Author::Me, vec![task("d", Fields::new())]).unwrap();
        assert_eq!(told(&home.tasks(), &Filter::All, by_hand), [": c a b d"]);
    }
}
