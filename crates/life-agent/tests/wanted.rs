use life_agent::desk::{Desk, Note};
use life_agent::on_this_computer::OnThisComputer;
use life_core::location::{Location, locked};
use life_core::{Author, Change, Origin, Store, fields};
use life_tools::person::Answer;
use life_tools::tools::Tools;
use serde_json::{Value, json};
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

fn tools(folder: &Path, desk: &Desk) -> Tools {
    Tools::at(Location { root: folder.to_owned(), device: "desktop".to_owned() }).with_desk(desk.socket())
}

fn open(folder: &Path) -> Store {
    Store::open(folder, "desktop").unwrap()
}

fn desk() -> (Desk, Receiver<Note>) {
    let (notes, heard) = channel();
    let desk = Desk::open(move |note, reply| {
        if matches!(note, Note::Opens { .. }) {
            reply.send(&Answer::Saved(Vec::new())).unwrap();
        } else if matches!(note, Note::Asks { .. }) {
            reply.send(&Answer::Refused(String::new())).unwrap();
        }
        notes.send(note).unwrap();
    });
    (desk.unwrap(), heard)
}

fn add(line: &str) -> Value {
    json!({ "lines": [line] })
}

#[test]
fn every_save_of_one_request_is_marked_and_goes_back_together() {
    let folder = TempDir::new().unwrap();
    let (desk, notes) = desk();
    let tools = tools(folder.path(), &desk);
    desk.work_for(Some("one"));
    tools.call("add", &add("Call Anna")).unwrap();
    let told = tools.call("add", &add("Buy milk")).unwrap();
    desk.work_for(Some("two"));
    tools.call("add", &add("Water the plants")).unwrap();
    tools.call("add", &add("coffee 4 usd")).unwrap_err();
    let said: Vec<String> = (0..4)
        .map(|_| match notes.recv().unwrap() {
            Note::Saved { said, .. }
            | Note::Asks { said, .. }
            | Note::Opens { said, .. }
            | Note::TookBack { said, .. } => said,
            Note::Looked(what) => panic!("{what}"),
        })
        .collect();
    assert_eq!(said, ["one", "one", "two", "two"]);
    let mut store = open(folder.path());
    assert_eq!(store.undo_said("one").unwrap().changed.len(), 2, "{told}");
    let left: Vec<&Value> = store.records("entry").map(|record| &record.fields["text"]).collect();
    assert_eq!(left, ["Water the plants"]);
}

#[test]
fn an_undo_by_the_assistant_belongs_to_its_request_too() {
    let folder = TempDir::new().unwrap();
    let (desk, _notes) = desk();
    let tools = tools(folder.path(), &desk);
    desk.work_for(Some("one"));
    tools.call("add", &add("Call Anna")).unwrap();
    desk.work_for(Some("two"));
    tools.call("undo", &json!({})).unwrap();
    assert_eq!(open(folder.path()).records("entry").count(), 0);
    open(folder.path()).undo_said("two").unwrap();
    assert_eq!(open(folder.path()).records("entry").count(), 1);
}

#[test]
fn a_stopped_request_saves_asks_and_undoes_nothing_more() {
    let folder = TempDir::new().unwrap();
    let (desk, notes) = desk();
    let tools = tools(folder.path(), &desk);
    desk.work_for(Some("one"));
    tools.call("add", &add("Call Anna")).unwrap();
    notes.recv().unwrap();
    let count = open(folder.path()).event_count();
    desk.work_for(None);
    for (tool, given) in [("add", add("Buy milk")), ("add", add("coffee 4 usd")), ("undo", json!({}))] {
        let problem = tools.call(tool, &given).unwrap_err();
        assert!(problem.contains("The person stopped this request"), "{problem}");
    }
    assert_eq!(open(folder.path()).event_count(), count);
    assert!(notes.try_recv().is_err(), "nobody is asked for a stopped request");
    assert!(tools.call("find", &json!({ "words": "Anna" })).unwrap().contains("Call Anna"));
}

#[test]
fn a_page_is_opened_only_for_a_request_at_work_and_only_when_it_exists() {
    let folder = TempDir::new().unwrap();
    let (desk, notes) = desk();
    let tools = tools(folder.path(), &desk);
    desk.work_for(Some("one"));
    for given in [json!({}), json!({ "page": "kitchen" }), json!({ "page": "tasks", "ref": "nobody" })] {
        tools.call("open_page", &given).unwrap_err();
    }
    assert!(notes.try_recv().is_err());
    let told = tools.call("open_page", &json!({ "page": "Money", "day": "2026-11-01" })).unwrap();
    assert!(told.contains("sees money"), "{told}");
    let Note::Opens { said, view } = notes.recv().unwrap() else { panic!("no page was opened") };
    assert_eq!((said.as_str(), view.page.as_str()), ("one", "money"));
    desk.work_for(None);
    assert!(tools.call("open_page", &json!({ "page": "money" })).is_err());
    assert!(notes.try_recv().is_err());
    let outside = Tools::at(Location { root: folder.path().to_owned(), device: "desktop".to_owned() });
    assert!(outside.call("open_page", &json!({ "page": "money" })).is_err());
}

fn what_is_left_after(stop: fn(&Desk), tool: &'static str, given: Value) -> (Result<String, String>, usize) {
    let folder = TempDir::new().unwrap();
    let (desk, _notes) = desk();
    let first = tools(folder.path(), &desk);
    desk.work_for(Some("one"));
    first.call("add", &add("Call Anna")).unwrap();
    let busy = locked(&folder.path().join("events/desktop/.lock")).unwrap();
    let late = thread::spawn(move || first.call(tool, &given));
    thread::sleep(Duration::from_millis(300));
    assert!(!late.is_finished());
    stop(&desk);
    drop(busy);
    (late.join().unwrap(), open(folder.path()).records("entry").count())
}

#[test]
fn a_save_that_waited_for_the_log_while_its_request_was_stopped_is_dropped() {
    let stops: [fn(&Desk); 2] = [|desk| desk.work_for(None), |desk| desk.work_for(Some("two"))];
    for stop in stops {
        for (tool, given) in [("add", add("Buy milk")), ("undo", json!({}))] {
            let (told, left) = what_is_left_after(stop, tool, given);
            assert!(told.unwrap_err().contains("The person stopped this request"));
            assert_eq!(left, 1, "{tool}");
        }
    }
}

#[test]
fn the_next_request_begins_only_after_every_call_of_the_stopped_one_has_ended() {
    let folder = TempDir::new().unwrap();
    let (desk, _notes) = desk();
    let first = tools(folder.path(), &desk);
    desk.work_for(Some("one"));
    first.call("add", &add("Call Anna")).unwrap();
    let busy = locked(&folder.path().join("events/desktop/.lock")).unwrap();
    let late = thread::spawn(move || first.call("add", &add("Buy milk")));
    thread::sleep(Duration::from_millis(300));
    desk.work_for(None);
    let (tell, told) = channel();
    assert!(!desk.begin_or_tell_once_quiet("two", move || tell.send(()).unwrap()));
    assert!(told.recv_timeout(Duration::from_millis(50)).is_err());
    drop(busy);
    assert!(late.join().unwrap().unwrap_err().contains("The person stopped this request"));
    told.recv_timeout(Duration::from_secs(5)).expect("a call that ended still holds the next request");
    assert!(desk.begin_or_tell_once_quiet("two", || panic!("told though nothing was open")));
    tools(folder.path(), &desk).call("add", &add("Water the plants")).unwrap();
    assert_eq!(open(folder.path()).undo_said("two").unwrap().changed.len(), 1);
    assert_eq!(open(folder.path()).records("entry").count(), 1);
}

#[test]
fn a_save_is_answered_only_after_the_window_has_heard_of_it() {
    let folder = TempDir::new().unwrap();
    let (notes, heard) = channel();
    let desk = Desk::open(move |note, _| {
        thread::sleep(Duration::from_millis(100));
        notes.send(note).unwrap();
    })
    .unwrap();
    desk.work_for(Some("one"));
    tools(folder.path(), &desk).call("add", &add("Call Anna")).unwrap();
    assert!(matches!(heard.try_recv(), Ok(Note::Saved { .. })), "the end of a turn could overtake the save");
}

#[test]
fn a_window_that_closed_saves_nothing_more() {
    let folder = TempDir::new().unwrap();
    let (desk, _notes) = desk();
    desk.work_for(Some("one"));
    let tools = Arc::new(tools(folder.path(), &desk));
    open(folder.path())
        .commit(Author::Me, vec![Change::create("list", fields! { "title": "Home", "state": "active" })])
        .unwrap();
    drop(desk);
    let problem = tools.call("add", &add("Buy milk")).unwrap_err();
    assert!(problem.contains("is gone, and without it nothing is saved"), "{problem}");
    assert_eq!(open(folder.path()).records("entry").count(), 0);
}

fn tasks(call: usize, count: usize) -> Value {
    let lines: Vec<String> = (0..count).map(|number| format!("Call number {call} task {number}")).collect();
    json!({ "lines": lines })
}

#[test]
fn many_small_changes_wait_for_a_yes_however_they_are_split_into_calls() {
    let folder = TempDir::new().unwrap();
    let (desk, _notes) = desk();
    let in_two_sessions = [tools(folder.path(), &desk), tools(folder.path(), &desk)];
    desk.work_for(Some("one"));
    let count = || open(folder.path()).records("entry").count();
    in_two_sessions[0].call("add", &tasks(1, 6)).unwrap();
    in_two_sessions[1].call("add", &tasks(2, 6)).unwrap();
    assert!(in_two_sessions[0].call("add", &tasks(3, 1)).unwrap_err().contains("refused"));
    assert!(in_two_sessions[1].call("add", &tasks(4, 1)).unwrap_err().contains("refused"));
    assert_eq!(count(), 12);
    desk.work_for(Some("two"));
    in_two_sessions[0].call("add", &tasks(5, 12)).unwrap();
    assert_eq!(count(), 24);
}

#[test]
fn what_the_person_agreed_to_or_was_taken_back_leaves_room_for_small_changes() {
    let folder = TempDir::new().unwrap();
    let (desk, _notes) = desk();
    let tools = tools(folder.path(), &desk);
    desk.work_for(Some("one"));
    let create =
        |text: String| Change::create("entry", fields! { "type": "task", "state": "open", "text": text });
    let approved = Origin::of("the assistant in Life").approved().said_in(Some("one"));
    let notes = (0..20).map(|number| create(format!("Note {number}"))).collect();
    open(folder.path()).commit_from(Author::Llm, Some(approved), |_| Ok(notes)).unwrap();
    let by_hand = Origin::default().said_in(Some("one"));
    let notes = (0..20).map(|number| create(format!("Own note {number}"))).collect();
    open(folder.path()).commit_from(Author::Me, Some(by_hand), |_| Ok(notes)).unwrap();
    tools.call("add", &tasks(1, 12)).unwrap();
    tools.call("undo", &json!({})).unwrap();
    tools.call("add", &tasks(2, 12)).unwrap();
    tools.call("add", &tasks(3, 1)).unwrap_err();
}

#[test]
fn calls_at_the_same_moment_share_one_count() {
    let folder = TempDir::new().unwrap();
    let (desk, _notes) = desk();
    let tools = tools(folder.path(), &desk);
    desk.work_for(Some("one"));
    thread::scope(|scope| {
        for call in 0..8 {
            let tools = &tools;
            scope.spawn(move || tools.call("add", &tasks(call, 5)));
        }
    });
    assert_eq!(open(folder.path()).records("entry").count(), 10);
}

#[test]
fn nobody_else_on_the_computer_may_reach_the_desk() {
    const PLACE: &str = "XDG_RUNTIME_DIR";
    const SECOND_RUN: &str = "LIFE_TEST_RUNS_AGAIN";
    if std::env::var_os(SECOND_RUN).is_none() {
        let cleared_at_logout = TempDir::new().unwrap();
        let too_long = cleared_at_logout.path().join("long".repeat(40));
        std::fs::create_dir(&too_long).unwrap();
        for place in [cleared_at_logout.path(), &too_long, Path::new("/nobody/has/this"), Path::new("")] {
            let again = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "nobody_else_on_the_computer_may_reach_the_desk", "--nocapture"])
                .env(SECOND_RUN, "1")
                .env(PLACE, place)
                .env("TMPDIR", "/tmp")
                .output()
                .unwrap();
            let told = String::from_utf8_lossy(&again.stdout) + String::from_utf8_lossy(&again.stderr);
            assert!(again.status.success() && told.contains("1 passed"), "{}: {told}", place.display());
            assert!(std::fs::read_dir(&too_long).unwrap().next().is_none());
        }
        return;
    }
    let (desk, _notes) = desk();
    let socket = desk.socket();
    let folder = socket.parent().unwrap();
    assert_eq!(std::fs::metadata(folder).unwrap().permissions().mode() & 0o777, 0o700);
    let place = std::env::var_os(PLACE).map(std::path::PathBuf::from).unwrap();
    let is_short_and_there = place.is_dir() && place.as_os_str().len() < 80;
    let expected = if is_short_and_there { place } else { "/tmp".into() };
    assert_eq!(folder.parent(), Some(expected.as_path()));
    let folder = folder.to_owned();
    drop(desk);
    assert!(!folder.exists());
}
