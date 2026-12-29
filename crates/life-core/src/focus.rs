use crate::event::Change;
use crate::fields;
use crate::hours::{DAY_LONG, Stretch, minute_of};
use crate::occurrence::{origin, series_and_day};
use crate::schema::minutes_from_text;
use crate::store::{Record, Store};
use crate::tasks::{INBOX, Tasks};
use crate::text::length_text;
use crate::timer::{Outcome, Piece, Rhythm, Saved, Subject};
use crate::today::Entry;
use jiff::ToSpan;
use jiff::civil::{Date, DateTime, Time};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const ROUND: &str = "focus-round";
pub const BREAK: &str = "focus-break";
pub const LONG_BREAK: &str = "focus-long-break";
pub const ROUNDS: &str = "focus-rounds";
pub const NEXT: &str = "focus-next";
pub const BY_ITSELF: &str = "by-itself";
pub const BY_HAND: &str = "by-hand";
const NO_TASK: &str = "No task";
const HABITS: &str = "Habits";
const LOST_TASK: &str = "A dropped task";

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct FocusRecord {
    day: Date,
    minutes: u32,
    time: Option<String>,
    entry: Option<String>,
    habit: Option<String>,
    #[serde(default)]
    round: bool,
    note: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Session {
    #[serde(rename = "ref")]
    pub reference: String,
    pub day: Date,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    pub minutes: u32,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub round: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub habit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    #[serde(skip)]
    pub list_reference: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl Session {
    pub fn name(&self) -> &str {
        self.title.as_deref().or(self.note.as_deref()).unwrap_or(NO_TASK)
    }

    pub fn starts_at(&self) -> Option<Time> {
        self.time.as_deref()?.parse().ok()
    }

    fn minutes_of_day(&self) -> Option<Stretch> {
        let from = minute_of(self.starts_at()?);
        Some(Stretch::new(from, from + self.minutes))
    }

    fn began_before(&self, moment: DateTime) -> bool {
        self.day.to_datetime(self.starts_at().unwrap_or(Time::midnight())) < moment
    }

    fn what(&self) -> String {
        match (&self.entry, &self.habit) {
            (Some(entry), _) => format!("entry {}", series_of(entry)),
            (None, Some(habit)) => format!("habit {habit}"),
            (None, None) => format!("note {}", self.note.as_deref().unwrap_or_default().to_lowercase()),
        }
    }
}

fn series_of(reference: &str) -> &str {
    let mut at = reference;
    while let Some(before) = origin(at) {
        at = before;
    }
    at
}

pub fn name_of(store: &Store, kind: &str, reference: &str) -> String {
    let name = |reference: &str| {
        let fields = &store.once_known(kind, reference)?.fields;
        fields.get("text").or(fields.get("title"))?.as_str().map(str::to_owned)
    };
    name(reference).or_else(|| name(series_of(reference))).unwrap_or(LOST_TASK.to_owned())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Sum {
    pub minutes: u32,
    pub rounds: u32,
}

impl Sum {
    fn of<'a>(sessions: impl Iterator<Item = &'a Session>) -> Self {
        sessions.fold(Self::default(), |sum, session| Self {
            minutes: sum.minutes + session.minutes,
            rounds: sum.rounds + u32::from(session.round),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Period {
    Day,
    Week,
    Month,
    Year,
}

impl Period {
    pub const ALL: [Self; 4] = [Self::Day, Self::Week, Self::Month, Self::Year];

    pub fn name(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
        }
    }

    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        let text = if text == "today" { "day" } else { text.as_str() };
        Self::ALL.into_iter().find(|period| period.name() == text)
    }

    pub fn first(self, day: Date) -> Date {
        match self {
            Self::Day => day,
            Self::Week => day.saturating_sub(i64::from(day.weekday().to_monday_zero_offset()).days()),
            Self::Month => day.first_of_month(),
            Self::Year => day.first_of_year(),
        }
    }

    pub fn last(self, day: Date) -> Date {
        self.step(self.first(day), 1).saturating_sub(1.day())
    }

    pub fn step(self, day: Date, by: i64) -> Date {
        day.saturating_add(match self {
            Self::Day => by.days(),
            Self::Week => by.weeks(),
            Self::Month => by.months(),
            Self::Year => by.years(),
        })
    }

    pub fn beside(self, by: isize) -> Self {
        let at = Self::ALL.iter().position(|period| *period == self).unwrap_or_default() as isize;
        Self::ALL[(at + by).rem_euclid(Self::ALL.len() as isize) as usize]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Share {
    pub title: String,
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    pub reference: Option<String>,
    pub minutes: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Statistics {
    pub period: Period,
    pub first: Date,
    pub last: Date,
    pub total: Sum,
    pub before: Sum,
    pub is_compared_by_now: bool,
    pub bars: Vec<(Date, u32)>,
    pub hours: Vec<u32>,
    pub lists: Vec<Share>,
    pub tags: Vec<Share>,
    pub tasks: Vec<Share>,
}

impl Statistics {
    pub fn busiest_hours(&self) -> Option<(usize, usize)> {
        let pairs = self.hours.windows(2).enumerate().map(|(at, pair)| (pair[0] + pair[1], pair[0], at));
        let (most, _, at) = pairs.max_by_key(|(sum, first, at)| (*sum, *first, std::cmp::Reverse(*at)))?;
        (most > 0).then_some((at, at + 2))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Progress {
    pub done: u32,
    pub planned: Option<u32>,
    pub in_all: Option<u32>,
}

impl Progress {
    pub fn is_empty(self) -> bool {
        self.done == 0 && self.in_all.is_none()
    }

    pub fn rounds_to_go(self, rhythm: &Rhythm) -> Option<u32> {
        let left = self.planned?.saturating_sub(self.done);
        Some(left.div_ceil(rhythm.round.max(1)))
    }

    pub fn told(self) -> String {
        match self.planned {
            Some(planned) => format!("{} of {}", length_text(self.done), length_text(planned)),
            None => format!("{} so far", length_text(self.done)),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Focus {
    pub sessions: Vec<Session>,
    pub rhythm: Rhythm,
    on_things: BTreeMap<String, u32>,
    on_series: BTreeMap<String, u32>,
    on_days: BTreeMap<Date, u32>,
}

pub fn rhythm(store: &Store) -> Rhythm {
    let usual = Rhythm::default();
    let value = |name: &str| store.record("setting", name)?.fields.get("value")?.as_str().map(str::to_owned);
    let length =
        |name: &str, usual: u32| value(name).and_then(|value| minutes_from_text(&value)).unwrap_or(usual);
    Rhythm {
        round: length(ROUND, usual.round),
        short_break: length(BREAK, usual.short_break),
        long_break: length(LONG_BREAK, usual.long_break),
        rounds: value(ROUNDS).and_then(|value| value.parse().ok()).unwrap_or(usual.rounds),
        goes_on: value(NEXT).is_some_and(|value| value == BY_ITSELF),
    }
}

impl Focus {
    pub fn of(store: &Store, entries: &[Entry], tasks: &Tasks) -> Self {
        let by_reference: BTreeMap<&str, &Entry> =
            entries.iter().map(|entry| (entry.reference.as_str(), entry)).collect();
        let entry_of = |reference: &str| {
            let series = series_and_day(reference).map(|(series, _)| series);
            by_reference.get(reference).or_else(|| by_reference.get(series?)).copied()
        };
        let goal_named = |kind: &str, reference: &str| {
            let goal = |reference: &str| {
                store.once_known(kind, reference)?.fields.get("goal")?.as_str().map(str::to_owned)
            };
            goal(reference).or_else(|| goal(series_of(reference)))
        };
        let goal_of_entry = |reference: &str| {
            let parent = || entry_of(reference)?.parent.as_deref();
            goal_named("entry", reference).or_else(|| goal_named("entry", parent()?))
        };
        let read = |record: &Record| {
            let read: FocusRecord = record.read()?;
            let entry = read.entry.as_deref().and_then(entry_of);
            let title = match (&read.entry, &read.habit) {
                (Some(reference), _) => {
                    let title = entry.map(|entry| entry.text.clone());
                    Some(title.unwrap_or_else(|| name_of(store, "entry", reference)))
                }
                (None, Some(habit)) => Some(name_of(store, "habit", habit)),
                (None, None) => None,
            };
            let goal = match (&read.entry, &read.habit) {
                (Some(reference), _) => goal_of_entry(reference),
                (None, Some(habit)) => goal_named("habit", habit),
                (None, None) => None,
            };
            Some(Session {
                goal,
                reference: record.reference.clone(),
                day: read.day,
                time: read.time,
                minutes: read.minutes,
                round: read.round,
                title,
                list: entry.and_then(|entry| entry.list.clone()),
                list_reference: None,
                tags: entry.map(|entry| entry.tags.clone()).unwrap_or_default(),
                entry: read.entry,
                habit: read.habit,
                note: read.note,
            })
        };
        let mut sessions: Vec<Session> = store.records("focus").filter_map(read).collect();
        sessions.sort_by(|one, other| {
            (one.day, &one.time, &one.reference).cmp(&(other.day, &other.time, &other.reference))
        });
        let mut focus = Self {
            rhythm: rhythm(store),
            on_things: BTreeMap::new(),
            on_series: BTreeMap::new(),
            on_days: BTreeMap::new(),
            sessions: Vec::new(),
        };
        for session in &sessions {
            *focus.on_days.entry(session.day).or_default() += session.minutes;
            if let Some(thing) = session.entry.as_ref().or(session.habit.as_ref()) {
                *focus.on_things.entry(thing.clone()).or_default() += session.minutes;
                *focus.on_series.entry(series_of(thing).to_owned()).or_default() += session.minutes;
            }
        }
        for session in &mut sessions {
            let list = session.list.as_deref().and_then(|list| tasks.list(list));
            session.list_reference = list.map(|list| list.reference.clone());
            session.list = list.map(|list| list.title.clone());
        }
        focus.sessions = sessions;
        focus
    }

    pub fn session(&self, reference: &str) -> Option<&Session> {
        self.sessions.iter().find(|session| session.reference == reference)
    }

    pub fn on_entry(&self, entry: &Entry) -> Progress {
        let minutes_on = |entry: &Entry| match Subject::of(entry) {
            Subject::Entry(thing) | Subject::Habit(thing) => self.on_things.get(&thing).copied(),
        };
        let done = std::iter::once(entry).chain(&entry.subtasks).filter_map(minutes_on).sum();
        let is_one_of_many = entry.comes_from_a_series() || origin(&entry.reference).is_some();
        let in_all = self.on_series.get(series_of(&entry.reference)).copied();
        Progress { done, planned: entry.minutes, in_all: in_all.filter(|all| is_one_of_many && *all > done) }
    }

    pub fn on_habit(&self, reference: &str) -> Progress {
        let done = self.on_things.get(reference).copied().unwrap_or_default();
        Progress { done, ..Progress::default() }
    }

    pub fn on_day(&self, day: Date) -> u32 {
        self.on_days.get(&day).copied().unwrap_or_default()
    }

    pub fn between(&self, first: Date, last: Date) -> impl DoubleEndedIterator<Item = &Session> {
        self.sessions.iter().filter(move |session| (first..=last).contains(&session.day))
    }

    pub fn sum(&self, first: Date, last: Date) -> Sum {
        Sum::of(self.between(first, last))
    }

    pub fn marks_on(&self, day: Date) -> Vec<Stretch> {
        let before = day.yesterday().unwrap_or(day);
        let whole_day = Stretch::new(0, DAY_LONG);
        let marks = self.between(before, day).filter_map(|session| {
            let stretch = session.minutes_of_day()?;
            if session.day == day {
                return stretch.within(whole_day);
            }
            (stretch.to > DAY_LONG).then(|| Stretch::new(0, stretch.to - DAY_LONG))
        });
        marks.collect()
    }

    pub fn statistics(&self, period: Period, day: Date, now: DateTime) -> Statistics {
        let (first, last) = (period.first(day), period.last(day));
        let sessions: Vec<&Session> = self.between(first, last).collect();
        let (first_before, last_before) = (period.step(first, -1), first.saturating_sub(1.day()));
        let is_compared_by_now = (first..=last).contains(&now.date());
        let passed = first.to_datetime(Time::midnight()).duration_until(now);
        let until = first_before.to_datetime(Time::midnight()).saturating_add(passed);
        let before = Sum::of(
            self.between(first_before, last_before)
                .filter(|session| !is_compared_by_now || session.began_before(until)),
        );
        let step = if period == Period::Year { 1.month() } else { 1.day() };
        let bars = first.series(step).take_while(|from| *from <= last);
        let bars = bars.map(|from| {
            let to = if period == Period::Year { from.last_of_month() } else { from };
            (from, self.sum(from, to).minutes)
        });
        let mut hours = vec![0; 24];
        for stretch in sessions.iter().filter_map(|session| session.minutes_of_day()) {
            for hour in stretch.from / 60..=stretch.to.saturating_sub(1) / 60 {
                let shared = stretch.within(Stretch::new(hour * 60, (hour + 1) * 60));
                hours[hour as usize % 24] += shared.map_or(0, Stretch::minutes);
            }
        }
        let list_of = |session: &Session| match (&session.list, &session.entry, &session.habit) {
            (Some(list), _, _) => list.clone(),
            (None, Some(_), _) => INBOX.to_owned(),
            (None, None, Some(_)) => HABITS.to_owned(),
            (None, None, None) => NO_TASK.to_owned(),
        };
        let tags = sessions.iter().flat_map(|session| {
            session
                .tags
                .iter()
                .map(move |tag| (tag.clone(), (format!("#{tag}"), Some(tag.clone()), session.minutes)))
        });
        Statistics {
            period,
            first,
            last,
            total: Sum::of(sessions.iter().copied()),
            before,
            is_compared_by_now,
            bars: bars.collect(),
            hours,
            lists: shares(sessions.iter().map(|session| {
                let list = list_of(session);
                let own = session.list_reference.clone();
                let key = own.as_ref().map_or_else(|| list.clone(), |own| format!("{list} {own}"));
                (key, (list, own, session.minutes))
            })),
            tags: shares(tags),
            tasks: shares(sessions.iter().map(|session| {
                let thing = session.entry.as_deref().map(series_of).or(session.habit.as_deref());
                (session.what(), (session.name().to_owned(), thing.map(str::to_owned), session.minutes))
            })),
        }
    }
}

type Part = (String, Option<String>, u32);

fn shares(parts: impl Iterator<Item = (String, Part)>) -> Vec<Share> {
    let mut shares: BTreeMap<String, Share> = BTreeMap::new();
    for (key, (title, reference, minutes)) in parts {
        let share = shares.entry(key).or_insert(Share { title: String::new(), reference, minutes: 0 });
        share.title = title;
        share.minutes += minutes;
    }
    let mut shares: Vec<Share> = shares.into_values().collect();
    shares.sort_by(|one, other| (other.minutes, &one.title).cmp(&(one.minutes, &other.title)));
    shares
}

fn change_of(piece: &Piece, store: &Store) -> Change {
    let mut fields = fields! {
        "day": piece.began.date(),
        "time": piece.began.strftime("%H:%M").to_string(),
        "minutes": piece.minutes,
    };
    if let Some(subject) = &piece.subject {
        let (kind, reference) = subject.kind_and_reference();
        if store.once_known(kind, reference).is_some() {
            fields.insert(kind.to_owned(), reference.into());
        }
    }
    if piece.is_round {
        fields.insert("round".to_owned(), true.into());
    }
    Change::set("focus", &piece.reference, fields)
}

pub fn changes(outcome: &Outcome, store: &Store) -> Vec<Change> {
    let changes = outcome.saved.iter().filter_map(|saved| match saved {
        Saved::Piece(piece) => Some(change_of(piece, store)),
        Saved::WholeRound(reference) => {
            store.record("focus", reference)?;
            Some(Change::set("focus", reference, fields! { "round": true }))
        }
    });
    changes.collect()
}
