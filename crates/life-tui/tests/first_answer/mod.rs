use super::daemon::Daemon;
use super::speaking::wait_out_the_voice;
use super::*;
use opentui::input::{Event, KeyCode, KeyEvent, KeyEventKind};

const FOUND: [Agent; 2] = [Agent::OpenCode, Agent::Local];

fn nobody_chosen(width: u16, height: u16, found: &'static [Agent]) -> Stage {
    let folder = filled_folder();
    std::fs::write(folder.path().join(NOBODY_CHOSEN), "").unwrap();
    let stage = Stage::with_standing(width, height, echo, folder, move |agent| {
        if found.contains(&agent) {
            Standing::Ready("installed".to_owned())
        } else {
            Standing::Missing("not set up".to_owned())
        }
    });
    stage.press(&["c"]);
    stage.wait("the list", || stage.shows("goes to Anthropic, by plan or key"));
    stage
}

fn chosen(stage: &Stage) -> Option<Agent> {
    let preferences = Preferences::load(&stage.folder.path().join("state"));
    preferences.is_chosen().then(|| preferences.agent())
}

fn row_of(stage: &Stage, text: &str) -> usize {
    stage.app.text().lines().position(|line| line.contains(text)).unwrap()
}

#[test]
fn the_first_opening_asks_who_should_answer_with_the_found_ones_first() {
    for (width, height) in [(150, 44), (80, 24), (60, 17)] {
        let stage = nobody_chosen(width, height, &FOUND);
        stage.must_show(&[
            "Who should answer?",
            "hange it later in Settings",
            "✓ OpenCode     goes to the service chosen in it",
            "✓ Local model  stays here, unless a cloud model",
            "  Claude Code  goes to Anthropic, by plan or key",
            "  Claude API   goes to Anthropic, you pay by use",
            "  Other API    goes to its service, free or paid",
            "nobody answers yet",
            "Enter  choose OpenCode",
        ]);
        assert!(row_of(&stage, "✓ Local model") < row_of(&stage, "Claude Code  goes"));
        assert!(!stage.shows("Try"));
        assert!(stage.started.borrow().is_empty() && chosen(&stage).is_none());
    }
}

#[test]
fn a_chosen_program_is_remembered_and_starts_only_with_the_first_request() {
    let stage = nobody_chosen(150, 44, &[Agent::Claude, Agent::OpenCode]);
    stage.press(&["down", "up", "down", "enter"]);
    assert_eq!(chosen(&stage), Some(Agent::OpenCode));
    assert!(!stage.shows("Who should answer?"));
    stage.must_show(&["OpenCode, goes to the service chosen in it", "Try"]);
    assert!(stage.started.borrow().is_empty());
    stage.ask("Hi there");
    stage.wait_for_the_end();
    assert_eq!(*stage.started.borrow(), [Agent::OpenCode]);
    stage.must_show(&["Hello from the agent"]);
}

#[test]
fn the_choice_names_the_address_and_the_cloud_model_that_were_set_before() {
    for (address, model, wanted) in [
        ("192.168.1.5:11434", "llama:8b", "goes to 192.168.1.5:11434"),
        ("localhost:11434", "big:cloud", "goes to Ollama's cloud"),
    ] {
        let folder = filled_folder();
        std::fs::write(folder.path().join(NOBODY_CHOSEN), "").unwrap();
        let mut preferences = Preferences::default();
        preferences.prefer_address(Agent::Local, address);
        preferences.prefer_model(Agent::Local, model);
        preferences.save(&folder.path().join("state")).unwrap();
        let stage = Stage::open(60, 17, echo, folder, true);
        stage.press(&["c"]);
        stage.wait("the list", || stage.shows(&format!("Local model  {wanted}")));
    }
}

#[test]
fn a_click_chooses_who_answers() {
    let stage = nobody_chosen(80, 24, &[Agent::Claude, Agent::OpenCode]);
    stage.click_on("OpenCode     goes");
    assert_eq!(chosen(&stage), Some(Agent::OpenCode));
}

#[test]
fn a_plain_line_is_saved_before_anybody_is_chosen() {
    let stage = nobody_chosen(150, 44, &[]);
    let before = stage.count("transaction");
    stage.app.type_text("coffee 4.50 #food");
    stage.settle();
    stage.must_show(&["Life understood"]);
    assert!(!stage.shows("Who should answer?"));
    stage.press(&["enter"]);
    assert_eq!(stage.count("transaction"), before + 1);
    assert!(stage.started.borrow().is_empty() && chosen(&stage).is_none());
    stage.press(&["ctrl+z"]);
    assert_eq!(stage.count("transaction"), before);
}

#[test]
fn a_request_before_the_choice_waits_in_the_line_and_goes_with_the_choice() {
    for request in ["What is next?", "Что дальше?", "/morning"] {
        let stage = nobody_chosen(150, 44, &[Agent::Claude]);
        stage.ask(request);
        assert_eq!(stage.ui.asked_text(), request);
        stage.must_show(&["Who should answer?", "Enter  choose Claude Code and ask", "goes to Anthropic"]);
        assert!(stage.started.borrow().is_empty() && stage.heard.lock().unwrap().is_empty());
        stage.press(&["enter"]);
        assert_eq!(chosen(&stage), Some(Agent::Claude));
        stage.wait_for_the_end();
        assert_eq!(*stage.started.borrow(), [Agent::Claude]);
        assert_eq!(stage.sent("session/prompt").len(), 1, "{request}");
        assert!(stage.ui.asked_text().is_empty());
    }
}

#[test]
fn a_choice_that_asks_nothing_sends_nothing() {
    let stage = nobody_chosen(150, 44, &[Agent::Claude]);
    stage.ask("/model");
    stage.must_show(&["Enter  choose Claude Code"]);
    assert!(!stage.shows("and ask"));
    stage.press(&["enter"]);
    assert_eq!((chosen(&stage), stage.ui.asked_text().as_str()), (Some(Agent::Claude), "/model"));
    let stage = nobody_chosen(150, 44, &[Agent::Claude]);
    stage.ask("What is next?");
    stage.press(&["down"]);
    stage.must_show(&["Enter  choose "]);
    assert!(!stage.shows("and ask"), "what is not set up has to be connected first");
    stage.press(&["up"]);
    stage.app.type_text("?");
    stage.press(&["ctrl+u", "enter"]);
    assert_eq!(chosen(&stage), Some(Agent::Claude));
    assert!(stage.started.borrow().is_empty() && stage.sent("session/prompt").is_empty());
}

#[test]
fn a_choice_that_sends_says_before_that_the_note_goes_along() {
    for size in [(150, 44), (80, 24), (60, 17)] {
        let stage = nobody_chosen(size.0, size.1, &[Agent::Claude]);
        stage.ask("/about");
        stage.app.type_text("I work in the mornings");
        stage.press(&["escape"]);
        assert!(!stage.shows("Each request has your note"));
        stage.ask("What is next?");
        stage.must_show(&["Each request has your note", "choose Claude Code and ask"]);
    }
}

#[test]
fn the_other_way_of_an_understood_line_asks_who_should_answer_too() {
    let stage = nobody_chosen(150, 44, &[Agent::Claude]);
    stage.app.type_text("coffee 4.50 #food");
    stage.press(&["tab"]);
    stage.must_show(&["Who should answer?", "choose Claude Code and ask"]);
    assert!(stage.started.borrow().is_empty());
    let before = stage.count("transaction");
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert_eq!((stage.sent("session/prompt").len(), stage.count("transaction")), (1, before));
}

#[test]
fn with_nothing_found_it_says_so_and_a_choice_shows_what_is_needed_and_leads_back() {
    for (width, height) in [(150, 44), (60, 17)] {
        let stage = nobody_chosen(width, height, &[]);
        stage.must_show(&["one to see what it needs", "Enter  choose Claude Code", "coffee 4.50 #food"]);
        stage.press(&["down", "down", "enter"]);
        assert!(!stage.ui.is_window_open());
        stage.must_show(&["Settings", "Claude API", "paste your key"]);
        assert!(chosen(&stage).is_none() && stage.started.borrow().is_empty());
        stage.press(&["escape", "escape"]);
        assert!(stage.ui.is_window_open());
        stage.must_show(&["Who should answer?"]);
    }
}

#[test]
fn a_service_connected_on_the_way_leads_back_to_the_window() {
    let stage = nobody_chosen(150, 44, &FOUND);
    stage.app.type_text("What is next?");
    stage.press(&["enter", "down"]);
    stage.settle();
    stage.press(&["enter"]);
    stage.must_show(&["Address"]);
    stage.press(&["enter"]);
    stage.wait("the models", || stage.shows("Which model should answer?"));
    stage.press(&["enter"]);
    assert_eq!(chosen(&stage), Some(Agent::Local));
    assert!(stage.ui.is_window_open() && stage.ui.sheet().is_none());
    assert_eq!(stage.ui.asked_text(), "What is next?");
}

#[test]
fn a_look_that_takes_long_does_not_hold_the_choice_up_and_moves_nothing_later() {
    let folder = filled_folder();
    std::fs::write(folder.path().join(NOBODY_CHOSEN), "").unwrap();
    let (let_go, held) = std::sync::mpsc::channel::<()>();
    let held = Mutex::new(held);
    let stage = Stage::with_standing(150, 44, echo, folder, move |agent| {
        if agent == Agent::Local {
            let _ = held.lock().unwrap().recv();
        }
        Standing::Ready("installed".to_owned())
    });
    stage.app.press("c");
    stage.app.idle(Duration::from_millis(300));
    stage.must_show(&["Looking at what is on this computer"]);
    stage.app.press("enter");
    assert!(chosen(&stage).is_none());
    stage.app.idle(Duration::from_secs(2));
    stage.must_show(&["✓ Claude Code", "  Local model"]);
    let before = row_of(&stage, "Local model");
    let_go.send(()).unwrap();
    stage.wait("the late answer", || stage.shows("✓ Local model"));
    assert_eq!(row_of(&stage, "Local model"), before);
}

#[test]
fn the_choice_says_that_what_is_typed_and_read_goes_there_and_why_one_has_a_check() {
    for (width, height) in [(150, 44), (80, 24), (60, 17)] {
        let stage = nobody_chosen(width, height, &FOUND);
        stage.must_show(&[
            "What you type, and what it reads to answer:",
            "› coffee 4.50 #food saves without an assistant",
            "Enter  choose OpenCode",
        ]);
        if width >= 80 {
            for (agent, standing) in [
                ("OpenCode", "installed"),
                ("Local model", "installed"),
                ("Claude Code", "not set up"),
                ("Claude API", "not set up"),
            ] {
                let shown = stage.app.text();
                let row = shown.lines().find(|line| {
                    line.contains(agent) && line.contains("goes to ")
                        || line.contains("✓ Local") && agent == "Local model"
                });
                assert!(row.unwrap().contains(standing), "{agent} {width}\n{shown}");
            }
        }
    }
}

#[test]
fn a_second_or_held_enter_does_not_choose_before_the_choice_could_be_read() {
    for is_held in [false, true] {
        let stage = nobody_chosen(150, 44, &[Agent::Claude]);
        stage.app.type_text("What is next?");
        stage.settle();
        stage.app.press("enter");
        for _ in 0..40 {
            stage.app.idle(Duration::from_millis(40));
            let kind = if is_held { KeyEventKind::Repeat } else { KeyEventKind::Press };
            stage.app.event(Event::Key(KeyEvent { kind, ..KeyEvent::from(KeyCode::Enter) }));
        }
        stage.must_show(&["choose Claude Code and ask"]);
        assert!(chosen(&stage).is_none() && stage.started.borrow().is_empty(), "{is_held}");
        stage.settle();
        stage.press(&["enter"]);
        stage.wait_for_the_end();
        assert_eq!(stage.sent("session/prompt").len(), 1);
    }
}

#[test]
fn an_enter_held_since_the_request_never_chooses_who_answers() {
    for until_it_repeats in [250, 600, 700] {
        let stage = nobody_chosen(150, 44, &[Agent::Claude]);
        stage.app.type_text("What is next?");
        stage.settle();
        stage.hold_enter(until_it_repeats, 60);
        assert!(chosen(&stage).is_none() && stage.started.borrow().is_empty(), "{until_it_repeats}");
        stage.press(&["enter"]);
        assert!(chosen(&stage).is_none(), "the pause was too short");
        stage.press(&["enter"]);
        assert_eq!(chosen(&stage), Some(Agent::Claude));
    }
}

#[test]
fn the_button_of_the_choice_acts_by_a_click_but_not_by_the_second_half_of_a_double_click() {
    for how in ["and ask", "Claude Code  goes"] {
        let stage = nobody_chosen(150, 44, &[Agent::Claude]);
        stage.app.type_text("What is next?");
        stage.settle();
        stage.app.press("enter");
        stage.click_on(how);
        assert!(chosen(&stage).is_none(), "{how}");
        stage.settle();
        stage.click_on(how);
        stage.wait_for_the_end();
        assert_eq!((chosen(&stage), stage.sent("session/prompt").len()), (Some(Agent::Claude), 1));
    }
}

#[test]
fn nobody_is_chosen_and_nothing_is_sent_while_a_dictation_arrives() {
    for state in ["recording", "transcribing", "just ended"] {
        for how in ["row", "button", "enter"] {
            let daemon = Daemon::ready();
            VOXTYPE.replace(Some(daemon.voxtype()));
            let stage = nobody_chosen(150, 44, &[Agent::Claude]);
            VOXTYPE.replace(None);
            stage.app.wait_until(Duration::from_millis(60), || false);
            stage.ask("What is next?");
            stage.app.idle(Duration::from_secs(1));
            stage.hears(&daemon, "recording");
            if state != "recording" {
                stage.hears(&daemon, "transcribing");
                stage.app.type_text(" Or after");
            }
            if state == "just ended" {
                daemon.becomes("idle");
                stage.app.wait_until(PATIENCE, || !stage.shows("Writing it down"));
            }
            let row = || stage.click_on("Claude Code  goes");
            match how {
                "row" => row(),
                "button" if state == "recording" => {}
                "button" => stage.click_on(" Enter "),
                _ => stage.app.press("enter"),
            }
            assert!(chosen(&stage).is_none() && stage.started.borrow().is_empty(), "{state} {how}");
            daemon.becomes("idle");
            thread::sleep(Duration::from_millis(60));
            wait_out_the_voice(&stage);
            assert!(stage.ui.asked_text().starts_with("What is next?"));
            assert!(stage.sent("session/prompt").is_empty());
        }
    }
}
