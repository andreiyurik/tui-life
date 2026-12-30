use crate::place::Place;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};

pub const A_DAY: i32 = 24 * 60;
pub const HORIZON: f64 = -0.833;
pub const TOP_OF_GOLD: f64 = 6.0;
pub const TOP_OF_BLUE: f64 = -4.0;
pub const TOP_OF_NIGHT: f64 = -6.0;
const STEP: i32 = 5;
const SAMPLES: i32 = 2 * A_DAY / STEP;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Light {
    Night,
    Blue,
    Golden,
    Day,
}

impl Light {
    pub fn at_height(height: f64) -> Self {
        match height {
            height if height >= TOP_OF_GOLD => Self::Day,
            height if height >= TOP_OF_BLUE => Self::Golden,
            height if height >= TOP_OF_NIGHT => Self::Blue,
            _ => Self::Night,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    pub from: i32,
    pub to: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
    pub at: i32,
    pub is_rising: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Parts {
    Never,
    AroundNoon(Span),
    Apart { morning: Option<Span>, evening: Option<Span> },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sun {
    StaysUp,
    StaysDown,
    Turns { up: Option<i32>, down: Option<i32> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Daylight {
    pub day: Date,
    heights: Vec<f64>,
}

fn height_of_the_sun(place: &Place, moment: Timestamp) -> f64 {
    const DAYS_TO_2000: f64 = 10_957.5;
    const MINUTES_A_DEGREE: f64 = 4.0;
    let days = moment.as_second() as f64 / 86_400.0 - DAYS_TO_2000;
    let century = days / 36_525.0;
    let mean =
        (280.466_46 + century * (36_000.769_83 + 0.000_303_2 * century)).rem_euclid(360.0).to_radians();
    let anomaly = (357.529_11 + century * (35_999.050_29 - 0.000_153_7 * century)).to_radians();
    let eccentricity = 0.016_708_634 - century * (0.000_042_037 + 0.000_000_126_7 * century);
    let center = (1.914_602 - century * (0.004_817 + 0.000_014 * century)) * anomaly.sin()
        + (0.019_993 - 0.000_101 * century) * (2.0 * anomaly).sin()
        + 0.000_289 * (3.0 * anomaly).sin();
    let node = (125.04 - 1_934.136 * century).to_radians();
    let seen = mean + (center - 0.005_69 - 0.004_78 * node.sin()).to_radians();
    let tilt = (23.439_291_1 - 0.013_004_2 * century + 0.002_56 * node.cos()).to_radians();
    let declination = (tilt.sin() * seen.sin()).asin();
    let bend = (tilt / 2.0).tan().powi(2);
    let sundial = bend * (2.0 * mean).sin() - 2.0 * eccentricity * anomaly.sin()
        + 4.0 * eccentricity * bend * anomaly.sin() * (2.0 * mean).cos()
        - 0.5 * bend * bend * (4.0 * mean).sin()
        - 1.25 * eccentricity * eccentricity * (2.0 * anomaly).sin();
    let minutes = (days + 0.5).rem_euclid(1.0) * f64::from(A_DAY)
        + MINUTES_A_DEGREE * (sundial.to_degrees() + place.longitude());
    let angle = (minutes / MINUTES_A_DEGREE - 180.0).to_radians();
    let latitude = place.latitude().to_radians();
    let sine = latitude.sin() * declination.sin() + latitude.cos() * declination.cos() * angle.cos();
    sine.clamp(-1.0, 1.0).asin().to_degrees()
}

pub fn moment_at(day: Date, minute: i32, zone: &TimeZone) -> Timestamp {
    let clock = day.at(0, 0, 0, 0).saturating_add(i64::from(minute).minutes());
    zone.to_timestamp(clock).unwrap_or(Timestamp::MAX)
}

impl Daylight {
    pub fn of(place: &Place, day: Date, zone: &TimeZone) -> Self {
        let height = |sample: i32| height_of_the_sun(place, moment_at(day, sample * STEP, zone));
        Self { day, heights: (0..=SAMPLES).map(height).collect() }
    }

    pub fn height_at(&self, minute: i32) -> f64 {
        let minute = minute.clamp(0, 2 * A_DAY - 1);
        let (before, after) = ((minute / STEP) as usize, (minute / STEP + 1) as usize);
        let way = f64::from(minute % STEP) / f64::from(STEP);
        self.heights[before] + (self.heights[after] - self.heights[before]) * way
    }

    pub fn is_up_at(&self, minute: i32) -> bool {
        self.height_at(minute) >= HORIZON
    }

    pub fn turns_at(&self, height: f64) -> Vec<Turn> {
        let pairs = self.heights.windows(2).enumerate();
        pairs
            .filter(|(_, pair)| (pair[0] < height) != (pair[1] < height))
            .map(|(index, pair)| {
                let way = (height - pair[0]) / (pair[1] - pair[0]);
                let at = (index as f64 + way) * f64::from(STEP);
                Turn { at: at.round() as i32, is_rising: pair[1] > pair[0] }
            })
            .collect()
    }

    pub fn spans_of(&self, light: Light) -> Vec<Span> {
        let mut edges: Vec<i32> = [TOP_OF_NIGHT, TOP_OF_BLUE, TOP_OF_GOLD]
            .into_iter()
            .flat_map(|height| self.turns_at(height))
            .map(|turn| turn.at)
            .chain([0, 2 * A_DAY])
            .collect();
        edges.sort_unstable();
        edges.dedup();
        edges
            .windows(2)
            .map(|pair| Span { from: pair[0], to: pair[1] })
            .filter(|span| Light::at_height(self.height_at(span.from.midpoint(span.to))) == light)
            .collect()
    }

    pub fn golden_after(&self, now: i32) -> Option<Span> {
        self.spans_of(Light::Golden).into_iter().find(|span| span.to > now)
    }

    pub fn sun_turns_after(&self, now: i32) -> Option<Turn> {
        self.turns_at(HORIZON).into_iter().find(|turn| turn.at > now)
    }

    fn noon(&self) -> i32 {
        let today = self.heights.iter().take((A_DAY / STEP) as usize).enumerate();
        let highest = today.max_by(|(_, one), (_, other)| one.total_cmp(other));
        highest.map_or(A_DAY / 2, |(index, _)| index as i32 * STEP)
    }

    pub fn parts_of(&self, light: Light) -> Parts {
        let noon = self.noon();
        let mut spans = self.spans_of(light);
        spans.retain(|span| span.from < A_DAY);
        if let Some(span) = spans.iter().find(|span| (span.from..span.to).contains(&noon)) {
            return Parts::AroundNoon(*span);
        }
        let morning = spans.iter().rfind(|span| span.to <= noon).copied();
        let evening = spans.iter().find(|span| span.from > noon).copied();
        if morning.or(evening).is_none() { Parts::Never } else { Parts::Apart { morning, evening } }
    }

    pub fn sun(&self) -> Sun {
        let turns = self.turns_at(HORIZON);
        let last = |is_rising: bool| {
            let today = turns.iter().filter(|turn| turn.at < A_DAY && turn.is_rising == is_rising);
            today.map(|turn| turn.at).next_back()
        };
        match (last(true), last(false)) {
            (None, None) if self.is_up_at(self.noon()) => Sun::StaysUp,
            (None, None) => Sun::StaysDown,
            (up, down) => Sun::Turns { up, down },
        }
    }

    pub fn minutes_of_sun(&self) -> i32 {
        let turns = self.turns_at(HORIZON).into_iter().map(|turn| turn.at).filter(|at| *at < A_DAY);
        let edges: Vec<i32> = [0].into_iter().chain(turns).chain([A_DAY]).collect();
        let is_lit = |pair: &&[i32]| self.is_up_at(pair[0].midpoint(pair[1]));
        edges.windows(2).filter(is_lit).map(|pair| pair[1] - pair[0]).sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use jiff::tz::Offset;

    const WINTER: Date = date(2026, 12, 21);
    const SUMMER: Date = date(2026, 6, 21);
    const LONDON: (f64, f64) = (51.5, -0.1);
    const NEW_YORK: (f64, f64) = (40.7, -74.0);
    const SYDNEY: (f64, f64) = (-33.9, 151.2);
    const SINGAPORE: (f64, f64) = (1.3, 103.8);
    const REYKJAVIK: (f64, f64) = (64.1, -21.9);
    const TROMSO: (f64, f64) = (69.6, 19.0);
    const LONGYEARBYEN: (f64, f64) = (78.2, 15.6);

    fn daylight((latitude, longitude): (f64, f64), day: Date, hours: i8) -> Daylight {
        let place = Place::at(latitude, longitude).unwrap();
        Daylight::of(&place, day, &TimeZone::fixed(Offset::constant(hours)))
    }

    fn minute(clock: &str) -> i32 {
        let (hours, minutes) = clock.split_once(':').unwrap();
        hours.parse::<i32>().unwrap() * 60 + minutes.parse::<i32>().unwrap()
    }

    fn assert_near(told: Option<i32>, published: &str, what: &str) {
        let told = told.unwrap_or_else(|| panic!("{what}: none, published {published}"));
        assert!((told - minute(published)).abs() <= 1, "{what}: {told}, published {published}");
    }

    #[test]
    fn sunrise_sunset_and_civil_twilight_are_those_of_the_us_naval_observatory() {
        let published = [
            (LONDON, date(2026, 12, 30), 0, ["07:26", "08:06", "16:00", "16:40"]),
            (LONDON, SUMMER, 0, ["02:55", "03:43", "20:22", "21:09"]),
            (NEW_YORK, SUMMER, -4, ["04:52", "05:25", "20:31", "21:04"]),
            (SYDNEY, WINTER, 11, ["05:11", "05:41", "20:06", "20:35"]),
            (SINGAPORE, date(2026, 3, 20), 8, ["06:48", "07:09", "19:16", "19:36"]),
            (REYKJAVIK, WINTER, 0, ["10:02", "11:21", "15:30", "16:49"]),
        ];
        for (place, day, hours, [dawn, rise, set, dusk]) in published {
            let light = daylight(place, day, hours);
            let turn = |height: f64, is_rising: bool| {
                light
                    .turns_at(height)
                    .into_iter()
                    .find(|turn| turn.is_rising == is_rising)
                    .map(|turn| turn.at)
            };
            for (height, is_rising, time) in [
                (TOP_OF_NIGHT, true, dawn),
                (HORIZON, true, rise),
                (HORIZON, false, set),
                (TOP_OF_NIGHT, false, dusk),
            ] {
                assert_near(turn(height, is_rising), time, &format!("{place:?} {day} {height}"));
            }
        }
    }

    #[test]
    fn the_golden_and_the_blue_hour_follow_the_published_heights_of_the_sun() {
        let light = daylight(LONDON, date(2026, 12, 30), 0);
        let told = |kind: Light| match light.parts_of(kind) {
            Parts::Apart { morning: Some(morning), evening: Some(evening) } => {
                [morning.from, morning.to, evening.from, evening.to]
            }
            other => panic!("{other:?}"),
        };
        let golden = ["07:41", "09:06", "15:00", "16:25"];
        let blue = ["07:26", "07:41", "16:25", "16:40"];
        for (kind, published) in [(Light::Golden, golden), (Light::Blue, blue)] {
            for (at, time) in told(kind).into_iter().zip(published) {
                assert_near(Some(at), time, &format!("{kind:?}"));
            }
        }
    }

    #[test]
    fn a_sun_that_sets_after_midnight_and_one_that_never_sets_or_rises_are_told() {
        let night = daylight(REYKJAVIK, SUMMER, 0);
        let Sun::Turns { up, down } = night.sun() else { panic!("{:?}", night.sun()) };
        assert_near(down, "00:02", "sunset");
        assert_near(up, "02:56", "sunrise");
        assert!(night.spans_of(Light::Night).is_empty() && night.spans_of(Light::Blue).is_empty());
        assert_eq!(daylight(TROMSO, SUMMER, 2).sun(), Sun::StaysUp);
        assert_eq!(daylight(TROMSO, SUMMER, 2).minutes_of_sun(), A_DAY);
        let dark = daylight(TROMSO, WINTER, 1);
        assert_eq!((dark.sun(), dark.minutes_of_sun()), (Sun::StaysDown, 0));
        let dawn = dark.turns_at(TOP_OF_NIGHT)[0].at;
        assert_near(Some(dawn), "09:30", "civil twilight");
    }

    #[test]
    fn a_golden_hour_may_last_over_noon_over_midnight_or_never_come() {
        assert!(matches!(daylight(REYKJAVIK, WINTER, 0).parts_of(Light::Golden), Parts::AroundNoon(_)));
        let Parts::Apart { evening: Some(evening), .. } = daylight(TROMSO, SUMMER, 2).parts_of(Light::Golden)
        else {
            panic!("no golden evening")
        };
        assert!(evening.from < A_DAY && evening.to > A_DAY, "{evening:?}");
        let bright = daylight(LONGYEARBYEN, SUMMER, 2);
        assert_eq!((bright.parts_of(Light::Golden), bright.golden_after(0)), (Parts::Never, None));
        let polar = daylight(LONGYEARBYEN, WINTER, 1);
        assert_eq!((polar.parts_of(Light::Golden), polar.sun()), (Parts::Never, Sun::StaysDown));
    }

    #[test]
    fn after_the_last_golden_hour_of_today_the_next_one_is_tomorrow() {
        let light = daylight(LONDON, date(2026, 12, 30), 0);
        let next = light.golden_after(minute("21:40")).unwrap();
        assert_near(Some(next.from - A_DAY), "07:41", "tomorrow");
        let rise = light.sun_turns_after(minute("21:40")).unwrap();
        assert!(rise.is_rising && rise.at > A_DAY);
        assert_eq!(light.golden_after(next.from).unwrap(), next);
    }

    #[test]
    fn the_hours_of_a_day_when_the_clocks_change_are_those_on_the_wall() {
        let zone = TimeZone::posix("GMT0BST,M3.5.0/1,M10.5.0").unwrap();
        let place = Place::at(LONDON.0, LONDON.1).unwrap();
        let rise = |day: Date| match Daylight::of(&place, day, &zone).sun() {
            Sun::Turns { up: Some(up), .. } => up,
            other => panic!("{other:?}"),
        };
        let difference = rise(date(2026, 3, 29)) - rise(date(2026, 3, 28));
        assert!((57..=59).contains(&difference), "{difference}");
    }
}
