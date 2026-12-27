use jiff::civil::{Date, Weekday};
use jiff::{Span, ToSpan};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;

const MOST_EVERY: u32 = 1000;
const MOST_TIMES: u32 = 10_000;
const NUMBER_WORDS: &[&str] = &["one", "two", "three", "four", "five", "six"];
const WEEKDAYS: [(Weekday, &str, &[&str]); 7] = [
    (Weekday::Monday, "mon", &["monday", "mondays"]),
    (Weekday::Tuesday, "tue", &["tues", "tuesday", "tuesdays"]),
    (Weekday::Wednesday, "wed", &["weds", "wednesday", "wednesdays"]),
    (Weekday::Thursday, "thu", &["thur", "thurs", "thursday", "thursdays"]),
    (Weekday::Friday, "fri", &["friday", "fridays"]),
    (Weekday::Saturday, "sat", &["saturday", "saturdays"]),
    (Weekday::Sunday, "sun", &["sunday", "sundays"]),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repeat {
    every: u32,
    rhythm: Rhythm,
    is_after_finishing: bool,
    end: End,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Rhythm {
    Day,
    Workday,
    Week(Vec<Weekday>),
    Month(DayOfMonth),
    Year(Option<(i8, i8)>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DayOfMonth {
    Same,
    Numbered(i8),
    Last,
    Nth(i8, Weekday),
    LastWeekday(Weekday),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum End {
    Never,
    On(Date),
    After(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Unit {
    Day,
    Week,
    Month,
    Year,
}

impl Unit {
    fn named(word: &str) -> Option<Self> {
        Some(match word {
            "day" | "days" => Self::Day,
            "week" | "weeks" => Self::Week,
            "month" | "months" => Self::Month,
            "year" | "years" => Self::Year,
            _ => return None,
        })
    }

    fn span(self, count: u32) -> Option<Span> {
        let count = i64::from(count);
        match self {
            Self::Day => Span::new().try_days(count),
            Self::Week => Span::new().try_weeks(count),
            Self::Month => Span::new().try_months(count),
            Self::Year => Span::new().try_years(count),
        }
        .ok()
    }

    fn rhythm(self) -> Rhythm {
        match self {
            Self::Day => Rhythm::Day,
            Self::Week => Rhythm::Week(Vec::new()),
            Self::Month => Rhythm::Month(DayOfMonth::Same),
            Self::Year => Rhythm::Year(None),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Phrase {
    repeat: Repeat,
    lasting: Option<(u32, Unit)>,
    pub(crate) words: usize,
}

impl Phrase {
    pub(crate) fn starting(self, planned: Date) -> (Date, Repeat) {
        let first = self.repeat.first_on_or_after(planned);
        let mut repeat = self.repeat.anchored(first);
        if let Some((count, unit)) = self.lasting
            && let Some(end) =
                unit.span(count).and_then(|span| first.checked_add(span).ok()?.yesterday().ok())
        {
            repeat.end = End::On(end);
        }
        (first, repeat)
    }
}

struct Words<'a> {
    words: &'a [&'a str],
    at: usize,
}

impl Words<'_> {
    fn peek(&self, ahead: usize) -> String {
        let word = self.words.get(self.at + ahead).copied().unwrap_or_default();
        word.trim_end_matches(',').to_lowercase()
    }

    fn take(&mut self, wanted: &[&str]) -> bool {
        let is_next = wanted.contains(&self.peek(0).as_str());
        self.at += usize::from(is_next);
        is_next
    }

    fn take_all(&mut self, phrase: &[&str]) -> bool {
        let is_next = phrase.iter().enumerate().all(|(ahead, word)| self.peek(ahead) == *word);
        self.at += if is_next { phrase.len() } else { 0 };
        is_next
    }

    fn weekdays(&mut self) -> Vec<Weekday> {
        let mut found: Vec<Weekday> = Vec::new();
        loop {
            let skipped = usize::from(!found.is_empty() && matches!(self.peek(0).as_str(), "and" | "&"));
            let Some(mut named) = weekdays_in(&self.peek(skipped)) else { break };
            self.at += skipped + 1;
            found.append(&mut named);
        }
        found.sort_by_key(|day| day.to_monday_zero_offset());
        found.dedup();
        found
    }

    fn day_of_month(&mut self) -> Option<DayOfMonth> {
        self.take(&["the"]);
        let word = self.peek(0);
        if word == "last" {
            self.at += 1;
            if self.take(&["day"]) {
                return Some(DayOfMonth::Last);
            }
            return self.one_weekday().map(DayOfMonth::LastWeekday);
        }
        let number = ordinal(&word).or_else(|| word.parse().ok().filter(|number| *number > 0))?;
        self.at += 1;
        let before = self.at;
        if let Some(weekday) = self.one_weekday() {
            return (number <= 4 && ordinal(&word).is_some())
                .then_some(DayOfMonth::Nth(number as i8, weekday));
        }
        self.at = before;
        self.take(&["day"]);
        (number <= 31).then_some(DayOfMonth::Numbered(number as i8))
    }

    fn one_weekday(&mut self) -> Option<Weekday> {
        let day = weekday_named(&self.peek(0))?;
        self.at += 1;
        Some(day)
    }

    fn skip_of_the_month(&mut self) {
        let _ = [["of", "the", "month"], ["of", "every", "month"], ["of", "each", "month"]]
            .iter()
            .any(|phrase| self.take_all(phrase))
            || self.take_all(&["of", "month"]);
    }
}

pub(crate) fn weekday_named(word: &str) -> Option<Weekday> {
    let named = |(_, short, names): &&(Weekday, &str, &[&str])| *short == word || names.contains(&word);
    WEEKDAYS.iter().find(named).map(|(day, _, _)| *day)
}

fn weekdays_in(word: &str) -> Option<Vec<Weekday>> {
    word.split(',').map(weekday_named).collect()
}

fn short(day: Weekday) -> &'static str {
    WEEKDAYS[day.to_monday_zero_offset() as usize].1
}

fn long(day: Weekday) -> String {
    let name = WEEKDAYS[day.to_monday_zero_offset() as usize].2;
    let name = name.iter().find(|name| name.ends_with("day")).copied().unwrap_or_default();
    crate::money::capitalized(name)
}

fn ordinal(word: &str) -> Option<u32> {
    match word {
        "first" => Some(1),
        "second" | "other" => Some(2),
        "third" => Some(3),
        "fourth" => Some(4),
        _ => {
            let digits = word.trim_end_matches(char::is_alphabetic);
            let number: u32 = digits.parse().ok().filter(|number| *number > 0)?;
            (word == with_ending(number)).then_some(number)
        }
    }
}

fn with_ending(number: u32) -> String {
    let ending = match (number % 10, number % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{number}{ending}")
}

fn count_in(word: &str) -> Option<u32> {
    let named = NUMBER_WORDS.iter().position(|name| *name == word).map(|index| index as u32 + 1);
    named.or_else(|| word.parse().ok()).filter(|count| *count > 0)
}

fn month_and_day(word: &str) -> Option<(i8, i8)> {
    let (month, day) = word.split_once('-')?;
    let (month, day) = (month.parse().ok()?, day.parse().ok()?);
    Date::new(2028, month, day).is_ok().then_some((month, day))
}

fn joined(parts: &[String], last: &str) -> String {
    match parts {
        [] => String::new(),
        [one] => one.clone(),
        [first @ .., end] => format!("{}{last}{end}", first.join(", ")),
    }
}

impl Repeat {
    pub fn parse(text: &str) -> Option<Self> {
        Self::parse_with(text, &|word| word.parse().ok().filter(|_| word.len() == 10))
    }

    pub fn parse_on(text: &str, today: Date) -> Option<Self> {
        Self::parse_with(text, &|word| crate::capture::day_from_text(word, today))
    }

    fn parse_with(text: &str, day_named: &dyn Fn(&str) -> Option<Date>) -> Option<Self> {
        let words: Vec<&str> = text.split_whitespace().collect();
        let phrase = Self::read(&words, day_named)?;
        (phrase.words == words.len() && phrase.lasting.is_none()).then_some(phrase.repeat)
    }

    pub(crate) fn read(words: &[&str], day_named: &dyn Fn(&str) -> Option<Date>) -> Option<Phrase> {
        let mut words = Words { words, at: 0 };
        if !words.take(&["every", "each"]) {
            return None;
        }
        let (every, rhythm) = read_rhythm(&mut words)?;
        let mut repeat = Self { every, rhythm, is_after_finishing: false, end: End::Never };
        let mut lasting = None;
        loop {
            if repeat.can_follow_finishing() && !repeat.is_after_finishing && take_finishing(&mut words) {
                repeat.is_after_finishing = true;
                continue;
            }
            if repeat.end != End::Never || lasting.is_some() {
                break;
            }
            if matches!(words.peek(0).as_str(), "until" | "till") {
                let Some(day) = day_named(&words.peek(1)) else { break };
                repeat.end = End::On(day);
                words.at += 2;
                continue;
            }
            let skipped = usize::from(words.peek(0) == "for");
            let Some(count) = count_in(&words.peek(skipped)).filter(|count| *count <= MOST_TIMES) else {
                break;
            };
            let named = words.peek(skipped + 1);
            if matches!(named.as_str(), "times" | "time") {
                repeat.end = End::After(count);
            } else if let Some(unit) = Unit::named(&named).filter(|_| skipped == 1) {
                lasting = Some((count, unit));
            } else {
                break;
            }
            words.at += skipped + 2;
        }
        Some(Phrase { repeat, lasting, words: words.at })
    }

    pub(crate) fn can_follow_finishing(&self) -> bool {
        match &self.rhythm {
            Rhythm::Day | Rhythm::Month(DayOfMonth::Same) | Rhythm::Year(None) => true,
            Rhythm::Week(days) => days.is_empty(),
            _ => false,
        }
    }

    pub(crate) fn is_endless(&self) -> bool {
        self.end == End::Never
    }

    pub fn is_after_finishing(&self) -> bool {
        self.is_after_finishing
    }

    fn anchored(mut self, day: Date) -> Self {
        match &mut self.rhythm {
            Rhythm::Month(on @ DayOfMonth::Same) if day.day() > 28 && !self.is_after_finishing => {
                *on = DayOfMonth::Numbered(day.day());
            }
            Rhythm::Year(on @ None) if (day.month(), day.day()) == (2, 29) && !self.is_after_finishing => {
                *on = Some((2, 29));
            }
            _ => {}
        }
        self
    }

    pub fn first_on_or_after(&self, day: Date) -> Date {
        if self.can_follow_finishing() {
            return day;
        }
        let closest = Self { every: 1, ..self.clone() };
        day.yesterday().ok().and_then(|before| closest.next(before, before)).unwrap_or(day)
    }

    fn next(&self, day: Date, first: Date) -> Option<Date> {
        let every = i64::from(self.every);
        match &self.rhythm {
            Rhythm::Day => day.checked_add(every.days()).ok(),
            Rhythm::Workday => {
                let ahead = match day.weekday() {
                    Weekday::Friday => 3,
                    Weekday::Saturday => 2,
                    _ => 1,
                };
                day.checked_add(ahead.days()).ok()
            }
            Rhythm::Week(days) if days.is_empty() => day.checked_add(every.weeks()).ok(),
            Rhythm::Week(days) => {
                let at = |day: Weekday| i64::from(day.to_monday_zero_offset());
                let today = at(day.weekday());
                let ahead = match days.iter().find(|day| at(**day) > today) {
                    Some(later) => at(*later) - today,
                    None => every * 7 + at(days[0]) - today,
                };
                day.checked_add(ahead.days()).ok()
            }
            Rhythm::Month(on) => {
                let month = day.first_of_month();
                on.within(month, first)
                    .filter(|found| *found > day)
                    .or_else(|| on.within(month.checked_add(every.months()).ok()?, first))
            }
            Rhythm::Year(on) => {
                let (month, number) = on.unwrap_or((first.month(), first.day()));
                let within = |year: i16| {
                    let month = Date::new(year, month, 1).ok()?;
                    DayOfMonth::Numbered(number).within(month, first)
                };
                within(day.year())
                    .filter(|found| *found > day)
                    .or_else(|| within(day.year().checked_add(i16::try_from(every).ok()?)?))
            }
        }
    }

    fn endless_dates(&self, first: Date) -> impl Iterator<Item = Date> + use<> {
        let rule = self.clone();
        std::iter::successors(Some(first), move |day| rule.next(*day, first))
    }

    pub fn dates(&self, first: Date) -> impl Iterator<Item = Date> + use<> {
        let (last, count) = match self.end {
            End::Never => (Date::MAX, usize::MAX),
            End::On(last) => (last, usize::MAX),
            End::After(times) => (Date::MAX, times as usize),
        };
        self.endless_dates(first).take_while(move |day| *day <= last).take(count)
    }

    pub fn after_times(&self, times: usize) -> Self {
        let end = match self.end {
            End::After(left) => End::After(left.saturating_sub(times as u32).max(1)),
            end => end,
        };
        Self { end, ..self.clone() }
    }

    fn moved_on(&self, occurrence: Date, next: Option<Date>) -> Option<(Date, Self)> {
        let is_over = match self.end {
            End::Never => false,
            End::On(last) => next? > last,
            End::After(left) => left <= 1,
        };
        let next = next?;
        (!is_over).then(|| (next, self.after_times(1).anchored(occurrence)))
    }

    pub fn after_finishing(&self, occurrence: Date, finished: Date, today: Date) -> Option<(Date, Self)> {
        let next = if self.is_after_finishing {
            self.next(finished, finished)
        } else {
            self.endless_dates(occurrence).skip(1).find(|day| *day > today)
        };
        self.moved_on(occurrence, next)
    }

    pub fn after_skipping(&self, occurrence: Date, today: Date) -> Option<(Date, Self)> {
        let next = if self.is_after_finishing {
            self.next(occurrence.max(today), occurrence)
        } else {
            self.endless_dates(occurrence).skip(1).find(|day| *day >= today)
        };
        self.moved_on(occurrence, next)
    }

    pub fn falls_on(&self, first: Date, day: Date) -> bool {
        self.dates(first).find(|date| *date >= day) == Some(day)
    }

    pub fn shifted(&self, from: Date, to: Date) -> Self {
        let rhythm = match &self.rhythm {
            Rhythm::Week(days) if !days.is_empty() => {
                let mut days: Vec<Weekday> =
                    days.iter().map(|day| if *day == from.weekday() { to.weekday() } else { *day }).collect();
                days.sort_by_key(|day| day.to_monday_zero_offset());
                days.dedup();
                Rhythm::Week(days)
            }
            Rhythm::Month(DayOfMonth::Last) if to == to.last_of_month() => Rhythm::Month(DayOfMonth::Last),
            Rhythm::Month(DayOfMonth::Numbered(_) | DayOfMonth::Last) => {
                Rhythm::Month(DayOfMonth::Numbered(to.day()))
            }
            Rhythm::Month(DayOfMonth::Nth(..) | DayOfMonth::LastWeekday(_)) => {
                let is_last = to.day() + 7 > to.days_in_month();
                Rhythm::Month(if is_last {
                    DayOfMonth::LastWeekday(to.weekday())
                } else {
                    DayOfMonth::Nth((to.day() - 1) / 7 + 1, to.weekday())
                })
            }
            Rhythm::Year(Some(_)) => Rhythm::Year(Some((to.month(), to.day()))),
            rhythm => rhythm.clone(),
        };
        Self { rhythm, ..self.clone() }.anchored(to)
    }

    pub fn until(&self, last: Date) -> Self {
        Self { end: End::On(last), ..self.clone() }
    }

    pub fn told(&self) -> String {
        let every = |unit: &str| match self.every {
            1 => format!("every {unit}"),
            count => format!("every {count} {unit}s"),
        };
        let mut told = match &self.rhythm {
            Rhythm::Day => every("day"),
            Rhythm::Workday => "every weekday".to_owned(),
            Rhythm::Week(days) if days.is_empty() => every("week"),
            Rhythm::Week(days) => {
                let names: Vec<String> = days.iter().map(|day| long(*day)).collect();
                let names = joined(&names, " and ");
                if self.every == 1 {
                    format!("every {names}")
                } else {
                    format!("{} on {names}", every("week"))
                }
            }
            Rhythm::Month(on) => match on {
                DayOfMonth::Same => every("month"),
                DayOfMonth::Numbered(day) => {
                    format!("{} on the {}", every("month"), with_ending(u32::from(day.unsigned_abs())))
                }
                DayOfMonth::Last => format!("{} on the last day", every("month")),
                DayOfMonth::Nth(nth, day) => {
                    let nth = with_ending(u32::from(nth.unsigned_abs()));
                    format!("{} on the {nth} {}", every("month"), long(*day))
                }
                DayOfMonth::LastWeekday(day) => format!("{} on the last {}", every("month"), long(*day)),
            },
            Rhythm::Year(None) => every("year"),
            Rhythm::Year(Some((month, day))) => {
                let named = Date::new(2028, *month, *day).map(|day| day.strftime("%-d %B").to_string());
                format!("{} on {}", every("year"), named.unwrap_or_default())
            }
        };
        if self.is_after_finishing {
            told = format!("again {} after you finish it", told.trim_start_matches("every "));
            if self.every == 1 {
                told = told.replacen("again ", "again a ", 1);
            }
        }
        match self.end {
            End::Never => told,
            End::On(day) => format!("{told} until {}", day.strftime("%-d %B %Y")),
            End::After(1) => format!("{told}, the last time"),
            End::After(times) => format!("{told}, {times} times"),
        }
    }
}

fn read_rhythm(words: &mut Words<'_>) -> Option<(u32, Rhythm)> {
    let word = words.peek(0);
    if words.take(&["weekday", "weekdays", "workday", "workdays"]) {
        return Some((1, Rhythm::Workday));
    }
    if words.take(&["weekend", "weekends"]) {
        return Some((1, Rhythm::Week(vec![Weekday::Saturday, Weekday::Sunday])));
    }
    let days = words.weekdays();
    if !days.is_empty() {
        return Some((1, Rhythm::Week(days)));
    }
    if word == "last" {
        let on = words.day_of_month()?;
        words.skip_of_the_month();
        return Some((1, Rhythm::Month(on)));
    }
    let nth = ordinal(&word);
    let every = nth.or_else(|| count_in(&word));
    words.at += usize::from(every.is_some());
    let every = every.unwrap_or(1);
    if every > MOST_EVERY {
        return None;
    }
    if nth.is_some() {
        let at = words.at;
        let days = words.weekdays();
        if let [day] = days[..] {
            let named = words.at;
            words.skip_of_the_month();
            let is_of_month = words.at > named;
            return match every {
                2 if !is_of_month => Some((2, Rhythm::Week(days))),
                1..=4 => Some((1, Rhythm::Month(DayOfMonth::Nth(every as i8, day)))),
                _ => None,
            };
        }
        words.at = at;
    }
    let unit = Unit::named(&words.peek(0))?;
    words.at += 1;
    let at = words.at;
    if words.take(&["on"]) {
        let on = match unit {
            Unit::Day => None,
            Unit::Week => Some(words.weekdays()).filter(|days| !days.is_empty()).map(Rhythm::Week),
            Unit::Month => words.day_of_month().map(Rhythm::Month),
            Unit::Year => month_and_day(&words.peek(0)).map(|on| {
                words.at += 1;
                Rhythm::Year(Some(on))
            }),
        };
        if let Some(on) = on {
            return Some((every, on));
        }
        words.at = at;
    }
    Some((every, unit.rhythm()))
}

fn take_finishing(words: &mut Words<'_>) -> bool {
    const WAYS: &[&[&str]] = &[
        &["after", "finishing"],
        &["after", "finishing", "it"],
        &["after", "done"],
        &["after", "it", "is", "done"],
        &["after", "i", "finish"],
        &["after", "i", "finish", "it"],
        &["after", "completion"],
    ];
    WAYS.iter().rev().any(|way| words.take_all(way))
}

impl DayOfMonth {
    fn within(self, month: Date, first: Date) -> Option<Date> {
        let numbered = |day: i8| Date::new(month.year(), month.month(), day.min(month.days_in_month())).ok();
        match self {
            Self::Same => numbered(first.day()),
            Self::Numbered(day) => numbered(day),
            Self::Last => Some(month.last_of_month()),
            Self::Nth(nth, day) => month.nth_weekday_of_month(nth, day).ok(),
            Self::LastWeekday(day) => month.nth_weekday_of_month(-1, day).ok(),
        }
    }
}

impl fmt::Display for Repeat {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let every = |unit: &str| match self.every {
            1 => format!("every {unit}"),
            count => format!("every {count} {unit}s"),
        };
        let text = match &self.rhythm {
            Rhythm::Day => every("day"),
            Rhythm::Workday => "every weekday".to_owned(),
            Rhythm::Week(days) if days.is_empty() => every("week"),
            Rhythm::Week(days) => {
                let days = days.iter().map(|day| short(*day)).collect::<Vec<_>>().join(", ");
                if self.every == 1 { format!("every {days}") } else { format!("{} on {days}", every("week")) }
            }
            Rhythm::Month(DayOfMonth::Same) => every("month"),
            Rhythm::Month(DayOfMonth::Numbered(day)) => format!("{} on {day}", every("month")),
            Rhythm::Month(DayOfMonth::Last) => format!("{} on last day", every("month")),
            Rhythm::Month(DayOfMonth::Nth(nth, day)) => {
                let nth = with_ending(u32::from(nth.unsigned_abs()));
                format!("{} on {nth} {}", every("month"), short(*day))
            }
            Rhythm::Month(DayOfMonth::LastWeekday(day)) => {
                format!("{} on last {}", every("month"), short(*day))
            }
            Rhythm::Year(None) => every("year"),
            Rhythm::Year(Some((month, day))) => format!("{} on {month:02}-{day:02}", every("year")),
        };
        formatter.write_str(&text)?;
        if self.is_after_finishing {
            formatter.write_str(" after finishing")?;
        }
        match self.end {
            End::Never => Ok(()),
            End::On(day) => write!(formatter, " until {day}"),
            End::After(1) => write!(formatter, " for 1 time"),
            End::After(times) => write!(formatter, " for {times} times"),
        }
    }
}

impl Serialize for Repeat {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Repeat {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| serde::de::Error::custom(format!("\"{text}\" is not a repeat")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const SUNDAY: Date = date(2026, 12, 27);

    fn rule(text: &str) -> Repeat {
        Repeat::parse(text).unwrap_or_else(|| panic!("{text:?} was not understood"))
    }

    fn dates(text: &str, first: Date, count: usize) -> Vec<String> {
        rule(text).dates(first).take(count).map(|day| day.to_string()).collect()
    }

    #[test]
    fn a_rule_is_written_in_one_way_however_it_was_typed() {
        for (typed, written) in [
            ("every day", "every day"),
            ("Every 3 days", "every 3 days"),
            ("every other day", "every 2 days"),
            ("every two weeks", "every 2 weeks"),
            ("every 1 week", "every week"),
            ("every weekday", "every weekday"),
            ("every weekend", "every sat, sun"),
            ("every thu,mon", "every mon, thu"),
            ("every monday and thursday", "every mon, thu"),
            ("every week on mon, thu", "every mon, thu"),
            ("every 2 weeks on fri", "every 2 weeks on fri"),
            ("every second friday", "every 2 weeks on fri"),
            ("every 2nd fri of the month", "every month on 2nd fri"),
            ("every last fri", "every month on last fri"),
            ("every 1st mon", "every month on 1st mon"),
            ("every month on 5", "every month on 5"),
            ("every month on the 5th", "every month on 5"),
            ("every 3 months on last day", "every 3 months on last day"),
            ("every month on the third tue", "every month on 3rd tue"),
            ("every year on 03-08", "every year on 03-08"),
            ("every 3 days after finishing", "every 3 days after finishing"),
            ("every week after done", "every week after finishing"),
            ("every week 10 times", "every week for 10 times"),
            ("every month on 5 for 10 times", "every month on 5 for 10 times"),
            ("every 2 weeks until 2027-06-01", "every 2 weeks until 2027-06-01"),
            ("every 3 days after finishing for 5 times", "every 3 days after finishing for 5 times"),
        ] {
            assert_eq!(rule(typed).to_string(), written, "{typed}");
            assert_eq!(rule(written).to_string(), written);
        }
    }

    #[test]
    fn what_is_not_a_rule_is_refused() {
        for typed in [
            "",
            "every",
            "daily",
            "every page",
            "every 0 days",
            "every 2000 days",
            "every month on 32",
            "every month on fri",
            "every month on 5th fri",
            "every year on 02-30",
            "every mon after finishing",
            "every week until june",
            "every week until 06-01",
            "every week for 0 times",
            "every week for 3 weeks",
            "every day soon",
        ] {
            assert_eq!(Repeat::parse(typed), None, "{typed}");
        }
        assert_eq!(
            Repeat::parse_on("every week until 06-01", SUNDAY).unwrap().to_string(),
            "every week until 2027-06-01"
        );
    }

    #[test]
    fn days_and_weeks_go_over_the_end_of_the_year() {
        assert_eq!(dates("every 3 days", SUNDAY, 3), ["2026-12-27", "2026-12-30", "2027-01-02"]);
        assert_eq!(dates("every week", SUNDAY, 3), ["2026-12-27", "2027-01-03", "2027-01-10"]);
        assert_eq!(dates("every weekday", date(2026, 12, 31), 3), ["2026-12-31", "2027-01-01", "2027-01-04"]);
        assert_eq!(
            dates("every 2 weeks on mon, thu", date(2026, 12, 28), 4),
            ["2026-12-28", "2026-12-31", "2027-01-11", "2027-01-14"]
        );
    }

    #[test]
    fn the_31st_falls_back_to_the_last_day_and_comes_back() {
        let expected = ["2026-12-31", "2027-01-31", "2027-02-28", "2027-03-31", "2027-04-30"];
        for text in ["every month", "every month on 31", "every month on last day"] {
            assert_eq!(dates(text, date(2026, 12, 31), 5), expected, "{text}");
        }
        assert_eq!(
            dates("every month on 30", date(2028, 1, 30), 3),
            ["2028-01-30", "2028-02-29", "2028-03-30"]
        );
        let from_february =
            rule("every month").after_finishing(date(2027, 1, 31), date(2027, 1, 31), date(2027, 1, 31));
        let (february, kept) = from_february.unwrap();
        assert_eq!((february, kept.to_string().as_str()), (date(2027, 2, 28), "every month on 31"));
        assert_eq!(kept.after_finishing(february, february, february).unwrap().0, date(2027, 3, 31));
    }

    #[test]
    fn a_leap_day_comes_back_every_leap_year() {
        let leap_day = date(2028, 2, 29);
        for text in ["every year", "every year on 02-29"] {
            assert_eq!(
                dates(text, leap_day, 5),
                ["2028-02-29", "2029-02-28", "2030-02-28", "2031-02-28", "2032-02-29"],
                "{text}"
            );
        }
        let (next, kept) = rule("every year").after_finishing(leap_day, leap_day, leap_day).unwrap();
        assert_eq!((next, kept.to_string().as_str()), (date(2029, 2, 28), "every year on 02-29"));
    }

    #[test]
    fn a_weekday_of_the_month_is_counted_from_the_start_or_from_the_end() {
        assert_eq!(
            dates("every month on last fri", date(2026, 12, 25), 4),
            ["2026-12-25", "2027-01-29", "2027-02-26", "2027-03-26"]
        );
        assert_eq!(
            dates("every month on 1st mon", date(2026, 12, 7), 3),
            ["2026-12-07", "2027-01-04", "2027-02-01"]
        );
        assert_eq!(dates("every 2 months on 2nd tue", date(2026, 12, 8), 2), ["2026-12-08", "2027-02-09"]);
    }

    #[test]
    fn a_rule_ends_on_a_day_or_after_a_number_of_times() {
        assert_eq!(dates("every week until 2027-01-10", SUNDAY, 9).len(), 3);
        assert_eq!(dates("every week until 2027-01-09", SUNDAY, 9).len(), 2);
        assert_eq!(dates("every day for 3 times", SUNDAY, 9).len(), 3);
        let next = |text: &str| rule(text).after_finishing(SUNDAY, SUNDAY, SUNDAY);
        assert_eq!(next("every day for 3 times").unwrap().1.to_string(), "every day for 2 times");
        assert_eq!(next("every day for 1 time"), None);
        assert_eq!(next("every week until 2027-01-02"), None);
        assert_eq!(next("every week until 2027-01-03").unwrap().0, date(2027, 1, 3));
    }

    #[test]
    fn a_late_finish_goes_to_the_next_date_after_today() {
        let monday = date(2026, 12, 7);
        let next = |text: &str| rule(text).after_finishing(monday, SUNDAY, SUNDAY).unwrap().0;
        assert_eq!(next("every week"), date(2026, 12, 28));
        assert_eq!(next("every 3 days"), date(2026, 12, 28));
        assert_eq!(next("every 5 days"), date(2027, 1, 1));
        assert_eq!(next("every day"), date(2026, 12, 28));
        let early = rule("every week").after_finishing(date(2026, 12, 30), SUNDAY, SUNDAY).unwrap();
        assert_eq!(early.0, date(2027, 1, 6));
    }

    #[test]
    fn counting_from_the_finish_starts_on_the_day_it_was_done() {
        let monday = date(2026, 12, 7);
        let next =
            |text: &str, finished: Date| rule(text).after_finishing(monday, finished, SUNDAY).unwrap().0;
        assert_eq!(next("every 3 days after finishing", SUNDAY), date(2026, 12, 30));
        assert_eq!(next("every 3 days after finishing", date(2026, 12, 26)), date(2026, 12, 29));
        assert_eq!(next("every month after finishing", SUNDAY), date(2027, 1, 27));
        let skipped = rule("every 3 days after finishing").after_skipping(monday, SUNDAY).unwrap();
        assert_eq!(skipped.0, date(2026, 12, 30));
    }

    #[test]
    fn skipping_a_missed_one_may_land_on_today() {
        let skip = |text: &str, day: Date| rule(text).after_skipping(day, SUNDAY).unwrap().0;
        assert_eq!(skip("every day", date(2026, 12, 25)), SUNDAY);
        assert_eq!(skip("every day", SUNDAY), date(2026, 12, 28));
        assert_eq!(skip("every week", date(2027, 1, 1)), date(2027, 1, 8));
    }

    #[test]
    fn a_new_rule_starts_on_the_first_day_that_fits() {
        let first = |text: &str| rule(text).first_on_or_after(SUNDAY);
        assert_eq!(first("every day"), SUNDAY);
        assert_eq!(first("every 2 weeks"), SUNDAY);
        assert_eq!(first("every sun"), SUNDAY);
        assert_eq!(first("every mon, thu"), date(2026, 12, 28));
        assert_eq!(first("every 2 weeks on mon"), date(2026, 12, 28));
        assert_eq!(first("every weekday"), date(2026, 12, 28));
        assert_eq!(first("every month on 5"), date(2027, 1, 5));
        assert_eq!(first("every month on 27"), SUNDAY);
        assert_eq!(first("every last fri"), date(2027, 1, 29));
        assert_eq!(first("every 3 months on last day"), date(2026, 12, 31));
        assert_eq!(first("every year on 03-08"), date(2027, 3, 8));
    }

    #[test]
    fn a_whole_series_moves_with_its_day() {
        let shifted = |text: &str, from: Date, to: Date| rule(text).shifted(from, to).to_string();
        let (monday, wednesday) = (date(2026, 12, 28), date(2026, 12, 30));
        assert_eq!(shifted("every mon, thu", monday, wednesday), "every wed, thu");
        assert_eq!(shifted("every month on 28", monday, wednesday), "every month on 30");
        assert_eq!(shifted("every month on 28", monday, date(2026, 12, 31)), "every month on 31");
        assert_eq!(shifted("every month on last day", monday, date(2027, 1, 31)), "every month on last day");
        assert_eq!(shifted("every month on last mon", monday, wednesday), "every month on last wed");
        assert_eq!(shifted("every month on last mon", monday, date(2027, 1, 13)), "every month on 2nd wed");
        assert_eq!(shifted("every week", monday, wednesday), "every week");
        assert_eq!(shifted("every year on 12-28", monday, wednesday), "every year on 12-30");
    }

    #[test]
    fn the_plain_words_say_what_will_happen() {
        for (text, told) in [
            ("every 3 days", "every 3 days"),
            ("every mon, wed, thu", "every Monday, Wednesday and Thursday"),
            ("every 2 weeks on fri", "every 2 weeks on Friday"),
            ("every month on 5", "every month on the 5th"),
            ("every 3 months on 2nd tue", "every 3 months on the 2nd Tuesday"),
            ("every month on last day", "every month on the last day"),
            ("every year on 03-08", "every year on 8 March"),
            ("every 3 days after finishing", "again 3 days after you finish it"),
            ("every week after finishing", "again a week after you finish it"),
            ("every week for 10 times", "every week, 10 times"),
            ("every week until 2027-06-01", "every week until 1 June 2027"),
        ] {
            assert_eq!(rule(text).told(), told);
        }
    }

    #[test]
    fn a_length_of_time_becomes_the_last_day() {
        let started = |text: &str| {
            let words: Vec<&str> = text.split(' ').collect();
            let phrase = Repeat::read(&words, &|_| None).unwrap();
            assert_eq!(phrase.words, words.len());
            let (first, repeat) = phrase.starting(SUNDAY);
            (first.to_string(), repeat.to_string())
        };
        assert_eq!(started("every day for 10 days").1, "every day until 2027-01-05");
        assert_eq!(
            started("every mon for 2 weeks"),
            ("2026-12-28".into(), "every mon until 2027-01-10".into())
        );
        assert_eq!(started("every month").1, "every month");
        assert_eq!(rule("every 3 days for 4 times").dates(SUNDAY).last(), Some(date(2027, 1, 5)));
    }
}
