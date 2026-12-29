use jiff::Timestamp;
use jiff::ToSpan;
use jiff::civil::{Date, DateTime, date};
use life_core::action::finish_or_reopen;
use life_core::caller::Caller;
use life_core::focus::Period;
use life_core::statistics::{Punctual, Statistics};
use life_core::today::find_entry;
use life_core::{Author, Change, Fields, Snapshot, Store, exchange, fields, short};
use std::cell::Cell;
use tempfile::TempDir;

const SUNDAY: Date = date(2026, 12, 27);

thread_local! {
    static MOMENT: Cell<i64> = const { Cell::new(0) };
}

fn clock() -> Timestamp {
    Timestamp::from_millisecond(MOMENT.get()).unwrap()
}

struct Home {
    _folder: TempDir,
    store: Store,
}

fn noon(day: Date) -> DateTime {
    day.at(12, 0, 0, 0)
}

impl Home {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        MOMENT.set(
            noon(date(2026, 1, 1))
                .to_zoned(jiff::tz::TimeZone::system())
                .unwrap()
                .timestamp()
                .as_millisecond(),
        );
        let store = Store::open(folder.path(), "desktop").unwrap().with_clock(clock);
        Self { _folder: folder, store }
    }

    fn on(&mut self, day: Date, author: Author, changes: Vec<Change>) {
        let now = noon(day).to_zoned(jiff::tz::TimeZone::system()).unwrap();
        MOMENT.set(now.timestamp().as_millisecond());
        self.store.commit(author, changes).unwrap();
    }

    fn task(&mut self, reference: &str, written: Date, more: Fields) {
        let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
        fields.extend(more);
        self.on(written, Author::Me, vec![Change::set("entry", reference, fields)]);
    }

    fn state(&mut self, reference: &str, day: Date, state: &str) {
        self.on(day, Author::Me, vec![Change::set("entry", reference, fields! { "state": state })]);
    }

    fn press(&mut self, reference: &str, day: Date) {
        let entry = find_entry(&self.store, reference, day).unwrap();
        self.on(day, Author::Me, finish_or_reopen(&entry, day));
    }

    fn seen(&self, period: Period, today: Date) -> Statistics {
        Statistics::of(&Snapshot::of(&self.store, today, today), period, today, noon(today))
    }

    fn finished(&self) -> Vec<(String, Date, Punctual)> {
        let snapshot = Snapshot::of(&self.store, SUNDAY, SUNDAY);
        let all = snapshot.finishes.between(date(2020, 1, 1), date(2030, 1, 1));
        all.iter().map(|task| (task.text.clone(), task.day, task.was)).collect()
    }
}

fn back(days: i64) -> Date {
    SUNDAY.saturating_sub(days.days())
}

#[test]
fn a_task_is_finished_on_the_day_it_was_ticked_off_and_not_on_its_planned_day() {
    let mut home = Home::new();
    home.task("late", back(9), fields! { "day": back(8) });
    home.task("in time", back(9), fields! { "day": back(3) });
    home.task("someday", back(9), fields! {});
    home.task("this month", back(9), fields! { "month": "2026-12" });
    home.task("three days long", back(9), fields! { "day": back(7), "last_day": back(5) });
    for (task, day) in
        [("late", 6), ("three days long", 5), ("in time", 4), ("someday", 2), ("this month", 1)]
    {
        home.press(task, back(day));
    }
    assert_eq!(
        home.finished(),
        [
            ("late".to_owned(), back(6), Punctual::Late),
            ("three days long".to_owned(), back(5), Punctual::OnTime),
            ("in time".to_owned(), back(4), Punctual::OnTime),
            ("someday".to_owned(), back(2), Punctual::WithoutADate),
            ("this month".to_owned(), back(1), Punctual::OnTime),
        ]
    );
}

#[test]
fn only_the_last_time_counts_when_a_task_is_reopened_and_an_undo_brings_back_the_time_before() {
    let mut home = Home::new();
    home.task("report", back(9), fields! { "day": back(8) });
    home.state("report", back(8), "done");
    home.state("report", back(7), "done");
    assert_eq!(home.finished(), [("report".to_owned(), back(8), Punctual::OnTime)], "written done twice");
    home.on(back(7), Author::Me, vec![Change::set("entry", "report", fields! { "tags": ["later"] })]);
    assert_eq!(home.finished()[0].1, back(8), "another change of a finished task moves nothing");
    home.state("report", back(6), "open");
    assert!(home.finished().is_empty());
    home.state("report", back(5), "done");
    assert_eq!(home.finished(), [("report".to_owned(), back(5), Punctual::Late)]);
    home.store.undo(Author::Me).unwrap();
    assert!(home.finished().is_empty());
    home.store.undo(Author::Me).unwrap();
    assert_eq!(home.finished()[0].1, back(8));
    home.on(back(4), Author::Me, vec![Change::drop("entry", "report")]);
    assert!(home.finished().is_empty());
}

#[test]
fn every_time_of_a_repeating_task_counts_by_itself() {
    let mut home = Home::new();
    home.task("plants", back(9), fields! { "day": back(6), "repeat": "every 2 days" });
    for day in [6, 4, 1] {
        home.press("plants", back(day));
    }
    assert_eq!(
        home.finished().iter().map(|(_, day, was)| (*day, *was)).collect::<Vec<_>>(),
        [(back(6), Punctual::OnTime), (back(4), Punctual::OnTime), (back(1), Punctual::Late)]
    );
}

#[test]
fn a_task_written_down_as_done_counts_on_its_own_day() {
    let mut home = Home::new();
    let done = |reference: &str, more: Fields| {
        let mut fields = fields! { "type": "task", "text": reference, "state": "done" };
        fields.extend(more);
        Change::set("entry", reference, fields)
    };
    home.on(
        back(1),
        Author::Llm,
        vec![
            done("imported", fields! { "day": "2024-05-01" }),
            done("without a day", fields! {}),
            done("planned ahead", fields! { "day": "2027-05-01" }),
            done("a step", fields! { "day": back(3), "parent": "imported" }),
        ],
    );
    assert_eq!(
        home.finished(),
        [
            ("imported".to_owned(), date(2024, 5, 1), Punctual::OnTime),
            ("planned ahead".to_owned(), back(1), Punctual::OnTime),
            ("without a day".to_owned(), back(1), Punctual::WithoutADate),
        ]
    );
}

#[test]
fn a_period_is_compared_with_the_same_part_of_the_one_before() {
    let mut home = Home::new();
    let friday = date(2026, 12, 25);
    for (at, day) in ["2026-12-14", "2026-12-18", "2026-12-19", "2026-12-21", "2026-12-22"].iter().enumerate()
    {
        let day: Date = day.parse().unwrap();
        let more = fields! { "day": day, "tags": ["calls"], "priority": "high" };
        home.task(
            &format!("task {at}"),
            day,
            if at == 4 {
                fields! {}
            } else {
                more
            },
        );
        home.press(&format!("task {at}"), day);
    }
    let week = home.seen(Period::Week, friday);
    let tasks = &week.tasks;
    assert_eq!((tasks.finished, tasks.finished_before), (2, 1), "Friday noon is not before Friday noon");
    assert_eq!((tasks.on_time, tasks.late, tasks.without_a_date), (1, 0, 1));
    assert_eq!(tasks.bars.iter().map(|(_, count)| *count).collect::<Vec<_>>(), [1, 1, 0, 0, 0, 0, 0]);
    let names = |all: &[life_core::statistics::Counted]| {
        all.iter().map(|one| format!("{} {}", one.title, one.count)).collect::<Vec<_>>()
    };
    assert_eq!(names(&tasks.lists), ["Inbox 2"]);
    assert_eq!(names(&tasks.tags), ["#calls 1"]);
    assert_eq!(names(&tasks.priorities), ["High 1", "No priority 1"]);
    let whole_week = home.seen(Period::Month, friday);
    assert_eq!((whole_week.tasks.finished, whole_week.tasks.finished_before), (5, 0));
}

#[test]
fn habits_are_counted_against_what_they_ask_for() {
    let mut home = Home::new();
    let habit = |reference: &str, per_week: u32, since: &str, state: &str| {
        let fields = fields! { "title": reference, "per_week": per_week, "since": since, "state": state };
        Change::set("habit", reference, fields)
    };
    let check = |habit: &str, day: Date| {
        Change::create("check", fields! { "habit": habit, "day": day, "done": true })
    };
    let mut changes = vec![
        habit("train", 3, "2026-11-01", "active"),
        habit("read", 7, "2026-12-13", "active"),
        habit("old", 7, "2026-01-01", "archived"),
        habit("future", 7, "2026-12-27", "active"),
    ];
    changes.extend([1, 3, 6, 8, 20].map(|days| check("train", back(days))));
    changes.extend([1, 2, 3].map(|days| check("read", back(days))));
    changes.push(check("old", back(20)));
    home.on(SUNDAY, Author::Me, changes);
    let told = |period: Period| -> Vec<String> {
        let seen = home.seen(period, SUNDAY);
        let one = |habit: &life_core::statistics::HabitSeen| {
            let asked = habit.days_asked.map_or("-".to_owned(), |asked| asked.to_string());
            format!("{} {}/{asked}", habit.title, habit.days_done)
        };
        seen.habits.iter().map(one).collect()
    };
    assert_eq!(told(Period::Week), ["train 3/3", "read 3/7"]);
    assert_eq!(told(Period::Month), ["train 5/11", "read 3/14", "old 1/-"]);
    assert_eq!(home.seen(Period::Month, SUNDAY).days_kept(), Some((8, 25)));
}

#[test]
fn nothing_at_all_is_told_as_nothing() {
    let home = Home::new();
    for period in Period::ALL {
        let seen = home.seen(period, SUNDAY);
        assert!(seen.is_empty());
        assert_eq!(seen.days_kept(), None);
    }
    let shown =
        exchange::show(&Snapshot::of(&home.store, SUNDAY, SUNDAY), "statistics", Some("year")).unwrap();
    assert_eq!(shown["tasks"]["finished"], 0);
    assert!(exchange::show(&Snapshot::of(&home.store, SUNDAY, SUNDAY), "statistics", Some("soon")).is_err());
}

#[test]
#[ignore = "measures speed on this computer"]
fn years_of_events_are_counted_fast() {
    const TASKS: i64 = 5_000;
    const DAYS: i64 = 1_100;
    let mut home = Home::new();
    let habits = ["train", "read", "sleep", "water"];
    let habit = |name: &str| {
        let mut fields = fields! { "title": name, "per_week": 7, "since": back(DAYS), "state": "active" };
        if name == "water" {
            fields.extend(fields! { "amount": 8, "unit": "glasses" });
        }
        Change::set("habit", name, fields)
    };
    home.on(back(DAYS), Author::Me, habits.map(habit).into());
    for ago in (0..DAYS).rev() {
        let day = back(ago);
        let first = (DAYS - 1 - ago) * TASKS / DAYS;
        let last = (DAYS - ago) * TASKS / DAYS;
        let name = |at: i64| format!("task-{at}");
        let mut changes: Vec<Change> = (first..last)
            .map(|at| {
                let priority = ["high", "medium", "low"][(at % 3) as usize];
                let fields = fields! {
                    "type": "task", "text": format!("Task {at}"), "state": "open", "day": day,
                    "priority": priority, "tags": [format!("tag-{}", at % 12)],
                };
                Change::set("entry", name(at), fields)
            })
            .collect();
        let moved = |at| Change::set("entry", name(at), fields! { "day": day.tomorrow().unwrap() });
        let done = |at| Change::set("entry", name(at), fields! { "state": "done" });
        changes.extend((first..last).map(moved).chain((first..last).map(done)));
        changes.extend(habits[..3].iter().map(|name| {
            let check = fields! { "habit": *name, "day": day, "done": true };
            Change::set("check", format!("{name}/{day}"), check)
        }));
        let glass = fields! { "habit": "water", "day": day, "amount": 1, "of": 8 };
        changes.extend((0..8).map(|_| Change::create("portion", glass.clone())));
        let round = fields! { "day": day, "minutes": 25, "entry": name(first), "round": true };
        changes.extend((0..4).map(|_| Change::create("focus", round.clone())));
        home.on(day, Author::Me, changes);
    }
    let measured = |name: &str, work: &mut dyn FnMut()| {
        let started = std::time::Instant::now();
        for _ in 0..5 {
            work();
        }
        println!("{name}: {:?}", started.elapsed() / 5);
    };
    println!("{} events", home.store.event_count());
    let root = home.store.root().to_owned();
    measured("open and fold everything", &mut || drop(Store::open(&root, "desktop").unwrap()));
    measured("one snapshot", &mut || drop(Snapshot::of(&home.store, SUNDAY, SUNDAY)));
    let snapshot = Snapshot::of(&home.store, SUNDAY, SUNDAY);
    let zone = jiff::tz::TimeZone::system();
    measured("finished tasks", &mut || {
        drop(life_core::statistics::Finishes::of(&home.store, &snapshot.tasks, &zone));
    });
    for period in Period::ALL {
        measured(period.name(), &mut || drop(Statistics::of(&snapshot, period, SUNDAY, noon(SUNDAY))));
    }
    let glass = fields! { "habit": "water", "day": SUNDAY, "amount": 1, "of": 8 };
    measured("save one portion", &mut || {
        home.store.commit(Author::Me, vec![Change::create("portion", glass.clone())]).unwrap();
    });
    let year = Statistics::of(&snapshot, Period::Year, SUNDAY, noon(SUNDAY));
    assert!(year.tasks.finished > 1_500 && year.tasks.on_time == year.tasks.finished);
}

#[test]
fn must_1_a_finished_task_is_late_only_by_the_day_it_was_done_everywhere() {
    let mut home = Home::new();
    let (thursday, saturday) = (date(2026, 12, 24), date(2026, 12, 26));
    home.on(
        date(2026, 12, 20),
        Author::Me,
        vec![Change::set("list", "work", fields! { "title": "Work", "state": "active" })],
    );
    home.task("in-time", date(2026, 12, 20), fields! { "day": thursday, "list": "work" });
    home.task("too-late", date(2026, 12, 20), fields! { "day": thursday, "list": "work" });
    home.task("still-open", date(2026, 12, 20), fields! { "day": thursday, "list": "work" });
    home.state("in-time", thursday, "done");
    home.state("too-late", saturday, "done");
    let snapshot = Snapshot::of(&home.store, SUNDAY, SUNDAY);
    let line = |area: &str, which: &str, title: &str| {
        let told = short::told(&snapshot, area, Some(which), Caller::Command).unwrap();
        let line = told.lines().find(|line| line.starts_with(&format!("- {title}")));
        line.unwrap_or_else(|| panic!("{area} {which}: {told}")).to_owned()
    };
    for (area, which) in [("tasks", "~work done"), ("tasks", "done"), ("board", "~work all")] {
        let in_time = line(area, which, "in-time");
        assert!(in_time.contains("done 2026-12-24") && !in_time.contains("late"), "{in_time}");
        let too_late = line(area, which, "too-late");
        assert!(too_late.contains("done 2026-12-26, 2 days late"), "{too_late}");
    }
    assert!(line("tasks", "~work", "still-open").contains("3 days late"));
    let statistics = exchange::show(&snapshot, "statistics", None).unwrap();
    let count = |name: &str| statistics["tasks"][name].as_u64();
    assert_eq!((count("on_time"), count("late")), (Some(1), Some(1)), "{statistics}");
}
