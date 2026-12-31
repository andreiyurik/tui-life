use jiff::civil::{Date, date};
use life_core::parcel::{Parcel, bytes_held, held, latest_of, parcels_for, take_in};
use life_core::{Author, Change, Store, Today, fields};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 28);

fn add(root: &Path, device: &str, text: &str) {
    let task =
        Change::create("entry", fields! { "type": "task", "text": text, "state": "open", "day": TODAY });
    Store::open(root, device).unwrap().commit(Author::Me, vec![task]).unwrap();
}

fn texts(root: &Path) -> Vec<String> {
    let store = Store::open(root, "reader").unwrap();
    assert_eq!(store.issues(), []);
    let mut texts: Vec<String> =
        Today::of(&store, TODAY).entries.into_iter().map(|entry| entry.text).collect();
    texts.sort();
    texts
}

fn pass(from: &Path, to: &Path) -> usize {
    let parcels = parcels_for(from, &held(to).unwrap()).unwrap();
    parcels.iter().map(|parcel| take_in(to, parcel).unwrap().added).sum()
}

fn log_of(root: &Path, device: &str) -> PathBuf {
    let logs = fs::read_dir(root.join("events").join(device)).unwrap();
    let mut logs = logs.map(|entry| entry.unwrap().path());
    logs.find(|path| path.extension().is_some_and(|extension| extension == "jsonl")).unwrap()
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
    let foreign = good.replace("/desktop", "/laptop");
    let lines = format!("broken\n{foreign}{good}{good}");
    let parcel = Parcel { device: "desktop".into(), month: "2026-12".into(), lines };
    let taken = take_in(right.path(), &parcel).unwrap();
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
    let month = log_of(left.path(), "desktop").file_stem().unwrap().to_str().unwrap().to_owned();
    let taken = take_in(right.path(), &Parcel { device: "desktop".into(), month, lines }).unwrap();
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
        assert!(take_in(&root, &parcel).is_err(), "{device} {month}");
    }
    assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn a_line_of_a_newer_life_travels_through_an_older_one_and_is_told() {
    let (newer, older, third) = (TempDir::new().unwrap(), TempDir::new().unwrap(), TempDir::new().unwrap());
    add(newer.path(), "phone", "Call");
    let line =
        "{\"id\":\"2027-01-01T09:00:00.000Z/0/phone\",\"by\":\"me\",\"do\":\"link\",\"kind\":\"entry\"}\n";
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
