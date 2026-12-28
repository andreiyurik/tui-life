use jiff::civil::{Date, DateTime, date};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, Zoned};
use life_core::action::{finish_or_reopen, move_this_one};
use life_core::remind::{
    Alert, Reminder, Snooze, Told, alerts, background_moment, moment_text, nap, notices, tell_new,
};
use life_core::today::every_entry;
use life_core::{Author, Change, Fields, Store, fields};
use std::cell::RefCell;
use std::time::Duration;
use tempfile::TempDir;

const SUNDAY: Date = date(2026, 12, 27);

fn zone() -> TimeZone {
    TimeZone::posix("CET-1CEST,M3.5.0,M10.5.0/3").unwrap()
}

fn at(moment: DateTime) -> Zoned {
    moment.to_zoned(zone()).unwrap()
}

fn sunday(hour: i8, minute: i8) -> Zoned {
    at(SUNDAY.at(hour, minute, 0, 0))
}

fn early_that_sunday() -> Timestamp {
    sunday(8, 0).timestamp()
}

struct Home {
    folder: TempDir,
    store: Store,
}

impl Home {
    fn with(changes: Vec<Change>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let mut store =
            Store::open(folder.path().join("life"), "desktop").unwrap().with_clock(early_that_sunday);
        store.commit(Author::Me, changes).unwrap();
        Self { folder, store }
    }

    fn told(&self) -> Told {
        Told::in_folder(self.folder.path().join("state"))
    }

    fn passed(&self, now: &Zoned) -> Vec<String> {
        alerts(&self.store, now)
            .iter()
            .map(|alert| format!("{} {}", alert.title(), alert.when(now)))
            .collect()
    }

    fn new_ones(&self, now: &Zoned) -> Vec<Alert> {
        self.told().claim(alerts(&self.store, now), now).unwrap()
    }
}

fn entry(kind: &str, reference: &str, day: Date, more: Fields) -> Change {
    let mut fields = fields! { "type": kind, "text": reference, "state": "open", "day": day };
    fields.extend(more);
    Change::set("entry", reference, fields)
}

#[test]
fn reminders_are_written_in_one_way() {
    for (typed, written) in [
        ("on time", "on time"),
        ("10m", "10m"),
        ("10 min before", "10m"),
        ("90 min", "1h30m"),
        ("2 hours before", "2h"),
        ("1 day", "1d"),
        ("1w", "7d"),
        ("09:00", "09:00"),
        ("at 09:00", "09:00"),
        ("1d 18:00", "1d 18:00"),
        ("2 days at 18:00", "2d 18:00"),
    ] {
        assert_eq!(Reminder::parse(typed).map(|reminder| reminder.to_string()).as_deref(), Some(written));
    }
    for typed in ["", "10", "soon", "9:00", "25:00", "0m", "500d", "10m 09:00", "1d 2h"] {
        assert_eq!(Reminder::parse(typed), None, "{typed}");
    }
}

#[test]
fn a_reminder_comes_before_the_start_and_only_the_latest_is_told() {
    let more = fields! { "time": "15:00", "minutes": 60, "remind": ["1h", "10m", "on time"] };
    let home = Home::with(vec![entry("event", "Dentist", SUNDAY, more)]);
    assert_eq!(home.passed(&sunday(13, 59)), Vec::<String>::new());
    assert_eq!(home.passed(&sunday(14, 0)), ["Dentist 15:00, in 1 h"]);
    assert_eq!(home.passed(&sunday(14, 52)), ["Dentist 15:00, in 8 min"]);
    assert_eq!(home.passed(&sunday(15, 0)), ["Dentist 15:00, now"]);
    assert_eq!(home.new_ones(&sunday(14, 0)).len(), 1);
    assert!(home.new_ones(&sunday(14, 1)).is_empty(), "told once");
    assert_eq!(home.new_ones(&sunday(14, 52)).len(), 1, "the next reminder is another one");
    assert!(home.new_ones(&sunday(14, 53)).is_empty());
}

#[test]
fn a_missed_reminder_is_told_late_only_while_it_matters() {
    let home = Home::with(vec![
        entry("event", "Meeting", SUNDAY, fields! { "time": "15:00", "minutes": 60, "remind": ["10m"] }),
        entry("task", "Call", SUNDAY, fields! { "time": "15:00", "remind": ["10m"] }),
        entry("task", "Milk", SUNDAY, fields! { "remind": ["18:00"] }),
        entry("task", "Early", SUNDAY, fields! { "remind": ["07:30"] }),
    ]);
    assert_eq!(home.passed(&sunday(15, 40)), ["Meeting 15:00, 40 min ago", "Call 15:00, 40 min ago"]);
    assert_eq!(home.passed(&sunday(19, 0)), ["Call 15:00, 4 h ago", "Milk Today"]);
    let monday = at(date(2026, 12, 28).at(9, 0, 0, 0));
    assert_eq!(home.passed(&monday), ["Call Yesterday at 15:00", "Milk Yesterday"]);
    let tuesday = at(date(2026, 12, 29).at(9, 0, 0, 0));
    assert!(home.passed(&tuesday).is_empty());
}

#[test]
fn nothing_is_told_about_what_is_done_or_has_no_reminder() {
    let mut home = Home::with(vec![
        entry("task", "Call", SUNDAY, fields! { "time": "15:00", "remind": ["10m"] }),
        entry("task", "Write", SUNDAY, fields! { "time": "15:00" }),
    ]);
    assert_eq!(home.passed(&sunday(15, 0)).len(), 1);
    let call = every_entry(&home.store, SUNDAY).remove(0);
    home.store.commit(Author::Me, finish_or_reopen(&call, SUNDAY)).unwrap();
    assert!(home.passed(&sunday(15, 0)).is_empty());
}

#[test]
fn a_repeating_task_reminds_every_time_even_when_yesterday_was_missed() {
    let mut home = Home::with(vec![entry(
        "task",
        "Vitamins",
        SUNDAY,
        fields! { "repeat": "every day", "remind": ["09:00"] },
    )]);
    assert_eq!(home.new_ones(&sunday(9, 0)).len(), 1);
    let monday = at(date(2026, 12, 28).at(9, 0, 0, 0));
    let again = home.new_ones(&monday);
    assert_eq!((again.len(), again[0].day), (1, date(2026, 12, 28)));
    assert!(home.new_ones(&monday).is_empty());
    let task = every_entry(&home.store, date(2026, 12, 28)).remove(0);
    home.store.commit(Author::Me, finish_or_reopen(&task, date(2026, 12, 28))).unwrap();
    assert_eq!(home.new_ones(&at(date(2026, 12, 29).at(9, 5, 0, 0))).len(), 1);
}

#[test]
fn a_weekly_meeting_reminds_a_day_before_each_time() {
    let more = fields! { "time": "10:00", "repeat": "every mon", "remind": ["1d", "10m"] };
    let mut home = Home::with(vec![entry("event", "Team", date(2026, 12, 21), more)]);
    assert_eq!(home.passed(&sunday(10, 0)), ["Team Tomorrow at 10:00"]);
    let next_sunday = at(date(2027, 1, 3).at(10, 0, 0, 0));
    assert_eq!(home.passed(&next_sunday), ["Team Tomorrow at 10:00"]);
    let next_monday = at(date(2027, 1, 4).at(9, 50, 0, 0));
    assert_eq!(home.passed(&next_monday), ["Team 10:00, in 10 min"]);
    let team = every_entry(&home.store, SUNDAY).remove(0);
    home.store.commit(Author::Me, move_this_one(&team, date(2026, 12, 29), SUNDAY)).unwrap();
    assert!(home.passed(&at(date(2026, 12, 28).at(9, 50, 0, 0))).is_empty());
    assert_eq!(home.passed(&at(date(2026, 12, 29).at(9, 50, 0, 0))), ["Team 10:00, in 10 min"]);
}

#[test]
fn a_moment_that_had_passed_when_the_task_was_written_is_not_told() {
    let mut home = Home::with(vec![entry("task", "Milk", SUNDAY, fields! { "remind": ["07:30", "08:30"] })]);
    assert!(home.passed(&sunday(8, 10)).is_empty());
    assert_eq!(home.passed(&sunday(8, 30)).len(), 1);
    let snooze = fields! { "snooze": moment_text(Snooze::Minutes(15).until(&sunday(8, 31))) };
    home.store.commit(Author::Me, vec![Change::set("entry", "Milk", snooze)]).unwrap();
    assert_eq!(home.passed(&sunday(8, 46)), ["Milk Today"]);
}

#[test]
fn a_snooze_comes_back_once_and_goes_away_with_the_occurrence() {
    let more = fields! { "repeat": "every day", "remind": ["09:00"], "snooze": "2026-12-27T09:15" };
    let mut home = Home::with(vec![entry("task", "Vitamins", SUNDAY, more)]);
    assert_eq!(home.new_ones(&sunday(9, 0)).len(), 1);
    assert_eq!(home.new_ones(&sunday(9, 15)).len(), 1);
    assert!(home.new_ones(&sunday(9, 16)).is_empty());
    let task = every_entry(&home.store, SUNDAY).remove(0);
    home.store.commit(Author::Me, finish_or_reopen(&task, SUNDAY)).unwrap();
    assert_eq!(every_entry(&home.store, SUNDAY)[1].snooze, None);
}

#[test]
fn snoozing_ends_at_a_minute_or_tomorrow_morning() {
    let now = at(SUNDAY.at(23, 50, 30, 0));
    let until = |snooze: Snooze| moment_text(snooze.until(&now));
    assert_eq!(
        Snooze::ALL.map(until),
        ["2026-12-27T23:55", "2026-12-28T00:05", "2026-12-28T00:50", "2026-12-28T09:00"]
    );
    assert_eq!(Snooze::ALL.map(Snooze::name), ["5 min", "15 min", "1 hour", "tomorrow"]);
}

#[test]
fn a_change_of_the_clocks_does_not_shift_a_reminder() {
    let moment = |reminder: &str, day: Date, start: &str| {
        let moment = Reminder::parse(reminder).unwrap().moment(day, start.parse().ok(), &zone()).unwrap();
        moment.to_zoned(zone()).strftime("%m-%d %H:%M").to_string()
    };
    let (forward, back) = (date(2026, 3, 29), date(2026, 10, 25));
    assert_eq!(moment("1d", forward, "10:00"), "03-28 10:00");
    assert_eq!(moment("1h", forward, "03:30"), "03-29 01:30");
    assert_eq!(moment("on time", forward, "02:30"), "03-29 03:30");
    assert_eq!(moment("2h", back, "03:30"), "10-25 02:30");
    assert_eq!(moment("1d 18:00", back, "10:00"), "10-24 18:00");
    assert_eq!(moment("09:00", back, "10:00"), "10-25 09:00");
}

#[test]
fn the_background_program_leaves_a_moment_to_an_open_window_and_tries_again_after_a_failure() {
    let more = fields! { "time": "15:00", "remind": ["10m"] };
    let home = Home::with(vec![entry("task", "Call", SUNDAY, more)]);
    let told = home.told();
    let (sent, works) = (RefCell::new(Vec::new()), RefCell::new(false));
    let check = |now: &Zoned| {
        tell_new(&home.store, &told, &background_moment(now), |title, _| {
            if !*works.borrow() {
                return Err("no notifications yet".to_owned());
            }
            sent.borrow_mut().push(title.to_owned());
            Ok(())
        })
    };
    let mut now = at(SUNDAY.at(14, 49, 50, 0));
    assert_eq!(check(&now), Ok(()));
    assert_eq!(nap(&now), Duration::from_secs(15));
    now = at(SUNDAY.at(14, 50, 2, 0));
    assert_eq!(check(&now), Ok(()), "the open window gets five seconds");
    now = at(SUNDAY.at(14, 50, 5, 0));
    assert_eq!(check(&now), Err("no notifications yet".to_owned()));
    works.replace(true);
    for _ in 0..200 {
        let pause = nap(&now);
        assert!(pause <= Duration::from_secs(20) && pause > Duration::ZERO);
        now = now.checked_add(pause).unwrap();
        assert_eq!(check(&now), Ok(()));
    }
    assert_eq!(*sent.borrow(), ["Call"]);
}

#[test]
fn waking_after_a_long_sleep_tells_one_late_reminder() {
    let more = fields! { "repeat": "every day", "remind": ["09:00", "20:00"] };
    let home = Home::with(vec![entry("task", "Vitamins", SUNDAY, more)]);
    let told = home.told();
    let sent = RefCell::new(Vec::new());
    for now in [at(date(2027, 1, 4).at(8, 0, 0, 0)), at(date(2027, 1, 4).at(8, 1, 0, 0))] {
        tell_new(&home.store, &told, &now, |_, text| {
            sent.borrow_mut().push(text.to_owned());
            Ok(())
        })
        .unwrap();
    }
    assert_eq!(*sent.borrow(), ["Yesterday"]);
}

#[test]
fn what_was_told_is_forgotten_after_a_few_days() {
    let more = fields! { "repeat": "every day", "remind": ["09:00"] };
    let home = Home::with(vec![entry("task", "Vitamins", SUNDAY, more)]);
    for ahead in 0..10_i64 {
        home.new_ones(&sunday(9, 0).checked_add(ahead.days()).unwrap());
    }
    let known = std::fs::read_to_string(home.folder.path().join("state/reminders.json")).unwrap();
    assert_eq!(known.lines().count(), 4 + 2, "{known}");
}

#[test]
fn many_missed_reminders_become_one_notice() {
    let task = |text: &str| entry("task", text, SUNDAY, fields! { "remind": ["09:00"] });
    let home = Home::with(vec![task("One"), task("Two"), task("Three"), task("Four")]);
    let now = sunday(12, 0);
    let mut missed = alerts(&home.store, &now);
    let titles = |missed: &[Alert]| -> Vec<String> {
        notices(missed.to_vec(), &now).into_iter().map(|notice| notice.title).collect()
    };
    assert_eq!(titles(&missed), ["4 reminders"]);
    assert_eq!(notices(missed.clone(), &now)[0].text, "One: Today\nTwo: Today\nThree: Today\nFour: Today");
    missed.pop();
    assert_eq!(titles(&missed), ["One", "Two", "Three"]);
}

#[test]
fn a_reminder_nobody_answered_goes_away_once_it_is_settled_elsewhere() {
    let reminds = |more: Fields| {
        let mut fields = fields! { "time": "15:00", "remind": ["10m"] };
        fields.extend(more);
        fields
    };
    let now = sunday(14, 50);
    let settled = [
        (fields! {}, fields! { "state": "done" }),
        (fields! {}, fields! { "day": "2026-12-29" }),
        (fields! {}, fields! { "snooze": "2026-12-27T16:00" }),
        (fields! { "repeat": "every day" }, fields! { "day": "2026-12-28" }),
    ];
    for (more, change) in settled {
        let mut home = Home::with(vec![entry("task", "Call", SUNDAY, reminds(more))]);
        let alert = alerts(&home.store, &now).remove(0);
        assert!(alert.still_stands(&home.store, &now));
        let reference = alert.reference().to_owned();
        home.store.commit(Author::Me, vec![Change::set("entry", &reference, change)]).unwrap();
        assert!(!alert.still_stands(&home.store, &now));
    }
}

fn water(more: Fields) -> Change {
    let mut fields = fields! {
        "title": "Water", "per_week": 7, "since": SUNDAY, "state": "active", "amount": 2, "unit": "glasses",
        "remind": ["09:00", "18:00"],
    };
    fields.extend(more);
    Change::set("habit", "water", fields)
}

fn glass() -> Change {
    Change::create("portion", fields! { "habit": "water", "day": SUNDAY, "amount": 1, "of": 2 })
}

#[test]
fn a_habit_reminds_at_its_times_until_the_amount_of_the_day_is_done() {
    let mut home = Home::with(vec![water(fields! { "cue": "with food" })]);
    assert!(home.passed(&sunday(8, 59)).is_empty());
    assert_eq!(home.passed(&sunday(9, 0)), ["Water Today, 2 glasses, with food"]);
    let alert = home.new_ones(&sunday(9, 0)).remove(0);
    assert_eq!(alert.what_finishes_it().as_deref(), Some("+1 glass"));
    assert!(home.new_ones(&sunday(9, 1)).is_empty());
    home.store.commit(Author::Me, vec![glass()]).unwrap();
    assert!(alert.still_stands(&home.store, &sunday(9, 5)));
    assert_eq!(home.passed(&sunday(18, 0)), ["Water Today, 1/2 glasses, with food"]);
    home.store.commit(Author::Me, vec![glass()]).unwrap();
    assert!(home.passed(&sunday(18, 0)).is_empty());
    assert!(!alert.still_stands(&home.store, &sunday(18, 0)));
}

#[test]
fn a_habit_is_quiet_without_times_when_it_rests_and_when_its_week_is_done() {
    let check = |back: i64| {
        let day = SUNDAY.saturating_sub(back.days());
        Change::create("check", fields! { "habit": "water", "day": day, "done": true })
    };
    for (more, quiet) in [
        (fields! {}, false),
        (fields! { "remind": Vec::<String>::new() }, true),
        (fields! { "state": "paused" }, true),
        (fields! { "state": "archived" }, true),
        (fields! { "per_week": 3 }, false),
        (fields! { "per_week": 2 }, true),
    ] {
        let home = Home::with(vec![water(more.clone()), check(1), check(3)]);
        assert_eq!(home.passed(&sunday(9, 0)).is_empty(), quiet, "{more:?}");
    }
}

#[test]
fn a_habit_can_be_put_off_for_a_while() {
    let mut home = Home::with(vec![water(fields! {})]);
    let alert = home.new_ones(&sunday(9, 0)).remove(0);
    let until = moment_text(Snooze::Minutes(15).until(&sunday(9, 0)));
    home.store.commit(Author::Me, vec![Change::set("habit", "water", fields! { "snooze": until })]).unwrap();
    assert!(!alert.still_stands(&home.store, &sunday(9, 1)));
    assert!(home.new_ones(&sunday(9, 14)).is_empty());
    assert_eq!(home.new_ones(&sunday(9, 15)).len(), 1);
}

#[test]
fn a_countdown_reminds_before_its_day_every_year() {
    let anna = fields! {
        "title": "Anna", "type": "birthday", "day": "1996-12-28", "state": "active",
        "remind": ["1d 18:00", "09:00"],
    };
    let mut home = Home::with(vec![Change::set("countdown", "anna", anna)]);
    assert!(home.passed(&sunday(17, 59)).is_empty());
    assert_eq!(home.passed(&sunday(18, 0)), ["Anna turns 30 Tomorrow, Monday, 28 December 2026"]);
    let monday = at(date(2026, 12, 28).at(9, 0, 0, 0));
    assert_eq!(home.passed(&monday), ["Anna turns 30 Today, Monday, 28 December 2026"]);
    let next_year = at(date(2027, 12, 27).at(18, 0, 0, 0));
    assert_eq!(home.passed(&next_year), ["Anna turns 31 Tomorrow, Tuesday, 28 December 2027"]);
    let archived = fields! { "state": "archived" };
    home.store.commit(Author::Me, vec![Change::set("countdown", "anna", archived)]).unwrap();
    assert!(home.passed(&next_year).is_empty());
}
