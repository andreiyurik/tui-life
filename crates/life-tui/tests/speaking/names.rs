use super::*;

const HEARD: &str = "Call Martha on Friday about 24 usd";
const MEANT: &str = "Call Marta on Friday about 24 usd";

fn after(words: &str, size: (u16, u16), script: Script) -> (Daemon, Stage) {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, size, script);
    stage.is_told(&daemon, words);
    (daemon, stage)
}

#[test]
fn a_name_heard_almost_right_becomes_the_one_in_life_and_tab_brings_back_what_was_heard() {
    for size in SIZES {
        let (daemon, stage) = after(HEARD, size, echo);
        assert_eq!(stage.ui.asked_text(), MEANT);
        stage.must_show(&["Tab  keep \"Martha\", as heard"]);
        stage.press(&["tab"]);
        assert_eq!(stage.ui.asked_text(), HEARD);
        assert!(!stage.shows("as heard"));
        stage.app.type_text(".");
        stage.press(&["ctrl+c"]);
        stage.is_told(&daemon, HEARD);
        assert_eq!(stage.ui.asked_text(), HEARD, "the person said already that it is right");
    }
}

#[test]
fn a_click_brings_back_what_was_heard_one_name_after_the_other() {
    let (_daemon, stage) = after("Martha called Martta and Martha", (130, 40), echo);
    assert_eq!(stage.ui.asked_text(), "Marta called Marta and Marta");
    stage.click_on("keep \"Martha\"");
    assert_eq!(stage.ui.asked_text(), "Martha called Marta and Marta");
    stage.click_on("keep \"Martta\"");
    assert_eq!(stage.ui.asked_text(), "Martha called Martta and Marta");
    stage.app.type_text(" came");
    assert_eq!(stage.ui.asked_text(), "Martha called Martta and Marta came");
    stage.press(&["tab"]);
    assert_eq!(stage.ui.asked_text(), "Martha called Martta and Martha came");
}

#[test]
fn another_name_stays_as_heard_and_tab_or_a_click_takes_the_one_from_life() {
    for size in SIZES {
        for is_by_mouse in [false, true] {
            let (_daemon, stage) = after("Call Marfa tomorrow 10:00 with Martha", size, echo);
            assert_eq!(stage.ui.asked_text(), "Call Marfa tomorrow 10:00 with Marta");
            stage.must_show(&["Tab  Marta, from your Life"]);
            if is_by_mouse {
                stage.click_on("Marta, from your Life");
            } else {
                stage.press(&["tab"]);
            }
            assert_eq!(stage.ui.asked_text(), "Call Marta tomorrow 10:00 with Marta");
            stage.must_show(&["Tab  keep \"Marfa\", as heard"]);
            stage.press(&["tab"]);
            assert_eq!(stage.ui.asked_text(), "Call Marfa tomorrow 10:00 with Marta");
            stage.must_show(&["Tab  keep \"Martha\", as heard"]);
            stage.press(&["tab"]);
            assert_eq!(stage.ui.asked_text(), "Call Marfa tomorrow 10:00 with Martha");
            assert!(!stage.shows("as heard") && !stage.shows("from your Life"));
        }
    }
}

#[test]
fn a_name_spoken_before_a_word_that_begins_with_the_same_letter_is_corrected_too() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (130, 40), echo);
    stage.press(&["c"]);
    stage.app.type_text("Call Mom");
    stage.press(&["left"; 3]);
    stage.app.idle(Duration::from_secs(1));
    stage.is_told(&daemon, "Martha ");
    assert_eq!(stage.ui.asked_text(), "Call Marta Mom");
}

#[test]
fn what_was_typed_by_hand_is_never_corrected_and_an_edited_name_is_no_longer_offered() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (130, 40), echo);
    stage.press(&["c"]);
    stage.app.type_text("Martha and");
    stage.app.idle(Duration::from_secs(1));
    stage.is_told(&daemon, "Martha");
    assert_eq!(stage.ui.asked_text(), "Martha and Marta");
    stage.press(&["backspace"]);
    assert!(!stage.shows("as heard"));
    stage.press(&["tab"]);
    assert_eq!(stage.ui.asked_text(), "Martha and Mart");
}

#[test]
fn tab_keeps_its_other_meanings_beside_a_corrected_name() {
    let (_daemon, stage) = after("Call Martha tomorrow 10:00", (130, 40), echo);
    assert_eq!(stage.ui.asked_text(), "Call Marta tomorrow 10:00");
    stage.must_show(&["Life understood", "Tab  ask the assistant", "Ctrl+T  keep \"Martha\""]);
    stage.press(&["ctrl+t"]);
    assert_eq!(stage.ui.asked_text(), "Call Martha tomorrow 10:00");
    stage.must_show(&["Tab  ask the assistant"]);
    stage.press(&["tab"]);
    stage.wait_for_the_end();
    assert_eq!(stage.sent("session/prompt").len(), 1);
    let (_daemon, stage) = after("Call Martha", (130, 40), echo);
    stage.app.type_text(" /");
    stage.press(&["ctrl+c"]);
    stage.app.type_text("/mor");
    stage.press(&["tab"]);
    assert!(stage.ui.asked_text().starts_with("/morning"));
}

#[test]
fn ctrl_d_adds_speech_to_the_line_on_both_layouts_and_by_a_click() {
    for how in ["ctrl+d", "ctrl+в", "click"] {
        let daemon = Daemon::ready();
        daemon.will_hear("and bread");
        let stage = beside(&daemon, (130, 40), echo);
        stage.press(&["c"]);
        stage.app.type_text("Buy milk for Anna");
        stage.press(&["left"; 9]);
        stage.app.idle(Duration::from_secs(1));
        stage.must_show(&["Ctrl+D  add more by voice"]);
        let begin =
            || if how == "click" { stage.click_on("add more by voice") } else { stage.app.press(how) };
        begin();
        assert!(stage.app.wait_until(PATIENCE, || stage.shows("● Listening")), "{how}");
        stage.app.idle(Duration::from_secs(1));
        if how == "click" {
            stage.click_on("Space  done");
        } else {
            stage.app.press(how);
            stage.app.idle(Duration::from_millis(150));
        }
        stage.becomes_the_line("Buy milk and bread for Anna");
        assert_eq!(daemon.asked(), ["record start", "record stop"]);
    }
}

#[test]
fn ctrl_d_is_held_to_speak_where_the_terminal_tells_when_it_is_let_go() {
    let daemon = Daemon::ready();
    daemon.will_hear("and bread");
    let stage = beside(&daemon, (130, 40), echo);
    stage.press(&["c"]);
    stage.app.type_text("Buy milk");
    let pressed = KeyEvent { base_layout: Some('d'), ..KeyEvent::new(KeyCode::Char('в'), Modifiers::CTRL) };
    stage.app.event(Event::Key(pressed));
    assert!(stage.app.wait_until(PATIENCE, || stage.shows("● Listening")));
    stage.app.idle(Duration::from_secs(1));
    stage.app.event(Event::Key(KeyEvent {
        kind: KeyEventKind::Release,
        modifiers: Modifiers::NONE,
        ..pressed
    }));
    stage.becomes_the_line("Buy milk and bread");
}

#[test]
fn without_voxtype_space_types_itself_and_says_once_what_speaking_needs() {
    for with_a_folder in [true, false] {
        let daemon = Daemon::asleep();
        let stage = match with_a_folder {
            true => beside(&daemon, (80, 24), echo),
            false => Stage::new(80, 24, echo),
        };
        stage.press(&["c"]);
        assert!(!stage.shows("Space  ") && !stage.shows("voxtype"));
        stage.press(&["space"]);
        assert_eq!(stage.ui.asked_text(), " ");
        stage.must_show(&["Speaking here needs voxtype"]);
        stage.app.type_text("Hello");
        stage.settle();
        assert!(!stage.shows("voxtype") && !stage.shows("Ctrl+D"));
        stage.press(&["ctrl+c", "space"]);
        assert!(!stage.shows("voxtype"));
        stage.press(&["enter", "ctrl+c", "escape", "a", "space"]);
        assert!(!stage.shows("voxtype"));
        assert_eq!(stage.ui.capture_text(), " ");
    }
}

#[test]
fn names_of_two_dictations_in_a_row_are_both_corrected() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (130, 40), echo);
    for (words, state) in [("Call Martha", "idle"), (" and Martha", "idle")] {
        stage.hears(&daemon, "recording");
        stage.hears(&daemon, "transcribing");
        stage.app.type_text(words);
        daemon.becomes(state);
        thread::sleep(Duration::from_millis(60));
        stage.app.wait_until(PATIENCE, || !stage.shows("Writing it down"));
        stage.app.idle(Duration::from_millis(100));
    }
    wait_out_the_voice(&stage);
    assert_eq!(stage.ui.asked_text(), "Call Marta and Marta");
    stage.press(&["tab", "tab"]);
    assert_eq!(stage.ui.asked_text(), "Call Martha and Martha");
}

fn underlined_in(stage: &Stage) -> String {
    let (drawn, (width, height)) = (stage.app.render(), stage.app.size());
    let places =
        (0..u32::from(height)).flat_map(|row| (0..u32::from(width)).map(move |column| (column, row)));
    let cells = places.filter_map(|(column, row)| drawn.cell(column, row));
    cells
        .filter(|cell| cell.attributes.contains(opentui::prelude::Attributes::UNDERLINE))
        .map(|cell| cell.symbol.as_str())
        .collect()
}

#[test]
fn the_word_that_the_sign_is_about_is_the_only_one_underlined() {
    let (_daemon, stage) = after("Call Marfa for Martha", (130, 40), echo);
    stage.must_show(&["Marta, from your Life"]);
    assert_eq!(underlined_in(&stage), "Marfa");
    stage.press(&["tab"]);
    assert_eq!(underlined_in(&stage), "Marta");
    stage.press(&["tab"]);
    stage.must_show(&["keep \"Martha\""]);
    assert_eq!(
        (stage.ui.asked_text().as_str(), underlined_in(&stage).as_str()),
        ("Call Marfa for Marta", "Marta")
    );
}

#[test]
fn a_name_never_takes_the_way_of_saving_a_returned_line_as_a_task() {
    for key in ["ctrl+t", "ctrl+е"] {
        let daemon = Daemon::ready();
        let stage = beside(&daemon, (130, 40), echo);
        std::fs::write(stage.folder.path().join(NOT_INSTALLED), "").unwrap();
        stage.press(&["c"]);
        stage.ask("Do nothing");
        stage.must_show(&["Tab  save it as a task"]);
        stage.is_told(&daemon, " with Marfa");
        stage.must_show(&["Tab  save it as a task", "Ctrl+T  Marta, from your Life"]);
        stage.press(&[key]);
        assert_eq!(stage.ui.asked_text(), "Do nothing with Marta");
        stage.press(&[key]);
        assert_eq!(stage.ui.asked_text(), "Do nothing with Marfa");
        let before = stage.count("entry");
        stage.press(&["tab"]);
        assert_eq!(stage.count("entry"), before + 1);
    }
}
