use crate::calendar::month_named;
use crate::capture::day_from_text;
use crate::day_words;
use crate::text::one_line;
use jiff::ToSpan;
use jiff::civil::Date;

pub(super) const BEFORE_A_DAY: [&str; 5] = ["by", "до", "к", "ко", "until"];
pub(super) const MOST_WORDS_OF_A_DAY: usize = 5;
pub const DAY_WANTED: &str = "Like 2029, summer 2029, Sep 2028, in 3 years or 14 May 2028";
const FURTHEST_YEARS: i16 = 80;
const EMPTY_WORDS: [&str; 7] = ["the", "of", "in", "a", "an", "через", "в"];
const AFTER_A_YEAR: [&str; 4] = ["год", "года", "году", "г."];
const ENDS: [&str; 7] = ["end", "late", "конец", "конца", "концу", "конце", "ending"];
const BEGINNINGS: [&str; 7] = ["start", "beginning", "early", "начало", "начала", "началу", "начале"];
const MIDDLES: [&str; 6] = ["middle", "mid", "середина", "середины", "середине", "середину"];
const SEASONS: [(i8, &[&str]); 4] = [
    (5, &["spring", "весна", "весной", "весне", "весны", "весну"]),
    (8, &["summer", "лето", "летом", "лету", "лета"]),
    (11, &["autumn", "fall", "осень", "осенью", "осени"]),
    (2, &["winter", "зима", "зимой", "зиме", "зимы", "зиму"]),
];

#[derive(Clone, Copy)]
enum Length {
    Weeks,
    Months,
    Years,
}

fn length_named(word: &str) -> Option<Length> {
    match word {
        "week" | "weeks" | "неделя" | "неделю" | "недели" | "недель" => {
            Some(Length::Weeks)
        }
        "month" | "months" | "месяц" | "месяца" | "месяцев" => Some(Length::Months),
        "year" | "years" | "год" | "года" | "лет" => Some(Length::Years),
        _ => None,
    }
}

fn last_of(year: i16, month: i8) -> Option<Date> {
    Date::new(year, month, 1).ok().map(Date::last_of_month)
}

fn year_in(word: &str) -> Option<i16> {
    let is_year = word.len() == 4 && word.bytes().all(|byte| byte.is_ascii_digit());
    word.parse().ok().filter(|_| is_year)
}

fn month_in_digits(word: &str) -> Option<i8> {
    let is_month = word.len() <= 2 && word.bytes().all(|byte| byte.is_ascii_digit());
    word.parse().ok().filter(|month| is_month && (1..=12).contains(month))
}

fn month_in_words(word: &str) -> Option<i8> {
    const RUSSIAN: [&str; 12] =
        ["янв", "фев", "мар", "апр", "ма", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"];
    let word = word.trim_end_matches(['.', ',']);
    let is_word = word.chars().count() >= 3 && word.chars().all(char::is_alphabetic);
    let russian = || RUSSIAN.iter().position(|month| word.starts_with(month));
    let named = month_named(word).or_else(|| day_words::month(word));
    named.or_else(|| i8::try_from(russian()? + 1).ok()).filter(|_| is_word)
}

fn season(word: &str) -> Option<i8> {
    SEASONS.iter().find(|(_, names)| names.contains(&word)).map(|(month, _)| *month)
}

fn end_of_season(month: i8, year: i16) -> Option<Date> {
    last_of(if month == 2 { year + 1 } else { year }, month)
}

fn quarter(word: &str) -> Option<i8> {
    let number = word.strip_prefix('q')?.parse::<i8>().ok()?;
    (1..=4).contains(&number).then_some(number * 3)
}

fn year_and_month(word: &str) -> Option<Date> {
    let (one, other) = word.split_once(['-', '/', '.'])?;
    let written = year_in(one).zip(month_in_digits(other));
    let (year, month) = written.or_else(|| year_in(other).zip(month_in_digits(one)))?;
    last_of(year, month)
}

fn after(count: i64, length: Length, today: Date) -> Option<Date> {
    let span = match length {
        Length::Weeks => count.weeks(),
        Length::Months => count.months(),
        Length::Years => count.years(),
    };
    (1..=1200).contains(&count).then(|| today.checked_add(span).ok()).flatten()
}

fn next_of_a_year(end: impl Fn(i16) -> Option<Date>, today: Date) -> Option<Date> {
    (today.year() - 1..=today.year() + 1).filter_map(end).find(|day| *day > today)
}

fn part_of(words: &[&str], today: Date, in_a_year: (i8, i8), in_a_month: i8) -> Option<Date> {
    let whole = rough(words, today)?;
    let is_a_month = words.iter().any(|word| month_in_words(word).is_some());
    let is_a_year = words.iter().all(|word| year_in(word).is_some()) || matches!(words, [_, "year"]);
    match () {
        () if is_a_month => Date::new(whole.year(), whole.month(), in_a_month).ok(),
        () if is_a_year => Date::new(whole.year(), in_a_year.0, in_a_year.1).ok(),
        () => None,
    }
}

fn rough(words: &[&str], today: Date) -> Option<Date> {
    match words {
        [end, "year" | "год"] if ENDS.contains(end) => last_of(today.year(), 12),
        [end, rest @ ..] if ENDS.contains(end) && !rest.is_empty() => rough(rest, today),
        [begin, rest @ ..] if BEGINNINGS.contains(begin) && !rest.is_empty() => {
            part_of(rest, today, (3, 31), 10)
        }
        [middle, rest @ ..] if MIDDLES.contains(middle) && !rest.is_empty() => {
            part_of(rest, today, (6, 30), 15)
        }
        ["this", "year"] => last_of(today.year(), 12),
        ["next", "year"] => last_of(today.year() + 1, 12),
        ["next" | "this", one] => {
            season(one).and_then(|month| next_of_a_year(|year| end_of_season(month, year), today))
        }
        [count, length] if count.bytes().all(|byte| byte.is_ascii_digit()) && !count.is_empty() => {
            let long = length_named(length).and_then(|length| after(count.parse().ok()?, length, today));
            long.or_else(|| of_a_year(length, year_in(count)?))
        }
        [length] if length_named(length).is_some() => after(1, length_named(length)?, today),
        [one, year] => of_a_year(one, year_in(year)?),
        [one] => {
            let whole = year_in(one).and_then(|year| last_of(year, 12)).or_else(|| year_and_month(one));
            let month = || {
                let month = month_in_words(one)?;
                next_of_a_year(|year| last_of(year, month), today)
            };
            let season = || {
                let month = season(one)?;
                next_of_a_year(|year| end_of_season(month, year), today)
            };
            whole.or_else(month).or_else(season)
        }
        _ => None,
    }
}

fn of_a_year(word: &str, year: i16) -> Option<Date> {
    let month = month_in_words(word).or_else(|| quarter(word)).and_then(|month| last_of(year, month));
    month.or_else(|| end_of_season(season(word)?, year))
}

fn meant(text: &str) -> String {
    let text = one_line(text).to_lowercase();
    let words = BEFORE_A_DAY.iter().find_map(|word| text.strip_prefix(word)?.strip_prefix(' '));
    let text = words.unwrap_or(&text);
    text.strip_prefix('@').unwrap_or(text).to_owned()
}

fn day_in(text: &str, today: Date) -> Option<Date> {
    let text = meant(text);
    let words: Vec<&str> = text.split(' ').map(|word| word.trim_end_matches(',')).collect();
    let words: Vec<&str> = words.into_iter().filter(|word| !EMPTY_WORDS.contains(word)).collect();
    let words = match words.as_slice() {
        [rest @ .., year, after] if year_in(year).is_some() && AFTER_A_YEAR.contains(after) => {
            [rest, &[*year]].concat()
        }
        _ => words,
    };
    rough(&words, today).or_else(|| day_from_text(&text, today))
}

pub fn by_from_text(text: &str, today: Date) -> Option<Date> {
    day_in(text, today).filter(|day| *day > today && day.year() <= today.year() + FURTHEST_YEARS)
}

pub(super) fn is_a_time(words: &[&str]) -> bool {
    let has_a_name = |word: &&str| month_in_words(word).is_some() || season(word).is_some();
    words.iter().any(has_a_name)
}

pub fn unclear_day(text: &str, today: Date) -> Option<String> {
    let typed = meant(text);
    if typed.is_empty() || by_from_text(text, today).is_some() {
        return None;
    }
    Some(match day_in(text, today) {
        Some(day) if day <= today => format!("\"{typed}\" is over already. {DAY_WANTED}"),
        Some(_) => format!("\"{typed}\" is too far away. {DAY_WANTED}"),
        None => format!("The day \"{typed}\" is not clear. {DAY_WANTED}"),
    })
}

pub fn unclear_day_at_the_end(text: &str, today: Date) -> Option<String> {
    let text = one_line(text);
    let words: Vec<&str> = text.split(' ').collect();
    let at = (1..words.len()).rev().find(|at| BEFORE_A_DAY.contains(&words[*at].to_lowercase().as_str()))?;
    let after = &words[at + 1..];
    let lower: Vec<String> = after.iter().map(|word| word.to_lowercase()).collect();
    let lower: Vec<&str> = lower.iter().map(String::as_str).collect();
    let is_about_time = lower.iter().any(|word| year_in(word).is_some())
        || is_a_time(&lower)
        || lower.iter().any(|word| length_named(word).is_some());
    let is_short = (1..=MOST_WORDS_OF_A_DAY).contains(&after.len());
    (is_short && is_about_time).then(|| unclear_day(&after.join(" "), today)).flatten()
}
