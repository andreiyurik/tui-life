use jiff::civil::{Date, Time};
use jiff::tz::{Offset, TimeZone};
use jiff::{Timestamp, ToSpan};
use life_core::Snapshot;
use life_core::day_left::{DayLeft, share_of_day};
use life_core::daylight::Light;
use life_core::hours::clock;
use life_core::light_of_day::{LightOfDay, Piece, Told};
use life_core::place::{Cities, Found, Place};

const HOURS_SHOWN: [i32; 5] = [9, 12, 15, 18, 21];
const MORNING_ENDS: i32 = 12 * 60;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Moment {
    pub day: Date,
    pub minute: i32,
    pub zone: String,
    pub minutes_from_greenwich: i32,
}

impl Moment {
    pub(crate) fn zone(&self) -> TimeZone {
        TimeZone::get(&self.zone).unwrap_or_else(|_| {
            let offset = Offset::from_seconds(self.minutes_from_greenwich * 60);
            offset.map_or(TimeZone::UTC, TimeZone::fixed)
        })
    }

    fn time(&self) -> Time {
        let minute = self.minute.clamp(0, 24 * 60 - 1);
        Time::midnight().wrapping_add(minute.minutes())
    }

    fn timestamp(&self) -> Timestamp {
        let moment = self.day.to_datetime(self.time()).to_zoned(self.zone());
        moment.map(|moment| moment.timestamp()).unwrap_or_default()
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct NowPage {
    pub now_at: f32,
    pub left: String,
    pub told: String,
    pub is_evening: bool,
    pub is_sun_up: bool,
    pub question: String,
    pub bands: Vec<Band>,
    pub events: Vec<EventSpan>,
    pub hours: Vec<HourMark>,
    pub golden: Option<GoldenLine>,
    pub next: Vec<NextEvent>,
    pub place: Option<PlaceLine>,
}

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum LightKind {
    Night,
    Blue,
    Golden,
    Day,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Band {
    pub from: f32,
    pub to: f32,
    pub light: LightKind,
    pub warmth_from: f32,
    pub warmth_to: f32,
    pub is_past: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct EventSpan {
    pub from: f32,
    pub to: f32,
    pub is_over: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HourMark {
    pub at: f32,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GoldenLine {
    pub is_now: bool,
    pub told: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct NextEvent {
    pub title: String,
    pub time: String,
    pub told: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PlaceLine {
    pub name: String,
    pub is_a_guess: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct PlaceFound {
    pub name: String,
    pub aside: String,
}

impl From<Found> for PlaceFound {
    fn from(found: Found) -> Self {
        Self { name: found.place.to_string(), aside: found.aside }
    }
}

impl From<Piece> for Band {
    fn from(piece: Piece) -> Self {
        let [warmth_from, warmth_to] = piece.warmth;
        Self {
            from: share_of_day(piece.span.from),
            to: share_of_day(piece.span.to),
            light: match piece.light {
                Light::Night => LightKind::Night,
                Light::Blue => LightKind::Blue,
                Light::Golden => LightKind::Golden,
                Light::Day => LightKind::Day,
            },
            warmth_from,
            warmth_to,
            is_past: piece.is_past,
        }
    }
}

#[derive(Default)]
pub(crate) struct Sky {
    pub cities: Cities,
    pub typed: Option<Place>,
}

impl Sky {
    fn over(&self, day: Date, moment: &Moment) -> Option<LightOfDay> {
        LightOfDay::over(self.typed.as_ref(), &self.cities, day, &moment.zone())
    }

    pub(crate) fn golden_hours_on(&self, day: Date, moment: &Moment) -> Option<String> {
        match self.over(day, moment)?.golden_hours() {
            Told::Whole(told) => Some(told),
            Told::Halves { morning, evening } => Some(format!("{morning}, {evening}")),
        }
    }
}

fn clock_of(minute: i32) -> String {
    clock(minute.unsigned_abs())
}

impl GoldenLine {
    fn of(light: &LightOfDay, now: Timestamp) -> Option<Self> {
        let [_, _, line] = light.line_from_long_to_short(now);
        let [_, time] = line.as_slice() else { return None };
        let is_now = light.golden_hour_at(light.minute_of(now)).is_some();
        Some(Self { is_now, told: time.text.trim().to_owned() })
    }
}

impl NowPage {
    pub(crate) fn of(moment: &Moment, sky: &Sky, data: &Snapshot) -> Self {
        let day = DayLeft::of(&data.today.entries, &data.today.from_last_night, moment.time());
        let light = sky.over(moment.day, moment);
        let on_the_dial = day.planned.iter().filter(|one| one.is_event && one.is_on_the_dial());
        let next = day.next().into_iter().next().unwrap_or_default();
        Self {
            now_at: share_of_day(day.now),
            left: day.in_large(),
            told: match day.is_before() {
                true => day.what_is_left().to_owned(),
                false => format!("left, {}", day.how_free()),
            },
            is_evening: day.is_evening(),
            is_sun_up: light.as_ref().is_some_and(|light| light.daylight.is_up_at(day.now)),
            question: match day.now {
                ..MORNING_ENDS => "What is the one thing today?".to_owned(),
                _ => "What is the one thing now?".to_owned(),
            },
            bands: light.iter().flat_map(|light| light.pieces(day.now)).map(Band::from).collect(),
            events: on_the_dial
                .map(|one| EventSpan {
                    from: share_of_day(one.from),
                    to: share_of_day(one.drawn_to),
                    is_over: one.is_over,
                })
                .collect(),
            hours: HOURS_SHOWN
                .map(|hour| HourMark { at: share_of_day(hour * 60), text: format!("{hour:02}") })
                .to_vec(),
            golden: light.as_ref().and_then(|light| GoldenLine::of(light, moment.timestamp())),
            next: next
                .into_iter()
                .map(|one| NextEvent { title: one.title, time: clock_of(one.at), told: one.when })
                .collect(),
            place: light
                .map(|light| PlaceLine { name: light.place.to_string(), is_a_guess: light.is_a_guess }),
        }
    }
}
