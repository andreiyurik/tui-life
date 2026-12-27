use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::series::days_between;
use crate::store::{Record, Store};
use crate::today::{Entry, Priority};
use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

pub const INBOX_NAME: &str = "inbox";
pub const QUARTERS: &[&str] = &["important-urgent", "important", "urgent", "neither"];
pub const LEVELS: &[&str] = &["high", "medium", "low", "none", "top"];
pub const MOST_DAYS_NEAR: u16 = 366;
const USUALLY_NEAR: u16 = 2;
const RULE_FIELDS: &[&str] = &["title", "priorities", "date", "lists", "tags"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Quarter {
    ImportantUrgent,
    Important,
    Urgent,
    Neither,
}

impl Quarter {
    pub const ALL: [Self; 4] = [Self::ImportantUrgent, Self::Important, Self::Urgent, Self::Neither];

    pub fn name(self) -> &'static str {
        QUARTERS[self as usize]
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|quarter| quarter.name() == name)
    }

    pub fn usual_title(self) -> &'static str {
        match self {
            Self::ImportantUrgent => "Important and urgent",
            Self::Important => "Important, not urgent",
            Self::Urgent => "Urgent, not important",
            Self::Neither => "Neither",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    High,
    Medium,
    Low,
    None,
    Top,
}

impl Level {
    pub const ALL: [Self; 5] = [Self::High, Self::Medium, Self::Low, Self::None, Self::Top];
    const PRIORITIES: [Self; 4] = [Self::High, Self::Medium, Self::Low, Self::None];

    pub fn title(self) -> &'static str {
        match self {
            Self::High => "High priority",
            Self::Medium => "Medium priority",
            Self::Low => "Low priority",
            Self::None => "No priority",
            Self::Top => "Top task",
        }
    }

    pub fn of(priority: Option<Priority>) -> Self {
        match priority {
            Some(Priority::High) => Self::High,
            Some(Priority::Medium) => Self::Medium,
            Some(Priority::Low) => Self::Low,
            None => Self::None,
        }
    }

    pub fn priority(self) -> Option<Priority> {
        match self {
            Self::High => Some(Priority::High),
            Self::Medium => Some(Priority::Medium),
            Self::Low => Some(Priority::Low),
            Self::None | Self::Top => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Near {
    Within(u16),
    LaterThan(u16),
    Any,
}

impl Near {
    pub fn parse(text: &str) -> Option<Self> {
        let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let days = |count: &str| count.parse().ok().filter(|days| *days <= MOST_DAYS_NEAR);
        match words[..] {
            ["any"] => Some(Self::Any),
            ["today"] => Some(Self::Within(0)),
            ["within", count, "day" | "days"] => days(count).map(Self::Within),
            ["later", "than", count, "day" | "days"] | ["not", "within", count, "day" | "days"] => {
                days(count).map(Self::LaterThan)
            }
            _ => None,
        }
    }

    pub fn told(self) -> String {
        match self {
            Self::Within(0) => "today or late".to_owned(),
            Self::Within(_) => self.to_string(),
            Self::LaterThan(0) => "after today or no date".to_owned(),
            Self::LaterThan(days) => format!("not {}", Self::Within(days)),
            Self::Any => "any date".to_owned(),
        }
    }

    fn holds(self, days_left: Option<i64>) -> bool {
        match self {
            Self::Within(most) => days_left.is_some_and(|days| days <= i64::from(most)),
            Self::LaterThan(least) => days_left.is_none_or(|days| days > i64::from(least)),
            Self::Any => true,
        }
    }

    fn edge(self) -> Option<i64> {
        match self {
            Self::Within(days) | Self::LaterThan(days) => Some(i64::from(days)),
            Self::Any => None,
        }
    }
}

impl fmt::Display for Near {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let days = |count: u16| if count == 1 { "day" } else { "days" };
        match self {
            Self::Within(count) => write!(formatter, "within {count} {}", days(*count)),
            Self::LaterThan(count) => write!(formatter, "later than {count} {}", days(*count)),
            Self::Any => formatter.write_str("any"),
        }
    }
}

impl Serialize for Near {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Near {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| serde::de::Error::custom("not how near a date is"))
    }
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct Written {
    title: Option<String>,
    priorities: Option<Vec<Level>>,
    date: Option<Near>,
    lists: Option<Vec<String>>,
    tags: Option<Vec<String>>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Rule {
    pub quarter: Quarter,
    pub title: String,
    pub priorities: Vec<Level>,
    pub date: Near,
    pub lists: Vec<String>,
    pub tags: Vec<String>,
}

impl Rule {
    fn usual(quarter: Quarter) -> Self {
        let is_important = matches!(quarter, Quarter::ImportantUrgent | Quarter::Important);
        let is_urgent = matches!(quarter, Quarter::ImportantUrgent | Quarter::Urgent);
        Self {
            quarter,
            title: quarter.usual_title().to_owned(),
            priorities: match is_important {
                true => vec![Level::High, Level::Medium, Level::Top],
                false => vec![Level::Low, Level::None],
            },
            date: if is_urgent { Near::Within(USUALLY_NEAR) } else { Near::LaterThan(USUALLY_NEAR) },
            lists: Vec::new(),
            tags: Vec::new(),
        }
    }

    fn with(quarter: Quarter, written: Written) -> Self {
        let usual = Self::usual(quarter);
        Self {
            quarter,
            title: written.title.unwrap_or(usual.title),
            priorities: written.priorities.unwrap_or(usual.priorities),
            date: written.date.unwrap_or(usual.date),
            lists: written.lists.unwrap_or_default(),
            tags: written.tags.unwrap_or_default(),
        }
    }

    pub fn is_usual(&self) -> bool {
        *self == Self::usual(self.quarter)
    }

    pub fn takes(&self, level: Level) -> bool {
        self.priorities.is_empty() || self.priorities.contains(&level)
    }

    fn holds(&self, seen: &Seen<'_>) -> bool {
        let is_of_the_level = self.takes(seen.level) || seen.is_top && self.takes(Level::Top);
        let is_in_the_list = self.lists.is_empty() || self.lists.iter().any(|list| list == seen.list);
        let has_a_tag = || self.tags.iter().any(|tag| seen.has_tag(tag));
        is_of_the_level
            && self.date.holds(seen.days_left)
            && is_in_the_list
            && (self.tags.is_empty() || has_a_tag())
    }

    pub fn levels_told(&self) -> String {
        if Level::ALL.iter().all(|level| self.takes(*level)) {
            return "any priority".to_owned();
        }
        let names = Level::ALL.into_iter().filter(|level| self.takes(*level)).map(|level| match level {
            Level::None => "no priority",
            Level::Top => "top task",
            level => LEVELS[level as usize],
        });
        names.collect::<Vec<_>>().join(", ")
    }
}

pub fn changed(quarter: Quarter, mut fields: Fields) -> Change {
    fields.extend(fields! { "place": quarter });
    Change::set("matrix", quarter.name(), fields)
}

pub fn back_to_usual(quarter: Quarter) -> Change {
    changed(quarter, RULE_FIELDS.iter().map(|name| ((*name).to_owned(), Value::Null)).collect())
}

#[derive(Clone, Copy)]
struct Seen<'a> {
    level: Level,
    is_top: bool,
    days_left: Option<i64>,
    list: &'a str,
    tags: &'a [String],
    new_tag: Option<&'a str>,
}

impl<'a> Seen<'a> {
    fn of(entry: &'a Entry, today: Date) -> Self {
        Self {
            level: Level::of(entry.priority),
            is_top: entry.top,
            days_left: days_left(entry, today),
            list: entry.list.as_deref().unwrap_or(INBOX_NAME),
            tags: &entry.tags,
            new_tag: None,
        }
    }

    fn has_tag(&self, tag: &str) -> bool {
        self.new_tag == Some(tag) || self.tags.iter().any(|own| own == tag)
    }

    fn cost_from(&self, before: &Self) -> [i64; 6] {
        let distance = match (before.days_left, self.days_left) {
            (Some(before), Some(after)) => (after - before).abs(),
            (None, Some(after)) => i64::from(MOST_DAYS_NEAR) + 1 - after,
            _ => 0,
        };
        [
            i64::from(self.list != before.list),
            i64::from(self.new_tag.is_some()),
            i64::from(self.days_left != before.days_left),
            i64::from(self.is_top != before.is_top),
            (self.level as i64 - before.level as i64).abs(),
            distance,
        ]
    }
}

pub fn days_left(entry: &Entry, today: Date) -> Option<i64> {
    let last_of_month = || {
        let first = format!("{}-01", entry.month.as_ref()?).parse::<Date>().ok()?;
        Some(first.last_of_month())
    };
    Some(days_between(today, entry.day_nearest(today).or_else(last_of_month)?))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Matrix {
    pub rules: [Rule; 4],
}

impl Default for Matrix {
    fn default() -> Self {
        Self { rules: Quarter::ALL.map(Rule::usual) }
    }
}

impl Matrix {
    pub fn of(store: &Store) -> Self {
        let written = |quarter: Quarter| store.record("matrix", quarter.name()).and_then(Record::read);
        Self { rules: Quarter::ALL.map(|quarter| Rule::with(quarter, written(quarter).unwrap_or_default())) }
    }

    pub fn rule(&self, quarter: Quarter) -> &Rule {
        &self.rules[quarter as usize]
    }

    fn place_of(&self, seen: &Seen<'_>) -> Option<Quarter> {
        self.rules.iter().find(|rule| rule.holds(seen)).map(|rule| rule.quarter)
    }

    pub fn quarter_of(&self, entry: &Entry, today: Date) -> Option<Quarter> {
        self.place_of(&Seen::of(entry, today))
    }

    pub fn joining(&self, entry: &Entry, quarter: Quarter, today: Date) -> Option<Fields> {
        let before = Seen::of(entry, today);
        let rule = self.rule(quarter);
        let edges = self.rules.iter().filter_map(|rule| rule.date.edge());
        let mut days: Vec<Option<i64>> = edges.flat_map(|edge| [Some(edge), Some(edge + 1)]).collect();
        days.push(before.days_left);
        let lists = std::iter::once(before.list).chain(rule.lists.iter().map(String::as_str));
        let tags = || std::iter::once(None).chain(rule.tags.iter().map(|tag| Some(tag.as_str())));
        let mut best: Option<([i64; 6], Seen<'_>)> = None;
        for list in lists {
            for new_tag in tags() {
                for days_left in &days {
                    for is_top in [entry.top, !entry.top] {
                        for level in Level::PRIORITIES {
                            let days_left = *days_left;
                            let after = Seen { level, is_top, days_left, list, new_tag, ..before };
                            let cost = after.cost_from(&before);
                            let is_better = best.as_ref().is_none_or(|(least, _)| cost < *least);
                            if is_better && self.place_of(&after) == Some(quarter) {
                                best = Some((cost, after));
                            }
                        }
                    }
                }
            }
        }
        let (_, after) = best?;
        Some(difference(entry, &before, &after, today))
    }
}

fn difference(entry: &Entry, before: &Seen<'_>, after: &Seen<'_>, today: Date) -> Fields {
    let mut fields = Fields::new();
    if after.level != before.level {
        fields.extend(fields! { "priority": after.level.priority() });
    }
    if after.is_top != before.is_top {
        fields.extend(fields! { "top": after.is_top });
    }
    if let Some(days) = after.days_left.filter(|_| after.days_left != before.days_left) {
        fields.extend(fields! { "day": today.saturating_add(days.days()), "month": Value::Null });
    }
    if after.list != before.list {
        let list = Some(after.list).filter(|list| *list != INBOX_NAME);
        fields.extend(fields! { "list": list, "section": Value::Null });
    }
    if let Some(tag) = after.new_tag {
        fields.extend(
            fields! { "tags": entry.tags.iter().map(String::as_str).chain([tag]).collect::<Vec<_>>() },
        );
    }
    fields
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Author;
    use crate::today::every_entry;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn entry(more: Fields) -> Entry {
        entries(vec![more]).remove(0)
    }

    fn entries(all: Vec<Fields>) -> Vec<Entry> {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        for list in ["work", "home"] {
            let list = Change::set("list", list, fields! { "title": list, "state": "active" });
            store.commit(Author::Me, vec![list]).unwrap();
        }
        let changes = all.into_iter().enumerate().map(|(index, more)| {
            let mut fields = fields! { "type": "task", "text": "Buy milk", "state": "open" };
            fields.extend(more);
            Change::set("entry", format!("t{index}"), fields)
        });
        store.commit(Author::Me, changes.collect()).unwrap();
        every_entry(&store, TODAY)
    }

    fn ruled(rules: &[(Quarter, Fields)]) -> Matrix {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let changes = rules.iter().map(|(quarter, fields)| changed(*quarter, fields.clone()));
        store.commit(Author::Me, changes.collect()).unwrap();
        Matrix::of(&store)
    }

    #[test]
    fn important_and_urgent_mean_what_a_person_expects() {
        use Quarter::*;
        let matrix = Matrix::default();
        for (fields, quarter) in [
            (fields! { "priority": "high", "day": "2026-12-27" }, ImportantUrgent),
            (fields! { "priority": "medium", "day": "2026-12-20" }, ImportantUrgent),
            (fields! { "priority": "medium", "day": "2026-12-29" }, ImportantUrgent),
            (fields! { "priority": "high", "day": "2026-12-30" }, Important),
            (fields! { "priority": "high" }, Important),
            (fields! { "top": true, "day": "2026-12-27" }, ImportantUrgent),
            (fields! { "top": true, "priority": "low" }, Important),
            (fields! { "priority": "low", "day": "2026-12-28" }, Urgent),
            (fields! { "day": "2026-12-27" }, Urgent),
            (fields! { "day": "2026-12-20", "last_day": "2027-01-20" }, Urgent),
            (fields! { "day": "2027-01-05", "last_day": "2027-01-20" }, Neither),
            (fields! { "month": "2026-11" }, Urgent),
            (fields! { "month": "2026-12" }, Neither),
            (fields! {}, Neither),
        ] {
            assert_eq!(matrix.quarter_of(&entry(fields.clone()), TODAY), Some(quarter), "{fields:?}");
        }
    }

    #[test]
    fn the_smallest_change_moves_a_task_to_another_field() {
        use Quarter::*;
        let matrix = Matrix::default();
        let none = Value::Null;
        for (before, quarter, change) in [
            (fields! { "day": "2026-12-27" }, ImportantUrgent, fields! { "priority": "medium" }),
            (fields! { "priority": "high" }, Neither, fields! { "priority": "low" }),
            (fields! { "priority": "low" }, Important, fields! { "priority": "medium" }),
            (
                fields! { "priority": "high", "day": "2026-12-20" },
                Important,
                fields! { "day": "2026-12-30", "month": none },
            ),
            (
                fields! { "priority": "high", "day": "2027-02-20" },
                ImportantUrgent,
                fields! { "day": "2026-12-29", "month": none },
            ),
            (
                fields! {},
                ImportantUrgent,
                fields! { "priority": "medium", "day": "2026-12-29", "month": none },
            ),
            (fields! { "month": "2027-03" }, Urgent, fields! { "day": "2026-12-29", "month": none }),
            (fields! { "top": true, "day": "2026-12-27" }, Urgent, fields! { "top": false }),
            (fields! { "day": "2026-12-27" }, Urgent, fields! {}),
        ] {
            let entry = entry(before.clone());
            assert_eq!(matrix.joining(&entry, quarter, TODAY), Some(change), "{before:?} to {quarter:?}");
        }
    }

    #[test]
    fn a_task_really_belongs_to_the_field_it_was_moved_to() {
        let rules = [
            (Quarter::ImportantUrgent, fields! { "lists": ["work"], "date": "within 5 days" }),
            (Quarter::Important, fields! { "tags": ["deep", "calls"], "date": "any" }),
            (Quarter::Urgent, fields! { "priorities": ["low", "none", "high"] }),
        ];
        let tasks = entries(vec![
            fields! {},
            fields! { "priority": "high", "day": "2026-12-27", "list": "home" },
            fields! { "top": true, "day": "2027-02-01", "tags": ["calls"] },
            fields! { "priority": "low", "month": "2026-12", "list": "work" },
        ]);
        for matrix in [Matrix::default(), ruled(&rules)] {
            for (task, quarter) in tasks.iter().flat_map(|task| Quarter::ALL.map(|quarter| (task, quarter))) {
                let fields = matrix.joining(task, quarter, TODAY).unwrap();
                let mut whole = serde_json::to_value(task).unwrap();
                whole.as_object_mut().unwrap().extend(fields.clone());
                let kept = ["priority", "top", "day", "month", "list", "tags"];
                let whole = whole.as_object().unwrap().clone();
                let moved: Fields = whole
                    .into_iter()
                    .filter(|(name, value)| kept.contains(&name.as_str()) && !value.is_null())
                    .collect();
                let moved = entry(moved);
                assert_eq!(matrix.quarter_of(&moved, TODAY), Some(quarter), "{task:?} with {fields:?}");
            }
        }
    }

    #[test]
    fn a_field_that_asks_for_a_list_or_a_tag_gives_them() {
        let rules = [
            (Quarter::ImportantUrgent, fields! { "lists": ["work"] }),
            (Quarter::Important, fields! { "tags": ["deep"] }),
        ];
        let matrix = ruled(&rules);
        let task = entry(fields! { "priority": "high", "day": "2026-12-27", "list": "home" });
        assert_eq!(matrix.quarter_of(&task, TODAY), None);
        assert_eq!(
            matrix.joining(&task, Quarter::ImportantUrgent, TODAY),
            Some(fields! { "list": "work", "section": Value::Null })
        );
        let task = entry(fields! { "priority": "high", "tags": ["calls"] });
        assert_eq!(
            matrix.joining(&task, Quarter::Important, TODAY),
            Some(fields! { "tags": ["calls", "deep"] })
        );
    }

    #[test]
    fn a_field_nothing_can_enter_says_so() {
        let everything = fields! { "priorities": Vec::<Level>::new(), "date": "any" };
        let matrix = ruled(&[(Quarter::ImportantUrgent, everything)]);
        let task = entry(fields! {});
        assert_eq!(matrix.quarter_of(&task, TODAY), Some(Quarter::ImportantUrgent));
        assert_eq!(matrix.joining(&task, Quarter::Urgent, TODAY), None);
    }

    #[test]
    fn a_rule_is_changed_and_put_back_and_only_what_was_written_differs() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        assert_eq!(Matrix::of(&store), Matrix::default());
        let fields = fields! { "title": "Do it now", "date": "within 0 days", "lists": ["work", "inbox"] };
        store.commit(Author::Me, vec![changed(Quarter::ImportantUrgent, fields)]).unwrap();
        let matrix = Matrix::of(&store);
        let rule = matrix.rule(Quarter::ImportantUrgent);
        assert_eq!((rule.title.as_str(), rule.date), ("Do it now", Near::Within(0)));
        assert_eq!(rule.levels_told(), "high, medium, top task");
        assert!(!rule.is_usual() && matrix.rule(Quarter::Urgent).is_usual());
        store.commit(Author::Me, vec![back_to_usual(Quarter::ImportantUrgent)]).unwrap();
        assert_eq!(Matrix::of(&store), Matrix::default());
    }

    #[test]
    fn how_near_a_date_is_reads_like_a_sentence() {
        for (typed, near) in [
            ("within 2 days", Near::Within(2)),
            ("Within 1 day", Near::Within(1)),
            ("today", Near::Within(0)),
            ("later than 7 days", Near::LaterThan(7)),
            ("not within 7 days", Near::LaterThan(7)),
            ("any", Near::Any),
        ] {
            assert_eq!(Near::parse(typed), Some(near), "{typed}");
            assert_eq!(Near::parse(&near.to_string()), Some(near));
        }
        for typed in ["", "soon", "within two days", "within 400 days", "within -1 days", "2 days"] {
            assert_eq!(Near::parse(typed), None, "{typed}");
        }
    }
}
