use jiff::ToSpan;
use jiff::civil::{Date, date};
use life_core::focus::{self, Period};
use life_core::hours::Stretch;
use life_core::store::Record;
use life_core::timer::{Rhythm, Step, Subject, Timer};
use life_core::{Author, Change, Fields, Snapshot, Store, action, demo, exchange, fields};
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);

struct Life {
    store: Store,
    folder: TempDir,
}

impl Life {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        Self { store: Store::open(folder.path(), "desktop").unwrap(), folder }
    }

    fn set(&mut self, kind: &str, reference: &str, fields: Fields) {
        self.store.commit(Author::Me, vec![Change::set(kind, reference, fields)]).unwrap();
    }

    fn task(&mut self, reference: &str, more: Fields) {
        let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
        fields.extend(more);
        self.set("entry", reference, fields);
    }

    fn focused(&mut self, day: &str, time: &str, minutes: u32, more: Fields) {
        let mut fields = fields! { "day": day, "time": time, "minutes": minutes };
        fields.extend(more);
        self.store.commit(Author::Me, vec![Change::create("focus", fields)]).unwrap();
    }

    fn seen(&self) -> Snapshot {
        Snapshot::of(&self.store, TODAY, TODAY)
    }

    fn records(&self) -> Vec<&Record> {
        self.store.records("focus").collect()
    }

    fn problem(&mut self, kind: &str, fields: Fields) -> String {
        self.store.commit(Author::Me, vec![Change::create(kind, fields)]).unwrap_err().to_string()
    }
}

#[test]
fn a_round_of_the_timer_becomes_one_record_that_can_be_undone() {
    let mut life = Life::new();
    life.task("report", fields! { "minutes": 90 });
    let mut now = TODAY.at(9, 0, 0, 0).to_zoned(jiff::tz::TimeZone::UTC).unwrap();
    let rhythm = focus::rhythm(&life.store);
    let mut timer = Timer::default();
    timer.step(Step::Start(Some(Subject::Entry("report".to_owned()))), &now, &rhythm, "desktop");
    now = now.saturating_add(50.minutes());
    let outcome = timer.step(Step::Break, &now, &rhythm, "desktop");
    for _ in 0..2 {
        life.store.commit(Author::Me, focus::changes(&outcome, &life.store)).unwrap();
    }
    assert_eq!(life.records().len(), 1, "saving it again changes nothing");
    let record = life.records()[0];
    assert_eq!(record.reference, "2026-12-27-090000-desktop");
    let expected = fields! {
        "day": "2026-12-27", "time": "09:00", "minutes": 50, "entry": "report", "round": true,
    };
    assert_eq!(record.fields, expected);
    let seen = life.seen();
    let progress = seen.focus.on_entry(&seen.entry("report").unwrap());
    assert_eq!(
        (progress.told(), progress.rounds_to_go(&rhythm)),
        ("50 min of 1 h 30 min".to_owned(), Some(2))
    );
    let reverted = life.store.undo(Author::Me).unwrap().unwrap();
    assert_eq!((reverted.kind.as_str(), reverted.text.as_str()), ("focus", "report"));
}

#[test]
fn two_devices_without_a_connection_keep_every_record_once() {
    let folders = [Life::new(), Life::new()].map(|life| life.folder);
    let mut stores = [("desktop", &folders[0]), ("laptop", &folders[1])]
        .map(|(device, folder)| Store::open(folder.path(), device).unwrap());
    let now = TODAY.at(9, 0, 0, 0).to_zoned(jiff::tz::TimeZone::UTC).unwrap();
    for store in &mut stores {
        let (device, rhythm, mut timer) = (store.device().to_owned(), Rhythm::default(), Timer::default());
        timer.step(Step::Start(None), &now, &rhythm, &device);
        let outcome = timer.step(Step::Stop, &now.saturating_add(10.minutes()), &rhythm, &device);
        store.commit(Author::Me, focus::changes(&outcome, store)).unwrap();
    }
    let from = folders[1].path().join("events/laptop");
    let to = folders[0].path().join("events/laptop");
    std::fs::create_dir_all(&to).unwrap();
    for file in std::fs::read_dir(from).unwrap() {
        let file = file.unwrap();
        std::fs::copy(file.path(), to.join(file.file_name())).unwrap();
    }
    stores[0].refresh().unwrap();
    assert_eq!(stores[0].records("focus").count(), 2);
}

#[test]
fn one_date_of_a_repeating_task_counts_for_its_series_too() {
    let mut life = Life::new();
    life.task("water", fields! { "day": "2026-12-26", "repeat": "every day", "minutes": 30 });
    life.focused("2026-12-26", "09:00", 20, fields! { "entry": "water/2026-12-26" });
    let water = life.seen().entry("water").unwrap();
    assert_eq!(Subject::of(&water), Subject::Entry("water/2026-12-26".to_owned()));
    let progress = life.seen().focus.on_entry(&water);
    assert_eq!((progress.done, progress.planned, progress.in_all), (20, Some(30), None));
    let finish = action::finish_or_reopen(&water, TODAY);
    life.store.commit(Author::Me, finish).unwrap();
    let next = life.seen().entry("water").unwrap().day.unwrap();
    life.focused("2026-12-27", "09:00", 10, fields! { "entry": format!("water/{next}") });
    let seen = life.seen();
    let progress = seen.focus.on_entry(&seen.entry("water").unwrap());
    assert_eq!((progress.done, progress.in_all), (10, Some(30)));
    let tasks = seen.focus.statistics(Period::Week, TODAY, TODAY.at(12, 0, 0, 0)).tasks;
    assert_eq!((tasks.len(), tasks[0].title.as_str(), tasks[0].minutes), (1, "water", 30));
}

#[test]
fn time_on_subtasks_counts_for_the_task_and_a_dropped_task_keeps_its_name() {
    let mut life = Life::new();
    life.task("report", fields! { "minutes": 60 });
    life.task("headline", fields! { "parent": "report" });
    life.focused("2026-12-27", "09:00", 25, fields! { "entry": "headline" });
    life.focused("2026-12-27", "10:00", 25, fields! { "entry": "report" });
    let seen = life.seen();
    assert_eq!(seen.focus.on_entry(&seen.entry("report").unwrap()).done, 50);
    assert_eq!(seen.focus.on_entry(&seen.entry("headline").unwrap()).done, 25);
    life.store.commit(Author::Me, vec![Change::drop("entry", "headline")]).unwrap();
    let on_headline = |record: &&Record| record.fields["entry"] == "headline";
    let reference = life.store.records("focus").find(on_headline).unwrap().reference.clone();
    life.set("focus", &reference, fields! { "minutes": 30 });
    assert_eq!(life.seen().focus.session(&reference).unwrap().name(), "headline");
}

#[test]
fn a_record_that_makes_no_sense_is_refused() {
    let mut life = Life::new();
    life.task("report", Fields::new());
    let record = |more: Fields| {
        let mut fields = fields! { "day": "2026-12-27", "minutes": 25 };
        fields.extend(more);
        fields
    };
    assert!(life.problem("focus", record(fields! { "entry": "nothing" })).contains("there is no entry"));
    assert!(life.problem("focus", record(fields! { "entry": "report/2026-12-27" })).contains("there is no"));
    let habit = fields! { "title": "Read", "per_week": 7, "since": "2026-12-01", "state": "active" };
    life.set("habit", "read", habit);
    let both = record(fields! { "entry": "report", "habit": "read" });
    assert!(life.problem("focus", both).contains("not for both"));
    assert!(life.problem("focus", record(fields! { "minutes": 2000 })).contains("minutes"));
    for (name, value) in [("focus-round", "long"), ("focus-rounds", "0"), ("focus-next", "yes")] {
        let problem = life.problem("setting", fields! { "name": name, "value": value });
        assert!(problem.contains("focus"), "{problem}");
    }
}

#[test]
fn the_lengths_are_ordinary_settings() {
    let mut life = Life::new();
    assert_eq!(focus::rhythm(&life.store), Rhythm::default());
    for (name, value) in [
        (focus::ROUND, "50m"),
        (focus::BREAK, "10m"),
        (focus::LONG_BREAK, "1h"),
        (focus::ROUNDS, "2"),
        (focus::NEXT, focus::BY_ITSELF),
    ] {
        life.store
            .commit(Author::Me, vec![Change::create("setting", fields! { "name": name, "value": value })])
            .unwrap();
    }
    let expected = Rhythm { round: 50, short_break: 10, long_break: 60, rounds: 2, goes_on: true };
    assert_eq!(focus::rhythm(&life.store), expected);
}

#[test]
fn statistics_compare_with_the_same_part_of_the_period_before() {
    let mut life = Life::new();
    let list = fields! { "title": "Work", "state": "active" };
    life.set("list", "work", list);
    life.task("report", fields! { "list": "work", "tags": ["writing"] });
    life.focused("2026-12-21", "09:30", 60, fields! { "entry": "report", "round": true });
    life.focused("2026-12-23", "23:50", 25, fields! { "round": true });
    life.focused("2026-12-14", "09:00", 30, fields! { "entry": "report" });
    life.focused("2026-12-18", "09:00", 45, fields! { "note": "Letters" });
    let focus = life.seen().focus;
    let week = focus.statistics(Period::Week, TODAY, date(2026, 12, 24).at(12, 0, 0, 0));
    assert_eq!((week.first, week.last), (date(2026, 12, 21), TODAY));
    assert_eq!((week.total.minutes, week.total.rounds), (85, 2));
    assert_eq!((week.before.minutes, week.is_compared_by_now), (30, true), "friday is still ahead");
    let minutes: Vec<u32> = week.bars.iter().map(|(_, minutes)| *minutes).collect();
    assert_eq!(minutes, [60, 0, 25, 0, 0, 0, 0], "a round over midnight belongs to the day it began");
    assert_eq!((week.hours[9], week.hours[10], week.hours[23], week.hours[0]), (30, 30, 10, 15));
    assert_eq!(week.busiest_hours(), Some((9, 11)));
    let friday = focus.statistics(Period::Day, date(2026, 12, 18), TODAY.at(12, 0, 0, 0));
    assert_eq!(friday.busiest_hours(), Some((9, 11)));
    let told = |shares: &[focus::Share]| -> Vec<String> {
        shares.iter().map(|share| format!("{} {}", share.title, share.minutes)).collect()
    };
    assert_eq!(told(&week.lists), ["Work 60", "No task 25"]);
    assert_eq!(told(&week.tags), ["#writing 60"]);
    assert_eq!(told(&week.tasks), ["report 60", "No task 25"]);
    let before = focus.statistics(Period::Week, date(2026, 12, 16), TODAY.at(12, 0, 0, 0));
    assert_eq!((before.total.minutes, before.is_compared_by_now), (75, false));
    let year = focus.statistics(Period::Year, TODAY, TODAY.at(12, 0, 0, 0));
    assert_eq!((year.bars.len(), year.bars[11]), (12, (date(2026, 12, 1), 160)));
    let marks = [date(2026, 12, 23), date(2026, 12, 24)].map(|day| focus.marks_on(day));
    assert_eq!(marks, [vec![Stretch::new(1430, 1440)], vec![Stretch::new(0, 15)]]);
}

#[test]
fn periods_step_over_the_ends_of_months_and_years() {
    assert_eq!(Period::Month.first(TODAY), date(2026, 12, 1));
    assert_eq!(Period::Month.last(date(2027, 2, 10)), date(2027, 2, 28));
    assert_eq!(Period::Year.last(TODAY), date(2026, 12, 31));
    assert_eq!(Period::Month.step(date(2026, 12, 31), 2), date(2027, 2, 28));
    assert_eq!(Period::Day.beside(-1), Period::Year);
}

#[test]
fn an_assistant_can_ask_where_the_time_went() {
    let mut life = Life::new();
    demo::fill(&mut life.store, TODAY).unwrap();
    let seen = life.seen();
    let week = exchange::focus(&seen, "week").unwrap();
    assert_eq!((week["from"].as_str(), week["to"].as_str()), (Some("2026-12-21"), Some("2026-12-27")));
    assert!(week["minutes"].as_u64().unwrap() > 300 && week["lists"].as_array().unwrap().len() > 1);
    let today = exchange::focus(&seen, "today").unwrap();
    assert_eq!((today["time"].as_str(), today["rounds"].as_u64()), (Some("50 min"), Some(2)));
    assert_eq!(today["tasks"][0]["title"], "Finish the pricing page");
    for which in ["last week", "week 2026-12-10", "month", "year", "yesterday", "2026-12-20"] {
        assert!(exchange::focus(&seen, which).is_some(), "{which}");
    }
    for which in ["", "soon", "week soon", "last thing"] {
        assert_eq!(exchange::focus(&seen, which), None, "{which}");
    }
    assert!(seen.review.focus.minutes > 0 && seen.review.focus_before.minutes > 0);
}

#[test]
fn the_sample_records_are_believable_and_never_ahead() {
    for today in [TODAY, date(2026, 3, 1), date(2028, 2, 29)] {
        let mut life = Life::new();
        demo::fill(&mut life.store, today).unwrap();
        let focus = Snapshot::of(&life.store, today, today).focus;
        assert!(focus.sessions.len() > 100);
        for session in &focus.sessions {
            let is_ahead = session.day > today || (session.day == today && session.time.is_some());
            assert!(!is_ahead, "{session:?}");
        }
        let most = (0..300).map(|back| focus.on_day(today.saturating_sub(back.days()))).max().unwrap();
        assert!((120..360).contains(&most), "{most}");
    }
}
