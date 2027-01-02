use jiff::ToSpan;
use life_core::remind::moment_text;
use life_core::{Author, Change, Store, fields};
use serde_json::{Value, json};
use std::fs::Permissions;
use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

fn life(folder: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_life"))
        .args(arguments)
        .env("LIFE_DIR", folder)
        .env("LIFE_DEVICE", "desktop")
        .env("XDG_STATE_HOME", folder.join("state"))
        .env("XDG_DATA_HOME", folder.join("share"))
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn one_sentence_per_line_becomes_records_and_one_undo_reverts_them() {
    let folder = TempDir::new().unwrap();
    let added = life(folder.path(), &["add", "Call mom", "weight 82.4", "coffee 4 usd", "book Dune"]);
    assert!(added.status.success(), "{added:?}");
    assert!(text(&added).contains("added measurement: Weight 82.4 kg"), "{}", text(&added));
    let today = text(&life(folder.path(), &["today"]));
    assert!(today.contains("- [ ] Call mom") && today.contains("- 4 USD"), "{today}");
    assert!(life(folder.path(), &["undo"]).status.success());
    assert!(text(&life(folder.path(), &["list", "item"])).is_empty());
    assert!(!text(&life(folder.path(), &["today"])).contains("Call mom"));
}

#[test]
fn a_task_added_after_its_list_in_one_command_keeps_the_other_sections() {
    let folder = TempDir::new().unwrap();
    let added = life(folder.path(), &["add", "list Work: To do, Waiting", "Write ~work/waiting"]);
    assert!(added.status.success(), "{added:?}");
    let list: serde_json::Value =
        serde_json::from_slice(&life(folder.path(), &["list", "list"]).stdout).unwrap();
    assert_eq!(list["sections"], serde_json::json!(["To do", "Waiting"]));
    let task: serde_json::Value =
        serde_json::from_slice(&life(folder.path(), &["list", "entry"]).stdout).unwrap();
    assert_eq!((&task["list"], &task["section"]), (&"work".into(), &"Waiting".into()));
}

#[test]
fn a_mistake_is_explained_and_changes_nothing() {
    let folder = TempDir::new().unwrap();
    let wrong = life(folder.path(), &["set", "habit", "new", "since=2026-12-01", "per_week=9"]);
    let problem = String::from_utf8_lossy(&wrong.stderr).into_owned();
    assert!(!wrong.status.success());
    assert!(problem.contains("a number from 1 to 7") && problem.contains("needs \"title\""), "{problem}");
    assert!(text(&life(folder.path(), &["check"])).starts_with("0 events, 0 problems"));
}

#[test]
fn asking_for_help_or_a_wrong_flag_saves_nothing() {
    let folder = TempDir::new().unwrap();
    for line in [&["add", "--help"][..], &["add", "-h"], &["add", "Call", "--help"], &["undo", "-h"]] {
        let help = life(folder.path(), line);
        assert!(help.status.success() && text(&help).contains("life add"), "{line:?} {help:?}");
    }
    for line in
        [&["add", "--halp"][..], &["add", "Call", "--dry-run"], &["set", "goal", "new", "title=x", "--no"]]
    {
        let refused = life(folder.path(), line);
        assert_eq!(refused.status.code(), Some(2), "{line:?}");
        assert!(String::from_utf8_lossy(&refused.stderr).contains("nothing was done"));
    }
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn today_as_json_has_references_an_assistant_can_use() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "Write"]);
    let today: serde_json::Value =
        serde_json::from_slice(&life(folder.path(), &["today", "--json"]).stdout).unwrap();
    let reference = today["entries"][0]["ref"].as_str().unwrap();
    assert!(life(folder.path(), &["set", "entry", reference, "state=done"]).status.success());
    assert!(text(&life(folder.path(), &["today"])).contains("[x] Write"));
}

#[test]
fn damaged_data_makes_check_fail() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "Write"]);
    let device = folder.path().join("events/desktop");
    std::fs::write(device.join("2020-01.jsonl"), "not json\n").unwrap();
    let check = life(folder.path(), &["check"]);
    assert!(!check.status.success() && text(&check).contains("2020-01.jsonl:1"), "{}", text(&check));
}

fn month_of(folder: &Path) -> PathBuf {
    let logs = std::fs::read_dir(folder.join("events/desktop")).unwrap();
    let mut logs = logs.map(|entry| entry.unwrap().path());
    logs.find(|path| path.extension().is_some_and(|extension| extension == "jsonl")).unwrap()
}

#[test]
fn damaged_lines_are_set_aside_and_nothing_else_changes() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "Write"]);
    let log = |name: &str| folder.path().join("events/desktop").join(name);
    let month = month_of(folder.path());
    let fine = std::fs::read(&month).unwrap();
    let cut = b"{\"id\":\"2026-12-27T10:0\xff";
    std::fs::write(&month, [&fine[..], cut].concat()).unwrap();
    std::fs::write(log("2020-01.jsonl"), "not json\n\nnot this\n").unwrap();
    let check = life(folder.path(), &["check"]);
    assert!(!check.status.success() && text(&check).contains("life check --repair"), "{}", text(&check));
    let repaired = life(folder.path(), &["check", "--repair"]);
    let said = text(&repaired);
    assert!(repaired.status.success() && said.contains("1 events, 0 problems"), "{said}");
    assert!(said.contains("moved 2 damaged lines to events/desktop/2020-01.damaged"), "{said}");
    assert_eq!(std::fs::read(&month).unwrap(), fine);
    assert_eq!(std::fs::read(month.with_extension("damaged")).unwrap(), cut);
    assert_eq!(std::fs::read_to_string(log("2020-01.damaged")).unwrap(), "not json\nnot this\n");
    assert!(text(&life(folder.path(), &["check", "--repair"])).starts_with("no damaged lines"));
}

#[test]
fn check_and_repair_agree_about_what_is_damaged() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "Write"]);
    let month = month_of(folder.path());
    let fine = std::fs::read_to_string(&month).unwrap();
    let odd_space = format!("{}\u{a0}\n", fine.trim_end());
    std::fs::write(&month, format!("{}\r\n{odd_space}", fine.trim_end())).unwrap();
    assert!(text(&life(folder.path(), &["check"])).contains("1 events, 1 problem"));
    let repaired = life(folder.path(), &["check", "--repair"]);
    assert!(repaired.status.success(), "{}", text(&repaired));
    assert!(text(&repaired).contains("moved 1 damaged line"), "{}", text(&repaired));
    assert_eq!(std::fs::read_to_string(month.with_extension("damaged")).unwrap(), odd_space);
}

#[test]
fn what_a_newer_life_wrote_stays_where_it_is() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "Write"]);
    let month = month_of(folder.path());
    let newer = [
        r#"{"id":"2026-12-27T10:00:00.000Z/0/desktop","by":"me","do":"join","kind":"entry","refs":["a","b"]}"#,
        r#"{"id":"2026-12-27T10:00:00.000Z/1/desktop","by":"phone","do":"drop","kind":"entry","ref":"a"}"#,
    ];
    let damaged = r#"{"id":"2026-12-27T10:00:00.000Z/2/desktop","by":"me","do":"set","kind":"entry"}"#;
    let before = std::fs::read_to_string(&month).unwrap();
    let kept = format!("{before}{}\n{}\n", newer[0], newer[1]);
    std::fs::write(&month, format!("{kept}{damaged}\n")).unwrap();
    let said = text(&life(folder.path(), &["check", "--repair"]));
    assert!(said.contains("moved 1 damaged line ") && said.contains("1 events, 2 problems"), "{said}");
    assert!(said.contains("\"join\" was written by a newer Life") && said.contains("Update Life"), "{said}");
    assert!(!said.contains("To stop the warning"), "{said}");
    assert_eq!(std::fs::read_to_string(&month).unwrap(), kept);
    assert_eq!(std::fs::read_to_string(month.with_extension("damaged")).unwrap(), format!("{damaged}\n"));
}

#[test]
fn a_folder_that_is_not_there_is_not_an_empty_life() {
    let folder = TempDir::new().unwrap();
    let check = life(&folder.path().join("lost"), &["check"]);
    let said = String::from_utf8_lossy(&check.stderr).into_owned();
    assert!(!check.status.success() && said.contains("there is no Life folder at"), "{said}");
}

fn life_with_little_room(folder: &Path, blocks: u32) -> Command {
    let mut command = Command::new("sh");
    let line = format!("trap '' XFSZ; ulimit -f {blocks}; exec \"$0\" apply");
    command
        .args(["-c", &line, env!("CARGO_BIN_EXE_life")])
        .env("LIFE_DIR", folder)
        .env("LIFE_DEVICE", "desktop")
        .env("XDG_STATE_HOME", folder.join("state"))
        .env("XDG_DATA_HOME", folder.join("share"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

fn many_tasks(name: &str, count: usize) -> String {
    let line = |index: usize| {
        let fields = json!({ "type": "task", "text": format!("{name} {index}"), "state": "open" });
        format!("{}\n", json!({ "do": "set", "kind": "entry", "fields": fields }))
    };
    (0..count).map(line).collect()
}

#[test]
fn a_save_that_stops_half_way_leaves_every_byte_as_it_was() {
    let folder = TempDir::new().unwrap();
    assert!(life(folder.path(), &["add", "Before"]).status.success());
    let month = month_of(folder.path());
    let before = std::fs::read(&month).unwrap();
    let mut child = life_with_little_room(folder.path(), 1).spawn().unwrap();
    child.stdin.take().unwrap().write_all(many_tasks("lost", 40).as_bytes()).unwrap();
    let output = child.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(!output.status.success() && said.contains("the file cannot grow"), "{said}");
    assert_eq!(std::fs::read(&month).unwrap(), before);
}

#[test]
fn a_save_without_room_leaves_the_file_as_it_was_while_others_write() {
    let folder = TempDir::new().unwrap();
    assert!(life(folder.path(), &["add", "Before"]).status.success());
    let children: Vec<_> = (0..12)
        .map(|index| {
            let has_room = index % 2 == 0;
            let mut command = if has_room {
                life_with_little_room(folder.path(), 100_000)
            } else {
                life_with_little_room(folder.path(), 1)
            };
            let mut child = command.spawn().unwrap();
            let text = many_tasks(if has_room { "kept" } else { "lost" }, 40);
            child.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
            (has_room, child)
        })
        .collect();
    for (has_room, child) in children {
        let output = child.wait_with_output().unwrap();
        let said = String::from_utf8_lossy(&output.stderr).into_owned();
        assert_eq!(output.status.success(), has_room, "{said}");
        assert!(has_room || said.contains("the file cannot grow"), "{said}");
    }
    let store = Store::open(folder.path(), "desktop").unwrap();
    assert_eq!((store.event_count(), store.issues()), (1 + 6 * 40, &[][..]));
    let is_lost = |text: &str| text.starts_with("lost");
    assert!(!store.records("entry").any(|record| record.fields["text"].as_str().is_some_and(is_lost)));
}

fn life_reading(folder: &Path, arguments: &[&str], input: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_life"))
        .args(arguments)
        .env("LIFE_DIR", folder)
        .env("LIFE_DEVICE", "desktop")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input.as_bytes()).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn many_changes_are_applied_together_or_not_at_all() {
    let folder = TempDir::new().unwrap();
    let good = r#"{"do":"set","kind":"budget","fields":{"category":"food","amount":400,"currency":"USD"}}"#;
    let bad = r#"{"do":"set","kind":"budget","fields":{"category":"car"}}"#;
    let refused = life_reading(folder.path(), &["apply"], &format!("{good}\n{bad}\n"));
    assert!(!refused.status.success());
    assert!(text(&life(folder.path(), &["list", "budget"])).is_empty());
    let saved = life_reading(folder.path(), &["apply"], &format!("{good}\n\n"));
    assert_eq!(text(&saved), "saved 1 changes\n");
    assert!(text(&life(folder.path(), &["list", "budget"])).contains(r#""amount":"400""#));
}

#[test]
fn every_area_can_be_read_as_json() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "balance bank 1200 usd", "weight 82", "book Dune by Frank Herbert"]);
    for area in ["goals", "health", "money", "library", "review", "journal", "calendar", "focus", "needs"] {
        let output = life(folder.path(), &["show", area, "--json"]);
        assert!(serde_json::from_slice::<serde_json::Value>(&output.stdout).is_ok(), "{area}");
    }
    let wrong = life(folder.path(), &["show", "mood"]);
    assert!(!wrong.status.success() && String::from_utf8_lossy(&wrong.stderr).contains("unknown area"));
}

#[test]
fn due_things_are_printed_and_sent_as_one_notification() {
    let folder = TempDir::new().unwrap();
    let tools = TempDir::new().unwrap();
    let sent = tools.path().join("sent");
    let fake = tools.path().join("notify-send");
    std::fs::write(&fake, format!("#!/bin/sh\nprintf '%s' \"$4\" >> {}\n", sent.display())).unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let due = || {
        Command::new(env!("CARGO_BIN_EXE_life"))
            .args(["due", "--notify"])
            .env("LIFE_DIR", folder.path())
            .env("LIFE_DEVICE", "desktop")
            .env("PATH", tools.path())
            .output()
            .unwrap()
    };
    assert!(due().stdout.is_empty() && !sent.exists());
    life(folder.path(), &["add", "bill Rent 800 usd @today"]);
    assert_eq!(text(&due()), "Rent is due today, 800 USD\n");
    assert_eq!(std::fs::read_to_string(&sent).unwrap(), "Rent is due today, 800 USD");
}

#[test]
fn the_guide_only_shows_lines_the_app_understands() {
    let folder = TempDir::new().unwrap();
    let guide = text(&life(folder.path(), &["guide"])) + &text(&life(folder.path(), &["guide", "lines"]));
    life(folder.path(), &["add", "balance bank 1000 usd", "balance savings 1 usd", "balance cash 50 usd"]);
    life(folder.path(), &["add", "goal Spanish 0..500 words @2099-06-01"]);
    for (example, kind) in [
        ("weight 82.4", "measurement"),
        ("target weight 78", "target"),
        ("spanish 120", "measurement"),
        ("habit Train 3x, after work", "habit"),
        ("habit Water 8 glasses, after waking up", "habit"),
        ("habit Read 20 pages 5x", "habit"),
        ("habit Stretch 10 min, in the morning", "habit"),
        ("did Water 3", "progress"),
        ("did Train", "progress"),
        ("did Read 12 pages yesterday", "progress"),
        ("countdown Trip to Lisbon @2099-05-12", "countdown"),
        ("birthday Anna 1996-04-03", "countdown"),
        ("birthday Lea 02-29", "countdown"),
        ("anniversary Together 2021-10-20", "countdown"),
        ("since Quit smoking 2026-02-20", "countdown"),
        ("coffee 4 usd #food @cash", "expense"),
        ("+2500 usd salary", "income"),
        ("balance bank 1200 usd", "balance"),
        ("transfer 500 @bank @savings", "transfer"),
        ("budget food 400 usd", "budget"),
        ("bill Rent 800 usd monthly @01-05", "bill"),
        ("rate eur 1.08 usd", "exchange rate"),
        ("book Dune by Frank Herbert", "book"),
        ("Water the plants every 3 days", "task"),
        ("Pay rent every month on 5", "task"),
        ("Yoga at 19:00 every mon, thu", "task"),
        ("Send the report every last fri", "task"),
        ("Clean the filter every 2 months after finishing", "task"),
        ("Take the pills every day for 10 times", "task"),
        ("Course every tue until 2027-06-01", "task"),
        ("Call Olga at 15:00 remind 10m", "task"),
        ("Pay the tax @fri remind 1d, 9:00", "task"),
    ] {
        assert!(guide.contains(&format!("`{example}`")), "{example}");
        let added = text(&life(folder.path(), &["add", example]));
        assert!(added.starts_with(&format!("added {kind}:")), "{example}: {added}");
        if kind == "task" {
            assert!(!added.contains("every") || added.contains(", every"), "{example}: {added}");
            assert!(!added.contains("remind ") && !added.contains(" for "), "{example}: {added}");
        }
    }
}

struct Desktop {
    folder: TempDir,
    tools: TempDir,
}

impl Desktop {
    fn new() -> Self {
        let desktop = Self { folder: TempDir::new().unwrap(), tools: TempDir::new().unwrap() };
        let fake = desktop.tools.path().join("notify-send");
        let sent = desktop.sent();
        std::fs::write(&fake, format!("#!/bin/sh\necho \"$3: $4\" >> {}\n", sent.display())).unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        desktop
    }

    fn sent(&self) -> std::path::PathBuf {
        self.tools.path().join("sent")
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_life"));
        command
            .args(arguments)
            .env("LIFE_DIR", self.folder.path().join("data"))
            .env("LIFE_DEVICE", "desktop")
            .env("XDG_STATE_HOME", self.tools.path().join("state"))
            .env("XDG_DATA_HOME", self.tools.path().join("share"))
            .env("PATH", self.tools.path());
        command
    }

    fn remind_about(&self, text: &str, missed: jiff::Span) {
        let two_days_ago = || jiff::Timestamp::now() - jiff::SignedDuration::from_hours(48);
        let store = Store::open(self.folder.path().join("data"), "phone").unwrap();
        let now = jiff::Zoned::now();
        let snooze = moment_text(now.checked_sub(missed).unwrap().datetime());
        let task =
            fields! { "type": "task", "text": text, "state": "open", "day": now.date(), "snooze": snooze };
        store.with_clock(two_days_ago).commit(Author::Me, vec![Change::create("entry", task)]).unwrap();
    }
}

#[test]
fn a_missed_reminder_is_sent_once_and_only_while_it_matters() {
    let desktop = Desktop::new();
    desktop.remind_about("Call Olga", 1.hour());
    desktop.remind_about("Long gone", 25.hours());
    for _ in 0..2 {
        assert!(desktop.command(&["remind", "--once"]).status().unwrap().success());
    }
    assert_eq!(std::fs::read_to_string(desktop.sent()).unwrap(), "Call Olga: Today\n");
}

#[test]
fn a_reminder_that_could_not_be_sent_is_tried_again() {
    let desktop = Desktop::new();
    desktop.remind_about("Call Olga", 1.hour());
    let failed = desktop.command(&["remind", "--once"]).env("PATH", "/nowhere").output().unwrap();
    assert!(!failed.status.success() && String::from_utf8_lossy(&failed.stderr).contains("notify-send"));
    assert!(desktop.command(&["remind", "--once"]).status().unwrap().success());
    assert!(desktop.sent().exists());
}

#[test]
fn staying_in_the_background_sends_at_once_what_was_missed() {
    let desktop = Desktop::new();
    desktop.remind_about("Call Olga", 1.hour());
    let mut staying = desktop.command(&["remind"]).spawn().unwrap();
    let started = std::time::Instant::now();
    while !desktop.sent().exists() && started.elapsed().as_secs() < 10 {
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let is_staying = staying.try_wait().unwrap().is_none();
    staying.kill().unwrap();
    staying.wait().unwrap();
    assert!(is_staying && desktop.sent().exists());
}

#[test]
fn the_service_is_only_printed() {
    let desktop = Desktop::new();
    let unit =
        text(&desktop.command(&["remind", "--service"]).env("LIFE_DIR", "/my life/100%").output().unwrap());
    assert!(unit.contains(&format!("ExecStart=\"{}\" remind\n", env!("CARGO_BIN_EXE_life"))), "{unit}");
    assert!(unit.contains("Environment=\"LIFE_DIR=/my life/100%%\"\n"), "{unit}");
    assert!(unit.contains("WantedBy=graphical-session.target"));
    assert!(!desktop.folder.path().join("data").exists() && !desktop.tools.path().join("state").exists());
}

#[test]
fn done_from_the_command_line_moves_a_repeating_task_on() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "Water the plants every 3 days remind 9:00"]);
    let today = text(&life(folder.path(), &["today"]));
    assert!(today.contains("every 3 days, reminds at 09:00"), "{today}");
    let reference = today.split("(ref ").nth(1).unwrap().split(',').next().unwrap();
    assert!(life(folder.path(), &["set", "entry", reference, "state=done"]).status.success());
    let today = text(&life(folder.path(), &["today"]));
    assert!(today.contains("- [x] Water the plants") && !today.contains("- [ ]"), "{today}");
    let wrong = life(folder.path(), &["set", "entry", reference, "repeat=sometimes"]);
    let problem = String::from_utf8_lossy(&wrong.stderr).into_owned();
    assert!(!wrong.status.success() && problem.contains("every 3 days"), "{problem}");
}

#[test]
fn one_list_of_tasks_is_shown_by_its_name() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "list Work: To do, Waiting"]);
    life(folder.path(), &["add", "Write ~work/waiting", "Call Anna @someday"]);
    let shown = |which: &str| -> serde_json::Value {
        serde_json::from_slice(&life(folder.path(), &["show", "tasks", which, "--json"]).stdout).unwrap()
    };
    assert_eq!(shown("~work")["groups"][1]["tasks"][0]["text"], "Write");
    assert_eq!(shown("inbox")["groups"][0]["group"], "Without a date");
    let wrong = life(folder.path(), &["show", "tasks", "~nothing"]);
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("unknown list"), "{wrong:?}");
}

#[test]
fn the_matrix_a_board_and_a_timeline_are_shown_and_a_rule_is_changed() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "list Work: To do, Waiting"]);
    let tasks = ["Write !high ~work/waiting", "Pay the tax !high", "Workshop @2027-01-05..2027-01-07"];
    life(folder.path(), &[&["add"], &tasks[..]].concat());
    let shown = |line: &[&str]| -> serde_json::Value {
        serde_json::from_slice(&life(folder.path(), &[&["show", "--json"], line].concat()).stdout).unwrap()
    };
    let board = shown(&["board", "~work", "by", "section"]);
    assert_eq!(board["columns"][0]["column"], "To do", "{board:#}");
    assert_eq!(board["columns"][1]["tasks"][0]["text"], "Write", "{board:#}");
    let january = shown(&["timeline", "2027-01"]);
    let mut planned = january["tasks"].as_array().unwrap().iter();
    let workshop = planned.find(|task| task["text"] == "Workshop").unwrap_or_else(|| panic!("{january:#}"));
    assert_eq!(workshop["days"], 3);
    let texts = |shown: &serde_json::Value, field: usize| -> Vec<String> {
        let tasks = shown["fields"][field]["tasks"].as_array().unwrap().iter();
        tasks.map(|task| task["text"].as_str().unwrap().to_owned()).collect()
    };
    let before = shown(&["matrix", "~work"]);
    assert_eq!((texts(&before, 0).len() + texts(&before, 1).len(), &before["title"]), (1, &"Work".into()));
    let rule = ["set", "matrix", "new", "place=important-urgent", "date=any", "title=Now"];
    assert!(life(folder.path(), &rule).status.success());
    let after = shown(&["matrix"]);
    assert_eq!((&after["fields"][0]["title"], texts(&after, 0).len()), (&"Now".into(), 2), "{after:#}");
    let wrong = life(folder.path(), &["set", "matrix", "new", "place=important", "date=soon"]);
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("within 2 days"), "{wrong:?}");
    let wrong = life(folder.path(), &["show", "board", "~work", "by", "mood"]);
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("priority"), "{wrong:?}");
}

#[test]
fn some_days_are_shown_with_their_things_and_the_free_time_between() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "Trip @2027-01-05..2027-01-07", "Write at 9:00 for 2h @2027-01-04"]);
    let shown: serde_json::Value = serde_json::from_slice(
        &life(folder.path(), &["show", "calendar", "2027-01-04..2027-01-05", "--json"]).stdout,
    )
    .unwrap();
    let days = shown["days"].as_array().unwrap();
    assert_eq!(days.len(), 2, "{shown:#}");
    let write = &days[0]["things"][0];
    assert_eq!([&write["text"], &write["time"], &write["until"]], ["Write", "09:00", "11:00"], "{shown:#}");
    assert_eq!(days[0]["free"][0]["from"], "07:00", "{shown:#}");
    assert_eq!(days[0]["free"][1]["from"], "11:00", "{shown:#}");
    assert_eq!(days[1]["things"][0]["last_day"], "2027-01-07", "{shown:#}");
    let wrong = life(folder.path(), &["show", "calendar", "sometimes"]);
    assert!(!wrong.status.success());
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("mon..fri"), "{wrong:?}");
}

#[test]
fn focus_time_is_added_and_shown_by_period() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "Write the report ~work"]);
    let added = life(folder.path(), &["add", "focus 45m write the report"]);
    assert!(String::from_utf8_lossy(&added.stdout).contains("for your task Write the report"), "{added:?}");
    for period in [&["today"][..], &["week"], &["year"]] {
        let line = [&["show", "focus", "--json"], period].concat();
        let shown: serde_json::Value = serde_json::from_slice(&life(folder.path(), &line).stdout).unwrap();
        assert_eq!((&shown["time"], &shown["lists"][0]["title"]), (&"45 min".into(), &"Work".into()));
    }
    let wrong = life(folder.path(), &["show", "focus", "sometimes"]);
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("last week"), "{wrong:?}");
}

#[test]
fn habits_countdowns_and_statistics_are_added_and_shown() {
    let folder = TempDir::new().unwrap();
    let show = |line: &[&str]| -> serde_json::Value {
        let shown = life(folder.path(), &[&["show", "--json"], line].concat());
        serde_json::from_slice(&shown.stdout).unwrap_or_else(|_| panic!("{line:?}: {shown:?}"))
    };
    let empty = show(&["statistics", "year"]);
    assert_eq!((&empty["tasks"]["finished"], &empty["habits"]), (&0.into(), &serde_json::json!([])));
    life(folder.path(), &["add", "habit Water 8 glasses", "Call Anna #calls", "list Work"]);
    life(folder.path(), &["add", "did Water 3"]);
    life(folder.path(), &["add", "did water 2"]);
    life(folder.path(), &["add", "since Quit smoking 2020-02-20"]);
    let water = show(&["habits", "today"])["active"][0].clone();
    assert_eq!((&water["amount_today"], &water["done_today"]), (&5.0.into(), &false.into()));
    let today = text(&life(folder.path(), &["today"]));
    assert!(today.contains("Water: 5/8 glasses today, 0 of 7 this week"), "{today}");
    let call: serde_json::Value =
        serde_json::from_str(&text(&life(folder.path(), &["list", "entry"]))).unwrap();
    life(folder.path(), &["set", "--llm", "entry", call["ref"].as_str().unwrap(), "state=done"]);
    for period in [&["today"][..], &["week"], &["month"], &["year"]] {
        let tasks = show(&[&["statistics"], period].concat())["tasks"].clone();
        assert_eq!((&tasks["finished"], &tasks["finished_before"]), (&1.into(), &0.into()), "{period:?}");
        assert_eq!(tasks["tags"][0]["title"], "#calls");
    }
    let days = show(&["countdowns"]);
    assert!(days["active"][0]["days_passed"].as_i64().unwrap() > 2000, "{days}");
    let wrong = life(folder.path(), &["show", "statistics", "sometimes"]);
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("unclear period"), "{wrong:?}");
}

#[test]
fn find_prints_everything_that_matches_with_its_ref() {
    let folder = tempfile::tempdir().unwrap();
    life(
        folder.path(),
        &["add", "list Work: To do", "Call Anna ~work #calls", "- Anna likes tea", "book Dune"],
    );
    let found = text(&life(folder.path(), &["find", "anna"]));
    let lines: Vec<&str> = found.lines().collect();
    assert_eq!(lines.len(), 2, "{found}");
    assert!(lines[0].starts_with("Anna likes tea: note, today (entry "), "{found}");
    assert!(lines[1].starts_with("Call Anna: task, Work, today (entry "), "{found}");
    assert_eq!(text(&life(folder.path(), &["find", "dune"])).matches("(item ").count(), 1);
    assert_eq!(text(&life(folder.path(), &["find", "work"])).lines().next(), Some("Work: list (list work)"));
    let json = text(&life(folder.path(), &["find", "call", "anna", "--json"]));
    let json: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!((&json["count"], &json["things"][0]["kind"]), (&1.into(), &"entry".into()));
    assert_eq!(text(&life(folder.path(), &["find", "xyzzy"])).trim(), "nothing found for \"xyzzy\"");
}

#[test]
fn a_saved_filter_is_made_on_the_command_line_and_shown_by_its_name() {
    let folder = tempfile::tempdir().unwrap();
    let run = |arguments: &[&str]| life(folder.path(), arguments);
    run(&["add", "list Work: To do", "Call Anna ~work !high", "Write ~work", "Buy milk !high"]);
    let made = run(&[
        "set",
        "--llm",
        "filter",
        "urgent-work",
        "title=Urgent work",
        "lists=work",
        "priorities=high,top",
    ]);
    assert!(made.status.success(), "{made:?}");
    for area in ["tasks", "board", "matrix"] {
        let shown = text(&run(&["show", area, "urgent work"]));
        let has = |title: &str| shown.contains(title);
        assert!(has("Call Anna") && !has("Write") && !has("Buy milk"), "{area}: {shown}");
    }
    assert!(text(&run(&["show", "tasks", "Urgent work"])).contains("in Work; high priority or the top task"));
    assert!(text(&run(&["find", "urgent"])).contains("(filter urgent-work)"));
    let refused = run(&["set", "--llm", "filter", "new", "title=Everything"]);
    assert!(!refused.status.success());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("filter"), "{refused:?}");
}

#[test]
fn a_status_bar_gets_the_days_only_when_the_birth_date_is_known() {
    let folder = TempDir::new().unwrap();
    let status =
        || -> Value { serde_json::from_slice(&life(folder.path(), &["--json", "status"]).stdout).unwrap() };
    assert_eq!((&status()["ok"], &status()["error"]), (&json!(false), &json!("no-birth-date")));
    assert!(text(&life(folder.path(), &["status"])).contains("born 1990-05-31"));
    assert!(life(folder.path(), &["add", "born 1990-01-01", "Call Anna"]).status.success());
    assert!(life(folder.path(), &["set", "setting", "new", "name=life-work", "value=8h"]).status.success());
    let status = status();
    assert_eq!((&status["ok"], &status["schema"]), (&json!(true), &json!(1)));
    let time = &status["time"];
    assert_eq!(
        (&time["end"], &time["plan_age"], &time["total_days"]),
        (&json!("2070-01-01"), &json!(80), &json!(29_220))
    );
    let parts: Vec<&str> = time["split"].as_object().unwrap().keys().map(String::as_str).collect();
    assert_eq!(parts, ["sleep", "work", "routine", "free"]);
    assert_eq!(time["split"]["free"]["hours_per_day"], json!(4.0));
    let week: Vec<u64> = status["week"].as_array().unwrap().iter().map(|day| day.as_u64().unwrap()).collect();
    assert_eq!((week.len(), week.iter().sum::<u64>()), (7, 2));
    assert_eq!(status["last_change"], status["date"]);
    assert!(text(&life(folder.path(), &["status"])).contains("of them free"));
}

#[test]
fn a_wrong_birth_date_is_refused() {
    let folder = TempDir::new().unwrap();
    for value in ["name=born value=soon", "name=life-years value=900", "name=life-sleep value=30h"] {
        let words: Vec<&str> = ["set", "setting", "new"].into_iter().chain(value.split(' ')).collect();
        assert!(!life(folder.path(), &words).status.success(), "{value}");
    }
}

fn on_device(folder: &Path, name: &str, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_life"));
    command
        .args(arguments)
        .env("LIFE_DIR", folder.join(name).join("life"))
        .env("XDG_STATE_HOME", folder.join(name).join("state"))
        .env("XDG_DATA_HOME", folder.join(name).join("share"))
        .env("LIFE_DEVICE", name);
    command
}

#[test]
fn a_device_without_others_says_how_to_add_one() {
    let folder = TempDir::new().unwrap();
    let said = text(&on_device(folder.path(), "desktop", &["devices"]).output().unwrap());
    assert_eq!(said, "desktop (this device)\nno other devices yet: life devices add\n");
    let said = text(&on_device(folder.path(), "desktop", &["sync", "--once"]).output().unwrap());
    assert_eq!(said, "no other devices yet: life devices add\n");
    let wrong = on_device(folder.path(), "desktop", &["devices", "join", "hello"]).output().unwrap();
    assert!(String::from_utf8_lossy(&wrong.stderr).contains("not a code of a Life device"), "{wrong:?}");
    let unknown = text(&on_device(folder.path(), "desktop", &["devices", "forget", "tv"]).output().unwrap());
    assert_eq!(unknown, "there is no device \"tv\"\n");
}

#[test]
fn the_service_of_the_sync_starts_without_a_desktop() {
    let folder = TempDir::new().unwrap();
    let unit = text(&on_device(folder.path(), "desktop", &["sync", "--service"]).output().unwrap());
    assert!(unit.contains("/life\" sync\n") && unit.contains("WantedBy=default.target"), "{unit}");
    assert!(unit.contains("LIFE_DEVICE=desktop") && !unit.contains("graphical-session"), "{unit}");
}

#[test]
fn one_task_a_day_has_the_star_and_a_mistyped_value_is_refused() {
    let folder = TempDir::new().unwrap();
    for line in ["! Write the report", "! Call Anna"] {
        assert!(life(folder.path(), &["add", line]).status.success());
    }
    let entries = || text(&life(folder.path(), &["list", "entry"]));
    let starred = |line: &&str| serde_json::from_str::<Value>(line).unwrap()["top"] == true;
    assert_eq!(entries().lines().filter(starred).count(), 1);
    assert!(life(folder.path(), &["add", "! One", "! Two"]).status.success());
    let main: Vec<Value> =
        entries().lines().filter(starred).map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!((main.len(), &main[0]["text"]), (1, &json!("Two")));
    let refused = life(folder.path(), &["add", "Buy milk", "neck 6j", "Call Olga"]);
    let problem = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(!refused.status.success());
    assert!(problem.contains("\"neck 6j\" was not saved. 6j is not a value in cm for neck"), "{problem}");
    assert!(entries().contains("Buy milk") && entries().contains("Call Olga"));
    assert!(!entries().contains("neck"));
    let alone = life(folder.path(), &["add", "neck 6j"]);
    assert!(!alone.status.success() && text(&alone).is_empty());
}

#[test]
fn adding_tells_the_day_and_a_refused_flag_is_told_last() {
    let folder = TempDir::new().unwrap();
    let added = text(&life(folder.path(), &["add", "Hotel 120 usd @2025-12-31", "Call Anna tomorrow"]));
    assert!(
        added.contains("added expense: Hotel, 120 USD, no category, Wednesday 31 December 2025 ("),
        "{added}"
    );
    assert!(added.contains("added task: Call Anna, tomorrow ("), "{added}");
    let refused = life(folder.path(), &["add", "-help"]);
    assert!(!refused.status.success());
    let told = String::from_utf8_lossy(&refused.stderr).into_owned();
    assert!(told.trim_end().ends_with("\"-help\" is not known here, nothing was done"), "{told}");
}

#[test]
fn show_project_prints_markdown_and_json() {
    let folder = TempDir::new().unwrap();
    let run = |arguments: &[&str]| life(folder.path(), arguments);
    run(&["add", "project Website ~/Work/Website", "Send the mock-ups ~website"]);
    run(&["add", "--llm", "- One page first ~website #decision"]);
    assert!(run(&["set", "project", "website", "purpose=Sell more"]).status.success());
    let told = text(&run(&["show", "project", "website"]));
    for part in
        ["# Website\n", "> Sell more", "- [ ] Send the mock-ups (ref ", "## Decisions", "- ~/Work/Website"]
    {
        assert!(told.contains(part), "{part} is missing in {told}");
    }
    let shown: Value =
        serde_json::from_slice(&run(&["show", "project", "WEBSITE", "--json"]).stdout).unwrap();
    assert_eq!((&shown["form"], &shown["state"]), (&json!("life.project/1"), &json!("active")));
    assert_eq!(shown["decisions"][0]["text"], "One page first");
    let all: Value = serde_json::from_slice(&run(&["show", "projects", "--json"]).stdout).unwrap();
    assert_eq!((&all[0]["list"], &all[0]["open_tasks"]), (&json!("website"), &json!(1)));
    assert_eq!(all[0]["next_step"], shown["next_step"]);
    let wait =
        ["set", "project", "website", "state=waiting", "waiting_for=their answer", "ask_on=2099-01-08"];
    assert!(run(&wait).status.success());
    assert!(text(&run(&["show", "project", "website"])).contains(", ask again on 2099-01-08. Written "));
    assert!(text(&run(&["undo"])).contains("undo: Website (project)"));
}

#[test]
fn an_unknown_project_is_refused_with_the_names_there_are() {
    let folder = TempDir::new().unwrap();
    let run = |arguments: &[&str]| life(folder.path(), arguments);
    let refused = |arguments: &[&str]| {
        let output = run(arguments);
        assert!(!output.status.success(), "{arguments:?}");
        String::from_utf8_lossy(&output.stderr).into_owned()
    };
    run(&["add", "project Website", "project Bank loan"]);
    let told = refused(&["show", "project", "webiste"]);
    assert!(told.contains("there is no project \"webiste\": use one of Website, Bank loan"), "{told}");
    let told = refused(&["show", "project"]);
    assert!(told.contains("show project needs a name: one of Website, Bank loan"), "{told}");
    let told = refused(&["set", "project", "website", "state=waiting"]);
    assert!(told.contains("waiting needs \"waiting_for\" and \"ask_on\""), "{told}");
}

#[test]
fn a_project_named_all_is_found() {
    let folder = TempDir::new().unwrap();
    let run = |arguments: &[&str]| text(&life(folder.path(), arguments));
    run(&["add", "project One for all", "project One for"]);
    assert!(run(&["show", "project", "one", "for", "all"]).starts_with("# One for all\n"));
    assert!(run(&["show", "project", "one", "for"]).starts_with("# One for\n"));
}

#[test]
fn garmin_is_not_asked_before_the_person_connected_it_and_never_for_an_assistant() {
    let folder = TempDir::new().unwrap();
    let asked = life(folder.path(), &["garmin", "check"]);
    let told = String::from_utf8_lossy(&asked.stderr).into_owned();
    assert!(!asked.status.success() && told.contains("Garmin is not connected"), "{told}");
    let asked = life(folder.path(), &["garmin", "check", "--llm"]);
    assert!(String::from_utf8_lossy(&asked.stderr).contains("only the person asks Garmin"));
}

fn rights(path: &Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

fn everything_in(folder: &Path) -> Vec<PathBuf> {
    let mut all = vec![folder.to_owned()];
    let mut next = 0;
    while let Some(path) = all.get(next).cloned() {
        next += 1;
        if path.is_dir() {
            all.extend(std::fs::read_dir(path).unwrap().map(|entry| entry.unwrap().path()));
        }
    }
    all
}

#[test]
fn a_new_life_is_only_for_its_person() {
    let beside = TempDir::new().unwrap();
    let life_folder = beside.path().join("new/life");
    assert!(life(&life_folder, &["add", "Write"]).status.success());
    assert!(life(&life_folder, &["--llm", "add", "coffee 4 usd"]).status.success());
    let all = everything_in(&life_folder);
    assert!(all.len() > 6, "{all:?}");
    for path in all {
        let expected = if path.is_dir() { 0o700 } else { 0o600 };
        assert_eq!(rights(&path), expected, "{}", path.display());
    }
    assert!(!text(&life(&life_folder, &["check"])).contains("chmod"));
}

#[test]
fn a_life_that_others_can_open_is_told_and_left_as_it_is() {
    let beside = TempDir::new().unwrap();
    let folder = beside.path().join("life");
    life(&folder, &["add", "Write"]);
    let month = month_of(&folder);
    let open = |path: &Path, mode| std::fs::set_permissions(path, Permissions::from_mode(mode)).unwrap();
    for (path, mode) in [(beside.path(), 0o700), (&folder, 0o755), (&month, 0o644)] {
        open(path, mode);
    }
    life(&folder, &["add", "Read"]);
    assert_eq!((rights(&folder), rights(&month)), (0o755, 0o644));
    assert!(!text(&life(&folder, &["check"])).contains("chmod"), "the folder above is closed");
    open(beside.path(), 0o755);
    let check = life(&folder, &["check"]);
    assert!(check.status.success());
    assert!(text(&check).contains(&format!("chmod 700 {}", folder.display())), "{}", text(&check));
    assert_eq!((rights(&folder), rights(&month)), (0o755, 0o644));
}
