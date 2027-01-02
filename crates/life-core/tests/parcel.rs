use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, Zoned};
use life_core::event::Origin;
use life_core::parcel::{Parcel, bytes_held, held, latest_of, parcels_for, take_in};
use life_core::store::{BroughtBack, confirm, device_of_the_watch};
use life_core::{Author, Change, Store, Today, fields};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

static TODAY: LazyLock<Date> = LazyLock::new(|| Zoned::now().date());

fn add(root: &Path, device: &str, text: &str) {
    let task =
        Change::create("entry", fields! { "type": "task", "text": text, "state": "open", "day": *TODAY });
    Store::open(root, device).unwrap().commit(Author::Me, vec![task]).unwrap();
}

fn texts(root: &Path) -> Vec<String> {
    let store = Store::open(root, "reader").unwrap();
    assert_eq!(store.issues(), []);
    let mut texts: Vec<String> =
        Today::of(&store, *TODAY).entries.into_iter().map(|entry| entry.text).collect();
    texts.sort();
    texts
}

fn pass(from: &Path, to: &Path) -> usize {
    let parcels = parcels_for(from, &held(to).unwrap()).unwrap();
    parcels.iter().map(|parcel| take_in(to, parcel, Timestamp::now()).unwrap().added).sum()
}

fn logs_of(root: &Path, device: &str) -> impl Iterator<Item = PathBuf> {
    let logs = fs::read_dir(root.join("events").join(device)).unwrap();
    let logs = logs.map(|entry| entry.unwrap().path());
    logs.filter(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
}

fn log_of(root: &Path, device: &str) -> PathBuf {
    logs_of(root, device).next().unwrap()
}

fn month_of(root: &Path, device: &str) -> String {
    log_of(root, device).file_stem().unwrap().to_str().unwrap().to_owned()
}

#[test]
fn both_sides_end_with_the_same_files() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    add(left.path(), "desktop", "Write");
    add(right.path(), "phone", "Call");
    assert_eq!((pass(left.path(), right.path()), pass(right.path(), left.path())), (1, 1));
    assert_eq!(texts(left.path()), ["Call", "Write"]);
    assert_eq!(held(left.path()).unwrap(), held(right.path()).unwrap());
    assert_eq!((pass(left.path(), right.path()), pass(right.path(), left.path())), (0, 0));
}

#[test]
fn only_the_new_lines_travel() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    add(left.path(), "desktop", "Old one");
    pass(left.path(), right.path());
    add(left.path(), "desktop", "New one");
    let parcels = parcels_for(left.path(), &held(right.path()).unwrap()).unwrap();
    assert_eq!(parcels.len(), 1);
    assert!(parcels[0].lines.contains("New one") && !parcels[0].lines.contains("Old one"));
}

#[test]
fn files_that_went_apart_keep_the_lines_of_both() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    add(left.path(), "desktop", "First");
    pass(left.path(), right.path());
    thread::sleep(Duration::from_millis(5));
    add(left.path(), "desktop", "Only left");
    thread::sleep(Duration::from_millis(5));
    add(right.path(), "desktop", "Only right");
    assert_eq!((pass(left.path(), right.path()), pass(right.path(), left.path())), (1, 1));
    assert_eq!(texts(left.path()), ["First", "Only left", "Only right"]);
    assert_eq!(texts(left.path()), texts(right.path()));
    assert_eq!((pass(left.path(), right.path()), pass(right.path(), left.path())), (0, 0));
}

#[test]
fn a_line_that_is_still_being_written_waits() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    add(left.path(), "desktop", "Whole");
    let mut log = OpenOptions::new().append(true).open(log_of(left.path(), "desktop")).unwrap();
    log.write_all(b"{\"id\":\"2026-12-2").unwrap();
    assert_eq!(pass(left.path(), right.path()), 1);
    assert_eq!(texts(right.path()), ["Whole"]);
}

#[test]
fn a_damaged_or_foreign_line_is_left_out() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    add(left.path(), "desktop", "Good");
    let good = fs::read_to_string(log_of(left.path(), "desktop")).unwrap();
    let month = month_of(left.path(), "desktop");
    let foreign = good.replace("/desktop", "/laptop");
    let lines = format!("broken\n{foreign}{good}{good}");
    let parcel = Parcel { device: "desktop".into(), month, lines };
    let taken = take_in(right.path(), &parcel, Timestamp::now()).unwrap();
    assert_eq!((taken.added, taken.clashes), (1, 0));
    assert_eq!(taken.bytes, bytes_held(right.path()).unwrap());
    assert_eq!(texts(right.path()), ["Good"]);
}

#[test]
fn a_different_change_with_a_known_id_never_replaces_ours() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    add(left.path(), "desktop", "Ours");
    pass(left.path(), right.path());
    let lines = fs::read_to_string(log_of(left.path(), "desktop")).unwrap().replace("Ours", "Theirs");
    let month = month_of(left.path(), "desktop");
    let taken =
        take_in(right.path(), &Parcel { device: "desktop".into(), month, lines }, Timestamp::now()).unwrap();
    assert_eq!((taken.added, taken.clashes), (0, 1));
    assert_eq!(texts(right.path()), ["Ours"]);
}

#[test]
fn a_parcel_cannot_leave_the_folder_of_events() {
    let folder = TempDir::new().unwrap();
    let root = folder.path().join("life");
    for (device, month) in
        [("../../out", "2026-12"), ("", "2026-12"), ("phone", "../../2026-12"), ("phone", "2026/12")]
    {
        let parcel = Parcel { device: device.into(), month: month.into(), lines: "{}\n".into() };
        assert!(take_in(&root, &parcel, Timestamp::now()).is_err(), "{device} {month}");
    }
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn a_line_of_a_newer_life_travels_through_an_older_one_and_is_told() {
    let (newer, older, third) = (TempDir::new().unwrap(), TempDir::new().unwrap(), TempDir::new().unwrap());
    add(newer.path(), "phone", "Call");
    let id = format!("{:.3}/9/phone", Timestamp::now());
    let line = format!("{{\"id\":\"{id}\",\"by\":\"me\",\"do\":\"link\",\"kind\":\"entry\"}}\n");
    let log = log_of(newer.path(), "phone");
    OpenOptions::new().append(true).open(log).unwrap().write_all(line.as_bytes()).unwrap();
    assert_eq!(pass(newer.path(), older.path()), 2);
    assert_eq!(pass(newer.path(), older.path()), 0);
    assert_eq!(pass(older.path(), third.path()), 2);
    let store = Store::open(older.path(), "desktop").unwrap();
    assert_eq!((store.lines_of_a_newer_life(), store.damaged_lines()), (1, 0));
    assert_eq!(held(third.path()).unwrap(), held(newer.path()).unwrap());
}

#[test]
fn a_record_of_a_kind_an_older_life_does_not_know_is_kept_passed_on_and_stays_beside_later_changes() {
    let (newer, older, third) = (TempDir::new().unwrap(), TempDir::new().unwrap(), TempDir::new().unwrap());
    add(newer.path(), "phone", "Call");
    let id = format!("{:.3}/9/phone", Timestamp::now());
    let action = r#""do":"set","kind":"dream","ref":"a","fields":{"text":"Flying","order":"m"}"#;
    let line = format!("{{\"id\":\"{id}\",\"by\":\"me\",{action}}}\n");
    let log = log_of(newer.path(), "phone");
    OpenOptions::new().append(true).open(log).unwrap().write_all(line.as_bytes()).unwrap();
    assert_eq!(pass(newer.path(), older.path()), 2);
    add(older.path(), "desktop", "Write");
    let store = Store::open(older.path(), "desktop").unwrap();
    assert_eq!((store.lines_of_a_newer_life(), store.damaged_lines()), (1, 0));
    assert_eq!(pass(older.path(), newer.path()), 1);
    assert_eq!(pass(older.path(), third.path()), 3);
    assert_eq!(held(third.path()).unwrap(), held(newer.path()).unwrap());
    let kept = fs::read_to_string(log_of(third.path(), "phone")).unwrap();
    assert!(kept.contains(&line), "{kept}");
}

#[test]
fn only_what_was_saved_after_the_last_meeting_waits() {
    let root = TempDir::new().unwrap();
    add(root.path(), "phone", "Known");
    let known = latest_of(root.path(), "phone").unwrap();
    let mut store = Store::open(root.path(), "phone").unwrap();
    let waiting = |store: &Store| -> Vec<(String, bool)> {
        let unsent = store.changes_after(known.as_ref());
        unsent.into_iter().map(|unsent| (unsent.change.text, unsent.is_undo)).collect()
    };
    assert_eq!(waiting(&store), []);
    add(root.path(), "desktop", "Of another device");
    add(root.path(), "phone", "Kept");
    add(root.path(), "phone", "Regretted");
    store.refresh().unwrap();
    store.undo(Author::Me).unwrap();
    assert_eq!(waiting(&store), [("Kept".to_owned(), false)]);
    store.undo(Author::Me).unwrap();
    store.undo(Author::Me).unwrap();
    assert_eq!(waiting(&store), [("Known".to_owned(), true)]);
    assert_eq!(latest_of(root.path(), "nobody").unwrap(), None);
}

#[test]
fn a_redo_of_a_known_undo_waits_as_the_change_itself() {
    let root = TempDir::new().unwrap();
    add(root.path(), "phone", "Call");
    let mut store = Store::open(root.path(), "phone").unwrap();
    store.undo(Author::Me).unwrap();
    let known = latest_of(root.path(), "phone").unwrap();
    store.redo(Author::Me).unwrap();
    let waiting = |store: &Store| -> Vec<(String, bool)> {
        let unsent = store.changes_after(known.as_ref());
        unsent.into_iter().map(|unsent| (unsent.change.text, unsent.is_undo)).collect()
    };
    assert_eq!(waiting(&store), [("Call".to_owned(), false)]);
    store.undo(Author::Me).unwrap();
    assert_eq!(waiting(&store), [("Call".to_owned(), true)]);
}

#[test]
fn an_undo_of_what_another_device_saved_waits_to_be_told_to_it() {
    let root = TempDir::new().unwrap();
    add(root.path(), "phone", "Known");
    let known = latest_of(root.path(), "phone").unwrap();
    let of_a_request = Origin::default().said_in(Some("one"));
    let call = Change::create("entry", fields! { "type": "task", "text": "Call", "state": "open" });
    let mut desktop = Store::open(root.path(), "desktop").unwrap();
    desktop.commit_from(Author::Llm, Some(of_a_request), |_| Ok(vec![call])).unwrap();
    let mut store = Store::open(root.path(), "phone").unwrap();
    store.undo_said("one").unwrap();
    let told = latest_of(root.path(), "phone").unwrap();
    assert!(store.has_a_step_back_after("one", known.as_ref()));
    assert!(!store.has_a_step_back_after("one", told.as_ref()));
    assert!(!store.has_a_step_back_after("another", known.as_ref()));
    for known in [None, known.as_ref()] {
        let waits =
            store.changes_after(known).into_iter().any(|one| one.change.text == "Call" && one.is_undo);
        assert!(waits, "{known:?}");
    }
}

fn two_years_ahead() -> Timestamp {
    Timestamp::now() + SignedDuration::from_hours(2 * 365 * 24)
}

fn write_with_a_wrong_clock(root: &Path, device: &str, texts: &[&str]) {
    let mut store = Store::open(root, device).unwrap().with_clock(two_years_ahead);
    for text in texts {
        let task = fields! { "type": "task", "text": text, "state": "open", "day": *TODAY };
        store.commit(Author::Me, vec![Change::create("entry", task)]).unwrap();
    }
}

#[test]
fn a_line_far_in_the_future_stays_with_its_writer_and_spoils_no_later_time() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    write_with_a_wrong_clock(left.path(), "phone", &["From the future"]);
    let parcels = parcels_for(left.path(), &held(right.path()).unwrap()).unwrap();
    let taken = take_in(right.path(), &parcels[0], Timestamp::now()).unwrap();
    assert_eq!((taken.added, taken.too_far_ahead.get("phone")), (0, Some(&1)));
    add(right.path(), "desktop", "Now");
    let latest = latest_of(right.path(), "desktop").unwrap().unwrap();
    assert!(latest.millis <= Timestamp::now().as_millisecond());
    assert_eq!((texts(right.path()), log_of(left.path(), "phone").is_file()), (vec!["Now".to_owned()], true));
}

#[test]
fn a_writer_brings_its_lines_back_in_time_and_loses_none() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    add(left.path(), "phone", "Before");
    write_with_a_wrong_clock(left.path(), "phone", &["One", "Two", "Regretted"]);
    let mut store = Store::open(left.path(), "phone").unwrap();
    store.undo(Author::Me).unwrap();
    let old = logs_of(left.path(), "phone").max().unwrap();
    let written = fs::read_to_string(&old).unwrap();
    let back = store.put_right_after_a_wrong_clock().unwrap().unwrap();
    assert_eq!(back, BroughtBack { changes: 4, days_ahead: 730 });
    assert_eq!(
        back.told("phone"),
        "The clock of this phone was about 2 years ahead. 4 changes from then now count as made today."
    );
    assert_eq!(store.put_right_after_a_wrong_clock().unwrap(), None);
    assert_eq!(fs::read_to_string(old.with_extension("ahead")).unwrap(), written);
    assert_eq!(texts(left.path()), ["Before", "One", "Two"]);
    let parcels = parcels_for(left.path(), &[]).unwrap();
    let taken = parcels.iter().map(|parcel| take_in(right.path(), parcel, Timestamp::now()).unwrap());
    assert_eq!(taken.map(|taken| taken.added).sum::<usize>(), 5);
    assert_eq!(texts(right.path()), texts(left.path()));
}

#[test]
fn a_clock_that_is_behind_moves_no_line() {
    fn two_years_ago() -> Timestamp {
        Timestamp::now() - SignedDuration::from_hours(2 * 365 * 24)
    }
    let long_ago = |root: &Path, device: &str| Store::open(root, device).unwrap().with_clock(two_years_ago);
    let early = |root: &Path, device: &str| {
        let task = fields! { "type": "task", "text": "Early", "state": "open", "day": *TODAY };
        long_ago(root, device).commit(Author::Me, vec![Change::create("entry", task)]).unwrap();
    };

    let alone = TempDir::new().unwrap();
    add(alone.path(), "phone", "Right");
    assert_eq!(long_ago(alone.path(), "phone").put_right_after_a_wrong_clock().unwrap(), None);

    let with_another = TempDir::new().unwrap();
    early(with_another.path(), "phone");
    add(with_another.path(), "phone", "Right");
    add(with_another.path(), "desktop", "Also right");
    assert_eq!(long_ago(with_another.path(), "phone").put_right_after_a_wrong_clock().unwrap(), None);

    let known_elsewhere = TempDir::new().unwrap();
    early(known_elsewhere.path(), "phone");
    add(known_elsewhere.path(), "phone", "Right");
    let latest = latest_of(known_elsewhere.path(), "phone").unwrap().unwrap();
    confirm(known_elsewhere.path(), "phone", &latest).unwrap();
    assert_eq!(long_ago(known_elsewhere.path(), "phone").put_right_after_a_wrong_clock().unwrap(), None);
    assert_eq!(texts(known_elsewhere.path()), ["Early", "Right"]);
}

#[test]
fn the_watch_shares_the_clock_of_its_computer() {
    let root = TempDir::new().unwrap();
    let watch = device_of_the_watch("desktop");
    add(root.path(), "desktop", "Before");
    write_with_a_wrong_clock(root.path(), &watch, &["Of the watch"]);
    write_with_a_wrong_clock(root.path(), "desktop", &["Of the computer"]);
    let mut store = Store::open(root.path(), "desktop").unwrap();
    assert_eq!(store.put_right_after_a_wrong_clock().unwrap().unwrap().changes, 2);
    assert_eq!(texts(root.path()), ["Before", "Of the computer", "Of the watch"]);
}

#[test]
fn much_data_travels_in_pieces_and_goes_on_where_it_was_cut() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let many = "a long line for the way ".repeat(4_000);
    for number in 0..12 {
        add(left.path(), "desktop", &format!("{number} {many}"));
    }
    let parcels = parcels_for(left.path(), &[]).unwrap();
    assert!(parcels.len() > 3 && parcels.iter().all(|parcel| parcel.lines.len() <= 256 * 1024));
    let taken = take_in(right.path(), &parcels[0], Timestamp::now()).unwrap();
    let rest = parcels_for(left.path(), &held(right.path()).unwrap()).unwrap();
    assert_eq!(rest.iter().map(|parcel| parcel.lines.lines().count()).sum::<usize>(), 12 - taken.added);
    assert_eq!(pass(left.path(), right.path()), 12 - taken.added);
    assert_eq!(held(left.path()).unwrap(), held(right.path()).unwrap());
}

#[test]
fn a_line_cut_by_a_loss_of_power_comes_again_whole() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    add(left.path(), "desktop", "First");
    pass(left.path(), right.path());
    add(left.path(), "desktop", "Second");
    let whole = fs::read(log_of(left.path(), "desktop")).unwrap();
    fs::write(log_of(right.path(), "desktop"), &whole[..whole.len() - 20]).unwrap();
    assert_eq!(pass(left.path(), right.path()), 1);
    assert_eq!(texts(right.path()), ["First", "Second"]);
    assert_eq!(held(left.path()).unwrap(), held(right.path()).unwrap());
}
