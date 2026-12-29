use crate::calendar::month_named;
use crate::repeat::weekday_named;
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};

const YEARS_BETWEEN_LEAP_DAYS: i16 = 8;
const MOST_DAYS_AHEAD: i32 = 366;
const RUSSIAN_WEEKDAYS: [(Weekday, &[&str]); 7] = [
    (Weekday::Monday, &["пн", "понедельник"]),
    (Weekday::Tuesday, &["вт", "вторник"]),
    (Weekday::Wednesday, &["ср", "среда", "среду"]),
    (Weekday::Thursday, &["чт", "четверг"]),
    (Weekday::Friday, &["пт", "пятница", "пятницу"]),
    (Weekday::Saturday, &["сб", "суббота", "субботу"]),
    (Weekday::Sunday, &["вс", "воскресенье"]),
];
const RUSSIAN_MONTHS: [&[&str]; 12] = [
    &["янв", "января"],
    &["фев", "февраля"],
    &["мар", "марта"],
    &["апр", "апреля"],
    &["мая"],
    &["июн", "июня"],
    &["июл", "июля"],
    &["авг", "августа"],
    &["сен", "сент", "сентября"],
    &["окт", "октября"],
    &["ноя", "нояб", "ноября"],
    &["дек", "декабря"],
];
const BEFORE_A_DAY: [&str; 3] = ["on", "в", "во"];
const NEXT: [&str; 10] =
    ["next", "this", "следующий", "следующую", "следующее", "следующая", "этот", "эту", "это", "эта"];
const DAYS_THAT_ARE_ALSO_WORDS: [&str; 4] = ["sat", "sun", "wed", "среда"];
const NEVER_BEFORE_A_WEEK: [&str; 3] = ["plan", "review", "next"];
const NEVER_BEFORE_A_DAY: &[&str] = &[
    "the",
    "a",
    "an",
    "my",
    "our",
    "every",
    "each",
    "for",
    "from",
    "until",
    "till",
    "before",
    "after",
    "since",
    "by",
    "of",
    "in",
    "at",
    "with",
    "and",
    "or",
    "under",
    "и",
    "или",
    "на",
    "для",
    "до",
    "с",
    "от",
    "к",
    "после",
    "каждый",
    "каждую",
    "каждое",
    "за",
    "on",
    "в",
    "во",
    "last",
    "past",
    "previous",
    "прошлый",
    "прошлую",
    "прошлое",
    "прошлая",
    "прошлой",
    "black",
    "good",
    "чёрная",
    "чёрную",
    "черная",
    "черную",
];

pub(crate) fn is_never_before_a_day(word: &str) -> bool {
    NEVER_BEFORE_A_DAY.contains(&word.to_lowercase().as_str())
}

pub(crate) fn russian_day(word: &str, today: Date) -> Option<Date> {
    match word {
        "сегодня" => Some(today),
        "завтра" => today.tomorrow().ok(),
        "послезавтра" => today.checked_add(2.days()).ok(),
        "вчера" => today.yesterday().ok(),
        _ => next_weekday(russian_weekday(word)?, today),
    }
}

fn russian_weekday(word: &str) -> Option<Weekday> {
    RUSSIAN_WEEKDAYS.iter().find(|(_, names)| names.contains(&word)).map(|(day, _)| *day)
}

fn next_weekday(weekday: Weekday, today: Date) -> Option<Date> {
    today.nth_weekday(1, weekday).ok()
}

fn weekday(word: &str) -> Option<Weekday> {
    weekday_named(word).filter(|_| !word.ends_with("days")).or_else(|| russian_weekday(word))
}

pub(crate) fn month(word: &str) -> Option<i8> {
    let russian = RUSSIAN_MONTHS.iter().position(|names| names.contains(&word));
    month_named(word).or_else(|| i8::try_from(russian? + 1).ok())
}

fn day_of_month(word: &str) -> Option<i8> {
    let digits = ["st", "nd", "rd", "th"].iter().find_map(|ending| word.strip_suffix(ending)).unwrap_or(word);
    let is_short = digits.len() <= 2 && digits.bytes().all(|byte| byte.is_ascii_digit());
    digits.parse().ok().filter(|_| is_short)
}

fn date_in_words(words: &[String], today: Date) -> Option<(Date, usize)> {
    let [one, other, ..] = words else { return None };
    let (day, month) = match (day_of_month(one), day_of_month(other)) {
        (Some(day), None) => (day, month(other)?),
        (None, Some(day)) => (day, month(one)?),
        _ => return None,
    };
    let typed_year = words.get(2).filter(|word| word.len() == 4).and_then(|word| word.parse::<i16>().ok());
    if let Some(year) = typed_year {
        return Some((Date::new(year, month, day).ok()?, 3));
    }
    let years = today.year()..=today.year().saturating_add(YEARS_BETWEEN_LEAP_DAYS);
    let day = years.filter_map(|year| Date::new(year, month, day).ok()).find(|day| *day >= today)?;
    Some((day, 2))
}

pub(crate) struct DayInWords {
    pub day: Date,
    pub used: usize,
    pub may_be_a_word: bool,
}

impl DayInWords {
    fn clear(day: Date, used: usize) -> Self {
        Self { day, used, may_be_a_word: false }
    }
}

pub(crate) fn alone(text: &str, today: Date) -> Option<Date> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let lower: Vec<String> = words.iter().map(|word| word.to_lowercase()).collect();
    let dated = date_in_words(&lower, today).filter(|(_, used)| *used == words.len());
    let read = || read(None, &words, today).filter(|read| read.used == words.len()).map(|read| read.day);
    dated.map(|(day, _)| day).or_else(read)
}

fn next_week(words: &[String], before: Option<&str>, today: Date) -> Option<(Date, usize)> {
    let word = |at: usize| words.get(at).map(String::as_str);
    let used = match (word(0)?, word(1)?, word(2)) {
        ("next", "week", _) => 2,
        ("на", "следующей", Some("неделе")) => 3,
        _ => return None,
    };
    let is_the_week_itself =
        before.is_some_and(|word| NEVER_BEFORE_A_WEEK.contains(&word.to_lowercase().as_str()));
    let monday = next_weekday(Weekday::Monday, today)?;
    (!is_the_week_itself && !before.is_some_and(is_never_before_a_day)).then_some((monday, used))
}

fn days_from_now(words: &[String], today: Date) -> Option<(Date, usize)> {
    let days_in = |word: &str| match word {
        "day" | "days" | "день" | "дня" | "дней" => Some(1),
        "week" | "weeks" | "неделю" | "недели" | "недель" => Some(7),
        _ => None,
    };
    let word = |at: usize| words.get(at).map(String::as_str);
    let (count, unit, used) = match (word(0)?, word(1)?) {
        ("через", unit) if days_in(unit).is_some() => (1, unit, 2),
        ("in", "a") => (1, word(2)?, 3),
        ("in" | "через", count) => (count.parse::<u16>().ok().filter(|count| *count > 0)?, word(2)?, 3),
        _ => return None,
    };
    let days = i32::from(count).checked_mul(days_in(unit)?).filter(|days| *days <= MOST_DAYS_AHEAD)?;
    Some((today.checked_add(days.days()).ok()?, used))
}

pub(crate) fn read(before: Option<&str>, words: &[&str], today: Date) -> Option<DayInWords> {
    let lower: Vec<String> = words.iter().take(5).map(|word| word.to_lowercase()).collect();
    let is = |at: usize, wanted: &[&str]| lower.get(at).is_some_and(|word| wanted.contains(&word.as_str()));
    if let Some((day, used)) = days_from_now(&lower, today) {
        return Some(DayInWords::clear(day, used));
    }
    if let Some((day, used)) = next_week(&lower, before, today) {
        return Some(DayInWords::clear(day, used));
    }
    let skipped = usize::from(is(0, &["the"]));
    if is(skipped, &["day"]) && is(skipped + 1, &["after"]) && is(skipped + 2, &["tomorrow"]) {
        return Some(DayInWords::clear(today.checked_add(2.days()).ok()?, skipped + 3));
    }
    let is_part_of_a_phrase = before.is_some_and(is_never_before_a_day);
    let is_led = is(0, &BEFORE_A_DAY);
    let mut at = usize::from(is_led);
    let named = match lower.get(at)?.as_str() {
        "today" => Some(today),
        "tomorrow" => today.tomorrow().ok(),
        "сегодня" | "завтра" | "послезавтра" => russian_day(&lower[at], today),
        _ => None,
    };
    if let Some(day) = named {
        return (!is_led && !is_part_of_a_phrase).then_some(DayInWords::clear(day, at + 1));
    }
    if is_part_of_a_phrase && !is_led {
        return None;
    }
    if let Some((day, used)) = date_in_words(&lower[at..], today) {
        let has_passed = used == 3 && day.year() < today.year();
        return (!has_passed).then_some(DayInWords::clear(day, at + used));
    }
    let is_named_next = is(at, &NEXT);
    at += usize::from(is_named_next);
    let day = next_weekday(weekday(lower.get(at)?)?, today)?;
    let may_be_a_word = !is_led && !is_named_next && is(at, &DAYS_THAT_ARE_ALSO_WORDS);
    Some(DayInWords { day, used: at + 1, may_be_a_word })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    #[test]
    fn a_day_is_read_in_english_and_russian_words() {
        const SUNDAY: Date = date(2026, 12, 27);
        for (typed, day, used) in [
            ("friday", date(2027, 1, 1), 1),
            ("on Friday", date(2027, 1, 1), 2),
            ("next fri", date(2027, 1, 1), 2),
            ("15 jan", date(2027, 1, 15), 2),
            ("January 8", date(2027, 1, 8), 2),
            ("on 3rd march 2028", date(2028, 3, 3), 4),
            ("завтра", date(2026, 12, 28), 1),
            ("послезавтра", date(2026, 12, 29), 1),
            ("в пятницу", date(2027, 1, 1), 2),
            ("во вторник", date(2026, 12, 29), 2),
            ("в следующую среду", date(2026, 12, 30), 3),
            ("чт", date(2026, 12, 31), 1),
            ("8 января", date(2027, 1, 8), 2),
            ("in 3 days", date(2026, 12, 30), 3),
            ("in a week", date(2027, 1, 3), 3),
            ("через 2 недели", date(2027, 1, 10), 3),
            ("через неделю", date(2027, 1, 3), 2),
            ("next week", date(2026, 12, 28), 2),
            ("на следующей неделе", date(2026, 12, 28), 3),
            ("day after tomorrow", date(2026, 12, 29), 3),
            ("в эту пятницу", date(2027, 1, 1), 3),
        ] {
            let words: Vec<&str> = typed.split(' ').collect();
            let read = read(Some("Olga"), &words, SUNDAY).unwrap_or_else(|| panic!("{typed}"));
            assert_eq!((read.day, read.used), (day, used), "{typed}");
        }
        for (before, typed) in [
            ("the", "sun"),
            ("every", "friday"),
            ("until", "friday"),
            ("last", "friday"),
            ("Black", "Friday"),
            ("Чёрная", "пятница"),
            ("прошлую", "пятницу"),
            ("на", "завтра"),
            ("в", "пятницу"),
            ("Plan", "next week"),
            ("Read", "1 may 1945"),
            ("Buy", "15 apples"),
            ("Buy", "mar"),
            ("Book", "31 feb"),
            ("Sleep", "in 3 beds"),
            ("Sleep", "in 0 days"),
        ] {
            let words: Vec<&str> = typed.split(' ').collect();
            assert!(read(Some(before), &words, SUNDAY).is_none(), "{before} {typed}");
        }
    }
}
