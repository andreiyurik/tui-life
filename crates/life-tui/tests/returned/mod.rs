use super::*;

const ONLY_THE_REST: &str = "make none of these changes again";
const EARLIER: &str = "Life saved these changes earlier from this line";

fn breaks_off_once(text: &str, voice: &mut Voice) {
    if !text.contains(ONLY_THE_REST) && !text.contains("whole") {
        if !text.contains("nothing") {
            voice.add("Own half");
        }
        voice.problem = Some("the service is busy");
    }
}

fn came_back_half_saved(words: &str) -> Stage {
    let stage = Stage::of_the_person(breaks_off_once, filled_folder());
    stage.press(&["c"]);
    stage.app.type_text(words);
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert_eq!(stage.ui.asked_text(), words);
    stage.must_show(&["Saved already: Own half", "Enter  ask for the rest"]);
    stage
}

fn started_again(stage: Stage) -> Stage {
    started_with(breaks_off_once, stage)
}

fn started_with(script: fn(&str, &mut Voice), stage: Stage) -> Stage {
    let Stage { folder, app, ui, .. } = stage;
    ui.keep_what_is_typed();
    drop((app, ui));
    let stage = Stage::of_the_person(script, folder);
    stage.press(&["c"]);
    stage
}

fn must_be_a_new_request(stage: &Stage, words: &str) {
    assert_eq!(stage.ui.asked_text(), words);
    assert!(!stage.shows("ask for the rest"), "{}", stage.app.text());
    let before = open_halves(stage);
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    let prompt = stage.last_prompt();
    assert!(!prompt.contains(ONLY_THE_REST) && !prompt.contains(EARLIER), "{prompt}");
    assert_eq!(open_halves(stage), before + 1, "recorded once more");
}

fn open_halves(stage: &Stage) -> usize {
    let store = stage.store();
    let is_half = |text: Option<&Value>| text.and_then(Value::as_str) == Some("Own half");
    store.records("entry").filter(|record| is_half(record.fields.get("text"))).count()
}

#[test]
fn a_half_saved_line_asks_only_for_the_rest_and_is_over_after_the_answer() {
    let stage = came_back_half_saved("Do both");
    assert!(!stage.shows("try again") && !stage.shows("save it as a task"));
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    let prompt = stage.last_prompt();
    assert!(prompt.contains(ONLY_THE_REST) && prompt.contains("Own half"), "{prompt}");
    assert!(prompt.ends_with("Do both"), "{prompt}");
    assert_eq!(open_halves(&stage), 1);
    stage.app.type_text("Do both");
    stage.settle();
    must_be_a_new_request(&stage, "Do both");
}

#[test]
fn the_same_words_after_the_line_was_emptied_are_a_new_request() {
    let stage = came_back_half_saved("Do both");
    for _ in "Do both".chars() {
        stage.app.press("backspace");
    }
    stage.settle();
    stage.must_show(&["Saved already: Own half"]);
    assert!(!stage.shows("in the line again"));
    stage.app.type_text("Do both");
    stage.settle();
    must_be_a_new_request(&stage, "Do both");
}

#[test]
fn the_same_words_taken_from_the_earlier_lines_are_a_new_request() {
    let stage = came_back_half_saved("Do both");
    stage.press(&["up"]);
    must_be_a_new_request(&stage, "Do both");
}

#[test]
fn the_same_words_after_a_new_talk_are_a_new_request() {
    let stage = came_back_half_saved("Do both");
    stage.press(&["ctrl+c"]);
    stage.ask("/new");
    stage.app.type_text("Do both");
    stage.settle();
    must_be_a_new_request(&stage, "Do both");
}

#[test]
fn after_a_new_start_only_the_unsent_line_itself_still_knows_what_was_saved() {
    let stage = started_again(came_back_half_saved("Do both"));
    assert_eq!(stage.ui.asked_text(), "Do both");
    stage.must_show(&["Saved already: Own half", "Enter  ask for the rest"]);
    stage.press(&["ctrl+c"]);
    let stage = started_again(stage);
    assert_eq!(stage.ui.asked_text(), "");
    stage.app.type_text("Do both");
    stage.settle();
    must_be_a_new_request(&stage, "Do both");
}

#[test]
fn a_rewritten_line_carries_what_was_saved_as_information_and_not_as_a_ban() {
    let stage = came_back_half_saved("Do both");
    stage.app.type_text(" as a whole");
    stage.settle();
    assert!(!stage.shows("ask for the rest") && !stage.shows("only for the rest"));
    stage.must_show(&["Saved already: Own half", "Enter  ask"]);
    let stage = started_again(stage);
    assert!(!stage.shows("ask for the rest"));
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    let prompt = stage.last_prompt();
    assert!(prompt.contains(EARLIER) && prompt.contains("Own half") && !prompt.contains(ONLY_THE_REST));
    assert!(prompt.ends_with("Do both as a whole"), "{prompt}");
}

#[test]
fn what_is_called_saved_follows_what_is_saved_now() {
    let stage = came_back_half_saved("Do both");
    stage.press(&["ctrl+z"]);
    stage.must_show(&["Nothing of it is saved"]);
    assert!(!stage.shows("Saved already") && !stage.shows("ask for the rest"));
    stage.press(&["ctrl+y"]);
    stage.must_show(&["Saved already: Own half", "Enter  ask for the rest"]);
    stage.press(&["ctrl+l", "u", "ctrl+l"]);
    stage.must_show(&["Nothing of it is saved"]);
    assert!(!stage.shows("Saved already") && !stage.shows("ask for the rest"));
    must_be_a_new_request(&stage, "Do both");
}

#[test]
fn a_request_taken_out_of_the_queue_still_knows_what_its_line_had_saved() {
    fn half_then_endless(text: &str, voice: &mut Voice) {
        if text.ends_with("Think") {
            voice.say("Thinking");
            voice.wait_to_be_stopped();
        } else {
            breaks_off_once(text, voice);
        }
    }
    let stage = Stage::new(150, 44, half_then_endless);
    stage.press(&["c"]);
    stage.ask("Think");
    stage.ask("Do both");
    stage.press(&["ctrl+c"]);
    stage.wait("the line comes back", || stage.ui.asked_text() == "Do both");
    stage.press(&["ctrl+c"]);
    stage.ask("Do both");
    stage.wait_for_the_end();
    stage.must_show(&["Enter  ask for the rest"]);
}

#[test]
fn a_returned_line_goes_to_the_assistant_again_even_when_life_would_understand_it() {
    let stage = Stage::new(150, 44, echo);
    std::fs::write(stage.folder.path().join(NOT_INSTALLED), "").unwrap();
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.app.type_text("coffee 4.50 #food");
    stage.press(&["tab"]);
    assert_eq!(stage.ui.asked_text(), "coffee 4.50 #food");
    stage.must_show(&["Enter  try again", "Tab  save it as a task"]);
    assert!(!stage.shows("▌ Life understood"));
    std::fs::remove_file(stage.folder.path().join(NOT_INSTALLED)).unwrap();
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert_eq!(stage.count("transaction"), before);
    assert!(stage.last_prompt().ends_with("coffee 4.50 #food"));
    stage.app.type_text("coffee 4.50 #food");
    stage.settle();
    stage.must_show(&["Life understood"]);
}

#[test]
fn nothing_saved_leaves_a_plain_try_again() {
    let stage = Stage::new(150, 44, breaks_off_once);
    stage.press(&["c"]);
    stage.ask("Do nothing");
    stage.wait_for_the_end();
    stage.must_show(&["Nothing of it is saved", "Enter  try again", "Tab  save it as a task"]);
}

#[test]
fn a_returned_line_left_with_up_and_reached_again_with_down_still_asks_only_for_the_rest() {
    let stage = came_back_half_saved("Do both");
    stage.press(&["up"]);
    assert!(!stage.shows("ask for the rest"));
    stage.press(&["down"]);
    assert_eq!(stage.ui.asked_text(), "Do both");
    stage.must_show(&["Saved already: Own half", "Enter  ask for the rest"]);
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert!(stage.last_prompt().contains(ONLY_THE_REST), "{}", stage.last_prompt());
    assert_eq!(open_halves(&stage), 1);
}

#[test]
fn an_earlier_line_edited_back_to_the_same_words_is_a_new_request() {
    let stage = came_back_half_saved("Do both");
    stage.press(&["up"]);
    stage.app.type_text("x");
    stage.press(&["backspace", "down"]);
    must_be_a_new_request(&stage, "Do both");
}

#[test]
fn words_typed_while_the_request_ran_are_an_addition_and_the_returned_ones_are_not_repeated() {
    fn half_then_breaks_when_told(text: &str, voice: &mut Voice) {
        if text.contains(ONLY_THE_REST) {
            return voice.say("The rest is done");
        }
        voice.add("Own half");
        voice.say("Going on");
        voice.wait_to_be_stopped();
        voice.problem = Some("the service is busy");
    }
    let stage = Stage::new(150, 44, half_then_breaks_when_told);
    stage.press(&["c"]);
    stage.ask("Do both");
    stage.wait("the answer begins", || stage.app.text().contains("Going on"));
    stage.app.type_text("Write to Ben");
    stage.press(&["ctrl+c"]);
    stage.wait("the words come back", || stage.ui.asked_text() == "Do both\nWrite to Ben");
    stage.must_show(&["Saved already: Own half", "Enter  ask for the rest and the new words"]);
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    let prompt = stage.last_prompt();
    assert!(prompt.contains(ONLY_THE_REST) && prompt.contains("(\"Do both\")"), "{prompt}");
    assert!(
        prompt.contains("The other words are new") && prompt.ends_with("Do both\nWrite to Ben"),
        "{prompt}"
    );
}

#[test]
fn a_retry_cut_off_with_nothing_new_saved_still_tells_what_the_first_try_saved() {
    fn half_then_endless(text: &str, voice: &mut Voice) {
        if text.contains(ONLY_THE_REST) {
            voice.say("Going on");
            voice.wait_to_be_stopped();
        } else {
            breaks_off_once(text, voice);
        }
    }
    let stage = started_with(half_then_endless, came_back_half_saved("Do both"));
    stage.press(&["enter"]);
    stage.wait("the answer begins", || stage.app.text().contains("Going on"));
    let Stage { folder, app, ui, .. } = stage;
    drop((app, ui));
    let stage = Stage::of_the_person(breaks_off_once, folder);
    stage.press(&["ctrl+l"]);
    stage.must_show(&["The last request was cut off", "Saved already: Own half", "Enter  ask for the rest"]);
    assert!(!stage.shows("Nothing of it"), "{}", stage.app.text());
}
