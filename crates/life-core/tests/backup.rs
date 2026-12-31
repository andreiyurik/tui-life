use jiff::civil::date;
use jiff::tz::TimeZone;
use jiff::{ToSpan, Zoned};
use life_core::backup::{Copy, Made, Origin, Why, copies_in, make, place_in};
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

    fn month(&self) -> PathBuf {
        let logs = fs::read_dir(self.root().join("events/desktop")).unwrap();
        let mut logs = logs.map(|entry| entry.unwrap().path());
        logs.find(|path| path.extension().is_some_and(|extension| extension == "jsonl")).unwrap()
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
    assert_eq!((poorer.fewer_than.unwrap().about.changes, poorer.removed), (2, 0));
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
    assert_eq!(outlook.of_a_newer_life, 2);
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
    let found = restore::find(&desk.place(), None).unwrap();
    assert_eq!((found.source, found.passed_over.len()), (Source::Checked(old.clone()), 1));
    let refused = restore::find(&desk.place(), Some(Path::new(&torn.name()))).unwrap_err().to_string();
    assert!(refused.contains("not whole") && refused.contains("life backup list"), "{refused}");
    fs::remove_dir_all(old.data()).unwrap();
    assert!(restore::find(&desk.place(), None).unwrap_err().to_string().contains("no copy in"));
    let itself = Source::ByHand(desk.root());
    assert!(restore::outlook(desk.origin(&desk.root()), &itself).is_err());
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

#[test]
fn an_export_has_every_record_with_every_field() {
    let desk = Desk::new();
    let mut store = desk.store();
    life_core::demo::fill(&mut store, Zoned::now().date()).unwrap();
    let long = "First line\n\nLast line, ".to_owned() + &"long ".repeat(3_000) + "end of it";
    let note =
        fields! { "type": "note", "text": "A dream", "state": "open", "day": "2026-01-02", "details": long };
    store.commit(Author::Me, vec![Change::create("entry", note)]).unwrap();
    let folder = desk.folder.path().join("export");
    let written = exported(&desk, &folder).unwrap();
    let files = files_in(&folder);
    let text = files.iter().map(|(_, bytes)| String::from_utf8(bytes.clone()).unwrap()).collect::<String>();
    let mut count = 0;
    for kind in life_core::schema::KINDS {
        for record in store.records(kind.name) {
            count += 1;
            let line = text.lines().find(|line| {
                line.starts_with("- ")
                    && line.contains(&format!("| ref: {}", record.reference))
                    && record.fields.iter().all(|(name, value)| {
                        let is_title = ["day", "text", "title", "name", "category", "path", "week"]
                            .contains(&name.as_str());
                        let is_long = value.as_str().is_some_and(|value| value.contains('\n'));
                        is_title || is_long || line.contains(&format!("; {name}: "))
                    })
            });
            assert!(line.is_some(), "{} {} is not whole in the export", kind.name, record.reference);
        }
    }
    assert_eq!(written.records, count);
    assert!(text.contains("end of it") && text.contains("\n  First line"));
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
    assert!(refused(&foreign).contains("was not made by life export"));
    let link = desk.folder.path().join("link");
    symlink(&foreign, &link).unwrap();
    assert!(refused(&link).contains("is not a folder"));
    assert!(refused(&desk.root().join("export")).contains("inside the data of Life"));
    assert_eq!(fs::read_dir(&foreign).unwrap().count(), 0);
}
