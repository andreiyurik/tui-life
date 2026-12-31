mod days;
mod goals;
mod health;
mod library;
mod money;
mod today;

pub use days::*;
pub use goals::*;
pub use health::*;
pub use library::*;
pub use money::*;
pub use today::*;

use jiff::civil::Date;
use life_core::{Snapshot, Store};

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Panel {
    pub today: Date,
    pub is_empty: bool,
    pub can_remind: bool,
    pub health_of_data: DataHealth,
    pub home: Home,
    pub goals: GoalsPage,
    pub marks: Vec<DayMarks>,
    pub money: MoneyPage,
    pub health: HealthPage,
    pub library: LibraryPage,
    pub review: ReviewPage,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct DataHealth {
    pub unreadable_lines: i32,
    pub lines_of_a_newer_life: i32,
    pub clocks_ahead: Vec<String>,
}

impl DataHealth {
    pub(crate) fn of(store: &Store) -> Self {
        let clocks_ahead: Vec<String> = store.devices_with_a_clock_ahead().iter().cloned().collect();
        let newer = store.lines_of_a_newer_life();
        let unreadable = store.issues().len().saturating_sub(newer + clocks_ahead.len());
        Self { unreadable_lines: count(unreadable), lines_of_a_newer_life: count(newer), clocks_ahead }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Point {
    pub day: Date,
    pub value: f64,
}

pub(crate) fn count(number: impl TryInto<i32>) -> i32 {
    number.try_into().unwrap_or(i32::MAX)
}

fn points(series: &[(Date, f64)]) -> Vec<Point> {
    series.iter().map(|(day, value)| Point { day: *day, value: *value }).collect()
}

impl Panel {
    pub(crate) fn of(data: &Snapshot, health_of_data: DataHealth, is_empty: bool) -> Self {
        let can_remind = !data.money.bills.is_empty()
            || !data.money.accounts.is_empty()
            || !data.health.tape.is_empty()
            || !data.today.goals.is_empty();
        Self {
            today: data.today.day,
            is_empty,
            can_remind,
            health_of_data,
            home: Home::of(data),
            goals: GoalsPage::of(data),
            marks: data.calendar.days().map(|(day, plans)| DayMarks::of(day, plans)).collect(),
            money: MoneyPage::of(data),
            health: HealthPage::of(data),
            library: LibraryPage::of(data),
            review: ReviewPage::of(data),
        }
    }
}
