use super::focus::past_day;
use super::task::clock_time;
use super::{Capture, CaptureKind, Context, Line, day_from_text, month_and_day};
use crate::calendar::month_named;
use crate::countdown::{Anchor, Countdown, CountdownType};
use crate::event::Change;
use crate::fields;
use crate::remind::Reminder;
use crate::repeat::Repeat;
use jiff::civil::Date;

const PLANS_FOR_A_BIRTHDAY: &[&str] = &[
    "of", "for", "present", "presents", "gift", "gifts", "party", "cake", "card", "cards", "dinner", "lunch",
    "trip", "list", "ideas",
];

fn anchor(word: &str) -> Option<Anchor> {
    if word.len() == 10 {
        return Anchor::parse(word);
    }
    let (month, day) = month_and_day(word)?;
    Anchor::without_year(month, day)
}

fn named_with_its_month(words: &[&str]) -> Option<Anchor> {
    let bare = |word: &str| word.trim_end_matches(',').to_lowercase();
    let (one, other, year) = match words {
        [one, other] => (bare(one), bare(other), None),
        [one, other, year] => {
            (bare(one), bare(other), Some(year.parse::<i16>().ok().filter(|_| year.len() == 4)?))
        }
        _ => return None,
    };
    let day = |word: &str| word.trim_end_matches(char::is_alphabetic).parse::<i8>().ok();
    let (month, day) = match (month_named(&one), month_named(&other)) {
        (Some(month), None) => (month, day(&other)?),
        (None, Some(month)) => (month, day(&one)?),
        _ => return None,
    };
    let anchor = Anchor::without_year(month, day)?;
    match year {
        Some(_) => Anchor::parse(&Anchor { year, ..anchor }.to_string()),
        None => Some(anchor),
    }
}

pub fn day_of_countdown(text: &str, countdown_type: CountdownType, today: Date) -> Option<Anchor> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let found = if let [word] = words.as_slice() { anchor(word) } else { named_with_its_month(&words) };
    match found {
        Some(anchor) if anchor.year.is_none() && countdown_type == CountdownType::Day => {
            day_from_text(&anchor.to_string(), today).map(Anchor::on)
        }
        Some(anchor) => Some(anchor),
        None => day_from_text(text, today).map(Anchor::on),
    }
}

fn take_day(words: &mut Vec<&str>) -> Option<Anchor> {
    let (anchor, used) = [3, 2, 1].into_iter().filter(|used| words.len() > *used).find_map(|used| {
        let last = &words[words.len() - used..];
        let found = if used == 1 { anchor(last[0]) } else { named_with_its_month(last) };
        found.map(|anchor| (anchor, used))
    })?;
    words.truncate(words.len() - used);
    Some(anchor)
}

fn take_reminders(words: &mut Vec<&str>) -> Vec<Reminder> {
    let Some(start) = words.iter().rposition(|word| word.eq_ignore_ascii_case("remind")) else {
        return Vec::new();
    };
    let mut rest = &words[start + 1..];
    let mut found = Vec::new();
    while let Some((reminder, used)) = Reminder::read(rest, &clock_time) {
        found.push(reminder);
        rest = &rest[used..];
        rest = rest.strip_prefix(&["and"]).unwrap_or(rest);
    }
    if !rest.is_empty() {
        return Vec::new();
    }
    words.truncate(start);
    found
}

fn take_repeat(words: &mut Vec<&str>, context: Context<'_>) -> Option<Repeat> {
    let start = words.iter().rposition(|word| word.eq_ignore_ascii_case("every"))?;
    let repeat = Repeat::parse_on(&words[start..].join(" ").to_lowercase(), context.today)?;
    words.truncate(start);
    Some(repeat)
}

pub(super) fn countdown(
    countdown_type: CountdownType,
    rest: &[&str],
    line: &Line<'_>,
    context: Context<'_>,
) -> Option<Capture> {
    let is_a_plan = |word: &&str| PLANS_FOR_A_BIRTHDAY.contains(&word.to_lowercase().as_str());
    if countdown_type == CountdownType::Birthday && rest.first().is_some_and(is_a_plan) {
        return None;
    }
    let mut words = rest.to_vec();
    let remind = take_reminders(&mut words);
    let repeat = take_repeat(&mut words, context).filter(|_| countdown_type == CountdownType::Day);
    if line.month.is_some() || line.last_day.is_some() || line.is_undated {
        return None;
    }
    let marked = line
        .day_word
        .and_then(anchor)
        .or_else(|| if line.day.is_none() { take_day(&mut words) } else { None });
    let comes_back = matches!(countdown_type, CountdownType::Birthday | CountdownType::Anniversary);
    let day = match (marked, countdown_type) {
        (Some(anchor), _) if anchor.year.is_some() || comes_back => anchor,
        (Some(anchor), CountdownType::Since) => {
            let in_year = |back: i16| Anchor { year: Some(context.today.year() - back), ..anchor }.first();
            Anchor::on((0..2).map(in_year).find(|day| *day <= context.today)?)
        }
        (Some(anchor), _) => Anchor::on(day_from_text(&anchor.to_string(), context.today)?),
        (None, CountdownType::Since) => Anchor::on(past_day(line, &mut words, context).filter(|_| {
            line.day.is_some() || rest.last().is_some_and(|word| word.eq_ignore_ascii_case("yesterday"))
        })?),
        (None, _) if comes_back => {
            let day = line.day.filter(|_| line.day_word.is_some())?;
            Anchor::without_year(day.month(), day.day())?
        }
        (None, _) => Anchor::on(line.day?),
    };
    let title = words.join(" ");
    if title.is_empty() {
        return None;
    }
    let mut fields =
        fields! { "title": title, "type": countdown_type, "day": day.to_string(), "state": "active" };
    if let Some(repeat) = &repeat {
        fields.extend(fields! { "repeat": repeat });
    }
    if !remind.is_empty() {
        fields.extend(fields! { "remind": remind });
    }
    let summary = Countdown::preview(&fields, context.today)?.told;
    let told = if remind.is_empty() {
        summary
    } else {
        format!("{summary}, reminds {}", crate::remind::reminders_told(&remind))
    };
    Some(Capture::one(CaptureKind::Countdown, told, None, Change::create("countdown", fields)))
}
