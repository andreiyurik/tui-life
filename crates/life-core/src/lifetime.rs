use crate::capture::day_of_countdown;
use crate::countdown::CountdownType;
use crate::schema::minutes_from_text;
use crate::series::days_between;
use crate::snapshot::Snapshot;
use crate::store::Store;
use crate::text::length_text;
use jiff::ToSpan;
use jiff::civil::{Date, date};
use serde_json::{Value, json};

pub const BORN: &str = "born";
pub const YEARS: &str = "life-years";
pub const SLEEP: &str = "life-sleep";
pub const WORK: &str = "life-work";
pub const CHORES: &str = "life-chores";
pub const MOST_YEARS: i16 = 120;
pub const HOW_TO_START: &str = "Press a in Life and type your birth date, like born 1990-05-31";
const SCHEMA: u32 = 1;
const MINUTES_A_DAY: u32 = 24 * 60;
const DAYS_A_YEAR: f64 = 365.25;
const DAYS_A_WEEK: usize = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub born: Option<Date>,
    pub years: i16,
    pub sleep: u32,
    pub work: u32,
    pub chores: u32,
}

impl Default for Plan {
    fn default() -> Self {
        Self { born: None, years: 80, sleep: 8 * 60, work: 6 * 60, chores: 4 * 60 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lifetime {
    pub born: Date,
    pub end: Date,
    pub age: i16,
    pub day_number: i64,
    pub total_days: i64,
    pub days_left: i64,
    plan: Plan,
    today: Date,
}

fn written_with_dots(text: &str) -> Option<Date> {
    let numbers: Option<Vec<i16>> = text.split(['.', '/']).map(|part| part.trim().parse().ok()).collect();
    let [day, month, year] = numbers?[..] else { return None };
    Date::new(year, month.try_into().ok()?, day.try_into().ok()?).ok()
}

pub fn birth_date(text: &str, today: Date) -> Option<Date> {
    let in_words = || {
        let day = day_of_countdown(text, CountdownType::Birthday, today)?;
        Date::new(day.year?, day.month, day.day).ok()
    };
    let earliest = date(today.year() - MOST_YEARS, 1, 1);
    written_with_dots(text).or_else(in_words).filter(|born| (earliest..=today).contains(born))
}

impl Plan {
    pub fn of(store: &Store) -> Self {
        let usual = Self::default();
        let value =
            |name: &str| store.record("setting", name)?.fields.get("value")?.as_str().map(str::to_owned);
        let length =
            |name: &str, usual: u32| value(name).and_then(|value| minutes_from_text(&value)).unwrap_or(usual);
        Self {
            born: value(BORN).and_then(|value| value.parse().ok()),
            years: value(YEARS).and_then(|value| value.parse().ok()).unwrap_or(usual.years),
            sleep: length(SLEEP, usual.sleep),
            work: length(WORK, usual.work),
            chores: length(CHORES, usual.chores),
        }
    }

    pub fn free(&self) -> u32 {
        MINUTES_A_DAY.saturating_sub(self.sleep + self.work + self.chores)
    }

    pub fn told_free(&self) -> String {
        length_text(self.free())
    }

    pub fn lifetime(&self, today: Date) -> Option<Lifetime> {
        let born = self.born.filter(|born| *born <= today)?;
        let end = born.saturating_add(self.years.years());
        let had_birthday = (today.month(), today.day()) >= (born.month(), born.day());
        Some(Lifetime {
            born,
            end,
            age: today.year() - born.year() - i16::from(!had_birthday),
            day_number: days_between(born, today) + 1,
            total_days: days_between(born, end),
            days_left: days_between(today, end).max(0),
            plan: *self,
            today,
        })
    }
}

impl Lifetime {
    pub fn free_days_left(&self) -> i64 {
        (self.days_left as f64 * share(self.plan.free())).round() as i64
    }

    pub fn summers_left(&self) -> usize {
        let summers = (self.today.year()..=self.end.year()).map(|year| date(year, 6, 1));
        summers.filter(|summer| *summer > self.today && *summer <= self.end).count()
    }

    pub fn lived(&self) -> f64 {
        ((self.day_number - 1) as f64 / self.total_days.max(1) as f64).clamp(0.0, 1.0)
    }

    fn part(&self, minutes: u32) -> Value {
        let years = self.days_left as f64 * share(minutes) / DAYS_A_YEAR;
        json!({ "hours_per_day": f64::from(minutes) / 60.0, "share": share(minutes), "years": years })
    }

    fn as_json(&self) -> Value {
        json!({
            "born": self.born,
            "end": self.end,
            "age": self.age,
            "plan_age": self.plan.years,
            "day_number": self.day_number,
            "total_days": self.total_days,
            "days_left": self.days_left,
            "free_days_left": self.free_days_left(),
            "split": {
                "sleep": self.part(self.plan.sleep),
                "work": self.part(self.plan.work),
                "routine": self.part(self.plan.chores),
                "free": self.part(self.plan.free()),
            },
            "weeks_left": self.days_left / 7,
            "summers_left": self.summers_left(),
            "lived": self.lived(),
        })
    }
}

fn share(minutes: u32) -> f64 {
    f64::from(minutes.min(MINUTES_A_DAY)) / f64::from(MINUTES_A_DAY)
}

pub fn status(store: &Store, snapshot: &Snapshot, today: Date) -> Value {
    let Some(lifetime) = Plan::of(store).lifetime(today) else {
        return json!({ "ok": false, "schema": SCHEMA, "error": "no-birth-date", "message": HOW_TO_START });
    };
    let monday = today.saturating_sub(i32::from(today.weekday().to_monday_zero_offset()).days());
    let saved = store.saved_by_day();
    let week: Vec<usize> = (0..DAYS_A_WEEK as i32)
        .map(|day| saved.get(&monday.saturating_add(day.days())).copied().unwrap_or(0))
        .collect();
    let waits = snapshot.needs.iter().filter(|need| need.deserves_notification());
    let metrics: Vec<Value> = waits.map(|need| json!({ "label": need.text, "state": "attention" })).collect();
    json!({
        "ok": true,
        "schema": SCHEMA,
        "date": today,
        "data": store.root(),
        "view": null,
        "last_change": saved.last_key_value().map(|(day, _)| day),
        "week": week,
        "time": lifetime.as_json(),
        "metrics": metrics,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: Date = date(2026, 12, 28);

    fn plan(born: Date) -> Plan {
        Plan { born: Some(born), ..Plan::default() }
    }

    #[test]
    fn days_are_counted_from_the_birth_date_to_the_last_planned_birthday() {
        let life = plan(date(1990, 1, 1)).lifetime(TODAY).unwrap();
        assert_eq!((life.end, life.age), (date(2070, 1, 1), 36));
        assert_eq!((life.day_number, life.total_days, life.days_left), (13_511, 29_220, 15_710));
        assert_eq!((life.free_days_left(), life.summers_left()), (3_928, 43));
        assert!((life.lived() - 13_510.0 / 29_220.0).abs() < 1e-9);
    }

    #[test]
    fn a_birthday_is_counted_on_its_day_and_a_leap_day_has_an_end() {
        assert_eq!(plan(date(1990, 12, 28)).lifetime(TODAY).unwrap().age, 36);
        assert_eq!(plan(date(1990, 12, 29)).lifetime(TODAY).unwrap().age, 35);
        assert_eq!(
            Plan { years: 81, ..plan(date(1992, 2, 29)) }.lifetime(TODAY).unwrap().end,
            date(2073, 2, 28)
        );
    }

    #[test]
    fn more_life_than_planned_leaves_no_days_and_a_full_day_no_free_time() {
        let life = plan(date(1940, 1, 1)).lifetime(TODAY).unwrap();
        assert_eq!((life.days_left, life.free_days_left(), life.summers_left()), (0, 0, 0));
        assert!((life.lived() - 1.0).abs() < 1e-9);
        assert_eq!(Plan { work: 20 * 60, ..Plan::default() }.free(), 0);
        assert_eq!(Plan::default().lifetime(TODAY), None);
    }

    #[test]
    fn a_birth_date_is_read_with_its_year_only() {
        for text in ["1990-05-31", "31.05.1990", "31/05/1990", "31 may 1990"] {
            assert_eq!(birth_date(text, TODAY), Some(date(1990, 5, 31)), "{text}");
        }
        for text in ["05-31", "31 may", "2030-01-01", "1800-01-01", "31.13.1990", "in a barn"] {
            assert_eq!(birth_date(text, TODAY), None, "{text}");
        }
    }
}
