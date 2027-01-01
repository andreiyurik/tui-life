use super::daemon::Daemon;
use super::speaking::{beside, wait_out_the_voice};
use super::*;

fn claims_it_is_done(text: &str, voice: &mut Voice) {
    if text.ends_with("chair") {
        voice.add("chair 900 usd");
    }
    voice.say("The chair is saved");
}

fn drops(text: &str, voice: &mut Voice) {
    let reference = text.rsplit("drop ").next().unwrap();
    let change = json!({ "do": "drop", "kind": "entry", "ref": reference });
    let _ = voice.tools.call("change", &json!({ "changes": [change] }));
    voice.say("It is gone");
}

fn with_a_card(script: Script, ask: &str) -> Stage {
    let stage = Stage::new(130, 40, script);
    asks(&stage, ask);
    stage
}

fn asks(stage: &Stage, ask: &str) {
    stage.press(&["c"]);
    stage.ask(ask);
    stage.wait_for_a_proposal();
    stage.app.idle(Duration::from_secs(1));
}

fn by_hand(stage: &Stage, text: &str) {
    for letter in text.chars() {
        stage.app.type_text(&letter.to_string());
        stage.app.idle(Duration::from_millis(90));
    }
}

#[test]
fn a_typed_yes_saves_the_card_and_a_typed_no_declines_it() {
    for (word, saves) in [
        ("yes", true),
        ("Y", true),
        ("ok.", true),
        ("да", true),
        ("ОК", true),
        ("no", false),
        ("Нет.", false),
    ] {
        let stage = with_a_card(claims_it_is_done, "Buy the chair");
        let before = stage.count("transaction");
        by_hand(&stage, word);
        stage.must_show(&[if saves { " Enter  save" } else { " Enter  do not" }]);
        assert!(!stage.shows("correct it"), "{word}");
        stage.press(&["enter"]);
        stage.wait_for_the_end();
        assert_eq!(stage.count("transaction"), before + usize::from(saves), "{word}");
        assert!(stage.ui.asked_text().is_empty() && stage.ui.proposal().is_none());
        assert_eq!(stage.shows("Not saved: chair 900 USD"), !saves, "{word}");
    }
}

#[test]
fn a_typed_yes_keeps_every_guard_of_the_card() {
    let stage = Stage::new(130, 40, claims_it_is_done);
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.app.type_text("Buy the chair");
    stage.app.press("enter");
    assert!(stage.app.wait_until(PATIENCE, || stage.ui.proposal().is_some()));
    stage.app.type_text("yes");
    stage.app.press("enter");
    assert_eq!((stage.ui.asked_text().as_str(), stage.count("transaction")), ("yes", before));
    let stage = Stage::new(80, 24, very_many_notes_and_an_expense);
    let before = stage.count("transaction");
    asks(&stage, "All of it");
    by_hand(&stage, "yes");
    stage.must_show(&[" Enter  down"]);
    stage.press(&["enter"]);
    assert_eq!((stage.ui.asked_text().as_str(), stage.count("transaction")), ("yes", before));
    for _ in 0..40 {
        stage.app.idle(Duration::from_millis(700));
        stage.press(&["enter"]);
    }
    assert_eq!(stage.count("transaction"), before + 1);
    assert!(stage.ui.asked_text().is_empty() && !stage.ui.is_assistant_busy());
}

#[test]
fn a_dictated_or_pasted_yes_or_no_never_answers_and_enter_only_empties_the_line() {
    for (word, how) in [
        ("yes", "typed"),
        ("Да.", "typed"),
        ("no", "typed"),
        ("yes", "late"),
        ("ok", "file"),
        ("yes", "pasted"),
    ] {
        let daemon = Daemon::ready();
        daemon.will_hear(word);
        let stage = beside(&daemon, (130, 40), claims_it_is_done);
        let before = stage.count("transaction");
        asks(&stage, "Buy the chair");
        match how {
            "typed" => stage.is_told(&daemon, word),
            "file" => {
                stage.app.press("space");
                stage.app.idle(Duration::from_millis(60));
                assert!(stage.app.wait_until(PATIENCE, || stage.shows("● Listening")));
                stage.app.press("space");
                stage.app.idle(Duration::from_millis(150));
                stage.becomes_the_line(word);
            }
            "late" => stage.app.type_text(word),
            _ => stage.app.paste(word),
        }
        if how == "late" {
            stage.app.press("enter");
        } else {
            stage.must_show(&[" Enter  empty the line"]);
            stage.app.press("enter");
        }
        stage.app.press("enter");
        stage.app.idle(Duration::from_millis(50));
        assert!(stage.ui.proposal().is_some(), "{word} {how}");
        assert_eq!((stage.ui.asked_text().as_str(), stage.count("transaction")), ("", before), "{how}");
        let why =
            if how == "late" { "Too fast to tell from speech" } else { "Spoken or pasted words do not" };
        stage.must_show(&[why]);
        wait_out_the_voice(&stage);
        stage.press(&["enter"]);
        stage.wait_for_the_end();
        assert_eq!(stage.count("transaction"), before + 1, "{word} {how}");
    }
}

#[test]
fn a_yes_written_by_hand_after_a_dictated_one_answers() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (130, 40), claims_it_is_done);
    let before = stage.count("transaction");
    asks(&stage, "Buy the chair");
    stage.is_told(&daemon, "yes");
    stage.press(&["enter"]);
    by_hand(&stage, "yes");
    stage.app.idle(Duration::from_secs(1));
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert_eq!(stage.count("transaction"), before + 1);
}

#[test]
fn what_was_corrected_or_dropped_is_told_as_not_saved_also_when_it_is_folded() {
    for how in ["escape", "correct", "stop"] {
        let stage = with_a_card(claims_it_is_done, "Buy the chair");
        match how {
            "escape" => stage.press(&["escape"]),
            "correct" => stage.ask("it was a table"),
            _ => stage.press(&["ctrl+c"]),
        }
        stage.wait_for_the_end();
        stage.must_show(&["Not saved: chair 900 USD"]);
        stage.ask("And now");
        stage.wait_for_the_end();
        let shown = stage.app.text();
        let row = shown.lines().skip_while(|line| !line.contains("› Buy the chair")).nth(1).unwrap();
        assert!(row.contains("Not saved: chair 900 USD"), "{how}\n{shown}");
        assert_eq!(row.contains("Stopped"), how == "stop", "{row}");
    }
}

#[test]
fn a_declined_deletion_says_that_the_record_is_kept() {
    let stage = Stage::new(130, 40, drops);
    let reference = {
        let store = stage.store();
        let task = store.records("entry").find(|task| task.fields["text"] == "Book the dentist");
        task.unwrap().reference.clone()
    };
    asks(&stage, &format!("drop {reference}"));
    stage.press(&["escape"]);
    stage.wait_for_the_end();
    stage.must_show(&["Kept: Book the dentist"]);
    assert!(!stage.shows("Not saved"));
    stage.ask("And now");
    stage.app.idle(Duration::from_secs(1));
    stage.must_show(&["Kept: Book the dentist"]);
}

#[test]
fn a_stopped_request_says_stopped_for_good() {
    fn thinks(text: &str, voice: &mut Voice) {
        if text.ends_with("think") {
            never_end(text, voice);
        } else {
            echo(text, voice);
        }
    }
    let stage = Stage::new(130, 40, thinks);
    stage.press(&["c"]);
    stage.ask("think");
    stage.wait("the answer begins", || stage.app.text().contains("Thinking about it"));
    stage.ask("second");
    stage.press(&["ctrl+c"]);
    stage.wait_for_the_end();
    stage.press(&["ctrl+c"]);
    stage.ask("Go on");
    stage.wait_for_the_end();
    let shown = stage.app.text();
    let row = shown.lines().skip_while(|line| !line.contains("› think")).nth(1).unwrap();
    assert!(row.contains("Stopped") && !row.contains("in the line"), "{shown}");
}

#[test]
fn a_heard_line_that_is_emptied_is_not_called_unheard() {
    let daemon = Daemon::ready();
    daemon.will_hear("What first today");
    let stage = beside(&daemon, (130, 40), echo);
    stage.press(&["c"]);
    stage.app.press("space");
    stage.app.idle(Duration::from_millis(60));
    assert!(stage.app.wait_until(PATIENCE, || stage.shows("● Listening")));
    stage.app.press("space");
    stage.app.idle(Duration::from_millis(150));
    stage.becomes_the_line("What first today");
    wait_out_the_voice(&stage);
    stage.press(&["ctrl+c"]);
    assert!(stage.ui.asked_text().is_empty());
    assert!(!stage.shows("Nothing was heard"), "{}", stage.app.text());
}

fn a_card_while_voxtype_listens(daemon: &Daemon) -> Stage {
    let stage = beside(daemon, (130, 40), claims_it_is_done);
    asks(&stage, "Buy the chair");
    stage.hears(daemon, "recording");
    stage
}

#[test]
fn a_second_escape_or_ctrl_c_while_the_thrown_away_words_still_arrive_touches_nothing() {
    for (first, second) in
        [("escape", "escape"), ("escape", "ctrl+c"), ("ctrl+c", "ctrl+c"), ("ctrl+c", "escape")]
    {
        let daemon = Daemon::ready();
        let stage = a_card_while_voxtype_listens(&daemon);
        for key in [first, second, second] {
            stage.app.press(key);
            stage.app.idle(Duration::from_millis(60));
        }
        assert!(stage.ui.proposal().is_some() && stage.ui.is_window_open(), "{first} {second}");
        assert!(stage.ui.is_assistant_busy() && !stage.shows("Stopped"), "{first} {second}");
        assert!(stage.app.wait_until(PATIENCE, || daemon.asked() == ["record cancel"]));
        thread::sleep(Duration::from_millis(60));
        wait_out_the_voice(&stage);
        stage.press(&["escape"]);
        stage.wait_for_the_end();
        stage.must_show(&["Not saved: chair 900 USD"]);
    }
}

#[test]
fn a_voxtype_that_hangs_holds_escape_and_ctrl_c_for_two_seconds_at_most() {
    for key in ["escape", "ctrl+c"] {
        let daemon = Daemon::ready();
        daemon.refuses();
        let stage = a_card_while_voxtype_listens(&daemon);
        stage.app.press("escape");
        stage.app.idle(Duration::from_millis(1900));
        stage.app.press(key);
        assert!(stage.ui.proposal().is_some());
        stage.app.idle(Duration::from_millis(200));
        stage.app.press(key);
        stage.wait_for_the_end();
        assert!(stage.ui.proposal().is_none(), "{key}");
    }
}

#[test]
fn a_second_escape_before_voxtype_has_begun_leaves_the_card() {
    let daemon = Daemon::ready();
    daemon.starts_slowly();
    let stage = beside(&daemon, (130, 40), claims_it_is_done);
    asks(&stage, "Buy the chair");
    stage.app.press("space");
    stage.app.idle(Duration::from_millis(60));
    for _ in 0..3 {
        stage.app.press("escape");
        stage.app.idle(Duration::from_millis(60));
    }
    assert!(stage.ui.proposal().is_some() && stage.ui.is_window_open());
}

#[test]
fn a_spoken_yes_thrown_away_just_after_it_was_written_does_not_answer() {
    let daemon = Daemon::ready();
    daemon.will_hear("yes");
    let stage = beside(&daemon, (130, 40), claims_it_is_done);
    let before = stage.count("transaction");
    asks(&stage, "Buy the chair");
    stage.app.press("space");
    stage.app.idle(Duration::from_millis(60));
    assert!(stage.app.wait_until(PATIENCE, || stage.shows("● Listening")));
    stage.app.press("space");
    stage.app.idle(Duration::from_millis(150));
    assert!(stage.app.wait_until(PATIENCE, || stage.ui.asked_text() == "yes"));
    stage.app.press("escape");
    wait_out_the_voice(&stage);
    stage.app.idle(Duration::from_secs(1));
    assert_eq!(stage.ui.asked_text(), "yes");
    stage.press(&["enter"]);
    assert!(stage.ui.proposal().is_some());
    assert_eq!(stage.count("transaction"), before);
}

#[test]
fn a_spoken_yes_typed_slowly_by_voxtype_does_not_answer_after_escape() {
    let daemon = Daemon::ready();
    let stage = a_card_while_voxtype_listens(&daemon);
    let before = stage.count("transaction");
    stage.hears(&daemon, "transcribing");
    by_hand(&stage, "yes");
    stage.app.press("escape");
    daemon.becomes("idle");
    thread::sleep(Duration::from_millis(60));
    wait_out_the_voice(&stage);
    stage.app.idle(Duration::from_secs(1));
    assert_eq!(stage.ui.asked_text(), "yes");
    stage.press(&["enter"]);
    assert_eq!(stage.count("transaction"), before);
    assert!(stage.ui.proposal().is_some());
}

#[test]
fn an_answer_typed_faster_than_a_hand_says_why_it_does_not_count() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (80, 24), claims_it_is_done);
    asks(&stage, "Buy the chair");
    stage.app.type_text("ok");
    stage.app.idle(Duration::from_secs(1));
    stage.press(&["enter"]);
    stage.must_show(&["Too fast to tell from speech. Enter on the empty line answers"]);
    assert!(!stage.shows("Spoken or pasted") && stage.ui.proposal().is_some());
}

#[test]
fn the_own_enter_of_a_voxtype_that_was_given_up_does_not_answer_and_a_click_does() {
    let daemon = Daemon::ready();
    let stage = a_card_while_voxtype_listens(&daemon);
    let before = stage.count("transaction");
    stage.app.idle(Duration::from_secs(601));
    stage.press(&["enter"]);
    assert_eq!(stage.count("transaction"), before);
    stage.must_show(&["voxtype goes on, so Enter does not answer. A click does"]);
    stage.click_on("Enter  save");
    stage.wait_for_the_end();
    assert_eq!(stage.count("transaction"), before + 1);
}

fn papers_of_enter(stage: &Stage) -> Vec<opentui::prelude::Color> {
    let drawn = stage.app.render();
    let shown = stage.app.text();
    let mut papers = Vec::new();
    for (row, line) in shown.lines().enumerate() {
        for (at, _) in line.match_indices(" Enter  ") {
            let column = line[..at].chars().count() + 1;
            papers.push(drawn.cell(column as u32, row as u32).unwrap().bg);
        }
    }
    papers
}

fn is_near(one: opentui::prelude::Color, other: opentui::prelude::Color) -> bool {
    one.r.abs_diff(other.r) < 16 && one.g.abs_diff(other.g) < 16 && one.b.abs_diff(other.b) < 16
}

#[test]
fn only_the_enter_that_acts_is_bright_while_a_card_waits() {
    for size in [(130, 40), (80, 24), (60, 17)] {
        let daemon = Daemon::ready();
        let stage = beside(&daemon, size, claims_it_is_done);
        asks(&stage, "Buy the chair");
        let [bright] = papers_of_enter(&stage)[..] else { panic!("{}", stage.app.text()) };
        by_hand(&stage, "it was");
        let papers = papers_of_enter(&stage);
        assert!(papers.len() == 2, "{}", stage.app.text());
        assert!(!is_near(papers[0], bright) && is_near(papers[1], bright), "{bright:?} {papers:?}");
        stage.press(&["ctrl+u"]);
        for state in ["recording", "transcribing"] {
            stage.hears(&daemon, state);
            assert!(papers_of_enter(&stage).iter().all(|paper| !is_near(*paper, bright)), "{state}");
        }
        stage.dictation_ends(&daemon);
        assert_eq!(papers_of_enter(&stage), [bright]);
        by_hand(&stage, "it was");
        let before = stage.count("transaction");
        stage.click_on("Enter  save");
        stage.wait_for_the_end();
        assert_eq!(stage.count("transaction"), before + 1, "a click on the card still acts");
    }
}

#[test]
fn only_the_escape_that_throws_the_words_away_is_bright_while_voxtype_listens() {
    let daemon = Daemon::ready();
    let stage = beside(&daemon, (130, 40), claims_it_is_done);
    asks(&stage, "Buy the chair");
    let ink_of = |words: &str| {
        let shown = stage.app.text();
        let (row, line) = shown.lines().enumerate().find(|(_, line)| line.contains(words)).unwrap();
        let column = line[..line.find(words).unwrap()].chars().count();
        stage.app.render().cell(column as u32, row as u32).unwrap().fg
    };
    let bright = ink_of("Esc  do not");
    stage.hears(&daemon, "recording");
    assert!(!is_near(ink_of("Esc  do not"), bright) && is_near(ink_of("Esc  throw away"), bright));
    stage.dictation_ends(&daemon);
    assert_eq!(ink_of("Esc  do not"), bright);
}

#[test]
fn a_folded_refusal_names_as_many_as_fit_and_always_says_how_many_more() {
    fn many(text: &str, voice: &mut Voice) {
        if text.ends_with("everything") {
            add_tasks_and_an_expense(9, voice);
        }
    }
    for width in [46, 50, 60, 66, 72, 80, 90, 100, 130, 200] {
        let stage = Stage::new(width, 40, many);
        asks(&stage, "everything");
        stage.press(&["escape"]);
        stage.wait_for_the_end();
        stage.ask("And now");
        stage.wait_for_the_end();
        let shown = stage.app.text();
        let row =
            shown.lines().find(|line| line.contains("Not saved: ")).unwrap_or_else(|| panic!("{shown}"));
        let words = row.split("Not saved: ").nth(1).unwrap();
        let (named, rest) = words.split_once(" and ").unwrap_or_else(|| panic!("{width} {row}"));
        let named = named.split("; ").count();
        assert!(rest.starts_with(&format!("{} more", 10 - named)), "{width} {row}");
    }
}

#[test]
fn a_typed_answer_goes_with_its_card_and_other_words_stay() {
    for (words, kept) in [("yes", ""), ("No.", ""), ("yes, but red", "yes, but red")] {
        for how in ["stop", "escape", "click"] {
            let stage = with_a_card(claims_it_is_done, "Buy the chair");
            by_hand(&stage, words);
            match how {
                "stop" => stage.press(&["ctrl+c"]),
                "escape" => stage.press(&["escape"]),
                _ => stage.click_on("Enter  save"),
            }
            stage.wait_for_the_end();
            assert!(stage.ui.proposal().is_none());
            assert_eq!(stage.ui.asked_text(), kept, "{how}");
        }
    }
}

fn claims_two_chairs(text: &str, voice: &mut Voice) {
    if text.ends_with("chairs") {
        thread::scope(|both| {
            let (tools, line) = (&voice.tools, "table 300 usd");
            both.spawn(move || tools.call("add", &json!({ "lines": [line] })));
            let _ = tools.call("add", &json!({ "lines": ["chair 900 usd"] }));
        });
    }
    voice.say("Both are saved");
}

#[test]
fn a_typed_answer_goes_with_its_card_also_when_another_card_waits() {
    for how in ["escape", "click"] {
        let stage = Stage::new(130, 40, claims_two_chairs);
        let before = stage.count("transaction");
        asks(&stage, "Buy the chairs");
        stage.app.wait_until(Duration::from_millis(200), || false);
        by_hand(&stage, "yes");
        if how == "click" {
            stage.click_on("Enter  save")
        } else {
            stage.press(&["escape"])
        }
        stage.wait("the second card", || stage.ui.proposal().is_some());
        stage.app.idle(Duration::from_secs(1));
        assert_eq!(stage.ui.asked_text(), "", "{how}");
        assert_eq!(stage.count("transaction"), before + usize::from(how == "click"));
        by_hand(&stage, "yes");
        stage.press(&["enter"]);
        stage.wait_for_the_end();
        assert_eq!(stage.count("transaction"), before + 1 + usize::from(how == "click"));
    }
}

#[test]
fn a_yes_written_before_the_card_came_does_not_answer_it() {
    let stage = Stage::new(130, 40, claims_it_is_done);
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.app.type_text("Buy the chair");
    stage.app.press("enter");
    stage.app.type_text("yes");
    stage.wait_for_a_proposal();
    stage.app.idle(Duration::from_secs(1));
    assert_eq!(stage.ui.asked_text(), "yes");
    stage.press(&["enter"]);
    assert!(stage.ui.proposal().is_some() && stage.count("transaction") == before);
    stage.must_show(&["Written before this was asked"]);
    by_hand(&stage, "yes");
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert_eq!(stage.count("transaction"), before + 1);
}
