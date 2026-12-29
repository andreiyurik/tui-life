use super::task::span;
use super::{
    Capture, CaptureKind, Context, Known, LONGEST_MISTYPED_UNIT, Line, NEVER_A_UNIT, Part, RUSSIAN_UNITS,
    UNITS, has_cents, is_known_currency, number, spent_on, trimmed,
};
use crate::event::Change;
use crate::fields;
use crate::health::{Alarm, unbelievable};
use crate::schema::{minutes_from_text, slug};
use crate::vital::{
    MUSCLE, PRESSURE_LOWER, PRESSURE_UPPER, SLEEP, SLEEP_END, SLEEP_START, Source, Vital, WEIGHT, clock_of,
    converted_for, is_from_the_watch, length_of, title_of, told,
};
use jiff::civil::{Date, Time};

pub(super) const PRESSURE_WORDS: &[&str] = &["pressure", "bp", "давление"];
const BETWEEN_PRESSURES: &[&str] = &["на", "over", "/"];
const BETWEEN_TIMES: &[&str] = &["to", "до", "-", "–"];
const PRESSURE_UNITS: &[&str] = &["mmhg", "мм"];
const ALSO_BOUGHT: &[&str] = &["грудь", "бедра", "бёдра", "бедро", "рука", "жир", "мышцы"];
const HOURS_IN_WORDS: &[&str] = &["часов", "часа", "час", "ч"];
const MINUTES_IN_WORDS: &[&str] = &["минуты", "минут", "мин", "м"];
const MOST_HOURS_ASLEEP: f64 = 16.0;
const MOST_WORDS_OF_A_LENGTH: usize = 4;
const LARGEST_USUAL_STEP: f64 = 0.15;
const LEAST_UPPER_PRESSURE: f64 = 50.0;
const MINUTES_OF_A_DAY: f64 = 1440.0;

#[derive(Clone, Debug, PartialEq)]
struct Value {
    name: String,
    value: f64,
    unit: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Told {
    values: Vec<Value>,
    told: String,
    warning: Option<String>,
    notes: Vec<String>,
    alarm: Option<Alarm>,
}

enum Read {
    SomethingElse,
    Refused(String),
    Measured(Vec<Told>),
}

pub(super) fn known_measure(word: &str, known: &Known) -> Option<(String, String)> {
    let word = slug(word);
    let own = || known.measures.get(&word).map(|own| (word.clone(), own.unit.clone().unwrap_or_default()));
    if is_from_the_watch(&word) {
        return None;
    }
    if Vital::named(&word).is_none()
        && let Some(own) = own()
    {
        return Some(own);
    }
    let Some(vital) = Vital::typed(&word) else { return own() };
    let used = known.measures.get(vital.name).and_then(|measure| measure.unit.clone());
    Some((vital.name.to_owned(), used.unwrap_or_else(|| vital.unit.to_owned())))
}

fn vital_counted_in(name: &str, unit: &str) -> Option<&'static Vital> {
    Vital::named(name).filter(|vital| vital.counts_in(unit))
}

pub(super) fn measured_value(words: &[&str], known: &Known) -> Option<(String, f64, String)> {
    let (word, value, unit) = match words {
        [word, value] => (word, value, None),
        [word, value, unit] => (word, value, Some(*unit)),
        _ => return None,
    };
    let (name, usual) = known_measure(word, known)?;
    let digits = value.trim_end_matches(|character: char| character.is_alphabetic() || character == '%');
    let attached = &value[digits.len()..];
    let unit = match (attached, unit) {
        ("", None) => usual.clone(),
        ("", Some(unit)) | (unit, None) => unit_named(&name, unit, &usual)?,
        _ => return None,
    };
    let value = number(digits)?;
    if usual.is_empty() || unit == usual {
        return Some((name, value, unit));
    }
    let has_own_values = known.measures.get(&name).is_some_and(|measure| measure.unit.is_some());
    let is_vital = vital_counted_in(&name, &usual).is_some();
    match converted_for(&name, value, &unit, &usual) {
        Some(value) if has_own_values => Some((name, value, usual)),
        None if is_vital => None,
        _ => Some((name, value, unit)),
    }
}

fn unit_named(name: &str, typed: &str, usual: &str) -> Option<String> {
    let lower = typed.to_lowercase();
    if lower == usual.to_lowercase() {
        return Some(usual.to_owned());
    }
    if let Some((_, unit)) = RUSSIAN_UNITS.iter().find(|(russian, _)| *russian == lower) {
        return Some((*unit).to_owned());
    }
    let is_free = usual.is_empty() && !NEVER_A_UNIT.contains(&lower.as_str());
    let is_another = converted_for(name, 1.0, typed, usual).is_some();
    (is_free || is_another || UNITS.contains(&lower.as_str())).then(|| typed.to_owned())
}

fn mistyped(words: &[&str], known: &Known) -> Option<String> {
    let (word, value, unit) = match words {
        [word, value] => (word, value, ""),
        [word, value, unit] => (word, value, *unit),
        _ => return None,
    };
    let (name, usual) = known_measure(word, known)?;
    let digits = value.trim_end_matches(char::is_alphabetic);
    let attached = &value[digits.len()..];
    let mistyped = format!("{attached}{unit}").to_lowercase();
    let length = mistyped.chars().count();
    let is_vital = vital_counted_in(&name, &usual).is_some();
    let is_a_slip = mistyped.chars().all(char::is_alphabetic)
        && (1..=LONGEST_MISTYPED_UNIT).contains(&length)
        && (is_vital || !attached.is_empty() || length == 1);
    let means_something_else = NEVER_A_UNIT.contains(&mistyped.as_str()) || is_known_currency(&mistyped);
    if number(digits).is_none() || !is_a_slip || means_something_else {
        return None;
    }
    let typed = format!("{value} {unit}");
    let unit = if usual.is_empty() { String::new() } else { format!(" in {usual}") };
    let latest = known.measures.get(&name).and_then(|measure| measure.latest);
    let example = latest.map(|latest| format!(", like {name} {}", trimmed(latest))).unwrap_or_default();
    Some(format!("{} is not a value{unit} for {name}. Type a number{example}", typed.trim()))
}

fn split_at_commas<'a>(words: &[&'a str], known: &Known) -> Vec<Vec<&'a str>> {
    let mut parts: Vec<Vec<&str>> = vec![Vec::new()];
    let names_a_measure =
        |word: &str| known_measure(word, known).is_some() || is_one_of(word, PRESSURE_WORDS);
    let has_a_number = |part: &[&str]| part.iter().skip(1).any(|word| starts_with_a_digit(word));
    for word in words {
        let mut rest = *word;
        while !rest.is_empty() {
            let cut = rest.char_indices().find(|(at, letter)| {
                let next = rest[at + letter.len_utf8()..].chars().next();
                matches!(letter, ',' | ';') && next.is_none_or(char::is_alphabetic)
            });
            let (piece, after) = match cut {
                Some((at, letter)) => (&rest[..at], Some(&rest[at + letter.len_utf8()..])),
                None => (rest, None),
            };
            let last = parts.last_mut().expect("there is always a part");
            if names_a_measure(piece) && has_a_number(last) {
                parts.push(vec![piece]);
            } else if !piece.is_empty() {
                last.push(piece);
            }
            if after.is_some() {
                parts.push(Vec::new());
            }
            rest = after.unwrap_or_default();
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

fn is_one_of(word: &str, wanted: &[&str]) -> bool {
    wanted.contains(&word.to_lowercase().as_str())
}

fn starts_with_a_digit(word: &str) -> bool {
    word.starts_with(|letter: char| letter.is_ascii_digit())
}

fn is_rather_spent(part: &[&str], known: &Known) -> bool {
    let [word, value] = part else { return false };
    let Some((name, unit)) = known_measure(word, known).filter(|(name, _)| name != WEIGHT) else {
        return false;
    };
    let is_doubtful = || number(value).is_some_and(|value| unbelievable(&name, value, &unit).is_some());
    has_cents(value) && (known.was_used_for_money(word) || (is_one_of(word, ALSO_BOUGHT) && is_doubtful()))
}

fn read_part(part: &[&str], context: Context<'_>, is_among_others: bool) -> Option<Result<Told, String>> {
    let known = context.known;
    let (word, rest) = part.split_first()?;
    if is_one_of(word, PRESSURE_WORDS) && !known.measures.contains_key(&slug(word)) {
        return pressure(rest);
    }
    if is_from_the_watch(&slug(word)) && Vital::named(&slug(word)).is_some() && !rest.is_empty() {
        let title = title_of(&slug(word));
        return Some(Err(format!("{title} of the watch comes from the watch. Type your own without watch-")));
    }
    if is_rather_spent(part, known) {
        return None;
    }
    let (name, usual) = known_measure(word, known)?;
    let vital = vital_counted_in(&name, &usual);
    if vital.is_some_and(Vital::is_time_spent) {
        return time_spent(&name, rest, context);
    }
    if name != WEIGHT && vital.is_some_and(|vital| vital.unit == "steps" || vital.unit == "bpm") {
        number(rest.first()?).filter(|value| value.fract() == 0.0)?;
    }
    let Some((name, value, unit)) = measured_value(part, known) else {
        let is_of_a_scale = vital.is_some_and(|vital| vital.source == Source::Scale);
        return in_another_unit(part, &name, &usual, is_of_a_scale || is_among_others)
            .or_else(|| mistyped(part, known))
            .map(Err);
    };
    if let Some(reason) = unbelievable(&name, value, &unit) {
        return Some(Err(reason));
    }
    let mut one =
        Told { told: format!("{} {}", title_of(&name), told(&name, value, &unit)), ..Told::default() };
    let latest = known.measures.get(&name).and_then(|measure| measure.latest).filter(|_| name == MUSCLE);
    if let Some(latest) = latest.filter(|latest| (value - latest).abs() > latest * LARGEST_USUAL_STEP) {
        one.warning = Some(format!("last time {}", trimmed(latest)));
        one.notes.push(format!(
            "Muscle was {} last time. Scales show muscle and skeletal muscle: take the same line as before",
            trimmed(latest)
        ));
    }
    one.values.push(Value { name, value, unit });
    Some(Ok(one))
}

fn in_another_unit(part: &[&str], name: &str, usual: &str, is_told: bool) -> Option<String> {
    let [_, value, unit @ ..] = part else { return None };
    let digits = value.trim_end_matches(|character: char| character.is_alphabetic() || character == '%');
    let unit = format!("{}{}", &value[digits.len()..], unit.concat());
    let is_a_unit = is_one_of(&unit, UNITS) || RUSSIAN_UNITS.iter().any(|(russian, _)| *russian == unit);
    let both = if matches!(usual, "%" | "kg") { ". Your scale shows both" } else { "" };
    (is_told && is_a_unit && number(digits).is_some())
        .then(|| format!("{} is counted in {usual}{both}", title_of(name)))
}

fn pressure(rest: &[&str]) -> Option<Result<Told, String>> {
    let rest = match rest {
        [rest @ .., unit] if is_one_of(unit, PRESSURE_UNITS) => rest,
        _ => rest,
    };
    let mut readings: Vec<(f64, f64)> = Vec::new();
    let mut words = rest.iter();
    while let Some(word) = words.next() {
        let (upper, lower) = match word.split_once('/') {
            Some(both) => both,
            None => match (words.next(), words.next()) {
                (Some(between), Some(lower)) if is_one_of(between, BETWEEN_PRESSURES) => (*word, *lower),
                (None, None) if number(word).is_some_and(|upper| upper >= LEAST_UPPER_PRESSURE) => {
                    return Some(Err("Type both numbers, like pressure 124/79".to_owned()));
                }
                _ => return None,
            },
        };
        readings.push((number(upper)?, number(lower)?));
    }
    if readings.is_empty() {
        return None;
    }
    for (upper, lower) in &readings {
        let reason = unbelievable(PRESSURE_UPPER, *upper, "mmHg")
            .or_else(|| unbelievable(PRESSURE_LOWER, *lower, "mmHg"));
        if let Some(reason) = reason {
            return Some(Err(reason));
        }
        if upper <= lower {
            return Some(Err("The upper number comes first, like pressure 124/79".to_owned()));
        }
    }
    let count = readings.len() as f64;
    let mean = |of: fn(&(f64, f64)) -> f64| (readings.iter().map(of).sum::<f64>() / count).round();
    let (upper, lower) = (mean(|reading| reading.0), mean(|reading| reading.1));
    let of = if readings.len() > 1 { format!(", the mean of {}", readings.len()) } else { String::new() };
    let value = |name: &str, value| Value { name: name.to_owned(), value, unit: "mmHg".to_owned() };
    Some(Ok(Told {
        values: vec![value(PRESSURE_UPPER, upper), value(PRESSURE_LOWER, lower)],
        told: format!("Pressure {}/{}{of}", trimmed(upper), trimmed(lower)),
        alarm: readings.iter().find_map(|(upper, lower)| Alarm::of(*upper, *lower)),
        ..Told::default()
    }))
}

fn time_spent(name: &str, rest: &[&str], context: Context<'_>) -> Option<Result<Told, String>> {
    if rest.is_empty() || rest.len() > MOST_WORDS_OF_A_LENGTH || is_ahead(context) {
        return None;
    }
    let value = |name: &str, value| Value { name: name.to_owned(), value, unit: "min".to_owned() };
    let title = title_of(name);
    if name == SLEEP
        && let Some((start, length)) = night(rest)
    {
        let end = start + length;
        let told = format!("{title} {} in bed, {} to {}", length_of(length), clock_of(start), clock_of(end));
        let values = vec![value(SLEEP, length), value(SLEEP_START, start), value(SLEEP_END, end)];
        return Some(Ok(Told { values, told, ..Told::default() }));
    }
    let minutes = length(rest, name == SLEEP)?;
    if let Some(reason) = unbelievable(name, minutes, "min") {
        return Some(Err(reason));
    }
    let told = format!("{title} {}", told(name, minutes, "min"));
    Some(Ok(Told { values: vec![value(name, minutes)], told, ..Told::default() }))
}

fn is_ahead(context: Context<'_>) -> bool {
    context.planned > context.today || context.target.is_some_and(|target| target.time.is_some())
}

fn night(words: &[&str]) -> Option<(f64, f64)> {
    let joined = match words {
        [one] => (*one).to_owned(),
        [from, between, to] if is_one_of(between, BETWEEN_TIMES) => format!("{from}-{to}"),
        _ => return None,
    };
    let (start, minutes) = span(&joined)?;
    let (start, length) = (start.parse::<Time>().ok()?, f64::from(minutes?));
    let start = f64::from(start.hour()) * 60.0 + f64::from(start.minute());
    let is_the_evening_before = start + length > MINUTES_OF_A_DAY;
    Some((if is_the_evening_before { start - MINUTES_OF_A_DAY } else { start }, length))
}

fn length(words: &[&str], is_sleep: bool) -> Option<f64> {
    if let [bare] = words
        && let Some(value) = number(bare)
    {
        return match is_sleep {
            true if value <= MOST_HOURS_ASLEEP => Some((value * 60.0).round()),
            true => Some(value.round()),
            false => Some(value).filter(|value| value.fract() == 0.0 && !bare.contains([',', '.'])),
        };
    }
    if let [clock] = words
        && let Some((hours, minutes)) = clock.split_once(':').filter(|_| is_sleep)
    {
        let minutes = minutes.parse::<u32>().ok().filter(|count| minutes.len() == 2 && *count < 60)?;
        return Some(f64::from(hours.parse::<u32>().ok()? * 60 + minutes));
    }
    let mut joined = words.concat().to_lowercase().replace(',', ".");
    for (russian, letter) in [(HOURS_IN_WORDS, "h"), (MINUTES_IN_WORDS, "m")] {
        for word in russian {
            joined = joined.replace(word, letter);
        }
    }
    let starts_well = starts_with_a_digit(&joined);
    minutes_from_text(&joined).filter(|_| starts_well).map(f64::from)
}

fn without_a_past_day<'a>(line: &Line<'a>, today: Date) -> (Vec<&'a str>, Option<Date>) {
    let mut words = line.words.clone();
    if line.day.is_some() || words.len() < 3 {
        return (words, line.day);
    }
    let named = |word: &str| spent_on(word, today).filter(|_| !word.starts_with('@'));
    if let Some(day) = words.last().and_then(|word| named(word)) {
        words.pop();
        return (words, Some(day));
    }
    match named(words[0]) {
        Some(day) => (words.split_off(1), Some(day)),
        None => (words, None),
    }
}

fn read(line: &Line<'_>, words: &[&str], day: Option<Date>, context: Context<'_>) -> Read {
    let parts = split_at_commas(words, context.known);
    let Some((first, others)) = parts.split_first() else { return Read::SomethingElse };
    let is_a_plan = line.month.is_some() || line.is_undated || line.last_day.is_some();
    let context = Context { planned: day.unwrap_or(context.planned), ..context };
    let mut read = Vec::new();
    match read_part(first, context, !others.is_empty()) {
        None => return Read::SomethingElse,
        Some(_) if is_a_plan && !others.is_empty() => return Read::SomethingElse,
        Some(Err(reason)) => return Read::Refused(reason),
        Some(Ok(part)) => read.push(part),
    }
    let mut unknown = None;
    for part in others {
        match read_part(part, context, true) {
            Some(Err(reason)) => return Read::Refused(reason),
            Some(Ok(part)) => read.push(part),
            None => {
                let is_a_unit = |word: &&str| is_one_of(word, UNITS);
                let looks_like_a_value = matches!(part.as_slice(), [_, value] if number(value).is_some())
                    || matches!(part.as_slice(), [_, value, unit] if number(value).is_some() && is_a_unit(unit));
                if !looks_like_a_value {
                    return Read::SomethingElse;
                }
                unknown.get_or_insert(part[0]);
            }
        }
    }
    match unknown {
        Some(word) => Read::Refused(format!(
            "{word} is not known here. Leave it out, or add it with O on the page Health"
        )),
        None => Read::Measured(read),
    }
}

pub(super) fn refusal(line: &Line<'_>, context: Context<'_>) -> Option<String> {
    let (words, day) = without_a_past_day(line, context.today);
    match read(line, &words, day, context) {
        Read::Refused(reason) => Some(reason),
        Read::SomethingElse | Read::Measured(_) => None,
    }
}

pub(super) fn measure(line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let (words, day) = without_a_past_day(line, context.today);
    let Read::Measured(read) = read(line, &words, day, context) else { return None };
    let day = day.unwrap_or(context.happened());
    let mut changes: Vec<Change> = Vec::new();
    let (mut parts, mut notes, mut told, mut alarm) = (Vec::new(), Vec::new(), Vec::new(), None);
    for one in read {
        for Value { name, value, unit } in one.values {
            let mut fields = fields! { "name": name, "day": day, "value": value };
            if !unit.is_empty() {
                fields.extend(fields! { "unit": unit });
            }
            let change = Change::create("measure", fields);
            changes.retain(|known| known.reference() != change.reference());
            changes.push(change);
        }
        parts.push(Part::new(one.told.clone()));
        parts.extend(one.warning.map(Part::missing));
        told.push(one.told);
        notes.extend(one.notes);
        alarm = alarm.or(one.alarm);
    }
    if let Some(before) = pressure_of_the_day(&changes, day, context.known) {
        parts.push(Part::missing(format!("replaces {before}")));
        notes.push(format!("Replaces {before}. Type both in one line for their mean"));
    }
    let count = told.len();
    let summary = told.join(", ");
    Some(Capture {
        kind: CaptureKind::Measure,
        summary,
        parts,
        when: Some(day),
        last_day: None,
        repeats: false,
        count,
        changes,
        notes,
        alarm,
    })
}

fn pressure_of_the_day(changes: &[Change], day: Date, known: &Known) -> Option<String> {
    let reference = format!("{PRESSURE_UPPER}/{day}");
    changes.iter().find(|change| change.reference().as_deref() == Some(reference.as_str()))?;
    let of = |name: &str| known.measures.get(name).filter(|known| known.day == Some(day))?.latest;
    Some(format!("{}/{}", trimmed(of(PRESSURE_UPPER)?), trimmed(of(PRESSURE_LOWER)?)))
}

pub(super) fn target(rest: &[&str], known: &Known) -> Option<Capture> {
    let (name, value, unit) = measured_value(rest, known)?;
    let summary = format!("{} {}", title_of(&name), told(&name, value, &unit));
    let change = Change::create("target", fields! { "name": name, "value": value, "unit": unit });
    Some(Capture::one(CaptureKind::Target, summary, None, change))
}

#[cfg(test)]
mod tests {
    use crate::capture::{Capture, CaptureKind, Known, KnownMeasure, Used, parse, refusal};
    use crate::event::Change;
    use jiff::civil::{Date, date};

    const TODAY: Date = date(2026, 12, 29);

    fn read_with(input: &str, known: &Known) -> Option<Capture> {
        parse(input, TODAY, known)
    }

    fn values(capture: &Capture) -> Vec<(String, f64)> {
        let value = |change: &Change| match change {
            Change::Set { fields, .. } => (change.reference().unwrap(), fields["value"].as_f64().unwrap()),
            Change::Drop { .. } => panic!("a measure is only set"),
        };
        capture.changes.iter().map(value).collect()
    }

    fn measured(input: &str) -> Vec<(String, f64)> {
        let capture = read_with(input, &Known::default()).unwrap_or_else(|| panic!("{input} was refused"));
        assert_eq!(capture.kind, CaptureKind::Measure, "{input}");
        values(&capture)
    }

    fn on(day: &str, values: &[(&str, f64)]) -> Vec<(String, f64)> {
        values.iter().map(|(name, value)| (format!("{name}/{day}"), *value)).collect()
    }

    #[test]
    fn values_come_in_any_order_with_comma_or_dot() {
        for input in [
            "weight 83.15, fat 19.7, muscle 36.7",
            "weight 83.15 fat 19.7 muscle 36.7",
            "Weight 83,15 kg, body-fat 19,7%, muscle 36,7 kg",
            "вес 83,15, жир 19,7, мышцы 36,7",
            "Вес 83,15 жир 19,7% мышцы 36,7кг",
            "вес 83,15,жир 19,7,мышцы 36,7",
            "вес 83,15; жир 19,7; мышцы 36,7",
        ] {
            let wanted = on("2026-12-29", &[("weight", 83.15), ("body-fat", 19.7), ("muscle", 36.7)]);
            assert_eq!(measured(input), wanted, "{input}");
        }
        let turned = on("2026-12-29", &[("body-fat", 19.7), ("muscle", 36.7), ("weight", 83.15)]);
        assert_eq!(measured("fat 19,7 muscle 36,7 weight 83,15"), turned);
    }

    #[test]
    fn russian_weight_is_not_an_expense() {
        for input in ["вес 83,15", "вес 83.15", "Вес 83,15 кг", "вес 83,15кг", "сегодня вес 83,15"]
        {
            assert_eq!(measured(input), on("2026-12-29", &[("weight", 83.15)]), "{input}");
        }
        for input in ["вчера вес 83,15", "вес 83,15 вчера", "weight 83.15 yesterday"] {
            assert_eq!(measured(input), on("2026-12-28", &[("weight", 83.15)]), "{input}");
        }
        let both = on("2026-12-28", &[("weight", 83.4), ("body-fat", 19.9)]);
        assert_eq!(measured("вес 83,4 жир 19,9 вчера"), both);
        let mut known = Known::default();
        let used = Used { times: 1, was_spent: true, ..Used::default() };
        known.spending.insert("вес".to_owned(), used);
        assert_eq!(read_with("вес 83,15", &known).unwrap().kind, CaptureKind::Measure);
    }

    #[test]
    fn ordinary_expenses_and_tasks_do_not_change() {
        let known = Known::default();
        for (input, kind) in [
            ("грудь 12,50", CaptureKind::Expense),
            ("бедра 4,99", CaptureKind::Expense),
            ("куриная грудь 7,50", CaptureKind::Expense),
            ("такси 83,15", CaptureKind::Expense),
            ("весы 83,15", CaptureKind::Expense),
            ("Lose weight 5 kg, buy fat 2 l", CaptureKind::Task),
            ("Weight training, 5 sets", CaptureKind::Task),
            ("Sleep early", CaptureKind::Task),
            ("Strength training 40 min", CaptureKind::Task),
            ("Strength 40 tomorrow", CaptureKind::Task),
            ("Strength 3x10", CaptureKind::Task),
            ("Strength 40 every day", CaptureKind::Task),
            ("Pressure cooker 80 usd", CaptureKind::Expense),
            ("давление 2.2 бар", CaptureKind::Task),
            ("Давление в шинах", CaptureKind::Task),
            ("Steps for the launch", CaptureKind::Task),
            ("Weight 80 kg, then call Anna", CaptureKind::Task),
        ] {
            let read = read_with(input, &known).unwrap_or_else(|| panic!("{input} was refused"));
            assert_eq!(read.kind, kind, "{input}");
        }
    }

    #[test]
    fn a_word_bought_before_is_still_bought() {
        let mut known = Known::default();
        let used = Used { times: 1, was_spent: true, ..Used::default() };
        known.spending.insert("жир".to_owned(), used);
        assert_eq!(read_with("жир 4,50", &known).unwrap().kind, CaptureKind::Expense);
        assert_eq!(read_with("жир 19,7", &known).unwrap().kind, CaptureKind::Measure);
    }

    #[test]
    fn one_unknown_part_saves_nothing() {
        for (input, reason) in [
            ("weight 83.15, fat 19.7, visceral 8", "visceral is not known"),
            ("weight 83.15, fat 16.4 kg", "Body fat is counted in %. Your scale shows both"),
            ("fat 16.4 kg", "Body fat is counted in %"),
            ("weight 8315", "Weight 8 315 kg is hard to believe. Type 20 to 400"),
            ("weight 83.15, fat 197", "Body fat 197 % is hard to believe"),
            ("pressure 79/124", "The upper number comes first"),
            ("pressure 124", "Type both numbers"),
            ("watch-sleep 400", "comes from the watch"),
        ] {
            assert_eq!(read_with(input, &Known::default()), None, "{input}");
            let refused = refusal(input, TODAY, &Known::default()).unwrap_or_default();
            assert!(refused.contains(reason), "{input}: {refused}");
        }
    }

    #[test]
    fn a_jump_in_muscle_is_asked_about() {
        let mut known = Known::default();
        let muscle = KnownMeasure { unit: Some("kg".to_owned()), latest: Some(36.7), day: None };
        known.measures.insert("muscle".to_owned(), muscle);
        let jump = read_with("weight 83, muscle 58.2", &known).unwrap();
        assert!(jump.parts.iter().any(|part| part.is_missing && part.text == "last time 36.7"));
        assert_eq!(jump.notes.len(), 1);
        assert!(read_with("muscle 37.4", &known).unwrap().notes.is_empty());
    }

    #[test]
    fn pressure_is_two_numbers_and_the_mean_of_a_line() {
        let saved = |upper, lower| on("2026-12-29", &[("pressure-upper", upper), ("pressure-lower", lower)]);
        for input in [
            "pressure 128/82",
            "cardio pressure 128/82",
            "давление 128/82",
            "давление 128 на 82",
            "bp 128/82 mmHg",
        ] {
            assert_eq!(measured(input), saved(128.0, 82.0), "{input}");
        }
        assert_eq!(measured("pressure 128/82 124/80"), saved(126.0, 81.0));
        let mut line = saved(128.0, 82.0);
        line.extend(on("2026-12-29", &[("pulse", 58.0)]));
        assert_eq!(measured("давление 128/82, пульс 58"), line);
    }

    #[test]
    fn very_high_pressure_is_told_before_the_mean() {
        let alarm = |input: &str| read_with(input, &Known::default()).unwrap().alarm;
        assert_eq!(alarm("pressure 184/100 140/90").unwrap().title(), "184/100 is very high");
        assert!(alarm("pressure 150/121").is_some());
        assert_eq!(alarm("pressure 180/120"), None);
    }

    #[test]
    fn a_second_pressure_of_the_day_says_what_it_replaces() {
        let mut known = Known::default();
        for (name, value) in [("pressure-upper", 128.0), ("pressure-lower", 82.0)] {
            let measure = KnownMeasure { unit: None, latest: Some(value), day: Some(TODAY) };
            known.measures.insert(name.to_owned(), measure);
        }
        let notes = |input: &str| read_with(input, &known).unwrap().notes;
        assert_eq!(notes("pressure 120/80"), ["Replaces 128/82. Type both in one line for their mean"]);
        assert!(notes("pressure 120/80 yesterday").is_empty());
    }

    #[test]
    fn sleep_is_a_length_or_two_times() {
        let slept = |minutes| on("2026-12-29", &[("sleep", minutes)]);
        for (input, minutes) in [
            ("sleep 7", 420.0),
            ("sleep 7.5", 450.0),
            ("sleep 7h 10m", 430.0),
            ("сон 7ч", 420.0),
            ("сон 7 часов 10 минут", 430.0),
            ("sleep 7:10", 430.0),
            ("sleep 430", 430.0),
            ("sleep 430 min", 430.0),
        ] {
            assert_eq!(measured(input), slept(minutes), "{input}");
        }
    }

    #[test]
    fn sleep_over_midnight_belongs_to_the_day_of_waking() {
        let night = |minutes, start, end| {
            on("2026-12-29", &[("sleep", minutes), ("sleep-start", start), ("sleep-end", end)])
        };
        assert_eq!(measured("sleep 23:30-7:05"), night(455.0, -30.0, 425.0));
        assert_eq!(measured("сон 0:30-8:00"), night(450.0, 30.0, 480.0));
        assert_eq!(measured("sleep 23:30 to 7:05"), night(455.0, -30.0, 425.0));
        let told = read_with("sleep 23:30-7:05", &Known::default()).unwrap().summary;
        assert_eq!(told, "Sleep 7h 35m in bed, 23:30 to 7:05");
    }

    #[test]
    fn minutes_steps_and_pulse_are_whole_numbers() {
        for (input, name, value) in [
            ("strength 40", "strength", 40.0),
            ("силовая 40 мин", "strength", 40.0),
            ("strength 1h20m", "strength", 80.0),
            ("cardio 30", "cardio", 30.0),
            ("steps 9000", "steps", 9000.0),
            ("шаги 9000", "steps", 9000.0),
            ("pulse 58", "pulse", 58.0),
            ("ldl 3.1", "ldl", 3.1),
        ] {
            assert_eq!(measured(input), on("2026-12-29", &[(name, value)]), "{input}");
        }
        assert_eq!(read_with("steps 9.50", &Known::default()).unwrap().kind, CaptureKind::Expense);
    }

    #[test]
    fn an_own_goal_named_strength_keeps_its_unit() {
        let mut known = Known::default();
        let own = KnownMeasure { unit: Some("%".to_owned()), latest: Some(40.0), day: None };
        known.measures.insert("strength".to_owned(), own);
        let capture = read_with("strength 45", &known).unwrap();
        let Change::Set { fields, .. } = &capture.changes[0] else { panic!("it is set") };
        assert_eq!((fields["value"].as_f64(), fields["unit"].as_str()), (Some(45.0), Some("%")));
    }

    #[test]
    fn three_values_of_a_scale_are_one_capture() {
        let capture = read_with("weight 83.15, fat 19.7, muscle 36.7", &Known::default()).unwrap();
        assert_eq!((capture.count, capture.parts.len()), (3, 3));
        let told = "3 measurements: Weight 83.15 kg, Body fat 19.7 %, Muscle 36.7 kg, today";
        assert_eq!(capture.told(TODAY), told);
    }
}
