mod names;
mod sound;

use super::daemon::Daemon;
use super::*;
use opentui::input::{Event, KeyCode, KeyEvent, KeyEventKind, Modifiers};

const UNTIL_THE_LINE_IS_FREE: Duration = Duration::from_millis(900);
const SIZES: [(u16, u16); 4] = [(130, 40), (80, 24), (60, 17), (50, 16)];

pub(crate) fn wait_out_the_voice(stage: &Stage) {
    stage.app.idle(UNTIL_THE_LINE_IS_FREE);
}

pub(crate) fn beside(daemon: &Daemon, (width, height): (u16, u16), script: Script) -> Stage {
    VOXTYPE.replace(Some(daemon.voxtype()));
    let stage = Stage::new(width, height, script);
    VOXTYPE.replace(None);
    stage.app.wait_until(Duration::from_millis(60), || false);
    stage
}

fn space(kind: KeyEventKind) -> Event {
    Event::Key(KeyEvent { kind, ..KeyEvent::from(KeyCode::Char(' ')) })
}

impl Stage {
    pub(crate) fn hears(&self, daemon: &Daemon, state: &str) {
        daemon.becomes(state);
        let sign = if state == "recording" { "● Listening" } else { "Writing it down" };
        assert!(self.app.wait_until(PATIENCE, || self.shows(sign)), "{state}\n{}", self.app.text());
    }

    pub(crate) fn dictation_ends(&self, daemon: &Daemon) {
        daemon.becomes("idle");
        thread::sleep(Duration::from_millis(60));
        self.app.idle(UNTIL_THE_LINE_IS_FREE);
    }

    pub(crate) fn is_told(&self, daemon: &Daemon, words: &str) {
        self.hears(daemon, "recording");
        self.hears(daemon, "transcribing");
        self.app.type_text(words);
        self.dictation_ends(daemon);
    }

    fn holds_space(&self, kind: KeyEventKind) {
        self.app.event(space(kind));
    }

    pub(crate) fn becomes_the_line(&self, words: &str) {
        let is_there = self.app.wait_until(PATIENCE, || self.ui.asked_text() == words);
        assert!(is_there, "{:?}\n{}", self.ui.asked_text(), self.app.text());
        self.app.idle(UNTIL_THE_LINE_IS_FREE);
    }

    fn waits_for_a_word_on_money(&self) {
        self.press(&["c"]);
        self.ask("Coffee, four dollars");
        self.wait_for_a_proposal();
        self.app.idle(Duration::from_secs(2));
    }
}

#[test]
fn speaking_on_a_page_opens_the_window_and_the_words_wait_there_for_enter() {
    for size in SIZES {
        let daemon = Daemon::ready();
        let stage = beside(&daemon, size, echo);
        stage.hears(&daemon, "recording");
        assert!(stage.ui.is_window_open());
        stage.must_show(&["● Listening  0:00", "Your dictation key ends it", "Esc  throw away"]);
        stage.hears(&daemon, "transcribing");
        stage.must_show(&["Writing it down", " Enter  when it is written"]);
        stage.app.type_text("What is next today?");
        stage.press(&["enter"]);
        assert!(stage.sent("session/prompt").is_empty());
        stage.dictation_ends(&daemon);
        assert_eq!(stage.ui.asked_text().trim(), "What is next today?");
        assert!(stage.sent("session/prompt").is_empty());
        stage.press(&["enter"]);
        stage.wait_for_the_end();
        assert_eq!(stage.sent("session/prompt").len(), 1, "{size:?}");
    }
}

#[test]
fn the_seconds_go_on_while_voxtype_listens_and_stop_with_it() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (80, 24), echo);
    stage.hears(&daemon, "recording");
    stage.app.idle(Duration::from_millis(7200));
    stage.must_show(&["● Listening  0:07"]);
    stage.app.idle(Duration::from_secs(60));
    stage.must_show(&["● Listening  1:07"]);
    stage.dictation_ends(&daemon);
    stage.must_show(&["Nothing was heard"]);
    stage.app.type_text("x");
    stage.settle();
    assert!(!stage.shows("Nothing was heard") && !stage.shows("Listening"));
    assert!(stage.app.idle(Duration::from_secs(5)).frames <= 1);
}

#[test]
fn space_on_an_empty_line_is_held_to_speak_where_the_terminal_tells_when_it_is_let_go() {
    let daemon = Daemon::ready();
    daemon.will_hear("Move the call\nto Friday\n");
    let stage = beside(&daemon, (130, 40), echo);
    stage.press(&["c"]);
    stage.must_show(&["Space  speak"]);
    stage
        .app
        .event(Event::Key(KeyEvent { kind: KeyEventKind::Release, ..KeyEvent::from(KeyCode::Char('c')) }));
    stage.holds_space(KeyEventKind::Press);
    stage.app.idle(Duration::from_millis(60));
    stage.app.wait_until(PATIENCE, || stage.shows("● Listening"));
    stage.must_show(&["let go  done", "Esc  throw away"]);
    for _ in 0..20 {
        stage.app.idle(Duration::from_millis(30));
        stage.holds_space(KeyEventKind::Repeat);
    }
    stage.app.idle(Duration::from_secs(1));
    thread::sleep(Duration::from_millis(60));
    assert_eq!(daemon.asked(), ["record start"]);
    stage.holds_space(KeyEventKind::Release);
    stage.becomes_the_line("Move the call to Friday");
    assert_eq!(daemon.asked(), ["record start", "record stop"]);
    assert!(stage.sent("session/prompt").is_empty());
    stage.press(&["ctrl+c"]);
    stage.must_show(&["Space  hold to speak"]);
}

#[test]
fn space_is_pressed_twice_or_held_with_repeats_where_nobody_tells_when_it_is_let_go() {
    for is_held in [false, true] {
        let daemon = Daemon::ready();
        daemon.will_hear("Move the call");
        let stage = beside(&daemon, (80, 24), echo);
        stage.press(&["c"]);
        stage.app.press("space");
        stage.app.idle(Duration::from_millis(60));
        assert!(stage.app.wait_until(PATIENCE, || stage.shows("Space  done")));
        stage.app.idle(Duration::from_secs(2));
        assert_eq!(daemon.asked(), ["record start"]);
        for _ in 0..if is_held { 60 } else { 0 } {
            stage.app.press("space");
            stage.app.idle(Duration::from_millis(33));
        }
        thread::sleep(Duration::from_millis(60));
        assert_eq!(daemon.asked().len(), 1);
        stage.app.press("space");
        stage.app.idle(Duration::from_millis(150));
        stage.becomes_the_line("Move the call");
        assert_eq!(daemon.asked(), ["record start", "record stop"]);
    }
}

#[test]
fn a_space_let_go_before_voxtype_begins_ends_the_recording_as_soon_as_it_begins() {
    let daemon = Daemon::ready();
    daemon.starts_slowly();
    let stage = beside(&daemon, (80, 24), echo);
    stage.press(&["c"]);
    stage.holds_space(KeyEventKind::Press);
    stage.app.idle(Duration::from_millis(100));
    stage.holds_space(KeyEventKind::Release);
    assert!(stage.app.wait_until(PATIENCE, || daemon.asked() == ["record start", "record stop"]));
    thread::sleep(Duration::from_millis(60));
    stage.app.idle(UNTIL_THE_LINE_IS_FREE);
    stage.must_show(&["Hold the key as long as you speak"]);
    assert_eq!(stage.ui.asked_text(), "");
}

#[test]
fn a_held_space_ends_the_recording_when_the_terminal_is_left() {
    let daemon = Daemon::ready();
    daemon.will_hear("Half");
    let stage = beside(&daemon, (80, 24), echo);
    stage.press(&["c"]);
    stage
        .app
        .event(Event::Key(KeyEvent { kind: KeyEventKind::Release, ..KeyEvent::from(KeyCode::Char('c')) }));
    stage.holds_space(KeyEventKind::Press);
    stage.app.idle(Duration::from_millis(60));
    stage.app.wait_until(PATIENCE, || stage.shows("● Listening"));
    stage.app.event(Event::Focus(false));
    stage.becomes_the_line("Half");
    assert_eq!(daemon.asked(), ["record start", "record stop"]);
}

#[test]
fn space_in_a_line_with_text_is_a_space_and_never_starts_the_microphone() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (80, 24), echo);
    stage.press(&["c"]);
    for letter in ["a", "space", "b", "space"] {
        stage.app.press(letter);
        stage.app.idle(Duration::from_millis(300));
    }
    stage.app.type_text(" c");
    stage.settle();
    thread::sleep(Duration::from_millis(60));
    assert_eq!(stage.ui.asked_text(), "a b  c");
    stage.press(&["ctrl+c"]);
    stage.app.type_text(" quick");
    stage.settle();
    assert_eq!(stage.ui.asked_text(), " quick");
    assert!(daemon.asked().is_empty());
}

#[test]
fn a_key_that_is_let_go_never_acts_a_second_time() {
    let stage = Stage::new(130, 40, echo);
    let before = stage.store().next_undo().map(|(by, _)| by);
    for letter in "xdd7qc?a!u ".chars() {
        stage.app.event(Event::Key(KeyEvent {
            kind: KeyEventKind::Release,
            ..KeyEvent::from(KeyCode::Char(letter))
        }));
    }
    stage.settle();
    assert!(!stage.ui.is_typing() && !stage.app.is_quitting());
    assert_eq!(stage.ui.screen().with(|screen| screen.page), Page::Cockpit);
    assert_eq!(stage.store().next_undo().map(|(by, _)| by), before);
    stage.press(&["c"]);
    for code in [KeyCode::Char('x'), KeyCode::Enter, KeyCode::Escape] {
        stage.app.event(Event::Key(KeyEvent { kind: KeyEventKind::Release, ..KeyEvent::from(code) }));
    }
    assert!(stage.ui.is_window_open() && stage.ui.asked_text().is_empty());
}

#[test]
fn speech_is_added_at_the_cursor_of_a_draft_with_a_space_between() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (80, 24), echo);
    stage.press(&["c"]);
    stage.app.type_text("Buy for Anna");
    stage.press(&["left"; 9]);
    stage.app.idle(Duration::from_secs(1));
    stage.is_told(&daemon, "bread");
    assert_eq!(stage.ui.asked_text(), "Buy bread for Anna");
    stage.press(&["escape"]);
    stage.is_told(&daemon, ", and milk");
    assert_eq!(stage.ui.asked_text(), "Buy bread, and milk for Anna");
}

#[test]
fn escape_throws_only_the_speech_away_and_leaves_a_card_and_a_draft() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (130, 40), spend);
    stage.waits_for_a_word_on_money();
    stage.app.type_text("it was");
    stage.hears(&daemon, "recording");
    stage.app.press("escape");
    stage.app.type_text("yes");
    stage.app.paste("yes");
    assert!(stage.app.wait_until(PATIENCE, || daemon.asked() == ["record cancel"]));
    thread::sleep(Duration::from_millis(60));
    stage.app.idle(UNTIL_THE_LINE_IS_FREE);
    assert!(stage.ui.is_window_open() && stage.ui.proposal().is_some());
    assert_eq!(stage.ui.asked_text(), "it was");
    stage.press(&["ctrl+l"]);
    stage.hears(&daemon, "recording");
    stage.click_on("throw away");
    assert!(stage.app.wait_until(PATIENCE, || daemon.asked().len() == 2));
    assert!(!stage.ui.is_window_open() && stage.ui.proposal().is_some());
}

#[test]
fn what_is_pasted_or_pressed_with_ctrl_while_words_come_neither_sends_nor_undoes() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (130, 40), remind);
    stage.press(&["c"]);
    stage.ask("Remind me about the plants");
    stage.wait_for_the_end();
    let (entries, prompts) = (stage.count("entry"), stage.sent("session/prompt").len());
    stage.hears(&daemon, "recording");
    stage.hears(&daemon, "transcribing");
    stage.press(&["ctrl+z", "ctrl+x", "ctrl+k", "ctrl+o", "tab"]);
    stage.app.paste("Call Olga\non Friday\n");
    stage.press(&["enter"]);
    stage.dictation_ends(&daemon);
    assert_eq!((stage.count("entry"), stage.sent("session/prompt").len()), (entries, prompts));
    assert_eq!(stage.ui.asked_text().trim(), "Call Olga\non Friday");
}

struct Dice(u64);

impl Dice {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % most
    }
}

#[test]
fn in_any_order_of_speech_keys_and_cards_no_word_acts_and_none_is_lost() {
    let letters = |text: &str| text.chars().filter(|letter| !letter.is_whitespace()).collect::<String>();
    for seed in 0..12 {
        let mut dice = Dice(seed);
        let daemon = Daemon::ready();
        let stage = beside(&daemon, SIZES[seed as usize % SIZES.len()], spend);
        let has_card = seed % 3 != 0;
        if has_card {
            stage.waits_for_a_word_on_money();
            stage.press(&["ctrl+l"]);
        }
        let (money, prompts) = (stage.count("transaction"), stage.sent("session/prompt").len());
        let (mut expected, mut done) = (String::new(), Vec::new());
        for _ in 0..8 {
            daemon.becomes("recording");
            stage.app.wait_until(PATIENCE, || stage.shows("● Listening"));
            let mut is_thrown_away = false;
            for _ in 0..dice.below(14) {
                let what = dice.below(12);
                done.push(what);
                match what {
                    0 | 1 | 7 if is_thrown_away => {}
                    0 => daemon.becomes("transcribing"),
                    1 => {
                        is_thrown_away = true;
                        stage.app.press("escape");
                    }
                    2 | 3 => stage.app.press("enter"),
                    4 => stage.app.press("tab"),
                    5 => stage.app.press("ctrl+z"),
                    6 => stage.app.press("space"),
                    7 => {
                        stage.app.idle(Duration::from_millis(dice.below(700) as u64));
                    }
                    _ => {
                        let letter = ["y", "n", "d", "7", "u", "ok", "да"][dice.below(7)];
                        stage.app.type_text(letter);
                        if !is_thrown_away {
                            expected.push_str(letter);
                        }
                    }
                }
            }
            stage.dictation_ends(&daemon);
            assert_eq!(letters(&stage.ui.asked_text()), expected, "{seed} {done:?}");
            assert_eq!(stage.count("transaction"), money, "{seed} {done:?}");
            assert_eq!(stage.sent("session/prompt").len(), prompts, "{seed} {done:?}");
            assert_eq!(stage.ui.proposal().is_some(), has_card, "{seed} {done:?}");
            assert_eq!(stage.ui.screen().with(|screen| screen.page), Page::Cockpit);
            if stage.ui.is_window_open() && dice.below(2) == 0 {
                stage.press(&["ctrl+l"]);
            }
        }
    }
}

#[test]
fn a_voxtype_that_hangs_gives_the_line_back_after_two_seconds_and_the_draft_is_whole() {
    let daemon = Daemon::ready();
    daemon.refuses();
    let stage = beside(&daemon, (80, 24), echo);
    stage.press(&["c"]);
    stage.app.type_text("Buy milk");
    stage.app.idle(Duration::from_secs(1));
    stage.hears(&daemon, "transcribing");
    stage.app.press("escape");
    stage.app.type_text("dd");
    stage.must_show(&["Throwing it away"]);
    stage.app.idle(Duration::from_millis(2100));
    stage.app.type_text("!");
    stage.settle();
    assert_eq!(stage.ui.asked_text(), "Buy milk!");
    assert!(!stage.shows("Throwing it away"));
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert_eq!(stage.sent("session/prompt").len(), 1);
}

#[test]
fn the_final_dot_of_a_dictated_line_does_not_keep_life_from_understanding_it() {
    for (said, is_understood) in [
        ("Coffee 4.50.", true),
        ("Call Anna tomorrow at 10:00.", true),
        ("Coffee 4.50..", false),
        ("Coffee. 4.50.", false),
    ] {
        let daemon = Daemon::ready();
        let stage = beside(&daemon, (130, 40), echo);
        let before = stage.count("transaction") + stage.count("entry");
        stage.is_told(&daemon, said);
        assert_eq!(stage.ui.asked_text(), said);
        assert_eq!(stage.shows("Life understood"), is_understood, "{said}");
        if is_understood {
            stage.press(&["enter"]);
            assert_eq!(stage.count("transaction") + stage.count("entry"), before + 1, "{said}");
            assert!(stage.sent("session/prompt").is_empty());
        }
    }
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (130, 40), echo);
    stage.press(&["c"]);
    for letter in "Coffee 4.50.".chars() {
        stage.app.type_text(&letter.to_string());
        stage.app.idle(Duration::from_millis(90));
    }
    assert!(!stage.shows("Life understood"), "a typed dot stays");
}
