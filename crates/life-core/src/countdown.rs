use crate::clock::Stamp;
use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::remind::Reminder;
use crate::repeat::Repeat;
use crate::series::days_between;
use crate::store::{Record, Store};
use crate::text::value_text;
use jiff::ToSpan;
use jiff::civil::{Date, DateTime};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

const LEAP_YEAR: i16 = 2000;
const MOST_DAYS_BEFORE: u32 = 366;
const USUAL_DAYS_BEFORE: u32 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CountdownType {
    Day,
    Birthday,
    Anniversary,
    Since,
}

impl CountdownType {
    pub const ALL: [Self; 4] = [Self::Day, Self::Birthday, Self::Anniversary, Self::Since];

    pub fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Birthday => "birthday",
            Self::Anniversary => "anniversary",
            Self::Since => "since",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CountdownState {
    #[default]
    Active,
    Archived,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Anchor {
    pub year: Option<i16>,
    pub month: i8,
    pub day: i8,
}

impl Anchor {
    pub fn parse(text: &str) -> Option<Self> {
        if let Some(day) = Some(text).filter(|text| text.len() == 10).and_then(|text| text.parse().ok()) {
            return Some(Self::on(day));
        }
        let (month, day) = text.split_once('-').filter(|_| text.len() == 5)?;
        Self::without_year(month.parse().ok()?, day.parse().ok()?)
    }

    pub fn on(day: Date) -> Self {
        Self { year: Some(day.year()), month: day.month(), day: day.day() }
    }

    pub fn without_year(month: i8, day: i8) -> Option<Self> {
        Date::new(LEAP_YEAR, month, day).is_ok().then_some(Self { year: None, month, day })
    }

    pub fn first(self) -> Date {
        let year = self.year.unwrap_or(LEAP_YEAR);
        Date::new(year, self.month, self.day).unwrap_or(Date::new(year, self.month, 28).unwrap_or(Date::MIN))
    }

    pub fn told(self) -> String {
        let form = if self.year.is_some() { "%-d %B %Y" } else { "%-d %B" };
        self.first().strftime(form).to_string()
    }
}

impl fmt::Display for Anchor {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.year.is_some() {
            write!(formatter, "{}", self.first())
        } else {
            write!(formatter, "{:02}-{:02}", self.month, self.day)
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Always,
    OnTheDay,
    DaysBefore(u32),
}

impl Shown {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "always" => Some(Self::Always),
            "on the day" => Some(Self::OnTheDay),
            text => {
                let count = text.strip_suffix(" days before").or_else(|| text.strip_suffix(" day before"))?;
                let count = count.parse::<u32>().ok()?;
                (1..=MOST_DAYS_BEFORE).contains(&count).then_some(Self::DaysBefore(count))
            }
        }
    }

    pub fn parse_typed(text: &str) -> Option<Self> {
        let typed = text.trim().to_lowercase();
        let count = typed.trim_end_matches("before").trim();
        let count = ["days", "day", "d"].iter().find_map(|unit| count.strip_suffix(unit)).unwrap_or(count);
        match typed.as_str() {
            "day" | "the day" | "that day" | "0" => Some(Self::OnTheDay),
            typed => Self::parse(typed).or_else(|| Self::parse(&format!("{} days before", count.trim()))),
        }
    }
}

impl fmt::Display for Shown {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Always => formatter.write_str("always"),
            Self::OnTheDay => formatter.write_str("on the day"),
            Self::DaysBefore(1) => formatter.write_str("1 day before"),
            Self::DaysBefore(days) => write!(formatter, "{days} days before"),
        }
    }
}

macro_rules! written_as_text {
    ($type:ty, $about:literal) => {
        impl Serialize for $type {
            fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $type {
            fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
                let text = String::deserialize(deserializer)?;
                Self::parse(&text)
                    .ok_or_else(|| serde::de::Error::custom(format!("\"{text}\" is not {}", $about)))
            }
        }
    };
}

written_as_text!(Anchor, "a day");
written_as_text!(Shown, "a time to show it");

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Written {
    title: String,
    day: Anchor,
    #[serde(rename = "type")]
    countdown_type: CountdownType,
    #[serde(default)]
    state: CountdownState,
    repeat: Option<Repeat>,
    show: Option<Shown>,
    #[serde(default)]
    pinned: bool,
    #[serde(default)]
    remind: Vec<Reminder>,
    snooze: Option<DateTime>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Countdown {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    #[serde(rename = "type")]
    pub countdown_type: CountdownType,
    pub day: Anchor,
    pub state: CountdownState,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<Repeat>,
    pub show: Shown,
    pub pinned: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remind: Vec<Reminder>,
    #[serde(skip)]
    pub snooze: Option<DateTime>,
    pub next: Option<Date>,
    pub days_left: Option<i64>,
    pub days_passed: Option<i64>,
    pub years: Option<i64>,
    pub told: String,
    #[serde(skip)]
    pub seen_on: Date,
    #[serde(skip)]
    pinned_at: Stamp,
}

impl Countdown {
    pub fn preview(fields: &Fields, today: Date) -> Option<Self> {
        let written = serde_json::from_value(Value::Object(fields.clone())).ok()?;
        Some(Self::with(written, String::new(), Stamp::next(0, None, ""), today))
    }

    fn read(record: &Record, today: Date) -> Option<Self> {
        Some(Self::with(record.read()?, record.reference.clone(), record.changed.clone(), today))
    }

    fn with(written: Written, reference: String, pinned_at: Stamp, today: Date) -> Self {
        let comes_back = match written.countdown_type {
            CountdownType::Birthday | CountdownType::Anniversary => true,
            CountdownType::Day => written.day.year.is_none(),
            CountdownType::Since => false,
        };
        let every_year = || Repeat::parse("every year").filter(|_| comes_back);
        let repeat = written.repeat.filter(|_| written.countdown_type != CountdownType::Since);
        let usual =
            if comes_back || repeat.is_some() { Shown::DaysBefore(USUAL_DAYS_BEFORE) } else { Shown::Always };
        let mut countdown = Self {
            reference,
            title: written.title,
            countdown_type: written.countdown_type,
            day: written.day,
            state: written.state,
            repeat: repeat.or_else(every_year),
            show: written.show.unwrap_or(usual),
            pinned: written.pinned,
            remind: written.remind,
            snooze: written.snooze,
            next: None,
            days_left: None,
            days_passed: None,
            years: None,
            told: String::new(),
            seen_on: today,
            pinned_at,
        };
        countdown.next = countdown.next_from(today);
        countdown.days_left = countdown.next.map(|next| days_between(today, next));
        countdown.days_passed = Some(days_between(countdown.start(), today))
            .filter(|passed| countdown.next.is_none() && *passed >= 0);
        countdown.years = countdown.next.and_then(|next| countdown.years_on(next));
        countdown.told = countdown.told_in_full();
        countdown
    }

    pub fn start(&self) -> Date {
        let first = self.day.first();
        if self.day.year.is_some() || self.countdown_type != CountdownType::Since {
            return first;
        }
        let in_year = |year: i16| Anchor { year: Some(year), ..self.day }.first();
        let this_year = in_year(self.seen_on.year());
        if this_year <= self.seen_on { this_year } else { in_year(self.seen_on.year() - 1) }
    }

    pub fn dates_between(&self, first: Date, last: Date) -> Vec<Date> {
        let start = self.start();
        let every_year = || Repeat::parse("every year").filter(|_| self.counts_up());
        let dates: Box<dyn Iterator<Item = Date>> = match self.repeat.clone().or_else(every_year) {
            Some(repeat) => Box::new(repeat.dates(start)),
            None => Box::new(std::iter::once(start)),
        };
        dates.skip_while(|day| *day < first).take_while(|day| *day <= last).collect()
    }

    pub fn counts_up(&self) -> bool {
        self.countdown_type == CountdownType::Since
    }

    fn days_to_its_day(&self) -> Option<i64> {
        if !self.counts_up() || self.next.is_some() {
            return self.days_left;
        }
        let ahead = self.dates_between(self.seen_on, self.seen_on.saturating_add(1.year()));
        ahead.first().map(|day| days_between(self.seen_on, *day))
    }

    fn next_from(&self, today: Date) -> Option<Date> {
        let start = self.start();
        if start >= today && (self.countdown_type != CountdownType::Since || start > today) {
            return Some(start);
        }
        self.repeat.as_ref()?.dates(start).find(|day| *day >= today)
    }

    pub fn years_on(&self, day: Date) -> Option<i64> {
        let year = self.day.year.filter(|_| self.countdown_type != CountdownType::Day)?;
        Some(i64::from(day.year() - year)).filter(|years| *years > 0)
    }

    pub fn is_active(&self) -> bool {
        self.state == CountdownState::Active
    }

    pub fn is_today(&self) -> bool {
        self.days_left == Some(0)
    }

    pub fn is_over(&self) -> bool {
        !self.counts_up() && self.next.is_none()
    }

    pub fn is_shown_today(&self) -> bool {
        let is_near = match (self.show, self.days_to_its_day()) {
            (Shown::Always, _) => true,
            (_, None) => false,
            (Shown::OnTheDay, Some(left)) => left == 0,
            (Shown::DaysBefore(days), Some(left)) => left <= i64::from(days),
        };
        self.is_active() && !self.is_over() && (is_near || self.pinned)
    }

    pub fn label_on(&self, day: Date) -> String {
        let title = &self.title;
        let is_named = title.to_lowercase().contains("birthday");
        match (self.countdown_type, self.years_on(day)) {
            (CountdownType::Birthday, Some(years)) if is_named => format!("{title}, {years}"),
            (CountdownType::Birthday, Some(years)) => format!("{title} turns {years}"),
            (CountdownType::Birthday, None) if !is_named => format!("{title}'s birthday"),
            (CountdownType::Anniversary | CountdownType::Since, Some(1)) => format!("{title}, 1 year"),
            (CountdownType::Anniversary | CountdownType::Since, Some(years)) => {
                format!("{title}, {years} years")
            }
            _ => title.clone(),
        }
    }

    pub fn label(&self) -> String {
        if self.counts_up() {
            return self.title.clone();
        }
        self.label_on(self.next.unwrap_or(self.start()))
    }

    pub fn when(&self) -> String {
        match (self.countdown_type, self.days_left, self.days_passed) {
            (CountdownType::Since, Some(1), _) => "from tomorrow".to_owned(),
            (CountdownType::Since, Some(left), _) => format!("starts in {}", days_told(left)),
            (CountdownType::Since, None, Some(0)) => "from today".to_owned(),
            (CountdownType::Since, None, Some(passed)) => days_told(passed),
            (_, Some(0), _) => "today".to_owned(),
            (_, Some(1), _) => "tomorrow".to_owned(),
            (_, Some(left), _) => format!("in {}", days_told(left)),
            (_, None, Some(1)) => "yesterday".to_owned(),
            (_, None, passed) => format!("{} ago", days_told(passed.unwrap_or_default())),
        }
    }

    pub fn about(&self) -> String {
        if !self.counts_up() {
            let next = self.next.unwrap_or(self.start());
            return next.strftime("%A, %-d %B %Y").to_string();
        }
        let since = format!("since {}", self.start().strftime("%-d %B %Y"));
        match length_between(self.start(), self.seen_on) {
            Some(length) => format!("{length}, {since}"),
            None => since,
        }
    }

    fn told_in_full(&self) -> String {
        let label = self.label();
        match self.countdown_type {
            CountdownType::Since => format!("{label}: {}, {}", self.when(), self.about()),
            _ => format!("{label} {}, {}", self.when(), self.about()),
        }
    }
}

fn days_told(days: i64) -> String {
    let count = value_text(days as f64, "");
    if days == 1 { "1 day".to_owned() } else { format!("{count} days") }
}

fn length_between(from: Date, to: Date) -> Option<String> {
    let months = i64::from(to.year() - from.year()) * 12 + i64::from(to.month() - from.month());
    let months = if from.saturating_add(months.months()) > to { months - 1 } else { months };
    let count = |count: i64, one: &str| match count {
        0 => None,
        1 => Some(format!("1 {one}")),
        count => Some(format!("{count} {one}s")),
    };
    let parts: Vec<String> =
        [count(months / 12, "year"), count(months % 12, "month")].into_iter().flatten().collect();
    (months > 0).then(|| parts.join(" "))
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Countdowns {
    pub active: Vec<Countdown>,
    pub archived: Vec<Countdown>,
}

impl Countdowns {
    pub fn of(store: &Store, today: Date) -> Self {
        let mut all: Vec<Countdown> =
            store.records("countdown").filter_map(|record| Countdown::read(record, today)).collect();
        let pinned = all.iter().filter(|one| one.pinned && one.is_active());
        let pinned = pinned.max_by(|one, other| one.pinned_at.cmp(&other.pinned_at));
        let pinned = pinned.map(|one| one.reference.clone());
        for countdown in &mut all {
            countdown.pinned = pinned.as_ref() == Some(&countdown.reference);
        }
        let place = |one: &Countdown| {
            let group = match (one.countdown_type, one.days_left) {
                (_, Some(_)) => 0,
                (CountdownType::Since, None) => 1,
                (_, None) => 2,
            };
            (!one.pinned, group, one.days_left.or(one.days_passed), one.title.clone())
        };
        all.sort_by_key(place);
        let (active, archived) = all.into_iter().partition(Countdown::is_active);
        Self { active, archived }
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty() && self.archived.is_empty()
    }

    pub fn shown_today(&self) -> impl Iterator<Item = &Countdown> {
        self.active.iter().filter(|countdown| countdown.is_shown_today())
    }

    pub fn on(&self, day: Date) -> impl Iterator<Item = (&Countdown, String)> {
        let falls = move |one: &&Countdown| !one.dates_between(day, day).is_empty();
        self.active.iter().filter(falls).map(move |one| (one, one.label_on(day)))
    }

    pub fn get(&self, reference: &str) -> Option<&Countdown> {
        self.active.iter().chain(&self.archived).find(|countdown| countdown.reference == reference)
    }
}

pub fn pin(store: &Store, reference: &str, is_pinned: bool) -> Vec<Change> {
    let set =
        |reference: &str, pinned: Value| Change::set("countdown", reference, fields! { "pinned": pinned });
    if !is_pinned {
        return vec![set(reference, Value::Null)];
    }
    let others = store.records("countdown").filter(|record| {
        record.reference != reference && record.fields.get("pinned") == Some(&Value::Bool(true))
    });
    let mut changes: Vec<Change> = others.map(|record| set(&record.reference, Value::Null)).collect();
    changes.push(set(reference, Value::Bool(true)));
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Author;
    use jiff::civil::date;
    use tempfile::TempDir;

    const TODAY: Date = date(2026, 12, 27);

    fn seen(today: Date, all: &[(&str, &str, &str, Fields)]) -> Countdowns {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        for (title, countdown_type, day, more) in all {
            let mut fields = fields! {
                "title": title, "type": countdown_type, "day": day, "state": "active",
            };
            fields.extend(more.clone());
            store.commit(Author::Me, vec![Change::set("countdown", *title, fields)]).unwrap();
        }
        Countdowns::of(&store, today)
    }

    fn told(today: Date, title: &str, countdown_type: &str, day: &str) -> String {
        seen(today, &[(title, countdown_type, day, fields! {})]).active.remove(0).told
    }

    #[test]
    fn a_day_ahead_today_and_behind_is_told_in_plain_words() {
        for (day, words) in [
            ("2027-05-12", "Lisbon in 136 days, Wednesday, 12 May 2027"),
            ("2026-12-28", "Lisbon tomorrow, Monday, 28 December 2026"),
            ("2026-12-27", "Lisbon today, Sunday, 27 December 2026"),
            ("2026-12-26", "Lisbon yesterday, Saturday, 26 December 2026"),
            ("2026-12-15", "Lisbon 12 days ago, Tuesday, 15 December 2026"),
            ("05-12", "Lisbon in 136 days, Wednesday, 12 May 2027"),
        ] {
            assert_eq!(told(TODAY, "Lisbon", "day", day), words);
        }
    }

    #[test]
    fn a_birthday_tells_the_age_only_when_the_year_is_known() {
        for (day, words) in [
            ("1997-01-08", "Anna turns 30 in 12 days, Friday, 8 January 2027"),
            ("01-08", "Anna's birthday in 12 days, Friday, 8 January 2027"),
            ("1996-12-27", "Anna turns 30 today, Sunday, 27 December 2026"),
            ("1996-12-26", "Anna turns 31 in 364 days, Sunday, 26 December 2027"),
            ("2026-12-01", "Anna turns 1 in 339 days, Wednesday, 1 December 2027"),
        ] {
            assert_eq!(told(TODAY, "Anna", "birthday", day), words);
        }
        assert_eq!(
            told(TODAY, "Anna's birthday", "birthday", "1997-01-08").split(" in").next(),
            Some("Anna's birthday, 30")
        );
        assert_eq!(
            told(TODAY, "Together", "anniversary", "2021-12-28").split(',').nth(1),
            Some(" 5 years tomorrow")
        );
    }

    #[test]
    fn a_birthday_on_29_february_comes_every_year() {
        for (today, words) in [
            (date(2027, 2, 27), "Leo turns 31 tomorrow, Sunday, 28 February 2027"),
            (date(2027, 2, 28), "Leo turns 31 today, Sunday, 28 February 2027"),
            (date(2027, 3, 1), "Leo turns 32 in 365 days, Tuesday, 29 February 2028"),
            (date(2028, 2, 28), "Leo turns 32 tomorrow, Tuesday, 29 February 2028"),
        ] {
            assert_eq!(told(today, "Leo", "birthday", "1996-02-29"), words);
        }
        let words = "Leo's birthday today, Sunday, 28 February 2027";
        assert_eq!(told(date(2027, 2, 28), "Leo", "birthday", "02-29"), words);
    }

    #[test]
    fn days_since_are_counted_up() {
        for (day, words) in [
            ("2026-02-18", "Quit smoking: 312 days, 10 months, since 18 February 2026"),
            ("2021-10-20", "Quit smoking: 1 894 days, 5 years 2 months, since 20 October 2021"),
            ("2026-12-26", "Quit smoking: 1 day, since 26 December 2026"),
            ("2026-12-27", "Quit smoking: from today, since 27 December 2026"),
            ("2027-01-01", "Quit smoking: starts in 5 days, since 1 January 2027"),
        ] {
            assert_eq!(told(TODAY, "Quit smoking", "since", day), words);
        }
    }

    #[test]
    fn days_that_matter_are_found_on_their_dates() {
        let seen = seen(
            TODAY,
            &[
                ("Anna", "birthday", "1996-04-03", fields! {}),
                ("No sugar", "since", "2025-04-03", fields! {}),
                ("Payday", "day", "2026-12-10", fields! { "repeat": "every month" }),
            ],
        );
        let on = |day: Date| seen.on(day).map(|(_, label)| label).collect::<Vec<_>>();
        assert_eq!(on(date(2027, 4, 3)), ["Anna turns 31", "No sugar, 2 years"]);
        assert_eq!(on(date(2025, 4, 3)), ["Anna turns 29", "No sugar"]);
        assert_eq!(on(date(2027, 2, 10)), ["Payday"]);
        assert!(on(date(2026, 11, 10)).is_empty());
    }

    #[test]
    fn each_one_chooses_when_it_is_shown_and_a_day_that_passed_leaves() {
        let shows = |show: &str| fields! { "show": show };
        let seen = seen(
            TODAY,
            &[
                ("far", "day", "2027-05-12", fields! {}),
                ("far but quiet", "day", "2027-05-12", shows("3 days before")),
                ("near", "day", "2026-12-30", shows("3 days before")),
                ("near but quiet", "day", "2026-12-30", shows("on the day")),
                ("now", "day", "2026-12-27", shows("on the day")),
                ("over", "day", "2026-12-26", shows("always")),
                ("birthday far", "birthday", "05-12", fields! {}),
                ("birthday near", "birthday", "01-03", fields! {}),
                ("counts up", "since", "2020-01-01", fields! {}),
                ("a year of it soon", "since", "2025-12-29", shows("3 days before")),
                ("a year of it far", "since", "2026-01-29", shows("3 days before")),
            ],
        );
        let shown: Vec<&str> = seen.shown_today().map(|one| one.title.as_str()).collect();
        assert_eq!(shown, ["now", "near", "birthday near", "far", "a year of it soon", "counts up"]);
        assert_eq!(seen.active.last().unwrap().title, "over");
    }

    #[test]
    fn one_is_pinned_and_comes_first() {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        for (title, day) in [("soon", "2026-12-29"), ("later", "2027-05-12")] {
            let fields = fields! {
                "title": title, "type": "day", "day": day, "show": "on the day", "state": "active",
            };
            store.commit(Author::Me, vec![Change::set("countdown", title, fields)]).unwrap();
        }
        let pinned = |store: &Store| -> Vec<String> {
            Countdowns::of(store, TODAY).shown_today().map(|one| one.title.clone()).collect()
        };
        for title in ["soon", "later"] {
            let changes = pin(&store, title, true);
            store.commit(Author::Me, changes).unwrap();
            assert_eq!(pinned(&store), [title]);
        }
        store.undo(Author::Me).unwrap();
        assert_eq!(pinned(&store), ["soon"], "one undo gives the pin back");
        let changes = pin(&store, "soon", false);
        store.commit(Author::Me, changes).unwrap();
        assert!(pinned(&store).is_empty());
    }

    #[test]
    fn days_and_times_to_show_are_read_the_way_they_are_written() {
        for written in ["always", "on the day", "1 day before", "7 days before"] {
            assert_eq!(Shown::parse(written).unwrap().to_string(), written);
        }
        assert_eq!(Shown::parse("0 days before"), None);
        for written in ["1996-04-03", "04-03", "02-29", "1996-02-29"] {
            assert_eq!(Anchor::parse(written).unwrap().to_string(), written);
        }
        for wrong in ["1997-02-29", "02-30", "4-3", "13-01", "april"] {
            assert_eq!(Anchor::parse(wrong), None, "{wrong}");
        }
        for (typed, written) in [("7", "7 days before"), ("3 days", "3 days before"), ("day", "on the day")] {
            assert_eq!(Shown::parse_typed(typed).unwrap().to_string(), written);
        }
    }
}
