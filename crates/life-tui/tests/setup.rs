use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use life_agent::agent::{Agent, Connector, Standing};
use life_agent::keys::{Keys, Secret};
use life_agent::preferences::Preferences;
use life_core::lifetime::Plan;
use life_core::remind::Told;
use life_core::timer::Keeper;
use life_core::views::Views;
use life_core::{Snapshot, Store, demo};
use life_tui::outside::Outside;
use life_tui::page::Page;
use life_tui::pixels::Squares;
use life_tui::sheet::{Row, Spot, StepState};
use life_tui::theme::Palette;
use life_tui::ui::{Assistant, Options, Ui};
use opentui::testing::TestApp;
use serde_json::json;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);
const PATIENCE: Duration = Duration::from_secs(8);
const GOAL: usize = 1;
const HABIT: usize = 2;
const FOLLOW: usize = 3;
const HEALTH: usize = 4;
const BIRTH_DATE: usize = 5;
const CURRENCY: usize = 6;
const ACCOUNTS: usize = 7;
const BILLS: usize = 8;
const ASSISTANT: usize = 9;
const FINISH: usize = 10;

struct Stage {
    app: TestApp,
    ui: Ui,
    folder: TempDir,
    keys: Arc<Keys>,
}

impl Stage {
    fn new(width: u16, height: u16, is_demo: bool) -> Self {
        Self::keeping(Keys::in_memory(), width, height, is_demo)
    }

    fn keeping(keys: Keys, width: u16, height: u16, is_demo: bool) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path().join("data"), "desktop").unwrap();
        if is_demo {
            demo::fill(&mut store, TODAY).unwrap();
        }
        let keys = Arc::new(keys);
        let state = folder.path().join("state");
        let connector = Connector { folder: state.clone(), keys: keys.clone() };
        let options = Options {
            clock: Box::new(|| TODAY.at(12, 40, 0, 0).to_zoned(TimeZone::UTC).unwrap()),
            palette: Box::new(Palette::default),
            open_link: Box::new(|_| Ok(())),
            notify: Box::new(|_, _| {}),
            told: Told::in_folder(folder.path().join("state")),
            views: Views::in_folder(folder.path().join("state")),
            keeper: Keeper::in_folder(folder.path().join("state")),
            squares: Squares::default(),
            outside: Outside::untouched(folder.path().join("home")),
            page: Page::Cockpit,
            is_demo,
            watch: None,
            voxtype: None,
            assistant: Assistant {
                connect: Box::new(move |agent, tools| connector.connect(agent, tools)),
                standing: Arc::new(|agent| match agent {
                    Agent::Local => Standing::Missing("not running".to_owned()),
                    _ => Standing::Ready("installed".to_owned()),
                }),
                keys: keys.clone(),
                program: PathBuf::from("life-tui"),
                folder: state,
            },
        };
        let app = TestApp::new(width, height);
        let ui = Ui::new(&app, store, options);
        let stage = Self { app, ui, folder, keys };
        stage.settle();
        stage
    }

    fn first_start() -> Self {
        Self::new(120, 40, false)
    }

    fn settle(&self) {
        self.app.idle(Duration::from_millis(400));
    }

    fn press(&self, keys: &[&str]) {
        for key in keys {
            self.app.press(key);
        }
        self.settle();
    }

    fn write(&self, texts: &[&str]) {
        for text in texts {
            self.app.type_text(text);
            self.press(&["enter"]);
        }
    }

    fn go_to(&self, step: usize) {
        while self.step() < step {
            let before = self.step();
            self.press(&["pagedown"]);
            assert_eq!(self.step(), before + 1, "{}", self.app.text());
        }
    }

    fn step(&self) -> usize {
        self.ui.sheet().unwrap().at
    }

    fn must_show(&self, texts: &[&str]) {
        let frame = self.app.text();
        for text in texts {
            assert!(frame.contains(text), "no {text:?} in\n{frame}");
        }
    }

    fn wait_for(&self, text: &str) {
        let is_shown = || self.app.text().contains(text);
        assert!(self.app.wait_until(PATIENCE, is_shown), "no {text:?} in\n{}", self.app.text());
        self.settle();
    }

    fn click(&self, wanted: Spot) {
        let (width, height) = self.app.size();
        let place = (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .find(|(x, y)| self.ui.sheet_spot(*x, *y) == Some(wanted));
        let (x, y) = place.unwrap_or_else(|| panic!("no {wanted:?} in\n{}", self.app.text()));
        self.app.click(x, y);
        self.settle();
    }

    fn saved(&self) -> Snapshot {
        let store = Store::open(self.folder.path().join("data"), "desktop").unwrap();
        Snapshot::of(&store, TODAY, TODAY)
    }

    fn born(&self) -> Option<Date> {
        Plan::of(&Store::open(self.folder.path().join("data"), "desktop").unwrap()).born
    }

    fn preferences(&self) -> Preferences {
        Preferences::load(&self.folder.path().join("state"))
    }
}

fn service(key: &'static str) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/v1", listener.local_addr().unwrap());
    thread::spawn(move || {
        for stream in listener.incoming().map_while(Result::ok) {
            let mut reader = BufReader::new(&stream);
            let lines: Vec<String> =
                reader.by_ref().lines().map_while(Result::ok).take_while(|line| !line.is_empty()).collect();
            let wanted = format!("bearer {key}");
            let is_known = key.is_empty() || lines.iter().any(|line| line.to_lowercase().ends_with(&wanted));
            let (status, body) = match (is_known, lines[0].contains(" /v1/models ")) {
                (false, _) => (401, json!({ "error": { "message": "Bad key" } })),
                (true, true) => (200, json!({ "data": [{ "id": "deep-one" }, { "id": "fast-one" }] })),
                (true, false) => (404, json!({})),
            };
            let body = body.to_string();
            let head = format!(
                "HTTP/1.1 {status} OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = (&stream).write_all(format!("{head}{body}").as_bytes());
        }
    });
    address
}

#[test]
fn an_empty_life_starts_with_the_setup_and_a_filled_one_does_not() {
    let stage = Stage::first_start();
    stage.must_show(&["First setup", "Let's set up your control panel", "Start", "Later"]);
    assert!(Stage::new(120, 40, true).ui.sheet().is_none());
}

#[test]
fn a_whole_setup_is_answered_from_the_keyboard() {
    let stage = Stage::first_start();
    stage.press(&["enter", "tab"]);
    stage.write(&["Learn Spanish", "words", "", "500"]);
    stage.press(&["ctrl+u"]);
    stage.write(&["1 june"]);
    assert_eq!(stage.step(), HABIT, "{}", stage.app.text());
    stage.app.type_text("Learn 20 words");
    stage.press(&["tab", "tab"]);
    stage.write(&["after breakfast"]);
    assert_eq!(stage.step(), FOLLOW);
    stage.must_show(&["Waist and height", "Blood pressure", "Fat from the tape", "Garmin"]);
    stage.press(&["k", "space", "enter"]);
    assert_eq!(stage.step(), HEALTH);
    stage.write(&["82.4", "78", "180", "88", "38", ""]);
    stage.press(&["right", "enter"]);
    stage.must_show(&["Your own", "grip 48 kg"]);
    stage.write(&["grip 48 kg"]);
    assert_eq!(stage.step(), BIRTH_DATE);
    stage.must_show(&["When were you born?", "Shows your weeks in Review"]);
    stage.write(&["31.05.1990"]);
    assert_eq!(stage.step(), CURRENCY);
    stage.press(&["ctrl+u"]);
    stage.write(&["eur"]);
    assert_eq!(stage.step(), ACCOUNTS);
    stage.write(&["bank 900", "cash 300"]);
    stage.must_show(&["Bank account Bank, 900 EUR", "Cash account Cash, 300 EUR"]);
    stage.press(&["enter"]);
    stage.write(&["Rent 800 monthly @01-05"]);
    stage.press(&["enter"]);
    assert_eq!(stage.step(), ASSISTANT);
    stage.must_show(&["Who answers when you press c?", "Local model", "not running"]);
    stage.press(&["pagedown"]);
    let told = |name: &str| {
        stage.ui.sheet().unwrap().rows.into_iter().find_map(|row| match row {
            Row::Fact(label, text) if label == name => Some(text),
            _ => None,
        })
    };
    let health = "weight 82.4, wanted weight 78, height 180, waist 88, neck 38, male, grip 48 kg";
    assert_eq!(told("Body").as_deref(), Some(health));
    assert_eq!(told("Birth date").as_deref(), Some("31 May 1990"));
    stage.must_show(&["neck", "male", "Cash account Cash, 300 EUR"]);
    stage.must_show(&["Learn Spanish, 0 → 500 words", "Learn 20 words, every day, after breakfast", "EUR"]);
    assert!(stage.saved().today.goals.is_empty());
    stage.press(&["enter"]);
    assert!(stage.ui.sheet().is_none());
    let saved = stage.saved();
    assert_eq!((saved.today.goals[0].title.as_str(), saved.today.goals[0].target), ("Learn Spanish", 500.0));
    assert_eq!(saved.today.goals[0].due.to_string().get(4..), Some("-06-01"));
    assert_eq!(saved.today.habits[0].title, "Learn 20 words");
    assert_eq!((saved.money.accounts.len(), saved.money.bills.len()), (2, 1));
    assert_eq!(saved.money.currency, "EUR");
    assert_eq!(stage.born(), Some(date(1990, 5, 31)));
    assert!(saved.health.body_fat.is_some());
    assert_eq!(saved.health.told("grip").value, "48 kg");
    stage.press(&["u"]);
    assert!(stage.saved().today.goals.is_empty() && stage.saved().money.accounts.is_empty());
}

#[test]
fn answers_typed_without_a_pause_all_arrive() {
    let stage = Stage::first_start();
    stage.app.press("enter");
    stage.app.press("tab");
    for text in ["Learn Spanish", "words", "0", "500"] {
        stage.app.type_text(text);
        stage.app.press("enter");
    }
    stage.settle();
    let values: Vec<String> = stage
        .ui
        .sheet()
        .unwrap()
        .rows
        .iter()
        .filter_map(|row| match row {
            Row::Field(field) => Some(field.value.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(values[1..5], ["Learn Spanish", "words", "0", "500"]);
}

#[test]
fn every_question_can_be_skipped_with_enter() {
    let stage = Stage::first_start();
    for step in 0..FINISH {
        assert_eq!(stage.step(), step);
        if step == ASSISTANT {
            stage.must_show(&["Skip", "press s to choose one later"]);
        }
        stage.press(&["enter"]);
    }
    assert_eq!(stage.step(), FINISH);
    stage.must_show(&["not chosen yet"]);
    let states: Vec<StepState> = stage.ui.sheet().unwrap().steps.iter().map(|(_, state)| *state).collect();
    assert_eq!((states[GOAL], states[CURRENCY]), (StepState::Skipped, StepState::Answered));
    stage.press(&["enter"]);
    assert!(stage.ui.sheet().is_none() && stage.saved().today.goals.is_empty());
    assert_eq!((stage.preferences(), stage.born()), (Preferences::default(), None));
    assert!(!stage.folder.path().join("state/agents").exists());
}

#[test]
fn a_birth_date_without_its_day_is_explained() {
    let stage = Stage::new(80, 24, false);
    stage.go_to(BIRTH_DATE);
    stage.write(&["1990"]);
    assert_eq!(stage.step(), BIRTH_DATE);
    stage.must_show(&["Write a past day with its year, like 1990-05-31", "1990"]);
    stage.app.type_text("-05-31");
    stage.press(&["enter"]);
    assert_eq!(stage.step(), CURRENCY);
}

#[test]
fn a_setup_that_could_not_be_saved_keeps_every_answer() {
    let stage = Stage::new(80, 24, false);
    stage.go_to(GOAL);
    stage.press(&["tab"]);
    stage.write(&["Learn Spanish"]);
    stage.go_to(FINISH);
    let data = stage.folder.path().join("data");
    std::fs::write(&data, "in the way").unwrap();
    stage.press(&["enter"]);
    assert_eq!(stage.step(), FINISH);
    stage.must_show(&["Not saved: ", "still here", "Learn Spanish"]);
    std::fs::rename(&data, stage.folder.path().join("moved")).unwrap();
    stage.press(&["enter"]);
    assert!(stage.ui.sheet().is_none());
    assert_eq!(stage.saved().today.goals[0].title, "Learn Spanish");
}

#[test]
fn req_birth_044_a_big_goal_of_the_first_setup_goes_on_as_a_mountain() {
    let stage = Stage::first_start();
    stage.go_to(GOAL);
    stage.must_show(&["What do you most want to reach?", "Big goal", "Small goal", "takes years"]);
    stage.write(&["Buy a house", ""]);
    assert_eq!(stage.step(), HABIT, "{}", stage.app.text());
    stage.go_to(FINISH);
    stage.must_show(&["Big goal Buy a house"]);
    stage.press(&["enter"]);
    assert!(stage.ui.sheet().is_none());
    stage.must_show(&["By when?", "3 years"]);
    stage.press(&["ctrl+s"]);
    let saved = stage.saved();
    assert_eq!((saved.big_goals.all[0].title.as_str(), saved.today.goals.len()), ("Buy a house", 0));
}

#[test]
fn an_empty_start_names_the_folder_it_looked_in() {
    let stage = Stage::new(80, 24, false);
    stage.must_show(&["There is nothing in", "If you used Life before", "Start"]);
}

#[test]
fn a_mistake_is_explained_beside_its_field_and_keeps_the_answers() {
    let stage = Stage::first_start();
    stage.go_to(GOAL);
    stage.press(&["tab"]);
    stage.write(&["Run", "km"]);
    stage.press(&["pagedown"]);
    assert_eq!(stage.step(), GOAL);
    stage.must_show(&["Write the number you want to reach", "Run", "km"]);
    stage.app.type_text("10");
    stage.press(&["pagedown"]);
    assert_eq!(stage.step(), HABIT);
}

#[test]
fn a_mistake_left_behind_is_found_before_the_end() {
    let stage = Stage::first_start();
    stage.go_to(FINISH);
    stage.click(Spot::Step(GOAL));
    stage.press(&["tab", "tab"]);
    stage.app.type_text("km");
    stage.press(&["escape"]);
    stage.click(Spot::Step(FINISH));
    assert_eq!(stage.step(), GOAL);
    stage.must_show(&["Give the goal a name"]);
}

#[test]
fn escape_goes_back_without_losing_answers_and_leaves_from_the_start() {
    let stage = Stage::first_start();
    stage.go_to(GOAL);
    stage.press(&["tab"]);
    stage.write(&["Run"]);
    stage.press(&["escape"]);
    assert_eq!(stage.step(), 0);
    stage.press(&["enter"]);
    assert_eq!(stage.ui.sheet().unwrap().steps[GOAL].1, StepState::Answered);
    stage.must_show(&["Run"]);
    stage.press(&["escape", "escape"]);
    assert!(stage.ui.sheet().is_none());
    stage.must_show(&["press s", "Cockpit"]);
    stage.press(&["s"]);
    stage.must_show(&["Settings", "First setup"]);
}

#[test]
fn a_line_is_taken_back_with_backspace_or_a_click_and_corrected() {
    let stage = Stage::first_start();
    stage.go_to(ACCOUNTS);
    stage.write(&["mono 12 usd", "what is this"]);
    stage.must_show(&["Write it like this: mono 12000 uah"]);
    stage.press(&["ctrl+u", "backspace", "backspace", "backspace", "backspace", "backspace"]);
    stage.write(&["5 usd"]);
    stage.write(&["cash 10 usd"]);
    stage.must_show(&["Mono, 125 USD", "Cash, 10 USD"]);
    stage.click(Spot::Line(0));
    stage.press(&["ctrl+u"]);
    stage.write(&["bank 7 usd"]);
    stage.go_to(BILLS);
    stage.click(Spot::Next);
    stage.go_to(FINISH);
    stage.press(&["enter"]);
    let names: Vec<String> =
        stage.saved().money.accounts.iter().map(|account| account.name.clone()).collect();
    assert_eq!(names, ["cash", "bank"]);
}

#[test]
fn the_mouse_can_do_the_whole_setup() {
    let stage = Stage::first_start();
    stage.click(Spot::Next);
    stage.click(Spot::Field(1));
    stage.app.type_text("Launch the shop");
    stage.click(Spot::Next);
    stage.click(Spot::Next);
    stage.click(Spot::Item(8));
    stage.click(Spot::Next);
    stage.click(Spot::Pick(6, 2));
    stage.click(Spot::Next);
    while stage.step() < ASSISTANT {
        stage.click(Spot::Next);
    }
    stage.click(Spot::Item(12));
    stage.must_show(&["Launch the shop, counted in percent"]);
    stage.click(Spot::Step(HEALTH));
    assert_eq!(stage.step(), HEALTH);
    stage.click(Spot::Step(FINISH));
    stage.click(Spot::Next);
    assert_eq!(stage.saved().today.goals[0].title, "Launch the shop");
}

#[test]
fn a_service_is_connected_with_its_address_and_key() {
    let address = service("right-key-1234");
    let stage = Stage::new(120, 40, true);
    stage.press(&["s", "j", "j", "j", "enter"]);
    stage.must_show(&["Other API", "Service", "OpenAI", "password storage"]);
    stage.press(&["right", "right", "enter"]);
    stage.write(&[&address]);
    stage.app.type_text("wrong-key-1234");
    stage.settle();
    let frame = stage.app.text();
    assert!(!frame.contains("wrong-key") && frame.contains("••••••••••••••"), "{frame}");
    stage.press(&["enter"]);
    stage.wait_for("did not accept the key");
    assert_eq!(stage.preferences().agent(), Agent::Claude);
    stage.must_show(&["••••••••1234 is saved"]);
    stage.app.type_text("right-key-1234");
    stage.press(&["enter"]);
    stage.wait_for("Which model should answer?");
    stage.app.type_text("fast");
    stage.press(&["enter"]);
    stage.must_show(&["Other API answers from now on, with fast-one"]);
    let preferences = stage.preferences();
    assert_eq!((preferences.agent(), preferences.model(Agent::Api)), (Agent::Api, Some("fast-one")));
    let place = address.split('/').nth(2).unwrap();
    assert_eq!(stage.keys.saved(place), Secret::new("right-key-1234"));
    let state = std::fs::read_to_string(stage.folder.path().join("state/assistant.json")).unwrap();
    assert!(!state.contains("right-key"), "{state}");
    stage.press(&["escape", "c"]);
    stage.must_show(&["Other API"]);
}

#[test]
fn a_local_server_needs_no_key_and_a_failed_try_changes_nothing() {
    let address = service("");
    let stage = Stage::new(120, 40, true);
    stage.press(&["s", "k", "k", "k", "k", "k", "k", "k", "k", "k", "enter"]);
    stage.must_show(&[
        "Local model",
        "found automatically",
        "Each request, with the data it looks at, stays here, unless a",
    ]);
    stage.write(&["127.0.0.1:9"]);
    stage.wait_for("There is no answer from 127.0.0.1:9");
    stage.press(&["escape"]);
    assert_eq!(stage.preferences(), Preferences::default());
    stage.press(&["enter"]);
    stage.app.type_text("192.168.1.5:11434");
    stage.settle();
    stage.must_show(&["goes to 192.168.1.5:11434"]);
    stage.press(&["ctrl+u"]);
    stage.write(&[&address]);
    stage.wait_for("Which model should answer?");
    stage.press(&["down", "enter"]);
    assert_eq!(stage.preferences().model(Agent::Local), Some("fast-one"));
    assert_eq!(stage.preferences().address(Agent::Local), Some(address.as_str()));
}

#[test]
fn a_saved_key_can_be_forgotten() {
    let stage = Stage::new(120, 40, true);
    stage.keys.save("api.anthropic.com", Secret::new("sk-ant-1234567890").unwrap()).unwrap();
    stage.press(&["s", "j", "j", "enter"]);
    stage.wait_for("••••••••7890 is saved");
    stage.press(&["ctrl+d"]);
    stage.wait_for("paste your key");
    assert_eq!(stage.keys.saved("api.anthropic.com"), None);
}

#[test]
fn a_key_that_cannot_be_deleted_is_told_and_stays_on_the_page() {
    let stub = concat!(env!("CARGO_MANIFEST_DIR"), "/../life-agent/tests/stub-secret-tool");
    let stage = Stage::keeping(Keys::Keeper(stub.into()), 120, 40, true);
    stage.press(&["s", "j", "j", "enter"]);
    stage.wait_for("••••••••7890 is saved");
    stage.press(&["ctrl+d"]);
    stage.wait_for("The key was not deleted: Cannot delete");
    stage.must_show(&["••••••••7890 is saved", "Unlock the password storage and try again"]);
}

#[test]
fn asking_before_every_change_is_remembered() {
    let stage = Stage::new(120, 40, true);
    stage.press(&["s", "k", "k", "k", "k", "k", "k", "k", "k", "space"]);
    assert!(stage.preferences().asks_always);
    stage.press(&["space"]);
    assert!(!stage.preferences().asks_always);
}

#[test]
fn the_limit_of_the_phone_is_seen_and_changed_by_a_key_and_by_a_click() {
    let stage = Stage::new(120, 40, true);
    stage.press(&["s"]);
    stage.must_show(&["Requests from your phone", "20 a day"]);
    stage.press(&["k", "k", "k", "k", "k", "k", "k", "space"]);
    stage.must_show(&["50 a day"]);
    stage.click(Spot::Item(6));
    stage.must_show(&["100 a day"]);
    stage.click(Spot::Item(6));
    assert_eq!(stage.preferences().from_the_phone_a_day(), 5);
}

#[test]
fn the_setup_works_on_the_russian_layout() {
    let stage = Stage::first_start();
    stage.go_to(GOAL);
    stage.press(&["tab"]);
    stage.write(&["Выучить испанский"]);
    stage.go_to(HEALTH);
    stage.press(&["shift+tab", "shift+tab"]);
    stage.press(&["а"]);
    let is_female = |row: &Row| matches!(row, Row::Picks { chosen: 2, .. });
    assert!(stage.ui.sheet().unwrap().rows.iter().any(is_female));
    stage.go_to(FINISH);
    stage.press(&["enter"]);
    assert_eq!(stage.saved().today.goals[0].title, "Выучить испанский");
    stage.press(&["ы"]);
    stage.must_show(&["Settings"]);
    stage.press(&["о", "щ", "л"]);
    stage.press(&["й"]);
    assert!(stage.ui.sheet().is_none());
}

#[test]
fn every_step_fits_every_window_and_the_active_field_is_in_sight() {
    for (width, height) in [(80, 24), (60, 20), (100, 30), (200, 60), (40, 16)] {
        let stage = Stage::new(width, height, false);
        for step in 0..=FINISH {
            assert_eq!(stage.step(), step);
            let page = stage.ui.sheet().unwrap();
            let title = page.rows.iter().find_map(|row| match row {
                Row::Title(title) => title.split(' ').next().map(str::to_owned),
                _ => None,
            });
            stage.must_show(&[&title.unwrap()]);
            if step < FINISH {
                stage.press(&["pagedown"]);
            }
        }
        stage.press(&["escape"]);
        assert_eq!(stage.step(), ASSISTANT);
    }
}

#[test]
fn a_draft_that_was_not_added_yet_is_not_lost() {
    let stage = Stage::first_start();
    stage.go_to(BILLS);
    stage.app.type_text("Internet 10 usd monthly @01-10");
    stage.press(&["pagedown"]);
    stage.go_to(FINISH);
    stage.press(&["enter"]);
    assert_eq!(stage.saved().money.bills[0].title, "Internet");
}

#[test]
fn the_setup_can_be_answered_again_from_the_settings() {
    let stage = Stage::new(120, 40, true);
    stage.press(&["s", "k", "k", "k", "k", "k"]);
    let (goals, accounts) = (stage.saved().today.goals.len(), stage.saved().money.accounts.len());
    stage.press(&["j", "j", "j", "j", "enter"]);
    stage.must_show(&["Let's set up your control panel"]);
    stage.go_to(GOAL);
    stage.press(&["tab"]);
    stage.write(&["Run 10 km"]);
    stage.go_to(FINISH);
    stage.press(&["enter"]);
    let saved = stage.saved();
    assert_eq!((saved.today.goals.len(), saved.money.accounts.len()), (goals + 1, accounts));
}

#[test]
fn the_days_of_a_life_are_set_in_the_settings_and_counted_at_once() {
    let stage = Stage::new(120, 40, true);
    stage.press(&["s", "k", "k", "k", "enter"]);
    stage.must_show(&[
        "Days of your life",
        "Birth date",
        "31 May 1990",
        "Years to plan for",
        "80",
        "Sleep a day",
        "8 h",
    ]);
    stage.press(&["enter"]);
    stage.must_show(&["Day, month and year", "Type it with the year"]);
    stage.app.type_text("01.01.1990");
    stage.press(&["enter"]);
    stage.must_show(&["1 January 1990", "6 h free a day", "3928 free days left"]);
    stage.press(&["down", "down", "down", "enter"]);
    stage.app.type_text("8h");
    stage.press(&["enter"]);
    stage.must_show(&["4 h free a day"]);
}

#[test]
fn back_keeps_an_answer_a_key_and_an_address_that_are_not_saved() {
    let side_button = |stage: &Stage| {
        stage.app.feed(b"\x1b[<128;30;12M\x1b[<128;30;12m");
        stage.settle();
    };
    let ctrl_o = |stage: &Stage| stage.press(&["ctrl+o"]);
    let ways: [&dyn Fn(&Stage); 2] = [&side_button, &ctrl_o];
    for back in ways {
        let stage = Stage::first_start();
        stage.go_to(ACCOUNTS);
        stage.app.type_text("bank 900");
        for _ in 0..2 {
            back(&stage);
            assert_eq!(stage.step(), ACCOUNTS);
            stage.must_show(&["bank 900", "Enter adds it, Esc goes back"]);
        }
        stage.press(&["enter"]);
        stage.must_show(&["Bank account Bank, 900"]);
        back(&stage);
        assert_eq!(stage.step(), CURRENCY);

        let stage = Stage::new(120, 40, true);
        stage.press(&["s", "j", "j", "enter"]);
        stage.wait_for("paste your key");
        stage.app.type_text("sk-ant-12345");
        back(&stage);
        stage.must_show(&["Enter goes on, Esc goes back"]);
        stage.press(&["escape"]);
        assert!(!stage.app.text().contains("Enter goes on"));
        back(&stage);
        assert!(stage.ui.sheet().is_none(), "{}", stage.app.text());
    }
}

#[test]
fn a_side_button_does_not_close_the_welcome() {
    let stage = Stage::first_start();
    let before = stage.app.text();
    stage.app.feed(b"\x1b[<128;30;12M\x1b[<128;30;12m");
    stage.press(&["ctrl+o"]);
    assert!(stage.app.text() == before, "{}", stage.app.text());
    stage.press(&["enter"]);
    stage.app.feed(b"\x1b[<128;30;12M\x1b[<128;30;12m");
    stage.settle();
    assert_eq!(stage.step(), 0);
    stage.press(&["escape"]);
    assert!(stage.ui.sheet().is_none());
}
