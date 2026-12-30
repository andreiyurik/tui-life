use crate::capture::{is_a_body_word, trimmed};
use crate::goal::GoalNow;
use crate::series::{self, Point, Series, days_between};
use crate::store::Store;
use crate::tracked::{HRV, Thing, Tracked};
pub use crate::vital::{BODY_FAT, WEIGHT};
use crate::vital::{
    HBA1C, LDL, MUSCLE, TAPE_MEASURES, Vital, WATCH_HRV, converted_for, is_from_the_watch, title_of, told,
};
use crate::wellbeing::{Measured, Told, Wellbeing};
use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const TAPE_INTERVAL_DAYS: i64 = 14;
pub const WEIGH_INTERVAL_DAYS: i64 = 7;
pub const NEEDS_HEIGHT: &str = "height 180";
pub const NEEDS_SEX: &str = "sex male or sex female";
const BLOOD: [&str; 2] = [LDL, HBA1C];
const ROUNDS_BEFORE_A_PLACE_IS_GIVEN_UP: i64 = 2;

const WEIGHTS: &[(&str, f64)] = &[("kg", 1.0), ("g", 0.001), ("lb", 0.453_592_37), ("lbs", 0.453_592_37)];
const LENGTHS: &[(&str, f64)] = &[
    ("cm", 1.0),
    ("mm", 0.1),
    ("m", 100.0),
    ("in", 2.54),
    ("inch", 2.54),
    ("inches", 2.54),
    ("ft", 30.48),
    ("km", 100_000.0),
];

pub fn converted(value: f64, from: &str, to: &str) -> Option<f64> {
    let (from, to) = (from.to_lowercase(), to.to_lowercase());
    if from == to {
        return Some(value);
    }
    [WEIGHTS, LENGTHS].iter().find_map(|units| {
        let size = |unit: &str| units.iter().find(|(name, _)| *name == unit).map(|(_, size)| *size);
        Some((value * size(&from)? / size(&to)? * 100.0).round() / 100.0)
    })
}

pub fn is_about_the_body(measure: &str, unit: &str) -> bool {
    const NEVER_ANYTHING_ELSE: &[&str] = &[
        "weight",
        "fat",
        "bodyfat",
        "waist",
        "muscle",
        "muscles",
        "pulse",
        "sleep",
        "slept",
        "pressure",
        "bp",
        "ldl",
        "hba1c",
        "vo2max",
        "hrv",
        "вес",
        "жир",
        "талия",
        "мышцы",
        "пульс",
        "сон",
        "давление",
        "лпнп",
    ];
    const BEGINNINGS: &[&str] = &[
        "cholesterol",
        "glucose",
        "triglycerid",
        "холестерин",
        "глюкоз",
        "триглицерид",
        "гемоглобин",
        "похуде",
        "худеть",
        "давлени",
        "пульс",
        "мышц",
        "веса",
    ];
    const PHRASES: &[&str] = &["heart-rate", "blood-sugar", "сахар-в-крови", "сахар-крови"];
    const UNITS_OF_THE_BODY: &[&str] =
        &["mmhg", "bpm", "ml/kg/min", "mmol/l", "mmol/mol", "mg/dl", "уд/мин", "ммоль/л", "мг/дл"];
    let is_named = is_from_the_watch(measure)
        || Vital::named(measure).is_some()
        || is_a_body_word(measure)
        || Thing::named(measure).is_some();
    let is_a_word_of_health = |word: &str| {
        NEVER_ANYTHING_ELSE.contains(&word) || BEGINNINGS.iter().any(|begins| word.starts_with(begins))
    };
    is_named
        || measure.split('-').any(is_a_word_of_health)
        || PHRASES.iter().any(|phrase| measure.contains(phrase))
        || UNITS_OF_THE_BODY.contains(&unit.to_lowercase().as_str())
}

pub fn believable_range(name: &str, unit: &str) -> Option<(f64, f64)> {
    Vital::named(name)?.range_in(unit)
}

pub fn usual_unit(name: &str) -> Option<&'static str> {
    Vital::named(name).map(|vital| vital.unit)
}

pub fn unbelievable(name: &str, value: f64, unit: &str) -> Option<String> {
    let (least, most) = believable_range(name, unit)?;
    let problem = || {
        let (title, value) = (title_of(name), told(name, value, unit));
        format!("{title} {value} is hard to believe. Type {} to {}", trimmed(least), trimmed(most))
    };
    (!(least..=most).contains(&value)).then(problem)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sex {
    Male,
    Female,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alarm {
    pub upper: f64,
    pub lower: f64,
}

impl Alarm {
    pub const SIGNS: &str = "Call the emergency number now if you have chest pain, short breath, back pain, numbness, weakness, changed sight or trouble speaking.";
    pub const AGAIN: &str = "Sit down, wait a minute and measure again.";
    pub const OTHERWISE: &str = "If it stays this high and you feel fine: contact your doctor today.";

    pub fn of(upper: f64, lower: f64) -> Option<Self> {
        (upper > 180.0 || lower > 120.0).then_some(Self { upper, lower })
    }

    pub fn rank((upper, lower): (f64, f64)) -> f64 {
        (upper / 180.0).max(lower / 120.0)
    }

    pub fn title(self) -> String {
        format!("{}/{} is very high", trimmed(self.upper), trimmed(self.lower))
    }

    pub fn told(self) -> String {
        format!("{}. {} {} {}", self.title(), Self::AGAIN, Self::SIGNS, Self::OTHERWISE)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Aim {
    target: f64,
    from: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct TargetRecord {
    value: f64,
    unit: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct SettingRecord {
    value: String,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MeasureNow {
    pub name: String,
    pub unit: String,
    pub value: f64,
    pub day: Date,
    pub target: Option<f64>,
    #[serde(skip)]
    pub way_from: f64,
    pub since_last: Option<f64>,
    pub since_first: Option<f64>,
    pub per_week: Option<f64>,
    pub reaches_on: Option<Date>,
    #[serde(skip)]
    pub points: Vec<Point>,
}

impl MeasureNow {
    fn new(name: &str, unit: &str, points: Vec<Point>, aim: Option<Aim>, today: Date) -> Option<Self> {
        let (day, value) = *points.last()?;
        let before = points.len().checked_sub(2).map(|index| points[index].1);
        let per_week = series::per_week(&points, today);
        let target = aim.map(|aim| aim.target);
        Some(Self {
            name: name.to_owned(),
            unit: unit.to_owned(),
            value,
            day,
            target,
            way_from: aim.and_then(|aim| aim.from).unwrap_or(points[0].1),
            since_last: before.map(|before| value - before),
            since_first: before.map(|_| value - points[0].1),
            per_week,
            reaches_on: per_week
                .zip(target)
                .and_then(|(pace, target)| series::reaches_on(value, target, pace, today)),
            points,
        })
    }

    pub fn moves_toward_target(&self, change: f64) -> Option<bool> {
        let left = self.target? - self.value;
        (change != 0.0 && left != 0.0).then_some((change > 0.0) == (left > 0.0))
    }

    pub fn left_to_target(&self, value: f64) -> Option<f64> {
        let target = self.target?;
        let has_passed = (self.way_from - target) * (value - target) < 0.0;
        Some(if has_passed { 0.0 } else { (value - target).abs() })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Health {
    pub weight: Option<MeasureNow>,
    pub body_fat: Option<MeasureNow>,
    pub body_fat_is_calculated: bool,
    pub body_fat_needs: Vec<&'static str>,
    pub tape: Vec<MeasureNow>,
    pub tape_due: Option<Date>,
    pub weigh_due: Option<Date>,
    pub measures: Vec<Measured>,
    #[serde(skip)]
    pub fat_by_tape: Option<MeasureNow>,
    #[serde(skip)]
    pub others: Vec<MeasureNow>,
    #[serde(skip)]
    pub wellbeing: Wellbeing,
}

impl Health {
    pub fn of(store: &Store, measures: &BTreeMap<String, Series>, goals: &[GoalNow], today: Date) -> Self {
        let in_unit_of = |name: &str, value: f64, unit: Option<&str>| {
            let own = measures.get(name).and_then(|series| series.unit.as_deref());
            let is_time = Vital::named(name)
                .is_some_and(|vital| vital.is_time_spent() && unit.is_some_and(|unit| vital.counts_in(unit)));
            let own = if is_time { usual_unit(name) } else { own };
            unit.zip(own).and_then(|(unit, own)| converted_for(name, value, unit, own)).unwrap_or(value)
        };
        let own_aim = |name: &str| {
            let record = store.record("target", name)?;
            let TargetRecord { value, unit } = record.read::<TargetRecord>()?;
            let target = in_unit_of(name, value, unit.as_deref());
            let day = record.changed.day()?;
            let measured_that_day = store.record("measure", &format!("{name}/{day}"));
            let is_measured_later = measured_that_day.is_some_and(|one| one.changed > record.changed);
            let before = if is_measured_later { day.yesterday().unwrap_or(day) } else { day };
            let from = measures.get(name).and_then(|series| series.latest(before)).map(|(_, value)| value);
            Some(Aim { target, from })
        };
        let aim = |name: &str| {
            own_aim(name).or_else(|| {
                let goal = goals.iter().find(|goal| goal.measure == name)?;
                let in_unit = |value: f64| in_unit_of(name, value, Some(&goal.unit));
                Some(Aim { target: in_unit(goal.target), from: Some(in_unit(goal.start)) })
            })
        };
        let now = |name: &str, default_unit: &str| {
            let series = measures.get(name)?;
            let unit = series.unit.as_deref().unwrap_or(default_unit);
            MeasureNow::new(name, unit, series.until(today).collect(), aim(name), today)
        };
        let tape: Vec<MeasureNow> = TAPE_MEASURES.iter().filter_map(|name| now(name, "cm")).collect();
        let measured = now(BODY_FAT, "%");
        let body_fat_is_calculated = measured.is_none();
        let setting = |name: &str| Some(store.record("setting", name)?.read::<SettingRecord>()?.value);
        let sex = match setting("sex").as_deref() {
            Some("male") => Some(Sex::Male),
            Some("female") => Some(Sex::Female),
            _ => None,
        };
        let (points, body_fat_needs) = calculated_body_fat(measures, sex, today);
        let fat_by_tape = MeasureNow::new(BODY_FAT, "%", points, aim(BODY_FAT), today);
        let weight = now(WEIGHT, "kg");
        let tracked = Tracked::of(store);
        let own = tracked.own();
        let wellbeing = Wellbeing::of(measures, tracked, today);
        let single = [(HRV, WATCH_HRV), (MUSCLE, MUSCLE)].into_iter().chain(BLOOD.map(|name| (name, name)));
        let single = single.filter_map(|(name, measure)| {
            let series = measures.get(measure)?;
            let unit = series.unit.as_deref().or_else(|| usual_unit(measure)).unwrap_or_default();
            MeasureNow::new(name, unit, series.until(today).collect(), aim(name), today)
        });
        let joined = wellbeing.series().into_iter();
        let joined =
            joined.filter_map(|(name, unit, points)| MeasureNow::new(name, unit, points, aim(name), today));
        let others: Vec<MeasureNow> =
            single.chain(joined).chain(own.iter().filter_map(|own| now(&own.name, &own.unit))).collect();
        let mut health = Self {
            weigh_due: weight
                .as_ref()
                .filter(|_| !wellbeing.tracked.is_hidden(WEIGHT))
                .map(|weight| weight.day.saturating_add(WEIGH_INTERVAL_DAYS.days())),
            tape_due: still_measured(&tape, &wellbeing.tracked).map(next_round).min(),
            weight,
            body_fat: measured.or_else(|| fat_by_tape.clone()),
            body_fat_is_calculated,
            body_fat_needs: if body_fat_is_calculated { body_fat_needs } else { Vec::new() },
            tape,
            measures: Vec::new(),
            fat_by_tape,
            others,
            wellbeing,
        };
        health.measures = health.wellbeing.measured(&health);
        health
    }

    pub fn measure(&self, name: &str) -> Option<&MeasureNow> {
        let known = self.weight.iter().chain(&self.body_fat).chain(&self.tape).chain(&self.others);
        known.into_iter().find(|measure| measure.name == name)
    }

    pub fn is_shown(&self, name: &str) -> bool {
        self.wellbeing.tracked.is_shown(name, self.has_values(name))
    }

    pub fn has_values(&self, name: &str) -> bool {
        self.measure(name).is_some() || !self.wellbeing.weeks(name).is_empty()
    }

    pub fn told(&self, name: &str) -> Told {
        self.wellbeing.told(name, self)
    }

    pub fn still_measured(&self) -> impl Iterator<Item = &MeasureNow> {
        still_measured(&self.tape, &self.wellbeing.tracked)
    }

    pub fn tape_to_measure(&self, today: Date) -> Vec<&str> {
        let due = self.still_measured().filter(|measure| next_round(measure) <= today);
        due.map(|measure| measure.name.as_str()).collect()
    }

    pub fn days_since_tape(&self, today: Date) -> Option<i64> {
        self.tape_due.map(|due| days_between(due, today) + TAPE_INTERVAL_DAYS)
    }

    pub fn days_since_weighing(&self, today: Date) -> Option<i64> {
        self.weight.as_ref().map(|weight| days_between(weight.day, today))
    }
}

fn next_round(measure: &MeasureNow) -> Date {
    measure.day.saturating_add(TAPE_INTERVAL_DAYS.days())
}

fn still_measured<'a>(tape: &'a [MeasureNow], tracked: &Tracked) -> impl Iterator<Item = &'a MeasureNow> {
    tape.iter().filter(|measure| !tracked.is_hidden(&measure.name)).filter(|measure| {
        let later = || tape.iter().flat_map(|other| &other.points).map(|(day, _)| *day);
        let later = || later().filter(|day| *day > measure.day);
        let went_on_for =
            later().min().zip(later().max()).map_or(0, |(first, last)| days_between(first, last));
        went_on_for < ROUNDS_BEFORE_A_PLACE_IS_GIVEN_UP * TAPE_INTERVAL_DAYS
    })
}

fn calculated_body_fat(
    measures: &BTreeMap<String, Series>,
    sex: Option<Sex>,
    today: Date,
) -> (Vec<Point>, Vec<&'static str>) {
    let in_cm = |name: &str, value: f64| {
        let unit = measures.get(name).and_then(|series| series.unit.as_deref()).unwrap_or("cm");
        converted(value, unit, "cm").unwrap_or(value)
    };
    let on = |name: &str, day: Date| measures.get(name)?.latest(day).map(|(_, value)| in_cm(name, value));
    let mut needs = Vec::new();
    if sex.is_none() {
        needs.push(NEEDS_SEX);
    }
    let mut parts = vec![("height", NEEDS_HEIGHT), ("waist", "waist 85"), ("neck", "neck 38")];
    if sex == Some(Sex::Female) {
        parts.push(("hips", "hips 95"));
    }
    needs.extend(parts.iter().filter(|(name, _)| on(name, today).is_none()).map(|(_, example)| *example));
    let (Some(sex), Some(waist)) = (sex, measures.get("waist")) else { return (Vec::new(), needs) };
    let height = |day: Date| {
        on("height", day).or_else(|| {
            measures.get("height")?.values.first_key_value().map(|(_, value)| in_cm("height", *value))
        })
    };
    let points = waist
        .until(today)
        .filter_map(|(day, waist)| {
            let hips = if sex == Sex::Female { on("hips", day)? } else { 0.0 };
            navy_body_fat(sex, height(day)?, in_cm("waist", waist), on("neck", day)?, hips)
                .map(|fat| (day, fat))
        })
        .collect();
    (points, needs)
}

fn navy_body_fat(sex: Sex, height: f64, waist: f64, neck: f64, hips: f64) -> Option<f64> {
    let density = match sex {
        Sex::Male => 1.0324 - 0.19077 * (waist - neck).log10() + 0.15456 * height.log10(),
        Sex::Female => 1.29579 - 0.35004 * (waist + hips - neck).log10() + 0.22100 * height.log10(),
    };
    let fat = ((495.0 / density - 450.0) * 10.0).round() / 10.0;
    (fat.is_finite() && (2.0..=70.0).contains(&fat)).then_some(fat)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn toward(target: f64) -> Option<Aim> {
        Some(Aim { target, from: None })
    }

    #[test]
    fn the_way_to_a_target_begins_at_the_value_it_was_set_at() {
        let days = [date(2025, 1, 10), date(2025, 10, 1), date(2026, 12, 7), date(2026, 12, 27)];
        for (values, from, target, left) in [
            ([70.0, 80.0, 86.0, 84.6], 86.0, 78.0, [0.0, 2.0, 8.0, 6.6]),
            ([70.0, 80.0, 86.0, 84.6], 84.6, 78.0, [0.0, 2.0, 8.0, 6.6]),
            ([90.0, 80.0, 74.0, 75.4], 74.0, 82.0, [0.0, 2.0, 8.0, 6.6]),
        ] {
            let points = days.into_iter().zip(values).collect();
            let aim = Some(Aim { target, from: Some(from) });
            let weight = MeasureNow::new(WEIGHT, "kg", points, aim, days[3]).unwrap();
            let told = values.map(|value| (weight.left_to_target(value).unwrap() * 10.0).round() / 10.0);
            assert_eq!(told, left, "{values:?} {target}");
        }
    }

    #[test]
    fn a_body_in_inches_has_the_same_fat_as_in_centimetres() {
        let day = date(2026, 12, 27);
        let fat = |unit: &str, values: [f64; 3]| {
            let series = |value| Series {
                unit: Some(unit.to_owned()),
                values: [(day, value)].into(),
                ..Series::default()
            };
            let names = ["height", "waist", "neck"].map(str::to_owned);
            let measures = names.into_iter().zip(values.map(series)).collect();
            calculated_body_fat(&measures, Some(Sex::Male), day).0[0].1
        };
        assert_eq!(fat("cm", [180.34, 89.92, 38.1]), fat("in", [71.0, 35.4, 15.0]));
    }

    #[test]
    fn weights_and_lengths_are_converted_and_nothing_else() {
        assert_eq!(converted(180.0, "lb", "kg"), Some(81.65));
        assert_eq!(converted(81.65, "kg", "LBS"), Some(180.01));
        assert_eq!(converted(35.0, "in", "cm"), Some(88.9));
        assert_eq!(converted(35.0, "in", "in"), Some(35.0));
        assert_eq!((converted(80.0, "cm", "kg"), converted(20.0, "%", "kg")), (None, None));
        assert_eq!(believable_range("waist", "in"), Some((16.0, 98.0)));
        assert!(unbelievable(WEIGHT, 180.0, "lb").is_none() && unbelievable(WEIGHT, 900.0, "lb").is_some());
    }

    #[test]
    fn the_navy_formula_matches_worked_examples() {
        assert_eq!(navy_body_fat(Sex::Male, 180.0, 90.0, 38.0, 0.0), Some(19.8));
        assert_eq!(navy_body_fat(Sex::Female, 165.0, 72.0, 32.0, 96.0), Some(26.4));
        assert_eq!(navy_body_fat(Sex::Male, 180.0, 38.0, 38.0, 0.0), None);
    }

    #[test]
    fn a_change_is_good_only_in_the_direction_of_the_target() {
        let points = vec![(date(2026, 12, 1), 90.0), (date(2026, 12, 20), 88.0)];
        let waist = MeasureNow::new("waist", "cm", points.clone(), toward(84.0), date(2026, 12, 27)).unwrap();
        assert_eq!((waist.since_last, waist.moves_toward_target(-2.0)), (Some(-2.0), Some(true)));
        assert_eq!(waist.moves_toward_target(1.0), Some(false));
        assert_eq!([90.0, 84.0, 83.0].map(|value| waist.left_to_target(value)), [6.0, 0.0, 0.0].map(Some));
        let free = MeasureNow::new("waist", "cm", points, None, date(2026, 12, 27)).unwrap();
        assert_eq!(free.moves_toward_target(-2.0), None);
        assert_eq!(free.left_to_target(90.0), None);
    }

    #[test]
    fn a_goal_above_the_value_is_reached_by_growing() {
        let points = vec![(date(2026, 12, 1), 34.0), (date(2026, 12, 20), 35.0)];
        let arm = MeasureNow::new("arm", "cm", points, toward(38.0), date(2026, 12, 27)).unwrap();
        assert_eq!(
            [34.0, 35.0, 38.0, 39.0].map(|value| arm.left_to_target(value)),
            [4.0, 3.0, 0.0, 0.0].map(Some)
        );
        assert_eq!(arm.moves_toward_target(1.0), Some(true));
    }
}
