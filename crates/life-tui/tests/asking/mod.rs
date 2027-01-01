use super::*;

#[test]
fn the_same_key_or_escape_closes_the_window_and_it_comes_back_as_it_was() {
    let stage = Stage::new(150, 44, echo);
    let alone = stage.app.text();
    for (open, close) in [
        ("c", "escape"),
        ("с", "escape"),
        ("ctrl+l", "ctrl+l"),
        ("ctrl+д", "ctrl+д"),
        ("f7", "f7"),
        ("f7", "ctrl+c"),
    ] {
        stage.press(&[open]);
        stage.must_show(&["Ask", "ask, or say what to change"]);
        stage.press(&[close]);
        assert_eq!(stage.app.text(), alone, "{open} {close}");
    }
    stage.press(&["ctrl+l"]);
    stage.ask("Hi there");
    stage.wait_for_the_end();
    stage.app.type_text("and then");
    stage.press(&["ctrl+l", "4"]);
    assert_eq!(stage.ui.screen().with(|screen| screen.page), Page::Journal);
    assert!(!stage.shows("Hi there"));
    stage.press(&["f7"]);
    stage.must_show(&["› Hi there", "Hello from the agent", "› and then"]);
    assert_eq!(stage.ui.asked_text(), "and then");
}

#[test]
fn the_window_opens_over_a_line_that_is_being_written_and_gives_it_back() {
    let stage = Stage::new(150, 44, echo);
    stage.press(&["a"]);
    stage.app.type_text("Call An");
    for key in ["ctrl+l", "f7"] {
        stage.press(&[key]);
        stage.must_show(&["ask, or say what to change"]);
        stage.app.type_text("x");
        stage.press(&["backspace", key]);
    }
    stage.app.type_text("na");
    stage.settle();
    assert_eq!(stage.ui.capture_text(), "Call Anna");
    assert_eq!(stage.ui.asked_text(), "");
}

#[test]
fn a_click_outside_the_window_closes_it_and_does_nothing_else() {
    let stage = Stage::new(150, 44, echo);
    stage.press(&["c"]);
    stage.app.type_text("half a tho");
    stage.app.click(25, 1);
    stage.settle();
    assert!(!stage.ui.is_window_open());
    assert_eq!(stage.ui.screen().with(|screen| screen.page), Page::Cockpit);
    stage.press(&["c"]);
    assert_eq!(stage.ui.asked_text(), "half a tho");
    stage.click_on("Ctrl+L");
    assert!(!stage.ui.is_window_open());
}

#[test]
fn a_tip_is_taken_by_key_and_by_click_and_goes_only_after_enter() {
    let stage = Stage::new(150, 44, echo);
    stage.ui.perform(Act::Go(Page::Money));
    stage.press(&["c", "down", "down", "up", "down", "enter"]);
    assert_eq!(stage.ui.asked_text(), "What did I spend most on?");
    stage.press(&["ctrl+c"]);
    stage.click_on("Which budgets are over?");
    assert_eq!(stage.ui.asked_text(), "Which budgets are over?");
    assert!(stage.sent("session/prompt").is_empty());
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert!(stage.last_prompt().ends_with("Which budgets are over?"));
}

const SIZES: [(u16, u16); 11] = [
    (200, 60),
    (120, 40),
    (100, 30),
    (99, 30),
    (80, 24),
    (60, 17),
    (60, 16),
    (40, 12),
    (30, 10),
    (12, 5),
    (1, 1),
];

#[test]
fn the_window_fits_every_size_with_and_without_a_proposal() {
    let stage = Stage::new(200, 60, spend);
    stage.press(&["c"]);
    for has_proposal in [false, true] {
        if has_proposal {
            stage.ask("Coffee");
            stage.wait_for_a_proposal();
        }
        for (width, height) in SIZES {
            stage.app.resize(width, height);
            stage.settle();
            for act in [Act::NextPane, Act::Help, Act::Close, Act::Ask, Act::Ask] {
                stage.ui.perform(act);
                stage.app.render();
            }
            stage.settle();
            let is_framed = width >= 60 && height >= 17;
            if width >= 30 && height >= 10 {
                stage.must_show(&["›"]);
                assert_eq!(stage.shows("Ctrl+L close"), is_framed, "{width}x{height}\n{}", stage.app.text());
            }
            if is_framed {
                stage.must_show(&["Claude Code, goes to Anthropic"]);
            }
            if has_proposal && height >= 10 && width >= 30 {
                stage.must_show(&["? coffee", "4 USD"]);
                assert!(stage.shows("Enter  save") || stage.shows("more below"), "{}", stage.app.text());
            }
        }
    }
}

fn several(text: &str, voice: &mut Voice) {
    let words = text.lines().last().unwrap_or_default();
    for line in words.split("; ") {
        voice.add(line);
    }
}

fn open_tasks(stage: &Stage) -> Vec<String> {
    let store = stage.store();
    let titles = store.records("entry").filter_map(|record| record.fields.get("text")?.as_str());
    let own = titles.filter(|title| title.starts_with("Own "));
    own.map(str::to_owned).collect()
}

#[test]
fn one_key_takes_back_all_that_one_request_did_and_the_next_goes_to_the_request_before_it() {
    let stage = Stage::new(150, 44, several);
    stage.press(&["c"]);
    stage.ask("Own one; Own two");
    stage.wait_for_the_end();
    stage.must_show(&["✓ Own one", "✓ Own two", "Ctrl+Z  takes all of it back"]);
    stage.ask("Own three");
    stage.wait_for_the_end();
    stage.must_show(&["✓ 2 changes", "✓ Own three", "Ctrl+Z  takes it back"]);
    stage.press(&["ctrl+я"]);
    assert_eq!(open_tasks(&stage).len(), 2);
    stage.must_show(&["× Own three", "Ctrl+Y  does it again"]);
    stage.press(&["ctrl+z"]);
    assert!(open_tasks(&stage).is_empty());
    stage.must_show(&["× taken back"]);
    stage.press(&["ctrl+z"]);
    assert!(open_tasks(&stage).is_empty());
    stage.press(&["ctrl+y"]);
    assert_eq!(open_tasks(&stage).len(), 2);
    stage.click_on("Ctrl+Y  does it again");
    assert_eq!(open_tasks(&stage).len(), 3);
    stage.click_on("Ctrl+Z  takes it back");
    assert_eq!(open_tasks(&stage).len(), 2);
}

#[test]
fn what_the_person_changed_since_stays_and_the_window_says_it() {
    let stage = Stage::new(150, 44, several);
    stage.press(&["c"]);
    stage.ask("Own one; Own two");
    stage.wait_for_the_end();
    let mut store = stage.store();
    let record = store
        .records("entry")
        .find(|record| record.fields.get("text").is_some_and(|title| title == "Own one"))
        .unwrap()
        .clone();
    let fields = json!({ "text": "Own one, by hand" }).as_object().unwrap().clone();
    store.commit(Author::Me, vec![life_core::Change::set("entry", &record.reference, fields)]).unwrap();
    stage.press(&["ctrl+z"]);
    assert_eq!(open_tasks(&stage), ["Own one, by hand"]);
    stage.must_show(&["Taken back: 1 of 2", "stays, you changed it after"]);
}

fn saves_and_goes_on(_: &str, voice: &mut Voice) {
    voice.add("Own early");
    voice.wait_to_be_stopped();
}

#[test]
fn a_request_that_is_still_at_work_is_stopped_before_it_is_taken_back() {
    let stage = Stage::new(150, 44, saves_and_goes_on);
    stage.press(&["c"]);
    stage.ask("Begin");
    stage.wait("the first change", || stage.app.text().contains("✓ Own early"));
    stage.press(&["ctrl+z"]);
    stage.must_show(&["Ctrl+C stops it, then Ctrl+Z takes it back"]);
    assert_eq!(open_tasks(&stage).len(), 1);
    stage.press(&["ctrl+c"]);
    stage.wait_for_the_end();
    stage.press(&["ctrl+z"]);
    assert!(open_tasks(&stage).is_empty());
}

#[test]
fn a_closed_window_leaves_a_sign_in_the_corner_until_it_is_opened_again() {
    let stage = Stage::new(150, 44, never_end);
    stage.press(&["c"]);
    stage.ask("Think");
    stage.wait("the answer begins", || stage.app.text().contains("Thinking about it"));
    assert!(!stage.shows("Ctrl+L  ask"));
    stage.press(&["ctrl+l"]);
    let last = |stage: &Stage| stage.app.text().trim_end().lines().last().unwrap().to_owned();
    assert!(last(&stage).contains("working   Ctrl+L"), "{}", last(&stage));
    stage.press(&["4"]);
    assert!(last(&stage).contains("working   Ctrl+L"), "{}", last(&stage));
    stage.click_on("Ctrl+L");
    assert!(stage.ui.is_window_open());
    stage.press(&["ctrl+c"]);
    stage.wait_for_the_end();
    stage.press(&["ctrl+l"]);
    assert!(!last(&stage).contains("Ctrl+L"), "{}", last(&stage));
}

fn answer_after_the_word(_: &str, voice: &mut Voice) {
    voice.wait_for_a_task("Now answer");
    voice.say("Here it is");
}

#[test]
fn an_answer_that_ended_behind_a_closed_window_is_told_in_the_corner() {
    let stage = Stage::new(80, 24, answer_after_the_word);
    stage.press(&["c"]);
    stage.ask("Think");
    stage.press(&["ctrl+l"]);
    save(&stage, "Now answer");
    stage.wait_for_the_end();
    stage.must_show(&["✓ answered   Ctrl+L"]);
    stage.press(&["f7"]);
    stage.must_show(&["Here it is"]);
    stage.press(&["f7"]);
    assert!(!stage.shows("answered"));
}

fn opens_money(text: &str, voice: &mut Voice) {
    match text.lines().last().unwrap_or_default() {
        "a wrong page" => voice.open(&json!({ "page": "kitchen" })),
        "a day" => voice.open(&json!({ "page": "journal", "day": "2026-12-20" })),
        "late" => {
            voice.wait_for_a_task("Now answer");
            voice.open(&json!({ "page": "money" }));
        }
        _ => voice.open(&json!({ "page": "money" })),
    }
}

#[test]
fn a_page_opened_by_the_assistant_is_seen_whole_over_a_strip_at_the_bottom() {
    let stage = Stage::new(130, 40, opens_money);
    stage.press(&["c"]);
    stage.ask("Show me the money");
    stage.wait_for_the_end();
    let page = || stage.ui.screen().with(|screen| screen.page);
    assert_eq!(page(), Page::Money);
    stage.must_show(&["→ opened Money", "The person sees money now.", "› type the next thing", "came in"]);
    assert!(!stage.shows("Ctrl+L close"));
    let lines: Vec<String> = stage.app.text().lines().map(str::to_owned).collect();
    let strip = lines.iter().position(|line| line.contains("→ opened Money")).unwrap();
    assert!(strip > 24, "{}", stage.app.text());
    stage.ask("a day");
    stage.wait_for_the_end();
    assert_eq!(page(), Page::Journal);
    assert_eq!(stage.ui.screen().with(|screen| screen.data.journal.day.to_string()), "2026-12-20");
    stage.ask("a wrong page");
    stage.wait_for_the_end();
    stage.must_show(&["there is no page"]);
    stage.app.click(25, 1);
    stage.settle();
    assert_eq!(page(), Page::Calendar);
    assert!(!stage.ui.is_window_open());
}

#[test]
fn no_page_opens_under_the_hands_of_a_person_who_does_something_else() {
    let stage = Stage::new(130, 40, opens_money);
    stage.press(&["c"]);
    stage.ask("late");
    stage.press(&["ctrl+l"]);
    save(&stage, "Now answer");
    stage.wait_for_the_end();
    assert_eq!(stage.ui.screen().with(|screen| screen.page), Page::Cockpit);
    stage.press(&["a"]);
    stage.app.type_text("Half a th");
    stage.press(&["ctrl+l"]);
    stage.must_show(&["The person closed the window"]);
    stage.ask("Show me the money");
    stage.wait_for_the_end();
    assert_eq!(stage.ui.screen().with(|screen| screen.page), Page::Cockpit);
    stage.press(&["ctrl+l"]);
    assert_eq!(stage.ui.capture_text(), "Half a th");
}

#[test]
fn one_waiting_request_is_taken_out_by_key_or_by_click_and_the_others_go_on_waiting() {
    let stage = Stage::new(150, 44, wait_for_the_task_in_the_message);
    stage.press(&["c"]);
    for text in ["until apples", "until pears", "until plums", "until figs"] {
        stage.ask(text);
    }
    stage.press(&["ctrl+x"]);
    assert_eq!(stage.ui.asked_text(), "until figs");
    stage.press(&["ctrl+c"]);
    assert!(stage.ui.is_assistant_busy());
}

#[test]
fn the_steps_are_folded_into_one_line_and_open_by_key_and_by_click() {
    fn look_around(_: &str, voice: &mut Voice) {
        for area in ["tasks", "money", "tasks"] {
            voice.tools.call("show", &json!({ "area": area })).unwrap();
        }
        voice.say("Done looking");
    }
    let stage = Stage::new(150, 44, look_around);
    stage.press(&["c"]);
    stage.ask("Look");
    stage.wait_for_the_end();
    stage.must_show(&["▸ looked at 2 things"]);
    assert!(!stage.shows("    money "), "{}", stage.app.text());
    stage.press(&["ctrl+щ"]);
    stage.must_show(&["▾ looked at 2 things", "    money "]);
    stage.click_on("▾ looked at 2 things");
    stage.must_show(&["▸ looked at 2 things"]);
}

#[test]
fn a_record_the_assistant_points_at_is_chosen_on_its_page() {
    fn point(_: &str, voice: &mut Voice) {
        let listed =
            voice.tools.call("list", &json!({ "kind": "entry", "text": "Back up the photos" })).unwrap();
        let found: Value = serde_json::from_str(listed.lines().next().unwrap()).unwrap();
        voice.open(&json!({ "page": "tasks", "ref": found["ref"] }));
    }
    let stage = Stage::new(130, 40, point);
    stage.press(&["c"]);
    stage.ask("Where are the photos?");
    stage.wait_for_the_end();
    let chosen = stage.ui.screen().with(|screen| screen.title_of(screen.selected().unwrap()));
    assert!(chosen.contains("Back up the photos"), "{chosen}\n{}", stage.app.text());
}

fn saves_when_asked_and_goes_on(text: &str, voice: &mut Voice) {
    if text.ends_with("save") {
        voice.add("Own early");
    }
    voice.say("Going on");
    voice.wait_to_be_stopped();
}

fn cut_off_while_asking(text: &str) -> Stage {
    let stage = Stage::of_the_person(saves_when_asked_and_goes_on, filled_folder());
    stage.press(&["c"]);
    stage.ask(text);
    stage.wait("the answer begins", || stage.app.text().contains("Going on"));
    let Stage { folder, app, ui, .. } = stage;
    drop((app, ui));
    Stage::of_the_person(echo, folder)
}

#[test]
fn a_request_cut_off_by_a_crash_is_told_at_the_next_start_and_can_be_taken_back() {
    let stage = cut_off_while_asking("Please save");
    stage.must_show(&["● did not finish   Ctrl+L"]);
    stage.press(&["ctrl+l"]);
    stage.must_show(&[
        "› Please save",
        "✓ Own early",
        "The last request was cut off",
        "Ctrl+Z  takes it back",
    ]);
    assert_eq!(stage.ui.asked_text(), "");
    stage.press(&["ctrl+z"]);
    assert!(open_tasks(&stage).is_empty());
    let Stage { folder, app, ui, .. } = stage;
    drop((app, ui));
    let stage = Stage::of_the_person(echo, folder);
    stage.press(&["ctrl+l"]);
    assert!(!stage.shows("cut off") && !stage.shows("did not finish"));
}

#[test]
fn a_request_cut_off_before_it_saved_anything_gives_its_words_back() {
    let stage = cut_off_while_asking("Just think");
    stage.press(&["ctrl+l"]);
    stage.must_show(&["The last request was cut off", "Nothing of it was saved"]);
    assert_eq!(stage.ui.asked_text(), "Just think");
}

#[test]
fn a_second_open_life_does_not_call_a_request_cut_off_that_is_still_at_work() {
    let stage = Stage::of_the_person(saves_when_asked_and_goes_on, filled_folder());
    stage.press(&["c"]);
    stage.ask("Please save");
    stage.wait("the answer begins", || stage.app.text().contains("Going on"));
    let path = stage.folder.path().join("state/assistant");
    let mut other = life_agent::talk::memory::Memory::in_folder(&path);
    assert_eq!(other.exchanges().len(), 1);
    assert!(other.take_what_was_cut_off().unwrap().is_empty());
}
