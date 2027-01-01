use crate::capture::trimmed;
use crate::health::converted;
use crate::text::value_text;

pub const WATCH: &str = "watch-";
pub const GARMIN: &str = "garmin";
pub const WEIGHT: &str = "weight";
pub const BODY_FAT: &str = "body-fat";
pub const MUSCLE: &str = "muscle";
pub const WAIST: &str = "waist";
pub const HEIGHT: &str = "height";
pub const VO2MAX: &str = "vo2max";
pub const CARDIO: &str = "cardio";
pub const STRENGTH: &str = "strength";
pub const SLEEP: &str = "sleep";
pub const SLEEP_START: &str = "sleep-start";
pub const SLEEP_END: &str = "sleep-end";
pub const PRESSURE: &str = "pressure";
pub const PRESSURE_UPPER: &str = "pressure-upper";
pub const PRESSURE_LOWER: &str = "pressure-lower";
pub const PULSE: &str = "pulse";
pub const STEPS: &str = "steps";
pub const LDL: &str = "ldl";
pub const HBA1C: &str = "hba1c";
pub const WATCH_VO2MAX: &str = "watch-vo2max";
pub const WATCH_MODERATE: &str = "watch-moderate";
pub const WATCH_VIGOROUS: &str = "watch-vigorous";
pub const WATCH_STRENGTH: &str = "watch-strength";
pub const WATCH_SLEEP: &str = "watch-sleep";
pub const WATCH_SLEEP_START: &str = "watch-sleep-start";
pub const WATCH_SLEEP_END: &str = "watch-sleep-end";
pub const WATCH_PULSE: &str = "watch-pulse";
pub const WATCH_STEPS: &str = "watch-steps";
pub const WATCH_HRV: &str = "watch-hrv";

pub const READINGS: &str = "readings";

pub const TAPE_MEASURES: &[&str] = &["waist", "neck", "hips", "chest", "arm", "thigh"];

const MINUTES: &str = "min";
const MINUTES_OF_A_DAY: i64 = 24 * 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Hand,
    Scale,
    Watch,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vital {
    pub name: &'static str,
    pub title: &'static str,
    pub unit: &'static str,
    pub least: f64,
    pub most: f64,
    pub words: &'static [&'static str],
    pub words_of_the_unit: &'static [&'static str],
    pub source: Source,
}

const fn vital(
    name: &'static str,
    title: &'static str,
    unit: &'static str,
    (least, most): (f64, f64),
    words: &'static [&'static str],
) -> Vital {
    Vital { name, title, unit, least, most, words, words_of_the_unit: &[], source: Source::Hand }
}

const fn counted_in(vital: Vital, words_of_the_unit: &'static [&'static str]) -> Vital {
    Vital { words_of_the_unit, ..vital }
}

const fn of_scale(vital: Vital) -> Vital {
    Vital { source: Source::Scale, ..vital }
}

const fn of_watch(
    name: &'static str,
    title: &'static str,
    unit: &'static str,
    (least, most): (f64, f64),
) -> Vital {
    Vital { name, title, unit, least, most, words: &[], words_of_the_unit: &[], source: Source::Watch }
}

const KILOGRAMS: &[&str] = &["kilogram", "kilograms", "килограмм", "килограмма", "килограммов"];
const A_DAY: (f64, f64) = (0.0, 1440.0);
const AROUND_MIDNIGHT: (f64, f64) = (-1440.0, 1440.0);

pub const VITALS: &[Vital] = &[
    counted_in(vital(WEIGHT, "Weight", "kg", (20.0, 400.0), &["weight", "вес"]), KILOGRAMS),
    vital(WAIST, "Waist", "cm", (40.0, 250.0), &["waist", "талия"]),
    vital("neck", "Neck", "cm", (20.0, 80.0), &["neck", "шея"]),
    vital("hips", "Hips", "cm", (50.0, 250.0), &["hips", "бедра", "бёдра"]),
    vital("chest", "Chest", "cm", (50.0, 250.0), &["chest", "грудь"]),
    vital("arm", "Arm", "cm", (10.0, 100.0), &["arm", "рука"]),
    vital("thigh", "Thigh", "cm", (20.0, 150.0), &["thigh", "бедро"]),
    vital(HEIGHT, "Height", "cm", (100.0, 250.0), &["height", "рост"]),
    of_scale(vital(BODY_FAT, "Body fat", "%", (2.0, 70.0), &["body-fat", "bodyfat", "fat", "жир"])),
    of_scale(vital(MUSCLE, "Muscle", "kg", (5.0, 150.0), &["muscle", "muscles", "мышцы"])),
    vital(VO2MAX, "VO2max", "ml/kg/min", (10.0, 100.0), &["vo2max", "vo2"]),
    vital(CARDIO, "Brisk minutes", MINUTES, A_DAY, &["cardio", "кардио"]),
    vital(STRENGTH, "Strength", MINUTES, A_DAY, &["strength", "силовая", "силовые"]),
    vital(SLEEP, "Sleep", MINUTES, (10.0, 1440.0), &["sleep", "сон"]),
    vital(SLEEP_START, "Asleep from", MINUTES, AROUND_MIDNIGHT, &[]),
    vital(SLEEP_END, "Awake at", MINUTES, AROUND_MIDNIGHT, &[]),
    vital(PRESSURE_UPPER, "Upper pressure", "mmHg", (50.0, 300.0), &[]),
    vital(PRESSURE_LOWER, "Lower pressure", "mmHg", (20.0, 200.0), &[]),
    counted_in(vital(PULSE, "Resting pulse", "bpm", (25.0, 230.0), &["pulse", "пульс"]), &["уд", "уд/мин"]),
    counted_in(
        vital(STEPS, "Steps", "steps", (0.0, 200_000.0), &["steps", "шаги"]),
        &["step", "шаг", "шага", "шагов"],
    ),
    vital(LDL, "LDL", "mmol/L", (0.2, 15.0), &["ldl", "лпнп"]),
    vital(HBA1C, "HbA1c", "%", (3.0, 20.0), &["hba1c"]),
    of_watch(WATCH_VO2MAX, "VO2max", "ml/kg/min", (10.0, 100.0)),
    of_watch(WATCH_MODERATE, "Moderate minutes", MINUTES, A_DAY),
    of_watch(WATCH_VIGOROUS, "Hard minutes", MINUTES, A_DAY),
    of_watch(WATCH_STRENGTH, "Strength", MINUTES, A_DAY),
    of_watch(WATCH_SLEEP, "Sleep", MINUTES, (10.0, 1440.0)),
    of_watch(WATCH_SLEEP_START, "Asleep from", MINUTES, AROUND_MIDNIGHT),
    of_watch(WATCH_SLEEP_END, "Awake at", MINUTES, AROUND_MIDNIGHT),
    of_watch(WATCH_PULSE, "Resting pulse", "bpm", (25.0, 230.0)),
    of_watch(WATCH_STEPS, "Steps", "steps", (0.0, 200_000.0)),
    of_watch(WATCH_HRV, "HRV", "ms", (3.0, 400.0)),
];

impl Vital {
    pub fn named(name: &str) -> Option<&'static Self> {
        VITALS.iter().find(|vital| vital.name == name)
    }

    pub fn typed(word: &str) -> Option<&'static Self> {
        VITALS.iter().find(|vital| vital.words.contains(&word))
    }

    pub fn counts_in(&self, unit: &str) -> bool {
        unit.is_empty() || converted_for(self.name, self.least, unit, self.unit).is_some()
    }

    pub fn is_a_count(&self) -> bool {
        matches!(self.unit, STEPS | "bpm")
    }

    pub fn is_time_spent(&self) -> bool {
        self.unit == MINUTES && self.least >= 0.0
    }

    pub fn range_in(&self, unit: &str) -> Option<(f64, f64)> {
        if self.unit == unit {
            return Some((self.least, self.most));
        }
        let own = |value: f64| converted_for(self.name, value, self.unit, unit).map(f64::round);
        Some((own(self.least)?, own(self.most)?))
    }
}

pub fn is_from_the_watch(name: &str) -> bool {
    name.starts_with(WATCH)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gathered {
    Last,
    Sum,
    Mean,
}

impl Gathered {
    pub fn by(name: &str, unit: &str) -> Self {
        match name {
            _ if !Vital::named(name).is_some_and(|vital| vital.counts_in(unit)) => Self::Last,
            CARDIO | STRENGTH => Self::Sum,
            PRESSURE_UPPER | PRESSURE_LOWER => Self::Mean,
            _ => Self::Last,
        }
    }

    pub fn of(self, readings: &[f64]) -> f64 {
        let sum: f64 = readings.iter().sum();
        match self {
            Self::Last => readings.last().copied().unwrap_or_default(),
            Self::Sum => (sum * 100.0).round() / 100.0,
            Self::Mean => (sum / readings.len().max(1) as f64).round(),
        }
    }
}

pub fn title_of(name: &str) -> String {
    let named = Vital::named(name).map(|vital| vital.title.to_owned());
    named.unwrap_or_else(|| crate::money::capitalized(&name.replace('-', " ")))
}

pub fn title_in(name: &str, unit: &str) -> String {
    match Vital::named(name).filter(|vital| vital.counts_in(unit)) {
        Some(vital) => vital.title.to_owned(),
        None => crate::money::capitalized(&name.replace('-', " ")),
    }
}

pub fn converted_for(name: &str, value: f64, from: &str, to: &str) -> Option<f64> {
    const MILLIGRAMS_OF_CHOLESTEROL: f64 = 38.67;
    const PERCENT_OF_A_MILLIMOLE: f64 = 0.09148;
    const PERCENT_AT_NOTHING: f64 = 2.152;
    let rounded = |value: f64| (value * 100.0).round() / 100.0;
    let is_time = Vital::named(name).is_some_and(Vital::is_time_spent);
    let minutes_in = |unit: &str| match unit.to_lowercase().as_str() {
        MINUTES | "mins" | "minutes" | "мин" => Some(1.0),
        "h" | "hr" | "hrs" | "hour" | "hours" | "ч" | "час" | "часов" => Some(60.0),
        _ => None,
    };
    if let Some((own, wanted)) = minutes_in(from).zip(minutes_in(to)).filter(|_| is_time && from != to) {
        return Some(rounded(value * own / wanted));
    }
    match (name, from.to_lowercase().as_str(), to.to_lowercase().as_str()) {
        (LDL, "mg/dl", "mmol/l") => Some(rounded(value / MILLIGRAMS_OF_CHOLESTEROL)),
        (LDL, "mmol/l", "mg/dl") => Some(rounded(value * MILLIGRAMS_OF_CHOLESTEROL)),
        (HBA1C, "mmol/mol", "%") => Some(rounded(PERCENT_OF_A_MILLIMOLE * value + PERCENT_AT_NOTHING)),
        (HBA1C, "%", "mmol/mol") => Some(rounded((value - PERCENT_AT_NOTHING) / PERCENT_OF_A_MILLIMOLE)),
        _ => converted(value, from, to),
    }
}

pub fn clock_of(minutes: f64) -> String {
    let minutes = (minutes.round() as i64).rem_euclid(MINUTES_OF_A_DAY);
    format!("{}:{:02}", minutes / 60, minutes % 60)
}

pub fn length_of(minutes: f64) -> String {
    let minutes = minutes.round() as i64;
    match (minutes / 60, minutes % 60) {
        (hours, 0) => format!("{hours}h"),
        (0, minutes) => format!("{minutes}m"),
        (hours, minutes) => format!("{hours}h {minutes:02}m"),
    }
}

pub fn told(name: &str, value: f64, unit: &str) -> String {
    match name {
        _ if unit != MINUTES => value_text(value, unit),
        SLEEP | WATCH_SLEEP => length_of(value),
        SLEEP_START | SLEEP_END | WATCH_SLEEP_START | WATCH_SLEEP_END => clock_of(value),
        _ => format!("{} min", trimmed(value)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_name_and_every_word_stands_once() {
        for (at, vital) in VITALS.iter().enumerate() {
            assert!(VITALS[at + 1..].iter().all(|other| other.name != vital.name), "{}", vital.name);
            assert_eq!(is_from_the_watch(vital.name), vital.source == Source::Watch, "{}", vital.name);
            for word in vital.words {
                let holders = VITALS.iter().filter(|other| other.words.contains(word)).count();
                assert_eq!((holders, word.to_lowercase().as_str()), (1, *word));
            }
        }
    }

    #[test]
    fn blood_values_change_their_unit_by_their_own_rule() {
        assert_eq!(converted_for(LDL, 120.0, "mg/dL", "mmol/L"), Some(3.1));
        assert_eq!(converted_for(LDL, 3.1, "mmol/L", "mg/dL"), Some(119.88));
        assert_eq!(converted_for(HBA1C, 48.0, "mmol/mol", "%"), Some(6.54));
        assert_eq!(converted_for(WEIGHT, 120.0, "mg/dL", "mmol/L"), None);
    }

    #[test]
    fn lengths_and_clock_times_are_told_in_hours() {
        assert_eq!(told(SLEEP, 430.0, "min"), "7h 10m");
        assert_eq!(told(WATCH_SLEEP_START, -35.0, "min"), "23:25");
        assert_eq!(told(SLEEP_END, 425.0, "min"), "7:05");
        assert_eq!(told(STRENGTH, 40.0, "min"), "40 min");
    }

    #[test]
    fn a_name_with_another_unit_is_not_ours() {
        let strength = Vital::named(STRENGTH).unwrap();
        assert!(strength.counts_in("min") && strength.counts_in("") && !strength.counts_in("%"));
        assert!(Vital::named(WEIGHT).unwrap().counts_in("lb"));
    }
}
