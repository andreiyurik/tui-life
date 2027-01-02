use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::{ToSpan, Zoned};
use life_core::backup::{Copy, Made, Origin, Why, copies_in, make, place_in};
use life_core::event::Value;
use life_core::restore::{self, Source};
use life_core::{Author, Change, Snapshot, Store, export, fields};
use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use tempfile::TempDir;

const MOST_WRITTEN_BESIDE: usize = 3_000;

struct Desk {
    folder: TempDir,
}

fn noon(days_later: i32) -> Zoned {
    let day = date(2025, 1, 1).checked_add(days_later.days()).unwrap();
    day.at(12, 0, 0, 0).to_zoned(TimeZone::UTC).unwrap()
}

fn task(text: &str) -> Change {
    Change::create("entry", fields! { "type": "task", "text": text, "state": "open" })
}

fn files_in(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut all = Vec::new();
    let mut folders = vec![folder.to_owned()];
    while let Some(inside) = folders.pop() {
        for entry in fs::read_dir(&inside).unwrap() {
            let path = entry.unwrap().path();
            match path.is_dir() {
                _ if path.is_symlink() => {}
                true => folders.push(path),
                false if path.file_name().unwrap() == ".lock" => {}
                false => {
                    all.push((path.strip_prefix(folder).unwrap().to_owned(), fs::read(&path).unwrap()));
                }
            }
        }
    }
    all.sort();
    all
}

impl Desk {
    fn new() -> Self {
        Self { folder: TempDir::new().unwrap() }
    }

    fn root(&self) -> PathBuf {
        self.folder.path().join("life")
    }

    fn place(&self) -> PathBuf {
        self.folder.path().join("backups")
    }

    fn store(&self) -> Store {
        Store::open(self.root(), "desktop").unwrap()
    }

    fn add(&self, text: &str) -> String {
        self.store().commit(Author::Me, vec![task(text)]).unwrap().remove(0)
    }

    fn try_copy(&self, now: &Zoned) -> life_core::Result<Made> {
        make(self.origin(&self.root()), &self.place(), Why::Asked, now)
    }

    fn origin<'a>(&self, root: &'a Path) -> Origin<'a> {
        Origin { root, device: "desktop", settings: &[] }
    }

    fn copy(&self, now: &Zoned) -> Made {
        self.try_copy(now).unwrap()
    }

    fn names(&self) -> Vec<String> {
        copies_in(&self.place()).unwrap().0.iter().map(Copy::name).collect()
    }

    fn copy_folder(&self) -> PathBuf {
        copies_in(&self.place()).unwrap().0.remove(0).folder
    }

    fn months(&self) -> Vec<PathBuf> {
        let logs = fs::read_dir(self.root().join("events/desktop")).unwrap();
        let logs = logs.map(|entry| entry.unwrap().path());
        logs.filter(|path| path.extension().is_some_and(|extension| extension == "jsonl")).collect()
    }

    fn month(&self) -> PathBuf {
        self.months().remove(0)
    }

    fn restore(&self, source: &Source) -> restore::Restored {
        restore::perform(self.origin(&self.root()), source, &self.place(), &Zoned::now()).unwrap()
    }

    fn texts(&self) -> Vec<String> {
        let store = self.store();
        let mut texts: Vec<String> =
            store.records("entry").map(|entry| entry.fields["text"].as_str().unwrap().to_owned()).collect();
        texts.sort();
        texts
    }
}

fn source(made: &Made) -> Source {
    Source::Checked(made.copy.clone())
}

fn assert_same_state(one: &Store, other: &Store) {
    for kind in life_core::schema::KINDS {
        let of = |store: &Store| store.records(kind.name).cloned().collect::<Vec<_>>();
        assert_eq!(of(one), of(other), "{}", kind.name);
    }
}

#[test]
fn a_copy_has_every_byte_and_says_what_it_leaves_out() {
    let desk = Desk::new();
    desk.add("Write");
    let root = desk.root();
    fs::write(desk.month().with_extension("ahead"), "kept aside\n").unwrap();
    fs::create_dir_all(root.join("notes")).unwrap();
    fs::write(root.join("notes/a.md"), "attached").unwrap();
    fs::create_dir_all(root.join("state/life/sync")).unwrap();
    fs::write(root.join("state/life/sync/key.json"), "secret").unwrap();
    symlink("/etc", root.join("elsewhere")).unwrap();
    let settings = [root.join("state/life")];
    let origin = Origin { settings: &settings, ..desk.origin(&root) };
    let made = make(origin, &desk.place(), Why::Asked, &noon(0)).unwrap();
    assert!(made.is_sound());
    let left_out = ["elsewhere (a link to another place)", "state/life (settings and keys of this computer)"];
    assert_eq!(made.not_copied, left_out);
    let copied = files_in(&made.copy.data());
    let expected = files_in(&root).into_iter().filter(|(path, _)| !path.starts_with("state"));
    let expected: Vec<_> = expected.collect();
    assert_eq!(copied, expected);
    assert_eq!(Copy::checked(&made.copy.folder).unwrap(), made.copy);
    let mode = fs::metadata(&made.copy.folder).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn a_changed_missing_or_added_file_makes_a_copy_not_whole() {
    let desk = Desk::new();
    desk.add("Write");
    let made = desk.copy(&noon(0));
    let folder = &made.copy.folder;
    let log = made.copy.data().join(desk.month().strip_prefix(desk.root()).unwrap());
    let whole = fs::read(&log).unwrap();
    let problem = || Copy::checked(folder).unwrap_err().problem;
    let mut flipped = whole.clone();
    flipped[10] ^= 1;
    fs::write(&log, flipped).unwrap();
    assert!(problem().contains("is not as Life wrote it"), "{}", problem());
    fs::remove_file(&log).unwrap();
    assert!(problem().contains("is missing"), "{}", problem());
    fs::write(&log, whole).unwrap();
    fs::write(folder.join("mine.txt"), "mine").unwrap();
    assert!(problem().contains("mine.txt was not put there by Life"), "{}", problem());
    fs::remove_file(folder.join("mine.txt")).unwrap();
    assert!(Copy::checked(folder).is_ok());
}

#[test]
fn a_year_of_daily_copies_becomes_days_weeks_and_months() {
    let desk = Desk::new();
    desk.add("Write");
    let mut most = 0;
    for day in 0..430 {
        desk.copy(&noon(day));
        most = most.max(desk.names().len());
    }
    let names = desk.names();
    assert!(most <= 7 + 4 + 12, "{most}");
    let day = |days_later: i32| noon(days_later).strftime("life-%Y-%m-%d-120000").to_string();
    let last_days: Vec<String> = (423..430).rev().map(day).collect();
    assert_eq!(names[..7], last_days);
    let months: std::collections::BTreeSet<&str> = names.iter().map(|name| &name[..12]).collect();
    assert_eq!(months.len(), 12, "{names:?}");
    assert!(names.contains(&"life-2025-06-30-120000".to_owned()), "{names:?}");
}

#[test]
fn copies_of_the_last_two_days_all_stay() {
    let desk = Desk::new();
    desk.add("Write");
    for hour in 0..5 {
        desk.copy(&noon(0).checked_add(hour.hours()).unwrap());
    }
    assert_eq!(desk.names().len(), 5);
    desk.copy(&noon(4));
    assert_eq!(desk.names(), ["life-2025-01-05-120000", "life-2025-01-01-160000"]);
}

#[test]
fn only_whole_copies_made_by_life_of_this_data_are_thinned() {
    let desk = Desk::new();
    desk.add("Write");
    let first = desk.copy(&noon(0)).copy.folder;
    let second = desk.copy(&noon(0).checked_add(1.hour()).unwrap()).copy.folder;
    desk.copy(&noon(0).checked_add(2.hours()).unwrap());
    fs::write(second.join("mine.txt"), "mine").unwrap();
    let look_alike = desk.place().join("life-2025-01-01-110000");
    fs::create_dir_all(look_alike.join("data")).unwrap();
    fs::write(look_alike.join("life-copy.json"), "{}").unwrap();
    let renamed = desk.place().join("life-2025-01-01-100000");
    fs::create_dir_all(renamed.join("data/events")).unwrap();
    fs::copy(first.join("life-copy.json"), renamed.join("life-copy.json")).unwrap();
    let other_root = desk.folder.path().join("other");
    Store::open(&other_root, "desktop").unwrap().commit(Author::Me, vec![task("Other")]).unwrap();
    let origin = desk.origin(&other_root);
    let of_other = make(origin, &desk.place(), Why::Asked, &noon(0)).unwrap().copy.folder;
    let made = desk.copy(&noon(5));
    assert_eq!(made.removed, 1);
    assert!(!first.exists());
    for kept in [second, look_alike, renamed, of_other, made.copy.folder] {
        assert!(kept.exists(), "{}", kept.display());
    }
}

#[test]
fn damaged_or_poorer_data_is_copied_and_pushes_nothing_out() {
    let desk = Desk::new();
    desk.add("Write");
    desk.copy(&noon(0));
    desk.copy(&noon(0).checked_add(1.hour()).unwrap());
    let month = desk.month();
    let whole = fs::read_to_string(&month).unwrap();
    fs::write(&month, format!("{whole}not a change\n")).unwrap();
    let made = desk.copy(&noon(10));
    assert_eq!((made.copy.about.damaged, made.removed, desk.names().len()), (1, 0, 3));
    fs::write(&month, "\n").unwrap();
    fs::create_dir_all(desk.root().join("events/phone")).unwrap();
    assert!(desk.try_copy(&noon(11)).unwrap_err().to_string().contains("there is nothing in"));
    desk.add("Another");
    fs::write(&month, &whole).unwrap();
    desk.add("More");
    desk.copy(&noon(12));
    fs::write(&month, &whole).unwrap();
    let poorer = desk.copy(&noon(13));
    assert_eq!((poorer.lost.unwrap().changes, poorer.removed), (1, 0));
}

fn hours(after: i32) -> Zoned {
    noon(0).checked_add(after.hours()).unwrap()
}

fn add_from_the_phone(desk: &Desk, text: &str) {
    Store::open(desk.root(), "phone").unwrap().commit(Author::Me, vec![task(text)]).unwrap();
}

#[test]
fn copies_that_hold_a_lost_change_outlive_new_work_and_it_is_told_once() {
    let desk = Desk::new();
    desk.add("Here");
    let normal = desk.copy(&hours(-1)).copy;
    add_from_the_phone(&desk, "Only in an old copy");
    let holding = desk.copy(&hours(0)).copy;
    fs::remove_dir_all(desk.root().join("events/phone")).unwrap();
    let lost = desk.copy(&hours(8)).lost.unwrap();
    assert_eq!((lost.changes, lost.still_in), (1, holding.clone()));
    for number in 0..5 {
        desk.add(&format!("New work {number}"));
    }
    let next = desk.copy(&noon(10));
    assert!(next.is_sound() && next.removed == 1, "{next:?}");
    assert!(!normal.folder.exists() && holding.folder.exists());
    for day in 11..440 {
        assert!(desk.copy(&noon(day)).is_sound());
    }
    let text = Store::open(holding.data(), "desktop").unwrap();
    assert!(text.records("entry").any(|entry| entry.fields["text"] == "Only in an old copy"));
}

#[test]
fn changes_moved_to_the_right_time_do_not_count_as_lost() {
    let desk = Desk::new();
    desk.add("Right clock");
    desk.store().with_clock(a_year_ahead).commit(Author::Me, vec![task("Wrong clock")]).unwrap();
    let before = desk.copy(&hours(0)).copy;
    desk.copy(&hours(1));
    desk.store().put_right_after_a_wrong_clock().unwrap().unwrap();
    let after = desk.copy(&noon(10));
    assert_eq!((after.lost.clone(), after.removed), (None, 1), "{after:?}");
    assert!(!before.folder.exists());
}

#[test]
fn a_damaged_line_that_was_set_aside_does_not_count_as_lost() {
    let desk = Desk::new();
    desk.add("Kept");
    let whole = fs::read_to_string(desk.month()).unwrap();
    fs::write(desk.month(), format!("{whole}torn\n")).unwrap();
    assert_eq!(desk.copy(&hours(0)).copy.about.damaged, 1);
    assert_eq!(desk.store().set_damaged_lines_aside().unwrap().len(), 1);
    let made = desk.copy(&hours(1));
    assert_eq!((made.lost.clone(), made.is_sound()), (None, true));
}

#[test]
fn two_computers_with_the_same_folder_name_do_not_touch_each_others_copies() {
    let desk = Desk::new();
    desk.add("Here");
    let root = desk.root();
    let laptop = Origin { device: "laptop", ..desk.origin(&root) };
    let of_the_laptop = [0, 1].map(|hour| make(laptop, &desk.place(), Why::Asked, &hours(hour)).unwrap());
    desk.copy(&hours(2));
    let made = desk.copy(&noon(10));
    assert!(made.is_sound() && made.removed == 0, "{made:?}");
    assert!(of_the_laptop.iter().all(|made| made.copy.folder.exists()));
}

#[test]
fn what_a_power_cut_left_never_looks_like_a_copy_and_is_cleared_later() {
    let desk = Desk::new();
    desk.add("Write");
    let made = desk.copy(&noon(0));
    let half = desk.place().join(".life-2025-01-02-120000.unfinished");
    fs::create_dir_all(half.join("data")).unwrap();
    fs::write(half.join("data/part"), "half").unwrap();
    let seal = fs::read_to_string(made.copy.folder.join("life-copy.json")).unwrap();
    let mut seal: serde_json::Value = serde_json::from_str(&seal).unwrap();
    seal["is_whole"] = false.into();
    seal["name"] = "life-2025-01-02-120000".into();
    fs::write(half.join("life-copy.json"), seal.to_string()).unwrap();
    let foreign = desk.place().join(".notes.unfinished");
    fs::create_dir_all(&foreign).unwrap();
    assert_eq!(desk.names(), ["life-2025-01-01-120000"]);
    let shown = desk.place().join("life-2025-01-02-120000");
    fs::rename(&half, &shown).unwrap();
    assert!(Copy::checked(&shown).unwrap_err().problem.contains("never finished"));
    fs::rename(&shown, &half).unwrap();
    desk.copy(&noon(3));
    assert!(!half.exists() && foreign.exists());
}

#[test]
fn a_copy_that_cannot_be_written_leaves_nothing_behind() {
    let desk = Desk::new();
    desk.add("Write");
    desk.copy(&noon(0));
    let before = files_in(&desk.place());
    fs::set_permissions(desk.month(), fs::Permissions::from_mode(0o000)).unwrap();
    let refused = desk.try_copy(&noon(1)).unwrap_err().to_string();
    assert!(refused.contains("no permission"), "{refused}");
    assert_eq!(files_in(&desk.place()), before);
    let usb = desk.folder.path().join("usb");
    assert!(place_in(&usb).unwrap_err().to_string().contains("Is its disk connected?"));
    for inside in [desk.copy_folder(), desk.copy_folder().join("data")] {
        assert!(place_in(&inside).unwrap_err().to_string().contains("is itself a copy"));
    }
    let inside = make(desk.origin(&desk.root()), &desk.root().join("copies"), Why::Asked, &noon(1));
    assert!(inside.unwrap_err().to_string().contains("is inside the data of Life itself"));
}

#[test]
fn a_copy_made_while_others_write_has_only_whole_changes() {
    let desk = Desk::new();
    desk.add("First");
    let is_over = AtomicBool::new(false);
    std::thread::scope(|scope| {
        for device in ["desktop", "phone"] {
            let (root, is_over) = (desk.root(), &is_over);
            scope.spawn(move || {
                let mut store = Store::open(root, device).unwrap();
                for _ in 0..MOST_WRITTEN_BESIDE {
                    if is_over.load(Ordering::Relaxed) {
                        break;
                    }
                    let batch = (0..50).map(|index| task(&format!("{device} {index}"))).collect();
                    store.commit(Author::Me, batch).unwrap();
                }
            });
        }
        for hour in 0..12 {
            let made = desk.copy(&noon(0).checked_add(hour.hours()).unwrap());
            let copied = Store::open(made.copy.data(), "desktop").unwrap();
            assert_eq!(copied.issues(), []);
            assert_eq!((copied.event_count() - 1) % 50, 0, "a batch is whole or not there");
        }
        is_over.store(true, Ordering::Relaxed);
    });
}

#[test]
fn a_restore_brings_back_exactly_the_state_of_the_copy_and_can_be_taken_back() {
    let desk = Desk::new();
    let (kept, gone) = (desk.add("Kept"), desk.add("Dropped later"));
    let undone = desk.add("Undone before the copy");
    desk.store().undo(Author::Me).unwrap();
    fs::create_dir_all(desk.root().join("notes")).unwrap();
    fs::write(desk.root().join("notes/a.md"), "old").unwrap();
    let made = desk.copy(&noon(0));
    let done = Change::set("entry", &kept, fields! { "state": "done", "text": "Renamed" });
    desk.store().commit(Author::Me, vec![done, task("Added in one step")]).unwrap();
    desk.store().commit(Author::Me, vec![Change::drop("entry", &gone)]).unwrap();
    desk.add("Added and undone");
    desk.store().undo(Author::Me).unwrap();
    desk.add("Added later");
    fs::write(desk.root().join("notes/a.md"), "new").unwrap();
    fs::write(desk.root().join("notes/b.md"), "only here").unwrap();
    let later = files_in(&desk.root());
    let as_it_was_later = desk.store();

    let outlook = restore::outlook(desk.origin(&desk.root()), &source(&made)).unwrap();
    assert_eq!(outlook.differences.come_back, ["\"Dropped later\""]);
    assert_eq!(outlook.differences.go_away.len(), 2);
    assert_eq!(outlook.differences.change_back, ["\"Renamed\""]);
    assert_eq!(outlook.files, ["notes/a.md"]);
    assert_eq!(files_in(&desk.root()), later, "looking changes nothing");

    let restored = desk.restore(&source(&made));
    assert_same_state(&desk.store(), &Store::open(made.copy.data(), "desktop").unwrap());
    assert!(desk.store().record("entry", &undone).is_none());
    assert_eq!(fs::read_to_string(desk.root().join("notes/a.md")).unwrap(), "old");
    assert_eq!(fs::read_to_string(desk.root().join("notes/b.md")).unwrap(), "only here");
    let aside = restored.aside.unwrap().copy;
    assert_eq!(files_in(&aside.data()), later);
    let again = restore::outlook(desk.origin(&desk.root()), &source(&made)).unwrap();
    assert!(again.is_nothing_to_do(), "{again:?}");

    desk.restore(&Source::Checked(aside));
    assert_same_state(&desk.store(), &as_it_was_later);
    assert_eq!(fs::read_to_string(desk.root().join("notes/a.md")).unwrap(), "new");
}

#[test]
fn a_folder_that_is_gone_comes_back_and_a_disk_that_is_away_is_not_filled() {
    let desk = Desk::new();
    desk.add("Write");
    fs::write(desk.month().with_extension("damaged"), "torn\n").unwrap();
    let made = desk.copy(&noon(0));
    let before = desk.store();
    fs::rename(desk.root(), desk.folder.path().join("lost")).unwrap();
    let restored = desk.restore(&source(&made));
    assert!(restored.aside.is_none());
    assert_same_state(&desk.store(), &before);
    assert_eq!(fs::read(desk.month().with_extension("damaged")).unwrap(), b"torn\n");
    let away = desk.folder.path().join("disk/life");
    let refused = restore::outlook(desk.origin(&away), &source(&made)).unwrap_err().to_string();
    assert!(refused.contains("its disk is away"), "{refused}");
    symlink(&away, desk.folder.path().join("link")).unwrap();
    assert!(restore::outlook(desk.origin(&desk.folder.path().join("link")), &source(&made)).is_err());
}

#[test]
fn a_line_that_is_damaged_now_comes_back_from_the_copy() {
    let desk = Desk::new();
    desk.add("First");
    desk.add("Second");
    let made = desk.copy(&noon(0));
    let whole = fs::read_to_string(desk.month()).unwrap();
    fs::write(desk.month(), whole.replacen("{\"id\"", "{\"i", 1)).unwrap();
    assert_eq!(desk.texts(), ["Second"]);
    desk.restore(&source(&made));
    assert_eq!(desk.texts(), ["First", "Second"]);
}

#[test]
fn what_a_newer_life_wrote_survives_a_copy_and_a_restore() {
    let desk = Desk::new();
    desk.add("Write");
    let newer = r#"{"id":"2026-12-27T10:00:00.000Z/0/desktop","by":"me","do":"join","kind":"entry"}"#;
    let unknown = r#"{"id":"2026-12-27T10:00:00.000Z/1/desktop","by":"me","do":"set","kind":"dream","ref":"a","fields":{"text":"x"}}"#;
    let month = desk.root().join("events/desktop/2026-12.jsonl");
    let before = fs::read_to_string(&month).unwrap_or_default();
    fs::write(&month, format!("{before}{newer}\n{unknown}\n")).unwrap();
    let made = desk.copy(&noon(0));
    assert!(made.is_sound());
    fs::remove_dir_all(desk.root()).unwrap();
    desk.restore(&source(&made));
    let text = fs::read_to_string(&month).unwrap();
    assert!(text.contains(newer) && text.contains(unknown), "{text}");
    let outlook = restore::outlook(desk.origin(&desk.root()), &source(&made)).unwrap();
    assert!(outlook.is_nothing_to_do(), "{outlook:?}");
}

fn line(second: u32, rest: &str) -> String {
    format!(r#"{{"id":"2026-12-27T10:00:{second:02}.000Z/0/desktop","by":"me",{rest}}}"#) + "\n"
}

#[test]
fn a_restore_does_with_changes_of_a_newer_life_what_it_said_before() {
    let desk = Desk::new();
    desk.add("Write");
    let made = desk.copy(&noon(0));
    let month = desk.root().join("events/desktop/2026-12.jsonl");
    let whole = r#""do":"set","kind":"entry","ref":"n","fields":{"type":"task","text":"New","state":"open","mood":"x"}"#;
    let batch = r#""batch":"2026-12-27T10:00:04.000Z/0/desktop""#;
    let known =
        r#""do":"set","kind":"entry","ref":"b","fields":{"type":"task","text":"Both","state":"open"}"#;
    let added = [
        line(1, r#""do":"set","kind":"dream","ref":"a","fields":{"text":"Flying"}"#),
        line(2, r#""do":"join","kind":"entry""#),
        line(3, whole),
        line(4, &format!("{batch},{known}")),
        line(5, &format!(r#"{batch},"do":"join","kind":"entry""#)),
    ];
    let before = fs::read_to_string(&month).unwrap_or_default();
    fs::write(&month, before + &added.concat()).unwrap();
    let outlook = restore::outlook(desk.origin(&desk.root()), &source(&made)).unwrap();
    assert_eq!((outlook.of_a_newer_life_and_stays, outlook.of_a_newer_life_and_goes), (2, 2));
    let mut go_away = outlook.differences.go_away;
    go_away.sort();
    assert_eq!(go_away, ["\"Both\"", "\"New\""]);
    desk.restore(&source(&made));
    let text: String = desk.months().iter().map(|month| fs::read_to_string(month).unwrap()).collect();
    let is_undone = |second: u32| text.contains(&format!(r#""target":"2026-12-27T10:00:{second:02}.000Z"#));
    assert_eq!([1, 2, 3, 4].map(is_undone), [false, false, true, true]);
    assert_eq!(desk.texts(), ["Write"]);
    let again = restore::outlook(desk.origin(&desk.root()), &source(&made)).unwrap();
    assert!(again.is_nothing_to_do() && again.of_a_newer_life_and_stays == 2, "{again:?}");
}

#[test]
fn what_is_foreseen_is_what_a_restore_does() {
    let desk = Desk::new();
    let mut store = desk.store();
    life_core::demo::fill(&mut store, Zoned::now().date()).unwrap();
    let made = desk.copy(&noon(0));
    let entries: Vec<String> = store.records("entry").map(|entry| entry.reference.clone()).collect();
    for (number, entry) in entries.iter().take(12).enumerate() {
        let change = match number % 2 {
            0 => Change::drop("entry", entry),
            _ => Change::set("entry", entry, fields! { "details": "Changed" }),
        };
        store.commit(Author::Me, vec![change]).unwrap();
    }
    desk.add("Added");
    let foreseen = restore::outlook(desk.origin(&desk.root()), &source(&made)).unwrap().differences;
    let counts = [foreseen.come_back.len(), foreseen.change_back.len(), foreseen.go_away.len()];
    assert_eq!(counts, [6, 6, 1]);
    desk.restore(&source(&made));
    assert_same_state(&desk.store(), &Store::open(made.copy.data(), "desktop").unwrap());
}

#[test]
fn a_restore_that_stops_in_a_new_folder_tells_what_was_written() {
    let desk = Desk::new();
    desk.add("Write");
    let by_hand = desk.folder.path().join("by-hand");
    fs::rename(desk.root(), &by_hand).unwrap();
    fs::write(by_hand.join("closed.md"), "x").unwrap();
    fs::set_permissions(by_hand.join("closed.md"), fs::Permissions::from_mode(0o000)).unwrap();
    let root = desk.root();
    let by_hand = Source::ByHand(by_hand);
    let stopped = restore::perform(desk.origin(&root), &by_hand, &desk.place(), &Zoned::now()).unwrap_err();
    let written = stopped.written.unwrap();
    assert!(stopped.aside.is_none());
    assert_eq!((written.changes_added, written.files_put_back.len(), written.has_gone_back), (1, 0, false));
    let away = desk.folder.path().join("away/life");
    let stopped = restore::perform(desk.origin(&away), &by_hand, &desk.place(), &Zoned::now()).unwrap_err();
    assert!(stopped.written.is_none());
}

#[test]
fn files_come_back_with_the_rights_they_had() {
    let desk = Desk::new();
    desk.add("Write");
    let rights = |name: &str| fs::metadata(desk.root().join(name)).unwrap().permissions().mode() & 0o777;
    for (name, mode) in [("changed.sh", 0o755), ("gone.sh", 0o750), ("private.md", 0o600)] {
        fs::write(desk.root().join(name), "old").unwrap();
        fs::set_permissions(desk.root().join(name), fs::Permissions::from_mode(mode)).unwrap();
    }
    let made = desk.copy(&noon(0));
    fs::write(desk.root().join("changed.sh"), "new").unwrap();
    fs::remove_file(desk.root().join("gone.sh")).unwrap();
    fs::remove_file(desk.root().join("private.md")).unwrap();
    desk.restore(&source(&made));
    assert_eq!(fs::read_to_string(desk.root().join("changed.sh")).unwrap(), "old");
    assert_eq!([rights("changed.sh"), rights("gone.sh"), rights("private.md")], [0o755, 0o750, 0o600]);
}

#[test]
fn a_preview_names_things_by_the_words_of_the_person() {
    let desk = Desk::new();
    desk.add("Write");
    let habit = Change::create(
        "habit",
        fields! { "title": "Read", "per_week": 7, "since": "2026-12-01", "state": "active" },
    );
    let habit = desk.store().commit(Author::Me, vec![habit]).unwrap().remove(0);
    let made = desk.copy(&noon(0));
    let day = "2026-12-30";
    let check = Change::create("check", fields! { "habit": habit, "day": day, "done": true });
    let focus = Change::create("focus", fields! { "habit": habit, "day": day, "minutes": 25 });
    let weight = Change::create("measure", fields! { "name": "weight", "day": day, "value": 70 });
    desk.store().commit(Author::Me, vec![check, focus, weight]).unwrap();
    let outlook = restore::outlook(desk.origin(&desk.root()), &source(&made)).unwrap();
    let expected = [
        "\"Read\" (habit done, 2026-12-30)",
        "\"weight\" (measure, 2026-12-30)",
        "\"Read\" (time in Monk mode, 2026-12-30)",
    ];
    assert_eq!(outlook.differences.go_away, expected);
}

#[test]
fn a_restore_cut_by_a_power_failure_is_finished_by_doing_it_again() {
    let desk = Desk::new();
    desk.add("Kept");
    let made = desk.copy(&noon(0));
    for number in 0..6 {
        desk.add(&format!("Later {number}"));
    }
    desk.restore(&source(&made));
    let whole = fs::read_to_string(desk.month()).unwrap();
    let lines: Vec<&str> = whole.split_inclusive('\n').collect();
    let torn = lines[..lines.len() - 3].concat() + &lines[lines.len() - 3][..20];
    fs::write(desk.month(), torn).unwrap();
    assert_eq!(desk.texts().len(), 4);
    desk.restore(&source(&made));
    assert_eq!(desk.texts(), ["Kept"]);
}

fn a_year_ahead() -> jiff::Timestamp {
    jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * 365)
}

#[test]
fn a_copy_from_the_time_of_a_wrong_clock_gives_every_change_back_once() {
    let desk = Desk::new();
    desk.add("Right clock");
    desk.store().with_clock(a_year_ahead).commit(Author::Me, vec![task("Wrong clock")]).unwrap();
    let made = desk.copy(&noon(0));
    assert_eq!(desk.store().put_right_after_a_wrong_clock().unwrap().unwrap().changes, 1);
    desk.add("Later");
    desk.restore(&source(&made));
    desk.store().put_right_after_a_wrong_clock().unwrap();
    assert_eq!(desk.texts(), ["Right clock", "Wrong clock"]);
    assert_eq!(desk.store().issues(), []);
    desk.add("Goes on");
    assert_eq!(desk.texts().len(), 3);
}

#[test]
fn the_newest_whole_copy_is_chosen_and_a_damaged_one_is_refused_by_name() {
    let desk = Desk::new();
    desk.add("Write");
    let old = desk.copy(&noon(0)).copy;
    let torn = desk.copy(&noon(1)).copy;
    fs::remove_dir_all(torn.data()).unwrap();
    let root = desk.root();
    let find = |named: Option<&Path>| restore::find(&desk.place(), named, desk.origin(&root));
    let found = find(None).unwrap();
    assert_eq!((found.source, found.passed_over.len()), (Source::Checked(old.clone()), 1));
    let refused = find(Some(Path::new(&torn.name()))).unwrap_err().to_string();
    assert!(refused.contains("not whole") && refused.contains("life backup list"), "{refused}");
    fs::remove_dir_all(old.data()).unwrap();
    assert!(find(None).unwrap_err().to_string().contains("no copy in"));
    let itself = Source::ByHand(desk.root());
    assert!(restore::outlook(desk.origin(&desk.root()), &itself).is_err());
}

#[test]
fn a_copy_of_other_data_is_taken_only_when_it_is_named() {
    let desk = Desk::new();
    desk.add("Mine");
    let other = desk.folder.path().join("other");
    Store::open(&other, "desktop").unwrap().commit(Author::Me, vec![task("Sample")]).unwrap();
    let root = desk.root();
    let find = |named: Option<&Path>, device| {
        restore::find(&desk.place(), named, Origin { root: &root, device, settings: &[] })
    };
    let sample = make(desk.origin(&other), &desk.place(), Why::Asked, &noon(5)).unwrap().copy;
    let refused = find(None, "desktop").unwrap_err().to_string();
    assert!(refused.contains("only of other data"), "{refused}");
    assert!(refused.ends_with(&format!("life restore {}", sample.name())), "{refused}");
    let own = desk.copy(&noon(0)).copy;
    assert_eq!(find(None, "desktop").unwrap().source, Source::Checked(own.clone()));
    assert!(find(None, "laptop").is_err());
    let named = find(Some(Path::new(&sample.name())), "desktop").unwrap().source;
    assert!(named.is_of_other_data_than(desk.origin(&root)));
    fs::rename(&root, desk.folder.path().join("lost")).unwrap();
    assert_eq!(find(None, "desktop").unwrap().source, Source::Checked(own));
}

#[test]
fn a_change_saved_after_the_present_was_put_aside_is_not_lost() {
    let desk = Desk::new();
    desk.add("Write");
    let made = desk.copy(&noon(0));
    let is_over = AtomicBool::new(false);
    let written = std::thread::scope(|scope| {
        let (root, is_over) = (desk.root(), &is_over);
        let open_life = scope.spawn(move || {
            let mut store = Store::open(root, "desktop").unwrap();
            let mut written = 0;
            while written == 0 || (written < MOST_WRITTEN_BESIDE && !is_over.load(Ordering::Relaxed)) {
                store.commit(Author::Me, vec![task("From an open window")]).unwrap();
                written += 1;
            }
            written
        });
        let restored = desk.restore(&source(&made));
        is_over.store(true, Ordering::Relaxed);
        (open_life.join().unwrap(), restored.aside.unwrap().copy)
    });
    let (written, aside) = written;
    let in_aside = Store::open(aside.data(), "desktop").unwrap().records("entry").count() - 1;
    let here = desk.texts().iter().filter(|text| *text == "From an open window").count();
    assert_eq!(in_aside + here, written);
    assert_eq!(desk.store().issues(), []);
}

fn exported(desk: &Desk, folder: &Path) -> life_core::Result<export::Exported> {
    let (store, now) = (desk.store(), Zoned::now());
    export::write(&store, &Snapshot::of(&store, now.date(), now.date()), folder, &now)
}

fn is_told(line: &str, below: &str, name: &str, value: &Value) -> bool {
    match value {
        _ if name == "url" => !line.contains(value.as_str().unwrap()),
        Value::String(text) if text.contains('\n') => {
            let lines: String = text.split('\n').map(|line| format!("    {line}\n")).collect();
            below.contains(&format!("  {name}:\n{lines}"))
        }
        Value::String(text) => {
            let at_the_end_or_named = [format!("; {name}: {text};"), format!("; {name}: {text} (")];
            let (head, _) = line.split_once(" | ref: ").unwrap();
            line.ends_with(&format!("; {name}: {text}"))
                || at_the_end_or_named.iter().any(|told| line.contains(told))
                || head.strip_prefix("- ").unwrap().split(' ').next() == Some(text)
                || head.ends_with(text)
        }
        Value::Array(all) if all.iter().all(Value::is_string) => {
            let all: Vec<&str> = all.iter().filter_map(Value::as_str).collect();
            format!("{line};").contains(&format!("; {name}: {};", all.join(", ")))
        }
        Value::Null => true,
        other => format!("{line};").contains(&format!("; {name}: {other};")),
    }
}

#[test]
fn an_export_has_every_record_with_the_value_of_every_field() {
    let desk = Desk::new();
    let mut store = desk.store();
    life_core::demo::fill(&mut store, Zoned::now().date()).unwrap();
    let long =
        "list:\n- a\n    - nested\n\n        code(1,  2)\n".to_owned() + &"long ".repeat(3_000) + "end";
    let note = fields! { "type": "note", "text": "Two  spaces", "state": "open", "day": "2026-01-02", "details": long };
    store.commit(Author::Me, vec![Change::create("entry", note)]).unwrap();
    let folder = desk.folder.path().join("export");
    let written = exported(&desk, &folder).unwrap();
    let files = files_in(&folder);
    let text = files.iter().map(|(_, bytes)| String::from_utf8(bytes.clone()).unwrap()).collect::<String>();
    let mut count = 0;
    for kind in life_core::schema::KINDS {
        let title = format!("## Every record: {}, ", kind.name.replace('_', " "));
        for record in store.records(kind.name) {
            count += 1;
            let told = text.split(&title).skip(1).any(|part| {
                let part = part.split("\n#").next().unwrap();
                part.split("\n- ").skip(1).any(|told| {
                    let (line, below) = told.split_once('\n').unwrap_or((told, ""));
                    let line = format!("- {line}");
                    let mark = format!(" | ref: {}", record.reference);
                    let is_it = line.ends_with(&mark) || line.contains(&(mark + "; "));
                    let below = format!("{below}\n");
                    is_it && record.fields.iter().all(|(name, value)| is_told(&line, &below, name, value))
                })
            });
            assert!(told, "{} {} is not whole in the export", kind.name, record.reference);
        }
    }
    assert_eq!(written.records, count);
    let first = fs::read_to_string(folder.join("README.md")).unwrap();
    assert!(first.contains("does not come back into Life"));
    for link in store.records("link") {
        assert!(!text.contains(link.fields["url"].as_str().unwrap()));
    }
}

#[test]
fn an_export_writes_only_over_its_own_untouched_files() {
    let desk = Desk::new();
    desk.add("Write");
    let folder = desk.folder.path().join("export");
    exported(&desk, &folder).unwrap();
    desk.add("Later");
    exported(&desk, &folder).unwrap();
    let tasks = folder.join("tasks.md");
    assert!(fs::read_to_string(&tasks).unwrap().contains("Later"));
    let refused = |folder: &Path| exported(&desk, folder).unwrap_err().to_string();
    fs::write(&tasks, "my own words").unwrap();
    assert!(refused(&folder).contains("was changed after Life made it"));
    assert_eq!(fs::read_to_string(&tasks).unwrap(), "my own words");
    let foreign = desk.folder.path().join("documents");
    fs::create_dir_all(&foreign).unwrap();
    fs::write(foreign.join("mine.txt"), "mine").unwrap();
    assert!(refused(&foreign).contains("was not made by life export"));
    let empty = desk.folder.path().join("empty");
    fs::create_dir(&empty).unwrap();
    exported(&desk, &empty).unwrap();
    assert!(empty.join("README.md").exists());
    let link = desk.folder.path().join("link");
    symlink(&foreign, &link).unwrap();
    assert!(refused(&link).contains("is not a folder"));
    assert!(refused(&desk.root().join("export")).contains("inside the data of Life"));
    assert_eq!(fs::read_dir(&foreign).unwrap().count(), 1);
}
