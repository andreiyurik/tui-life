use jiff::ToSpan;
use jiff::civil::{Date, date};
use life_core::habit::{
    Beside, HabitState, HabitToday, Logged, PartOfDay, log, moved_by, one_less, press, put,
};
use life_core::{Author, Change, Fields, Store, Today, fields};
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);

struct Home {
    folder: TempDir,
    store: Store,
}

impl Home {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let store = Store::open(folder.path(), "desktop").unwrap();
        Self { folder, store }
    }

    fn with(habits: &[(&str, Fields)]) -> Self {
        let mut home = Self::new();
        for (reference, more) in habits {
            let mut fields = fields! {
                "title": reference, "per_week": 7, "since": "2026-12-01", "state": "active",
            };
            fields.extend(more.clone());
            home.save(vec![Change::set("habit", *reference, fields)]);
        }
        home
    }

    fn water() -> Self {
        Self::with(&[("water", fields! { "amount": 8, "unit": "glasses" })])
    }

    fn save(&mut self, changes: Vec<Change>) {
        self.store.commit(Author::Me, changes).unwrap();
    }

    fn today(&self) -> Today {
        Today::of(&self.store, TODAY)
    }

    fn habit(&self, reference: &str) -> HabitToday {
        self.today().habit(reference).unwrap().clone()
    }

    fn press(&mut self, reference: &str, day: Date) {
        let changes = press(&self.store, &self.habit(reference), day);
        self.save(changes);
    }

    fn log(&mut self, reference: &str, logged: Logged) {
        let changes = log(&self.store, &self.habit(reference), TODAY, logged);
        self.save(changes);
    }

    fn progress(&self, reference: &str) -> String {
        self.habit(reference).progress_on(TODAY).unwrap()
    }

    fn titles(&self) -> Vec<String> {
        self.today().habits.into_iter().map(|habit| habit.title).collect()
    }
}

fn copy_logs(from: &Path, to: &Path, device: &str) {
    let (from, to) = (from.join("events").join(device), to.join("events").join(device));
    fs::create_dir_all(&to).unwrap();
    for file in fs::read_dir(from).unwrap().map(|file| file.unwrap().path()) {
        fs::copy(&file, to.join(file.file_name().unwrap())).unwrap();
    }
}

#[test]
fn portions_add_up_and_one_undo_takes_back_one_press() {
    let mut home = Home::water();
    assert_eq!(home.progress("water"), "0/8 glasses");
    for _ in 0..3 {
        home.press("water", TODAY);
    }
    assert_eq!(home.progress("water"), "3/8 glasses");
    assert!(!home.habit("water").done_today);
    home.store.undo(Author::Me).unwrap();
    assert_eq!(home.progress("water"), "2/8 glasses");
    for _ in 0..7 {
        home.press("water", TODAY);
    }
    assert_eq!(home.progress("water"), "9/8 glasses");
    assert!(home.habit("water").done_today);
}

#[test]
fn two_devices_that_were_offline_keep_all_their_portions() {
    let (mut left, right) = (Home::water(), TempDir::new().unwrap());
    copy_logs(left.folder.path(), right.path(), "desktop");
    let mut phone = Store::open(right.path(), "phone").unwrap();
    left.press("water", TODAY);
    left.press("water", TODAY);
    for _ in 0..3 {
        let habit = Today::of(&phone, TODAY).habits.remove(0);
        let changes = press(&phone, &habit, TODAY);
        phone.commit(Author::Me, changes).unwrap();
    }
    copy_logs(right.path(), left.folder.path(), "phone");
    left.store.refresh().unwrap();
    assert_eq!(left.progress("water"), "5/8 glasses");
}

#[test]
fn a_whole_day_is_one_check_and_more_can_still_be_added_to_it() {
    let mut home = Home::water();
    home.press("water", TODAY);
    home.log("water", Logged::All);
    assert_eq!(home.progress("water"), "8/8 glasses");
    home.press("water", TODAY);
    assert_eq!(home.progress("water"), "9/8 glasses");
    for left in ["8/8 glasses", "1/8 glasses", "0/8 glasses"] {
        let changes = one_less(&home.store, &home.habit("water"), TODAY);
        home.save(changes);
        assert_eq!(home.progress("water"), left);
    }
    assert!(one_less(&home.store, &home.habit("water"), TODAY).is_empty());
}

#[test]
fn an_exact_amount_replaces_what_was_there_and_the_rest_is_kept() {
    let mut home = Home::water();
    for (logged, progress) in [
        (Logged::More(5.0), "5/8 glasses"),
        (Logged::More(1.0), "6/8 glasses"),
        (Logged::Less(2.0), "4/8 glasses"),
        (Logged::Exactly(7.0), "7/8 glasses"),
        (Logged::Less(20.0), "0/8 glasses"),
        (Logged::All, "8/8 glasses"),
        (Logged::Exactly(3.0), "3/8 glasses"),
    ] {
        home.log("water", logged);
        assert_eq!(home.progress("water"), progress, "{logged:?}");
    }
}

#[test]
fn a_habit_done_at_once_is_turned_on_and_off_like_any_other() {
    let mut home = Home::with(&[("read", fields! { "amount": 20, "unit": "pages" }), ("walk", fields! {})]);
    for habit in ["read", "walk"] {
        for done in [true, false, true] {
            home.press(habit, TODAY);
            assert_eq!(home.habit(habit).done_today, done, "{habit}");
        }
    }
    assert_eq!(home.progress("read"), "20/20 pages");
    assert_eq!(home.store.records("portion").count(), 0);
    home.press("read", TODAY);
    home.log("read", Logged::More(12.0));
    home.press("read", TODAY);
    assert_eq!(home.progress("read"), "20/20 pages");
    home.press("read", TODAY);
    assert_eq!(home.progress("read"), "12/20 pages");
}

#[test]
fn focus_time_counts_for_a_habit_measured_in_time() {
    let mut home = Home::with(&[
        ("stretch", fields! { "amount": 30, "unit": "min" }),
        ("write", fields! { "amount": 2, "unit": "h" }),
        ("read", fields! { "amount": 20, "unit": "pages" }),
    ]);
    let focus = |habit: &str, minutes: u32| {
        Change::create("focus", fields! { "day": TODAY, "minutes": minutes, "habit": habit })
    };
    home.save(vec![focus("stretch", 20), focus("write", 90), focus("read", 45)]);
    let told = |home: &Home| ["stretch", "write", "read"].map(|habit| home.progress(habit));
    assert_eq!(told(&home), ["20/30 min", "1.5/2 h", "0/20 pages"]);
    home.press("stretch", TODAY);
    assert_eq!(home.progress("stretch"), "30/30 min");
    home.press("stretch", TODAY);
    home.save(vec![focus("stretch", 15)]);
    assert_eq!(home.progress("stretch"), "35/30 min");
    assert!(home.habit("stretch").done_today);
    assert!(press(&home.store, &home.habit("stretch"), TODAY).is_empty(), "focus time is corrected in focus");
    assert!(log(&home.store, &home.habit("stretch"), TODAY, Logged::Exactly(10.0)).is_empty());
}

#[test]
fn past_days_keep_what_was_asked_on_them_when_the_amount_changes() {
    let mut home = Home::water();
    let yesterday = TODAY.saturating_sub(1.day());
    let changes = log(&home.store, &home.habit("water"), yesterday, Logged::More(8.0));
    home.save(changes);
    home.press("water", TODAY);
    home.save(vec![Change::set("habit", "water", fields! { "amount": 10 })]);
    let water = home.habit("water");
    assert_eq!(water.progress_on(yesterday).unwrap(), "8/8 glasses");
    assert_eq!(water.progress_on(TODAY).unwrap(), "1/10 glasses");
    assert_eq!(water.done_this_week, 1);
}

#[test]
fn a_check_of_an_older_app_makes_the_whole_day() {
    let mut home = Home::water();
    home.save(vec![Change::create("check", fields! { "habit": "water", "day": TODAY, "done": true })]);
    assert_eq!(home.progress("water"), "8/8 glasses");
    home.save(vec![Change::create("check", fields! { "habit": "water", "day": TODAY, "done": false })]);
    assert_eq!(home.progress("water"), "0/8 glasses");
}

#[test]
fn an_archived_habit_leaves_the_day_and_keeps_its_history() {
    let mut home = Home::water();
    home.log("water", Logged::All);
    home.save(vec![Change::set("habit", "water", fields! { "state": "archived" })]);
    let today = home.today();
    assert!(today.habits.is_empty());
    let water = today.habit("water").unwrap();
    assert_eq!((water.state, water.days.len()), (HabitState::Archived, 1));
}

#[test]
fn habits_stand_by_part_of_the_day_and_then_by_hand() {
    let mut home = Home::with(&[
        ("any", fields! {}),
        ("run", fields! { "part_of_day": "evening" }),
        ("tea", fields! { "part_of_day": "morning" }),
        ("pills", fields! { "part_of_day": "morning" }),
    ]);
    assert_eq!(home.titles(), ["tea", "pills", "run", "any"]);
    let step = |home: &mut Home, moved: &str, by: isize| {
        let change = moved_by(&home.today().habits, moved, by);
        change.map(|change| home.save(vec![change])).is_some()
    };
    assert!(step(&mut home, "pills", -1));
    assert_eq!(home.titles(), ["pills", "tea", "run", "any"]);
    assert!(!step(&mut home, "pills", -1));
    assert!(step(&mut home, "tea", 1));
    assert_eq!(home.titles(), ["pills", "tea", "run", "any"]);
    assert_eq!(home.habit("tea").part_of_day, Some(PartOfDay::Evening));
    let to_the_end = put(&home.today().habits, "pills", "any", Beside::Below).unwrap();
    home.save(vec![to_the_end]);
    assert_eq!(home.titles(), ["tea", "run", "any", "pills"]);
    assert_eq!(home.habit("pills").part_of_day, None);
}

#[test]
fn an_amount_that_makes_no_sense_is_refused() {
    let mut home = Home::water();
    for fields in [
        fields! { "habit": "water", "day": TODAY, "amount": 0 },
        fields! { "habit": "nobody", "day": TODAY, "amount": 1 },
    ] {
        assert!(home.store.commit(Author::Me, vec![Change::create("portion", fields)]).is_err());
    }
    for fields in
        [fields! { "amount": -3 }, fields! { "remind": ["soon"] }, fields! { "part_of_day": "night" }]
    {
        assert!(home.store.commit(Author::Me, vec![Change::set("habit", "water", fields)]).is_err());
    }
    let unit_alone = Change::set("habit", "water", fields! { "amount": serde_json::Value::Null });
    assert!(home.store.commit(Author::Me, vec![unit_alone]).is_err());
}

#[test]
fn a_day_filled_at_once_is_not_counted_again_by_focus_time() {
    let mut home = Home::with(&[("stretch", fields! { "amount": 20, "unit": "min" })]);
    home.log("stretch", Logged::All);
    let focus = |minutes: u32| {
        Change::create("focus", fields! { "day": TODAY, "minutes": minutes, "habit": "stretch" })
    };
    home.save(vec![focus(12)]);
    assert_eq!(home.progress("stretch"), "20/20 min");
    home.save(vec![focus(13)]);
    assert_eq!(home.progress("stretch"), "25/20 min");
}
