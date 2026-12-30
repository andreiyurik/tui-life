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
use life_core::Snapshot;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Panel {
    pub today: Date,
    pub is_empty: bool,
    pub can_remind: bool,
    pub unreadable_lines: i32,
    pub first_steps: Vec<String>,
    pub home: Home,
    pub goals: GoalsPage,
    pub marks: Vec<DayMarks>,
    pub money: MoneyPage,
    pub health: HealthPage,
    pub library: LibraryPage,
    pub review: ReviewPage,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Point {
    pub day: Date,
    pub value: f64,
}

fn count(number: impl TryInto<i32>) -> i32 {
    number.try_into().unwrap_or(i32::MAX)
}

fn points(series: &[(Date, f64)]) -> Vec<Point> {
    series.iter().map(|(day, value)| Point { day: *day, value: *value }).collect()
}

impl Panel {
    pub(crate) fn of(data: &Snapshot, unreadable_lines: usize, is_empty: bool) -> Self {
        let can_remind = !data.money.bills.is_empty()
            || !data.money.accounts.is_empty()
            || !data.health.tape.is_empty()
            || !data.today.goals.is_empty();
        Self {
            today: data.today.day,
            is_empty,
            can_remind,
            unreadable_lines: count(unreadable_lines),
            first_steps: data.first_steps().into_iter().map(str::to_owned).collect(),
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
