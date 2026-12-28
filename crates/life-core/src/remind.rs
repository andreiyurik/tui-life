use crate::capture::clock_time;
use crate::countdown::{Countdown, Countdowns};
use crate::error::{Error, Result};
use crate::habit::{DailyAmount, HabitToday, every_habit};
use crate::location::{locked, replace_file};
use crate::occurrence::occurrence_ref;
use crate::schema::{is_clock_time, minutes_from_text};
use crate::store::Store;
use crate::text::{length_text, short_length};
use crate::today::{Entry, EntryState, EntryType, every_entry, find_entry};
use jiff::civil::{Date, DateTime, Time, time};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, Zoned};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::collections::BTreeMap;
use std::fmt;
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::Duration;

pub const MORNING: Time = time(9, 0, 0, 0);
const MOST_DAYS: u32 = 366;
const MINUTES_LATE: i64 = 24 * 60;
const MINUTES_OF_AN_EVENT: u32 = 30;
const MOST_NOTICES_AT_ONCE: usize = 3;
const MINUTES_REMEMBERED: i64 = 3 * MINUTES_LATE;
const LONGEST_NAP: Duration = Duration::from_secs(20);
const SECONDS_LEFT_TO_AN_OPEN_WINDOW: i64 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reminder {
    Before { days: u32, minutes: u32 },
    At { days: u32, time: Time },
}

impl Reminder {
    pub const ON_TIME: Self = Self::Before { days: 0, minutes: 0 };

    pub fn parse(text: &str) -> Option<Self> {
        Self::parse_with(text, &|word| is_clock_time(word).then(|| word.to_owned()))
    }

    pub fn parse_typed(text: &str) -> Option<Self> {
        Self::parse_with(text, &clock_time)
    }

    fn parse_with(text: &str, clock_time: &dyn Fn(&str) -> Option<String>) -> Option<Self> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let (reminder, used) = Self::read(&words, clock_time)?;
        (used == words.len()).then_some(reminder)
    }

    pub(crate) fn read(words: &[&str], clock_time: &dyn Fn(&str) -> Option<String>) -> Option<(Self, usize)> {
        let word = |at: usize| {
            words.get(at).map(|word| word.trim_end_matches(',').to_lowercase()).unwrap_or_default()
        };
        let ends = |at: usize| words.get(at).is_some_and(|word| word.ends_with(','));
        let time_at = |at: usize| clock_time(&word(at))?.parse::<Time>().ok();
        if word(0) == "on" && word(1) == "time" {
            return Some((Self::ON_TIME, 2));
        }
        let skipped = usize::from(word(0) == "at");
        if let Some(time) = time_at(skipped) {
            return Some((Self::At { days: 0, time }, skipped + 1));
        }
        let (days, minutes, used) = read_length(&word(0), &word(1))?;
        if days > 0 && !ends(used - 1) {
            let skipped = usize::from(word(used) == "at");
            if let Some(time) = time_at(used + skipped) {
                return Some((Self::At { days, time }, used + skipped + 1));
            }
        }
        Some((Self::Before { days, minutes }, used + usize::from(word(used) == "before")))
    }

    fn days_before(self) -> u32 {
        match self {
            Self::Before { days, .. } | Self::At { days, .. } => days,
        }
    }

    pub fn moment(self, day: Date, start: Option<Time>, zone: &TimeZone) -> Option<Timestamp> {
        let day = day.checked_sub(i64::from(self.days_before()).days()).ok()?;
        let (time, minutes) = match self {
            Self::Before { minutes, .. } => (start.unwrap_or(MORNING), minutes),
            Self::At { time, .. } => (time, 0),
        };
        let start = day.to_datetime(time).to_zoned(zone.clone()).ok()?.timestamp();
        start.checked_sub(i64::from(minutes).minutes()).ok()
    }

    pub fn told(self) -> String {
        let before =
            |days: u32| if days == 1 { "1 day before".to_owned() } else { format!("{days} days before") };
        match self {
            Self::Before { days: 0, minutes: 0 } => "on time".to_owned(),
            Self::Before { days: 0, minutes } => format!("{} before", length_text(minutes)),
            Self::Before { days, .. } => before(days),
            Self::At { days: 0, time } => format!("at {}", time.strftime("%H:%M")),
            Self::At { days, time } => format!("{} at {}", before(days), time.strftime("%H:%M")),
        }
    }
}

fn read_length(word: &str, next: &str) -> Option<(u32, u32, usize)> {
    let split = word.find(|character: char| !character.is_ascii_digit()).unwrap_or(word.len());
    let (count, unit) = word.split_at(split);
    let (unit, used) = if unit.is_empty() { (next, 2) } else { (unit, 1) };
    let days = match unit {
        "d" | "day" | "days" => 1,
        "w" | "week" | "weeks" => 7,
        _ => {
            let typed = if used == 1 { word.to_owned() } else { format!("{count}{unit}") };
            return minutes_from_text(&typed).map(|minutes| (0, minutes, used));
        }
    };
    let days = count.parse::<u32>().ok()?.checked_mul(days)?;
    (1..=MOST_DAYS).contains(&days).then_some((days, 0, used))
}

pub fn reminders_told(reminders: &[Reminder]) -> String {
    let told: Vec<String> = reminders.iter().map(|reminder| reminder.told()).collect();
    match told.as_slice() {
        [first @ .., last] if !first.is_empty() => format!("{} and {last}", first.join(", ")),
        told => told.concat(),
    }
}

impl fmt::Display for Reminder {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Before { days: 0, minutes: 0 } => formatter.write_str("on time"),
            Self::Before { days: 0, minutes } => formatter.write_str(&short_length(*minutes)),
            Self::Before { days, .. } => write!(formatter, "{days}d"),
            Self::At { days: 0, time } => write!(formatter, "{}", time.strftime("%H:%M")),
            Self::At { days, time } => write!(formatter, "{days}d {}", time.strftime("%H:%M")),
        }
    }
}

impl Serialize for Reminder {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Reminder {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| serde::de::Error::custom(format!("\"{text}\" is not a reminder")))
    }
}

pub fn moment_from_text(text: &str) -> Option<DateTime> {
    let text = text.trim();
    let is_whole = text.len() == 16 && matches!(text.as_bytes()[10], b'T' | b't' | b' ');
    is_whole.then(|| text.parse().ok()).flatten()
}

pub fn moment_text(moment: DateTime) -> String {
    moment.strftime("%Y-%m-%dT%H:%M").to_string()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Snooze {
    Minutes(u32),
    Tomorrow,
}

impl Snooze {
    pub const ALL: [Self; 4] = [Self::Minutes(5), Self::Minutes(15), Self::Minutes(60), Self::Tomorrow];

    pub fn name(self) -> String {
        match self {
            Self::Minutes(60) => "1 hour".to_owned(),
            Self::Minutes(minutes) => length_text(minutes),
            Self::Tomorrow => "tomorrow".to_owned(),
        }
    }

    pub fn until(self, now: &Zoned) -> DateTime {
        match self {
            Self::Minutes(minutes) => now.saturating_add(i64::from(minutes).minutes()).datetime(),
            Self::Tomorrow => now.date().saturating_add(1.day()).to_datetime(MORNING),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum About {
    Entry(Box<Entry>),
    Habit(Box<HabitToday>),
    Countdown(Box<Countdown>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub about: About,
    pub day: Date,
    pub moment: Timestamp,
}

impl Alert {
    pub fn kind(&self) -> &'static str {
        match self.about {
            About::Entry(_) => "entry",
            About::Habit(_) => "habit",
            About::Countdown(_) => "countdown",
        }
    }

    pub fn reference(&self) -> &str {
        match &self.about {
            About::Entry(entry) => &entry.reference,
            About::Habit(habit) => &habit.reference,
            About::Countdown(countdown) => &countdown.reference,
        }
    }

    pub fn title(&self) -> String {
        match &self.about {
            About::Entry(entry) => entry.text.clone(),
            About::Habit(habit) => habit.title.clone(),
            About::Countdown(countdown) => countdown.label_on(self.day),
        }
    }

    fn key(&self) -> String {
        match &self.about {
            About::Entry(entry) if entry.repeat.is_some() => {
                format!("{} {}", occurrence_ref(&entry.reference, self.day), self.moment)
            }
            _ => format!("{} {}", self.reference(), self.moment),
        }
    }

    pub fn still_stands(&self, store: &Store, now: &Zoned) -> bool {
        match &self.about {
            About::Entry(told) => {
                let entry = find_entry(store, &told.reference, now.date());
                entry.filter(|entry| entry.state == EntryState::Open).is_some_and(|entry| {
                    let is_planned = entry.day == Some(self.day);
                    let is_ahead = entry.is_repeating() && entry.day.is_some_and(|day| day < self.day);
                    (is_planned || is_ahead) && entry.snooze == told.snooze
                })
            }
            About::Habit(told) => every_habit(store, now.date()).iter().any(|habit| {
                habit.reference == told.reference
                    && habit.waits_for_today()
                    && self.day == now.date()
                    && habit.snooze == told.snooze
            }),
            About::Countdown(told) => {
                let countdowns = Countdowns::of(store, now.date());
                countdowns.get(&told.reference).is_some_and(|countdown| {
                    countdown.is_active()
                        && countdown.next.is_some_and(|next| next <= self.day)
                        && countdown.snooze == told.snooze
                })
            }
        }
    }

    pub fn what_finishes_it(&self) -> Option<String> {
        match &self.about {
            About::Entry(entry) => {
                (entry.is_open_task() && entry.day == Some(self.day)).then(|| "done".to_owned())
            }
            About::Habit(habit) => Some(match &habit.daily {
                Some(daily) if !daily.is_done_at_once() => format!("+{}", daily.told_part(daily.portion)),
                _ => "done".to_owned(),
            }),
            About::Countdown(_) => None,
        }
    }

    pub fn when(&self, now: &Zoned) -> String {
        match &self.about {
            About::Entry(entry) => when_planned(entry, self.day, now),
            About::Habit(habit) => {
                let progress = habit.progress_on(self.day).filter(|_| habit.on(self.day).amount > 0.0);
                let asked = progress.or_else(|| habit.daily.as_ref().map(DailyAmount::told));
                let told = [Some("Today".to_owned()), asked, habit.cue.clone()];
                told.into_iter().flatten().collect::<Vec<_>>().join(", ")
            }
            About::Countdown(countdown) => {
                format!("{}, {}", crate::money::capitalized(&countdown.when()), countdown.about())
            }
        }
    }
}

fn when_planned(entry: &Entry, planned: Date, now: &Zoned) -> String {
    let today = now.date();
    let day = match planned {
        day if day == today => "today".to_owned(),
        day if day.yesterday().is_ok_and(|before| before == today) => "tomorrow".to_owned(),
        day if day.tomorrow().is_ok_and(|after| after == today) => "yesterday".to_owned(),
        day => day.strftime("%A, %-d %B").to_string(),
    };
    let start = entry.starts_at();
    let Some(start) = start.and_then(|time| planned.to_datetime(time).to_zoned(now.time_zone().clone()).ok())
    else {
        return crate::money::capitalized(&day);
    };
    let clock = start.strftime("%H:%M");
    let ahead = start.timestamp().as_second().div_euclid(60) - now.timestamp().as_second().div_euclid(60);
    let length = |minutes: i64| length_text(u32::try_from(minutes).unwrap_or_default());
    match ahead {
        0 => format!("{clock}, now"),
        1..MINUTES_LATE if planned == today => format!("{clock}, in {}", length(ahead)),
        ..0 if planned == today => format!("{clock}, {} ago", length(-ahead)),
        _ => format!("{} at {clock}", crate::money::capitalized(&day)),
    }
}

pub fn alerts(store: &Store, now: &Zoned) -> Vec<Alert> {
    let of_entries =
        every_entry(store, now.date()).into_iter().filter_map(|entry| alert_of(entry, store, now));
    let of_the_rest = alerts_of_habits(store, now).into_iter().chain(alerts_of_countdowns(store, now));
    let mut alerts: Vec<Alert> = of_entries.chain(of_the_rest).collect();
    alerts.sort_by_key(|alert| alert.moment);
    alerts
}

struct News {
    now: Timestamp,
    changed: i64,
}

impl News {
    fn about(kind: &str, reference: &str, store: &Store, now: &Zoned) -> Option<Self> {
        let changed = store.record(kind, reference)?.changed.millis;
        Some(Self { now: now.timestamp(), changed })
    }

    fn includes(&self, moment: Timestamp) -> bool {
        let late = self.now.as_second() - moment.as_second();
        (0..=MINUTES_LATE * 60).contains(&late) && moment.as_millisecond() > self.changed
    }
}

fn asks_to_be_reminded(store: &Store, kind: &str) -> bool {
    let asks = |name: &str| store.records(kind).any(|record| record.fields.contains_key(name));
    asks("remind") || asks("snooze")
}

fn alerts_of_countdowns(store: &Store, now: &Zoned) -> Vec<Alert> {
    if !asks_to_be_reminded(store, "countdown") {
        return Vec::new();
    }
    let countdowns = Countdowns::of(store, now.date()).active.into_iter();
    countdowns.filter_map(|countdown| alert_of_countdown(countdown, store, now)).collect()
}

fn alert_of_countdown(countdown: Countdown, store: &Store, now: &Zoned) -> Option<Alert> {
    let zone = now.time_zone();
    let news = News::about("countdown", &countdown.reference, store, now)?;
    let (from, to) = (now.date(), now.date().saturating_add(1.year()));
    let days = countdown.dates_between(from, to);
    let planned = days.iter().flat_map(|day| {
        let moments = countdown.remind.iter().filter_map(|reminder| reminder.moment(*day, None, zone));
        moments.map(|moment| (moment, *day)).collect::<Vec<_>>()
    });
    let snoozed = countdown.snooze.and_then(|moment| moment.to_zoned(zone.clone()).ok());
    let snoozed = snoozed.map(|moment| (moment.timestamp(), countdown.next.unwrap_or(moment.date())));
    let (moment, day) = planned.chain(snoozed).filter(|(moment, _)| news.includes(*moment)).max()?;
    Some(Alert { about: About::Countdown(Box::new(countdown)), day, moment })
}

fn alerts_of_habits(store: &Store, now: &Zoned) -> Vec<Alert> {
    if !asks_to_be_reminded(store, "habit") {
        return Vec::new();
    }
    let habits = every_habit(store, now.date()).into_iter();
    habits.filter(HabitToday::waits_for_today).filter_map(|habit| alert_of_habit(habit, store, now)).collect()
}

fn alert_of_habit(habit: HabitToday, store: &Store, now: &Zoned) -> Option<Alert> {
    let (day, zone) = (now.date(), now.time_zone());
    let news = News::about("habit", &habit.reference, store, now)?;
    let at = |time: &String| Some(day.to_datetime(time.parse().ok()?));
    let snoozed = habit.snooze.filter(|moment| moment.date() == day);
    let moments = habit.remind.iter().filter_map(at).chain(snoozed);
    let moment = moments
        .filter_map(|moment| Some(moment.to_zoned(zone.clone()).ok()?.timestamp()))
        .filter(|moment| news.includes(*moment))
        .max()?;
    Some(Alert { about: About::Habit(Box::new(habit)), day, moment })
}

fn alert_of(entry: Entry, store: &Store, now: &Zoned) -> Option<Alert> {
    let current = entry.day?;
    let is_quiet = entry.remind.is_empty() && entry.snooze.is_none();
    if is_quiet || entry.state != EntryState::Open || entry.entry_type == EntryType::Note {
        return None;
    }
    let zone = now.time_zone();
    let start = entry.starts_at();
    let furthest = entry.remind.iter().map(|reminder| reminder.days_before()).max().unwrap_or_default();
    let (from, to) =
        (now.date().saturating_sub(1.day()), now.date().saturating_add((i64::from(furthest) + 1).days()));
    let days = std::iter::once(current).chain(entry.dates_between(from, to));
    let planned = days.flat_map(|day| {
        let moments = entry.remind.iter().filter_map(move |reminder| reminder.moment(day, start, zone));
        moments
            .filter(|_| still_matters(&entry, day, now))
            .map(move |moment| (moment, day))
            .collect::<Vec<_>>()
    });
    let snoozed = entry.snooze.and_then(|moment| moment.to_zoned(zone.clone()).ok());
    let snoozed = snoozed.map(|moment| (moment.timestamp(), current));
    let news = News::about("entry", &entry.reference, store, now)?;
    let (moment, day) = planned.chain(snoozed).filter(|(moment, _)| news.includes(*moment)).max()?;
    Some(Alert { about: About::Entry(Box::new(entry)), day, moment })
}

fn still_matters(entry: &Entry, day: Date, now: &Zoned) -> bool {
    if entry.entry_type != EntryType::Event {
        return true;
    }
    let last = entry.last_day.unwrap_or(day);
    match entry.starts_at().filter(|_| last <= day) {
        None => last >= now.date(),
        Some(start) => {
            let minutes = i64::from(entry.minutes.unwrap_or(MINUTES_OF_AN_EVENT));
            let start = day.to_datetime(start).to_zoned(now.time_zone().clone());
            start.is_ok_and(|start| start.saturating_add(minutes.minutes()) > *now)
        }
    }
}

#[derive(Clone, Debug)]
pub struct Told {
    folder: PathBuf,
}

impl Told {
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    fn path(&self) -> PathBuf {
        self.folder.join("reminders.json")
    }

    fn with_known<T>(&self, change: impl FnOnce(&mut BTreeMap<String, Timestamp>) -> T) -> Result<T> {
        fs::create_dir_all(&self.folder).map_err(Error::io(&self.folder))?;
        let _lock = locked(&self.folder.join(".reminders.lock"))?;
        let path = self.path();
        let before: BTreeMap<String, Timestamp> = match fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text).unwrap_or_default(),
            Err(error) if error.kind() == ErrorKind::NotFound => BTreeMap::new(),
            Err(error) => return Err(Error::io(&path)(error)),
        };
        let mut known = before.clone();
        let result = change(&mut known);
        if known != before {
            let text = serde_json::to_string_pretty(&known).map_err(Error::Encode)?;
            replace_file(&self.folder, "reminders.json", &text)?;
        }
        Ok(result)
    }

    pub fn claim(&self, alerts: Vec<Alert>, now: &Zoned) -> Result<Vec<Alert>> {
        if alerts.is_empty() {
            return Ok(alerts);
        }
        self.with_known(|known| {
            let oldest = now.timestamp().as_second() - MINUTES_REMEMBERED * 60;
            known.retain(|_, moment| moment.as_second() >= oldest);
            let is_new = |alert: &Alert| known.insert(alert.key(), alert.moment).is_none();
            alerts.into_iter().filter(is_new).collect()
        })
    }

    pub fn give_back(&self, alert: &Alert) -> Result<()> {
        self.with_known(|known| known.remove(&alert.key())).map(|_| ())
    }
}

pub fn notify_desktop(title: &str, text: &str) -> std::result::Result<(), String> {
    let mut notification = Command::new("notify-send");
    notification.args(["--app-name=Life", "--", title, text]).stdin(Stdio::null()).stdout(Stdio::null());
    match notification.stderr(Stdio::null()).status() {
        Ok(status) if status.success() => Ok(()),
        Ok(status) => Err(format!("notify-send ended with {status}")),
        Err(error) => Err(format!("could not start notify-send: {error}")),
    }
}

pub struct Notice {
    pub title: String,
    pub text: String,
    pub about: Vec<Alert>,
}

pub fn notices(alerts: Vec<Alert>, now: &Zoned) -> Vec<Notice> {
    if alerts.len() > MOST_NOTICES_AT_ONCE {
        let lines = alerts.iter().map(|alert| format!("{}: {}", alert.title(), alert.when(now)));
        let text = lines.collect::<Vec<_>>().join("\n");
        return vec![Notice { title: format!("{} reminders", alerts.len()), text, about: alerts }];
    }
    let notice = |alert: Alert| Notice { title: alert.title(), text: alert.when(now), about: vec![alert] };
    alerts.into_iter().map(notice).collect()
}

pub fn tell_new(
    store: &Store,
    told: &Told,
    now: &Zoned,
    mut tell: impl FnMut(&str, &str) -> std::result::Result<(), String>,
) -> std::result::Result<(), String> {
    let news = told.claim(alerts(store, now), now).map_err(|error| error.to_string())?;
    let mut problem = Ok(());
    for notice in notices(news, now) {
        if let Err(error) = tell(&notice.title, &notice.text) {
            for alert in &notice.about {
                told.give_back(alert).map_err(|error| error.to_string())?;
            }
            problem = Err(error);
        }
    }
    problem
}

pub fn background_moment(now: &Zoned) -> Zoned {
    now.saturating_sub(SECONDS_LEFT_TO_AN_OPEN_WINDOW.seconds())
}

pub fn nap(now: &Zoned) -> Duration {
    let passed = (i64::from(now.second()) - SECONDS_LEFT_TO_AN_OPEN_WINDOW).rem_euclid(60);
    LONGEST_NAP.min(Duration::from_secs(60 - passed.unsigned_abs()))
}
