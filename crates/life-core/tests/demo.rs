use jiff::Timestamp;
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use life_core::project::Stage;
use life_core::{Snapshot, Store, demo};
use rust_decimal::Decimal;
use std::cell::Cell;

const SUNDAY: Date = date(2026, 12, 27);
const NEW_YEAR: Date = date(2027, 1, 1);
const LEAP_DAY: Date = date(2028, 2, 29);
const DAYS: [Date; 8] = [
    SUNDAY,
    date(2026, 12, 31),
    NEW_YEAR,
    date(2027, 1, 2),
    date(2027, 2, 28),
    date(2027, 3, 1),
    date(2027, 3, 31),
    LEAP_DAY,
];

thread_local! {
    static MOMENT: Cell<Timestamp> = const { Cell::new(Timestamp::UNIX_EPOCH) };
}

fn just_after_midnight(day: Date) -> Timestamp {
    day.at(0, 5, 0, 0).to_zoned(TimeZone::UTC).unwrap().timestamp()
}

fn sample_on(day: Date) -> Snapshot {
    let folder = tempfile::tempdir().unwrap();
    MOMENT.set(just_after_midnight(day));
    let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(|| MOMENT.get());
    demo::fill(&mut store, day).unwrap();
    Snapshot::of(&store, day, day)
}

#[test]
fn the_sample_life_is_full_on_every_date() {
    for day in DAYS {
        let seen = sample_on(day);
        assert!(seen.today.entries.iter().any(|entry| entry.text == "Finish the pricing page"), "{day}");
        for stage in Stage::ALL {
            assert!(seen.projects.all.iter().any(|project| project.state == Some(stage)), "{day} {stage:?}");
        }
        let still: Vec<&str> = seen.big_goals.still().iter().map(|goal| goal.title.as_str()).collect();
        assert_eq!(still, ["Ride across all Japan"], "{day}");
        let over: Vec<&str> = seen
            .money
            .categories
            .iter()
            .filter(|one| one.is_over())
            .map(|one| one.category.as_str())
            .collect();
        assert!(over.contains(&"gear"), "{day} {over:?}");
        let income = seen.money.this_month().unwrap().income;
        assert!(income > Decimal::from(3000), "{day} {income}");
        for name in ["endurance", "strength", "sleep", "waist", "pressure"] {
            assert!(!seen.health.told(name).value.is_empty(), "{day} {name}");
        }
    }
}

#[test]
fn only_the_cash_of_the_sample_life_has_something_without_an_entry() {
    for day in DAYS {
        let money = sample_on(day).money;
        assert_eq!(money.balances_are_old(day), None, "{day}");
        assert!([0, 130].map(Decimal::from).contains(&money.untracked), "{day} {}", money.untracked);
    }
}
