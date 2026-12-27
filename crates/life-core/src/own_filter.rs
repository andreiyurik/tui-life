use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::filter::gathered;
use crate::find::{folded, has_folded};
use crate::matrix::{INBOX_NAME, LEVELS, Level, MOST_DAYS_NEAR, days_left};
use crate::rank;
use crate::schema::slug;
use crate::store::{Record, Store};
use crate::tasks::{INBOX, List, Tasks};
use crate::today::{Entry, EntryState, Priority};
use jiff::civil::Date;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

pub const TAGS_MATCH: &[&str] = &["any", "all", "none"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum When {
    Late,
    Today,
    Next(u16),
    After(u16),
    NoDate,
}

impl When {
    pub fn parse(text: &str) -> Option<Self> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let days = |count: &str| count.parse().ok().filter(|days| (1..=MOST_DAYS_NEAR).contains(days));
        match words[..] {
            ["late"] => Some(Self::Late),
            ["today"] => Some(Self::Today),
            ["next", count, "day" | "days"] => days(count).map(Self::Next),
            ["after", count, "day" | "days"] => days(count).map(Self::After),
            ["no", "date"] => Some(Self::NoDate),
            _ => None,
        }
    }

    pub fn told(self) -> String {
        match self {
            Self::Late => "late".to_owned(),
            Self::Today => "today".to_owned(),
            Self::Next(1) => "today".to_owned(),
            Self::Next(days) => format!("in the next {days} days"),
            Self::After(1) => "after today".to_owned(),
            Self::After(days) => format!("after the next {days} days"),
            Self::NoDate => "without a date".to_owned(),
        }
    }

    fn holds(self, days_left: Option<i64>, is_open: bool) -> bool {
        match (self, days_left) {
            (Self::NoDate, days_left) => days_left.is_none(),
            (_, None) => false,
            (Self::Late, Some(days)) => is_open && days < 0,
            (Self::Today, Some(days)) => days == 0,
            (Self::Next(most), Some(days)) => (0..i64::from(most)).contains(&days),
            (Self::After(least), Some(days)) => days >= i64::from(least),
        }
    }
}

impl fmt::Display for When {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let days = |count: u16| if count == 1 { "day" } else { "days" };
        match self {
            Self::Late => formatter.write_str("late"),
            Self::Today => formatter.write_str("today"),
            Self::Next(count) => write!(formatter, "next {count} {}", days(*count)),
            Self::After(count) => write!(formatter, "after {count} {}", days(*count)),
            Self::NoDate => formatter.write_str("no date"),
        }
    }
}

impl Serialize for When {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for When {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| serde::de::Error::custom("not a date a filter can ask for"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TagsMatch {
    #[default]
    Any,
    All,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Part {
    Lists,
    Tags,
    Priority,
    Date,
    Words,
    Repeats,
    Length,
}

impl Part {
    pub const ALL: [Self; 7] =
        [Self::Lists, Self::Tags, Self::Priority, Self::Date, Self::Words, Self::Repeats, Self::Length];

    pub fn title(self) -> &'static str {
        match self {
            Self::Lists => "Lists",
            Self::Tags => "Tags",
            Self::Priority => "Priority",
            Self::Date => "Date",
            Self::Words => "Words in the title",
            Self::Repeats => "Repeats",
            Self::Length => "Length",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Conditions {
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lists: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "is_any")]
    pub tags_match: TagsMatch,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub priorities: Vec<Level>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dates: Vec<When>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub words: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeats: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub has_length: Option<bool>,
}

fn is_any(how: &TagsMatch) -> bool {
    *how == TagsMatch::Any
}

fn one_of(names: &[String]) -> String {
    joined(names, "or")
}

fn joined(names: &[String], word: &str) -> String {
    match names {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., last] => format!("{} {word} {last}", first.join(", ")),
    }
}

impl Conditions {
    pub fn read(fields: &Fields) -> Option<Self> {
        Self::deserialize(fields).ok()
    }

    pub fn asks_for(&self, part: Part) -> bool {
        match part {
            Part::Lists => !self.lists.is_empty() || !self.folders.is_empty(),
            Part::Tags => !self.tags.is_empty() || self.tags_match == TagsMatch::None,
            Part::Priority => !self.priorities.is_empty(),
            Part::Date => !self.dates.is_empty(),
            Part::Words => self.words.as_ref().is_some_and(|words| !words.trim().is_empty()),
            Part::Repeats => self.repeats.is_some(),
            Part::Length => self.has_length.is_some(),
        }
    }

    pub fn is_empty(&self) -> bool {
        !Part::ALL.into_iter().any(|part| self.asks_for(part))
    }

    pub fn tasks<'a>(&self, tasks: &'a Tasks, today: Date) -> Vec<&'a Entry> {
        OwnFilter::new(self.clone(), &tasks.lists).tasks(tasks, today)
    }

    pub fn without(mut self, part: Part) -> Self {
        match part {
            Part::Lists => {
                self.lists.clear();
                self.folders.clear();
            }
            Part::Tags => {
                self.tags.clear();
                self.tags_match = TagsMatch::Any;
            }
            Part::Priority => self.priorities.clear(),
            Part::Date => self.dates.clear(),
            Part::Words => self.words = None,
            Part::Repeats => self.repeats = None,
            Part::Length => self.has_length = None,
        }
        self
    }

    pub fn fields(&self) -> Fields {
        let some = |names: &[String]| (!names.is_empty()).then(|| names.to_vec());
        let tags_match = (self.tags_match != TagsMatch::Any).then_some(self.tags_match);
        let words = self.words.as_deref().map(str::trim).filter(|words| !words.is_empty());
        fields! {
            "lists": some(&self.lists), "folders": some(&self.folders),
            "tags": some(&self.tags), "tags_match": tags_match,
            "priorities": (!self.priorities.is_empty()).then_some(&self.priorities),
            "dates": (!self.dates.is_empty()).then_some(&self.dates),
            "words": words, "repeats": self.repeats, "has_length": self.has_length,
        }
    }

    pub fn told_part(&self, part: Part, tasks: &Tasks) -> Option<String> {
        if !self.asks_for(part) {
            return None;
        }
        Some(match part {
            Part::Lists => {
                let title = |reference: &String| match tasks.list(reference) {
                    Some(list) => list.title.clone(),
                    None if reference == INBOX_NAME => INBOX.to_owned(),
                    None => format!("{reference} (gone)"),
                };
                let folder = |name: &String| match lists_in(name, &tasks.lists).next() {
                    Some(_) => format!("the folder {name}"),
                    None => format!("the folder {name} (gone)"),
                };
                let names: Vec<String> =
                    self.lists.iter().map(title).chain(self.folders.iter().map(folder)).collect();
                format!("in {}", one_of(&names))
            }
            Part::Tags => {
                let tags: Vec<String> = self.tags.iter().map(|tag| format!("#{tag}")).collect();
                match self.tags_match {
                    TagsMatch::None if tags.is_empty() => "without tags".to_owned(),
                    TagsMatch::None => format!("without {}", one_of(&tags)),
                    TagsMatch::Any => one_of(&tags),
                    TagsMatch::All => joined(&tags, "and"),
                }
            }
            Part::Priority => {
                let is_level = |level: &&Level| !matches!(level, Level::None | Level::Top);
                let levels = self.priorities.iter().filter(is_level).map(|level| LEVELS[*level as usize]);
                let levels: Vec<String> = levels.map(str::to_owned).collect();
                let mut told = Vec::new();
                if !levels.is_empty() {
                    told.push(format!("{} priority", one_of(&levels)));
                }
                if self.priorities.contains(&Level::None) {
                    told.push("no priority".to_owned());
                }
                if self.priorities.contains(&Level::Top) {
                    told.push("the top task".to_owned());
                }
                one_of(&told)
            }
            Part::Date => one_of(&self.dates.iter().map(|when| when.told()).collect::<Vec<_>>()),
            Part::Words => format!("\"{}\" in the title", self.words.as_deref().unwrap_or_default().trim()),
            Part::Repeats if self.repeats == Some(true) => "repeats".to_owned(),
            Part::Repeats => "does not repeat".to_owned(),
            Part::Length if self.has_length == Some(true) => "has a length".to_owned(),
            Part::Length => "has no length".to_owned(),
        })
    }

    pub fn needed(&self, part: Part, tasks: &Tasks) -> String {
        let told = self.told_part(part, tasks).unwrap_or_default();
        match part {
            Part::Lists => told,
            Part::Tags if self.tags_match == TagsMatch::None => told,
            Part::Tags | Part::Priority | Part::Words => format!("with {told}"),
            Part::Date => format!("that are {told}"),
            Part::Repeats if self.repeats == Some(true) => "that repeat".to_owned(),
            Part::Repeats => "that do not repeat".to_owned(),
            Part::Length if self.has_length == Some(true) => "with a length".to_owned(),
            Part::Length => "without a length".to_owned(),
        }
    }

    pub fn told(&self, tasks: &Tasks) -> String {
        let parts: Vec<String> =
            Part::ALL.into_iter().filter_map(|part| self.told_part(part, tasks)).collect();
        if parts.is_empty() { "asks for nothing yet".to_owned() } else { parts.join("; ") }
    }
}

fn lists_in<'a>(folder: &str, lists: &'a [List]) -> impl Iterator<Item = &'a List> {
    let folder = folder.to_owned();
    lists.iter().filter(move |list| list.is_active() && list.folder.as_ref() == Some(&folder))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnFilter {
    #[serde(rename = "ref", default)]
    pub reference: String,
    pub title: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub order: String,
    #[serde(flatten)]
    pub asks: Conditions,
    #[serde(skip)]
    lists: Vec<String>,
    #[serde(skip)]
    words: Vec<String>,
}

impl OwnFilter {
    pub fn new(asks: Conditions, lists: &[List]) -> Self {
        Self {
            reference: String::new(),
            title: String::new(),
            color: None,
            order: String::new(),
            asks,
            lists: Vec::new(),
            words: Vec::new(),
        }
        .among(lists)
    }

    fn among(mut self, lists: &[List]) -> Self {
        let is_there =
            |name: &&String| *name == INBOX_NAME || lists.iter().any(|list| list.reference == **name);
        let named = self.asks.lists.iter().filter(is_there).cloned();
        let inside = self.asks.folders.iter().flat_map(|folder| lists_in(folder, lists));
        let mut taken: Vec<String> = named.collect();
        for list in inside {
            if !taken.contains(&list.reference) {
                taken.push(list.reference.clone());
            }
        }
        self.lists = taken;
        let words = folded(self.asks.words.as_deref().unwrap_or_default());
        self.words = words.split_whitespace().map(str::to_owned).collect();
        self
    }

    pub fn every(store: &Store, lists: &[List]) -> Vec<Self> {
        let read = |record: &Record| {
            let mut filter: Self = record.read()?;
            filter.reference.clone_from(&record.reference);
            if filter.order.is_empty() {
                filter.order = rank::of_creation(&record.created);
            }
            Some(filter.among(lists))
        };
        let mut filters: Vec<Self> = store.records("filter").filter_map(read).collect();
        filters.sort_by(|one, other| (&one.order, &one.reference).cmp(&(&other.order, &other.reference)));
        filters
    }

    pub fn is_named(&self, typed: &str) -> bool {
        let typed = slug(typed);
        !typed.is_empty() && (self.reference == typed || slug(&self.title) == typed)
    }

    pub fn gone(&self, tasks: &Tasks) -> Vec<String> {
        let is_gone = |name: &&String| *name != INBOX_NAME && tasks.list(name).is_none();
        let lists = self.asks.lists.iter().filter(is_gone).map(|list| format!("the list {list}"));
        let is_empty = |name: &&String| lists_in(name, &tasks.lists).next().is_none();
        let folders = self.asks.folders.iter().filter(is_empty).map(|name| format!("the folder {name}"));
        let has_tasks = |tag: &str| tasks.tags.contains_key(tag);
        let is_wanted = self.asks.tags_match != TagsMatch::None;
        let tags = self.asks.tags.iter().filter(|tag| is_wanted && !has_tasks(tag));
        lists.chain(folders).chain(tags.map(|tag| format!("the tag #{tag}"))).collect()
    }

    fn meets(&self, part: Part, entry: &Entry, today: Date) -> bool {
        let asks = &self.asks;
        let has = |tag: &String| entry.tags.contains(tag);
        match part {
            _ if !asks.asks_for(part) => true,
            Part::Lists => {
                let list = entry.list.as_deref().unwrap_or(INBOX_NAME);
                self.lists.iter().any(|taken| taken == list)
            }
            Part::Tags => match asks.tags_match {
                TagsMatch::Any => asks.tags.iter().any(has),
                TagsMatch::All => asks.tags.iter().all(has),
                TagsMatch::None if asks.tags.is_empty() => entry.tags.is_empty(),
                TagsMatch::None => !asks.tags.iter().any(has),
            },
            Part::Priority => {
                asks.priorities.contains(&Level::of(entry.priority))
                    || entry.top && asks.priorities.contains(&Level::Top)
            }
            Part::Date => {
                let (days, is_open) = (days_left(entry, today), entry.state == EntryState::Open);
                asks.dates.iter().any(|when| when.holds(days, is_open))
            }
            Part::Words => self.words.iter().all(|word| has_folded(&entry.text, word)),
            Part::Repeats => asks.repeats == Some(entry.is_repeating()),
            Part::Length => asks.has_length == Some(entry.minutes.is_some()),
        }
    }

    pub fn holds(&self, entry: &Entry, today: Date) -> bool {
        !self.asks.is_empty() && Part::ALL.into_iter().all(|part| self.meets(part, entry, today))
    }

    pub fn missed(&self, entry: &Entry, today: Date) -> Option<Part> {
        Part::ALL.into_iter().find(|part| !self.meets(*part, entry, today))
    }

    pub fn tasks<'a>(&self, tasks: &'a Tasks, today: Date) -> Vec<&'a Entry> {
        gathered(&tasks.open, EntryState::Open, self.wants_steps_too(), |entry| self.holds(entry, today))
    }

    pub fn wants_steps_too(&self) -> bool {
        let has_wanted_tags = !self.asks.tags.is_empty() && self.asks.tags_match != TagsMatch::None;
        let has_wanted_level = !self.asks.priorities.is_empty() && !self.meets_without_priority();
        has_wanted_tags || has_wanted_level || self.asks.asks_for(Part::Words)
    }

    fn meets_without_priority(&self) -> bool {
        self.asks.priorities.contains(&Level::None)
    }

    fn change_to_meet(&self, part: Part, entry: &Entry, today: Date) -> Option<Fields> {
        let asks = &self.asks;
        match part {
            Part::Lists => {
                let [list] = &self.lists[..] else { return None };
                let list = Some(list).filter(|list| *list != INBOX_NAME);
                Some(fields! { "list": list, "section": Value::Null })
            }
            Part::Tags => {
                let mut tags = entry.tags.clone();
                match asks.tags_match {
                    TagsMatch::None if asks.tags.is_empty() => return None,
                    TagsMatch::None => tags.retain(|tag| !asks.tags.contains(tag)),
                    TagsMatch::Any if asks.tags.len() > 1 => return None,
                    TagsMatch::Any | TagsMatch::All => {
                        tags.extend(asks.tags.iter().filter(|tag| !entry.tags.contains(tag)).cloned());
                    }
                }
                Some(fields! { "tags": (!tags.is_empty()).then_some(tags) })
            }
            Part::Priority => {
                let level = Level::of(entry.priority) as i64;
                let own = asks.priorities.iter().filter(|asked| **asked != Level::Top);
                let nearest = own.min_by_key(|asked| (**asked as i64 - level).abs());
                Some(match nearest {
                    Some(nearest) => fields! { "priority": nearest.priority() },
                    None => fields! { "top": true },
                })
            }
            Part::Date => {
                let days = days_left(entry, today);
                let takes_today = asks.dates.iter().any(|when| when.holds(Some(0), true));
                let is_only_today = !asks.dates.iter().any(|when| when.holds(Some(1), true));
                let is_late = days.is_some_and(|days| days < 0);
                if takes_today && (is_only_today || is_late) {
                    return Some(fields! { "day": today, "month": Value::Null });
                }
                let clears = asks.dates == [When::NoDate] && !entry.is_repeating();
                clears.then(|| {
                    fields! { "day": Value::Null, "last_day": Value::Null, "month": Value::Null, "time": Value::Null }
                })
            }
            Part::Words | Part::Repeats | Part::Length => None,
        }
    }

    pub fn joining(&self, entry: &Entry, today: Date) -> Result<Fields, Part> {
        let mut fields = Fields::new();
        for part in Part::ALL.into_iter().filter(|part| !self.meets(*part, entry, today)) {
            fields.extend(self.change_to_meet(part, entry, today).ok_or(part)?);
        }
        Ok(fields)
    }

    pub fn list_of_new(&self) -> Option<&str> {
        let [list] = &self.lists[..] else { return None };
        Some(list.as_str()).filter(|list| *list != INBOX_NAME)
    }

    pub fn tags_of_new(&self) -> &[String] {
        match (self.asks.tags_match, &self.asks.tags[..]) {
            (TagsMatch::Any, one @ [_]) => one,
            (TagsMatch::All, tags) => tags,
            _ => &[],
        }
    }

    pub fn priority_of_new(&self) -> (Option<Priority>, bool) {
        let asked = &self.asks.priorities;
        if asked.is_empty() || asked.contains(&Level::None) {
            return (None, false);
        }
        let least = asked.iter().filter(|level| **level != Level::Top).max();
        (least.and_then(|level| level.priority()), least.is_none())
    }

    pub fn day_of_new(&self, near: Option<Date>, today: Date) -> Option<Date> {
        let holds = |day: &Date| {
            let days = crate::series::days_between(today, *day);
            self.asks.dates.iter().any(|when| when.holds(Some(days), true))
        };
        let is_dated = self.asks.asks_for(Part::Date) && !self.asks.dates.contains(&When::NoDate);
        near.filter(|day| *day >= today).filter(holds).or(Some(today).filter(holds)).filter(|_| is_dated)
    }
}

pub fn new_filter(title: &str, asks: &Conditions, tasks: &Tasks) -> Option<(String, Change)> {
    let title = title.trim();
    let is_free = |reference: &String| tasks.filter(reference).is_none();
    let numbered = (2..).map(|number| format!("{}-{number}", slug(title)));
    let reference = std::iter::once(slug(title)).filter(|name| !name.is_empty()).chain(numbered);
    let reference = reference.take_while(|_| !slug(title).is_empty()).find(is_free)?;
    let mut fields = fields! { "title": title, "color": Value::Null, "order": Value::Null };
    fields.extend(asks.fields());
    Some((reference.clone(), Change::set("filter", reference, fields)))
}

pub fn folder_changed(tasks: &Tasks, folder: &str, to: Option<&str>) -> Vec<Change> {
    let asks_for_it = |filter: &&OwnFilter| filter.asks.folders.iter().any(|name| name == folder);
    let changed = |filter: &OwnFilter| {
        let mut asks = filter.asks.clone();
        asks.folders.retain(|name| name != folder && Some(name.as_str()) != to);
        match to {
            Some(name) => asks.folders.push(name.to_owned()),
            None => {
                let inside = lists_in(folder, &tasks.lists).map(|list| list.reference.clone());
                asks.lists.extend(inside.filter(|list| !filter.asks.lists.contains(list)));
            }
        }
        let is_about_lists = |name: &str| matches!(name, "lists" | "folders");
        let fields = asks.fields().into_iter().filter(|(name, _)| is_about_lists(name)).collect::<Fields>();
        Change::set("filter", &filter.reference, fields)
    };
    tasks.filters.iter().filter(asks_for_it).map(changed).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::Filter;
    use crate::lists::drop_list;
    use crate::today::every_entry;
    use crate::{Author, schema};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    struct Home {
        _folder: tempfile::TempDir,
        store: Store,
    }

    impl Home {
        fn new() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let mut home = Self { store: Store::open(folder.path(), "desktop").unwrap(), _folder: folder };
            let list = |reference: &str, folder: Option<&str>| {
                let fields = fields! { "title": reference, "state": "active", "folder": folder };
                Change::set("list", reference, fields)
            };
            let task = |reference: &str, more: Fields| {
                let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
                fields.extend(more);
                Change::set("entry", reference, fields)
            };
            home.save(vec![
                list("work", None),
                list("kitchen", Some("House")),
                list("garden", Some("House")),
                task("late report", fields! { "list": "work", "day": "2026-12-20", "priority": "high" }),
                task("report", fields! { "list": "work", "day": TODAY, "minutes": 30 }),
                task("weekend", fields! { "list": "work", "day": "2027-01-02", "tags": ["calls"] }),
                task("next sunday", fields! { "list": "kitchen", "day": "2027-01-03" }),
                task("Ёлка", fields! { "list": "garden", "tags": ["calls", "deep"] }),
                task("water", fields! { "day": "2026-12-28", "repeat": "every day", "top": true }),
                task("idea", fields! {}),
                task("a step", fields! { "parent": "idea", "tags": ["deep"], "priority": "low" }),
                task("sent report", fields! { "list": "work", "day": "2026-12-26", "state": "done" }),
                task("sent today", fields! { "list": "work", "day": TODAY, "state": "done" }),
            ]);
            home
        }

        fn save(&mut self, changes: Vec<Change>) {
            self.store.commit(Author::Me, changes).unwrap();
        }

        fn filter(&mut self, more: Fields) {
            let mut fields = fields! { "title": "Mine" };
            fields.extend(more);
            self.save(vec![Change::set("filter", "mine", fields)]);
        }

        fn tasks(&self) -> Tasks {
            Tasks::of(&self.store, &every_entry(&self.store, TODAY))
        }

        fn shown(&self) -> Vec<String> {
            let tasks = self.tasks();
            let shown = Filter::Own("mine".to_owned()).tasks(&tasks, TODAY);
            shown.into_iter().map(|entry| entry.text.clone()).collect()
        }
    }

    #[test]
    fn every_part_of_a_filter_must_fit_and_what_is_not_set_does_not_matter() {
        for (asks, expected) in [
            (fields! { "lists": ["work"] }, &["late report", "report", "weekend"][..]),
            (fields! { "folders": ["House"] }, &["next sunday", "Ёлка"]),
            (fields! { "lists": ["work"], "folders": ["House"], "tags": ["calls"] }, &["weekend", "Ёлка"]),
            (fields! { "lists": ["inbox"] }, &["water", "idea"]),
            (fields! { "tags": ["calls", "deep"] }, &["weekend", "Ёлка", "a step"]),
            (fields! { "tags": ["calls", "deep"], "tags_match": "all" }, &["Ёлка"]),
            (
                fields! { "tags": ["calls"], "tags_match": "none", "lists": ["work"] },
                &["late report", "report"],
            ),
            (fields! { "tags_match": "none", "folders": ["House"] }, &["next sunday"]),
            (fields! { "priorities": ["high", "top"] }, &["late report", "water"]),
            (fields! { "priorities": ["low"] }, &["a step"]),
            (fields! { "dates": ["late"] }, &["late report"]),
            (fields! { "dates": ["today", "late"] }, &["late report", "report"]),
            (fields! { "dates": ["next 7 days"] }, &["report", "weekend", "water"]),
            (fields! { "dates": ["after 7 days"] }, &["next sunday"]),
            (fields! { "dates": ["no date"] }, &["Ёлка", "idea"]),
            (fields! { "words": "REPORT la" }, &["late report"]),
            (fields! { "words": "елка" }, &["Ёлка"]),
            (fields! { "repeats": true }, &["water"]),
            (fields! { "has_length": true }, &["report"]),
            (fields! { "has_length": false, "lists": ["work"] }, &["late report", "weekend"]),
        ] {
            let mut home = Home::new();
            home.filter(asks.clone());
            let (mut shown, mut expected) = (home.shown(), expected.to_vec());
            shown.sort();
            expected.sort_unstable();
            assert_eq!(shown, expected, "{asks:?}");
        }
    }

    #[test]
    fn finished_tasks_of_a_filter_are_kept_beside_it_but_never_late() {
        let mut home = Home::new();
        let finished = |home: &Home| {
            let tasks = home.tasks();
            let shown = Filter::Own("mine".to_owned()).finished(&tasks, TODAY);
            shown.into_iter().map(|entry| entry.text.clone()).collect::<Vec<_>>()
        };
        home.filter(fields! { "lists": ["work"] });
        assert_eq!(finished(&home), ["sent today", "sent report"]);
        home.filter(fields! { "lists": ["work"], "dates": ["late", "today"] });
        assert_eq!(finished(&home), ["sent today"]);
    }

    #[test]
    fn a_filter_whose_list_folder_or_tag_is_gone_shows_nothing_and_says_so() {
        let mut home = Home::new();
        home.filter(fields! { "lists": ["work"], "dates": ["late", "next 7 days"] });
        assert_eq!(home.shown().len(), 3);
        home.save(drop_list(&home.store, "work"));
        let tasks = home.tasks();
        let filter = tasks.filter("mine").unwrap();
        assert_eq!((home.shown().len(), filter.gone(&tasks)), (0, vec!["the list work".to_owned()]));
        assert_eq!(filter.asks.told(&tasks), "in work (gone); late or in the next 7 days");
        assert_eq!(filter.joining(tasks.find("idea").unwrap(), TODAY), Err(Part::Lists));
        home.store.undo(Author::Me).unwrap();
        assert_eq!(home.shown().len(), 3);
        home.filter(fields! { "lists": ["work", "nowhere"], "dates": Value::Null });
        assert_eq!(home.shown().len(), 3, "the lists that are left still count");
        home.filter(fields! { "lists": Value::Null, "folders": ["Attic"], "tags": ["nobody"] });
        let tasks = home.tasks();
        let gone = tasks.filter("mine").unwrap().gone(&tasks);
        assert_eq!(
            (home.shown().len(), gone.join(", ")),
            (0, "the folder Attic, the tag #nobody".to_owned())
        );
    }

    #[test]
    fn a_filter_that_asks_for_nothing_is_refused_and_shows_nothing_when_two_devices_make_one() {
        let nothing = fields! { "title": "All", "lists": Vec::<String>::new(), "words": " " };
        assert!(schema::problems("filter", &nothing).iter().any(|told| told.contains("ask for something")));
        let empty = OwnFilter::new(Conditions::default(), &[]);
        let home = Home::new();
        assert!(home.tasks().open.iter().all(|entry| !empty.holds(entry, TODAY)));
    }

    #[test]
    fn a_folder_with_a_new_name_or_without_one_keeps_its_filters_right() {
        let mut home = Home::new();
        home.filter(fields! { "folders": ["House"] });
        let renamed = |name: Option<&str>| {
            let change = |list: &str| Change::set("list", list, fields! { "folder": name });
            vec![change("kitchen"), change("garden")]
        };
        let mut changes = folder_changed(&home.tasks(), "House", Some("Home"));
        changes.extend(renamed(Some("Home")));
        home.save(changes);
        assert_eq!((home.shown().len(), home.tasks().filters[0].asks.folders.join(" ")), (2, "Home".into()));
        let mut changes = folder_changed(&home.tasks(), "Home", None);
        changes.extend(renamed(None));
        home.save(changes);
        let asks = home.tasks().filters[0].asks.clone();
        assert_eq!(
            (home.shown().len(), asks.lists.join(" "), asks.folders.len()),
            (2, "kitchen garden".into(), 0)
        );
    }

    #[test]
    fn a_task_joins_a_filter_by_the_smallest_change_or_is_told_what_is_missing() {
        let nothing = Value::Null;
        for (asks, task, expected) in [
            (fields! { "lists": ["work"] }, "idea", Ok(fields! { "list": "work", "section": nothing })),
            (fields! { "lists": ["inbox"] }, "report", Ok(fields! { "list": nothing, "section": nothing })),
            (fields! { "lists": ["work", "kitchen"] }, "idea", Err(Part::Lists)),
            (fields! { "folders": ["House"] }, "idea", Err(Part::Lists)),
            (fields! { "tags": ["deep"] }, "weekend", Ok(fields! { "tags": ["calls", "deep"] })),
            (fields! { "tags": ["deep", "calls"] }, "idea", Err(Part::Tags)),
            (
                fields! { "tags": ["deep", "calls"], "tags_match": "all" },
                "idea",
                Ok(fields! { "tags": ["deep", "calls"] }),
            ),
            (fields! { "tags": ["calls"], "tags_match": "none" }, "weekend", Ok(fields! { "tags": nothing })),
            (fields! { "tags_match": "none" }, "weekend", Err(Part::Tags)),
            (fields! { "priorities": ["high", "medium"] }, "idea", Ok(fields! { "priority": "medium" })),
            (fields! { "priorities": ["none"] }, "late report", Ok(fields! { "priority": nothing })),
            (fields! { "priorities": ["top"] }, "idea", Ok(fields! { "top": true })),
            (
                fields! { "dates": ["late", "today"] },
                "weekend",
                Ok(fields! { "day": TODAY, "month": nothing }),
            ),
            (
                fields! { "dates": ["next 7 days"] },
                "late report",
                Ok(fields! { "day": TODAY, "month": nothing }),
            ),
            (fields! { "dates": ["next 7 days"] }, "idea", Err(Part::Date)),
            (
                fields! { "dates": ["no date"] },
                "report",
                Ok(fields! { "day": nothing, "last_day": nothing, "month": nothing, "time": nothing }),
            ),
            (fields! { "dates": ["no date"] }, "water", Err(Part::Date)),
            (fields! { "words": "invoice" }, "idea", Err(Part::Words)),
            (fields! { "repeats": true, "lists": ["work"] }, "idea", Err(Part::Repeats)),
            (fields! { "lists": ["work"] }, "report", Ok(fields! {})),
        ] {
            let mut home = Home::new();
            home.filter(asks.clone());
            let tasks = home.tasks();
            let entry = tasks.open.iter().find(|entry| entry.text == task).unwrap();
            let joined = tasks.filters[0].joining(entry, TODAY);
            assert_eq!(joined, expected, "{asks:?} {task}");
            if let Ok(fields) = joined {
                home.save(vec![Change::set("entry", &entry.reference, fields)]);
                assert!(home.shown().iter().any(|text| text == task), "{asks:?} {task}");
            }
        }
    }

    #[test]
    fn a_new_task_gets_what_the_filter_asks_for_when_that_is_clear() {
        let home = Home::new();
        let lists = home.tasks().lists;
        let filter = |fields: Fields| OwnFilter::new(Conditions::read(&fields).unwrap(), &lists);
        let clear = filter(fields! {
            "lists": ["work"], "tags": ["calls"], "priorities": ["high", "medium"], "dates": ["late", "next 7 days"],
        });
        assert_eq!((clear.list_of_new(), clear.tags_of_new().len()), (Some("work"), 1));
        assert_eq!(clear.priority_of_new(), (Some(Priority::Medium), false));
        assert_eq!(clear.day_of_new(None, TODAY), Some(TODAY));
        assert_eq!(clear.day_of_new(Some(date(2026, 12, 29)), TODAY), Some(date(2026, 12, 29)));
        assert_eq!(clear.day_of_new(Some(date(2027, 2, 1)), TODAY), Some(TODAY));
        let open = filter(fields! {
            "folders": ["House"], "tags": ["calls", "deep"], "priorities": ["top"], "dates": ["today", "no date"],
        });
        assert_eq!((open.list_of_new(), open.tags_of_new().len()), (None, 0));
        assert_eq!((open.priority_of_new(), open.day_of_new(None, TODAY)), ((None, true), None));
        let level = |levels: &[&str]| filter(fields! { "priorities": levels }).priority_of_new();
        assert_eq!(
            (level(&["low", "none"]), level(&["high", "top"])),
            ((None, false), (Some(Priority::High), false))
        );
    }

    #[test]
    fn a_new_filter_never_takes_the_place_of_another_one_and_starts_clean() {
        let mut home = Home::new();
        home.filter(fields! { "lists": ["work"], "color": "red" });
        let asks = Conditions { words: Some(" tea ".to_owned()), ..Conditions::default() };
        let (reference, change) = new_filter(" Mine ", &asks, &home.tasks()).unwrap();
        assert_eq!(reference, "mine-2");
        home.save(vec![change]);
        home.save(vec![Change::drop("filter", "mine")]);
        let (reference, change) = new_filter("Mine", &asks, &home.tasks()).unwrap();
        home.save(vec![change]);
        let tasks = home.tasks();
        let filter = tasks.filter(&reference).unwrap();
        assert_eq!(
            (reference.as_str(), &filter.color, filter.asks.told(&tasks)),
            ("mine", &None, "\"tea\" in the title".into())
        );
        assert_eq!(new_filter("?!", &asks, &tasks), None);
    }

    #[test]
    fn dates_and_lists_of_names_are_read_the_way_people_write_them() {
        let mut typed = fields! { "title": "Soon", "dates": "Late, next  3 days", "lists": "Work, inbox" };
        schema::coerce("filter", &mut typed);
        assert_eq!(schema::problems("filter", &typed), Vec::<String>::new());
        assert_eq!(
            (typed["dates"].to_string(), typed["lists"].to_string()),
            (r#"["late","next 3 days"]"#.into(), r#"["work","inbox"]"#.into())
        );
        let mut wrong = fields! { "title": "Soon", "dates": "within a week" };
        schema::coerce("filter", &mut wrong);
        assert!(schema::problems("filter", &wrong)[0].contains("next 7 days"));
    }
}
