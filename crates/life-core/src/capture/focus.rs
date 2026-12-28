use super::task::{clock_time, span};
use super::{Capture, CaptureKind, Context, Line, dated_before, weekday_named};
use crate::event::Change;
use crate::fields;
use crate::schema::minutes_from_text;
use crate::text::length_text;
use crate::timer::Subject;
use jiff::civil::Date;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownThing {
    pub title: String,
    pub subject: Subject,
}

pub(crate) fn length_at_start(words: &[&str]) -> Option<(u32, usize)> {
    let (first, rest) = words.split_first()?;
    let is_count = first.parse::<f64>().is_ok();
    let is_part = |next: &str| is_count || minutes_from_text(next).is_some_and(|more| more < 60);
    let joined = rest.first().filter(|next| is_part(next));
    joined
        .and_then(|next| Some((minutes_from_text(&format!("{first}{next}"))?, 2)))
        .or_else(|| Some((minutes_from_text(first)?, 1)))
}

pub(crate) fn time_and_length_at_start(words: &[&str]) -> Option<(Option<String>, u32, usize)> {
    if let Some((time, Some(minutes))) = words.first().and_then(|word| span(word)) {
        return Some((Some(time), minutes, 1));
    }
    let (minutes, used) = length_at_start(words)?;
    let word = |at: usize| words.get(at).copied().unwrap_or_default();
    let skipped = usize::from(word(used).eq_ignore_ascii_case("at"));
    match clock_time(word(used + skipped)) {
        Some(time) => Some((Some(time), minutes, used + skipped + 1)),
        None => Some((None, minutes, used)),
    }
}

fn last_named_day(word: &str, today: Date) -> Option<Date> {
    let word = word.to_lowercase();
    if let Some(weekday) = weekday_named(&word) {
        return today.nth_weekday(-1, weekday).ok();
    }
    dated_before(&word, today)
}

pub(super) fn past_day(line: &Line<'_>, words: &mut Vec<&str>, context: Context<'_>) -> Option<Date> {
    let mut day = match line.day_word.and_then(|word| last_named_day(word, context.today)) {
        Some(day) => day,
        None => line.day.unwrap_or(context.happened()),
    };
    if line.day.is_none() && words.last().is_some_and(|word| word.eq_ignore_ascii_case("yesterday")) {
        words.pop();
        day = context.today.yesterday().ok()?;
    }
    let is_one_past_day =
        day <= context.today && line.month.is_none() && line.last_day.is_none() && !line.is_undated;
    is_one_past_day.then_some(day)
}

pub(super) fn focus(rest: &[&str], line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let (time, minutes, used) = time_and_length_at_start(rest)?;
    let mut words = rest[used..].to_vec();
    let day = past_day(line, &mut words, context)?;
    let text = words.join(" ");
    let mut fields = fields! { "day": day, "minutes": minutes };
    if let Some(time) = &time {
        fields.extend(fields! { "time": time });
    }
    let at = time.map(|time| format!(" at {time}")).unwrap_or_default();
    let length = length_text(minutes);
    let summary = match context.known.thing(&text) {
        _ if text.is_empty() => format!("{length}{at}, without a task"),
        Some(thing) => {
            let (kind, reference) = thing.subject.kind_and_reference();
            fields.insert(kind.to_owned(), reference.into());
            let what = if kind == "entry" { "your task" } else { "your habit" };
            format!("{length}{at} for {what} {}", thing.title)
        }
        None => {
            fields.extend(fields! { "note": text });
            format!("{length}{at}, {text} (no open task has this name)")
        }
    };
    Some(Capture::one(CaptureKind::Focus, summary, Some(day), Change::create("focus", fields)))
}
