use crate::capture::Target;
use crate::event::{Fields, Value};
use crate::fields;
use crate::filter::{DAYS_AHEAD, Filter};
use crate::matrix::Quarter;
use crate::rank;
use crate::series::days_between;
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
    Matrix,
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
            Self::Matrix => "Matrix",
            Self::None => "No groups",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        [Self::Section, Self::Date, Self::Priority, Self::List, Self::Tag]
            .into_iter()
            .find(|grouping| grouping.title().eq_ignore_ascii_case(name))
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
    Quarter(Option<Quarter>),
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
            Self::Quarter(quarter) => named("field", quarter.map(Quarter::name)),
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
            Self::Quarter(None) => "In no field".to_owned(),
            Self::Quarter(Some(quarter)) => tasks.matrix.rule(*quarter).title.clone(),
            Self::Finished => "Done".to_owned(),
        }
    }

    pub fn is_usually_folded(&self) -> bool {
        matches!(self, Self::Finished | Self::Quarter(None))
    }

    pub fn target(&self, base: Target, tasks: &Tasks, today: Date) -> Target {
        let blank = serde_json::from_value::<Entry>(serde_json::json!({
            "type": "task", "text": "", "state": "open", "day": base.day, "list": base.list,
            "section": base.section, "tags": base.tags,
        }));
        let joined = blank.ok().and_then(|blank| self.joining(&blank, tasks, today));
        let Some(joined) = joined else { return base };
        let text = |name: &str, usual: Option<String>| match joined.get(name) {
            Some(value) => value.as_str().map(str::to_owned),
            None => usual,
        };
        let tags = joined.get("tags").map(|tags| {
            let names = tags.as_array().into_iter().flatten().filter_map(Value::as_str);
            names.map(str::to_owned).collect::<Vec<_>>()
        });
        Target {
            day: match joined.get("day") {
                Some(day) => day.as_str().and_then(|day| day.parse().ok()),
                None => base.day,
            },
            month: text("month", base.month),
            list: text("list", base.list),
            section: text("section", base.section),
            priority: text("priority", None).and_then(|name| {
                Priority::ALL.into_iter().find(|priority| priority.name() == name).or(base.priority)
            }),
            is_top: joined.get("top").and_then(Value::as_bool).unwrap_or(base.is_top),
            tags: tags.unwrap_or(base.tags),
            ..Target::default()
        }
    }

    pub fn joining(&self, entry: &Entry, tasks: &Tasks, today: Date) -> Option<Fields> {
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
            Self::Quarter(Some(quarter)) => return tasks.matrix.joining(entry, *quarter, today),
            Self::Span(Span::Earlier | Span::NextDays | Span::Later)
            | Self::Quarter(None)
            | Self::Finished => return None,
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
    let always = match arrangement.group {
        Grouping::Section => {
            sections_of(tasks, filter).map(|section| GroupKey::Section(Some(section))).collect()
        }
        Grouping::Matrix => Quarter::ALL.map(|quarter| GroupKey::Quarter(Some(quarter))).to_vec(),
        _ => Vec::new(),
    };
    groups_with(tasks, filter, arrangement, today, always)
}

pub fn columns<'a>(
    tasks: &'a Tasks,
    filter: &Filter,
    arrangement: Arrangement,
    today: Date,
) -> Vec<Group<'a>> {
    let lists =
        || tasks.lists.iter().filter(|list| list.is_active()).map(|list| Some(list.reference.clone()));
    let always = match arrangement.group {
        _ if *filter == Filter::Done => return groups(tasks, filter, arrangement, today),
        Grouping::Date => match filter {
            Filter::Today => vec![GroupKey::Span(Span::Today)],
            Filter::Tomorrow => vec![GroupKey::Span(Span::Tomorrow)],
            Filter::NextDays => {
                (0..=DAYS_AHEAD).map(|days| GroupKey::Day(Some(today.saturating_add(days.days())))).collect()
            }
            _ => [Span::Today, Span::Tomorrow, Span::Someday].map(GroupKey::Span).to_vec(),
        },
        Grouping::Priority => {
            Priority::ALL.into_iter().map(Some).chain([None]).map(GroupKey::Priority).collect()
        }
        Grouping::List => std::iter::once(None).chain(lists()).map(GroupKey::List).collect(),
        Grouping::Tag => tasks.tags.keys().cloned().map(Some).chain([None]).map(GroupKey::Tag).collect(),
        _ => return groups(tasks, filter, arrangement, today),
    };
    groups_with(tasks, filter, arrangement, today, always)
}

fn sections_of(tasks: &Tasks, filter: &Filter) -> impl Iterator<Item = String> {
    filter.list(tasks).into_iter().flat_map(|list| list.sections.iter().cloned())
}

fn key_of(entry: &Entry, group: Grouping, tasks: &Tasks, filter: &Filter, today: Date) -> GroupKey {
    match group {
        Grouping::Section => GroupKey::Section(entry.section.clone()),
        Grouping::Date if *filter == Filter::Done => GroupKey::Day(entry.day),
        Grouping::Date if *filter == Filter::NextDays => GroupKey::Day(entry.day_nearest(today)),
        Grouping::Date if *filter == Filter::Tomorrow => GroupKey::Span(Span::Tomorrow),
        Grouping::Date => GroupKey::Span(Span::of(entry, today)),
        Grouping::Priority => GroupKey::Priority(entry.priority),
        Grouping::List => GroupKey::List(entry.list.clone()),
        Grouping::Tag => GroupKey::Tag(entry.tags.first().cloned()),
        Grouping::Matrix => GroupKey::Quarter(tasks.matrix.quarter_of(entry, today)),
        Grouping::None => GroupKey::Everything,
    }
}

fn place_of(key: &GroupKey, tasks: &Tasks, filter: &Filter, today: Date) -> i64 {
    let last = i64::MAX;
    let after = |place: Option<usize>| place.map_or(0, |place| place as i64 + 1);
    match key {
        GroupKey::Everything => 0,
        GroupKey::Section(section) => {
            after(section.as_ref().and_then(|own| sections_of(tasks, filter).position(|one| one == *own)))
        }
        GroupKey::Span(span) => *span as i64,
        GroupKey::Day(None) | GroupKey::Priority(None) | GroupKey::Tag(None) => last,
        GroupKey::Day(Some(day)) if *filter == Filter::Done => days_between(*day, today),
        GroupKey::Day(Some(day)) => days_between(today, *day),
        GroupKey::Priority(Some(priority)) => *priority as i64,
        GroupKey::List(list) => {
            let mut lists = tasks.lists.iter();
            after(list.as_ref().and_then(|own| lists.position(|list| list.reference == *own)))
        }
        GroupKey::Tag(Some(_)) => 0,
        GroupKey::Quarter(quarter) => quarter.map_or(last, |quarter| quarter as i64),
        GroupKey::Finished => last,
    }
}

fn groups_with<'a>(
    tasks: &'a Tasks,
    filter: &Filter,
    Arrangement { group, sort }: Arrangement,
    today: Date,
    always: Vec<GroupKey>,
) -> Vec<Group<'a>> {
    let mut found: BTreeMap<GroupKey, Vec<&Entry>> =
        always.into_iter().map(|key| (key, Vec::new())).collect();
    for entry in filter.tasks(tasks, today) {
        found.entry(key_of(entry, group, tasks, filter, today)).or_default().push(entry);
    }
    let mut groups: Vec<Group<'_>> = found
        .into_iter()
        .map(|(key, mut inside)| {
            inside.sort_by(|one, other| sort.compare(one, other).then_with(|| one.order.cmp(&other.order)));
            Group { title: key.title(tasks, today), key, tasks: inside }
        })
        .collect();
    groups.sort_by_cached_key(|group| place_of(&group.key, tasks, filter, today));
    let finished = if group == Grouping::Matrix { Vec::new() } else { filter.finished(tasks, today) };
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
        let joined = |key: GroupKey| key.joining(entry, &tasks, TODAY);
        assert_eq!(joined(GroupKey::Section(Some("Ideas".into()))), Some(fields! { "section": "Ideas" }));
        assert_eq!(joined(GroupKey::Priority(None)), Some(fields! { "priority": Value::Null }));
        assert_eq!(joined(GroupKey::Tag(Some("calls".into()))), Some(fields! { "tags": ["calls"] }));
        assert_eq!(joined(GroupKey::List(None)), Some(Fields::new()));
        let tomorrow = fields! { "day": "2026-12-28", "month": Value::Null };
        assert_eq!(joined(GroupKey::Span(Span::Tomorrow)), Some(tomorrow));
        let urgent = fields! { "day": "2026-12-29", "month": Value::Null };
        assert_eq!(joined(GroupKey::Quarter(Some(Quarter::Urgent))), Some(urgent));
        for key in [
            GroupKey::Finished,
            GroupKey::Quarter(None),
            GroupKey::Span(Span::Later),
            GroupKey::Span(Span::Earlier),
        ] {
            assert_eq!(joined(key), None);
        }
    }

    #[test]
    fn a_new_task_gets_what_its_group_asks_for() {
        let tasks = Home::with(vec![work()]).tasks();
        let base = || Target { list: Some("work".to_owned()), ..Target::default() };
        let into = |key: GroupKey| key.target(base(), &tasks, TODAY);
        let waiting = into(GroupKey::Section(Some("Waiting".into())));
        assert_eq!((waiting.list.as_deref(), waiting.section.as_deref()), (Some("work"), Some("Waiting")));
        assert_eq!(into(GroupKey::Span(Span::Tomorrow)).day, Some(jiff::civil::date(2026, 12, 28)));
        assert_eq!(into(GroupKey::Span(Span::ThisMonth)).month.as_deref(), Some("2026-12"));
        assert_eq!(into(GroupKey::Priority(Some(Priority::Low))).priority, Some(Priority::Low));
        assert_eq!(into(GroupKey::Tag(Some("calls".into()))).tags, ["calls"]);
        assert_eq!(into(GroupKey::List(None)).list, None);
        assert_eq!(into(GroupKey::Finished), base());
        let first = into(GroupKey::Quarter(Some(Quarter::ImportantUrgent)));
        assert_eq!(
            (first.priority, first.day),
            (Some(Priority::Medium), Some(jiff::civil::date(2026, 12, 29)))
        );
        assert_eq!(first.list.as_deref(), Some("work"));
    }

    #[test]
    fn a_board_also_has_the_columns_a_task_can_still_go_to() {
        let home = Home::with(vec![
            work(),
            Change::set("list", "attic", fields! { "title": "Attic", "state": "archived" }),
            task("a", fields! { "list": "work", "day": "2026-12-20", "priority": "high" }),
            task("b", fields! { "day": "2026-12-28", "tags": ["calls"] }),
            task("c", fields! { "state": "done" }),
        ]);
        let tasks = home.tasks();
        let titles = |filter: &Filter, group| -> Vec<String> {
            let arrangement = Arrangement { group, sort: Sorting::Hand };
            let told = |group: Group<'_>| format!("{} {}", group.title, group.tasks.len());
            columns(&tasks, filter, arrangement, TODAY).into_iter().map(told).collect()
        };
        assert_eq!(
            titles(&Filter::All, Grouping::Date),
            ["Left from earlier 1", "Today 0", "Tomorrow 1", "Without a date 0"]
        );
        assert_eq!(titles(&Filter::Today, Grouping::Date), ["Left from earlier 1", "Today 0"]);
        assert_eq!(titles(&Filter::NextDays, Grouping::Date).len(), 7);
        assert_eq!(
            titles(&Filter::All, Grouping::Priority),
            ["High priority 1", "Medium priority 0", "Low priority 0", "Without a priority 1"]
        );
        assert_eq!(titles(&Filter::Inbox, Grouping::List), ["Inbox 1", "Work 0", "Done 1"]);
        assert_eq!(titles(&Filter::All, Grouping::Tag), ["#calls 1", "Without tags 1"]);
        let work = Filter::List("work".to_owned());
        assert_eq!(
            titles(&work, Grouping::Section),
            ["Without a section 1", "To do 0", "Waiting 0", "Ideas 0"]
        );
    }

    #[test]
    fn the_matrix_always_has_four_fields_and_tells_what_none_of_them_holds() {
        let only_work = fields! { "place": "neither", "title": "Some day", "lists": ["work"] };
        let home = Home::with(vec![
            work(),
            Change::create("matrix", only_work),
            task("a", fields! { "day": TODAY, "priority": "high" }),
            task("b", fields! { "list": "work" }),
            task("c", fields! {}),
            task("d", fields! { "state": "done" }),
        ]);
        let tasks = home.tasks();
        let matrix = Arrangement { group: Grouping::Matrix, sort: Sorting::Hand };
        assert_eq!(
            told(&tasks, &Filter::All, matrix),
            [
                "Important and urgent: a",
                "Important, not urgent:",
                "Urgent, not important:",
                "Some day: b",
                "In no field: c",
            ]
        );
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
