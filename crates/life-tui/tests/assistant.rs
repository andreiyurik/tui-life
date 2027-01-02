mod about;
mod answers;
mod asking;
mod commands;
mod covered;
mod daemon;
mod first_answer;
mod phone;
mod preview;
mod reading;
mod returned;
mod speaking;

use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use life_agent::agent::{Agent, Standing, ToolServer};
use life_agent::keys::Keys;
use life_agent::on_this_computer::{DESK_VARIABLE, OnThisComputer};
use life_agent::preferences::Preferences;
use life_agent::session::Link;
use life_core::location::{Location, locked};
use life_core::remind::Told;
use life_core::timer::Keeper;
use life_core::views::Views;
use life_core::{Author, Store, demo};
use life_tools::tools::Tools;
use life_tui::keys::Act;
use life_tui::outside::Outside;
use life_tui::page::Page;
use life_tui::pixels::Squares;
use life_tui::screen::RowId;
use life_tui::theme::Palette;
use life_tui::ui::{Assistant, Options, Ui};
use life_tui::voxtype::Voxtype;
use opentui::testing::TestApp;
use serde_json::{Value, json};
use std::cell::RefCell;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);
const PATIENCE: Duration = Duration::from_secs(5);
const BETWEEN_KEYS: Duration = Duration::from_millis(900);

thread_local! {
    static VOXTYPE: RefCell<Option<Voxtype>> = const { RefCell::new(None) };
}

type Script = fn(&str, &mut Voice);

struct Voice {
    writer: UnixStream,
    tools: Tools,
    server: ToolServer,
    stopped: Arc<Mutex<bool>>,
    problem: Option<&'static str>,
}

impl Voice {
    fn write(&mut self, message: &Value) {
        let _ = writeln!(self.writer, "{message}");
    }

    fn say(&mut self, text: &str) {
        let update =
            json!({ "sessionUpdate": "agent_message_chunk", "content": { "type": "text", "text": text } });
        self.write(&json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "update": update } }));
    }

    fn open(&mut self, given: &Value) {
        let told = self.tools.call("open_page", given);
        self.say(&told.unwrap_or_else(|problem| problem));
    }

    fn add(&mut self, line: &str) {
        let told = self.tools.call("add", &json!({ "lines": [line] }));
        self.say(&told.unwrap_or_else(|problem| problem));
    }

    fn wait_for_a_task(&self, text: &str) {
        while !self.tools.call("list", &json!({ "kind": "entry", "text": text })).unwrap().contains("\"ref\"")
        {
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn wait_to_be_stopped(&self) {
        while !*self.stopped.lock().unwrap() {
            thread::sleep(Duration::from_millis(1));
        }
    }
}

fn variable(server: &ToolServer, wanted: &str) -> String {
    let found = server.environment.iter().find(|(name, _)| name == wanted);
    found.map(|(_, value)| value.clone()).unwrap()
}

fn tools_from(server: &ToolServer) -> Tools {
    let find = |wanted: &str| variable(server, wanted);
    let location = Location { root: PathBuf::from(find("LIFE_DIR")), device: find("LIFE_DEVICE") };
    Tools::at(location).with_desk(PathBuf::from(find(DESK_VARIABLE)))
}

fn fake_agent(server: &ToolServer, script: Script, heard: Arc<Mutex<Vec<Value>>>) -> Link {
    let (near, far) = UnixStream::pair().unwrap();
    let stopped = Arc::new(Mutex::new(false));
    let mut writer = far.try_clone().unwrap();
    let voice = {
        let (far, stopped, server) = (far.try_clone().unwrap(), stopped.clone(), server.clone());
        move || Voice {
            writer: far.try_clone().unwrap(),
            tools: tools_from(&server),
            server: server.clone(),
            stopped: stopped.clone(),
            problem: None,
        }
    };
    thread::spawn(move || {
        for line in BufReader::new(far).lines().map_while(Result::ok) {
            let message: Value = serde_json::from_str(&line).unwrap();
            heard.lock().unwrap().push(message.clone());
            let models = |current: &Value| {
                json!([{ "id": "model", "category": "model", "currentValue": current,
                    "_place": "127.0.0.1:11434", "options": [
                    { "value": "fast", "name": "Fast one", "_cloud": false },
                    { "value": "deep", "name": "Deep one", "_cloud": true },
                ]}])
            };
            let result = match message["method"].as_str().unwrap_or_default() {
                "initialize" => json!({ "protocolVersion": 1 }),
                "session/new" => json!({ "sessionId": "s1", "configOptions": models(&json!("fast")) }),
                "session/set_config_option" => {
                    json!({ "configOptions": models(&message["params"]["value"]) })
                }
                "session/cancel" => {
                    *stopped.lock().unwrap() = true;
                    continue;
                }
                "session/prompt" => {
                    let mut voice = voice();
                    thread::spawn(move || {
                        let texts = message["params"]["prompt"].as_array().unwrap().clone();
                        let text: Vec<&str> = texts.iter().filter_map(|part| part["text"].as_str()).collect();
                        script(&text.join("\n"), &mut voice);
                        let reason = if *voice.stopped.lock().unwrap() { "cancelled" } else { "end_turn" };
                        *voice.stopped.lock().unwrap() = false;
                        let mut answer = json!({ "jsonrpc": "2.0", "id": message["id"] });
                        match voice.problem {
                            Some(problem) => answer["error"] = json!({ "code": -32603, "message": problem }),
                            None => answer["result"] = json!({ "stopReason": reason }),
                        }
                        voice.write(&answer);
                    });
                    continue;
                }
                _ => continue,
            };
            let _ =
                writeln!(writer, "{}", json!({ "jsonrpc": "2.0", "id": message["id"], "result": result }));
        }
    });
    Link { reader: Box::new(near.try_clone().unwrap()), writer: Box::new(near), process: None }
}

struct Stage {
    app: TestApp,
    ui: Ui,
    folder: TempDir,
    heard: Arc<Mutex<Vec<Value>>>,
    started: Rc<RefCell<Vec<Agent>>>,
}

const NOT_INSTALLED: &str = "not-installed";
const NOBODY_CHOSEN: &str = "nobody-chosen";

fn filled_folder() -> TempDir {
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path().join("data"), "desktop").unwrap();
    demo::fill(&mut store, TODAY).unwrap();
    folder
}

impl Stage {
    fn new(width: u16, height: u16, script: Script) -> Self {
        Self::open(width, height, script, filled_folder(), true)
    }

    fn of_the_person(script: Script, folder: TempDir) -> Self {
        Self::open(150, 44, script, folder, false)
    }

    fn open(width: u16, height: u16, script: Script, folder: TempDir, is_demo: bool) -> Self {
        let standing = |_| Standing::Ready("installed".to_owned());
        Self::build((width, height), script, folder, is_demo, standing)
    }

    fn with_standing(
        width: u16,
        height: u16,
        script: Script,
        folder: TempDir,
        standing: impl Fn(Agent) -> Standing + Send + Sync + 'static,
    ) -> Self {
        Self::build((width, height), script, folder, true, standing)
    }

    fn build(
        (width, height): (u16, u16),
        script: Script,
        folder: TempDir,
        is_demo: bool,
        standing: impl Fn(Agent) -> Standing + Send + Sync + 'static,
    ) -> Self {
        let state = folder.path().join("state");
        if !state.join("assistant.json").exists() && !folder.path().join(NOBODY_CHOSEN).exists() {
            let mut preferences = Preferences::default();
            preferences.prefer_agent(Agent::Claude);
            preferences.save(&state).unwrap();
        }
        let store = Store::open(folder.path().join("data"), "desktop").unwrap();
        let broken = folder.path().join(NOT_INSTALLED);
        let heard = Arc::new(Mutex::new(Vec::new()));
        let started = Rc::new(RefCell::new(Vec::new()));
        let (listener, starts) = (heard.clone(), started.clone());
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
            voxtype: VOXTYPE.with_borrow(Clone::clone),
            assistant: Assistant {
                connect: Box::new(move |agent, server| {
                    if broken.exists() {
                        return Err("Claude Code is not installed".to_owned());
                    }
                    starts.borrow_mut().push(agent);
                    Ok((fake_agent(server, script, listener.clone()), json!({ "cwd": "/" })))
                }),
                standing: Arc::new(standing),
                keys: Arc::new(Keys::in_memory()),
                program: PathBuf::from("life-tui"),
                folder: folder.path().join("state"),
            },
        };
        let app = TestApp::new(width, height);
        let ui = Ui::new(&app, store, options);
        let stage = Self { app, ui, folder, heard, started };
        stage.settle();
        stage
    }

    fn settle(&self) {
        self.app.idle(BETWEEN_KEYS);
    }

    fn hold_enter(&self, until_it_repeats: u64, repeats: usize) {
        self.app.press("enter");
        self.app.idle(Duration::from_millis(until_it_repeats));
        for _ in 0..repeats {
            self.app.press("enter");
            self.app.wait_until(Duration::from_millis(3), || false);
            self.app.idle(Duration::from_millis(33));
        }
    }

    fn press(&self, keys: &[&str]) {
        for key in keys {
            self.app.press(key);
        }
        self.settle();
    }

    fn ask(&self, text: &str) {
        self.app.type_text(text);
        self.press(&["enter"]);
    }

    fn wait(&self, what: &str, condition: impl FnMut() -> bool) {
        assert!(self.app.wait_until(PATIENCE, condition), "{what} never happened\n{}", self.app.text());
        self.settle();
    }

    fn wait_for_the_end(&self) {
        self.wait("the end of the answer", || !self.ui.is_assistant_busy());
    }

    fn wait_for_a_proposal(&self) {
        self.wait("a proposal", || self.ui.proposal().is_some());
    }

    fn shows(&self, text: &str) -> bool {
        self.app.text().contains(text)
    }

    fn must_show(&self, texts: &[&str]) {
        for text in texts {
            assert!(self.shows(text), "no {text:?} in\n{}", self.app.text());
        }
    }

    fn store(&self) -> Store {
        Store::open(self.folder.path().join("data"), "desktop").unwrap()
    }

    fn count(&self, kind: &str) -> usize {
        self.store().records(kind).count()
    }

    fn sent(&self, method: &str) -> Vec<Value> {
        self.heard.lock().unwrap().iter().filter(|message| message["method"] == method).cloned().collect()
    }

    fn last_prompt(&self) -> String {
        let prompts = self.sent("session/prompt");
        prompts.last().unwrap()["params"]["prompt"].as_array().unwrap().last().unwrap()["text"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

fn echo(_: &str, voice: &mut Voice) {
    voice.say("**Hello** from ");
    voice.say("the agent");
}

fn spend(_: &str, voice: &mut Voice) {
    voice.add("coffee 4 usd");
}

fn remind(_: &str, voice: &mut Voice) {
    voice.add("Water the plants");
}

fn never_end(_: &str, voice: &mut Voice) {
    voice.say("Thinking about it");
    voice.wait_to_be_stopped();
}

#[test]
fn one_key_opens_the_window_over_the_page_and_an_answer_is_shown() {
    let stage = Stage::new(150, 44, echo);
    stage.press(&["c"]);
    stage.must_show(&[
        "Ask",
        "Claude Code, goes to Anthropic",
        "ask, or say what to change",
        "Cockpit",
        "Ctrl+L close",
    ]);
    stage.ask("Hi there");
    stage.wait_for_the_end();
    stage.must_show(&["› Hi there", "Hello from the agent"]);
    assert!(!stage.shows("**Hello**"));
    assert_eq!(stage.ui.asked_text(), "");
}

#[test]
fn the_russian_layout_opens_the_window_and_reads_commands() {
    let stage = Stage::new(150, 44, echo);
    stage.press(&["с"]);
    stage.must_show(&["ask, or say what to change"]);
    stage.ask("Привет, как дела?");
    stage.wait_for_the_end();
    stage.must_show(&["Привет, как дела?", "Hello from the agent"]);
    stage.ask(".туц");
    assert!(!stage.shows("Hello from the agent"));
}

#[test]
fn letters_typed_in_the_window_never_reach_the_page() {
    let stage = Stage::new(150, 44, echo);
    let before = stage.store().next_undo().map(|(by, _)| by);
    stage.press(&["c"]);
    stage.app.type_text("dd x u 5 q C");
    stage.settle();
    assert_eq!(stage.ui.asked_text(), "dd x u 5 q C");
    assert_eq!(stage.store().next_undo().map(|(by, _)| by), before);
    assert_eq!(stage.ui.screen().with(|screen| screen.page), Page::Cockpit);
}

#[test]
fn the_agent_is_told_the_page_the_line_and_the_time() {
    let stage = Stage::new(150, 44, echo);
    let task = stage.ui.screen().with(|screen| screen.first_open().unwrap());
    stage.ui.screen().update(|screen| screen.select(task.clone()));
    let title = stage.ui.screen().with(|screen| screen.title_of(&task));
    let RowId::Entry(reference) = task else { panic!("not a task") };
    stage.press(&["c"]);
    stage.ask("Move this to Friday");
    stage.wait_for_the_end();
    let prompt = stage.last_prompt();
    for part in ["Sunday 2026-12-27, 12:40", "Page: Cockpit", &title, &reference, "Move this to Friday"] {
        assert!(prompt.contains(part), "no {part:?} in {prompt}");
    }
    assert!(!stage.shows("Page: Cockpit"));
}

#[test]
fn a_small_addition_is_saved_at_once_shown_and_undone_with_one_key() {
    let stage = Stage::new(150, 44, remind);
    let before = stage.count("entry");
    stage.press(&["c"]);
    stage.ask("Remind me about the plants");
    stage.wait_for_the_end();
    stage.wait("the receipt", || stage.app.text().contains("new task"));
    assert_eq!(stage.count("entry"), before + 1);
    assert_eq!(stage.store().next_undo().unwrap().0, Author::Llm);
    stage.press(&["escape", "u"]);
    assert_eq!(stage.count("entry"), before);
}

#[test]
fn money_waits_for_enter_and_is_saved_as_the_agents() {
    let stage = Stage::new(150, 44, spend);
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.ask("Coffee, four dollars");
    stage.wait_for_a_proposal();
    stage.must_show(&["? coffee", "new expense   4 USD", "Enter  save", "Esc  do not"]);
    assert_eq!(stage.count("transaction"), before);
    let frame = stage.app.text();
    let row_of = |text: &str| frame.lines().position(|line| line.contains(text)).unwrap();
    let rows = row_of("Enter  save") - row_of("? coffee");
    assert_eq!(rows, 3, "the card is taller than what it holds\n{frame}");
    let in_the_window = |line: &str| line.chars().skip(26).take(98).collect::<String>();
    let lines = frame.lines().take(row_of("Enter  save") + 1);
    let bars = lines.filter(|line| in_the_window(line).contains(['█', '▀', '▄'])).count();
    assert_eq!(bars, 0, "a scroll bar with nothing to scroll\n{frame}");
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    stage.must_show(&["✓ coffee", "new expense   4 USD", "The person agreed"]);
    assert!(!stage.shows("Enter  save"));
    assert_eq!(stage.count("transaction"), before + 1);
    assert_eq!(stage.store().next_undo().unwrap().0, Author::Llm);
}

fn spend_again_and_again(_: &str, voice: &mut Voice) {
    for _ in 0..4 {
        voice.add("coffee 4 usd");
    }
}

#[test]
fn a_held_enter_never_saves_a_second_card() {
    for (until_it_repeats, answer) in [(250, ""), (600, ""), (650, "yes")] {
        let stage = Stage::new(150, 44, spend_again_and_again);
        let before = stage.count("transaction");
        stage.press(&["c"]);
        stage.ask("Four coffees");
        stage.wait_for_a_proposal();
        for letter in answer.chars() {
            stage.app.press(&letter.to_string());
            stage.app.idle(Duration::from_millis(200));
        }
        stage.hold_enter(until_it_repeats, 90);
        assert_eq!(stage.count("transaction"), before + 1, "{until_it_repeats}");
        stage.wait_for_a_proposal();
        stage.press(&["enter"]);
        assert_eq!(stage.count("transaction"), before + 2);
        stage.wait_for_a_proposal();
        stage.hold_enter(until_it_repeats, 60);
        assert_eq!(stage.count("transaction"), before + 3);
        assert!(stage.ui.proposal().is_some());
        stage.app.idle(Duration::from_millis(650));
        stage.click_on("Enter  save");
        assert_eq!(stage.count("transaction"), before + 4, "a click is never a held key");
    }
}

#[test]
fn an_enter_pressed_before_the_proposal_could_be_read_saves_nothing() {
    let stage = Stage::new(150, 44, spend);
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.app.type_text("Coffee");
    stage.app.press("enter");
    assert!(stage.app.wait_until(PATIENCE, || stage.ui.proposal().is_some()));
    stage.app.press("enter");
    assert!(stage.ui.proposal().is_some());
    assert_eq!(stage.count("transaction"), before);
}

#[test]
fn a_proposal_is_refused_with_escape_or_with_a_correction() {
    let stage = Stage::new(150, 44, spend);
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.ask("Coffee");
    stage.wait_for_a_proposal();
    stage.press(&["escape"]);
    stage.wait_for_the_end();
    stage.must_show(&["Not saved", "The person refused"]);
    stage.ask("Coffee again");
    stage.wait_for_a_proposal();
    stage.ask("it was five");
    stage.wait_for_the_end();
    stage.must_show(&["› it was five", "They say:"]);
    assert_eq!(stage.app.text().matches("it was five").count(), 2);
    assert_eq!(stage.count("transaction"), before);
}

#[test]
fn a_proposal_that_arrives_while_the_person_is_on_the_page_calls_them_back() {
    let stage = Stage::new(150, 44, spend);
    stage.press(&["c"]);
    stage.app.type_text("Coffee");
    stage.app.press("enter");
    stage.app.press("escape");
    assert!(stage.app.wait_until(PATIENCE, || stage.ui.proposal().is_some()));
    stage.app.idle(Duration::from_millis(100));
    stage.must_show(&["● waits for your yes   Ctrl+L"]);
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert_eq!(stage.count("transaction"), before + 1);
}

fn change_the_coffee(text: &str, voice: &mut Voice) {
    let change = text.rsplit("change ").next().unwrap();
    let changes = json!({ "changes": [serde_json::from_str::<Value>(change).unwrap()] });
    let told = voice.tools.call("change", &changes);
    voice.say(&told.unwrap_or_else(|problem| problem));
}

fn save_a_coffee(stage: &Stage) -> String {
    let coffee = life_core::fields! {
        "type": "expense", "text": "Flat white", "amount": "9", "currency": "USD",
        "day": "2026-12-27", "category": "food",
    };
    let change = life_core::Change::create("transaction", coffee);
    stage.store().commit(Author::Me, vec![change]).unwrap()[0].clone()
}

#[test]
fn the_card_shows_what_it_was_and_what_it_becomes_and_asks_again_when_that_changed() {
    let stage = Stage::new(150, 44, change_the_coffee);
    let coffee = save_a_coffee(&stage);
    let amount = |stage: &Stage| {
        stage.store().record("transaction", &coffee).unwrap().fields["amount"].as_str().unwrap().to_owned()
    };
    stage.press(&["c"]);
    stage.ask(&format!(
        "change {}",
        json!({ "do": "set", "kind": "transaction", "ref": coffee, "fields": { "amount": "900" } })
    ));
    stage.wait_for_a_proposal();
    stage.must_show(&["? Flat white", "amount   9 USD → 900 USD", "Enter  save"]);
    let other = life_core::Change::set("transaction", &coffee, life_core::fields! { "amount": "12" });
    stage.store().commit(Author::Me, vec![other]).unwrap();
    stage.press(&["enter"]);
    stage.must_show(&["It changed while you looked", "amount   12 USD → 900 USD"]);
    assert_eq!(amount(&stage), "12");
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert_eq!(amount(&stage), "900");
}

#[test]
fn a_deletion_is_called_a_deletion_on_the_card() {
    let stage = Stage::new(150, 44, change_the_coffee);
    let coffee = save_a_coffee(&stage);
    stage.press(&["c"]);
    stage.ask(&format!("change {}", json!({ "do": "drop", "kind": "transaction", "ref": coffee })));
    stage.wait_for_a_proposal();
    stage.must_show(&["? Flat white", "delete expense   9 USD", "Enter  delete", "Esc  keep"]);
    assert!(!stage.shows("Enter  save") && !stage.shows("Enter  save"));
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert!(stage.store().record("transaction", &coffee).is_none());
}

fn a_long_note_and_an_expense(_: &str, voice: &mut Voice) {
    let changes = json!({ "changes": [
        { "do": "set", "kind": "entry", "fields": {
            "type": "note", "text": "Plan", "day": "2026-12-27",
            "details": format!("{}zenith", "harmless words ".repeat(150)),
        } },
        { "do": "set", "kind": "transaction", "fields": {
            "type": "expense", "text": "Chair", "amount": "900", "currency": "USD",
            "day": "2026-12-27", "category": "home",
        } },
    ] });
    let told = voice.tools.call("change", &changes);
    voice.say(&told.unwrap_or_else(|problem| problem));
}

fn many_notes_and_an_expense(_: &str, voice: &mut Voice) {
    add_tasks_and_an_expense(14, voice);
}

fn very_many_notes_and_an_expense(_: &str, voice: &mut Voice) {
    add_tasks_and_an_expense(40, voice);
}

fn add_tasks_and_an_expense(count: usize, voice: &mut Voice) {
    let mut lines: Vec<String> = (1..=count).map(|number| format!("Task number {number}")).collect();
    lines.push("chair 900 usd".to_owned());
    let told = voice.tools.call("add", &json!({ "lines": lines }));
    voice.say(&told.unwrap_or_else(|problem| problem));
}

impl Stage {
    fn click_on(&self, text: &str) {
        let frame = self.app.text();
        let (row, line) = frame.lines().enumerate().find(|(_, line)| line.contains(text)).unwrap();
        let column = line[..line.find(text).unwrap()].chars().count();
        self.app.click(column as u16 + 1, row as u16);
        self.settle();
    }

    fn save_by(&self, is_by_mouse: bool, label: &str) {
        if is_by_mouse { self.click_on(label) } else { self.press(&["enter"]) }
    }
}

#[test]
fn an_expense_beside_a_very_long_note_is_seen_before_it_can_be_saved() {
    for is_by_mouse in [false, true] {
        let stage = Stage::new(80, 24, a_long_note_and_an_expense);
        let before = stage.count("transaction");
        stage.press(&["c"]);
        stage.ask("Two things");
        stage.wait_for_a_proposal();
        stage.must_show(&[
            "Save these 2 changes?",
            "? Chair",
            "new expense   900 USD",
            "? Plan",
            "new note",
            "more below",
            "Enter  down",
        ]);
        assert!(!stage.shows("zenith") && !stage.shows("whole text") && !stage.shows("…"));
        let mut steps = 0;
        while !stage.shows("zenith") {
            stage.save_by(is_by_mouse, "Enter  down");
            assert_eq!(stage.count("transaction"), before, "saved before the end was seen");
            steps += 1;
            assert!(steps < 60, "{}", stage.app.text());
        }
        assert!(steps > 1 && !stage.shows("more below"));
        stage.save_by(is_by_mouse, "Enter  save");
        stage.wait_for_the_end();
        assert_eq!(stage.count("transaction"), before + 1);
    }
}

fn delete_the_long_task(_: &str, voice: &mut Voice) {
    let listed = voice.tools.call("list", &json!({ "kind": "entry", "text": "zenith" })).unwrap();
    let record: Value = serde_json::from_str(listed.lines().next().unwrap()).unwrap();
    let gone = json!({ "changes": [{ "do": "drop", "kind": "entry", "ref": record["ref"] }] });
    let told = voice.tools.call("change", &gone);
    voice.say(&told.unwrap_or_else(|problem| problem));
}

fn rename_the_long_task(_: &str, voice: &mut Voice) {
    let listed = voice.tools.call("list", &json!({ "kind": "entry", "text": "zenith" })).unwrap();
    let record: Value = serde_json::from_str(listed.lines().next().unwrap()).unwrap();
    let text = record["text"].as_str().unwrap().replace("zenith", "at ten");
    let edit = json!({ "changes": [
        { "do": "set", "kind": "entry", "ref": record["ref"], "fields": { "text": text } },
    ] });
    let told = voice.tools.call("change", &edit);
    voice.say(&told.unwrap_or_else(|problem| problem));
}

fn with_a_long_task(script: Script) -> (Stage, String) {
    let stage = Stage::new(80, 24, script);
    let text = format!("{}zenith", "harmless words ".repeat(40));
    let task = json!({ "type": "task", "state": "open", "text": text, "day": "2026-12-27" });
    let task = life_core::Change::create("entry", task.as_object().unwrap().clone());
    let reference = stage.store().commit(Author::Me, vec![task]).unwrap().remove(0);
    stage.press(&["c"]);
    (stage, reference)
}

#[test]
fn a_long_text_that_would_be_deleted_is_seen_to_its_end_before_it_goes() {
    let (stage, reference) = with_a_long_task(delete_the_long_task);
    stage.ask("Delete it");
    stage.wait_for_a_proposal();
    stage.must_show(&["more below", "Enter  down"]);
    while !stage.shows("zenith") {
        stage.press(&["enter"]);
        assert!(stage.store().record("entry", &reference).is_some(), "deleted before its end was seen");
    }
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert!(stage.store().record("entry", &reference).is_none());
}

#[test]
fn a_long_edit_shows_what_differs_and_one_key_shows_all_of_it() {
    for is_by_mouse in [false, true] {
        let (stage, _) = with_a_long_task(rename_the_long_task);
        stage.ask("Rename it");
        stage.wait_for_a_proposal();
        stage.must_show(&["zenith →", "at ten", "Tab  whole text", "Enter  save"]);
        if is_by_mouse {
            stage.click_on("Tab  whole");
        } else {
            stage.press(&["tab"]);
        }
        stage.must_show(&["more below", "Enter  down", "Tab  short text"]);
    }
}

#[test]
fn a_list_that_does_not_fit_is_saved_only_after_its_last_line_was_on_the_screen() {
    for is_by_mouse in [false, true] {
        let stage = Stage::new(80, 24, many_notes_and_an_expense);
        let before = stage.count("transaction");
        stage.press(&["c"]);
        stage.ask("Many things");
        stage.wait_for_a_proposal();
        stage.must_show(&["new expense   900 USD", "more below", "Enter  down"]);
        assert!(!stage.shows("Task number 14"));
        for _ in 0..2 {
            stage.app.press("enter");
            stage.app.press("enter");
            stage.app.idle(Duration::from_millis(60));
        }
        assert_eq!(stage.count("transaction"), before);
        stage.settle();
        while !stage.shows("Task number 14") {
            stage.save_by(is_by_mouse, "Enter  down");
            assert_eq!(stage.count("transaction"), before);
        }
        stage.must_show(&["Enter  save"]);
        stage.save_by(is_by_mouse, "Enter  save");
        stage.wait_for_the_end();
        assert_eq!(stage.count("transaction"), before + 1);
    }
}

#[test]
fn a_jump_to_the_end_of_the_card_is_not_taken_for_reading() {
    let stage = Stage::new(80, 24, very_many_notes_and_an_expense);
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.ask("Many things");
    stage.wait_for_a_proposal();
    let frame = stage.app.text();
    let of_the_card =
        |(_, line): &(usize, &str)| line.contains('█') || line.contains('▄') || line.contains('▀');
    let (top, line) = frame.lines().enumerate().find(of_the_card).unwrap();
    let column = line.chars().position(|letter| "█▄▀".contains(letter)).unwrap() as u16;
    stage.app.drag((column, top as u16), (column, top as u16 + 12));
    stage.settle();
    stage.must_show(&["Task number 40", "Enter  to the unread"]);
    stage.press(&["enter"]);
    assert_eq!(stage.count("transaction"), before);
    assert!(!stage.shows("Task number 40"));
}

#[test]
fn a_card_of_one_visible_row_can_still_be_read_to_its_end() {
    for height in [6, 7, 8] {
        let stage = Stage::new(80, 24, many_notes_and_an_expense);
        let before = stage.count("transaction");
        stage.press(&["c"]);
        stage.ask("Many things");
        stage.wait_for_a_proposal();
        stage.app.resize(80, height);
        stage.settle();
        for _ in 0..40 {
            stage.press(&["enter"]);
        }
        assert_eq!(stage.count("transaction"), before + 1, "{}", stage.app.text());
    }
}

fn somebody_waits_for_the_lock(inode: u64) -> bool {
    let locks = std::fs::read_to_string("/proc/locks").unwrap();
    locks.lines().any(|line| line.contains("->") && line.contains(&format!(":{inode} ")))
}

fn end_before_the_own_call_has_ended(text: &str, voice: &mut Voice) {
    if text.ends_with("first") {
        let nowhere = Location { root: PathBuf::from("/nowhere"), device: "desktop".to_owned() };
        let tools = std::mem::replace(&mut voice.tools, Tools::at(nowhere));
        let mut open_call = UnixStream::connect(variable(&voice.server, DESK_VARIABLE)).unwrap();
        writeln!(open_call, "\"begins\"").unwrap();
        let mut begun = String::new();
        BufReader::new(&open_call).read_line(&mut begun).unwrap();
        assert_ne!(begun.trim(), "null");
        let log = PathBuf::from(variable(&voice.server, "LIFE_DIR")).join("events/desktop/.lock");
        let inode = std::fs::metadata(&log).unwrap().ino();
        thread::spawn(move || {
            let _ = tools.call("add", &json!({ "lines": ["Buy milk"] }));
            let _until_the_log_is_free = locked(&log).unwrap();
            drop(open_call);
        });
        while !somebody_waits_for_the_lock(inode) {
            thread::sleep(Duration::from_millis(1));
        }
        voice.say("calling");
        voice.wait_to_be_stopped();
    } else {
        voice.add("Water the plants");
    }
}

#[test]
fn a_late_call_of_a_stopped_request_never_saves_under_the_next_one() {
    let stage = Stage::new(150, 44, end_before_the_own_call_has_ended);
    let before = stage.count("entry");
    let busy = locked(&stage.folder.path().join("data/events/desktop/.lock")).unwrap();
    stage.press(&["c"]);
    stage.ask("first");
    stage.wait("the first words", || stage.app.text().contains("calling"));
    stage.press(&["ctrl+c"]);
    stage.wait("the end of the first", || stage.app.text().contains("Stopped"));
    stage.ask("second");
    assert_eq!(stage.sent("session/prompt").len(), 1, "the next one began beside an open call");
    drop(busy);
    stage.wait("the second save", || stage.app.text().contains("new task"));
    stage.wait_for_the_end();
    assert_eq!(stage.count("entry"), before + 1);
}

#[test]
fn a_call_that_hangs_for_ever_holds_the_next_request_only_for_seconds() {
    let stage = Stage::new(150, 44, end_before_the_own_call_has_ended);
    let before = stage.count("entry");
    let busy = locked(&stage.folder.path().join("data/events/desktop/.lock")).unwrap();
    stage.press(&["c"]);
    stage.ask("first");
    stage.wait("the first words", || stage.app.text().contains("calling"));
    stage.press(&["ctrl+c"]);
    stage.wait("the end of the first", || stage.app.text().contains("Stopped"));
    stage.ask("second");
    assert_eq!(stage.sent("session/prompt").len(), 1);
    stage.app.idle(Duration::from_secs(4));
    stage.wait("the second prompt", || stage.sent("session/prompt").len() == 2);
    drop(busy);
    stage.wait("the second save", || stage.app.text().contains("new task"));
    stage.wait_for_the_end();
    assert_eq!(stage.count("entry"), before + 1, "the call of the first was saved under the second");
}

fn never_stop(text: &str, voice: &mut Voice) {
    if text.ends_with("first") {
        voice.say("I do not listen");
        loop {
            thread::sleep(Duration::from_secs(1));
        }
    }
    voice.say("I am back");
}

#[test]
fn an_agent_that_does_not_stop_is_closed_and_the_next_message_starts_it_again() {
    for is_pressed_twice in [false, true] {
        let stage = Stage::new(150, 44, never_stop);
        stage.press(&["c"]);
        stage.ask("first");
        stage.wait("the first words", || stage.app.text().contains("I do not listen"));
        stage.press(&["ctrl+c"]);
        stage.must_show(&["stopping"]);
        stage.ask("second");
        assert!(stage.ui.is_assistant_busy());
        if is_pressed_twice {
            stage.press(&["ctrl+c"]);
        } else {
            stage.app.idle(Duration::from_secs(5));
        }
        stage.must_show(&[
            "Claude Code did not stop, so Life closed it",
            "What was not sent is in the line again",
        ]);
        assert!(!stage.ui.is_assistant_busy());
        assert_eq!(stage.ui.asked_text(), "second");
        stage.press(&["enter"]);
        stage.wait_for_the_end();
        stage.must_show(&["I am back"]);
        assert_eq!(stage.started.borrow().len(), 2);
    }
}

#[test]
fn a_silent_agent_is_told_once_with_what_to_do() {
    let stage = Stage::new(150, 44, never_end);
    stage.press(&["c"]);
    stage.ask("Think forever");
    stage.wait("the first words", || stage.app.text().contains("Thinking about it"));
    stage.app.idle(Duration::from_secs(50));
    assert!(!stage.shows("has said nothing for a minute"));
    stage.app.idle(Duration::from_secs(150));
    assert_eq!(stage.app.text().matches("has said nothing for a minute").count(), 1);
    stage.must_show(&["press Ctrl+C"]);
    stage.press(&["ctrl+c"]);
    stage.wait_for_the_end();
}

#[test]
fn stopping_gives_back_every_message_that_waited() {
    let stage = Stage::new(150, 44, never_end);
    stage.press(&["c"]);
    stage.ask("slow first");
    stage.wait("the first words", || stage.app.text().contains("Thinking about it"));
    for text in ["second precious words", "third precious words"] {
        stage.ask(text);
    }
    stage.app.type_text("fou");
    stage.press(&["ctrl+c"]);
    stage.wait_for_the_end();
    assert_eq!(stage.ui.asked_text(), "second precious words\nthird precious words\nfou");
    stage.must_show(&["What was not sent is in the line again", "Stopped"]);
    assert_eq!(stage.sent("session/prompt").len(), 1);
}

#[test]
fn a_new_talk_and_another_agent_give_back_every_message_that_waited() {
    for order in ["/new", "/agent opencode"] {
        let stage = Stage::new(150, 44, never_end);
        stage.press(&["c"]);
        stage.ask("slow first");
        stage.wait("the first words", || stage.app.text().contains("Thinking about it"));
        for text in ["second precious words", "third precious words", order] {
            stage.ask(text);
        }
        assert_eq!(stage.ui.asked_text(), "second precious words\nthird precious words", "{order}");
        stage.must_show(&["What was not sent is in the line again"]);
    }
}

#[test]
fn what_a_local_model_heard_is_not_told_to_another_model_of_the_same_program() {
    let folder = filled_folder();
    let stage = Stage::of_the_person(echo, folder);
    stage.press(&["c"]);
    for (order, text) in [("/agent opencode", "my secret"), ("/model deep", "Hi")] {
        stage.ask(order);
        stage.ask(text);
        stage.wait_for_the_end();
    }
    let Stage { folder, ui, app, .. } = stage;
    drop((ui, app));
    let tomorrow = Stage::of_the_person(echo, folder);
    tomorrow.press(&["c"]);
    tomorrow.ask("And now?");
    tomorrow.wait_for_the_end();
    let prompt = tomorrow.last_prompt();
    assert!(prompt.contains("They said: Hi") && !prompt.contains("my secret"), "{prompt}");
}

#[test]
fn a_running_answer_can_be_stopped() {
    let stage = Stage::new(150, 44, never_end);
    stage.press(&["c"]);
    stage.ask("Think forever");
    stage.wait("the first words", || stage.app.text().contains("Thinking about it"));
    stage.must_show(&["Ctrl+C  stop"]);
    stage.press(&["ctrl+c"]);
    stage.wait_for_the_end();
    stage.must_show(&["Stopped"]);
    assert_eq!(stage.sent("session/cancel").len(), 1);
}

#[test]
fn an_agent_that_goes_on_after_it_was_stopped_saves_nothing() {
    let stage = Stage::new(150, 44, |_, voice| {
        voice.add("Water the plants");
        voice.wait_to_be_stopped();
        voice.add("Buy milk");
        voice.add("coffee 4 usd");
    });
    let before = (stage.count("entry"), stage.count("transaction"));
    stage.press(&["c"]);
    stage.ask("Three things");
    stage.wait("the first save", || stage.app.text().contains("new task"));
    stage.press(&["ctrl+c"]);
    stage.wait_for_the_end();
    assert_eq!((stage.count("entry"), stage.count("transaction")), (before.0 + 1, before.1));
    assert!(stage.ui.proposal().is_none());
    stage.must_show(&["The person stopped this request"]);
}

fn requests_in_the_log(stage: &Stage) -> Vec<String> {
    let folder = stage.folder.path().join("data/events/desktop");
    let logs = std::fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path());
    let logs = logs.filter(|path| path.extension().is_some_and(|extension| extension == "jsonl"));
    let text: String = logs.map(|path| std::fs::read_to_string(path).unwrap()).collect();
    let lines = text.lines().map(|line| serde_json::from_str::<Value>(line).unwrap());
    lines.filter_map(|line| Some(line["origin"]["said"].as_str()?.to_owned())).collect()
}

#[test]
fn what_was_saved_at_once_and_what_was_approved_go_back_as_one_request() {
    let stage = Stage::new(150, 44, |_, voice| {
        voice.add("Water the plants");
        voice.add("coffee 4 usd");
    });
    let before = (stage.count("entry"), stage.count("transaction"));
    stage.press(&["c"]);
    for _ in 0..2 {
        stage.ask("Plants and a coffee");
        stage.wait_for_a_proposal();
        stage.press(&["enter"]);
        stage.wait_for_the_end();
    }
    let said = requests_in_the_log(&stage);
    assert!(said.len() == 4 && said[0] == said[1] && said[2] == said[3] && said[1] != said[2], "{said:?}");
    assert_eq!(stage.store().undo_said(&said[3]).unwrap().told(), "Taken back: all 2");
    assert_eq!((stage.count("entry"), stage.count("transaction")), (before.0 + 1, before.1 + 1));
    stage.store().undo_said(&said[0]).unwrap();
    assert_eq!((stage.count("entry"), stage.count("transaction")), before);
}

#[test]
fn a_message_written_during_an_answer_is_sent_after_it() {
    let stage = Stage::new(150, 44, |text, voice| {
        if text.contains("first") {
            voice.wait_to_be_stopped();
        } else {
            voice.say("second heard");
        }
    });
    stage.press(&["c"]);
    stage.ask("first");
    stage.wait("the first question", || !stage.sent("session/prompt").is_empty());
    stage.ask("next one");
    assert_eq!(stage.sent("session/prompt").len(), 1);
    stage.heard.lock().unwrap().clear();
    stage.press(&["ctrl+c"]);
    stage.wait_for_the_end();
    assert_eq!(stage.sent("session/prompt").len(), 0);
    stage.ask("later one");
    stage.wait_for_the_end();
    stage.must_show(&["second heard"]);
}

fn wait_for_the_task_in_the_message(text: &str, voice: &mut Voice) {
    let task = text.rsplit("until ").next().unwrap();
    voice.wait_for_a_task(task);
    voice.say(&format!("heard {task}"));
}

fn save(stage: &Stage, text: &str) {
    let task = life_core::fields! { "type": "task", "text": text, "state": "open" };
    stage.store().commit(Author::Me, vec![life_core::Change::create("entry", task)]).unwrap();
}

#[test]
fn messages_written_during_an_answer_wait_and_go_one_by_one() {
    let stage = Stage::new(150, 44, wait_for_the_task_in_the_message);
    stage.press(&["c"]);
    for text in ["until apples", "until pears", "until plums"] {
        stage.ask(text);
    }
    stage.wait("the first prompt", || stage.sent("session/prompt").len() == 1);
    stage.must_show(&["› until apples", "› until pears  waits", "› until plums  waits"]);
    save(&stage, "apples");
    stage.wait("the second prompt", || stage.sent("session/prompt").len() == 2);
    stage.must_show(&["heard apples", "› until pears", "› until plums  waits"]);
    assert!(stage.last_prompt().ends_with("until pears") && !stage.last_prompt().contains("plums"));
    save(&stage, "pears");
    save(&stage, "plums");
    stage.wait_for_the_end();
    let frame = stage.app.text();
    let at = |text: &str| frame.find(text).unwrap_or_else(|| panic!("no {text} in\n{frame}"));
    assert!(at("until pears") < at("heard pears") && at("heard pears") < at("until plums"));
    assert_eq!(stage.sent("session/prompt").len(), 3);
}

#[test]
fn a_request_that_fails_lets_the_next_one_go_on() {
    let stage = Stage::new(150, 44, |text, voice| {
        if text.ends_with("first") {
            voice.wait_for_a_task("apples");
            voice.problem = Some("the service is busy");
        } else {
            voice.say("second heard");
        }
    });
    stage.press(&["c"]);
    stage.ask("first");
    stage.ask("second");
    save(&stage, "apples");
    stage.wait("the second answer", || stage.app.text().contains("second heard"));
    stage.must_show(&["the service is busy", "› second"]);
}

#[test]
fn what_never_reached_the_assistant_comes_back_into_the_line() {
    let folder = filled_folder();
    std::fs::write(folder.path().join(NOT_INSTALLED), "").unwrap();
    let stage = Stage::of_the_person(echo, folder);
    stage.press(&["c"]);
    stage.ask("Move this to Friday");
    stage.must_show(&["Claude Code is not installed", "What was not sent is in the line again"]);
    assert_eq!(stage.ui.asked_text(), "Move this to Friday");
    std::fs::remove_file(stage.folder.path().join(NOT_INSTALLED)).unwrap();
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    stage.must_show(&["Hello from the agent"]);
    assert_eq!(stage.ui.asked_text(), "");
}

#[test]
fn when_the_agent_leaves_all_that_has_no_answer_comes_back_into_the_line() {
    let stage = Stage::new(150, 44, |_, voice| {
        voice.wait_for_a_task("apples");
        voice.writer.shutdown(std::net::Shutdown::Both).unwrap();
    });
    stage.press(&["c"]);
    stage.ask("first");
    stage.ask("second");
    stage.app.type_text("thi");
    save(&stage, "apples");
    stage.wait_for_the_end();
    assert_eq!(stage.ui.asked_text(), "first\nsecond\nthi");
}

const BEFORE: &str = "[What was said before";

#[test]
fn tomorrow_the_assistant_still_knows_the_last_talk_until_it_is_forgotten() {
    let today = Stage::of_the_person(remind, filled_folder());
    today.press(&["c"]);
    today.ask("Remind me about the plants");
    today.wait_for_the_end();
    assert!(!today.last_prompt().contains(BEFORE));
    let Stage { folder, ui, app, .. } = today;
    drop((ui, app));
    let tomorrow = Stage::of_the_person(echo, folder);
    tomorrow.press(&["c"]);
    tomorrow.ask("Move it to Friday");
    tomorrow.wait_for_the_end();
    let prompt = tomorrow.last_prompt();
    for told in
        [BEFORE, "They said: Remind me about the plants", "Life saved then: New task: Water the plants"]
    {
        assert!(prompt.contains(told), "no {told} in {prompt}");
    }
    assert!(!tomorrow.shows(BEFORE));
    tomorrow.ask("/agent opencode");
    tomorrow.ask("Hi");
    tomorrow.wait_for_the_end();
    assert!(!tomorrow.last_prompt().contains(BEFORE), "another assistant is told nothing");
    tomorrow.ask("/agent claude");
    tomorrow.ask("/new");
    tomorrow.ask("Hi");
    tomorrow.wait_for_the_end();
    assert!(!tomorrow.last_prompt().contains(BEFORE));
    let kept = std::fs::read_to_string(tomorrow.folder.path().join("state/assistant/talk.jsonl")).unwrap();
    assert!(!kept.contains("plants"), "{kept}");
}

#[test]
fn the_example_keeps_no_talk() {
    let stage = Stage::new(150, 44, echo);
    stage.press(&["c"]);
    stage.ask("Hi");
    stage.wait_for_the_end();
    assert!(!stage.folder.path().join("state/assistant").exists());
}

#[test]
fn commands_are_offered_and_choose_the_model_and_the_agent() {
    let stage = Stage::new(150, 44, echo);
    stage.press(&["c", "/"]);
    stage.must_show(&["/morning", "/week", "/new", "/agent", "/model"]);
    stage.press(&["ctrl+c"]);
    stage.ask("Hi");
    stage.wait_for_the_end();
    stage.app.type_text("/model de");
    stage.settle();
    stage.must_show(&["Deep one"]);
    stage.press(&["tab", "enter"]);
    stage.wait("the new model", || !stage.sent("session/set_config_option").is_empty());
    stage.wait("its name", || stage.app.text().contains("Deep one"));
    stage.ask("/agent opencode");
    stage.must_show(&["OpenCode"]);
    stage.ask("Hi");
    stage.wait_for_the_end();
    assert_eq!(*stage.started.borrow(), [Agent::Claude, Agent::OpenCode]);
    stage.ask("/agent claude");
    stage.ask("Hi");
    stage.wait("the remembered model", || stage.sent("session/set_config_option").len() == 2);
}

#[test]
fn a_ready_made_helper_shows_its_name_and_sends_the_full_request() {
    let stage = Stage::new(150, 44, echo);
    stage.press(&["c"]);
    stage.ask("/morning");
    stage.wait_for_the_end();
    stage.must_show(&["› /morning"]);
    assert!(stage.last_prompt().contains("Help me plan today"));
    assert!(!stage.shows("Help me plan today"));
    stage.ask("/dance");
    stage.must_show(&["No such command"]);
    assert_eq!(stage.sent("session/prompt").len(), 1);
}

#[test]
fn an_agent_that_leaves_is_started_again_by_the_next_message() {
    let stage = Stage::new(150, 44, |text, voice| {
        if text.ends_with("please leave") {
            voice.writer.shutdown(std::net::Shutdown::Both).unwrap();
        } else {
            voice.say("I am back");
        }
    });
    stage.press(&["c"]);
    stage.ask("please leave");
    stage.wait_for_the_end();
    stage.must_show(&["Claude Code stopped"]);
    stage.ask("Hello?");
    stage.wait("the new answer", || stage.app.text().contains("I am back"));
    assert_eq!(stage.started.borrow().len(), 2);
}

#[test]
fn the_explanation_of_a_page_goes_along_once_in_a_conversation() {
    const EXPLAINED: &str = "[Life explains this page]";
    let stage = Stage::new(150, 44, echo);
    let is_explained_on = |page: Page| {
        stage.ui.perform(Act::Go(page));
        stage.press(&["c"]);
        stage.ask("Hi");
        stage.wait_for_the_end();
        let prompt = stage.last_prompt();
        stage.press(&["escape"]);
        prompt.contains(EXPLAINED)
    };
    let told = [Page::Cockpit, Page::Money, Page::Money, Page::Projects, Page::Money].map(is_explained_on);
    assert_eq!(told, [false, true, false, true, false]);
    stage.press(&["c"]);
    stage.ask("/new");
    stage.press(&["escape"]);
    assert!(is_explained_on(Page::Money));
}

#[test]
fn must_1_the_agent_is_never_told_the_place_of_the_person() {
    let stage = Stage::new(150, 44, echo);
    stage.press(&["z"]);
    stage.app.type_text("-6.16 39.19");
    stage.press(&["enter", "z"]);
    stage.must_show(&["6.2 S 39.2 E"]);
    for command in ["When is the golden hour here?", "/morning"] {
        stage.press(&["c"]);
        stage.ask(command);
        stage.wait_for_the_end();
        stage.press(&["escape"]);
    }
    let heard = format!("{:?}", stage.heard.lock().unwrap());
    assert!(heard.contains("golden hour here"));
    for sign in ["39.2", "39.19", "6.2 S", "place.json"] {
        assert!(!heard.contains(sign), "{sign} in {heard}");
    }
}
