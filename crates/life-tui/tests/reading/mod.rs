use super::*;

const LINES: usize = 30;

fn long_answer(text: &str, voice: &mut Voice) {
    let word = text.split_whitespace().last().unwrap();
    if word == "short" {
        voice.say("Short and whole");
        return;
    }
    let lines: Vec<String> = (1..=LINES).map(|line| format!("{word} line {line}.")).collect();
    voice.say(&lines.join("\n\n"));
}

fn after(asked: &[&str], size: (u16, u16)) -> Stage {
    let stage = Stage::new(size.0, size.1, long_answer);
    stage.press(&["c"]);
    for words in asked {
        stage.ask(words);
        stage.wait_for_the_end();
    }
    stage
}

fn wheel(stage: &Stage, is_up: bool) {
    let (x, y) = (stage.app.size().0 / 2, 6);
    stage.app.scroll(x, y, !is_up);
    stage.settle();
}

fn lines_met_going_up(stage: &Stage, word: &str, by: impl Fn()) -> usize {
    let mut met = std::collections::BTreeSet::new();
    for _ in 0..200 {
        let shown = stage.app.text();
        met.extend((1..=LINES).filter(|line| shown.contains(&format!("{word} line {line}."))));
        by();
    }
    met.len()
}

#[test]
fn page_up_opens_earlier_answers_and_shows_every_line_of_them() {
    for size in [(80, 24), (130, 40), (150, 44), (60, 17), (50, 15)] {
        let stage = after(&["tell apple", "tell birch"], size);
        let met = lines_met_going_up(&stage, "apple", || stage.press(&["pageup"]));
        assert_eq!(met, LINES, "{size:?}\n{}", stage.app.text());
        if size.0 >= 60 {
            assert!(!stage.shows("PageUp earlier"), "nothing is above\n{}", stage.app.text());
        }
    }
}

#[test]
fn the_wheel_opens_earlier_answers_and_shows_every_line_of_them() {
    for size in [(80, 24), (130, 40)] {
        let stage = after(&["tell apple", "tell birch"], size);
        let met = lines_met_going_up(&stage, "apple", || wheel(&stage, true));
        assert_eq!(met, LINES, "{size:?}\n{}", stage.app.text());
    }
}

#[test]
fn the_first_step_up_moves_on_from_what_was_in_sight() {
    let stage = after(&["tell apple", "tell birch"], (130, 40));
    stage.must_show(&["birch line 30."]);
    wheel(&stage, true);
    wheel(&stage, true);
    stage.must_show(&["birch line 29.", "PageDown newer"]);
    assert!(!stage.shows("birch line 30."), "{}", stage.app.text());
}

#[test]
fn a_cut_answer_says_that_there_is_more_and_a_click_opens_it() {
    let stage = after(&["tell apple", "say short"], (130, 40));
    stage.must_show(&["apple line 1.", "▸ more", "PageUp earlier"]);
    assert!(!stage.shows("apple line 2."));
    stage.click_on("▸ more");
    stage.must_show(&["Short and whole"]);
    assert!(!stage.shows("▸ more"));
    let met = lines_met_going_up(&stage, "apple", || wheel(&stage, true));
    assert_eq!(met, LINES);
}

#[test]
fn what_is_whole_has_no_sign_of_more_and_no_hint_to_go_up() {
    let stage = after(&["say short", "again short"], (130, 40));
    stage.must_show(&["› say short", "› again short"]);
    for absent in ["▸ more", "PageUp", "PageDown"] {
        assert!(!stage.shows(absent), "{absent}\n{}", stage.app.text());
    }
}

#[test]
fn a_window_opened_again_shows_the_newest_and_a_click_leads_down_to_it() {
    let stage = after(&["tell apple", "tell birch"], (130, 40));
    for _ in 0..30 {
        stage.press(&["pageup"]);
    }
    stage.must_show(&["apple line 1.", "PageDown newer"]);
    stage.press(&["ctrl+l", "ctrl+l"]);
    stage.must_show(&["birch line 30.", "PageUp earlier"]);
    assert!(!stage.shows("PageDown newer"), "{}", stage.app.text());
    for _ in 0..30 {
        stage.press(&["pageup"]);
    }
    for _ in 0..30 {
        if !stage.shows("PageDown newer") {
            break;
        }
        stage.click_on("PageDown newer");
    }
    stage.must_show(&["birch line 30."]);
    assert!(!stage.shows("PageDown newer"));
}

#[test]
fn a_new_request_folds_what_was_opened_by_going_up() {
    let stage = after(&["tell apple", "tell birch"], (130, 40));
    stage.press(&["pageup"]);
    stage.ask("say short");
    stage.wait_for_the_end();
    stage.must_show(&["apple line 1.", "birch line 1.", "Short and whole"]);
    assert!(!stage.shows("birch line 2.") && !stage.shows("PageDown newer"));
}
