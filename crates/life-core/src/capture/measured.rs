use super::task::span;
use super::{
    Capture, CaptureKind, Context, Known, LONGEST_MISTYPED_UNIT, Line, NEVER_A_UNIT, Part, RUSSIAN_UNITS,
    UNITS, dated_before, dated_of_spending, is_known_currency, number, spent_on, trimmed,
};
use crate::event::{Change, json};
use crate::fields;
use crate::health::{Alarm, unbelievable};
use crate::schema::{minutes_from_text, slug};
use crate::tracked::{has_an_own_aim, title_of_thing};
use crate::vital::{
    Gathered, MUSCLE, PRESSURE, PRESSURE_LOWER, PRESSURE_UPPER, READINGS, SLEEP, SLEEP_END, SLEEP_START,
    STEPS, Source, Vital, WEIGHT, clock_of, converted_for, is_from_the_watch, length_of, title_in, title_of,
    told,
};
use jiff::civil::{Date, Time};

const PRESSURE_WORDS: &[&str] = &["pressure", "bp", "давление"];
const BARE_WORDS: &[&str] =
    &["waist", "neck", "hips", "chest", "arm", "thigh", "height", "bodyfat", "body-fat"];
const BETWEEN_PRESSURES: &[&str] = &["на", "over", "/"];
const BETWEEN_TIMES: &[&str] = &["to", "till", "until", "до", "-", "–"];
const BEFORE_TIMES: &[&str] = &["from", "с"];
const PRESSURE_UNITS: &[&str] = &["mmhg", "мм"];
const HOURS_IN_WORDS: &[&str] = &["часов", "часа", "час", "ч"];
const MINUTES_IN_WORDS: &[&str] = &["минуты", "минут", "мин", "м"];
const DAYS_BEFORE: &[&str] = &["yesterday", "вчера"];
const GOES_ON: &[&str] =
    &["at", "by", "in", "on", "for", "to", "and", "or", "в", "к", "на", "за", "до", "от", "и", "с", "по"];
const LEAST_BARE_MINUTES_ASLEEP: f64 = 60.0;
const LONGEST_NAP: f64 = 3.0 * 60.0;
const MOST_MINUTES_ASLEEP: f64 = 16.0 * 60.0;
const MOST_WORDS_OF_A_LENGTH: usize = 4;
const LARGEST_USUAL_STEP: f64 = 0.15;
const LEAST_UPPER_PRESSURE: f64 = 50.0;
const LEAST_LOWER_PRESSURE: f64 = 20.0;
const MINUTES_OF_A_DAY: f64 = 1440.0;
const LETTERS_OF_THOUSANDS: usize = 3;
const BOTH_NUMBERS: &str = "Type both numbers, like pressure 124/79";
const BOTH_TIMES: &str = "Type both times, like sleep 23:30-7:05, or how long: sleep 7h";
const NOT_OVER_YET: &str = "This sleep is not over yet. Type it after you wake";

#[derive(Clone, Debug, PartialEq)]
struct Value {
    name: String,
    value: f64,
    unit: String,
    readings: Vec<f64>,
}

impl Value {
    fn one(name: &str, value: f64, unit: &str) -> Self {
        Self { name: name.to_owned(), value, unit: unit.to_owned(), readings: vec![value] }
    }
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Trust {
    Units,
    BareNumbers,
}

pub fn is_a_body_word(word: &str) -> bool {
    let word = word.to_lowercase();
    Vital::typed(&word).is_some() || PRESSURE_WORDS.contains(&word.as_str())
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

fn count_of(text: &str) -> Option<f64> {
    let groups: Vec<&str> = text.split([',', '.', '\u{a0}']).collect();
    let is_digits = |group: &&str| !group.is_empty() && group.bytes().all(|byte| byte.is_ascii_digit());
    let (first, others) = groups.split_first()?;
    let is_grouped = !others.is_empty()
        && first.len() <= LETTERS_OF_THOUSANDS
        && !first.starts_with('0')
        && others.iter().all(|group| group.len() == LETTERS_OF_THOUSANDS);
    if groups.iter().all(is_digits) && is_grouped {
        return groups.concat().parse().ok();
    }
    number(text).filter(|value| value.fract() == 0.0)
}

fn without_digits(value: &str) -> (&str, &str) {
    let digits = value.trim_end_matches(|character: char| character.is_alphabetic() || character == '%');
    value.split_at(digits.len())
}

pub(super) fn measured_value(words: &[&str], known: &Known) -> Option<(String, f64, String)> {
    let (word, value, unit) = match words {
        [word, value] => (word, value, None),
        [word, value, unit] => (word, value, Some(*unit)),
        _ => return None,
    };
    let (name, usual) = known_measure(word, known)?;
    let (digits, attached) = without_digits(value);
    let unit = match (attached, unit) {
        ("", None) => usual.clone(),
        ("", Some(unit)) | (unit, None) => unit_named(&name, unit, &usual)?,
        _ => return None,
    };
    let is_counted = vital_counted_in(&name, &usual).is_some_and(|vital| vital.is_a_count());
    let value = if is_counted { count_of(digits)? } else { number(digits)? };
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
    if vital_counted_in(name, usual).is_some_and(|vital| vital.words_of_the_unit.contains(&lower.as_str())) {
        return Some(usual.to_owned());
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
            if names_a_measure(piece) && has_a_number(last) && !ends_with_its_unit(last, piece) {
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

fn ends_with_its_unit(part: &[&str], word: &str) -> bool {
    let [first, _] = part else { return false };
    let word = word.to_lowercase();
    Vital::typed(&first.to_lowercase()).is_some_and(|vital| {
        vital.is_a_count() && (vital.unit == word || vital.words_of_the_unit.contains(&word.as_str()))
    })
}

fn is_a_unit(word: &str) -> bool {
    let word = word.to_lowercase();
    let word = word.as_str();
    UNITS.contains(&word)
        || NEVER_A_UNIT.contains(&word)
        || RUSSIAN_UNITS.iter().any(|(russian, _)| *russian == word)
        || PRESSURE_UNITS.contains(&word)
        || HOURS_IN_WORDS.contains(&word)
        || MINUTES_IN_WORDS.contains(&word)
}

fn before_an_unknown_word<'a>(part: &[&'a str]) -> (Vec<&'a str>, Option<&'a str>) {
    let is_unknown = |pair: &[&str]| {
        let [word, value] = pair else { return false };
        let is_a_word = word.chars().all(char::is_alphabetic) && !is_a_unit(word) && !is_known_currency(word);
        is_a_word && !is_one_of(word, GOES_ON) && number(without_digits(value).0).is_some()
    };
    let at = part.windows(2).skip(2).position(is_unknown).map(|at| at + 2);
    match at {
        Some(at) => (part[..at].to_vec(), Some(part[at])),
        None => (part.to_vec(), None),
    }
}

fn is_one_of(word: &str, wanted: &[&str]) -> bool {
    wanted.contains(&word.to_lowercase().as_str())
}

fn starts_with_a_digit(word: &str) -> bool {
    word.starts_with(|letter: char| letter.is_ascii_digit())
}

fn names_its_unit(part: &[&str], known: &Known) -> bool {
    let has_a_unit =
        matches!(part, [_, _, _]) || matches!(part, [_, value] if !without_digits(value).1.is_empty());
    has_a_unit && measured_value(part, known).is_some()
}

fn takes_a_bare_number(word: &str, name: &str, known: &Known) -> bool {
    name == WEIGHT
        || BARE_WORDS.contains(&slug(word).as_str())
        || known.measures.get(name).is_some_and(|measure| measure.has_goal)
}

fn read_part(
    part: &[&str],
    context: Context<'_>,
    trust: Trust,
    is_among_others: bool,
) -> Option<Result<Told, String>> {
    let known = context.known;
    let (word, rest) = part.split_first()?;
    let is_a_pair = || rest.iter().any(|value| value.contains('/'));
    if is_one_of(word, PRESSURE_WORDS) && (is_a_pair() || !known.measures.contains_key(&slug(word))) {
        return pressure(rest, trust);
    }
    if is_from_the_watch(&slug(word)) && Vital::named(&slug(word)).is_some() && !rest.is_empty() {
        let title = title_of(&slug(word));
        return Some(Err(format!("{title} of the watch comes from the watch. Type your own without watch-")));
    }
    let (name, usual) = known_measure(word, known)?;
    let vital = vital_counted_in(&name, &usual);
    let is_bare = trust == Trust::BareNumbers || takes_a_bare_number(word, &name, known);
    if vital.is_some_and(Vital::is_time_spent) {
        let trust = if is_bare { Trust::BareNumbers } else { trust };
        return time_spent(&name, &usual, rest, context, trust);
    }
    let grouped;
    let part = match part {
        [word, thousands, hundreds, unit @ ..]
            if name == STEPS && hundreds.len() == LETTERS_OF_THOUSANDS && starts_with_a_digit(hundreds) =>
        {
            grouped = format!("{thousands}\u{a0}{hundreds}");
            [&[*word, grouped.as_str()], unit].concat()
        }
        _ => part.to_vec(),
    };
    let part = part.as_slice();
    if vital.is_some() && !is_bare && !names_its_unit(part, known) {
        return None;
    }
    if vital.is_some_and(Vital::is_a_count) {
        count_of(without_digits(part.get(1)?).0)?;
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
        Told { told: format!("{} {}", title_in(&name, &unit), told(&name, value, &unit)), ..Told::default() };
    let before = known.measures.get(&name).filter(|measure| name == MUSCLE && measure.day.is_some());
    let latest = before.and_then(|measure| measure.latest);
    if let Some(latest) = latest.filter(|latest| (value - latest).abs() > latest * LARGEST_USUAL_STEP) {
        one.warning = Some(format!("last time {}", trimmed(latest)));
        one.notes.push(format!(
            "Muscle was {} last time. Scales show muscle and skeletal muscle: take the same line as before",
            trimmed(latest)
        ));
    }
    one.values.push(Value::one(&name, value, &unit));
    Some(Ok(one))
}

fn in_another_unit(part: &[&str], name: &str, usual: &str, is_told: bool) -> Option<String> {
    let [_, value, unit @ ..] = part else { return None };
    let (digits, attached) = without_digits(value);
    let unit = format!("{attached}{}", unit.concat());
    let is_a_unit = is_one_of(&unit, UNITS) || RUSSIAN_UNITS.iter().any(|(russian, _)| *russian == unit);
    let both = if matches!(usual, "%" | "kg") { ". Your scale shows both" } else { "" };
    (is_told && is_a_unit && number(digits).is_some())
        .then(|| format!("{} is counted in {usual}{both}", title_of(name)))
}

fn readings_of(rest: &[&str], trust: Trust) -> Option<Vec<(f64, f64)>> {
    let mut readings: Vec<(f64, f64)> = Vec::new();
    let mut words = rest;
    while let [word, after @ ..] = words {
        let (upper, lower, left) = match (word.split_once('/'), after) {
            (Some((upper, lower)), _) => (upper, lower, after),
            (None, _) if trust == Trust::Units => return None,
            (None, [between, lower, left @ ..]) if is_one_of(between, BETWEEN_PRESSURES) => {
                (*word, *lower, left)
            }
            (None, [lower, left @ ..]) => (*word, *lower, left),
            (None, []) => return None,
        };
        readings.push((number(upper)?, number(lower)?));
        words = left;
    }
    (!readings.is_empty()).then_some(readings)
}

fn pressure(rest: &[&str], trust: Trust) -> Option<Result<Told, String>> {
    let rest = match rest {
        [rest @ .., unit] if is_one_of(unit, PRESSURE_UNITS) => rest,
        _ => rest,
    };
    let Some(readings) = readings_of(rest, trust) else {
        let is_one_number = matches!(rest, [one] if number(one).is_some());
        return (trust == Trust::BareNumbers && is_one_number).then(|| Err(BOTH_NUMBERS.to_owned()));
    };
    let is_too_low = |(upper, lower): &(f64, f64)| {
        upper.max(*lower) < LEAST_UPPER_PRESSURE || upper.min(*lower) < LEAST_LOWER_PRESSURE
    };
    if readings.iter().any(is_too_low) {
        let (upper, lower) = readings[0];
        let is_in_tens = upper.max(lower) <= LEAST_UPPER_PRESSURE / 2.0;
        let meant =
            if is_in_tens { format!("{}/{}", upper * 10.0, lower * 10.0) } else { "124/79".to_owned() };
        return (trust == Trust::BareNumbers)
            .then(|| Err(format!("Type both numbers in full, like pressure {meant}")));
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
    let value = |name: &str, of: fn(&(f64, f64)) -> f64| {
        let readings: Vec<f64> = readings.iter().map(of).collect();
        let value = Gathered::Mean.of(&readings);
        Value { name: name.to_owned(), value, unit: "mmHg".to_owned(), readings }
    };
    let values = vec![value(PRESSURE_UPPER, |one| one.0), value(PRESSURE_LOWER, |one| one.1)];
    let pair = |(upper, lower): (f64, f64)| format!("{}/{}", trimmed(upper), trimmed(lower));
    let mean = pair((values[0].value, values[1].value));
    let highest =
        readings.iter().copied().max_by(|one, other| Alarm::rank(*one).total_cmp(&Alarm::rank(*other)));
    let told = match highest.filter(|_| readings.len() > 1) {
        Some(highest) => {
            format!("Pressure {mean}, the mean of {}, highest {}", readings.len(), pair(highest))
        }
        None => format!("Pressure {mean}"),
    };
    let alarm = highest.and_then(|(upper, lower)| Alarm::of(upper, lower));
    Some(Ok(Told { values, told, alarm, ..Told::default() }))
}

fn time_spent(
    name: &str,
    usual: &str,
    rest: &[&str],
    context: Context<'_>,
    trust: Trust,
) -> Option<Result<Told, String>> {
    if rest.is_empty() || rest.len() > MOST_WORDS_OF_A_LENGTH + 1 || is_a_plan(context) {
        return None;
    }
    let is_free = trust == Trust::BareNumbers;
    let refused = |reason: &str| is_free.then(|| Err(reason.to_owned()));
    let counted = |minutes: f64| {
        let is_in_hours = usual != "min" && converted_for(name, minutes, "min", usual).is_some();
        let value = converted_for(name, minutes, "min", usual).unwrap_or(minutes);
        Value::one(name, value, if is_in_hours { usual } else { "min" })
    };
    let title = title_of(name);
    if name == SLEEP
        && let Some((start, length)) = night(rest, trust)
    {
        let end = start + length;
        let now = context.now().filter(|_| context.planned == context.today);
        if now.is_some_and(|now| end > now) {
            return refused(NOT_OVER_YET);
        }
        if length > MOST_MINUTES_ASLEEP {
            return refused(BOTH_TIMES);
        }
        let told = format!("{title} {} in bed, {} to {}", length_of(length), clock_of(start), clock_of(end));
        let values =
            vec![counted(length), Value::one(SLEEP_START, start, "min"), Value::one(SLEEP_END, end, "min")];
        return Some(Ok(Told { values, told, ..Told::default() }));
    }
    let is_in_hours = usual != "min";
    let Some(minutes) = length(rest, name == SLEEP, is_in_hours, trust) else {
        let is_one_time = name == SLEEP
            && matches!(rest, [clock] if clock.contains(':') || number(clock).is_some())
            && starts_with_a_digit(rest[0]);
        return if is_one_time { refused(BOTH_TIMES) } else { None };
    };
    if let Some(reason) = unbelievable(name, minutes, "min") {
        return Some(Err(reason));
    }
    let told = format!("{title} {}", told(name, minutes, "min"));
    Some(Ok(Told { values: vec![counted(minutes)], told, ..Told::default() }))
}

fn is_a_plan(context: Context<'_>) -> bool {
    context.planned > context.today || context.target.is_some_and(|target| target.time.is_some())
}

fn with_a_colon(time: &str) -> String {
    let is_a_time = |(hour, minutes): &(&str, &str)| {
        matches!(hour.len(), 1 | 2) && minutes.len() == 2 && minutes.bytes().all(|byte| byte.is_ascii_digit())
    };
    match time.split_once(['.', ',']).filter(is_a_time) {
        Some((hour, minutes)) => format!("{hour}:{minutes}"),
        None => time.to_owned(),
    }
}

fn night(words: &[&str], trust: Trust) -> Option<(f64, f64)> {
    let words = match words {
        [before, rest @ ..] if is_one_of(before, BEFORE_TIMES) => rest,
        _ => words,
    };
    let joined = match words {
        [one] => (*one).to_owned(),
        [from, between, to] if is_one_of(between, BETWEEN_TIMES) => format!("{from}-{to}"),
        _ => return None,
    };
    let joined = match joined.split_once(['-', '–']).filter(|_| trust == Trust::BareNumbers) {
        Some((from, to)) => format!("{}-{}", with_a_colon(from), with_a_colon(to)),
        None => joined,
    };
    let (start, minutes) = span(&joined)?;
    let (start, length) = (start.parse::<Time>().ok()?, f64::from(minutes?));
    let start = minutes_of(start);
    let is_the_evening_before = start + length > MINUTES_OF_A_DAY;
    Some((if is_the_evening_before { start - MINUTES_OF_A_DAY } else { start }, length))
}

pub(super) fn minutes_of(time: Time) -> f64 {
    f64::from(time.hour()) * 60.0 + f64::from(time.minute())
}

fn length(words: &[&str], is_sleep: bool, is_in_hours: bool, trust: Trust) -> Option<f64> {
    if let [bare] = words
        && let Some(value) = number(bare)
    {
        let has_a_part = value.fract() != 0.0 || bare.contains([',', '.']);
        return match trust {
            Trust::Units => None,
            Trust::BareNumbers if is_in_hours || (is_sleep && value * 60.0 <= MOST_MINUTES_ASLEEP) => {
                Some((value * 60.0).round())
            }
            Trust::BareNumbers if is_sleep && value < LEAST_BARE_MINUTES_ASLEEP => None,
            Trust::BareNumbers => (!has_a_part).then_some(value),
        };
    }
    if let [clock] = words
        && let Some((hours, minutes)) = clock.split_once(':')
    {
        let is_a_length = is_sleep && trust == Trust::BareNumbers && minutes.len() == 2;
        let minutes = minutes.parse::<u32>().ok().filter(|count| is_a_length && *count < 60)?;
        let whole = f64::from(hours.parse::<u32>().ok()?) * 60.0 + f64::from(minutes);
        return Some(whole).filter(|whole| *whole <= MOST_MINUTES_ASLEEP);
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

enum Day {
    Today,
    Of(Date),
    ToCome,
}

fn with_its_day<'a>(line: &Line<'a>, context: Context<'_>) -> (Vec<&'a str>, Day) {
    let today = context.today;
    let mut words = line.words.clone();
    if let Some(day) = line.day {
        let written = line.day_word.filter(|_| day > today);
        let is_time_spent = words
            .first()
            .and_then(|word| known_measure(word, context.known))
            .is_some_and(|(name, unit)| vital_counted_in(&name, &unit).is_some_and(Vital::is_time_spent));
        let past = written.and_then(|word| match is_time_spent {
            true => dated_of_spending(word, today),
            false => dated_before(word, today),
        });
        let day = past.unwrap_or(day);
        return (words, if day > today { Day::ToCome } else { Day::Of(day) });
    }
    if words.len() < 3 {
        return (words, Day::Today);
    }
    let bare = |word: &str| word.trim_end_matches([',', ';']).to_lowercase();
    let is_named = |word: &str| spent_on(word, today).is_some() && !word.starts_with('@');
    let at = [words.len() - 1, 0].into_iter().find(|at| is_named(words[*at]));
    let at = at.or_else(|| words.iter().position(|word| DAYS_BEFORE.contains(&bare(word).as_str())));
    let Some(at) = at else { return (words, Day::Today) };
    let day = spent_on(&bare(words[at]), today);
    let ends_a_part = words[at].ends_with([',', ';']);
    words.remove(at);
    if ends_a_part && at < words.len() && !is_a_body_word(words[at]) {
        return (line.words.clone(), Day::Today);
    }
    (words, day.map_or(Day::Today, Day::Of))
}

fn read(line: &Line<'_>, context: Context<'_>) -> (Read, Date) {
    let (words, day) = with_its_day(line, context);
    let happened = match day {
        Day::Of(day) => day,
        Day::Today | Day::ToCome => context.happened(),
    };
    let is_ahead = matches!(day, Day::ToCome);
    let planned = match day {
        Day::Of(day) => day,
        Day::ToCome => line.day.unwrap_or(context.planned),
        Day::Today => context.planned,
    };
    let context = Context { planned, ..context };
    (read_words(line, &words, context, is_ahead), happened)
}

fn read_words(line: &Line<'_>, words: &[&str], context: Context<'_>, is_ahead: bool) -> Read {
    let known = context.known;
    let parts = split_at_commas(words, known);
    let Some((first, others)) = parts.split_first() else { return Read::SomethingElse };
    let is_weight = known_measure(first[0], known).is_some_and(|(name, _)| name == WEIGHT)
        && first.get(1).is_some_and(|value| starts_with_a_digit(value));
    let is_told = is_weight || context.is_about_health();
    let mut trust = if is_told { Trust::BareNumbers } else { Trust::Units };
    let is_a_plan = line.month.is_some() || line.is_undated || line.last_day.is_some();
    let mut unknown: Option<&str> = None;
    let mut parts = Vec::new();
    for part in std::iter::once(first).chain(others) {
        let (kept, word) = if is_told { before_an_unknown_word(part) } else { (part.clone(), None) };
        unknown = unknown.or(word);
        parts.push(kept);
    }
    let (first, others) = (&parts[0], &parts[1..]);
    let mut read = Vec::new();
    match read_part(first, context, trust, !others.is_empty()) {
        None => return Read::SomethingElse,
        Some(_) if is_a_plan && !others.is_empty() => return Read::SomethingElse,
        Some(Err(reason)) => return Read::Refused(reason),
        Some(Ok(_)) if is_ahead => {
            let is_bare = is_told || is_one_of(first[0], BARE_WORDS);
            return match is_bare {
                true => Read::Refused("A value of the body is from today or a day before it".to_owned()),
                false => Read::SomethingElse,
            };
        }
        Some(Ok(part)) => read.push(part),
    }
    let is_pressure = is_one_of(first[0], PRESSURE_WORDS);
    if is_pressure {
        trust = Trust::BareNumbers;
    }
    for part in others {
        match read_part(part, context, trust, true) {
            Some(Err(reason)) => return Read::Refused(reason),
            Some(Ok(part)) => read.push(part),
            None => {
                let has_a_unit = |word: &&str| is_one_of(word, UNITS);
                let looks_like_a_value = matches!(part.as_slice(), [_, value] if number(value).is_some())
                    || matches!(part.as_slice(), [_, value, unit] if number(value).is_some() && has_a_unit(unit));
                if !looks_like_a_value || !(is_told || is_pressure) {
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
    if let [command, rest @ ..] = line.words.as_slice()
        && command.eq_ignore_ascii_case("target")
    {
        return aim_of_its_own(rest, context.known);
    }
    match read(line, context).0 {
        Read::Refused(reason) => Some(reason),
        Read::SomethingElse | Read::Measured(_) => None,
    }
}

#[derive(Default)]
struct DayOfValues {
    values: Vec<(String, String, Vec<f64>, f64)>,
}

impl DayOfValues {
    fn readings(&self, name: &str) -> Option<&[f64]> {
        self.values.iter().find(|(known, ..)| known == name).map(|(_, _, readings, _)| readings.as_slice())
    }

    fn put(&mut self, name: &str, unit: &str, readings: Vec<f64>, value: f64) {
        self.values.retain(|(known, ..)| known != name);
        self.values.push((name.to_owned(), unit.to_owned(), readings, value));
    }
}

fn day_in_words(day: Date, today: Date) -> String {
    match day {
        day if day == today => "today".to_owned(),
        day if today.yesterday().is_ok_and(|yesterday| day == yesterday) => "yesterday".to_owned(),
        day => day.strftime("on %-d %B").to_string(),
    }
}

fn beside_the_values_before(
    one: &Told,
    before: &[f64],
    is_the_same: bool,
    when: &str,
) -> Option<(String, String)> {
    let Value { name, readings: new, unit, value } = one.values.first()?;
    let all = || before.iter().chain(new).copied().collect::<Vec<f64>>();
    let again = "The same was typed before. If that was a slip, undo takes it back";
    match Gathered::by(name, unit) {
        _ if before.is_empty() => None,
        Gathered::Sum => {
            let sum = told(name, Gathered::Sum.of(&all()), unit);
            let each = all().iter().map(|value| trimmed(*value)).collect::<Vec<_>>().join(" + ");
            let note = format!("{} {when}: {each} = {sum}", title_in(name, unit));
            let note = if is_the_same { format!("{note}. {again}") } else { note };
            Some((format!("{sum} {when}"), note))
        }
        Gathered::Mean => {
            let count = all().len();
            let note = format!("{count} readings {when}, all count");
            let note = if is_the_same { format!("{note}. {again}") } else { note };
            Some((format!("{count} readings {when}"), note))
        }
        Gathered::Last if is_the_same => {
            Some((format!("the same as {when}"), "The same value was there already".to_owned()))
        }
        Gathered::Last => {
            let was = told(name, *before.last()?, unit);
            let whole = before.last()? + value;
            let nap =
                (name == SLEEP && unit == "min" && *value <= LONGEST_NAP && whole <= MOST_MINUTES_ASLEEP)
                    .then(|| format!(". Was it a nap? Type both together: sleep {}", length_of(whole)));
            Some((format!("replaces {was}"), format!("Replaces {was} {when}{}", nap.unwrap_or_default())))
        }
    }
}

pub(super) fn measure(line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let (Read::Measured(read), day) = read(line, context) else { return None };
    let known = context.known;
    let saved = |name: &str| known.readings_on(name, day).unwrap_or_default();
    let is_new = !context.target.is_some_and(|target| target.is_corrected);
    let mut of_the_day = DayOfValues::default();
    let (mut parts, mut notes, mut told, mut alarm) = (Vec::new(), Vec::new(), Vec::new(), None);
    let when = day_in_words(day, context.today);
    for mut one in read {
        let of_name = |name: &str| match of_the_day.readings(name) {
            Some(readings) => readings.to_vec(),
            None if is_new => saved(name).to_vec(),
            None => Vec::new(),
        };
        let first = one.values.first().map(|first| first.name.clone()).unwrap_or_default();
        let before = if first == PRESSURE_UPPER && of_name(PRESSURE_LOWER).len() != of_name(&first).len() {
            Vec::new()
        } else {
            of_name(&first)
        };
        let is_the_same = one
            .values
            .iter()
            .all(|value| value.readings.len() == 1 && of_name(&value.name).last() == Some(&value.value));
        if let Some((part, note)) = beside_the_values_before(&one, &before, is_the_same, &when) {
            parts.push(Part::new(one.told.clone()));
            parts.push(Part::missing(part));
            notes.push(note);
        } else {
            parts.push(Part::new(one.told.clone()));
        }
        let has_times = one.values.len() > 1;
        let values: Vec<_> = one
            .values
            .drain(..)
            .map(|value| {
                let gathered = Gathered::by(&value.name, &value.unit);
                let before = if before.is_empty() { Vec::new() } else { of_name(&value.name) };
                let readings = match gathered {
                    Gathered::Last => value.readings,
                    Gathered::Sum | Gathered::Mean => [before, value.readings].concat(),
                };
                let whole = gathered.of(&readings);
                (value.name, value.unit, readings, whole)
            })
            .collect();
        for (name, unit, readings, value) in values {
            of_the_day.put(&name, &unit, readings, value);
        }
        if first == SLEEP && !has_times {
            of_the_day.values.retain(|(name, ..)| name != SLEEP_START && name != SLEEP_END);
        }
        parts.extend(one.warning.map(Part::missing));
        told.push((first, one.told));
        notes.extend(one.notes);
        alarm = alarm.or(one.alarm).filter(|_| day == context.today);
    }
    let mut changes: Vec<Change> = Vec::new();
    for (name, unit, readings, value) in &of_the_day.values {
        let mut fields = fields! { "name": name, "day": day, "value": value };
        if !unit.is_empty() {
            fields.extend(fields! { "unit": unit });
        }
        if readings.len() > 1 {
            fields.insert(READINGS.to_owned(), json!(readings));
        } else if saved(name).len() > 1 {
            fields.insert(READINGS.to_owned(), json!(null));
        }
        changes.push(Change::create("measure", fields));
    }
    let is_written = |name: &str| of_the_day.readings(name).is_some();
    if is_written(SLEEP) && !is_written(SLEEP_START) {
        let stale = [SLEEP_START, SLEEP_END].into_iter().filter(|name| !saved(name).is_empty());
        changes.splice(0..0, stale.map(|name| Change::drop("measure", format!("{name}/{day}"))));
    }
    told.reverse();
    let mut names: Vec<String> = Vec::new();
    told.retain(|(name, _)| {
        let is_the_last = !names.contains(name);
        let is_gathered =
            Vital::named(name).is_some_and(|vital| Gathered::by(name, vital.unit) != Gathered::Last);
        names.push(name.clone());
        is_the_last || is_gathered
    });
    told.reverse();
    let summary = told.iter().map(|(_, told)| told.as_str()).collect::<Vec<_>>().join(", ");
    Some(Capture {
        kind: CaptureKind::Measure,
        summary,
        parts,
        when: Some(day),
        last_day: None,
        repeats: false,
        count: told.len(),
        changes,
        notes,
        alarm,
    })
}

pub(super) fn sure_line(capture: &Capture, today: Date) -> Option<String> {
    let values: Vec<(String, f64, String)> = capture
        .changes
        .iter()
        .filter_map(|change| {
            let Change::Set { fields, .. } = change else { return None };
            let last = fields.get(READINGS).and_then(|all| all.as_array()?.last()?.as_f64());
            let value = last.or_else(|| fields.get("value")?.as_f64())?;
            let text = |name: &str| fields.get(name).and_then(|text| text.as_str()).unwrap_or_default();
            Some((text("name").to_owned(), value, text("unit").to_owned()))
        })
        .collect();
    let of = |name: &str| values.iter().find(|(known, ..)| known == name).map(|(_, value, _)| *value);
    let parts = values.iter().filter_map(|(name, value, unit)| match name.as_str() {
        PRESSURE_LOWER | SLEEP_START | SLEEP_END => None,
        PRESSURE_UPPER => Some(format!("{PRESSURE} {}/{}", trimmed(*value), trimmed(of(PRESSURE_LOWER)?))),
        SLEEP => Some(match of(SLEEP_START).zip(of(SLEEP_END)) {
            Some((start, end)) => format!("{SLEEP} {}-{}", clock_of(start), clock_of(end)),
            None if unit == "min" => format!("{SLEEP} {}", length_of(*value)),
            None => format!("{SLEEP} {} {unit}", trimmed(*value)),
        }),
        name => Some(format!("{name} {} {unit}", trimmed(*value))),
    });
    let line = parts.collect::<Vec<_>>().join(", ");
    let day = capture.when?;
    Some(match day == today {
        true => line,
        false => format!("{line} @{day}"),
    })
}

pub(super) fn target(rest: &[&str], known: &Known) -> Option<Capture> {
    let (name, value, unit) = measured_value(rest, known)?;
    if aim_of_its_own(rest, known).is_some() {
        return None;
    }
    let summary = format!("{} {}", title_in(&name, &unit), told(&name, value, &unit));
    let change = Change::create("target", fields! { "name": name, "value": value, "unit": unit });
    Some(Capture::one(CaptureKind::Target, summary, None, change))
}

fn aim_of_its_own(rest: &[&str], known: &Known) -> Option<String> {
    let (word, value) = rest.split_first()?;
    starts_with_a_digit(value.first()?).then_some(())?;
    let name = match is_one_of(word, PRESSURE_WORDS) && !known.measures.contains_key(&slug(word)) {
        true => PRESSURE.to_owned(),
        false => {
            let (name, unit) = known_measure(word, known)?;
            vital_counted_in(&name, &unit)?;
            name
        }
    };
    has_an_own_aim(&name).then(|| {
        format!("{} has its own aim. A target is for weight, fat and the tape", title_of_thing(&name))
    })
}

#[cfg(test)]
mod tests {
    use crate::capture::{
        Capture, CaptureKind, Known, KnownMeasure, Target, Used, meant_for_the_body, parse, parse_into,
        parse_lines, refusal, refusal_into,
    };
    use crate::event::Change;
    use jiff::civil::{Date, date, time};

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

    fn on_health() -> Target {
        Target { day: Some(TODAY), is_about_health: true, ..Target::default() }
    }

    fn typed_on_health(input: &str) -> Vec<(String, f64)> {
        let capture = parse_into(input, &on_health(), TODAY, &Known::default());
        let capture = capture.unwrap_or_else(|| panic!("{input} was refused"));
        assert_eq!(capture.kind, CaptureKind::Measure, "{input}");
        values(&capture)
    }

    fn known_with(day: Date, values: &[(&str, &[f64])]) -> Known {
        let mut known = Known::default();
        for (name, readings) in values {
            let measure = KnownMeasure {
                latest: readings.last().copied(),
                day: Some(day),
                readings: [(day, readings.to_vec())].into(),
                ..KnownMeasure::default()
            };
            known.measures.insert((*name).to_owned(), measure);
        }
        known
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
        assert_eq!(measured("fat 19,7% muscle 36,7kg weight 83,15"), turned);
        assert_eq!(typed_on_health("Fat 19,7 muscle 36,7 weight 83,15"), turned);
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
            ("BP 62,50", CaptureKind::Expense),
            ("давление 62.50", CaptureKind::Expense),
            ("сон 45,50", CaptureKind::Expense),
            ("sleep 12.50", CaptureKind::Expense),
            ("рука 12,50", CaptureKind::Expense),
            ("грудь 102,50", CaptureKind::Expense),
            ("muscle 12,50", CaptureKind::Expense),
            ("fat 4,50", CaptureKind::Expense),
            ("жир 4,50", CaptureKind::Expense),
            ("sleep 7", CaptureKind::Task),
            ("sleep 23:30", CaptureKind::Task),
            ("Pressure 24/7", CaptureKind::Task),
        ] {
            let read = read_with(input, &known).unwrap_or_else(|| panic!("{input} was refused"));
            assert_eq!(read.kind, kind, "{input}");
        }
    }

    #[test]
    fn a_word_bought_before_is_still_bought() {
        let mut known = Known::default();
        let used = Used { times: 1, was_spent: true, ..Used::default() };
        known.spending.insert("bp".to_owned(), used);
        for (input, kind) in [("bp 70", CaptureKind::Expense), ("BP 62.50", CaptureKind::Expense)] {
            assert_eq!(read_with(input, &known).unwrap().kind, kind, "{input}");
        }
        assert_eq!(read_with("bp 124/79", &known).unwrap().kind, CaptureKind::Measure);
    }

    #[test]
    fn only_weight_stands_with_a_bare_number_and_the_page_takes_them_all() {
        for (bare, whole) in [
            ("fat 19.7", "fat 19.7%"),
            ("muscle 36.7", "muscle 36.7 kg"),
            ("рука 35", "рука 35 см"),
            ("sleep 7", "sleep 7h"),
            ("strength 40", "strength 40 min"),
            ("cardio 30", "кардио 30 мин"),
            ("pulse 58", "пульс 58 уд"),
            ("steps 9000", "steps 9000 steps"),
            ("ldl 3.1", "ldl 3.1 mmol/L"),
        ] {
            assert_ne!(read_with(bare, &Known::default()).unwrap().kind, CaptureKind::Measure, "{bare}");
            assert_eq!(typed_on_health(bare), measured(whole), "{bare}");
        }
    }

    #[test]
    fn a_line_near_a_value_offers_the_sure_one() {
        for (input, sure) in [
            ("fat 19,7", "body-fat 19.7 %"),
            ("sleep 7", "sleep 7h"),
            ("pressure 128 82", "pressure 128/82"),
            ("давление 128 на 82", "pressure 128/82"),
            ("sleep 23.30-7.05", "sleep 23:30-7:05"),
            ("шаги 9 000", "steps 9000 steps"),
            ("cardio 30", "cardio 30 min"),
            ("cardio 30 вчера", "cardio 30 min @2026-12-28"),
        ] {
            assert_eq!(meant_for_the_body(input, TODAY, &Known::default()).as_deref(), Some(sure), "{input}");
        }
        for input in ["weight 83.15", "coffee 4 usd", "сон 45,50", "Sleep early", "sleep 23:30"] {
            assert_eq!(meant_for_the_body(input, TODAY, &Known::default()), None, "{input}");
        }
    }

    #[test]
    fn a_line_reads_the_same_with_capitals_and_after_a_ready_word() {
        let known = Known::default();
        for line in [
            "Вес 83,15",
            "ВЕС 83,15",
            "Weight 83.15, Fat 19.7",
            "Вес 83,15 жир 19,7% мышцы 36,7кг",
            "Давление 128/82",
        ] {
            for ready in ["weight", "waist", "sleep", "pressure"] {
                let after = read_with(&format!("{ready} {line}"), &known).unwrap();
                assert_eq!(after.changes, read_with(line, &known).unwrap().changes, "{ready} {line}");
            }
        }
        assert_eq!(typed_on_health("weight Fat 19.7"), typed_on_health("fat 19.7"));
    }

    #[test]
    fn one_unknown_part_saves_nothing() {
        for (input, reason) in [
            ("weight 83.15, fat 19.7, visceral 8", "visceral is not known"),
            ("weight 83.15, fat 16.4 kg", "Body fat is counted in %. Your scale shows both"),
            ("вес 83.15 жир 19.7 мышцы 36.7 вода 55", "вода is not known"),
            ("weight 81 @tomorrow", "from today or a day before"),
            ("weight 83.15 fat 19.7 @2027-03-01", "from today or a day before"),
            ("target sleep 8h", "Sleep has its own aim"),
            ("target strength 2", "Strength has its own aim"),
            ("weight 8315", "Weight 8 315 kg is hard to believe. Type 20 to 400"),
            ("weight 83.15, fat 197", "Body fat 197 % is hard to believe"),
            ("pressure 79/124", "The upper number comes first"),
            ("watch-sleep 400", "comes from the watch"),
        ] {
            assert_eq!(read_with(input, &Known::default()), None, "{input}");
            let refused = refusal(input, TODAY, &Known::default()).unwrap_or_default();
            assert!(refused.contains(reason), "{input}: {refused}");
        }
        for (input, reason) in [
            ("fat 16.4 kg", "Body fat is counted in %"),
            ("pressure 124", "Type both numbers"),
            ("давление 12/8", "like pressure 120/80"),
            ("sleep 23:30", "Type both times"),
            ("sleep 99999999:30", "Type both times"),
        ] {
            assert_eq!(parse_into(input, &on_health(), TODAY, &Known::default()), None, "{input}");
            let refused = refusal_into(input, &on_health(), TODAY, &Known::default()).unwrap_or_default();
            assert!(refused.contains(reason), "{input}: {refused}");
        }
    }

    #[test]
    fn a_very_long_sleep_does_not_end_the_program() {
        for input in ["sleep 99999999:30", "sleep 71582789:00", "sleep 4294967295:00", "sleep 99999999999h"] {
            assert_eq!(read_with(input, &Known::default()).unwrap().kind, CaptureKind::Task, "{input}");
            assert_eq!(meant_for_the_body(input, TODAY, &Known::default()), None, "{input}");
        }
    }

    #[test]
    fn a_day_without_its_year_is_the_last_one_never_one_to_come() {
        assert_eq!(measured("weight 81 @12-08"), on("2026-12-08", &[("weight", 81.0)]));
        assert_eq!(measured("weight 81 @12-30"), on("2025-12-30", &[("weight", 81.0)]));
        let both = on("2026-12-28", &[("weight", 83.15), ("body-fat", 19.7)]);
        assert_eq!(measured("weight 83.15 yesterday, fat 19.7"), both);
    }

    #[test]
    fn a_jump_in_muscle_is_asked_about() {
        let mut known = Known::default();
        let muscle = KnownMeasure {
            unit: Some("kg".to_owned()),
            latest: Some(36.7),
            day: Some(TODAY),
            ..KnownMeasure::default()
        };
        known.measures.insert("muscle".to_owned(), muscle);
        let jump = read_with("weight 83, muscle 58.2", &known).unwrap();
        assert!(jump.parts.iter().any(|part| part.is_missing && part.text == "last time 36.7"));
        assert_eq!(jump.notes.len(), 1);
        assert!(read_with("muscle 37.4 kg", &known).unwrap().notes.is_empty());
    }

    #[test]
    fn pressure_is_two_numbers_and_the_mean_of_a_line() {
        let saved = |upper, lower| on("2026-12-29", &[("pressure-upper", upper), ("pressure-lower", lower)]);
        for input in ["pressure 128/82", "cardio pressure 128/82", "давление 128/82", "bp 128/82 mmHg"]
        {
            assert_eq!(measured(input), saved(128.0, 82.0), "{input}");
        }
        assert_eq!(measured("pressure 128/82 124/80"), saved(126.0, 81.0));
        for input in ["давление 128 на 82", "pressure 128 82", "pressure 128 82 128 82"] {
            assert_eq!(typed_on_health(input), saved(128.0, 82.0), "{input}");
        }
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
        let told = read_with("pressure 184/121 170/100", &Known::default()).unwrap().summary;
        assert_eq!(told, "Pressure 177/111, the mean of 2, highest 184/121");
    }

    #[test]
    fn a_high_reading_of_an_earlier_day_opens_no_window() {
        for input in ["pressure 184/121 @2026-12-10", "pressure 184/121 yesterday", "давление 184/121 вчера"]
        {
            assert_eq!(read_with(input, &Known::default()).unwrap().alarm, None, "{input}");
        }
    }

    #[test]
    fn a_goal_named_pressure_hides_no_reading() {
        let mut known = Known::default();
        let goal = KnownMeasure { unit: Some("mmHg".to_owned()), has_goal: true, ..KnownMeasure::default() };
        known.measures.insert("pressure".to_owned(), goal);
        let read = read_with("pressure 184/121", &known).unwrap();
        assert!(read.kind == CaptureKind::Measure && read.alarm.is_some());
    }

    #[test]
    fn a_second_reading_of_the_day_is_kept_beside_the_first() {
        let known = known_with(TODAY, &[("pressure-upper", &[150.0]), ("pressure-lower", &[95.0])]);
        let read = read_with("pressure 118/76", &known).unwrap();
        assert_eq!(values(&read), on("2026-12-29", &[("pressure-upper", 134.0), ("pressure-lower", 86.0)]));
        let Change::Set { fields, .. } = &read.changes[0] else { panic!("it is set") };
        assert_eq!(fields["readings"], crate::event::json!([150.0, 118.0]));
        assert_eq!(read.notes, ["2 readings today, all count"]);
        assert!(read_with("pressure 120/80 yesterday", &known).unwrap().notes.is_empty());
    }

    #[test]
    fn a_pressure_is_the_same_only_when_both_numbers_are() {
        let known = known_with(TODAY, &[("pressure-upper", &[140.0]), ("pressure-lower", &[95.0])]);
        let note = |line: &str| read_with(line, &known).unwrap().notes.join(" ");
        for other in ["pressure 140/121", "pressure 141/95"] {
            assert!(!note(other).contains("The same"), "{}", note(other));
        }
        assert!(note("pressure 140/95").contains("The same was typed before"));
    }

    #[test]
    fn a_second_training_adds_up_and_the_same_line_twice_is_told() {
        let known = known_with(TODAY, &[("strength", &[40.0]), ("cardio", &[30.0])]);
        let more = read_with("strength 30 min", &known).unwrap();
        assert_eq!(values(&more), on("2026-12-29", &[("strength", 70.0)]));
        assert_eq!(more.notes, ["Strength today: 40 + 30 = 70 min"]);
        let twice = read_with("cardio 30 min", &known).unwrap();
        assert_eq!(values(&twice), on("2026-12-29", &[("cardio", 60.0)]));
        assert!(twice.notes[0].ends_with("If that was a slip, undo takes it back"), "{:?}", twice.notes);
        let lines = parse_lines(["cardio 20 min", "cardio 25 min"], TODAY, Known::default());
        assert_eq!(values(&lines.captures[1]), on("2026-12-29", &[("cardio", 45.0)]));
    }

    #[test]
    fn a_second_value_of_another_measure_says_what_it_replaces() {
        let known = known_with(TODAY, &[("weight", &[83.0]), ("sleep", &[420.0]), ("sleep-start", &[-30.0])]);
        assert_eq!(read_with("weight 82.5", &known).unwrap().notes, ["Replaces 83 kg today"]);
        assert_eq!(read_with("weight 83", &known).unwrap().notes, ["The same value was there already"]);
        let nap = read_with("sleep 1h", &known).unwrap();
        assert!(nap.notes[0].contains("Type both together: sleep 8h"), "{:?}", nap.notes);
        assert!(nap.changes.contains(&Change::drop("measure", "sleep-start/2026-12-29")));
        let both = read_with("weight 83.15 weight 84", &Known::default()).unwrap();
        assert_eq!((both.count, values(&both)), (1, on("2026-12-29", &[("weight", 84.0)])));
    }

    #[test]
    fn sleep_is_a_length_or_two_times() {
        let slept = |minutes| on("2026-12-29", &[("sleep", minutes)]);
        for (input, minutes) in [
            ("sleep 7h 10m", 430.0),
            ("sleep 8 hours", 480.0),
            ("сон 7ч", 420.0),
            ("сон 7 часов 10 минут", 430.0),
            ("sleep 430 min", 430.0),
        ] {
            assert_eq!(measured(input), slept(minutes), "{input}");
        }
        for (input, minutes) in
            [("sleep 7", 420.0), ("sleep 7.5", 450.0), ("sleep 7:10", 430.0), ("sleep 430", 430.0)]
        {
            assert_eq!(typed_on_health(input), slept(minutes), "{input}");
        }
        assert!(refusal_into("sleep 40", &on_health(), TODAY, &Known::default()).is_some());
        assert_eq!(read_with("sleep 40", &Known::default()).unwrap().kind, CaptureKind::Task);
    }

    #[test]
    fn a_sleep_to_come_is_not_a_sleep_that_happened() {
        let at = |hour| Known { now: Some(time(hour, 45, 0, 0)), ..Known::default() };
        for (input, hour) in [
            ("sleep 13:00-14:00", 12),
            ("sleep 22:30-23:00", 12),
            ("sleep 23:30-7:05", 6),
            ("sleep 23:30-7:05 tomorrow", 12),
        ] {
            assert_eq!(read_with(input, &at(hour)).unwrap().kind, CaptureKind::Event, "{input}");
        }
        for (input, hour) in [("sleep 13:00-14:00", 14), ("sleep 23:30-7:05", 12)] {
            assert_eq!(read_with(input, &at(hour)).unwrap().kind, CaptureKind::Measure, "{input}");
        }
        let now = Target { now: Some(time(12, 45, 0, 0)), ..on_health() };
        let told = refusal_into("sleep 13:00-14:00", &now, TODAY, &Known::default()).unwrap();
        assert!(told.contains("not over yet"), "{told}");
    }

    #[test]
    fn a_goal_for_sleep_in_hours_keeps_hours() {
        let mut known = Known::default();
        let goal = KnownMeasure { unit: Some("h".to_owned()), has_goal: true, ..KnownMeasure::default() };
        known.measures.insert("sleep".to_owned(), goal);
        for (input, hours) in [("sleep 7", 7.0), ("sleep 7.5", 7.5), ("sleep 23:30-7:05", 7.58)] {
            let read = read_with(input, &known).unwrap();
            assert_eq!(values(&read)[0], ("sleep/2026-12-29".to_owned(), hours), "{input}");
        }
    }

    #[test]
    fn sleep_over_midnight_belongs_to_the_day_of_waking() {
        let night = |minutes, start, end| {
            on("2026-12-29", &[("sleep", minutes), ("sleep-start", start), ("sleep-end", end)])
        };
        assert_eq!(measured("sleep 23:30-7:05"), night(455.0, -30.0, 425.0));
        assert_eq!(measured("сон с 23:30 до 7:05"), night(455.0, -30.0, 425.0));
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
            ("steps 9,000", "steps", 9000.0),
            ("steps 9.000", "steps", 9000.0),
            ("steps 12 500", "steps", 12500.0),
            ("steps 9,000 steps", "steps", 9000.0),
            ("шаги 9 000 шагов", "steps", 9000.0),
        ] {
            assert_eq!(typed_on_health(input), on("2026-12-29", &[(name, value)]), "{input}");
        }
        assert_eq!(read_with("steps 9.50", &Known::default()).unwrap().kind, CaptureKind::Expense);
    }

    #[test]
    fn an_own_goal_named_strength_keeps_its_unit() {
        let mut known = Known::default();
        let unit = Some("%".to_owned());
        let own = KnownMeasure { unit, latest: Some(40.0), has_goal: true, ..KnownMeasure::default() };
        known.measures.insert("strength".to_owned(), own);
        let capture = read_with("strength 45", &known).unwrap();
        let Change::Set { fields, .. } = &capture.changes[0] else { panic!("it is set") };
        assert_eq!((fields["value"].as_f64(), fields["unit"].as_str()), (Some(45.0), Some("%")));
        let distance =
            KnownMeasure { unit: Some("km".to_owned()), has_goal: true, ..KnownMeasure::default() };
        known.measures.insert("cardio".to_owned(), distance);
        assert_eq!(read_with("cardio 3", &known).unwrap().summary, "Cardio 3 km");
    }

    #[test]
    fn three_values_of_a_scale_are_one_capture() {
        let capture = read_with("weight 83.15, fat 19.7, muscle 36.7", &Known::default()).unwrap();
        assert_eq!((capture.count, capture.parts.len()), (3, 3));
        let told = "3 measurements: Weight 83.15 kg, Body fat 19.7 %, Muscle 36.7 kg, today";
        assert_eq!(capture.told(TODAY), told);
    }
}
