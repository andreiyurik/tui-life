use jiff::civil::{Date, date};
use life_mobile::{DataHealth, Laptop, Life, Link, LinkError, Met};
use life_sync::{Reach, State};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::thread::{self, sleep};
use std::time::{Duration, Instant};
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 31);
const PATIENCE: Duration = Duration::from_secs(20);

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Desk {
    folder: TempDir,
}

impl Desk {
    fn new() -> Self {
        Self { folder: TempDir::new().unwrap() }
    }

    fn life(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_life"));
        command
            .args(arguments)
            .env("LIFE_DIR", self.folder.path().join("life"))
            .env("XDG_STATE_HOME", self.folder.path().join("state"))
            .env("LIFE_DEVICE", "desktop");
        command
    }

    fn says(&self, arguments: &[&str]) -> String {
        let output = self.life(arguments).output().unwrap();
        assert!(output.status.success(), "{arguments:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn stays(&self) -> Running {
        let mut staying = self.life(&["sync"]);
        let running = Running(staying.stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap());
        let state = State::in_folder(self.sync_folder());
        let settled = || self.sync_folder().join("place.json").exists();
        wait("the laptop to stay", || settled() && state.is_running().unwrap());
        running
    }

    fn knows_someone(&self) -> bool {
        !self.says(&["devices"]).contains("no other devices yet")
    }

    fn sync_folder(&self) -> PathBuf {
        self.folder.path().join("state/life/sync")
    }

    fn shows_a_code(&self) -> (Running, String) {
        let mut inviting = Running(self.life(&["devices", "add"]).stdout(Stdio::piped()).spawn().unwrap());
        let mut lines = BufReader::new(inviting.0.stdout.take().unwrap()).lines().map_while(Result::ok);
        let code = lines.find_map(|line| Some(line[line.find("LIFE:")?..].to_owned()));
        thread::spawn(move || lines.for_each(drop));
        (inviting, code.unwrap())
    }

    fn has(&self, text: &str) -> bool {
        logs(&self.folder.path().join("life")).iter().any(|(_, log)| log.contains(text))
    }
}

struct Phone {
    folder: TempDir,
    name: &'static str,
    life: Arc<Life>,
    link: Arc<Link>,
}

impl Phone {
    fn named(name: &'static str) -> Self {
        let folder = TempDir::new().unwrap();
        let path = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
        let life = Life::open(path("life"), name.to_owned()).unwrap();
        let link = Link::reaching(Reach::Nearby, path("life"), name.to_owned(), path("state"));
        Self { folder, name, life, link }
    }

    fn add(&self, text: &str) -> life_mobile::Said {
        self.life.add(text.to_owned(), TODAY, TODAY).unwrap()
    }

    fn texts(&self) -> Vec<String> {
        let panel = self.life.panel(TODAY).unwrap();
        assert_eq!(panel.health_of_data, DataHealth::default());
        let home = panel.home;
        let mut texts: Vec<String> = home.offers.into_iter().map(|offer| offer.text).collect();
        texts.extend(home.one.into_iter().chain(home.others).map(|line| line.text));
        texts.sort();
        texts
    }

    fn laptop(&self) -> Laptop {
        self.link.laptop().unwrap().unwrap()
    }

    fn waiting(&self) -> Vec<String> {
        self.life.waiting(self.laptop(), TODAY).unwrap()
    }
}

fn wait(what: &str, is_ready: impl Fn() -> bool) {
    let end = Instant::now() + PATIENCE;
    while !is_ready() {
        assert!(Instant::now() < end, "waited too long for {what}");
        sleep(Duration::from_millis(50));
    }
}

fn logs(root: &Path) -> Vec<(PathBuf, String)> {
    let mut logs = Vec::new();
    for device in fs::read_dir(root.join("events")).unwrap() {
        for log in fs::read_dir(device.unwrap().path()).unwrap() {
            let path = log.unwrap().path();
            if path.extension().is_some_and(|extension| extension == "jsonl") {
                logs.push((path.strip_prefix(root).unwrap().to_owned(), fs::read_to_string(&path).unwrap()));
            }
        }
    }
    logs.sort();
    logs
}

fn joined(desk: &Desk, phone: &Phone) -> Running {
    let staying = desk.stays();
    let (_inviting, code) = desk.shows_a_code();
    phone.link.join(code).unwrap();
    staying
}

fn assert_same_data(desk: &Desk, phone: &Phone) {
    assert_eq!(logs(&desk.folder.path().join("life")), logs(&phone.folder.path().join("life")));
}

#[test]
fn changes_made_apart_are_on_both_after_the_code_and_after_every_meeting() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    desk.says(&["add", "Written on the laptop"]);
    phone.add("Written on the phone");
    let staying = joined(&desk, &phone);
    assert_eq!(phone.texts(), ["Written on the laptop", "Written on the phone"]);
    assert_eq!(phone.waiting(), Vec::<String>::new());
    assert_same_data(&desk, &phone);

    drop(staying);
    desk.says(&["add", "Later on the laptop"]);
    phone.add("Later on the phone");
    assert_eq!(phone.link.sync(), Err(LinkError::NotReachable));
    assert_eq!(phone.waiting(), ["Later on the phone"]);

    let _staying = desk.stays();
    assert_eq!(phone.link.sync(), Ok(Some(Met { got: 1, sent: 1 })));
    assert_eq!(phone.waiting(), Vec::<String>::new());
    assert_same_data(&desk, &phone);
    assert!(desk.has("Later on the phone") && phone.texts().contains(&"Later on the laptop".to_owned()));
}

#[test]
fn a_connection_cut_in_the_middle_loses_nothing_and_goes_on_later() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    let mut staying = joined(&desk, &phone);
    for pause in [5, 40, 160] {
        let many = "a long line for the way ".repeat(4_000);
        for part in 0..3 {
            phone.add(&format!("Phone {pause} {part} {many}"));
            desk.says(&["add", &format!("Laptop {pause} {part} {many}")]);
        }
        let link = Arc::clone(&phone.link);
        let meeting = thread::spawn(move || link.sync());
        sleep(Duration::from_millis(pause));
        drop(staying);
        let _ = meeting.join().unwrap();
        assert_eq!(phone.life.panel(TODAY).unwrap().health_of_data.unreadable_lines, 0);
        assert!(!desk.says(&["check"]).contains("not a valid event"));
        staying = desk.stays();
    }
    phone.link.sync().unwrap();
    assert_same_data(&desk, &phone);
    assert_eq!(phone.texts().len(), 18);
}

#[test]
fn a_code_joins_one_phone_once_and_the_same_phone_again() {
    let (desk, phone, stranger) = (Desk::new(), Phone::named("phone-one"), Phone::named("phone-two"));
    desk.says(&["add", "Private"]);
    let _staying = desk.stays();
    let (_inviting, code) = desk.shows_a_code();
    phone.link.join(code.clone()).unwrap();
    phone.link.join(code.clone()).unwrap();
    assert_eq!(desk.says(&["devices"]).matches("phone-one").count(), 1);
    assert_eq!(stranger.link.join(code), Err(LinkError::OldCode));
    assert_eq!((stranger.texts().len(), stranger.link.laptop().unwrap()), (0, None));
}

#[test]
fn a_wrong_or_late_code_gives_nothing() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    desk.says(&["add", "Private"]);
    let _staying = desk.stays();
    assert_eq!(phone.link.join("https://example.com".to_owned()), Err(LinkError::NotACode));
    let (_inviting, code) = desk.shows_a_code();
    let mut parts: Vec<&str> = code.split('/').collect();
    let guess = "0".repeat(parts[1].len());
    parts[1] = &guess;
    assert_eq!(phone.link.join(parts.join("/")), Err(LinkError::OldCode));
    let invitation = desk.sync_folder().join("invitation.json");
    let text = fs::read_to_string(&invitation).unwrap();
    let until = text.split("\"until\": \"").nth(1).unwrap().split('"').next().unwrap().to_owned();
    fs::write(&invitation, text.replace(&until, "2020-01-01T00:00:00Z")).unwrap();
    assert_eq!(phone.link.join(code), Err(LinkError::OldCode));
    assert!(phone.texts().is_empty() && !desk.knows_someone());
}

#[test]
fn a_forgotten_phone_can_no_longer_read_or_write() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    let _staying = joined(&desk, &phone);
    desk.says(&["devices", "forget", phone.name]);
    desk.says(&["add", "After the goodbye"]);
    phone.add("Written after the goodbye");
    assert_eq!(phone.link.sync(), Err(LinkError::Forgotten));
    assert_eq!(phone.texts(), ["Written after the goodbye"]);
    assert_eq!(phone.waiting(), ["Written after the goodbye"]);
    assert!(!desk.has("Written after the goodbye"));

    phone.link.forget().unwrap();
    assert_eq!((phone.link.laptop(), phone.link.sync()), (Ok(None), Ok(None)));
    let (_inviting, code) = desk.shows_a_code();
    phone.link.join(code).unwrap();
    assert_same_data(&desk, &phone);
}

#[test]
fn undo_after_a_meeting_takes_back_the_change_of_the_phone_and_not_what_arrived() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    let _staying = joined(&desk, &phone);
    let said = phone.add("Mine");
    desk.says(&["add", "Theirs"]);
    phone.link.sync().unwrap();
    let life_mobile::StepBack::Undo { change } = said.back else { panic!("{said:?}") };
    assert_eq!(phone.life.undo(Some(change)).unwrap().text, "Undone: Mine");
    assert_eq!(
        (phone.texts(), phone.waiting()),
        (vec!["Theirs".to_owned()], vec!["Undone: Mine".to_owned()])
    );
}

#[test]
fn a_laptop_with_an_older_life_says_so_and_keeps_every_line() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    phone.add("Plain");
    let line = "{\"id\":\"2027-01-01T09:00:00.000Z/0/phone-one\",\"by\":\"me\",\"do\":\"set\",\"kind\":\"wish\",\"ref\":\"fly\",\"fields\":{\"title\":\"Fly\"}}\n";
    let log = logs(&phone.folder.path().join("life")).remove(0).0;
    let log = phone.folder.path().join("life").join(log);
    fs::write(&log, fs::read_to_string(&log).unwrap() + line).unwrap();
    let _staying = joined(&desk, &phone);
    assert_eq!(phone.laptop().lines_it_cannot_read, 1);
    assert_eq!(phone.life.panel(TODAY).unwrap().health_of_data.lines_of_a_newer_life, 1);
    assert_same_data(&desk, &phone);
}
