use jiff::civil::{Date, DateTime, date};
use jiff::tz::TimeZone;
use life_agent::agent::Standing;
use life_agent::garmin::{Garmin, KEY_PAGE, PLACE};
use life_agent::keys::{Keys, Secret};
use life_core::remind::Told;
use life_core::timer::Keeper;
use life_core::views::Views;
use life_core::{Author, Change, Store, demo, fields};
use life_tui::keys::Act;
use life_tui::outside::Outside;
use life_tui::page::Page;
use life_tui::pixels::Squares;
use life_tui::screen::RowId;
use life_tui::sheet::Spot;
use life_tui::theme::Palette;
use life_tui::ui::{Assistant, Options, Ui};
use opentui::testing::TestApp;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);
const KEY: &str = "garmin-key-that-must-stay-secret";
const SIZES: [(u16, u16); 3] = [(80, 24), (130, 40), (200, 55)];

struct Server {
    address: String,
    asked: Arc<Mutex<Vec<String>>>,
    status: Arc<AtomicUsize>,
}

fn part<'a>(path: &'a str, name: &str) -> &'a str {
    path.split(['?', '&']).find_map(|part| part.strip_prefix(name)).unwrap()
}

fn answer(path: &str) -> String {
    if path.ends_with("/token") {
        return "head.body.sign".to_owned();
    }
    if !path.contains("dailySleepSummariesByDate") {
        return if path.contains("dailysummaries") {
            "{\"data\":[]}"
        } else if path.contains("hrv") {
            "{}"
        } else {
            "[]"
        }
        .to_owned();
    }
    let [first, last]: [Date; 2] =
        [part(path, "startDate="), part(path, "endDate=")].map(|day| day.parse().unwrap());
    let days = first.series(jiff::ToSpan::days(1)).take_while(|day| *day <= last);
    let nights: Value = days.map(|day| json!({ "calendarDate": day, "sleepTimeSeconds": 26000 })).collect();
    nights.to_string()
}

impl Server {
    fn start() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let (asked, status) = (Arc::new(Mutex::new(Vec::new())), Arc::new(AtomicUsize::new(200)));
        let (kept, now) = (asked.clone(), status.clone());
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let mut lines = BufReader::new(&stream).lines().map_while(Result::ok);
                let path = lines.next().unwrap_or_default().split(' ').nth(1).unwrap_or_default().to_owned();
                lines.take_while(|line| !line.is_empty()).for_each(drop);
                let (status, body) = (now.load(Ordering::Relaxed), answer(&path));
                let length = body.len();
                let head =
                    format!("HTTP/1.1 {status} X\r\ncontent-length: {length}\r\nconnection: close\r\n\r\n");
                kept.lock().unwrap().push(path);
                let _ = (&stream).write_all(format!("{head}{body}").as_bytes());
            }
        });
        Self { address, asked, status }
    }

    fn count(&self) -> usize {
        self.asked.lock().unwrap().len()
    }
}

struct Stage {
    app: TestApp,
    ui: Ui,
    folder: TempDir,
    keys: Arc<Keys>,
    clock: Rc<Cell<DateTime>>,
    opened: Rc<RefCell<Vec<String>>>,
}

fn garmin(folder: &TempDir, keys: &Arc<Keys>, server: &Server) -> Garmin {
    let now = || TODAY.at(12, 40, 0, 0).to_zoned(TimeZone::UTC).unwrap();
    Garmin::new(folder.path().join("state"), folder.path().into(), "desktop".to_owned(), keys.clone())
        .at(&server.address, now)
}

impl Stage {
    fn new(server: Option<&Server>, (width, height): (u16, u16), page: Page, is_connected: bool) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let weight = fields! { "name": "weight", "day": "2026-12-26", "value": 82, "unit": "kg" };
        store.commit(Author::Me, vec![Change::create("measure", weight)]).unwrap();
        let keys = Arc::new(Keys::in_memory());
        let watch = server.map(|server| Arc::new(garmin(&folder, &keys, server)));
        if let Some(watch) = watch.as_ref().filter(|_| is_connected) {
            watch.connect(Secret::new(KEY).unwrap(), 365).unwrap();
        }
        let app = TestApp::new(width, height);
        let clock = Rc::new(Cell::new(TODAY.at(12, 40, 0, 0)));
        let opened = Rc::new(RefCell::new(Vec::new()));
        let (shown, links) = (clock.clone(), opened.clone());
        let state = folder.path().join("state");
        let options = Options {
            clock: Box::new(move || shown.get().to_zoned(TimeZone::UTC).unwrap()),
            palette: Box::new(Palette::default),
            open_link: Box::new(move |link| {
                links.borrow_mut().push(link.to_owned());
                Ok(())
            }),
            notify: Box::new(|_, _| {}),
            told: Told::in_folder(state.clone()),
            views: Views::in_folder(state.clone()),
            keeper: Keeper::in_folder(state.clone()),
            squares: Squares::default(),
            outside: Outside::untouched(demo::home(folder.path())),
            page,
            is_demo: false,
            watch,
            voxtype: None,
            assistant: Assistant {
                connect: Box::new(|_, _| Err("no agent in this test".to_owned())),
                standing: Arc::new(|_| Standing::Ready("installed".to_owned())),
                keys: keys.clone(),
                program: PathBuf::new(),
                folder: state,
            },
        };
        let ui = Ui::new(&app, store, options);
        let stage = Self { app, ui, folder, keys, clock, opened };
        stage.settle();
        stage
    }

    fn settle(&self) {
        self.app.idle(Duration::from_millis(400));
    }

    fn press(&self, keys: &[&str]) {
        keys.iter().for_each(|key| self.app.press(key));
        self.settle();
    }

    fn shows(&self, text: &str) -> bool {
        self.app.text().contains(text)
    }

    fn wait_for(&self, text: &str) {
        let start = Instant::now();
        while !self.shows(text) {
            assert!(start.elapsed() < Duration::from_secs(20), "no {text:?} in\n{}", self.app.text());
            thread::sleep(Duration::from_millis(20));
            self.settle();
        }
    }

    fn wait_until_fetched(&self) {
        let start = Instant::now();
        while self.ui.screen().with(|screen| screen.health.watch.is_fetching) {
            assert!(start.elapsed() < Duration::from_secs(20));
            thread::sleep(Duration::from_millis(20));
            self.settle();
        }
    }

    fn on_garmin(&self) {
        self.ui.screen().update(|screen| screen.select(RowId::Measure("garmin".to_owned())));
        self.settle();
    }

    fn click_spot(&self, wanted: Spot) {
        let (width, height) = self.app.size();
        let at = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let (x, y) = at.into_iter().find(|(x, y)| self.ui.sheet_spot(*x, *y) == Some(wanted)).unwrap();
        self.app.click(x, y);
        self.settle();
    }

    fn has(&self, name: &str) -> bool {
        Store::open(self.folder.path(), "desktop").unwrap().record("measure", name).is_some()
    }
}

#[test]
fn a_key_is_pasted_checked_and_the_year_comes_in_at_every_size() {
    for size in SIZES {
        let server = Server::start();
        let stage = Stage::new(Some(&server), size, Page::Health, false);
        assert!(stage.shows("Connect Garmin"), "{}", stage.app.text());
        stage.on_garmin();
        stage.press(&["enter"]);
        assert!(stage.shows("It only reads"), "{}", stage.app.text());
        stage.press(&["enter"]);
        assert_eq!(*stage.opened.borrow(), [KEY_PAGE]);
        stage.app.paste(KEY);
        stage.settle();
        assert!(stage.shows("••••••••") && !stage.shows("must-stay"), "{}", stage.app.text());
        assert_eq!(server.count(), 0);
        stage.press(&["enter"]);
        stage.wait_for("Your numbers are up to");
        stage.wait_until_fetched();
        assert!(stage.ui.sheet().is_none());
        assert_eq!(stage.keys.saved(PLACE).unwrap().reveal(), KEY);
        assert!(stage.has("watch-sleep/2026-12-26") && stage.has("watch-sleep/2025-12-28"));
        assert!(!stage.shows("must-stay"));
        let store = Store::open(stage.folder.path(), "desktop").unwrap();
        assert!(store.issues().is_empty(), "{:?}", store.issues());
        assert!(!stage.shows("problem"), "{}", stage.app.text());
    }
}

#[test]
fn a_wrong_key_is_told_in_the_window_and_the_length_is_chosen_by_key_and_by_click() {
    let server = Server::start();
    server.status.store(401, Ordering::Relaxed);
    let stage = Stage::new(Some(&server), (80, 24), Page::Health, false);
    stage.on_garmin();
    stage.press(&["enter", "tab", "enter"]);
    assert!(stage.shows("Paste the key first"), "{}", stage.app.text());
    stage.app.paste(KEY);
    stage.press(&["enter"]);
    stage.wait_for("does not accept this key");
    assert!(stage.keys.saved(PLACE).is_none());
    server.status.store(200, Ordering::Relaxed);
    stage.click_spot(Spot::Pick(2, 0));
    stage.press(&["right"]);
    stage.click_spot(Spot::Field(1));
    stage.app.paste(KEY);
    stage.settle();
    stage.click_spot(Spot::Next);
    stage.wait_for("Your numbers are up to");
    stage.wait_until_fetched();
    let state = garmin(&stage.folder, &stage.keys, &server).state();
    assert_eq!(state.key_ends, Some(date(2027, 3, 27)));
}

#[test]
fn escape_leaves_the_window_and_forgets_a_pasted_key() {
    let server = Server::start();
    let stage = Stage::new(Some(&server), (130, 40), Page::Health, false);
    stage.on_garmin();
    stage.press(&["enter", "tab"]);
    stage.app.paste(KEY);
    stage.press(&["escape"]);
    assert!(stage.ui.sheet().is_none() && server.count() == 0);
    assert!(stage.keys.saved(PLACE).is_none());
}

#[test]
fn life_fetches_when_it_opens_and_again_when_health_opens_after_six_hours() {
    let server = Server::start();
    let stage = Stage::new(Some(&server), (130, 40), Page::Cockpit, true);
    stage.wait_until_fetched();
    assert!(stage.has("watch-sleep/2026-12-26"));
    let of_the_year = server.count();
    stage.ui.perform(Act::Go(Page::Health));
    stage.wait_until_fetched();
    assert_eq!(server.count(), of_the_year);
    for (hours, is_asked) in [(5, false), (7, true)] {
        stage.ui.perform(Act::Go(Page::Cockpit));
        stage.clock.set(TODAY.at(12 + hours, 40, 0, 0));
        stage.ui.perform(Act::Go(Page::Health));
        stage.settle();
        stage.wait_until_fetched();
        assert_eq!(server.count() > of_the_year, is_asked, "{hours}");
    }
}

#[test]
fn r_fetches_at_most_once_a_minute_and_a_failure_keeps_the_numbers() {
    let server = Server::start();
    let stage = Stage::new(Some(&server), (130, 40), Page::Health, true);
    stage.wait_until_fetched();
    let count = server.count();
    stage.press(&["r"]);
    assert!(stage.shows("less than a minute ago") && server.count() == count);
    stage.clock.set(TODAY.at(12, 42, 0, 0));
    server.status.store(500, Ordering::Relaxed);
    stage.press(&["r"]);
    stage.wait_for("Garmin has a problem now. Your numbers are from 27 Dec");
    stage.wait_until_fetched();
    assert!(stage.has("watch-sleep/2026-12-26"));
}

#[test]
fn an_import_is_not_what_u_takes_back() {
    let server = Server::start();
    let stage = Stage::new(Some(&server), (130, 40), Page::Health, true);
    stage.wait_until_fetched();
    stage.press(&["u"]);
    assert!(!stage.has("weight/2026-12-26") && stage.has("watch-sleep/2026-12-26"));
}

#[test]
fn disconnecting_is_one_choice_and_keeps_the_numbers() {
    let server = Server::start();
    let stage = Stage::new(Some(&server), (130, 40), Page::Health, true);
    stage.wait_until_fetched();
    stage.on_garmin();
    stage.press(&["enter"]);
    assert!(stage.shows("Fetch now") && stage.shows("New key"), "{}", stage.app.text());
    stage.app.type_text("Disc");
    stage.press(&["enter"]);
    assert!(stage.shows("Your numbers stay"), "{}", stage.app.text());
    assert!(stage.keys.saved(PLACE).is_none() && stage.has("watch-sleep/2026-12-26"));
}

#[test]
fn the_demo_cannot_connect() {
    let stage = Stage::new(None, (130, 40), Page::Health, false);
    stage.on_garmin();
    stage.press(&["enter"]);
    assert!(stage.ui.sheet().is_none() && stage.shows("The demo has no watch"), "{}", stage.app.text());
}
