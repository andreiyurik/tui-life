use crate::day_left::{DAY_ENDS, DAY_STARTS};
use crate::daylight::{
    A_DAY, Daylight, Light, Parts, Span, Sun, TOP_OF_BLUE, TOP_OF_GOLD, TOP_OF_NIGHT, moment_at,
};
use crate::hours::clock_time;
use crate::place::{Cities, Place};
use crate::text::short_length;
use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::TimeZone;

const ONLY_EMBER: f64 = -1.0;
const ONLY_GOLD: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Piece {
    pub span: Span,
    pub light: Light,
    pub warmth: [f32; 2],
    pub is_past: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    Golden,
    Strong,
    Plain,
    Quiet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Word {
    pub text: String,
    pub voice: Voice,
}

impl Word {
    pub fn new(text: impl Into<String>, voice: Voice) -> Self {
        Self { text: text.into(), voice }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum When {
    Now,
    Today,
    Tomorrow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GoldenHour {
    pub when: When,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    GoldenHour,
    Sun,
    BlueHour,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    Whole(String),
    Halves { morning: String, evening: String },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub subject: Subject,
    pub name: &'static str,
    pub told: Told,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    pub title: &'static str,
    pub halves: [&'static str; 2],
    pub rows: [Row; 3],
    pub length: String,
    pub place_from_long_to_short: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct LightOfDay {
    pub place: Place,
    pub is_a_guess: bool,
    pub daylight: Daylight,
    zone: TimeZone,
}

impl LightOfDay {
    pub fn over(typed: Option<&Place>, cities: &Cities, day: Date, zone: &TimeZone) -> Option<Self> {
        let guess = || cities.of_the_zone(zone.iana_name()?);
        let place = typed.or_else(guess)?.clone();
        let daylight = Daylight::of(&place, day, zone);
        Some(Self { is_a_guess: typed.is_none(), daylight, place, zone: zone.clone() })
    }

    pub fn is_still_right(&self, typed: Option<&Place>, day: Date, zone: &TimeZone) -> bool {
        let is_same_place = match typed {
            Some(typed) => !self.is_a_guess && *typed == self.place,
            None => self.is_a_guess,
        };
        is_same_place && self.daylight.day == day && self.zone == *zone
    }

    pub fn minute_of(&self, now: Timestamp) -> i32 {
        let since = self.zone.to_datetime(now).duration_since(self.daylight.day.at(0, 0, 0, 0));
        since.as_secs().div_euclid(60) as i32
    }

    pub fn golden_hour_after(&self, minute: i32) -> Option<GoldenHour> {
        let span = self.daylight.golden_after(minute)?;
        let when = match span.from {
            from if from <= minute => When::Now,
            from if from < A_DAY => When::Today,
            _ => When::Tomorrow,
        };
        Some(GoldenHour { when, span })
    }

    pub fn golden_hour_at(&self, minute: i32) -> Option<Span> {
        self.golden_hour_after(minute).filter(|golden| golden.when == When::Now).map(|golden| golden.span)
    }

    pub fn pieces(&self, now: i32) -> Vec<Piece> {
        let running = self.golden_hour_at(now);
        let heights = [TOP_OF_NIGHT, TOP_OF_BLUE, ONLY_EMBER, ONLY_GOLD, TOP_OF_GOLD];
        let turns = heights.into_iter().flat_map(|height| self.daylight.turns_at(height));
        let mut cuts: Vec<i32> = turns.map(|turn| turn.at).chain([DAY_STARTS, now, DAY_ENDS]).collect();
        cuts.retain(|at| (DAY_STARTS..=DAY_ENDS).contains(at));
        cuts.sort_unstable();
        cuts.dedup();
        let warmth_at = |minute: i32| {
            let way = (self.daylight.height_at(minute) - ONLY_EMBER) / (ONLY_GOLD - ONLY_EMBER);
            way.clamp(0.0, 1.0) as f32
        };
        let piece = |pair: &[i32]| {
            let (from, to) = (pair[0], pair[1]);
            let middle = from.midpoint(to);
            let is_running = running.is_some_and(|span| (span.from..span.to).contains(&middle));
            Piece {
                span: Span { from, to },
                light: Light::at_height(self.daylight.height_at(middle)),
                warmth: [from, to].map(warmth_at),
                is_past: middle < now && !is_running,
            }
        };
        cuts.windows(2).map(piece).collect()
    }

    fn time_until(&self, now: Timestamp, minute: i32) -> String {
        let minutes_since_1970 = |moment: Timestamp| moment.as_second().div_euclid(60);
        let then = moment_at(self.daylight.day, minute, &self.zone);
        let left = minutes_since_1970(then) - minutes_since_1970(now);
        short_length(u32::try_from(left).unwrap_or_default())
    }

    pub fn golden_hour_told_after(&self, minute: i32) -> Option<String> {
        let GoldenHour { when, span } = self.golden_hour_after(minute)?;
        let about = if self.is_a_guess { "about " } else { "" };
        let (from, to) = (clock(span.from), clock(span.to));
        Some(match when {
            When::Now => format!("until {about}{to}"),
            When::Today => format!("{about}{from}-{to}"),
            When::Tomorrow => format!("tomorrow {about}{from}-{to}"),
        })
    }

    fn golden_hour_told(&self, now: Timestamp) -> [Vec<Word>; 2] {
        let minute = self.minute_of(now);
        let hour = self.golden_hour_after(minute).zip(self.golden_hour_told_after(minute));
        let Some((GoldenHour { when, span }, time)) = hour else {
            let none = vec![Word::new("no golden hour today", Voice::Plain)];
            return [none.clone(), none];
        };
        let aside = match when {
            When::Now => format!(", {} left", self.time_until(now, span.to)),
            When::Today => format!(", in {}", self.time_until(now, span.from)),
            When::Tomorrow => String::new(),
        };
        let short =
            vec![Word::new("golden hour", Voice::Golden), Word::new(format!(" {time}"), Voice::Strong)];
        let long = short.iter().cloned().chain([Word::new(aside, Voice::Quiet)]).collect();
        [long, short]
    }

    fn sun_told(&self, minute: i32) -> Vec<Word> {
        let Some(turn) = self.daylight.sun_turns_after(minute) else {
            let stays = if self.daylight.is_up_at(minute) { "up" } else { "down" };
            return vec![Word::new(format!("   the sun stays {stays}"), Voice::Quiet)];
        };
        let name = if turn.is_rising { "sunrise" } else { "sunset" };
        vec![Word::new(format!("   {name} "), Voice::Quiet), Word::new(clock(turn.at), Voice::Plain)]
    }

    pub fn line_from_long_to_short(&self, now: Timestamp) -> [Vec<Word>; 3] {
        let [long, short] = self.golden_hour_told(now);
        let whole = long.iter().cloned().chain(self.sun_told(self.minute_of(now))).collect();
        [whole, long, short]
    }

    pub fn summary(&self) -> Summary {
        Summary {
            title: "Light of today",
            halves: ["morning", "evening"],
            rows: [
                Row { subject: Subject::GoldenHour, name: "golden hour", told: self.golden_hours() },
                Row { subject: Subject::Sun, name: "sun", told: self.turns_told() },
                Row { subject: Subject::BlueHour, name: "blue hour", told: self.parts_told(Light::Blue) },
            ],
            length: self.length_told(),
            place_from_long_to_short: self.place_told(),
        }
    }

    pub fn golden_hours(&self) -> Told {
        self.parts_told(Light::Golden)
    }

    fn parts_told(&self, light: Light) -> Told {
        let told = |span: Option<Span>| span.map_or_else(|| "not today".to_owned(), span_told);
        match self.daylight.parts_of(light) {
            Parts::Never => Told::Whole("not today".to_owned()),
            Parts::AroundNoon(span) => Told::Whole(format!("{}, noon too", span_told(span))),
            Parts::Apart { morning, evening } => {
                Told::Halves { morning: told(morning), evening: told(evening) }
            }
        }
    }

    fn turns_told(&self) -> Told {
        let told = |way: &str, at: Option<i32>| match at {
            Some(at) => format!("{way} {}", clock(at)),
            None => format!("not {way}"),
        };
        match self.daylight.sun() {
            Sun::StaysUp => Told::Whole("up all day".to_owned()),
            Sun::StaysDown => Told::Whole("down all day".to_owned()),
            Sun::Turns { up, down } => Told::Halves { morning: told("up", up), evening: told("down", down) },
        }
    }

    fn length_told(&self) -> String {
        match self.daylight.minutes_of_sun() {
            0 => "no daylight".to_owned(),
            A_DAY => "daylight day and night".to_owned(),
            minutes => format!("{} of daylight", short_length(minutes as u32)),
        }
    }

    fn place_told(&self) -> Vec<String> {
        if self.is_a_guess {
            let short = format!("about {}", self.place);
            vec![format!("{short}, from the time zone"), short]
        } else {
            vec![self.place.to_string()]
        }
    }
}

fn clock(minute: i32) -> String {
    clock_time(minute.unsigned_abs())
}

fn span_told(span: Span) -> String {
    if span.from == 0 {
        return format!("until {}", clock(span.to));
    }
    format!("{}-{}", clock(span.from), clock(span.to))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::{DateTime, date};

    const DAY: Date = date(2026, 12, 30);
    const LONDON: (f64, f64) = (51.5, -0.1);
    const SVALBARD: (f64, f64) = (78.2, 15.6);

    fn light_in(zone: &TimeZone, (latitude, longitude): (f64, f64), day: Date) -> LightOfDay {
        let place = Place::at(latitude, longitude).unwrap();
        LightOfDay::over(Some(&place), &Cities::default(), day, zone).unwrap()
    }

    fn said(words: &[Word]) -> String {
        words.iter().map(|word| word.text.as_str()).collect()
    }

    fn told(light: &LightOfDay, now: DateTime) -> String {
        said(&light.line_from_long_to_short(light.zone.to_timestamp(now).unwrap())[0])
    }

    #[test]
    fn the_line_tells_the_golden_hour_that_runs_the_next_one_and_the_one_of_tomorrow() {
        let london = light_in(&TimeZone::UTC, LONDON, DAY);
        for (hour, minute, line) in [
            (12, 20, "golden hour 14:59-16:25, in 2h39m   sunset 16:00"),
            (15, 40, "golden hour until 16:25, 45m left   sunset 16:00"),
            (21, 40, "golden hour tomorrow 07:41-09:07   sunrise 08:06"),
        ] {
            assert_eq!(told(&london, DAY.at(hour, minute, 0, 0)), line);
        }
    }

    #[test]
    fn what_never_comes_is_told_calmly() {
        for (day, stays) in [(date(2026, 6, 21), "up"), (date(2026, 12, 21), "down")] {
            let north = light_in(&TimeZone::UTC, SVALBARD, day);
            let line = format!("no golden hour today   the sun stays {stays}");
            assert_eq!(told(&north, day.at(12, 0, 0, 0)), line);
            let summary = north.summary();
            assert_eq!(summary.rows[0].told, Told::Whole("not today".to_owned()));
            assert_eq!(summary.rows[1].told, Told::Whole(format!("{stays} all day")));
        }
    }

    #[test]
    fn the_summary_tells_the_halves_of_the_day() {
        let summary = light_in(&TimeZone::UTC, LONDON, DAY).summary();
        let halves = |morning: &str, evening: &str| Told::Halves {
            morning: morning.to_owned(),
            evening: evening.to_owned(),
        };
        assert_eq!(
            summary.rows.map(|row| row.told),
            [
                halves("07:41-09:07", "14:59-16:25"),
                halves("up 08:06", "down 16:00"),
                halves("07:26-07:41", "16:25-16:40"),
            ]
        );
        assert_eq!(summary.length, "7h54m of daylight");
        assert_eq!(summary.place_from_long_to_short, ["51.5 N 0.1 W"]);
    }

    #[test]
    fn a_guess_is_told_as_one_and_no_place_is_no_light() {
        let cities = Cities::read("GB\t+513030-0000731\tEurope/London", "L Europe/London GB");
        for name in ["Europe/London", "GB"] {
            let zone = TimeZone::get(name).unwrap();
            let guessed = LightOfDay::over(None, &cities, DAY, &zone).unwrap();
            assert_eq!(
                guessed.summary().place_from_long_to_short,
                ["about London, from the time zone", "about London"]
            );
            assert!(
                told(&guessed, DAY.at(12, 0, 0, 0)).starts_with("golden hour about 14:59-16:25, in 2h59m")
            );
            assert!(guessed.is_still_right(None, DAY, &zone));
            assert!(!guessed.is_still_right(Some(&guessed.place), DAY, &zone));
        }
        assert_eq!(LightOfDay::over(None, &cities, DAY, &TimeZone::UTC), None);
    }

    #[test]
    fn the_time_until_is_the_time_that_passes_when_the_clocks_change() {
        let sydney = TimeZone::get("Australia/Sydney").unwrap();
        let spring = light_in(&sydney, (-33.9, 151.2), date(2026, 10, 4));
        assert!(told(&spring, date(2026, 10, 4).at(1, 50, 0, 0)).contains("06:13-07:02, in 3h23m"));
        let new_york = TimeZone::get("America/New_York").unwrap();
        let autumn = light_in(&new_york, (40.7, -74.0), date(2026, 11, 1));
        assert!(told(&autumn, date(2026, 11, 1).at(0, 30, 0, 0)).contains("in 6h39m"));
        let half_past_one: Timestamp = "2026-11-01T05:30:00Z".parse().unwrap();
        let until = |now: Timestamp| said(&autumn.line_from_long_to_short(now)[1]);
        assert!(until(half_past_one).contains("in 5h39m"), "{}", until(half_past_one));
        let once_more: Timestamp = "2026-11-01T06:30:00Z".parse().unwrap();
        assert!(until(once_more).contains("in 4h39m"), "{}", until(once_more));
    }
}
