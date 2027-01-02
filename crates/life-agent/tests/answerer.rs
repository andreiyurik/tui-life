use jiff::civil::date;
use jiff::{SignedDuration, Timestamp, Zoned};
use life_agent::agent::{Agent, ToolServer};
use life_agent::answerer::{Answerer, Connects, News, Staying};
use life_agent::on_this_computer::OnThisComputer;
use life_agent::preferences::Preferences;
use life_agent::session::Link;
use life_core::location::Location;
use life_core::{Author, Change, Origin, Store, fields};
use life_tools::describe::before_and_after;
use life_tools::errands::shelf::{Errand, Shelf};
use life_tools::errands::{Agreed, Asked, CardState, Carried, Decision, Hold, Stage, new_id};
use life_tools::tools::Tools;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, sleep};
use std::time::{Duration, Instant};
use tempfile::TempDir;

const PHONE: &str = "phone";
const GOES: &str = "goes to Anthropic";
const PATIENCE: Duration = Duration::from_secs(15);

type Script = fn(&str, &mut Voice);

struct Voice {
    writer: UnixStream,
    tools: Tools,
    is_stopped: Arc<AtomicBool>,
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

    fn add(&mut self, line: &str) -> String {
        let told = self.tools.call("add", &json!({ "lines": [line] }));
        told.unwrap_or_else(|problem| problem)
    }
}

fn stand_in(server: &ToolServer, script: Script, heard: Arc<Mutex<Vec<String>>>) -> Link {
    let (near, far) = UnixStream::pair().unwrap();
    let is_stopped = Arc::new(AtomicBool::new(false));
    let mut writer = far.try_clone().unwrap();
    let server = server.clone();
    thread::spawn(move || {
        for line in BufReader::new(far).lines().map_while(Result::ok) {
            let message: Value = serde_json::from_str(&line).unwrap();
            let result = match message["method"].as_str().unwrap_or_default() {
                "initialize" => json!({ "protocolVersion": 1 }),
                "session/new" => json!({ "sessionId": "s1", "configOptions": [{
                    "id": "model", "category": "model", "currentValue": "deep", "_place": "127.0.0.1:11434",
                    "options": [{ "value": "deep", "name": "Deep one", "_cloud": true }]
                }] }),
                "session/cancel" => {
                    is_stopped.store(true, Ordering::SeqCst);
                    continue;
                }
                "session/prompt" => {
                    let mut voice = Voice {
                        writer: writer.try_clone().unwrap(),
                        tools: Tools::from_variables(&server.environment).unwrap(),
                        is_stopped: is_stopped.clone(),
                    };
                    let heard = heard.clone();
                    thread::spawn(move || {
                        let texts = message["params"]["prompt"].as_array().unwrap();
                        let text: Vec<&str> = texts.iter().filter_map(|part| part["text"].as_str()).collect();
                        let text = text.join("\n");
                        heard.lock().unwrap().push(text.clone());
                        script(&text, &mut voice);
                        let is_stopped = voice.is_stopped.load(Ordering::SeqCst);
                        let reason = if is_stopped { "cancelled" } else { "end_turn" };
                        let result = json!({ "stopReason": reason });
                        voice.write(&json!({ "jsonrpc": "2.0", "id": message["id"], "result": result }));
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

struct Laptop {
    folder: TempDir,
    script: Script,
    heard: Arc<Mutex<Vec<String>>>,
    news: Arc<Mutex<Vec<News>>>,
}

impl Laptop {
    fn with_nobody(script: Script) -> Self {
        let laptop =
            Self { folder: TempDir::new().unwrap(), script, heard: Arc::default(), news: Arc::default() };
        laptop.shelf().keep_to(&laptop.root()).unwrap();
        drop(laptop.store());
        laptop
    }

    fn new(script: Script) -> Self {
        let laptop = Self::with_nobody(script);
        laptop.prefer(Agent::ClaudeApi);
        laptop
    }

    fn prefer(&self, agent: Agent) {
        let mut preferences = Preferences::load(&self.state());
        preferences.prefer_agent(agent);
        preferences.save(&self.state()).unwrap();
    }

    fn root(&self) -> PathBuf {
        self.folder.path().join("life")
    }

    fn state(&self) -> PathBuf {
        self.folder.path().join("state")
    }

    fn shelf(&self) -> Shelf {
        Shelf::in_folder(self.folder.path().join("requests"))
    }

    fn store(&self) -> Store {
        Store::open(self.root(), "laptop").unwrap()
    }

    fn open(&self) -> Staying {
        let (script, heard) = (self.script, self.heard.clone());
        self.open_with(Arc::new(move |_, server| {
            Ok((stand_in(server, script, heard.clone()), json!({ "cwd": "/" })))
        }))
    }

    fn open_with(&self, connect: Connects) -> Staying {
        let news = self.news.clone();
        let answerer = Answerer {
            connect,
            shelf: self.shelf(),
            folder: self.state(),
            location: Location { root: self.root(), device: "laptop".to_owned() },
            program: PathBuf::from("life-tui"),
            clock: Zoned::now,
        };
        answerer.stay(move |told| news.lock().unwrap().push(told))
    }

    fn take(&self, carried: &Carried) {
        assert!(self.shelf().take(PHONE, carried).unwrap().is_empty());
    }

    fn ask_at(&self, words: &str, goes: &str, said_at: Zoned) -> String {
        let asked =
            Asked { id: new_id(), words: words.to_owned(), said_at, goes: goes.to_owned(), planned: None };
        let id = asked.id.clone();
        self.take(&Carried { asked: vec![asked], ..Carried::default() });
        id
    }

    fn ask(&self, words: &str) -> String {
        self.ask_at(words, GOES, Zoned::now())
    }

    fn errand(&self, id: &str) -> Errand {
        self.shelf().all().unwrap().into_iter().find(|errand| errand.asked.id == id).unwrap()
    }

    fn wait(&self, id: &str, what: &str, is_so: impl Fn(&Errand) -> bool) -> Errand {
        let began = Instant::now();
        loop {
            let errand = self.errand(id);
            if is_so(&errand) {
                return errand;
            }
            assert!(began.elapsed() < PATIENCE, "{what} never happened: {errand:?}");
            sleep(Duration::from_millis(20));
        }
    }

    fn wait_for(&self, id: &str, stage: Stage) -> Errand {
        self.wait(id, &format!("{stage:?}"), |errand| errand.stage == stage)
    }

    fn decide(&self, id: &str, card: &str, is_yes: bool) {
        let decision = Decision { id: id.to_owned(), card: card.to_owned(), is_yes, saw_whole: true };
        self.take(&Carried { decisions: vec![decision], ..Carried::default() });
    }

    fn ask_days_ago(&self, said: i64, came: fn() -> Timestamp) -> String {
        let asked = Asked {
            id: new_id(),
            words: "Pay for coffee".to_owned(),
            said_at: Zoned::now().checked_sub(SignedDuration::from_hours(24 * said)).unwrap(),
            goes: GOES.to_owned(),
            planned: None,
        };
        let id = asked.id.clone();
        let carried = Carried { asked: vec![asked], ..Carried::default() };
        assert!(self.shelf().with_clock(came).take(PHONE, &carried).unwrap().is_empty());
        id
    }

    fn put_a_card(&self, id: &str) -> String {
        let payment = fields! {
            "type": "expense", "text": "Coffee", "amount": "4.50", "currency": "USD", "category": "food",
            "day": "2027-01-02"
        };
        let changes = vec![Change::create("transaction", payment)];
        let shown = before_and_after(&changes, &self.store());
        let put = self.shelf().change(PHONE, id, |errand| {
            assert!(errand.ask(changes, shown));
            errand.stage = Stage::Done;
            errand.cards[0].fingerprint.clone()
        });
        put.unwrap().unwrap()
    }

    fn limit_to_five(&self) {
        let mut preferences = Preferences::load(&self.state());
        while preferences.from_the_phone_a_day() != 5 {
            preferences.take_the_next_limit_a_day();
        }
        preferences.save(&self.state()).unwrap();
    }

    fn prompts(&self) -> Vec<String> {
        self.heard.lock().unwrap().clone()
    }
}

fn adds_a_task(_: &str, voice: &mut Voice) {
    let told = voice.add("Call Anna tomorrow");
    voice.say(&told);
}

fn pays(_: &str, voice: &mut Voice) {
    let told = voice.add("coffee 4.50 usd #food");
    voice.say(&told);
}

fn waits_to_be_stopped(_: &str, voice: &mut Voice) {
    voice.say("Thinking");
    while !voice.is_stopped.load(Ordering::SeqCst) {
        sleep(Duration::from_millis(5));
    }
    voice.add("Written after the stop");
}

fn never_ends(_: &str, voice: &mut Voice) {
    voice.add("Half of it");
    loop {
        sleep(Duration::from_millis(50));
    }
}

#[test]
fn the_day_of_the_page_a_line_was_written_on_is_told_beside_its_words() {
    let desk = Laptop::new(adds_a_task);
    let _open = desk.open();
    let asked = Asked {
        id: new_id(),
        words: "Buy flowers".to_owned(),
        said_at: Zoned::now(),
        goes: GOES.to_owned(),
        planned: Some(date(2027, 1, 1)),
    };
    let id = asked.id.clone();
    desk.take(&Carried { asked: vec![asked], ..Carried::default() });
    desk.wait_for(&id, Stage::Done);
    let plain = desk.ask("Buy bread");
    desk.wait_for(&plain, Stage::Done);
    let prompts = desk.prompts();
    assert!(prompts[0].contains("on the page of Friday 2027-01-01") && prompts[0].ends_with("Buy flowers"));
    assert!(!prompts[1].contains("on the page of"), "{prompts:?}");
}

#[test]
fn tomorrow_counts_from_the_moment_and_place_of_speaking() {
    let laptop = Laptop::new(adds_a_task);
    let said_at = Zoned::now().checked_sub(SignedDuration::from_hours(72)).unwrap();
    let said_at = said_at.in_tz("Pacific/Kiritimati").unwrap();
    let _open = laptop.open();
    let id = laptop.ask_at("Remind me to call Anna tomorrow", GOES, said_at.clone());
    let errand = laptop.wait_for(&id, Stage::Done);
    let store = laptop.store();
    let record = store.records("entry").next().unwrap();
    assert_eq!(record.fields["day"].as_str().unwrap(), said_at.date().tomorrow().unwrap().to_string());
    assert_eq!((errand.saved.len(), errand.cards.len()), (1, 0));
    assert!(store.has_saved_for(&id));
    let prompt = laptop.prompts().remove(0);
    assert!(prompt.contains("Pacific/Kiritimati") && prompt.contains("answered later"), "{prompt}");
    assert!(prompt.ends_with("Remind me to call Anna tomorrow"));
}

#[test]
fn money_waits_for_the_yes_from_the_phone_and_the_assistant_does_not_wait_with_it() {
    let laptop = Laptop::new(pays);
    let _open = laptop.open();
    let (yes, no) = (laptop.ask("Coffee"), laptop.ask("Another coffee"));
    let first = laptop.wait_for(&yes, Stage::Done);
    let second = laptop.wait_for(&no, Stage::Done);
    assert!(first.text.contains("Nothing is saved yet"), "{}", first.text);
    assert_eq!(laptop.store().records("transaction").count(), 0);
    laptop.decide(&no, &first.cards[0].fingerprint, true);
    sleep(Duration::from_millis(600));
    assert_eq!(laptop.store().records("transaction").count(), 0);
    for _ in 0..3 {
        laptop.decide(&yes, &first.cards[0].fingerprint, true);
    }
    laptop.decide(&no, &second.cards[0].fingerprint, false);
    laptop.wait(&yes, "the save", |errand| errand.cards[0].state == CardState::Saved);
    laptop.wait(&no, "the refusal", |errand| errand.cards[0].state == CardState::Refused);
    let mut store = laptop.store();
    assert_eq!(store.records("transaction").count(), 1);
    assert!(store.undo_said(&yes).unwrap().stays.is_empty());
    assert_eq!(store.records("transaction").count(), 0);
}

#[test]
fn nothing_is_sent_before_somebody_is_chosen_and_the_place_is_agreed() {
    let laptop = Laptop::with_nobody(adds_a_task);
    let _open = laptop.open();
    let id = laptop.ask_at("Call Anna", "", Zoned::now());
    laptop.wait(&id, "the hold", |errand| errand.hold == Some(Hold::NobodyChosen));
    assert!(laptop.shelf().standing().who.is_none());
    laptop.prefer(Agent::ClaudeApi);
    let held = laptop.wait(&id, "the question", |errand| errand.hold == Some(Hold::GoesElsewhere));
    assert_eq!((held.goes.as_str(), laptop.prompts().len()), (GOES, 0));
    let agreed = Agreed { id: id.clone(), goes: GOES.to_owned() };
    laptop.take(&Carried { agreed: vec![agreed], ..Carried::default() });
    laptop.wait_for(&id, Stage::Done);
    assert_eq!(laptop.prompts().len(), 1);
}

#[test]
fn a_model_that_turns_out_to_run_in_a_cloud_is_asked_about_before_any_word_is_sent() {
    let laptop = Laptop::with_nobody(adds_a_task);
    laptop.prefer(Agent::Local);
    let _open = laptop.open();
    let planned = "stays on your laptop, unless a cloud model";
    let id = laptop.ask_at("Call Anna", planned, Zoned::now());
    let held = laptop.wait(&id, "the question", |errand| errand.hold == Some(Hold::GoesElsewhere));
    assert!(held.goes.contains("cloud") && held.goes != planned, "{}", held.goes);
    assert!(laptop.prompts().is_empty());
    laptop.take(&Carried { agreed: vec![Agreed { id: id.clone(), goes: held.goes }], ..Carried::default() });
    laptop.wait_for(&id, Stage::Done);
    assert_eq!(laptop.prompts().len(), 1);
}

#[test]
fn the_limit_of_the_day_holds_the_rest_until_it_is_raised() {
    let laptop = Laptop::new(|_, voice| voice.say("Hello"));
    let mut preferences = Preferences::load(&laptop.state());
    assert_eq!(preferences.from_the_phone_a_day(), 20);
    laptop.limit_to_five();
    preferences = Preferences::load(&laptop.state());
    let _open = laptop.open();
    let ids: Vec<String> = (0..6).map(|place| laptop.ask(&format!("Request {place}"))).collect();
    let held = ids.iter().filter(|id| {
        let errand = laptop.wait(id, "an end or a hold", |errand| {
            errand.stage == Stage::Done || errand.hold == Some(Hold::LimitOfTheDay)
        });
        errand.hold.is_some()
    });
    assert_eq!(held.count(), 1);
    let standing = laptop.shelf().standing();
    assert_eq!((standing.used_today, standing.most_a_day), (5, Some(5)));
    preferences.take_the_next_limit_a_day();
    preferences.save(&laptop.state()).unwrap();
    for id in &ids {
        laptop.wait_for(id, Stage::Done);
    }
}

#[test]
fn a_stop_from_the_phone_ends_the_work_and_nothing_is_saved_after_it() {
    let laptop = Laptop::new(waits_to_be_stopped);
    let _open = laptop.open();
    let id = laptop.ask("Plan my week");
    laptop.wait(&id, "the first words", |errand| errand.text == "Thinking");
    laptop.take(&Carried { stop: vec![id.clone()], ..Carried::default() });
    laptop.wait_for(&id, Stage::Stopped);
    sleep(Duration::from_millis(300));
    assert_eq!(laptop.store().records("entry").count(), 0);
}

#[test]
fn work_cut_off_by_closing_life_is_told_and_never_done_again_by_itself() {
    let laptop = Laptop::new(never_ends);
    let open = laptop.open();
    let id = laptop.ask("Two things");
    laptop.wait(&id, "the first half", |errand| errand.saved.len() == 1);
    drop(open);
    let errand = laptop.errand(&id);
    assert_eq!((errand.stage, errand.saved.len()), (Stage::CutOff, 1));
    assert!(!laptop.shelf().standing().is_open);

    laptop.shelf().change(PHONE, &id, |errand| errand.stage = Stage::Working).unwrap();
    let _open = laptop.open();
    laptop.wait_for(&id, Stage::CutOff);
    sleep(Duration::from_millis(500));
    assert_eq!((laptop.prompts().len(), laptop.store().records("entry").count()), (1, 1));
}

#[test]
fn of_two_open_windows_one_answers_and_the_other_takes_over() {
    let laptop = Laptop::new(adds_a_task);
    let (first, second) = (laptop.open(), laptop.open());
    for words in ["One", "Two", "Three"] {
        laptop.wait_for(&laptop.ask(words), Stage::Done);
    }
    assert_eq!(laptop.prompts().len(), 3);
    drop(first);
    laptop.wait_for(&laptop.ask("Four"), Stage::Done);
    drop(second);
    assert_eq!(laptop.prompts().len(), 4);
    let waiting = laptop.ask("Nobody is here");
    sleep(Duration::from_millis(500));
    assert_eq!(laptop.errand(&waiting).stage, Stage::Waiting);
}

#[test]
fn the_next_request_knows_the_one_before_it() {
    let laptop = Laptop::new(adds_a_task);
    let _open = laptop.open();
    laptop.wait_for(&laptop.ask("Remind me to call Anna"), Stage::Done);
    laptop.wait_for(&laptop.ask("Make it Friday"), Stage::Done);
    let prompts = laptop.prompts();
    assert!(!prompts[0].contains("Make it") && prompts[1].contains("Remind me to call Anna"), "{prompts:?}");
}

#[test]
fn a_window_on_another_folder_leaves_the_requests_alone() {
    let laptop = Laptop::new(adds_a_task);
    laptop.shelf().keep_to(&laptop.folder.path().join("another")).unwrap();
    let _open = laptop.open();
    let id = laptop.ask("Call Anna");
    sleep(Duration::from_millis(700));
    assert_eq!((laptop.errand(&id).stage, laptop.prompts().len()), (Stage::Waiting, 0));
    assert!(!laptop.shelf().standing().is_open);
}

#[test]
fn the_window_hears_what_is_done_for_the_phone() {
    let laptop = Laptop::new(adds_a_task);
    let _open = laptop.open();
    let id = laptop.ask("Call Anna tomorrow");
    laptop.wait_for(&id, Stage::Done);
    sleep(Duration::from_millis(100));
    let news = laptop.news.lock().unwrap();
    assert!(matches!(&news[..], [News::Began { .. }, News::Saved { .. }, News::Ended { .. }]), "{news:?}");
}

fn three_days_ago() -> Timestamp {
    Timestamp::now() - SignedDuration::from_hours(72)
}

#[test]
fn words_older_than_a_week_are_not_done_even_when_they_came_later() {
    let laptop = Laptop::new(adds_a_task);
    let id = laptop.ask_days_ago(8, three_days_ago);
    let _open = laptop.open();
    laptop.wait_for(&id, Stage::Gone);
    assert!(laptop.prompts().is_empty() && laptop.store().records("entry").count() == 0);
}

#[test]
fn a_yes_that_waited_longer_than_a_week_saves_nothing_and_says_so() {
    let laptop = Laptop::new(pays);
    let id = laptop.ask_days_ago(8, three_days_ago);
    let card = laptop.put_a_card(&id);
    laptop.shelf().change(PHONE, &id, |errand| errand.cards[0].decision = Some(true)).unwrap();
    laptop.decide(&id, &card, true);
    let _open = laptop.open();
    let errand = laptop.wait_for(&id, Stage::Gone);
    assert!(errand.problem.contains("yes"), "{errand:?}");
    assert_eq!(laptop.store().records("transaction").count(), 0);
}

#[test]
fn a_request_taken_back_after_the_yes_saves_nothing_when_life_opens() {
    let laptop = Laptop::new(pays);
    let id = laptop.ask("Coffee");
    let card = laptop.put_a_card(&id);
    laptop.decide(&id, &card, true);
    laptop.take(&Carried { stop: vec![id.clone()], ..Carried::default() });
    let _open = laptop.open();
    laptop.wait(&id, "the refusal", |errand| errand.cards[0].state == CardState::Refused);
    assert_eq!(laptop.store().records("transaction").count(), 0);
}

#[test]
fn the_window_hears_the_end_of_work_whose_phone_was_forgotten() {
    let laptop = Laptop::new(never_ends);
    let _open = laptop.open();
    let id = laptop.ask("Two things");
    laptop.wait(&id, "the first half", |errand| errand.saved.len() == 1);
    laptop.shelf().forget(PHONE).unwrap();
    let began = Instant::now();
    while !laptop.news.lock().unwrap().iter().any(|news| matches!(news, News::Ended { .. })) {
        assert!(began.elapsed() < PATIENCE, "the end was never told");
        sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_request_that_saved_something_once_is_not_done_again_after_pairing_anew() {
    let laptop = Laptop::new(adds_a_task);
    let asked = Asked {
        id: new_id(),
        words: "Call Anna".to_owned(),
        said_at: Zoned::now(),
        goes: GOES.to_owned(),
        planned: None,
    };
    let id = asked.id.clone();
    let task = Change::create("entry", fields! { "type": "task", "text": "Call Anna", "state": "open" });
    let origin = Origin::of("test").said_in(Some(&id));
    laptop.store().commit_from(Author::Llm, Some(origin), |_| Ok(vec![task])).unwrap();
    laptop.take(&Carried { asked: vec![asked], ..Carried::default() });
    let _open = laptop.open();
    let errand = laptop.wait_for(&id, Stage::CutOff);
    assert!(!errand.facts.is_empty() && laptop.prompts().is_empty());
    assert_eq!(laptop.store().records("entry").count(), 1);
}

#[test]
fn a_model_found_to_cost_money_keeps_to_the_limit_from_its_first_request() {
    let laptop = Laptop::with_nobody(|_, voice| voice.say("Hello"));
    laptop.prefer(Agent::Local);
    laptop.limit_to_five();
    let open = laptop.open();
    let first = laptop.ask_at("Hello", "", Zoned::now());
    let held = laptop.wait(&first, "the question", |errand| errand.hold == Some(Hold::GoesElsewhere));
    drop(open);
    laptop.take(&Carried { stop: vec![first], ..Carried::default() });
    for _ in 0..5 {
        let id = laptop.ask_at("Done before", &held.goes, Zoned::now());
        let begun = |errand: &mut Errand| {
            errand.stage = Stage::Done;
            errand.begun_on = Some(Zoned::now().date());
        };
        laptop.shelf().change(PHONE, &id, begun).unwrap();
    }
    let _open = laptop.open();
    let id = laptop.ask_at("One more", &held.goes, Zoned::now());
    laptop.wait(&id, "the limit", |errand| errand.hold == Some(Hold::LimitOfTheDay));
    assert!(laptop.prompts().is_empty());
}

#[test]
fn a_very_long_problem_is_shortened() {
    let laptop = Laptop::new(adds_a_task);
    let _open = laptop.open_with(Arc::new(|_, _| Err("no ".repeat(100_000))));
    let id = laptop.ask("Call Anna");
    let errand = laptop.wait_for(&id, Stage::Failed);
    assert!(errand.problem.starts_with("no no") && errand.problem.len() < 5_000);
}
