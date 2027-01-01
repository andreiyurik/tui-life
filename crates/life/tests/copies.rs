use std::io::Write;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

struct Computer {
    home: TempDir,
}

impl Computer {
    fn new() -> Self {
        Self { home: TempDir::new().unwrap() }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.home.path().join(name)
    }

    fn command(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_life"));
        self.settle(command.args(arguments));
        command
    }

    fn settle(&self, command: &mut Command) {
        command
            .env("HOME", self.home.path())
            .env("LIFE_DIR", self.path("life"))
            .env("LIFE_DEVICE", "desktop")
            .env("XDG_STATE_HOME", self.path("state"))
            .env("XDG_DATA_HOME", self.path("share"))
            .env("XDG_CONFIG_HOME", self.path("config"));
    }

    fn life(&self, arguments: &[&str]) -> Output {
        self.command(arguments).output().unwrap()
    }

    fn says(&self, arguments: &[&str]) -> String {
        let output = self.life(arguments);
        assert!(output.status.success(), "{output:?}");
        text(&output.stdout)
    }

    fn answers(&self, arguments: &[&str], answer: &str) -> Output {
        let mut command = self.command(arguments);
        let command = command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().unwrap();
        child.stdin.take().unwrap().write_all(answer.as_bytes()).unwrap();
        child.wait_with_output().unwrap()
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn names_in(folder: &Path) -> Vec<String> {
    let names = std::fs::read_dir(folder).unwrap();
    let names = names.map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned());
    names.filter(|name| name != ".lock").collect()
}

#[test]
fn one_command_copies_and_one_restores_after_a_yes() {
    let computer = Computer::new();
    computer.says(&["add", "Call Marta"]);
    assert!(computer.says(&["check"]).contains("no backup on this computer yet"));
    let copied = computer.says(&["backup"]);
    assert!(copied.contains("Copied and read back: 1 change") && copied.contains("Not in the copy: keys"));
    assert!(computer.says(&["check"]).contains("last backup on this computer: just now"));
    assert!(computer.says(&["backup", "list"]).contains("whole"));
    computer.says(&["add", "A mistake"]);

    let refused = text(&computer.answers(&["restore"], "").stdout);
    assert!(refused.contains("go away: 1 thing, \"A mistake\"") && refused.contains("Nothing was changed"));
    assert!(computer.says(&["today"]).contains("A mistake"));

    let restored = text(&computer.answers(&["restore"], "yes\n").stdout);
    assert!(restored.contains("Restored") && !restored.contains("other devices"), "{restored}");
    let today = computer.says(&["today"]);
    assert!(today.contains("Call Marta") && !today.contains("A mistake"), "{today}");

    let how = restored.lines().find_map(|line| line.strip_prefix("To go back to that: life ")).unwrap();
    let how: Vec<&str> = how.split(' ').collect();
    assert!(text(&computer.answers(&how, "yes\n").stdout).contains("Restored"));
    assert!(computer.says(&["today"]).contains("A mistake"));
}

#[test]
fn a_backup_without_room_says_so_and_leaves_no_half_copy() {
    let computer = Computer::new();
    computer.says(&["add", &"long ".repeat(400)]);
    let mut command = Command::new("sh");
    let line = "trap '' XFSZ; ulimit -f 1; exec \"$0\" backup";
    computer.settle(command.args(["-c", line, env!("CARGO_BIN_EXE_life")]));
    let output = command.output().unwrap();
    let said = text(&output.stderr);
    assert!(!output.status.success() && said.contains("No copy was made: the file cannot grow"), "{said}");
    assert_eq!(names_in(&computer.path("share/life/backups")), Vec::<String>::new());
}

#[test]
fn a_copy_on_another_disk_is_restored_by_the_folder_of_the_disk() {
    let computer = Computer::new();
    computer.says(&["add", "Call Marta"]);
    let usb = computer.path("usb");
    let usb = usb.to_str().unwrap();
    let away = text(&computer.life(&["backup", usb]).stderr);
    assert!(away.contains("Is its disk connected?"), "{away}");
    std::fs::create_dir(usb).unwrap();
    assert!(computer.says(&["backup", usb]).contains("not encrypted"));
    assert_eq!(names_in(Path::new(usb)), ["life-backups"]);
    std::fs::rename(computer.path("life"), computer.path("lost")).unwrap();
    let restored = text(&computer.answers(&["restore", usb], "yes\n").stdout);
    assert!(restored.contains("There is no data in ~/life now"), "{restored}");
    assert!(computer.says(&["today"]).contains("Call Marta"));
}

#[test]
fn an_assistant_neither_restores_nor_exports_and_an_export_has_a_first_page() {
    let computer = Computer::new();
    computer.says(&["add", "Call Marta"]);
    for command in ["restore", "export"] {
        let refused = computer.life(&[command, "--llm"]);
        assert!(!refused.status.success() && text(&refused.stderr).contains("only the person"));
    }
    assert!(computer.says(&["export"]).contains("~/life-export"));
    let first = std::fs::read_to_string(computer.path("life-export/README.md")).unwrap();
    assert!(first.contains("only a copy"), "{first}");
    std::fs::rename(computer.path("life"), computer.path("lost")).unwrap();
    assert!(!computer.life(&["export"]).status.success());
    assert!(!computer.path("life").exists());
}

#[test]
fn an_export_has_the_note_about_the_person_in_order_and_counts_what_this_life_cannot_read() {
    let computer = Computer::new();
    for (line, order) in [("No meat", "b"), ("I work from home", "a")] {
        let (text, order) = (format!("text={line}"), format!("order={order}"));
        computer.says(&["set", "about", "new", &text, &order]);
    }
    let events = computer.path("life/events");
    let folder = std::fs::read_dir(&events).unwrap().next().unwrap().unwrap().path();
    let unknown = r#"{"id":"2026-12-27T10:00:00.000Z/1/old","by":"me","do":"set","kind":"dream","ref":"a","fields":{"text":"x"}}"#;
    let other = folder.with_file_name("old");
    std::fs::create_dir(&other).unwrap();
    std::fs::write(other.join("2026-12.jsonl"), format!("{unknown}\n")).unwrap();
    computer.says(&["export"]);
    let read = |name: &str| std::fs::read_to_string(computer.path("life-export").join(name)).unwrap();
    let about = read("about.md");
    assert!(about.starts_with("# About the person\n\n- I work from home\n- No meat\n"), "{about}");
    assert!(!read("other.md").contains("No meat"));
    assert!(read("README.md").contains("1 thing written by a newer Life"), "{}", read("README.md"));
}

#[test]
fn a_restore_stopped_half_way_in_a_new_folder_does_not_say_that_nothing_was_changed() {
    let computer = Computer::new();
    computer.says(&["add", "Call Marta"]);
    std::fs::write(computer.path("life/closed.md"), "x").unwrap();
    std::fs::rename(computer.path("life"), computer.path("by-hand")).unwrap();
    let closed = std::fs::Permissions::from_mode(0o000);
    std::fs::set_permissions(computer.path("by-hand/closed.md"), closed).unwrap();
    let by_hand = computer.path("by-hand");
    let output = computer.answers(&["restore", by_hand.to_str().unwrap()], "yes\n");
    let said = text(&output.stderr);
    assert!(!output.status.success() && !said.contains("Nothing was changed"), "{said}");
    assert!(said.contains("stopped half way") && said.contains("1 missing change added, 0 files"), "{said}");
    assert!(said.contains("There was no data in ~/life before"), "{said}");
    assert!(computer.says(&["today"]).contains("Call Marta"));
}

#[test]
fn a_dot_means_the_folder_one_stands_in() {
    let computer = Computer::new();
    computer.says(&["add", "On the disk"]);
    std::fs::create_dir(computer.path("usb")).unwrap();
    computer.says(&["backup", computer.path("usb").to_str().unwrap()]);
    computer.says(&["add", "Later"]);
    computer.says(&["backup"]);
    let mut restore = computer.command(&["restore", "."]);
    let output = restore.current_dir(computer.path("usb")).stdin(Stdio::null()).output().unwrap();
    let said = text(&output.stdout);
    assert!(output.status.success() && said.contains("go away: 1 thing, \"Later\""), "{output:?}");
}

#[test]
fn a_copy_of_other_data_is_said_to_be_one_before_the_question() {
    let computer = Computer::new();
    computer.says(&["add", "Mine"]);
    std::fs::create_dir(computer.path("usb")).unwrap();
    let usb = computer.path("usb");
    let usb = usb.to_str().unwrap();
    let mut other = computer.command(&["backup", usb]);
    assert!(!other.env("LIFE_DIR", computer.path("sample")).status().unwrap().success());
    let mut add = computer.command(&["add", "Sample"]);
    assert!(add.env("LIFE_DIR", computer.path("sample")).status().unwrap().success());
    let mut other = computer.command(&["backup", usb]);
    assert!(other.env("LIFE_DIR", computer.path("sample")).status().unwrap().success());
    let said = text(&computer.answers(&["restore", usb], "no\n").stdout);
    let (mind, question) =
        (said.find("Mind: this is a copy of other data, of ~/sample"), said.find("Type yes"));
    assert!(mind.is_some() && mind < question, "{said}");
    assert!(computer.says(&["backup", "list", usb]).contains("of other data: ~/sample on \"desktop\""));
}

#[test]
fn a_loss_is_told_once_and_later_backups_succeed() {
    let computer = Computer::new();
    computer.says(&["add", "Here"]);
    let phone = computer.command(&["add", "Lost"]).env("LIFE_DEVICE", "phone").status().unwrap();
    assert!(phone.success());
    computer.says(&["backup"]);
    std::fs::remove_dir_all(computer.path("life/events/phone")).unwrap();
    let told = computer.life(&["backup"]);
    let said = text(&told.stdout);
    assert!(!told.status.success() && said.contains("1 change from the copy of"), "{said}");
    assert!(!computer.says(&["backup"]).contains("can no longer be found"));
}
