use super::focus::past_day;
use super::task::clock_time;
use super::{Capture, CaptureKind, Context, Line, number, times_a_week};
use crate::event::Change;
use crate::fields;
use crate::habit::{DailyAmount, Logged, PartOfDay, check, portion, whole_if_possible};
use crate::money::capitalized;
use crate::schema::minutes_from_text;

const UNITS_WRITTEN_TOGETHER: &[&str] = &["km", "mi", "ml", "l", "kg", "g", "kcal", "min"];
const HOW_OFTEN: &[&[&str]] =
    &[&["daily"], &["a", "day"], &["per", "day"], &["every", "day"], &["each", "day"]];

#[derive(Clone, Debug, PartialEq)]
pub struct KnownHabit {
    pub reference: String,
    pub title: String,
    pub daily: Option<DailyAmount>,
}

fn same(words: &[&str], phrase: &[&str]) -> bool {
    words.len() == phrase.len()
        && words.iter().zip(phrase).all(|(word, wanted)| word.eq_ignore_ascii_case(wanted))
}

fn take_times_a_week(words: &mut Vec<&str>) -> Option<u32> {
    let is_in_a_week = |times: &u32| (1..=7).contains(times);
    let times_in =
        |word: &str| word.to_lowercase().strip_suffix('x')?.parse::<u32>().ok().filter(is_in_a_week);
    let in_words = words.windows(4).position(|four| {
        four[0].parse::<u32>().is_ok_and(|times| is_in_a_week(&times))
            && same(&four[1..], &["times", "a", "week"])
    });
    if let Some(at) = in_words {
        let times = words[at].parse().ok();
        words.drain(at..at + 4);
        return times;
    }
    if let Some(at) = words.iter().rposition(|word| times_in(word).is_some()) {
        return times_in(words.remove(at));
    }
    let often = HOW_OFTEN
        .iter()
        .find(|phrase| words.len() > phrase.len() && same(&words[words.len() - phrase.len()..], phrase))?;
    words.truncate(words.len() - often.len());
    None
}

fn take_portion(words: &mut Vec<&str>) -> Option<f64> {
    let [.., by, count] = words.as_slice() else { return None };
    let count = number(count).filter(|count| *count > 0.0 && by.eq_ignore_ascii_case("by"))?;
    words.truncate(words.len() - 2);
    Some(count)
}

fn amount_in(word: &str) -> Option<(f64, String)> {
    let split = word.find(|character: char| !(character.is_ascii_digit() || character == '.'))?;
    let (count, unit) = word.split_at(split);
    let count = number(count).filter(|count| *count > 0.0)?;
    if UNITS_WRITTEN_TOGETHER.contains(&unit.to_lowercase().as_str()) {
        return Some((count, unit.to_owned()));
    }
    minutes_from_text(word).map(|minutes| (f64::from(minutes), "min".to_owned()))
}

fn take_amount(words: &mut Vec<&str>) -> Option<(f64, String)> {
    let count = |word: &str| number(word).filter(|count| *count > 0.0);
    let is_unit = |word: &str| word.chars().all(|character| character.is_alphabetic() || character == '-');
    if let [first, unit, of, _, ..] = words.as_slice()
        && let Some(found) = count(first).filter(|_| of.eq_ignore_ascii_case("of") && is_unit(unit))
    {
        let unit = (*unit).to_owned();
        words.drain(..3);
        return Some((found, unit));
    }
    if let [_, .., first, unit] = words.as_slice()
        && let Some(found) = count(first).filter(|_| words.len() > 2 && is_unit(unit))
    {
        let unit = (*unit).to_owned();
        words.truncate(words.len() - 2);
        return Some((found, unit));
    }
    let found = words.last().filter(|_| words.len() > 1).and_then(|word| amount_in(word))?;
    words.pop();
    Some(found)
}

fn take_reminders(words: &mut Vec<&str>) -> Vec<String> {
    let time = |word: &str| clock_time(word.trim_end_matches(','));
    let is_between = |word: &str| ["at", "and"].iter().any(|between| word.eq_ignore_ascii_case(between));
    let begins = |at: usize| {
        let next = words[at + 1..].iter().find(|word| !is_between(word));
        words[at].eq_ignore_ascii_case("remind") && next.is_some_and(|word| time(word).is_some())
    };
    let Some(start) = (0..words.len()).find(|at| begins(*at)) else { return Vec::new() };
    let after = &words[start + 1..];
    let used = after.iter().take_while(|word| is_between(word) || time(word).is_some()).count();
    let mut times: Vec<String> = after[..used].iter().filter_map(|word| time(word)).collect();
    times.sort();
    times.dedup();
    words.drain(start..=start + used);
    times
}

fn parts(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    for (at, _) in text.match_indices(',') {
        let before = text[..at].ends_with(|character: char| character.is_ascii_digit());
        let after = text[at + 1..].starts_with(|character: char| character.is_ascii_digit());
        if !(before && after) {
            parts.push(&text[start..at]);
            start = at + 1;
        }
    }
    parts.push(&text[start..]);
    parts.into_iter().map(str::trim).filter(|part| !part.is_empty()).collect()
}

pub(super) fn habit(rest: &[&str], context: Context<'_>) -> Option<Capture> {
    let mut words = rest.to_vec();
    let remind = take_reminders(&mut words);
    let joined = words.join(" ");
    let mut parts = parts(&joined).into_iter();
    let mut words: Vec<&str> = parts.next()?.split_whitespace().collect();
    let per_week = take_times_a_week(&mut words).unwrap_or(7);
    let portion = take_portion(&mut words);
    let daily = take_amount(&mut words).map(|(amount, unit)| DailyAmount::new(amount, &unit, portion));
    let mut title = words.join(" ");
    if let (None, Some(portion)) = (&daily, portion) {
        title = format!("{title} by {portion}");
    }
    if title.is_empty() {
        return None;
    }
    let title = if daily.is_some() { capitalized(&title) } else { title };
    let (named, cues): (Vec<&str>, Vec<&str>) = parts.partition(|part| PartOfDay::read(part).is_some());
    let part_of_day = named.first().and_then(|part| PartOfDay::read(part));
    let cue = cues.join(", ");
    let mut fields = fields! {
        "title": title, "per_week": per_week, "since": context.today, "state": "active",
    };
    let mut told = vec![title];
    if let Some(daily) = &daily {
        fields.extend(fields! { "amount": whole_if_possible(daily.amount), "unit": daily.unit });
        if let Some(portion) = portion {
            fields.extend(fields! { "portion": whole_if_possible(portion) });
        }
        let by = portion.map(|portion| format!(" by {}", whole_if_possible(portion))).unwrap_or_default();
        told.push(format!("{}{by}", daily.told()));
    }
    told.push(times_a_week(f64::from(per_week)));
    if let Some(part) = part_of_day {
        fields.extend(fields! { "part_of_day": part });
        told.push(format!("in the {}", part.name()));
    }
    if !cue.is_empty() {
        fields.extend(fields! { "cue": cue });
        told.push(cue);
    }
    if !remind.is_empty() {
        told.push(format!("reminds at {}", remind.join(" and ")));
        fields.extend(fields! { "remind": remind });
    }
    Some(Capture::one(CaptureKind::Habit, told.join(", "), None, Change::create("habit", fields)))
}

fn called<'a>(habits: &'a [KnownHabit], words: &[&str], is_exact: bool) -> Option<&'a KnownHabit> {
    let typed = words.join(" ").to_lowercase();
    let mut found = habits.iter().filter(|habit| {
        let title = habit.title.to_lowercase();
        if is_exact { title == typed } else { title.starts_with(&typed) }
    });
    found.next().filter(|_| !typed.is_empty() && found.next().is_none())
}

fn once(habit: &KnownHabit) -> Logged {
    match &habit.daily {
        Some(daily) if !daily.is_done_at_once() => Logged::More(daily.portion),
        _ => Logged::All,
    }
}

pub(super) fn did(rest: &[&str], line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let mut words = rest.to_vec();
    let day = past_day(line, &mut words, context)?;
    let habits = &context.known.habits;
    let with_amount = |is_exact: bool| {
        (1..=2).filter(|used| words.len() > *used).find_map(|used| {
            let (title, amount) = words.split_at(words.len() - used);
            let habit = called(habits, title, is_exact)?;
            let logged = Logged::read(&amount.join(" "), habit.daily.as_ref()?)?;
            matches!(logged, Logged::More(_) | Logged::All).then_some((habit, logged))
        })
    };
    let alone = |is_exact: bool| called(habits, &words, is_exact).map(|habit| (habit, once(habit)));
    let (habit, logged) =
        alone(true).or_else(|| with_amount(true)).or_else(|| with_amount(false)).or_else(|| alone(false))?;
    let (change, told) = match (&habit.daily, logged) {
        (Some(daily), Logged::More(amount)) => {
            (portion(&habit.reference, day, amount, daily.amount), daily.told_part(amount))
        }
        (Some(daily), _) => (check(&habit.reference, day, true), format!("all of {}", daily.told())),
        (None, _) => (check(&habit.reference, day, true), "done".to_owned()),
    };
    let summary = format!("{}, {told}", habit.title);
    Some(Capture::one(CaptureKind::Progress, summary, Some(day), change))
}
