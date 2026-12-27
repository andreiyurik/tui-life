use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

fn life(folder: &Path, arguments: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_life"))
        .args(arguments)
        .env("LIFE_DIR", folder)
        .env("LIFE_DEVICE", "desktop")
        .output()
        .unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

#[test]
fn one_sentence_per_line_becomes_records_and_one_undo_reverts_them() {
    let folder = TempDir::new().unwrap();
    let added =
        life(folder.path(), &["add", "Call mom", "weight 82.4", "coffee 4 usd", "book Dune", "--llm"]);
    assert!(added.status.success(), "{added:?}");
    assert!(text(&added).contains("added measurement: Weight 82.4 kg"), "{}", text(&added));
    let today = text(&life(folder.path(), &["today"]));
    assert!(today.contains("- [ ] Call mom") && today.contains("- 4 USD"), "{today}");
    assert!(life(folder.path(), &["undo"]).status.success());
    assert!(text(&life(folder.path(), &["list", "item"])).is_empty());
    assert!(!text(&life(folder.path(), &["today"])).contains("Call mom"));
}

#[test]
fn a_mistake_is_explained_and_changes_nothing() {
    let folder = TempDir::new().unwrap();
    let wrong = life(folder.path(), &["set", "habit", "new", "title=Run", "per_week=9"]);
    let problem = String::from_utf8_lossy(&wrong.stderr).into_owned();
    assert!(!wrong.status.success());
    assert!(problem.contains("a number from 1 to 7") && problem.contains("needs \"since\""), "{problem}");
    assert!(text(&life(folder.path(), &["check"])).starts_with("0 events, 0 problems"));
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
    let refused = life_reading(folder.path(), &["apply", "--llm"], &format!("{good}\n{bad}\n"));
    assert!(!refused.status.success());
    assert!(text(&life(folder.path(), &["list", "budget"])).is_empty());
    let saved = life_reading(folder.path(), &["apply", "--llm"], &format!("{good}\n\n"));
    assert_eq!(text(&saved), "saved 1 changes\n");
    assert!(text(&life(folder.path(), &["list", "budget"])).contains(r#""amount":"400""#));
}

#[test]
fn every_area_can_be_read_as_json() {
    let folder = TempDir::new().unwrap();
    life(folder.path(), &["add", "balance bank 1200 usd", "weight 82", "book Dune by Frank Herbert"]);
    for area in ["goals", "health", "money", "library", "review", "journal", "calendar", "needs"] {
        let output = life(folder.path(), &["show", area]);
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
    std::fs::write(&fake, format!("#!/bin/sh\nprintf '%s' \"$3\" >> {}\n", sent.display())).unwrap();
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
    let guide = text(&life(folder.path(), &["guide"]));
    life(folder.path(), &["add", "balance bank 1000 usd", "balance savings 1 usd", "balance cash 50 usd"]);
    life(folder.path(), &["add", "goal Spanish 0..500 words @2099-06-01"]);
    for (example, kind) in [
        ("weight 82.4", "measurement"),
        ("target weight 78", "target"),
        ("spanish 120", "measurement"),
        ("habit Train 3x, after work", "habit"),
        ("coffee 4 usd #food @cash", "expense"),
        ("+2500 usd salary", "income"),
        ("balance bank 1200 usd", "balance"),
        ("transfer 500 @bank @savings", "transfer"),
        ("budget food 400 usd", "budget"),
        ("bill Rent 800 usd monthly @01-05", "bill"),
        ("rate eur 1.08 usd", "exchange rate"),
        ("book Dune by Frank Herbert", "book"),
    ] {
        assert!(guide.contains(&format!("`{example}`")), "{example}");
        let added = text(&life(folder.path(), &["add", example]));
        assert!(added.starts_with(&format!("added {kind}:")), "{example}: {added}");
    }
}
