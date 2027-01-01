use super::*;
use life_core::Change;
use life_core::capture::understood_alone;
use life_tools::before_and_after::{APART, BeforeAndAfter, Does};
use life_tools::describe::before_and_after;

const KINDS: [&str; 5] = ["entry", "transaction", "measure", "item", "list"];
const MOST_PRESSES: usize = 30;
const LONG: &str = "Dinner with grandparents at the riverside restaurant downtown yesterday 900 usd";
const LINES: [&str; 14] = [
    "coffee 4.50 #food",
    "кофе 4,50 eur вчера #food",
    LONG,
    "Extraordinarily-long-unbroken-name-of-one-thing-that-fills-more-than-a-row 1234567.89 usd #food",
    "weight 82 fat 20",
    "weight 82.4 fat 20.5 waist 90 yesterday",
    "bp 124/79",
    "+1200 usd salary",
    "book Dune",
    "Call Anna tomorrow 10:30",
    "Позвонить Анне по поводу поездки в горы завтра 10:30 #calls",
    "Buy film for the old camera tomorrow #shopping",
    "Fix the door ~home",
    "taxi 12 usd yesterday",
];

impl Stage {
    fn changes_of(&self, line: &str) -> Vec<BeforeAndAfter> {
        let capture = self.ui.screen().with(|screen| understood_alone(line, TODAY, &screen.data.known));
        let changes: Vec<Change> = capture.unwrap_or_else(|| panic!("{line} is not understood")).changes;
        before_and_after(&changes, &self.store())
    }

    fn rows_of_the_preview(&self) -> Vec<String> {
        let shown = self.app.text();
        let in_the_window = |line: &str| -> Option<String> {
            let (_, row) = line.split_once("│  ▌").or_else(|| line.split_once(" ▌"))?;
            Some(row.split('│').next().unwrap_or(row).trim_end_matches(['█', '▀', '▄', ' ']).to_owned())
        };
        let rows = shown.lines().skip_while(|line| !line.contains("▌ Life understood"));
        rows.map_while(in_the_window).collect()
    }

    fn saved_records(&self) -> usize {
        KINDS.iter().map(|kind| self.count(kind)).sum()
    }
}

fn must_have_been_seen(seen: &[String], changes: &[BeforeAndAfter], about: &str) {
    for change in changes {
        let told = change.in_two_columns(true);
        let values = told.rows.iter().flat_map(|row| [row.quiet.as_str(), row.told.as_str()]);
        for value in values.flat_map(|text| text.split(APART)).map(str::trim).filter(|text| !text.is_empty())
        {
            assert!(seen.iter().any(|row| row.contains(value)), "{about}: {value:?} unseen in {seen:#?}");
        }
        let letters = |text: &str| text.split_whitespace().collect::<String>();
        let all: String = seen.iter().map(|row| letters(row)).collect();
        for word in told.name.split([' ', '-']) {
            assert!(all.contains(word), "{about}: {word:?} unseen in {seen:#?}");
        }
    }
}

fn save_by_reading(stage: &Stage, line: &str, about: &str) {
    let changes = stage.changes_of(line);
    let before = stage.saved_records();
    stage.app.type_text(line);
    stage.settle();
    assert!(stage.shows("▌ Life understood"), "{about}\n{}", stage.app.text());
    let mut seen: Vec<String> = Vec::new();
    for _ in 0..MOST_PRESSES {
        for row in stage.rows_of_the_preview() {
            if !seen.contains(&row) {
                seen.push(row);
            }
        }
        stage.press(&["enter"]);
        if stage.ui.asked_text().is_empty() {
            break;
        }
    }
    let new = changes.iter().filter(|change| change.does == Does::Adds).count();
    assert_eq!(stage.ui.asked_text(), "", "{about}\n{}", stage.app.text());
    assert_eq!(stage.saved_records(), before + new, "{about}\n{}", stage.app.text());
    assert!(stage.started.borrow().is_empty(), "{about}");
    must_have_been_seen(&seen, &changes, about);
}

#[test]
fn all_that_enter_saves_was_on_the_screen_before_in_every_size() {
    for (width, height) in [(40, 12), (60, 17), (80, 24), (130, 40), (200, 55)] {
        for line in LINES {
            let stage = Stage::new(width, height, echo);
            stage.press(&["c"]);
            save_by_reading(&stage, line, &format!("{line} at {width}x{height}"));
        }
    }
}

#[test]
fn all_that_enter_saves_was_on_the_screen_before_in_a_window_full_of_talk_and_after_resizing() {
    let stage = Stage::new(130, 40, echo);
    stage.press(&["c"]);
    for (at, line) in LINES.into_iter().enumerate() {
        let (width, height) = [(60, 17), (130, 40), (80, 24)][at % 3];
        stage.app.resize(width, height);
        stage.settle();
        save_by_reading(&stage, line, &format!("{line} at {width}x{height} among others"));
    }
}

#[test]
fn the_other_way_is_named_in_a_narrow_window_and_works_by_a_click() {
    let stage = Stage::new(60, 17, echo);
    let before = stage.saved_records();
    stage.press(&["c"]);
    stage.app.type_text("coffee 4.50 #food");
    stage.settle();
    stage.click_on("ask the assistant");
    stage.wait_for_the_end();
    assert_eq!(stage.saved_records(), before);
    assert!(stage.last_prompt().ends_with("coffee 4.50 #food"));
}

#[test]
fn a_preview_that_does_not_fit_is_read_down_to_its_end_before_it_is_saved() {
    let stage = Stage::new(40, 12, echo);
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.app.type_text(LONG);
    stage.settle();
    stage.must_show(&["more below", "Enter  down"]);
    stage.press(&["enter"]);
    assert_eq!(stage.count("transaction"), before);
    assert_eq!(stage.ui.asked_text(), LONG);
    for _ in 0..MOST_PRESSES {
        stage.press(&["enter"]);
    }
    assert_eq!(stage.count("transaction"), before + 1);
}

#[test]
fn enter_pressed_at_once_after_typing_saves_as_soon_as_the_preview_was_drawn() {
    let stage = Stage::new(150, 44, echo);
    let before = stage.count("transaction");
    stage.press(&["c"]);
    stage.app.type_text("coffee 4.50 #food");
    stage.app.press("enter");
    assert_eq!(stage.count("transaction"), before);
    stage.settle();
    assert_eq!(stage.count("transaction"), before + 1);
}

fn saves_one_and_breaks_off(text: &str, voice: &mut Voice) {
    if !text.contains("now whole") {
        if !text.contains("nothing") {
            voice.add("Own half");
        }
        voice.problem = Some("the service is busy");
    }
}

#[test]
fn what_broke_off_half_saved_is_asked_again_only_for_the_rest() {
    let stage = Stage::new(150, 44, saves_one_and_breaks_off);
    stage.press(&["c"]);
    stage.ask("Do both");
    stage.wait_for_the_end();
    assert_eq!(stage.ui.asked_text(), "Do both");
    stage.must_show(&["Saved already: Own half", "Enter  ask for the rest"]);
    assert!(!stage.shows("try again") && !stage.shows("save it as a task"));
    stage.app.type_text(" now whole");
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    let prompt = stage.last_prompt();
    assert!(prompt.contains("Life has saved these changes of it already") && prompt.contains("Own half"));
    assert!(prompt.ends_with("Do both now whole"), "{prompt}");
    stage.ask("Do both now whole");
    stage.wait_for_the_end();
    assert!(!stage.last_prompt().contains("Own half\","), "an answered request is over");
}

#[test]
fn what_was_taken_back_after_a_failure_is_not_called_saved() {
    let stage = Stage::new(150, 44, saves_one_and_breaks_off);
    stage.press(&["c"]);
    stage.ask("Do both");
    stage.wait_for_the_end();
    stage.press(&["ctrl+z"]);
    assert!(stage.ui.asked_text() == "Do both" && !stage.shows("ask for the rest"));
    stage.app.type_text(" now whole");
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert!(!stage.last_prompt().contains("Life has saved these changes of it already"));
}

#[test]
fn a_half_saved_request_is_known_again_when_it_comes_from_the_earlier_lines_or_after_a_new_start() {
    let stage = Stage::of_the_person(saves_one_and_breaks_off, filled_folder());
    stage.press(&["c"]);
    stage.ask("coffee 4.50 #food");
    assert!(stage.started.borrow().is_empty());
    stage.app.type_text("taxi 9 usd");
    stage.press(&["tab"]);
    stage.wait_for_the_end();
    stage.press(&["ctrl+c"]);
    assert_eq!(stage.ui.asked_text(), "");
    let before = stage.count("transaction");
    stage.press(&["up"]);
    assert_eq!(stage.ui.asked_text(), "taxi 9 usd");
    stage.must_show(&["Enter  ask for the rest"]);
    let Stage { folder, app, ui, .. } = stage;
    drop((app, ui));
    let stage = Stage::of_the_person(echo, folder);
    stage.press(&["c"]);
    stage.press(&["ctrl+c", "c", "up"]);
    assert_eq!(stage.ui.asked_text(), "taxi 9 usd");
    stage.must_show(&["Enter  ask for the rest"]);
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert!(stage.last_prompt().contains("Life has saved these changes of it already"));
    assert_eq!(stage.count("transaction"), before);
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
    let stage = Stage::new(150, 44, saves_one_and_breaks_off);
    stage.press(&["c"]);
    stage.ask("Do nothing");
    stage.wait_for_the_end();
    stage.must_show(&["Nothing of it was saved", "Enter  try again", "Tab  save it as a task"]);
}

#[test]
fn a_window_that_was_only_opened_and_closed_keeps_the_newer_draft_of_another() {
    let folder = filled_folder();
    let draft = folder.path().join("state/assistant/draft.txt");
    std::fs::create_dir_all(draft.parent().unwrap()).unwrap();
    std::fs::write(&draft, "old").unwrap();
    let stage = Stage::of_the_person(echo, folder);
    std::fs::write(&draft, "a long thought that must not be lost").unwrap();
    stage.press(&["ctrl+l", "ctrl+l"]);
    stage.ui.keep_what_is_typed();
    assert_eq!(std::fs::read_to_string(&draft).unwrap(), "a long thought that must not be lost");
    stage.press(&["ctrl+l"]);
    stage.app.type_text(" and new");
    stage.ui.keep_what_is_typed();
    assert_eq!(std::fs::read_to_string(&draft).unwrap(), "old and new");
}

#[test]
fn a_mention_in_a_request_that_was_cut_off_still_names_its_record() {
    fn goes_on(_: &str, voice: &mut Voice) {
        voice.say("Going on");
        voice.wait_to_be_stopped();
    }
    let stage = Stage::of_the_person(goes_on, filled_folder());
    stage.press(&["c"]);
    stage.app.type_text("What blocks @launch");
    stage.press(&["tab", "enter"]);
    stage.wait("the answer begins", || stage.app.text().contains("Going on"));
    let Stage { folder, app, ui, .. } = stage;
    drop((app, ui));
    let stage = Stage::of_the_person(echo, folder);
    stage.press(&["c"]);
    assert_eq!(stage.ui.asked_text(), "What blocks @Launch the product");
    stage.press(&["enter"]);
    stage.wait_for_the_end();
    assert!(stage.last_prompt().contains(", ref "), "{}", stage.last_prompt());
}
