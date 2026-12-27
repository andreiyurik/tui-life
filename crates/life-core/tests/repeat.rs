use jiff::civil::{Date, date};
use life_core::action::{
    as_meant, change_every_one, change_this_one, finish_leftover, finish_or_reopen, move_every_one,
    move_this_one, skip, stop,
};
use life_core::event::Value;
use life_core::today::{Entry, EntryState};
use life_core::{Author, Change, Fields, Snapshot, Store, capture, fields};
use std::time::Instant;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);
const MONDAY: Date = date(2026, 12, 28);

struct Home {
    folder: TempDir,
    store: Store,
}

fn home() -> Home {
    let folder = tempfile::tempdir().unwrap();
    let store = Store::open(folder.path(), "desktop").unwrap();
    Home { folder, store }
}

fn entry(kind: &str, reference: &str, day: Date, repeat: &str, more: Fields) -> Change {
    let mut fields =
        fields! { "type": kind, "text": reference, "state": "open", "day": day, "repeat": repeat };
    fields.extend(more);
    Change::set("entry", reference, fields)
}

impl Home {
    fn with(changes: Vec<Change>) -> Self {
        let mut home = home();
        home.save(changes);
        home
    }

    fn save(&mut self, changes: Vec<Change>) -> Vec<String> {
        self.store.commit(Author::Me, changes).unwrap()
    }

    fn on(&self, day: Date, today: Date) -> Vec<Entry> {
        Snapshot::of(&self.store, today, day).journal.entries
    }

    fn texts(&self, day: Date, today: Date) -> Vec<String> {
        let told = |entry: Entry| {
            let state = match entry.state {
                EntryState::Done => "done",
                _ if entry.expected => "expected",
                _ => "open",
            };
            format!("{} {state}", entry.reference)
        };
        self.on(day, today).into_iter().map(told).collect()
    }

    fn series(&self, reference: &str, today: Date) -> Entry {
        let find = |entry: &Entry| entry.reference == reference;
        life_core::today::every_entry(&self.store, today).into_iter().find(find).unwrap()
    }

    fn finish(&mut self, reference: &str, today: Date) {
        let changes = finish_or_reopen(&self.series(reference, today), today);
        self.save(changes);
    }

    fn day(&self, reference: &str, today: Date) -> Option<Date> {
        self.series(reference, today).day
    }

    fn months_of(&self, today: Date, text: &str) -> Vec<(String, bool)> {
        let calendar = Snapshot::of(&self.store, today, today).calendar;
        let mut found = Vec::new();
        for (day, plans) in calendar.days() {
            for plan in plans.iter().filter(|plan| plan.text == text) {
                found.push((day.to_string(), plan.expected));
            }
        }
        found
    }
}

#[test]
fn a_finished_occurrence_stays_on_its_day_and_the_task_moves_on_as_one_change() {
    let mut home = Home::with(vec![
        entry("task", "water", TODAY, "every 3 days", fields! { "tags": ["home"], "minutes": 10 }),
        Change::set(
            "entry",
            "soil",
            fields! { "type": "task", "text": "Soil", "state": "done", "parent": "water" },
        ),
    ]);
    home.finish("water", TODAY);
    assert_eq!(home.texts(TODAY, TODAY), ["water/2026-12-27 done"]);
    let done = home.on(TODAY, TODAY).remove(0);
    assert_eq!((done.series.as_deref(), &done.repeat, done.minutes), (Some("water"), &None, Some(10)));
    assert_eq!(done.subtasks_done_and_total(), (1, 1));
    let next = home.series("water", TODAY);
    assert_eq!((next.day, next.state, next.moves), (Some(date(2026, 12, 30)), EntryState::Open, 0));
    assert_eq!(next.subtasks_done_and_total(), (0, 1));
    let snapshot = Snapshot::of(&home.store, TODAY, TODAY);
    assert_eq!(snapshot.today.tasks_done_and_total(), (1, 1));
    assert_eq!(snapshot.review.tasks_done_and_total(), (1, 1));
    assert_eq!(snapshot.tasks.tags["home"], 1, "history does not make a tag look busy");
    let reverted = home.store.undo(Author::Me).unwrap().unwrap();
    assert_eq!(reverted.text, "water");
    assert_eq!(home.texts(TODAY, TODAY), ["water open"]);
    assert_eq!(home.series("water", TODAY).subtasks_done_and_total(), (1, 1));
}

#[test]
fn two_devices_that_finish_the_same_occurrence_make_one_finished_copy() {
    let mut desktop = Home::with(vec![entry("task", "water", TODAY, "every week for 3 times", fields! {})]);
    let mut phone = Store::open(desktop.folder.path(), "phone").unwrap();
    let before = life_core::today::every_entry(&phone, TODAY).remove(0);
    desktop.finish("water", TODAY);
    let changes = finish_or_reopen(&before, TODAY);
    phone.commit(Author::Me, changes).unwrap();
    desktop.store.refresh().unwrap();
    assert_eq!(desktop.texts(TODAY, TODAY), ["water/2026-12-27 done"]);
    let next = desktop.series("water", TODAY);
    assert_eq!(next.day, Some(date(2027, 1, 3)));
    assert_eq!(next.repeat.unwrap().to_string(), "every week for 2 times");
}

#[test]
fn a_device_that_was_behind_does_not_bring_a_finished_day_back() {
    let mut desktop = Home::with(vec![entry("task", "vitamins", TODAY, "every day", fields! {})]);
    let mut phone = Store::open(desktop.folder.path(), "phone").unwrap();
    let before = life_core::today::every_entry(&phone, TODAY).remove(0);
    desktop.finish("vitamins", TODAY);
    desktop.finish("vitamins", MONDAY);
    phone.commit(Author::Me, finish_or_reopen(&before, TODAY)).unwrap();
    desktop.store.refresh().unwrap();
    assert_eq!(desktop.day("vitamins", MONDAY), Some(date(2026, 12, 29)));
    assert_eq!(desktop.texts(MONDAY, MONDAY), ["vitamins/2026-12-28 done"]);
}

#[test]
fn a_task_finished_late_goes_to_the_next_date_after_today() {
    let monday = date(2026, 12, 14);
    let mut home = Home::with(vec![entry("task", "review", monday, "every week", fields! {})]);
    let late = Snapshot::of(&home.store, TODAY, TODAY).today.leftovers;
    assert_eq!(late.len(), 1);
    home.save(finish_leftover(&late[0], TODAY));
    assert_eq!(home.texts(TODAY, TODAY), ["review/2026-12-14 done"]);
    assert_eq!(home.day("review", TODAY), Some(MONDAY));
    assert!(Snapshot::of(&home.store, TODAY, TODAY).today.leftovers.is_empty());
}

#[test]
fn a_task_counted_from_its_finish_comes_back_later_when_it_was_late() {
    let mut home = Home::with(vec![entry(
        "task",
        "filter",
        date(2026, 12, 20),
        "every 2 months after finishing",
        fields! {},
    )]);
    let late = Snapshot::of(&home.store, TODAY, TODAY).today.leftovers.remove(0);
    home.save(finish_leftover(&late, TODAY));
    assert_eq!(home.day("filter", TODAY), Some(date(2027, 2, 27)));
}

#[test]
fn the_last_time_simply_finishes_the_task() {
    let mut home = Home::with(vec![entry("task", "course", TODAY, "every day for 2 times", fields! {})]);
    home.finish("course", TODAY);
    home.finish("course", MONDAY);
    assert_eq!(home.texts(MONDAY, MONDAY), ["course done"]);
    assert!(Snapshot::of(&home.store, MONDAY, MONDAY).tasks.open.is_empty());
    assert_eq!(home.months_of(MONDAY, "course").len(), 2);
    home.finish("course", MONDAY);
    assert_eq!(home.texts(MONDAY, MONDAY), ["course open"]);
}

#[test]
fn a_finished_occurrence_opened_again_is_one_task_of_its_own() {
    let mut home = Home::with(vec![entry("task", "water", TODAY, "every 3 days", fields! {})]);
    home.finish("water", TODAY);
    let done = home.on(TODAY, TODAY).remove(0);
    home.save(finish_or_reopen(&done, TODAY));
    assert_eq!(home.texts(TODAY, TODAY), ["water/2026-12-27 open"]);
    assert_eq!(home.day("water", TODAY), Some(date(2026, 12, 30)));
    let open = home.on(TODAY, TODAY).remove(0);
    home.save(finish_or_reopen(&open, TODAY));
    assert_eq!(home.texts(TODAY, TODAY), ["water/2026-12-27 done"]);
}

#[test]
fn the_next_one_may_be_finished_early_but_not_the_ones_after_it() {
    let friday = date(2027, 1, 1);
    let mut home = Home::with(vec![entry("task", "rent", friday, "every month", fields! {})]);
    let february = home.on(date(2027, 2, 1), TODAY).remove(0);
    assert!(february.expected);
    assert_eq!(finish_or_reopen(&february, TODAY), Vec::new());
    home.finish("rent", TODAY);
    assert_eq!(home.texts(TODAY, TODAY), ["rent/2027-01-01 done"]);
    assert_eq!(home.day("rent", TODAY), Some(date(2027, 2, 1)));
}

#[test]
fn future_occurrences_are_expected_for_a_year() {
    let home = Home::with(vec![
        entry("task", "pay", date(2026, 12, 31), "every month", fields! {}),
        entry("task", "filter", TODAY, "every 2 weeks after finishing", fields! {}),
    ]);
    let pay = home.months_of(TODAY, "pay");
    assert_eq!(pay.len(), 12);
    assert_eq!(pay[0], ("2026-12-31".to_owned(), false));
    assert_eq!((&pay[1], &pay[2]), (&("2027-01-31".to_owned(), true), &("2027-02-28".to_owned(), true)));
    assert_eq!(home.months_of(TODAY, "filter").len(), 1, "nobody knows when it will be finished");
    let told = Snapshot::of(&home.store, TODAY, TODAY);
    let around: Vec<_> = told.calendar.around(TODAY).into_iter().collect();
    assert_eq!(around.len(), 2, "the assistant reads the rule and not every date of it");
}

#[test]
fn a_late_task_expects_nothing_before_tomorrow() {
    let home = Home::with(vec![entry("task", "vitamins", date(2026, 12, 25), "every day", fields! {})]);
    let days = home.months_of(TODAY, "vitamins");
    assert_eq!((days[0].0.as_str(), days[1].0.as_str()), ("2026-12-25", "2026-12-28"));
    assert!(home.texts(TODAY, TODAY).is_empty());
    assert_eq!(home.texts(MONDAY, TODAY), ["vitamins/2026-12-28 expected"]);
}

#[test]
fn a_repeating_event_that_is_over_moves_on_by_itself() {
    let tuesday = date(2026, 12, 15);
    let more = fields! { "time": "10:00", "minutes": 30 };
    let home = Home::with(vec![entry("event", "standup", tuesday, "every week for 6 times", more)]);
    let events = home.store.event_count();
    assert_eq!(home.day("standup", TODAY), Some(date(2026, 12, 29)));
    assert_eq!(home.day("standup", date(2026, 12, 29)), Some(date(2026, 12, 29)));
    let next = home.series("standup", date(2026, 12, 30));
    assert_eq!(next.day, Some(date(2027, 1, 5)));
    assert_eq!(next.repeat.unwrap().to_string(), "every week for 3 times");
    assert_eq!(home.texts(tuesday, TODAY), ["standup/2026-12-15 open"]);
    assert_eq!(home.texts(date(2027, 1, 5), TODAY), ["standup/2027-01-05 expected"]);
    let days = home.months_of(TODAY, "standup");
    assert_eq!(days.len(), 6);
    assert_eq!(days.iter().filter(|(_, expected)| *expected).count(), 3);
    assert_eq!(home.series("standup", date(2027, 6, 1)).day, Some(date(2027, 1, 19)));
    assert_eq!(home.store.event_count(), events);
}

#[test]
fn an_event_can_be_checked_off_but_not_before_its_day() {
    let more = fields! { "time": "10:00" };
    let mut home = Home::with(vec![entry("event", "standup", TODAY, "every week", more)]);
    home.finish("standup", TODAY);
    assert_eq!(home.texts(TODAY, TODAY), ["standup/2026-12-27 done"]);
    let next = home.series("standup", TODAY);
    assert_eq!(next.day, Some(date(2027, 1, 3)));
    assert_eq!(finish_or_reopen(&next, TODAY), Vec::new());
}

#[test]
fn skipping_leaves_nothing_behind() {
    let mut home = Home::with(vec![
        entry("task", "water", date(2026, 12, 25), "every day for 3 times", fields! {}),
        entry("event", "standup", MONDAY, "every mon", fields! { "time": "10:00" }),
    ]);
    home.save(skip(&home.series("water", TODAY), TODAY));
    assert_eq!(home.texts(TODAY, TODAY), ["water open"]);
    assert_eq!(home.series("water", TODAY).repeat.unwrap().to_string(), "every day for 2 times");
    home.save(skip(&home.series("water", TODAY), TODAY));
    home.save(skip(&home.series("water", TODAY), TODAY));
    assert_eq!(home.months_of(TODAY, "water"), [], "the last one was skipped too");
    home.save(skip(&home.series("standup", TODAY), TODAY));
    assert!(home.texts(MONDAY, TODAY).is_empty());
    assert_eq!(home.day("standup", TODAY), Some(date(2027, 1, 4)));
    let later = home.on(date(2027, 1, 18), TODAY).remove(0);
    home.save(skip(&later, TODAY));
    assert!(home.texts(date(2027, 1, 18), TODAY).is_empty());
    assert_eq!(home.texts(date(2027, 1, 25), TODAY), ["standup/2027-01-25 expected"]);
}

#[test]
fn only_this_one_moves_and_counts_as_moved() {
    let mut home = Home::with(vec![
        entry("task", "clean", TODAY, "every sun", fields! { "minutes": 30 }),
        Change::set(
            "entry",
            "kitchen",
            fields! { "type": "task", "text": "Kitchen", "state": "done", "parent": "clean" },
        ),
    ]);
    let wednesday = date(2026, 12, 30);
    home.save(move_this_one(&home.series("clean", TODAY), wednesday, TODAY));
    assert_eq!(home.texts(wednesday, TODAY), ["clean/2026-12-27 open"]);
    let moved = home.on(wednesday, TODAY).remove(0);
    assert_eq!((moved.moves, moved.minutes), (1, Some(30)));
    assert_eq!(moved.subtasks_done_and_total(), (1, 1), "what was done stays with it");
    let next = home.series("clean", TODAY);
    assert_eq!((next.day, next.moves), (Some(date(2027, 1, 3)), 0));
    assert_eq!(next.subtasks_done_and_total(), (0, 1));
    home.save(move_this_one(&moved, date(2026, 12, 31), TODAY));
    assert_eq!(home.on(date(2026, 12, 31), TODAY)[0].moves, 2);
    let expected = home.on(date(2027, 1, 10), TODAY).remove(0);
    home.save(move_this_one(&expected, date(2027, 1, 11), TODAY));
    assert_eq!(home.texts(date(2027, 1, 11), TODAY), ["clean/2027-01-10 open"]);
    assert!(home.texts(date(2027, 1, 10), TODAY).is_empty());
    assert_eq!(home.day("clean", TODAY), Some(date(2027, 1, 3)));
}

#[test]
fn a_daily_task_put_off_until_tomorrow_does_not_come_twice() {
    let mut home = Home::with(vec![entry("task", "vitamins", TODAY, "every day", fields! {})]);
    home.save(move_this_one(&home.series("vitamins", TODAY), MONDAY, TODAY));
    assert_eq!(home.texts(MONDAY, TODAY), ["vitamins open"]);
    assert!(home.texts(TODAY, TODAY).is_empty());
}

#[test]
fn a_task_counted_from_its_finish_just_waits_longer() {
    let mut home =
        Home::with(vec![entry("task", "water", TODAY, "every 3 days after finishing", fields! {})]);
    home.save(move_this_one(&home.series("water", TODAY), MONDAY, TODAY));
    assert_eq!(home.texts(MONDAY, TODAY), ["water open"]);
    assert_eq!(home.store.records("entry").count(), 1);
}

#[test]
fn the_whole_series_moves_to_another_weekday() {
    let mut home = Home::with(vec![entry("event", "yoga", MONDAY, "every mon", fields! { "time": "19:00" })]);
    home.save(move_every_one(&home.store, &home.series("yoga", TODAY), MONDAY, date(2026, 12, 30)));
    let days = home.months_of(TODAY, "yoga");
    assert_eq!((days[0].0.as_str(), days[1].0.as_str()), ("2026-12-30", "2027-01-06"));
    assert_eq!(home.series("yoga", TODAY).repeat.unwrap().to_string(), "every wed");
}

#[test]
fn stopping_an_event_keeps_the_ones_that_happened() {
    let mut home = Home::with(vec![entry("event", "yoga", date(2026, 12, 14), "every mon", fields! {})]);
    home.save(stop(&home.store, &home.series("yoga", TODAY)));
    let days = home.months_of(TODAY, "yoga");
    assert_eq!(days, [("2026-12-14".to_owned(), false), ("2026-12-21".to_owned(), false)]);
    let mut new = Home::with(vec![entry("event", "run", MONDAY, "every mon", fields! {})]);
    new.save(stop(&new.store, &new.series("run", TODAY)));
    assert_eq!(new.months_of(TODAY, "run"), []);
}

#[test]
fn a_changed_rule_of_an_event_keeps_the_ones_that_happened() {
    let first = date(2026, 12, 14);
    let mut home = Home::with(vec![entry("event", "yoga", first, "every mon", fields! { "time": "19:00" })]);
    home.save(vec![Change::set("entry", "yoga/2027-01-11", fields! { "day": "2027-01-12" })]);
    home.save(change_every_one(&home.store, &home.series("yoga", TODAY), fields! { "repeat": "every thu" }));
    let shown = |home: &Home, day: Date| home.on(day, TODAY).len();
    let days = [first, date(2026, 12, 21), date(2026, 12, 31), date(2027, 1, 7), date(2027, 1, 14)];
    assert_eq!(days.map(|day| shown(&home, day)), [1; 5]);
    let days = [MONDAY, date(2027, 1, 4), date(2027, 1, 11), date(2027, 1, 12)];
    assert_eq!(days.map(|day| shown(&home, day)), [0; 4]);
    let following = home.series("yoga-from-2026-12-28", TODAY);
    assert_eq!((following.time.as_deref(), following.day), (Some("19:00"), Some(date(2026, 12, 31))));
    let later = date(2027, 2, 1);
    home.save(change_every_one(
        &home.store,
        &home.series("yoga-from-2026-12-28", later),
        fields! { "day": "2027-02-05" },
    ));
    assert_eq!(home.day("yoga-from-2027-02-04", later), Some(date(2027, 2, 5)));
    assert_eq!(home.series("yoga-from-2027-02-04", later).repeat.unwrap().to_string(), "every fri");
    home.store.undo(Author::Me).unwrap();
    home.store.undo(Author::Me).unwrap();
    assert_eq!(home.series("yoga", TODAY).repeat.unwrap().to_string(), "every mon");
    assert_eq!(shown(&home, date(2027, 1, 12)), 1);
}

#[test]
fn a_change_of_only_the_words_stays_one_record() {
    let mut home = Home::with(vec![entry("event", "yoga", date(2026, 12, 14), "every mon", fields! {})]);
    home.save(change_every_one(&home.store, &home.series("yoga", TODAY), fields! { "text": "Yoga class" }));
    assert_eq!(home.store.records("entry").count(), 1);
    assert_eq!(home.on(date(2026, 12, 14), TODAY)[0].text, "Yoga class");
}

#[test]
fn one_date_of_a_task_can_be_changed_and_the_next_ones_stay() {
    let mut home = Home::with(vec![entry("task", "water", TODAY, "every 3 days", fields! {})]);
    let longer = fields! { "text": "Water and feed", "time": "18:00" };
    home.save(change_this_one(&home.series("water", TODAY), longer, TODAY));
    assert_eq!(home.on(TODAY, TODAY)[0].text, "Water and feed");
    let next = home.series("water", TODAY);
    assert_eq!((next.text.as_str(), next.time, next.day), ("water", None, Some(date(2026, 12, 30))));
}

#[test]
fn a_change_of_one_date_needs_only_the_changed_fields() {
    let mut home = Home::with(vec![entry("event", "yoga", MONDAY, "every mon", fields! { "time": "19:00" })]);
    home.save(vec![Change::set(
        "entry",
        "yoga/2027-01-04",
        fields! { "time": "20:00", "text": "Long yoga" },
    )]);
    let changed = home.on(date(2027, 1, 4), TODAY).remove(0);
    assert_eq!((changed.time.as_deref(), changed.text.as_str()), (Some("20:00"), "Long yoga"));
    assert_eq!(home.months_of(TODAY, "Long yoga").len(), 1);
    let wrong = Change::set("entry", "yoga/2027-01-05", fields! { "time": "20:00" });
    let problem = home.store.commit(Author::Me, vec![wrong]).unwrap_err().to_string();
    assert!(problem.contains("has nothing on 2027-01-05: it repeats every mon"), "{problem}");
}

#[test]
fn a_rule_that_cannot_work_is_explained() {
    let mut home = home();
    let mut problem = |change: Change| home.store.commit(Author::Me, vec![change]).unwrap_err().to_string();
    let words = problem(entry("task", "a", TODAY, "every blue moon", fields! {}));
    assert!(words.contains("entry.repeat must be a rule like \"every day\""), "{words}");
    let words = problem(entry("task", "a", TODAY, "every day", fields! { "day": Value::Null }));
    assert!(words.contains("needs a \"day\""), "{words}");
    let words = problem(entry("note", "a", TODAY, "every day", fields! {}));
    assert!(words.contains("a note cannot repeat"), "{words}");
    home.save(vec![entry("event", "yoga", MONDAY, "every mon", fields! {})]);
    let other = Change::set("entry", "yoga", fields! { "repeat": "every tue" });
    let words = home.store.commit(Author::Me, vec![other]).unwrap_err().to_string();
    assert!(words.contains("needs a \"day\" too"), "{words}");
}

#[test]
fn a_repeating_record_left_without_a_day_by_two_devices_is_not_lost() {
    let mut home = home();
    let folder = home.folder.path().join("events/phone");
    std::fs::create_dir_all(&folder).unwrap();
    let event = fields! {
        "id": "2026-12-27T09:00:00.000Z/0/phone", "by": "me", "do": "set", "kind": "entry", "ref": "water",
        "fields": fields! { "type": "task", "text": "Water", "state": "open", "repeat": "every day" },
    };
    std::fs::write(folder.join("2026-12.jsonl"), format!("{}\n", Value::Object(event))).unwrap();
    home.store.refresh().unwrap();
    assert!(home.store.issues().is_empty());
    let task = Snapshot::of(&home.store, TODAY, TODAY).tasks.open.remove(0);
    assert!(!task.is_repeating());
    home.save(finish_or_reopen(&task, TODAY));
    assert_eq!(home.texts(TODAY, TODAY), ["water done"]);
}

#[test]
fn done_written_by_an_assistant_means_this_time_only() {
    let mut home = Home::with(vec![entry("task", "water", TODAY, "every 3 days", fields! {})]);
    for (reference, today) in [("water", TODAY), ("water/2026-12-30", date(2026, 12, 30))] {
        let done = Change::set("entry", reference, fields! { "state": "done", "details": "Quick" });
        let changes = as_meant(&home.store, vec![done], today);
        home.save(changes);
        assert_eq!(home.on(today, today)[0].details.as_deref(), Some("Quick"));
    }
    assert_eq!(home.day("water", TODAY), Some(date(2027, 1, 2)));
    let plain = vec![Change::set("entry", "water", fields! { "priority": "high" })];
    assert_eq!(as_meant(&home.store, plain.clone(), TODAY), plain);
    let ends = vec![Change::set("entry", "water", fields! { "state": "done", "repeat": Value::Null })];
    assert_eq!(as_meant(&home.store, ends.clone(), TODAY), ends);
}

#[test]
fn a_typed_line_becomes_a_series_that_moves_on() {
    let mut home = home();
    let known = Snapshot::of(&home.store, TODAY, TODAY).known;
    let line = capture::parse("Water the plants every 3 days for 2 weeks", TODAY, &known).unwrap();
    let reference = home.save(line.changes).pop().unwrap();
    for (today, next) in [(TODAY, date(2026, 12, 30)), (date(2026, 12, 30), date(2027, 1, 2))] {
        home.finish(&reference, today);
        assert_eq!(home.day(&reference, today), Some(next));
    }
    assert_eq!(home.months_of(date(2027, 1, 2), "Water the plants").len(), 5);
}

#[test]
#[ignore = "measures speed on this computer"]
fn a_year_of_daily_routines_stays_quick() {
    let mut home = home();
    for number in 0..10 {
        let reference = format!("routine-{number}");
        home.save(vec![entry("task", &reference, date(2026, 1, 1), "every day", fields! {})]);
        let steps = (0..3).map(|step| {
            let fields =
                fields! { "type": "task", "text": "Step", "state": "open", "parent": reference.clone() };
            Change::set("entry", format!("step-{number}-{step}"), fields)
        });
        home.save(steps.collect());
    }
    let mut day = date(2026, 1, 1);
    while day < TODAY {
        let entries = life_core::today::every_entry(&home.store, day);
        let changes = entries
            .iter()
            .filter(|entry| entry.reference.starts_with("routine-") && entry.is_repeating())
            .flat_map(|entry| finish_or_reopen(entry, day))
            .collect();
        home.save(changes);
        day = day.tomorrow().unwrap();
    }
    let records = home.store.records("entry").count();
    let started = Instant::now();
    Snapshot::of(&home.store, TODAY, TODAY);
    let reading = started.elapsed();
    let started = Instant::now();
    home.save(vec![Change::set("entry", "routine-1", fields! { "priority": "high" })]);
    eprintln!("{records} records, read in {reading:?}, saved in {:?}", started.elapsed());
}
