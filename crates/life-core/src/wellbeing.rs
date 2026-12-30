use crate::capture::trimmed;
use crate::health::{Alarm, Health, MeasureNow};
use crate::need::counted;
use crate::series::{Point, Series, days_between};
use crate::text::{signed, value_text};
use crate::tracked::{ENDURANCE, HRV, THINGS, Thing, Tracked, title_of_thing};
use crate::vital::{
    BODY_FAT, CARDIO, HBA1C, LDL, MUSCLE, PRESSURE, PRESSURE_LOWER, PRESSURE_UPPER, PULSE, SLEEP,
    SLEEP_START, STEPS, STRENGTH, VO2MAX, Vital, WAIST, WATCH_MODERATE, WATCH_PULSE, WATCH_SLEEP,
    WATCH_SLEEP_START, WATCH_STEPS, WATCH_STRENGTH, WATCH_VIGOROUS, WATCH_VO2MAX, WEIGHT, clock_of,
    converted_for, length_of, told,
};
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use serde::Serialize;
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

pub const BRISK_MINUTES_A_WEEK: f64 = 150.0;
pub const STRENGTH_DAYS_A_WEEK: f64 = 2.0;
pub const MINUTES_ASLEEP: f64 = 420.0;
pub const HIGH_AT_HOME: (f64, f64) = (135.0, 85.0);
pub const HALF_OF_HEIGHT: f64 = 0.5;
const STEPS_A_DAY: f64 = 7000.0;
const EVEN_NIGHTS: f64 = 30.0;
const FAR_FROM_THE_USUAL_HOUR: f64 = 60.0;
const AWAKE_IN_BED: f64 = 60.0;
const NIGHTS_COMPARED: i64 = 14;
const LEAST_NIGHTS: usize = 5;
const DAYS_OF_A_WEEK: i64 = 7;
const DAYS_FOR_THE_MEAN_PRESSURE: usize = 3;
const DAYS_OF_THE_USUAL: i64 = 28;
const WAIST_IS_OLD_AFTER: i64 = 14;
const FITNESS_IS_OLD_AFTER: i64 = 90;
const WEEKS_SHOWN: i64 = 4;
const NEAR_IN_WEIGHT: f64 = 1.0;
const NEAR_IN_WAIST: f64 = 2.0;
const NEAR_IN_SLEEP: f64 = 30.0;
const NEAR_IN_BRISK_MINUTES: f64 = 30.0;
const NEAR_IN_STEPS: f64 = 1000.0;
const NEAR_SHARE: f64 = 0.1;
const LEAST_DAYS_TO_COMPARE: i64 = 7;
const LEAST_CHANGE_OF_PRESSURE: f64 = 2.0;
const LEAST_CHANGE_OF_SLEEP: f64 = 10.0;
const LEAST_CHANGE_OF_STEPS: f64 = 300.0;
const FAR_FROM_THE_USUAL: f64 = 0.1;
const READINGS_KEPT_IN_SIGHT: i64 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum From {
    Hand,
    Scale,
    Tape,
    Test,
    Watch,
}

impl From {
    pub fn told(self) -> &'static str {
        match self {
            Self::Hand => "by hand",
            Self::Scale => "scale",
            Self::Tape => "tape",
            Self::Test => "test",
            Self::Watch => "watch",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Daily {
    values: BTreeMap<Date, f64>,
    watched: BTreeSet<Date>,
}

impl Daily {
    fn joined(typed: Option<&Series>, watched: BTreeMap<Date, f64>, today: Date) -> Self {
        let mut daily = Self { watched: watched.keys().copied().collect(), values: watched };
        for (day, value) in typed.into_iter().flat_map(|series| &series.values) {
            daily.values.insert(*day, *value);
            daily.watched.remove(day);
        }
        daily.values.retain(|day, _| *day <= today);
        daily
    }

    fn points(&self) -> Vec<Point> {
        self.values.iter().map(|(day, value)| (*day, *value)).collect()
    }

    fn since(&self, first: Date) -> impl Iterator<Item = f64> {
        self.values.range(first..).map(|(_, value)| *value)
    }

    fn within(&self, first: Date, last: Date) -> impl Iterator<Item = f64> {
        self.values.range(first..=last).map(|(_, value)| *value)
    }

    fn from(&self, day: Date) -> From {
        if self.watched.contains(&day) { From::Watch } else { From::Hand }
    }

    fn latest(&self) -> Option<Point> {
        self.values.last_key_value().map(|(day, value)| (*day, *value))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
pub struct Regularity {
    #[serde(skip)]
    pub usual: f64,
    pub minutes: f64,
    pub nights: usize,
    pub far_nights: usize,
}

impl Regularity {
    fn is_even(self) -> bool {
        self.minutes <= EVEN_NIGHTS && self.far_nights == 0
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pressure {
    pub upper: f64,
    pub lower: f64,
    pub day: Date,
    pub days: usize,
    pub readings: usize,
    pub very_high_now: Option<Alarm>,
    pub highest_today: Option<(f64, f64)>,
}

impl Pressure {
    pub fn is_a_mean(self) -> bool {
        self.days >= DAYS_FOR_THE_MEAN_PRESSURE
    }

    pub fn is_high(self) -> bool {
        self.upper >= HIGH_AT_HOME.0 || self.lower >= HIGH_AT_HOME.1
    }

    fn told(self) -> String {
        pair((self.upper, self.lower))
    }
}

fn pair((upper, lower): (f64, f64)) -> String {
    format!("{}/{}", trimmed(upper), trimmed(lower))
}

#[derive(Clone, Debug, PartialEq)]
struct Reading {
    day: Date,
    upper: f64,
    lower: f64,
    all: Vec<(f64, f64)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wellbeing {
    today: Date,
    height: Option<(f64, String)>,
    pub tracked: Tracked,
    pub sleep: Daily,
    pub strength: Daily,
    pub brisk: Daily,
    pulse: Daily,
    steps: Daily,
    pub regularity: Option<Regularity>,
    pub pressure: Option<Pressure>,
    pressures: Vec<Reading>,
    in_bed: BTreeSet<Date>,
    nights_with_times: usize,
    fitness: Vec<(From, Series)>,
    scale_days: BTreeSet<Date>,
    pub has_a_watch: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Told {
    pub value: String,
    pub under: String,
    pub from: String,
    pub better: String,
    pub here: String,
    pub aim: String,
    pub next: String,
    pub why: String,
    pub is_good: bool,
}

fn median(mut values: Vec<f64>) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    let half = values.len() / 2;
    let upper = *values.get(half)?;
    Some(if values.len().is_multiple_of(2) { f64::midpoint(values[half - 1], upper) } else { upper })
}

fn mean(values: impl Iterator<Item = f64>) -> Option<(f64, usize)> {
    let values: Vec<f64> = values.collect();
    (!values.is_empty()).then(|| (values.iter().sum::<f64>() / values.len() as f64, values.len()))
}

fn days_before(today: Date, days: i64) -> Date {
    today.saturating_sub(days.days())
}

pub fn monday_of(day: Date) -> Date {
    day.tomorrow().and_then(|next| next.nth_weekday(-1, Weekday::Monday)).unwrap_or(day)
}

fn day_told(day: Date, today: Date) -> String {
    match days_between(day, today) {
        0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        2..=300 => day.strftime("%-d %b").to_string(),
        _ => day.strftime("%-d %b %Y").to_string(),
    }
}

fn grouped(value: f64) -> String {
    value_text(value.round(), "")
}

impl Wellbeing {
    pub fn of(measures: &BTreeMap<String, Series>, tracked: Tracked, today: Date) -> Self {
        let ours = |name: &str| -> Option<Cow<'_, Series>> {
            let vital = Vital::named(name)?;
            let series = measures.get(name)?;
            let unit = series.unit.as_deref().unwrap_or(vital.unit);
            vital.counts_in(unit).then_some(())?;
            if !vital.is_time_spent() || unit == vital.unit {
                return Some(Cow::Borrowed(series));
            }
            let in_minutes = |value: f64| {
                converted_for(name, value, unit, vital.unit).map_or(value, |minutes| minutes.round())
            };
            let values = series.values.iter().map(|(day, value)| (*day, in_minutes(*value))).collect();
            Some(Cow::Owned(Series { unit: Some(vital.unit.to_owned()), values, ..Series::default() }))
        };
        let values = |name: &str| ours(name).map(|series| series.values.clone()).unwrap_or_default();
        let mut brisk = values(WATCH_MODERATE);
        for (day, hard) in values(WATCH_VIGOROUS) {
            *brisk.entry(day).or_default() += 2.0 * hard;
        }
        let joined =
            |typed: &str, watched: &str| Daily::joined(ours(typed).as_deref(), values(watched), today);
        let starts = joined(SLEEP_START, WATCH_SLEEP_START);
        let starts: Vec<f64> = starts.since(days_before(today, NIGHTS_COMPARED - 1)).collect();
        let nights = starts.len();
        let regularity = median(starts.clone()).filter(|_| nights >= LEAST_NIGHTS).and_then(|usual| {
            let apart = || starts.iter().map(|start| (start - usual).abs());
            let far_nights = apart().filter(|minutes| *minutes > FAR_FROM_THE_USUAL_HOUR).count();
            Some(Regularity { usual, minutes: mean(apart())?.0, nights, far_nights })
        });
        let (upper, lower) = (ours(PRESSURE_UPPER), ours(PRESSURE_LOWER));
        let both = upper.as_deref().zip(lower.as_deref());
        let days = both.iter().flat_map(|(upper, _)| upper.values.range(..=today));
        let pressures: Vec<Reading> = days
            .filter_map(|(day, value)| {
                let (uppers, lowers) = both?;
                let lower = *lowers.values.get(day)?;
                let (high, low) = (uppers.readings_on(*day), lowers.readings_on(*day));
                let is_whole = high.len() == low.len();
                let all = if is_whole { high.into_iter().zip(low).collect() } else { vec![(*value, lower)] };
                Some(Reading { day: *day, upper: *value, lower, all })
            })
            .collect();
        let typed_nights = values(SLEEP);
        let in_bed = values(SLEEP_START).into_keys().filter(|day| typed_nights.contains_key(day)).collect();
        let fitness = [(From::Test, VO2MAX), (From::Watch, WATCH_VO2MAX)];
        let height = measures.get("height").and_then(|series| {
            let latest =
                series.latest(today).or_else(|| series.values.first_key_value().map(|(d, v)| (*d, *v)));
            Some((latest?.1, series.unit.clone().unwrap_or_else(|| "cm".to_owned())))
        });
        Self {
            today,
            height,
            tracked,
            sleep: joined(SLEEP, WATCH_SLEEP),
            strength: joined(STRENGTH, WATCH_STRENGTH),
            brisk: Daily::joined(ours(CARDIO).as_deref(), brisk, today),
            pulse: joined(PULSE, WATCH_PULSE),
            steps: joined(STEPS, WATCH_STEPS),
            regularity,
            pressure: pressure_now(&pressures, today),
            pressures,
            in_bed,
            nights_with_times: nights,
            fitness: fitness
                .into_iter()
                .filter_map(|(from, name)| Some((from, ours(name)?.into_owned())))
                .collect(),
            scale_days: values(BODY_FAT).into_keys().chain(values(MUSCLE).into_keys()).collect(),
            has_a_watch: measures.keys().any(|name| crate::vital::is_from_the_watch(name)),
        }
    }

    pub fn series(&self) -> Vec<(&'static str, &'static str, Vec<Point>)> {
        let upper = self.pressures.iter().map(|one| (one.day, one.upper)).collect();
        let fitness = self.fitness_now().map(|(_, series)| series.until(self.today).collect());
        vec![
            (SLEEP, "min", self.sleep.points()),
            (STRENGTH, "min", self.strength.points()),
            (PRESSURE, "mmHg", upper),
            (PULSE, "bpm", self.pulse.points()),
            (STEPS, "steps", self.steps.points()),
            (ENDURANCE, "ml/kg/min", fitness.unwrap_or_default()),
        ]
    }

    fn fitness_now(&self) -> Option<(From, &Series)> {
        let latest = |series: &Series| series.latest(self.today).map(|(day, _)| day);
        let known = self.fitness.iter().filter(|(_, series)| latest(series).is_some());
        known.max_by_key(|(_, series)| latest(series)).map(|(from, series)| (*from, series))
    }

    fn other_fitness(&self) -> Option<(From, Point)> {
        let (now, _) = self.fitness_now()?;
        let other = self.fitness.iter().find(|(from, _)| *from != now)?;
        Some((other.0, other.1.latest(self.today)?))
    }

    pub fn lower_pressure(&self, day: Date) -> Option<f64> {
        self.pressures.iter().find(|one| one.day == day).map(|one| one.lower)
    }

    pub fn readings_told(&self, day: Date) -> Option<String> {
        let one = self.pressures.iter().find(|one| one.day == day && one.all.len() > 1)?;
        Some(one.all.iter().map(|reading| pair(*reading)).collect::<Vec<_>>().join(" "))
    }

    pub fn is_from_the_watch(&self, thing: &str, day: Date) -> bool {
        match thing {
            SLEEP => self.sleep.watched.contains(&day),
            STRENGTH => self.strength.watched.contains(&day),
            PULSE => self.pulse.watched.contains(&day),
            STEPS => self.steps.watched.contains(&day),
            HRV => true,
            ENDURANCE => self.fitness_now().is_some_and(|(from, _)| from == From::Watch),
            _ => false,
        }
    }

    pub fn weeks(&self, thing: &str) -> Vec<(Date, f64)> {
        let daily = match thing {
            ENDURANCE => &self.brisk,
            STRENGTH => &self.strength,
            _ => return Vec::new(),
        };
        let Some(first) = daily.values.keys().next() else { return Vec::new() };
        let this_week = monday_of(self.today);
        (0..WEEKS_SHOWN)
            .rev()
            .map(|back| days_before(this_week, back * DAYS_OF_A_WEEK))
            .filter(|monday| monday.saturating_add(6.days()) >= *first)
            .map(|monday| {
                let values = daily.within(monday, monday.saturating_add(6.days()));
                let sum = if thing == STRENGTH {
                    values.filter(|minutes| *minutes > 0.0).count() as f64
                } else {
                    values.sum()
                };
                (monday, sum)
            })
            .collect()
    }

    fn this_week(&self, thing: &str) -> Option<f64> {
        self.weeks(thing).last().map(|(_, value)| *value)
    }

    fn height_in(&self, unit: &str) -> Option<f64> {
        let (height, own) = self.height.as_ref()?;
        crate::health::converted(*height, own, unit)
    }

    pub fn half_of_height(&self, unit: &str) -> Option<f64> {
        self.height_in(unit).map(|height| height * HALF_OF_HEIGHT)
    }

    pub fn has_height(&self) -> bool {
        self.height.is_some()
    }

    pub fn told(&self, name: &str, health: &Health) -> Told {
        let better = self.better(name, health).unwrap_or_default();
        Told { better, ..self.told_now(name, health) }
    }

    fn told_now(&self, name: &str, health: &Health) -> Told {
        match name {
            WAIST => self.waist(health.measure(WAIST)),
            ENDURANCE => self.endurance(),
            STRENGTH => self.strength_now(),
            SLEEP => self.sleep_now(),
            PRESSURE => self.pressure_now(),
            WEIGHT => self.weight(health),
            BODY_FAT => self.body_fat(health),
            PULSE | STEPS | HRV => self.compared_with_the_usual(name, health.measure(name)),
            _ => self.plain(name, health.measure(name)),
        }
    }

    fn from(&self, from: From, day: Date) -> String {
        format!("{}, {}", from.told(), day_told(day, self.today))
    }

    fn waist(&self, waist: Option<&MeasureNow>) -> Told {
        let why = "Waist tells more about the risk for heart and sugar than weight alone.".to_owned();
        let height = |unit: &str| self.height_in(unit);
        let Some(waist) = waist else {
            let half =
                height("cm").map(|height| format!("under {} cm, half of your height", trimmed(height / 2.0)));
            let aim = half.unwrap_or_else(|| "a waist under half of your height".to_owned());
            return Told { aim, next: "measure, it takes a minute".to_owned(), why, ..Told::default() };
        };
        let days = days_between(waist.day, self.today);
        let share = height(&waist.unit).map(|height| waist.value / height);
        let is_good = share.is_some_and(|share| share < HALF_OF_HEIGHT);
        let again = waist.day.saturating_add(WAIST_IS_OLD_AFTER.days());
        let next = match () {
            () if days >= WAIST_IS_OLD_AFTER => format!("measure today, last time was {days} days ago"),
            () if share.is_none() => "add your height, then Life compares the two".to_owned(),
            () if is_good => format!("reached, keep it. Measure again on {}", again.strftime("%-d %b")),
            () => {
                let left = waist.value - self.half_of_height(&waist.unit).unwrap_or(waist.value);
                let left_told = value_text(left, &waist.unit);
                let near =
                    crate::health::converted(NEAR_IN_WAIST, "cm", &waist.unit).unwrap_or(NEAR_IN_WAIST);
                match left <= near {
                    true => format!("only {left_told} left. Measure again on {}", again.strftime("%-d %b")),
                    false => format!("{left_told} left. A step for today: 30 brisk minutes"),
                }
            }
        };
        let aim = height(&waist.unit).map(|height| {
            format!("under {} {}, half of {}", trimmed(height * HALF_OF_HEIGHT), waist.unit, trimmed(height))
        });
        Told {
            value: told(WAIST, waist.value, &waist.unit),
            under: share.map(|share| format!("{share:.2} of height")).unwrap_or_default(),
            from: self.from(From::Hand, waist.day),
            here: share.map(|share| format!("{share:.2} of your height")).unwrap_or_default(),
            aim: aim.unwrap_or_else(|| "under half of your height".to_owned()),
            next,
            why,
            is_good,
            ..Told::default()
        }
    }

    fn endurance(&self) -> Told {
        let mut why = "People with better endurance live longer.".to_owned();
        let minutes = self.this_week(ENDURANCE);
        let under = minutes.map(|minutes| format!("VO2max, {} min", trimmed(minutes)));
        let left = BRISK_MINUTES_A_WEEK - minutes.unwrap_or_default();
        let next = match minutes {
            _ if left <= 0.0 => "reached for this week, keep it".to_owned(),
            Some(_) if left <= NEAR_IN_BRISK_MINUTES => {
                format!("only {} brisk minutes left this week", trimmed(left))
            }
            Some(minutes) => {
                format!("{} brisk minutes: {} of 150 this week", trimmed(left), trimmed(minutes))
            }
            None => "a brisk walk, then type cardio 30".to_owned(),
        };
        let Some((from, series)) = self.fitness_now() else {
            let aim = "150 brisk minutes a week. Hard ones count twice".to_owned();
            let value = minutes.map(|minutes| format!("{} min", trimmed(minutes))).unwrap_or_default();
            let here = minutes.map(|minutes| format!("{} brisk minutes this week", trimmed(minutes)));
            let under = minutes.map(|_| "of 150 this week".to_owned()).unwrap_or_default();
            let here = here.unwrap_or_default();
            return Told { value, under, here, aim, next, why, is_good: left <= 0.0, ..Told::default() };
        };
        let (day, value) = series.latest(self.today).unwrap_or((self.today, 0.0));
        if from == From::Watch {
            why.push_str(" A watch can be off by 7 % or more: look at the direction, not at one number.");
        }
        let is_old = days_between(day, self.today) > FITNESS_IS_OLD_AFTER;
        let other =
            self.other_fitness().map(|(from, (_, value))| format!(", {} {}", from.told(), trimmed(value)));
        Told {
            value: trimmed(value),
            under: under.unwrap_or_else(|| "VO2max".to_owned()),
            from: format!("{}{}", self.from(from, day), other.unwrap_or_default()),
            here: match series.values.first_key_value().filter(|(first, _)| **first < day) {
                Some((_, first)) => {
                    format!("VO2max {}, {} since the first", trimmed(value), signed(value - first))
                }
                None => format!("VO2max {}", trimmed(value)),
            },
            aim: "150 brisk minutes a week, and the line going up".to_owned(),
            next: if is_old && left <= 0.0 { "a new value, this one is old".to_owned() } else { next },
            why,
            is_good: left <= 0.0,
            ..Told::default()
        }
    }

    fn strength_now(&self) -> Told {
        let why = "Two days a week add to what brisk minutes give. More minutes are not proven to be better."
            .to_owned();
        let aim = "2 days a week".to_owned();
        let Some((day, _)) = self.strength.latest() else {
            let next = "train, then type strength 40".to_owned();
            return Told { aim, next, why, ..Told::default() };
        };
        let days = self.this_week(STRENGTH).unwrap_or_default();
        let is_good = days >= STRENGTH_DAYS_A_WEEK;
        let next = match days {
            _ if is_good => "reached for this week, keep it",
            1.0 => "one more day this week",
            _ => "a first day this week",
        };
        Told {
            value: format!("{} of 2", trimmed(days)),
            under: "days this week".to_owned(),
            from: self.from(self.strength.from(day), day),
            here: format!("{} of 2 days this week", trimmed(days)),
            aim,
            next: next.to_owned(),
            why,
            is_good,
            ..Told::default()
        }
    }

    fn sleep_now(&self) -> Told {
        let why =
            "The same hours matter, not only how long. 30 minutes either way is our own mark.".to_owned();
        let aim = "7 hours or more, at the same time".to_owned();
        let Some((day, last)) = self.sleep.latest() else {
            let next = "type last night: sleep 23:30-7:05".to_owned();
            return Told { aim, next, why, ..Told::default() };
        };
        let week = mean(self.sleep.since(days_before(self.today, DAYS_OF_A_WEEK - 1)));
        let (length, nights) = week.unwrap_or((last, 1));
        let is_old = week.is_none();
        let even = self.regularity.map(|even| format!("±{}m", trimmed(even.minutes.round())));
        let here = match nights {
            1 => length_of(length),
            _ => format!("{} on average, {nights} nights", length_of(length)),
        };
        let is_even = self.regularity.is_some_and(Regularity::is_even);
        let since = days_before(self.today, DAYS_OF_A_WEEK - 1);
        let recent: Vec<Date> = self.sleep.values.range(since..).map(|(day, _)| *day).collect();
        let is_in_bed = !recent.is_empty() && recent.iter().all(|day| self.in_bed.contains(day));
        let here = if is_in_bed { format!("{here} in bed") } else { here };
        let in_bed = recent.iter().filter(|day| self.in_bed.contains(day)).count();
        let awake = AWAKE_IN_BED * in_bed as f64 / recent.len().max(1) as f64;
        let short = MINUTES_ASLEEP - length;
        let is_enough = length - awake >= MINUTES_ASLEEP;
        let nights_left = LEAST_NIGHTS.saturating_sub(self.nights_with_times);
        let next = match self.regularity {
            _ if is_old => "type last night: sleep 23:30-7:05".to_owned(),
            _ if short > 0.0 && short <= NEAR_IN_SLEEP && in_bed == 0 => {
                format!("only {} short: to bed a little earlier today", length_of(short.max(1.0)))
            }
            _ if short > 0.0 => "an earlier evening today".to_owned(),
            _ if !is_enough => "8 hours in bed leave room for 7 of sleep".to_owned(),
            Some(even) if !is_even => format!("the same hour tonight, about {}", clock_of(even.usual)),
            None if self.nights_with_times == 0 => "type both times, like sleep 23:30-7:05".to_owned(),
            None => format!(
                "{} more with both times show how even they are",
                counted(nights_left as i64, "night")
            ),
            Some(even) if in_bed > 0 => {
                format!("enough time in bed, keep it: to bed about {}", clock_of(even.usual))
            }
            Some(even) => format!("reached, keep it: to bed about {}", clock_of(even.usual)),
        };
        let why = if is_in_bed {
            format!(
                "Two times tell the time in bed, sleep itself is shorter: 8 hours in bed is our mark. {why}"
            )
        } else {
            why
        };
        Told {
            value: length_of(length),
            under: match &even {
                Some(even) => format!("bedtime {even}"),
                None if is_in_bed => "in bed".to_owned(),
                None if nights > 1 => format!("mean of {nights}"),
                None => day_told(day, self.today),
            },
            from: self.from(self.sleep.from(day), day),
            here: match self.regularity {
                Some(even) => {
                    let moves = trimmed(even.minutes.round());
                    let far = match even.far_nights {
                        0 => String::new(),
                        far => format!(", {} over an hour off", counted(far as i64, "night")),
                    };
                    format!("{here}, bedtime moves by about {moves} min{far}")
                }
                None => here,
            },
            aim,
            next,
            why,
            better: String::new(),
            is_good: !is_old && is_enough && (is_even || self.regularity.is_none()),
        }
    }

    fn pressure_now(&self) -> Told {
        let why = "High pressure mostly has no signs. Only a cuff shows it.".to_owned();
        let aim = "an average at home under 135/85".to_owned();
        let how = "7 days, morning and evening, sitting for 5 minutes first".to_owned();
        let Some(now) = self.pressure else {
            return Told { aim, next: how, why, ..Told::default() };
        };
        let value = now.told();
        if let Some(alarm) = now.very_high_now {
            let high = pair((alarm.upper, alarm.lower));
            return Told {
                value: high.clone(),
                under: "very high today".to_owned(),
                from: self.from(From::Hand, now.day),
                here: format!("{high} is very high"),
                aim,
                next: format!("{} {} {}", Alarm::AGAIN, Alarm::OTHERWISE, Alarm::SIGNS),
                ..Told::default()
            };
        }
        let days = days_between(now.day, self.today);
        let is_close = |upper: f64, lower: f64| {
            upper + LEAST_CHANGE_OF_PRESSURE * 2.0 >= HIGH_AT_HOME.0
                || lower + LEAST_CHANGE_OF_PRESSURE * 2.0 >= HIGH_AT_HOME.1
        };
        let after_a_very_high_one =
            now.highest_today.filter(|(upper, lower)| Alarm::of(*upper, *lower).is_some());
        let next = match (now.is_a_mean(), now.is_high()) {
            _ if let Some(high) = after_a_very_high_one => {
                format!(
                    "the last one is lower. {} came before it: measure again this evening and tell your doctor",
                    pair(high)
                )
            }
            _ if days >= DAYS_OF_A_WEEK => {
                format!("the last one was {days} days ago. Measure on 3 days or more in a week")
            }
            (true, true) => {
                format!("Your average at home is {value}. From 135/85 on, show it to a doctor.")
            }
            (true, false) if is_close(now.upper, now.lower) => {
                "close to 135/85: go on, morning and evening".to_owned()
            }
            (true, false) => "reached. Nothing to do today".to_owned(),
            (false, true) => "One reading says little. Measure for 7 days, morning and evening.".to_owned(),
            (false, false) => "for an average measure on 3 days or more in a week".to_owned(),
        };
        let highest =
            now.highest_today.map(|high| format!(", highest today {}", pair(high))).unwrap_or_default();
        let here = match now.is_a_mean() {
            true => format!(
                "{value}, the mean of {} on {} days",
                counted(now.readings as i64, "reading"),
                now.days
            ),
            false if now.readings > 1 => format!("{value}, the mean of {} readings", now.readings),
            false => value.clone(),
        };
        Told {
            under: if now.is_a_mean() { "7-day mean".to_owned() } else { day_told(now.day, self.today) },
            from: self.from(From::Hand, now.day),
            here: format!("{here}{highest}"),
            value,
            aim,
            next,
            why,
            is_good: now.is_a_mean() && !now.is_high() && after_a_very_high_one.is_none(),
            ..Told::default()
        }
    }

    fn weight(&self, health: &Health) -> Told {
        let why = "One day says little. Look at the weeks.".to_owned();
        let Some(weight) = &health.weight else {
            let (aim, next) =
                ("your own, key T sets it".to_owned(), "step on a scale in the morning".to_owned());
            return Told { aim, next, why, ..Told::default() };
        };
        let pace = weight.per_week.map(signed).map(|pace| match pace.as_str() {
            "0" => "steady".to_owned(),
            pace => format!("{pace} a week"),
        });
        let from = if self.scale_days.contains(&weight.day) { From::Scale } else { From::Hand };
        let days = days_between(weight.day, self.today);
        let is_due = health.weigh_due.is_some_and(|due| due <= self.today);
        let (toward, is_good) = toward(WEIGHT, weight, self.today);
        let next = match toward {
            _ if is_due => format!("weigh yourself, last time was {days} days ago"),
            Some(toward) => toward,
            None => "T sets a target, then Life shows the way to it".to_owned(),
        };
        Told {
            value: told(WEIGHT, weight.value, &weight.unit),
            under: pace.clone().unwrap_or_default(),
            from: self.from(from, weight.day),
            here: pace.unwrap_or_else(|| "a few weeks show the way".to_owned()),
            aim: weight.target.map_or_else(
                || "your own, key T sets it".to_owned(),
                |target| format!("{}, your target", told(WEIGHT, target, &weight.unit)),
            ),
            next,
            why,
            is_good,
            ..Told::default()
        }
    }

    fn body_fat(&self, health: &Health) -> Told {
        let tape = health.fat_by_tape.as_ref().map(|tape| format!("about {} %", trimmed(tape.value.round())));
        let mut why = "A scale at home can be some kilos of fat off: look at the direction.".to_owned();
        let Some(fat) = &health.body_fat else {
            let next = "type what your scale says, like fat 19.7".to_owned();
            return Told { next, why, ..Told::default() };
        };
        let target = fat.target.map(|target| format!("{} %, your target", trimmed(target)));
        let (toward, is_good) = toward(BODY_FAT, fat, self.today);
        if health.body_fat_is_calculated {
            why = "Worked out from the tape, 3 to 4 points either way.".to_owned();
            let change = fat.since_first.map(|change| match change.round() as i64 {
                0 => "no clear change".to_owned(),
                points => format!("{} since the first", counted_points(points)),
            });
            return Told {
                value: tape.unwrap_or_default(),
                under: "from the tape".to_owned(),
                from: self.from(From::Tape, fat.day),
                here: change.unwrap_or_default(),
                aim: target.unwrap_or_default(),
                next: toward.unwrap_or_else(|| "or type what your scale says, like fat 19.7".to_owned()),
                why,
                is_good,
                ..Told::default()
            };
        }
        let pace = fat.per_week.map(|pace| format!("{} a week", signed(pace)));
        Told {
            value: told(BODY_FAT, fat.value, &fat.unit),
            under: tape.as_ref().map_or_else(|| "scale".to_owned(), |tape| format!("tape {tape}")),
            from: self.from(From::Scale, fat.day),
            here: pace.unwrap_or_default(),
            aim: target.unwrap_or_default(),
            next: toward
                .or_else(|| tape.map(|tape| format!("the tape says {tape}, that is another way to measure")))
                .unwrap_or_else(|| "T sets a target, then Life shows the way to it".to_owned()),
            why,
            is_good,
            ..Told::default()
        }
    }

    fn compared_with_the_usual(&self, name: &str, now: Option<&MeasureNow>) -> Told {
        let why = match name {
            PULSE => "In large studies a lower pulse at rest goes with a lower risk.",
            STEPS => "Living longer: most of the gain comes by about 7 000 a day.",
            _ => "Compare it only with yourself, over weeks.",
        };
        let why = why.to_owned();
        let Some(now) = now else {
            let next = match name {
                PULSE => "type it at rest: pulse 58",
                STEPS => "type a day: steps 8000",
                _ => "comes from a watch",
            };
            return Told { next: next.to_owned(), why, ..Told::default() };
        };
        let since = days_before(self.today, DAYS_OF_THE_USUAL - 1);
        let recent = now.points.iter().filter(|(day, _)| *day >= since).map(|(_, value)| *value).collect();
        let usual = median(recent);
        let next = self.next_beside_the_usual(name, now, usual);
        let usual = usual.map(|usual| format!("your usual is {}", grouped(usual)));
        let from = if self.is_from_the_watch(name, now.day) { From::Watch } else { From::Hand };
        let value = if name == STEPS { grouped(now.value) } else { trimmed(now.value) };
        Told {
            here: usual.map_or_else(|| value.clone(), |usual| format!("{value}, {usual}")),
            under: String::new(),
            from: self.from(from, now.day),
            aim: match name {
                STEPS => "about 7 000 a day".to_owned(),
                _ => now.target.map(trimmed).unwrap_or_default(),
            },
            next,
            value,
            why,
            is_good: name == STEPS && now.value >= STEPS_A_DAY,
            ..Told::default()
        }
    }

    fn next_beside_the_usual(&self, name: &str, now: &MeasureNow, usual: Option<f64>) -> String {
        let days = days_between(now.day, self.today);
        if days >= DAYS_OF_A_WEEK {
            return match name {
                PULSE => format!("type it at rest: pulse 58. The last one was {days} days ago"),
                STEPS => format!("type a day: steps 8000. The last one was {days} days ago"),
                _ => format!("wear the watch at night. The last one was {days} days ago"),
            };
        }
        if name == STEPS {
            let left = STEPS_A_DAY - now.value;
            return match left {
                left if left <= 0.0 => "reached, keep it".to_owned(),
                left if left <= NEAR_IN_STEPS => format!("only {} more to 7 000", grouped(left)),
                left => format!("{} more to 7 000. Any walk counts", grouped(left)),
            };
        }
        let usual = usual.unwrap_or(now.value);
        let apart = (now.value - usual) / usual.max(1.0);
        match (name, apart) {
            _ if now.points.len() < 2 => "a few more days show your usual".to_owned(),
            (PULSE, apart) if apart > FAR_FROM_THE_USUAL => {
                "higher than your usual: rest well and look again tomorrow".to_owned()
            }
            (HRV, apart) if apart < -FAR_FROM_THE_USUAL => {
                "lower than your usual: rest well and look again tomorrow".to_owned()
            }
            _ => "as usual. Nothing to do today".to_owned(),
        }
    }

    fn better(&self, name: &str, health: &Health) -> Option<String> {
        let since = |day: Date| day_told(day, self.today);
        let week = |daily: &Daily, back: i64| {
            let last = days_before(self.today, back * DAYS_OF_A_WEEK);
            mean(daily.within(days_before(last, DAYS_OF_A_WEEK - 1), last))
        };
        let more_than_the_week_before = |daily: &Daily, least: f64| {
            let ((now, count), (before, count_before)) = (week(daily, 0)?, week(daily, 1)?);
            let is_enough = count >= DAYS_FOR_THE_MEAN_PRESSURE && count_before >= DAYS_FOR_THE_MEAN_PRESSURE;
            Some(now - before).filter(|more| is_enough && *more >= least)
        };
        match name {
            SLEEP => more_than_the_week_before(&self.sleep, LEAST_CHANGE_OF_SLEEP)
                .map(|more| format!("{} a night longer than the week before", length_of(more))),
            STEPS => more_than_the_week_before(&self.steps, LEAST_CHANGE_OF_STEPS)
                .map(|more| format!("{} steps a day more than the week before", grouped(more))),
            PRESSURE if self.pressure.is_some_and(|now| now.very_high_now.is_none()) => {
                let mean_until = |last: Date| {
                    let first = days_before(last, DAYS_OF_A_WEEK - 1);
                    let days = self.pressures.iter().filter(|one| one.day >= first && one.day <= last);
                    let days: Vec<_> = days.collect();
                    let is_a_mean = days.len() >= DAYS_FOR_THE_MEAN_PRESSURE;
                    mean(days.iter().flat_map(|one| &one.all).map(|one| one.0)).filter(|_| is_a_mean)
                };
                let before = days_before(self.today, DAYS_OF_A_WEEK);
                let less = mean_until(before)?.0 - mean_until(self.today)?.0;
                (less >= LEAST_CHANGE_OF_PRESSURE)
                    .then(|| format!("{} lower than the week before", trimmed(less.round())))
            }
            STRENGTH => {
                let weeks = self.weeks(STRENGTH);
                let done = |(_, days): &(Date, f64)| *days >= STRENGTH_DAYS_A_WEEK;
                let is_done_now = weeks.last().is_some_and(done);
                let past = if is_done_now { &weeks[..] } else { &weeks[..weeks.len().saturating_sub(1)] };
                let row = past.iter().rev().take_while(|week| done(week)).count();
                (row >= 2).then(|| format!("{row} weeks in a row with 2 days or more"))
            }
            ENDURANCE => {
                let risen = self.fitness_now().and_then(|(_, series)| {
                    let (day, value) = series.latest(self.today)?;
                    let (first, before) = series.until(self.today).next()?;
                    let is_real = days_between(first, day) >= LEAST_DAYS_TO_COMPARE && value > before;
                    is_real.then(|| format!("VO2max {} since {}", signed(value - before), since(first)))
                });
                risen.or_else(|| {
                    let weeks = self.weeks(ENDURANCE);
                    let [.., (_, before), (_, now)] = weeks.as_slice() else { return None };
                    (now > before && *before > 0.0)
                        .then(|| format!("{} min more than the whole week before", trimmed(now - before)))
                })
            }
            WAIST => {
                let waist = health.measure(WAIST)?;
                let (first, before) = *waist.points.first()?;
                let less = before - waist.value;
                let is_real = less > 0.0 && days_between(first, waist.day) >= LEAST_DAYS_TO_COMPARE;
                is_real.then(|| format!("{} less since {}", value_text(less, &waist.unit), since(first)))
            }
            _ => {
                let now = health.measure(name)?;
                now.target?;
                let (first, _) = *now.points.first()?;
                let (was, is) = (now.left_to_target(now.points.first()?.1)?, now.left_to_target(now.value)?);
                let is_real = was > is && days_between(first, now.day) >= LEAST_DAYS_TO_COMPARE;
                let closer = value_text(((was - is) * 100.0).round() / 100.0, &now.unit);
                is_real.then(|| format!("{closer} closer since {}", since(first)))
            }
        }
    }

    fn plain(&self, name: &str, now: Option<&MeasureNow>) -> Told {
        let thing = Thing::named(name);
        let why = match name {
            LDL | HBA1C => "Your doctor says when to test and what is good for you.".to_owned(),
            MUSCLE => "Home scales measure muscle roughly. Take the same line of the scale each time, and look at the direction.".to_owned(),
            _ => thing.map(|thing| format!("{}.", thing.about)).unwrap_or_default(),
        };
        let Some(now) = now else { return Told { why, ..Told::default() } };
        let from = if name == MUSCLE { From::Scale } else { From::Hand };
        let days = days_between(now.day, self.today);
        let (toward, is_good) = toward(name, now, self.today);
        let is_old = days >= WAIST_IS_OLD_AFTER;
        let next = match toward {
            _ if matches!(name, LDL | HBA1C) => "ask your doctor when to test next".to_owned(),
            _ if is_old => format!("measure again, last time was {days} days ago"),
            Some(toward) => toward,
            None => "T sets a target, then Life shows the way to it".to_owned(),
        };
        let change = now.since_last.map(|change| match signed(change).as_str() {
            "0" => "same as before".to_owned(),
            change => format!("{change} since the last time"),
        });
        Told {
            value: told(name, now.value, &now.unit),
            under: String::new(),
            from: self.from(from, now.day),
            here: change.unwrap_or_default(),
            aim: now
                .target
                .map(|target| format!("{}, your target", told(name, target, &now.unit)))
                .unwrap_or_default(),
            next,
            why,
            is_good,
            ..Told::default()
        }
    }

    pub fn measured(&self, health: &Health) -> Vec<Measured> {
        let names = THINGS.iter().map(|thing| thing.name.to_owned());
        let names = names.chain(self.tracked.own().into_iter().map(|own| own.name));
        names.filter_map(|name| self.one_measured(&name, health)).collect()
    }

    fn one_measured(&self, name: &str, health: &Health) -> Option<Measured> {
        let now = health.measure(name);
        let from = |day| match name {
            WEIGHT if self.scale_days.contains(&day) => From::Scale,
            BODY_FAT if health.body_fat_is_calculated => From::Tape,
            BODY_FAT | MUSCLE => From::Scale,
            ENDURANCE => self.fitness_now().map_or(From::Hand, |(from, _)| from),
            _ if self.is_from_the_watch(name, day) => From::Watch,
            _ => From::Hand,
        };
        let week = |aim: f64, unit| self.this_week(name).map(|value| Week { value, aim, unit });
        let this_week = match name {
            ENDURANCE => week(BRISK_MINUTES_A_WEEK, "brisk min"),
            STRENGTH => week(STRENGTH_DAYS_A_WEEK, "days"),
            _ => None,
        };
        let aim = match name {
            SLEEP => Some(Aim { from: Some(MINUTES_ASLEEP), below: None, lower_below: None }),
            WAIST => Some(Aim { from: None, below: self.half_of_height(&now?.unit), lower_below: None }),
            PRESSURE => {
                Some(Aim { from: None, below: Some(HIGH_AT_HOME.0), lower_below: Some(HIGH_AT_HOME.1) })
            }
            STEPS => Some(Aim { from: Some(STEPS_A_DAY), below: None, lower_below: None }),
            _ => None,
        };
        let mut also = Vec::new();
        if let Some(tape) =
            health.fat_by_tape.as_ref().filter(|_| name == BODY_FAT && !health.body_fat_is_calculated)
        {
            also.push(Also { source: From::Tape, value: tape.value.round(), day: tape.day });
        }
        if let Some((source, (day, value))) = self.other_fitness().filter(|_| name == ENDURANCE) {
            also.push(Also { source, value, day });
        }
        let pressure = self.pressure.filter(|_| name == PRESSURE);
        if now.is_none() && this_week.is_none() {
            return None;
        }
        let day = pressure.map(|pressure| pressure.day).or(now.map(|now| now.day));
        Some(Measured {
            name: name.to_owned(),
            title: title_of_thing(name),
            source: day.map(from),
            value: pressure.map(|pressure| pressure.upper).or(now.map(|now| now.value)),
            lower: pressure.map(|pressure| pressure.lower),
            highest_today: pressure
                .and_then(|pressure| pressure.highest_today)
                .map(|(upper, lower)| [upper, lower]),
            readings: pressure.map(|pressure| pressure.readings),
            mean_of_days: pressure.filter(|pressure| pressure.is_a_mean()).map(|pressure| pressure.days),
            unit: now.map(|now| now.unit.clone()),
            day,
            aim,
            this_week,
            regularity: self.regularity.filter(|_| name == SLEEP),
            shown: self.tracked.is_shown(name, true),
            also,
        })
    }
}

fn counted_points(points: i64) -> String {
    let sign = if points > 0 { "+" } else { "-" };
    format!("{sign}{}", counted(points.abs(), "point"))
}

fn toward(name: &str, now: &MeasureNow, today: Date) -> (Option<String>, bool) {
    let Some(left) = now.left_to_target(now.value) else { return (None, false) };
    if left == 0.0 {
        return (Some("reached, keep it".to_owned()), true);
    }
    let left_told = value_text((left * 100.0).round() / 100.0, &now.unit);
    let whole = (now.way_from - now.target.unwrap_or(now.value)).abs();
    let near = match name {
        WEIGHT => crate::health::converted(NEAR_IN_WEIGHT, "kg", &now.unit).unwrap_or(NEAR_IN_WEIGHT),
        _ => whole * NEAR_SHARE,
    };
    let is_moving = now.per_week.and_then(|pace| now.moves_toward_target(pace));
    let told = match (now.reaches_on, is_moving) {
        _ if left <= near => format!("only {left_told} left, go on as you do"),
        (Some(day), _) => {
            format!("go on as you do: there about {}", day_told_ahead(day, today))
        }
        (None, Some(false)) => {
            format!("{left_told} left, and the weeks go the other way. Choose one small change for this week")
        }
        _ => format!("{left_told} left. Choose one small change for this week"),
    };
    (Some(told), false)
}

fn day_told_ahead(day: Date, today: Date) -> String {
    let format = if day.year() == today.year() { "%-d %b" } else { "%-d %b %Y" };
    day.strftime(format).to_string()
}

fn pressure_now(pressures: &[Reading], today: Date) -> Option<Pressure> {
    let last = pressures.last()?;
    let of_today = if last.day == today { last.all.as_slice() } else { &[] };
    let very_high_now = of_today.last().and_then(|(upper, lower)| Alarm::of(*upper, *lower));
    let highest =
        |one: &&(f64, f64), other: &&(f64, f64)| Alarm::rank(**one).total_cmp(&Alarm::rank(**other));
    let highest_today = of_today.iter().max_by(highest).copied().filter(|_| of_today.len() > 1);
    let since = days_before(today, READINGS_KEPT_IN_SIGHT - 1);
    let recent: Vec<&Reading> = pressures.iter().filter(|one| one.day >= since).collect();
    let is_a_mean = recent.len() >= DAYS_FOR_THE_MEAN_PRESSURE;
    let counted = if is_a_mean { recent } else { vec![last] };
    let all: Vec<(f64, f64)> = counted.iter().flat_map(|one| one.all.iter().copied()).collect();
    let mean = |of: fn(&(f64, f64)) -> f64| (all.iter().map(of).sum::<f64>() / all.len() as f64).round();
    Some(Pressure {
        upper: mean(|one| one.0),
        lower: mean(|one| one.1),
        day: last.day,
        days: counted.len(),
        readings: all.len(),
        very_high_now,
        highest_today,
    })
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Week {
    pub value: f64,
    pub aim: f64,
    pub unit: &'static str,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Aim {
    pub from: Option<f64>,
    pub below: Option<f64>,
    pub lower_below: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Also {
    pub source: From,
    pub value: f64,
    pub day: Date,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Measured {
    pub name: String,
    pub title: String,
    pub source: Option<From>,
    pub value: Option<f64>,
    pub lower: Option<f64>,
    pub highest_today: Option<[f64; 2]>,
    pub readings: Option<usize>,
    pub mean_of_days: Option<usize>,
    pub unit: Option<String>,
    pub day: Option<Date>,
    pub aim: Option<Aim>,
    pub this_week: Option<Week>,
    pub regularity: Option<Regularity>,
    pub shown: bool,
    pub also: Vec<Also>,
}
