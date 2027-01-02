use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, Zoned};
use life_core::{Author, Change, Store, fields};
use life_mobile::{Assistant, DataHealth, Laptop, Life, Link, LinkError, Met, Moment, RequestState};
use life_sync::{Reach, State};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, LazyLock};
use std::thread::{self, JoinHandle, sleep};
use std::time::{Duration, Instant};
use tempfile::TempDir;

static TODAY: LazyLock<Date> = LazyLock::new(|| Zoned::now().date());
const PATIENCE: Duration = Duration::from_secs(20);

struct Running(Child);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

struct Inviting {
    _running: Running,
    rest: JoinHandle<String>,
}

struct Desk {
    folder: TempDir,
    name: &'static str,
}

impl Desk {
    fn new() -> Self {
        Self::called("desktop")
    }

    fn called(name: &'static str) -> Self {
        Self { folder: TempDir::new().unwrap(), name }
    }

    fn life(&self, arguments: &[&str]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_life"));
        command
            .args(arguments)
            .env("LIFE_DIR", self.folder.path().join("life"))
            .env("XDG_STATE_HOME", self.folder.path().join("state"))
            .env("XDG_DATA_HOME", self.folder.path().join("share"))
            .env("LIFE_DEVICE", self.name);
        command
    }

    fn says(&self, arguments: &[&str]) -> String {
        let output = self.life(arguments).output().unwrap();
        assert!(output.status.success(), "{arguments:?}: {output:?}");
        String::from_utf8(output.stdout).unwrap()
    }

    fn adds(&self, text: &str) {
        self.says(&["add", &format!("{text} @{}", *TODAY)]);
    }

    fn stays(&self) -> Running {
        self.stays_as(self.life(&["sync"]))
    }

    fn stays_until_a_log_is_too_long(&self) -> Running {
        let life = self.life(&["sync"]);
        let mut limited = Command::new("prlimit");
        limited.args([NO_CORE_AND_NO_NOTICE, "sh", "-c", "ulimit -f $0; exec \"$1\" sync"]);
        limited.arg(BLOCKS_BEFORE_THE_CUT);
        limited.arg(life.get_program());
        limited.envs(life.get_envs().filter_map(|(name, value)| Some((name, value?))));
        self.stays_as(limited)
    }

    fn stays_as(&self, mut staying: Command) -> Running {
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

    fn shows_a_code(&self) -> (Inviting, String) {
        let mut running = Running(self.life(&["devices", "add"]).stdout(Stdio::piped()).spawn().unwrap());
        let mut lines = BufReader::new(running.0.stdout.take().unwrap()).lines().map_while(Result::ok);
        let code = lines.find_map(|line| Some(line[line.find("LIFE:")?..].to_owned()));
        let rest = thread::spawn(move || lines.collect::<Vec<_>>().join("\n"));
        (Inviting { _running: running, rest }, code.unwrap())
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
        self.life.add(text.to_owned(), *TODAY, *TODAY).unwrap()
    }

    fn texts(&self) -> Vec<String> {
        let panel = self.life.panel(*TODAY).unwrap();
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
        self.life.waiting(self.laptop(), *TODAY).unwrap()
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
    for device in fs::read_dir(root.join("events")).into_iter().flatten() {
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
fn a_request_lies_beside_the_state_of_the_laptop_until_the_phone_is_forgotten() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    let _staying = joined(&desk, &phone);
    let assistant = Assistant::of(phone.life.clone(), phone.link.clone());
    let moment =
        Moment { day: *TODAY, minute: 600, zone: "Europe/London".to_owned(), minutes_from_greenwich: 0 };
    let id = life_mobile::new_id_of_a_request();
    assistant.ask(id, "Move the dentist to Friday".to_owned(), None, String::new(), moment).unwrap();
    assert_eq!(assistant.talk(false, *TODAY), Ok(true));
    assert_eq!(assistant.lines(*TODAY).unwrap()[0].state, RequestState::WaitsForLifeToOpen);
    let requests = desk.folder.path().join("state/life/assistant/requests");
    let of_phones = || fs::read_dir(&requests).unwrap().flatten().filter(|entry| entry.path().is_dir());
    let kept: Vec<_> =
        of_phones().flat_map(|folder| fs::read_dir(folder.path()).unwrap().flatten()).collect();
    assert_eq!((kept.len(), kept[0].metadata().unwrap().mode() & 0o777), (1, 0o600));
    assert!(!desk.has("dentist"));
    desk.says(&["devices", "forget", "phone-one"]);
    assert_eq!((of_phones().count(), assistant.talk(false, *TODAY)), (0, Err(LinkError::Forgotten)));
}

#[test]
fn changes_made_apart_are_on_both_after_the_code_and_after_every_meeting() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    desk.adds("Written on the laptop");
    phone.add("Written on the phone");
    let staying = joined(&desk, &phone);
    assert_eq!(phone.texts(), ["Written on the laptop", "Written on the phone"]);
    assert_eq!(phone.waiting(), Vec::<String>::new());
    assert_same_data(&desk, &phone);

    drop(staying);
    desk.adds("Later on the laptop");
    phone.add("Later on the phone");
    assert_eq!(phone.link.sync(), Err(LinkError::NotReachable));
    assert_eq!(phone.waiting(), ["Later on the phone"]);

    let _staying = desk.stays();
    assert_eq!(phone.link.sync(), Ok(Some(Met { got: 1, sent: 1, clock: None })));
    assert_eq!(phone.waiting(), Vec::<String>::new());
    assert_same_data(&desk, &phone);
    assert!(desk.has("Later on the phone") && phone.texts().contains(&"Later on the laptop".to_owned()));
}

fn says_yes_to_restore(desk: &Desk) -> String {
    let mut restore = desk.life(&["restore"]);
    let mut restore = restore.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    restore.stdin.take().unwrap().write_all(b"yes\n").unwrap();
    let output = restore.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_restore_while_the_laptop_syncs_reaches_the_phone_and_says_so_before() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-restored"));
    desk.adds("In the copy");
    let _staying = joined(&desk, &phone);
    desk.says(&["backup"]);
    desk.adds("Later on the laptop");
    phone.add("Later on the phone");
    phone.link.sync().unwrap();
    phone.add("Not sent yet");
    let told = says_yes_to_restore(&desk);
    assert!(told.contains("Your other devices (phone-restored) go back too"), "{told}");
    phone.link.sync().unwrap();
    phone.link.sync().unwrap();
    assert_eq!(phone.texts(), ["In the copy", "Not sent yet"]);
    assert_same_data(&desk, &phone);

    fs::remove_dir_all(desk.folder.path().join("life")).unwrap();
    let told = says_yes_to_restore(&desk);
    assert!(told.contains("so afterwards you have the newest again"), "{told}");
}

const MANY: usize = 16;
const BLOCKS_BEFORE_THE_CUT: &str = "2000";
const NO_CORE_AND_NO_NOTICE: &str = "--core=1:1";

fn long(text: &str, number: usize) -> String {
    format!("{text} {number} {}", "a long line for the way ".repeat(8_000))
}

fn bytes_of(root: &Path, device: &str) -> u64 {
    let logs = fs::read_dir(root.join("events").join(device)).into_iter().flatten();
    logs.map(|log| log.unwrap().metadata().unwrap().len()).sum()
}

fn is_awaited(lock: &fs::File) -> bool {
    let number = format!(":{} ", lock.metadata().unwrap().ino());
    let locks = fs::read_to_string("/proc/locks").unwrap();
    locks.lines().any(|line| line.contains("-> FLOCK") && line.contains(&number))
}

fn assert_cut(met: &Result<Option<Met>, LinkError>, arrived: u64, whole: u64) {
    assert_eq!(*met, Err(LinkError::NotReachable));
    assert!(0 < arrived && arrived < whole, "{arrived} {whole}");
}

#[test]
fn a_sync_cut_while_the_phone_gives_goes_on_where_it_was_cut() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    drop(joined(&desk, &phone));
    let staying = desk.stays_until_a_log_is_too_long();
    for number in 0..MANY {
        phone.add(&long("Phone", number));
    }
    let whole = bytes_of(&phone.folder.path().join("life"), phone.name);
    let there = desk.folder.path().join("life");
    assert_cut(&phone.link.sync(), bytes_of(&there, phone.name), whole);
    drop(staying);
    assert_eq!(phone.waiting().len(), MANY);
    let _staying = desk.stays();
    let met = phone.link.sync().unwrap().unwrap();
    assert!(0 < met.sent && met.sent < MANY as i32, "{met:?}");
    assert_nothing_is_lost(&desk, &phone);
}

#[test]
fn a_sync_cut_while_the_laptop_gives_goes_on_where_it_was_cut() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    let staying = joined(&desk, &phone);
    let there = desk.folder.path().join("life");
    let mut store = Store::open(&there, "desktop").unwrap();
    for number in 0..MANY {
        let task = fields! { "type": "task", "text": long("Laptop", number), "state": "open", "day": *TODAY };
        store.commit(Author::Me, vec![Change::create("entry", task)]).unwrap();
    }
    let here = phone.folder.path().join("life");
    fs::create_dir_all(here.join("events/desktop")).unwrap();
    let lock = fs::File::create(here.join("events/desktop/.lock")).unwrap();
    lock.lock().unwrap();
    let link = Arc::clone(&phone.link);
    let meeting = thread::spawn(move || link.sync());
    wait("the first part to arrive", || is_awaited(&lock));
    drop(staying);
    drop(lock);
    let met = meeting.join().unwrap();
    assert_cut(&met, bytes_of(&here, "desktop"), bytes_of(&there, "desktop"));
    let _staying = desk.stays();
    let met = phone.link.sync().unwrap().unwrap();
    assert!(0 < met.got && met.got < MANY as i32, "{met:?}");
    assert_nothing_is_lost(&desk, &phone);
}

fn assert_nothing_is_lost(desk: &Desk, phone: &Phone) {
    assert_same_data(desk, phone);
    assert_eq!(phone.texts().len(), MANY);
    assert!(desk.says(&["check"]).contains("0 problems"));
}

#[test]
fn the_laptop_tells_who_joined_and_how_to_forget_them() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    let (inviting, code) = desk.shows_a_code();
    phone.link.join(code).unwrap();
    let told = inviting.rest.join().unwrap();
    assert!(told.contains("phone-one is connected. Not yours? life devices forget phone-one"), "{told}");
    assert!(told.contains("phone-one has your data") && !told.contains("no device came"), "{told}");
}

#[test]
fn a_code_dies_with_the_window_that_shows_it() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    let _staying = desk.stays();
    let (inviting, code) = desk.shows_a_code();
    drop(inviting);
    assert_eq!(phone.link.join(code), Err(LinkError::OldCode));
    assert!(!desk.knows_someone());
}

#[test]
fn a_phone_that_joins_a_new_laptop_talks_to_that_one() {
    let (old, new, phone) = (Desk::new(), Desk::called("new-laptop"), Phone::named("phone-one"));
    let _old = joined(&old, &phone);
    old.says(&["devices", "forget", phone.name]);
    assert_eq!(phone.link.sync(), Err(LinkError::Forgotten));
    let _new = joined(&new, &phone);
    assert_eq!(phone.laptop().name, "new-laptop");
    phone.add("For the new one");
    phone.link.sync().unwrap();
    assert!(new.has("For the new one") && !old.has("For the new one"));
    assert_same_data(&new, &phone);
}

fn a_year_ahead() -> Timestamp {
    Timestamp::now() + SignedDuration::from_hours(365 * 24)
}

#[test]
fn a_year_set_wrong_on_the_phone_and_right_again_loses_no_change() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    let mut store =
        Store::open(phone.folder.path().join("life"), phone.name).unwrap().with_clock(a_year_ahead);
    let task = fields! { "type": "task", "text": "In a wrong year", "state": "open", "day": *TODAY };
    store.commit(Author::Me, vec![Change::create("entry", task)]).unwrap();
    phone.life.panel(*TODAY).unwrap();
    phone.add("In the right year");
    let _staying = desk.stays();
    let (_inviting, code) = desk.shows_a_code();
    let joined = phone.link.join(code).unwrap().unwrap();
    assert_eq!(joined.trouble, None);
    assert_eq!(joined.clock.unwrap(), told_of_a_year(2));
    assert_eq!((phone.waiting(), phone.texts().len()), (Vec::new(), 2));
    assert!(desk.has("In a wrong year") && desk.has("In the right year"));
    assert_same_data(&desk, &phone);
}

fn told_of_a_year(changes: usize) -> String {
    let counted = if changes == 1 {
        "1 change from then now counts".to_owned()
    } else {
        format!("{changes} changes from then now count")
    };
    format!("The clock of this phone was about a year ahead. {counted} as made today.")
}

fn renamed(root: &Path, device: &str, reference: &str, text: &str, clock: fn() -> Timestamp) {
    let mut store = Store::open(root, device).unwrap().with_clock(clock);
    store.commit(Author::Me, vec![Change::set("entry", reference, fields! { "text": text })]).unwrap();
}

#[test]
fn after_a_wrong_year_a_change_counts_from_the_first_opening_and_not_from_the_next_sync() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    desk.adds("First name");
    desk.adds("Second name");
    let _staying = joined(&desk, &phone);
    let reference = |text: &str| -> String {
        let home = phone.life.panel(*TODAY).unwrap().home;
        home.offers.into_iter().find(|offer| offer.text == text).unwrap().reference
    };
    let (first, second) = (reference("First name"), reference("Second name"));
    let (here, there) = (phone.folder.path().join("life"), desk.folder.path().join("life"));

    renamed(&here, phone.name, &first, "First of the phone", a_year_ahead);
    renamed(&here, phone.name, &second, "Second of the phone", a_year_ahead);
    renamed(&there, "desktop", &second, "Second of the laptop", Timestamp::now);
    sleep(Duration::from_millis(5));
    phone.life.panel(*TODAY).unwrap();
    assert_eq!(phone.life.put_right_after_a_wrong_clock(), Ok(Some(told_of_a_year(2))));
    assert_eq!(phone.life.put_right_after_a_wrong_clock(), Ok(None));
    sleep(Duration::from_millis(5));
    renamed(&there, "desktop", &first, "First of the laptop", Timestamp::now);

    phone.link.sync().unwrap();
    assert_eq!(phone.texts(), ["First of the laptop", "Second of the phone"]);
    assert_same_data(&desk, &phone);
}

#[test]
fn the_laptop_tells_that_its_clock_was_ahead() {
    let desk = Desk::new();
    desk.adds("Before");
    let mut store = Store::open(desk.folder.path().join("life"), "desktop").unwrap().with_clock(a_year_ahead);
    let task = fields! { "type": "task", "text": "In a wrong year", "state": "open", "day": *TODAY };
    store.commit(Author::Me, vec![Change::create("entry", task)]).unwrap();
    let output = desk.life(&["show", "today"]).output().unwrap();
    let told = String::from_utf8(output.stderr).unwrap();
    assert!(told.contains("The clock of this laptop was about a year ahead. 1 change from then"), "{told}");
    assert!(desk.says(&["check"]).contains("0 problems"));
}

#[test]
fn the_same_laptop_joined_again_says_what_went_wrong_in_the_first_exchange() {
    let (desk, phone) = (Desk::new(), Phone::named("phone-one"));
    let _staying = joined(&desk, &phone);
    let blocked = desk.folder.path().join("life/events/phone-one");
    phone.add("Call");
    fs::create_dir_all(blocked.parent().unwrap()).unwrap();
    fs::write(&blocked, "in the way").unwrap();
    let (_inviting, code) = desk.shows_a_code();
    let joined = phone.link.join(code).unwrap().unwrap();
    assert_eq!(joined.trouble, Some(LinkError::LaptopCannotSave));
    assert_eq!(phone.laptop().name, "desktop");
}

#[test]
fn a_code_joins_one_phone_once_and_the_same_phone_again() {
    let (desk, phone, stranger) = (Desk::new(), Phone::named("phone-one"), Phone::named("phone-two"));
    desk.adds("Private");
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
    desk.adds("Private");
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
    desk.adds("After the goodbye");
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
    desk.adds("Theirs");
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
    let id = format!("{:.3}/9/phone-one", Timestamp::now());
    let line = "{\"id\":\"ID\",\"by\":\"me\",\"do\":\"set\",\"kind\":\"wish\",\"ref\":\"fly\",\"fields\":{\"title\":\"Fly\"}}\n".replace("ID", &id);
    let log = logs(&phone.folder.path().join("life")).remove(0).0;
    let log = phone.folder.path().join("life").join(log);
    fs::write(&log, fs::read_to_string(&log).unwrap() + &line).unwrap();
    let _staying = joined(&desk, &phone);
    assert_eq!(phone.laptop().lines_it_cannot_read, 1);
    assert_eq!(phone.life.panel(*TODAY).unwrap().health_of_data.lines_of_a_newer_life, 1);
    assert_same_data(&desk, &phone);
}
