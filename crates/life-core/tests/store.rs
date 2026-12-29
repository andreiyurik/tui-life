use jiff::civil::{Date, date};
use life_core::{Author, Change, Store, Today, demo, fields};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);

fn task(text: &str) -> Change {
    Change::create("entry", fields! { "type": "task", "text": text, "state": "open", "day": TODAY })
}

fn open(root: &Path, device: &str) -> Store {
    Store::open(root, device).unwrap()
}

fn texts(store: &Store) -> Vec<String> {
    Today::of(store, TODAY).entries.into_iter().map(|entry| entry.text).collect()
}

fn log_of(root: &Path, device: &str) -> PathBuf {
    let mut logs: Vec<_> = fs::read_dir(root.join("events").join(device))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
        .collect();
    logs.sort();
    logs.pop().unwrap()
}

fn copy_logs(from: &Path, to: &Path, device: &str) {
    let log = log_of(from, device);
    let folder = to.join("events").join(device);
    fs::create_dir_all(&folder).unwrap();
    fs::copy(&log, folder.join(log.file_name().unwrap())).unwrap();
}

#[test]
fn a_change_survives_reopening() {
    let folder = TempDir::new().unwrap();
    open(folder.path(), "desktop").commit(Author::Me, vec![task("Write")]).unwrap();
    assert_eq!(texts(&open(folder.path(), "desktop")), ["Write"]);
}

#[test]
fn opening_an_empty_place_creates_nothing() {
    let folder = TempDir::new().unwrap();
    let root = folder.path().join("life");
    let store = open(&root, "desktop");
    assert_eq!((store.event_count(), root.exists()), (0, false));
}

#[test]
fn two_devices_converge_whatever_order_they_sync_in() {
    let (left, right) = (TempDir::new().unwrap(), TempDir::new().unwrap());
    let mut desktop = open(left.path(), "desktop");
    let reference = desktop.commit(Author::Me, vec![task("Draft")]).unwrap().remove(0);
    copy_logs(left.path(), right.path(), "desktop");

    let mut phone = open(right.path(), "phone");
    phone.commit(Author::Me, vec![Change::set("entry", &reference, fields! { "state": "done" })]).unwrap();
    desktop
        .commit(Author::Me, vec![Change::set("entry", &reference, fields! { "text": "Draft v2" })])
        .unwrap();
    phone.commit(Author::Me, vec![task("From the phone")]).unwrap();

    copy_logs(right.path(), left.path(), "phone");
    copy_logs(left.path(), right.path(), "desktop");
    assert!(desktop.refresh().unwrap() && phone.refresh().unwrap());

    let (on_desktop, on_phone) = (Today::of(&desktop, TODAY), Today::of(&phone, TODAY));
    assert_eq!(on_desktop, on_phone);
    assert_eq!(on_desktop.entries[0].text, "Draft v2");
    assert_eq!(on_desktop.tasks_done_and_total(), (1, 2));
}

#[test]
fn the_newest_change_to_the_same_field_wins() {
    let folder = TempDir::new().unwrap();
    let mut desktop = open(folder.path(), "desktop");
    let reference = desktop.commit(Author::Me, vec![task("First")]).unwrap().remove(0);
    let mut phone = open(folder.path(), "phone");
    phone.commit(Author::Me, vec![Change::set("entry", &reference, fields! { "text": "Second" })]).unwrap();
    desktop.commit(Author::Me, vec![Change::set("entry", &reference, fields! { "text": "Third" })]).unwrap();
    phone.refresh().unwrap();
    assert_eq!((texts(&desktop), texts(&phone)), (vec!["Third".to_owned()], vec!["Third".to_owned()]));
}

#[test]
fn checking_a_habit_on_two_devices_counts_once() {
    let folder = TempDir::new().unwrap();
    let mut desktop = open(folder.path(), "desktop");
    let habit = fields! { "title": "Read", "per_week": 7, "since": TODAY, "state": "active" };
    let habit = desktop.commit(Author::Me, vec![Change::create("habit", habit)]).unwrap().remove(0);
    let check = || Change::create("check", fields! { "habit": habit, "day": TODAY, "done": true });
    desktop.commit(Author::Me, vec![check()]).unwrap();
    open(folder.path(), "phone").commit(Author::Me, vec![check()]).unwrap();
    desktop.refresh().unwrap();
    assert_eq!(desktop.records("check").count(), 1);
    assert_eq!(Today::of(&desktop, TODAY).habits[0].done_this_week, 1);
}

#[test]
fn undo_steps_back_and_redo_steps_forward() {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "desktop");
    let reference = store.commit(Author::Me, vec![task("One")]).unwrap().remove(0);
    store.commit(Author::Me, vec![Change::set("entry", &reference, fields! { "text": "Two" })]).unwrap();
    assert_eq!(store.undo(Author::Me).unwrap().unwrap().text, "Two");
    assert_eq!(texts(&store), ["One"]);
    store.undo(Author::Me).unwrap().unwrap();
    assert!(texts(&store).is_empty());
    assert_eq!(store.undo(Author::Me).unwrap(), None);
    store.redo(Author::Me).unwrap().unwrap();
    assert_eq!(texts(&store), ["One"]);
    store.redo(Author::Me).unwrap().unwrap();
    assert_eq!(texts(&store), ["Two"]);
    assert_eq!(store.redo(Author::Me).unwrap(), None);
    store.undo(Author::Me).unwrap().unwrap();
    assert_eq!(texts(&store), ["One"]);
}

#[test]
fn a_new_change_ends_redo() {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "desktop");
    store.commit(Author::Me, vec![task("One")]).unwrap();
    store.undo(Author::Me).unwrap().unwrap();
    store.commit(Author::Me, vec![task("Other")]).unwrap();
    assert_eq!(store.redo(Author::Me).unwrap(), None);
    assert_eq!(texts(&store), ["Other"]);
}

#[test]
fn undo_reverts_a_whole_batch_and_leaves_other_devices_alone() {
    let folder = TempDir::new().unwrap();
    let mut desktop = open(folder.path(), "desktop");
    desktop.commit(Author::Llm, vec![task("A"), task("B"), task("C")]).unwrap();
    open(folder.path(), "phone").commit(Author::Me, vec![task("From the phone")]).unwrap();
    let reverted = desktop.undo(Author::Me).unwrap().unwrap();
    assert_eq!((reverted.count, texts(&desktop)), (3, vec!["From the phone".to_owned()]));
}

#[test]
fn an_invalid_change_writes_nothing() {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "desktop");
    let broken = Change::create("entry", fields! { "type": "event", "text": "No day", "state": "open" });
    let error = store.commit(Author::Llm, vec![task("Fine"), broken]).unwrap_err().to_string();
    assert!(error.contains("an event needs a \"day\""), "{error}");
    let orphan = fields! { "type": "task", "text": "x", "state": "open", "day": TODAY, "goal": "nope" };
    let error = store.commit(Author::Llm, vec![Change::create("entry", orphan)]).unwrap_err().to_string();
    assert!(error.contains("there is no goal \"nope\""), "{error}");
    assert_eq!(open(folder.path(), "desktop").event_count(), 0);
}

#[test]
fn subtasks_go_one_level_deep() {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "desktop");
    let named = |reference: &str, parent: Option<&str>| {
        let mut fields = fields! { "type": "task", "text": reference, "state": "open" };
        if let Some(parent) = parent {
            fields.extend(fields! { "parent": parent });
        }
        Change::set("entry", reference, fields)
    };
    let first = vec![named("trip", None), named("hotel", Some("trip")), named("work", None)];
    store.commit(Author::Me, first).unwrap();
    for (reference, parent) in [("rooms", "hotel"), ("trip", "work"), ("work", "work")] {
        let error = store.commit(Author::Me, vec![named(reference, Some(parent))]).unwrap_err().to_string();
        assert!(error.contains("cannot go inside another subtask"), "{reference} in {parent}: {error}");
    }
    let error = store.commit(Author::Me, vec![named("lost", Some("nothing"))]).unwrap_err().to_string();
    assert!(error.contains("there is no entry \"nothing\""), "{error}");
    store.commit(Author::Me, vec![named("tickets", Some("trip"))]).unwrap();
}

#[test]
fn a_damaged_line_is_reported_and_the_rest_still_loads() {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "desktop");
    store.commit(Author::Me, vec![task("Before")]).unwrap();
    let mut log = OpenOptions::new().append(true).open(log_of(folder.path(), "desktop")).unwrap();
    log.write_all(b"{\"id\":\"2026-12-27T10:0").unwrap();
    store.commit(Author::Me, vec![task("After")]).unwrap();
    assert_eq!(texts(&store), ["Before", "After"]);
    assert_eq!(store.issues().len(), 1);
    assert!(store.issues()[0].place.ends_with(":2"), "{:?}", store.issues());
}

fn write_line(root: &Path, line: &str) {
    let mut log = OpenOptions::new().append(true).open(log_of(root, "desktop")).unwrap();
    log.write_all(format!("{line}\n").as_bytes()).unwrap();
}

#[test]
fn a_record_of_a_newer_life_is_kept_and_told_as_newer() {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "desktop");
    let work = fields! { "title": "Work", "state": "active" };
    let mut inside = task("Draft");
    if let Change::Set { fields, .. } = &mut inside {
        fields.extend(fields! { "list": "work" });
    }
    store.commit(Author::Me, vec![Change::set("list", "work", work), inside]).unwrap();
    for (count, more) in [
        (0, r#""kind":"list","ref":"work","fields":{"mood":"calm"}"#),
        (1, r#""kind":"dream","ref":"one","fields":{"text":"Sail"}"#),
    ] {
        let id = format!("2026-01-01T00:00:00.000Z/{count}/desktop");
        write_line(folder.path(), &format!(r#"{{"id":"{id}","by":"me","do":"set",{more}}}"#));
    }
    store.refresh().unwrap();
    assert_eq!((store.damaged_lines(), store.lines_of_a_newer_life(), store.issues().len()), (0, 2, 2));
    assert!(store.issues().iter().all(|issue| issue.problem.contains("newer Life")), "{:?}", store.issues());
    assert_eq!(store.record("list", "work").unwrap().fields["mood"], "calm");
    assert_eq!(Today::of(&store, TODAY).entries[0].list.as_deref(), Some("work"));
}

#[test]
fn a_list_with_an_unknown_field_can_still_be_changed() {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "desktop");
    let set = |fields| Change::set("list", "work", fields);
    store.commit(Author::Me, vec![set(fields! { "title": "Work", "state": "active" })]).unwrap();
    let line = r#"{"id":"2026-01-01T00:00:00.000Z/0/desktop","by":"me","do":"set","kind":"list","ref":"work","fields":{"mood":"calm"}}"#;
    write_line(folder.path(), line);
    store.commit(Author::Me, vec![set(fields! { "color": "red" })]).unwrap();
    let kept = &store.record("list", "work").unwrap().fields;
    assert_eq!((&kept["color"], &kept["mood"]), (&"red".into(), &"calm".into()));
    let refused = store.commit(Author::Me, vec![set(fields! { "mood": "loud" })]).unwrap_err().to_string();
    assert!(refused.contains("list has no field \"mood\""), "{refused}");
}

#[test]
fn a_folder_that_disappears_is_told_and_never_made_anew() {
    let folder = TempDir::new().unwrap();
    let (root, moved) = (folder.path().join("life"), folder.path().join("moved"));
    let mut store = open(&root, "desktop");
    store.commit(Author::Me, vec![task("Before")]).unwrap();
    fs::rename(&root, &moved).unwrap();
    assert!(store.refresh().unwrap_err().to_string().contains("is gone, put it back"));
    let refused = store.commit(Author::Me, vec![task("After")]).unwrap_err();
    assert!(refused.not_saved().starts_with("Not saved: the folder is gone, put it back"), "{refused}");
    assert_eq!((texts(&store), root.exists()), (vec!["Before".to_owned()], false));
    fs::rename(&moved, &root).unwrap();
    store.commit(Author::Me, vec![task("After")]).unwrap();
    assert_eq!(texts(&store), ["Before", "After"]);
}

#[test]
fn an_event_in_another_devices_folder_is_refused() {
    let folder = TempDir::new().unwrap();
    open(folder.path(), "desktop").commit(Author::Me, vec![task("Mine")]).unwrap();
    let log = log_of(folder.path(), "desktop");
    fs::create_dir_all(folder.path().join("events/phone")).unwrap();
    fs::copy(&log, folder.path().join("events/phone").join(log.file_name().unwrap())).unwrap();
    let store = open(folder.path(), "desktop");
    assert_eq!((texts(&store).len(), store.issues().len()), (1, 1));
}

#[test]
fn many_writers_on_one_device_lose_nothing() {
    let folder = TempDir::new().unwrap();
    std::thread::scope(|scope| {
        for writer in 0..4 {
            let root = folder.path();
            scope.spawn(move || {
                let mut store = open(root, "desktop");
                for index in 0..10 {
                    store.commit(Author::Me, vec![task(&format!("{writer}-{index}"))]).unwrap();
                }
            });
        }
    });
    let store = open(folder.path(), "desktop");
    assert_eq!((texts(&store).len(), store.issues().len()), (40, 0));
}

#[test]
fn old_open_tasks_wait_as_leftovers_and_moving_one_counts() {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "desktop");
    let old = |kind: &str, text: &str| {
        Change::create("entry", fields! { "type": kind, "text": text, "state": "open", "day": "2026-12-20" })
    };
    let references =
        store.commit(Author::Me, vec![old("task", "Old task"), old("note", "Old note")]).unwrap();
    let today = Today::of(&store, TODAY);
    assert_eq!((today.entries.len(), today.leftovers.len()), (0, 1));
    store.commit(Author::Me, vec![Change::set("entry", &references[0], fields! { "day": TODAY })]).unwrap();
    let today = Today::of(&store, TODAY);
    assert_eq!((today.entries[0].moves, today.leftovers.len()), (1, 0));
}

#[test]
fn the_demo_is_valid_and_fills_every_part_of_today() {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "demo");
    demo::fill(&mut store, TODAY).unwrap();
    let today = Today::of(&store, TODAY);
    assert_eq!(store.issues(), []);
    assert_eq!((today.goals.len(), today.habits.len(), today.leftovers.len()), (3, 4, 2));
    assert_eq!(today.entries[0].text, "Call with Marta");
    assert_eq!(today.goal_title(today.entries[2].goal.as_deref().unwrap()), Some("Launch the product"));
    assert!(!today.reading.is_empty() && !today.spent.is_empty());
    assert!(today.goals.iter().all(|goal| goal.points.len() >= 3));
}
