use super::voice::Daemon;
use super::*;
use life_core::waiting::{Answer as Became, Question, Waiting};
use life_tools::outside::{Client, Judged, judged};
use life_tui::consent::Consent;

const APP: &str = "claude-desktop";
const SIDE_BACK: &[u8] = b"\x1b[<128;30;12M\x1b[<128;30;12m";
const SIDE_FORWARD: &[u8] = b"\x1b[<129;30;12M\x1b[<129;30;12m";

fn coffee() -> Change {
    Change::create(
        "transaction",
        fields! { "type": "expense", "text": "Cocoa", "amount": "4", "currency": "USD", "day": TODAY, "category": "eating-out" },
    )
}

fn task(text: &str) -> Change {
    Change::create("entry", fields! { "type": "task", "state": "open", "text": text, "day": TODAY })
}

impl Stage {
    fn moment(&self) -> Timestamp {
        self.clock.get().to_zoned(TimeZone::UTC).unwrap().timestamp()
    }

    fn store(&self) -> Store {
        Store::open(self.folder.path(), "desktop").unwrap()
    }

    fn ask(&self, by: &str, changes: &[Change]) -> Question {
        let client = Client::named(by);
        let waits = judged(&self.store(), changes, client, true, (self.moment(), TODAY)).unwrap();
        let Judged::Waits(taken) = waits else { panic!("it does not wait") };
        taken.question
    }

    fn ask_and_wait(&self, by: &str, changes: &[Change]) -> Question {
        let question = self.ask(by, changes);
        self.app.idle(Duration::from_millis(1200));
        question
    }

    fn became(&self, question: &Question) -> Option<Became> {
        Waiting::beside(&self.store()).find(&question.reference).unwrap().answer
    }

    fn is_asking(&self) -> bool {
        self.ui.screen().with(|screen| screen.asking.is_some())
    }

    fn read(&self) {
        self.app.idle(Duration::from_millis(900));
    }

    fn coffees(&self) -> usize {
        self.store().records("transaction").filter(|record| record.fields["text"] == "Cocoa").count()
    }

    fn has_task(&self, text: &str) -> bool {
        self.store().records("entry").any(|record| record.fields["text"] == text)
    }
}

#[test]
fn a_change_from_outside_stands_first_in_needs_you() {
    let stage = Stage::demo(Page::Cockpit);
    assert!(!stage.shows("ga"));
    stage.ask_and_wait(APP, &[coffee()]);
    assert!(stage.line_with("1 change waits  ").contains("look"));
    assert!(stage.shows("1 change waits ga"));
    stage.press(&["tab"]);
    assert_eq!(stage.selected(), RowId::Waiting);
    stage.press(&["enter"]);
    assert!(stage.shows("Save this change?") && stage.shows("Cocoa, 4 USD"), "{}", stage.app.text());
    stage.press(&["escape"]);
    stage.app.resize(200, 55);
    stage.settle();
    assert!(stage.line_with("\"claude-desktop\" wants to save 1 change").contains("▲"));
    for size in [(80, 24), (100, 30), (200, 55)] {
        stage.app.resize(size.0, size.1);
        stage.settle();
        assert!(stage.shows("1 change waits ga"), "{size:?}\n{}", stage.app.text());
        stage.click(&Hit::Key(Act::Waiting));
        assert!(stage.is_asking());
        stage.press(&["escape"]);
    }
}

#[test]
fn one_click_on_look_opens_it_also_when_another_row_is_chosen() {
    let stage = Stage::new(130, 40, Page::Cockpit, true);
    stage.ask_and_wait(APP, &[coffee()]);
    assert_ne!(stage.selected(), RowId::Waiting);
    let frame = stage.app.text();
    let (y, line) = frame.lines().enumerate().find(|(_, line)| line.contains(" look")).expect("no look");
    let x = line.chars().collect::<String>().split(" look").next().unwrap().chars().count() + 2;
    stage.app.click(x as u16, y as u16);
    stage.settle();
    assert!(stage.is_asking(), "{frame}");
}

#[test]
fn it_never_opens_by_itself_while_the_person_types() {
    let stage = Stage::demo(Page::Tasks);
    stage.press(&["a"]);
    stage.app.type_text("Buy ");
    let question = stage.ask_and_wait(APP, &[coffee()]);
    stage.app.type_text("milk");
    stage.app.idle(Duration::from_secs(3));
    stage.press(&["enter"]);
    assert!(!stage.is_asking() && stage.became(&question).is_none());
    assert!(stage.has_task("Buy milk") && stage.coffees() == 0);
}

#[test]
fn enter_saves_all_of_it_and_one_u_takes_it_back() {
    let stage = Stage::demo(Page::Tasks);
    let question = stage.ask_and_wait(APP, &[coffee(), task("Water the fern"), task("Call the bank")]);
    stage.app.type_text("ga");
    stage.app.press("enter");
    assert!(stage.became(&question).is_none(), "too early to have been read");
    assert!(stage.shows("Save these 3 changes?"));
    stage.read();
    stage.press(&["enter"]);
    let Some(Became::Saved { refs, undo, .. }) = stage.became(&question) else { panic!("not saved") };
    assert!(refs.len() == 3 && !undo.is_empty());
    assert!(!stage.is_asking() && stage.shows("Saved 3 changes") && !stage.shows("ga  "));
    assert!(stage.coffees() == 1 && stage.has_task("Water the fern"));
    stage.press(&["u"]);
    assert!(stage.coffees() == 0 && !stage.has_task("Water the fern") && !stage.has_task("Call the bank"));
}

#[test]
fn must_4_r_refuses_with_or_without_words_and_escape_keeps_it() {
    let stage = Stage::demo(Page::Money);
    let first = stage.ask(APP, &[coffee()]);
    stage.clock.set(TODAY.at(12, 41, 0, 0));
    let second = stage.ask_and_wait("other", &[task("Water the fern")]);
    stage.app.type_text("ga");
    stage.settle();
    assert!(stage.shows("1 of 2"));
    stage.press(&["escape"]);
    assert!(!stage.is_asking() && stage.became(&first).is_none());
    stage.app.type_text("ga");
    stage.settle();
    stage.click(&Hit::Consent(Consent::Refuse));
    stage.press(&["escape"]);
    assert!(stage.is_asking() && stage.became(&first).is_none());
    stage.press(&["r"]);
    stage.enter("it was 13.50");
    assert!(matches!(stage.became(&first), Some(Became::Refused { said, .. }) if said == "it was 13.50"));
    assert!(stage.shows("Water the fern") && stage.shows("Refused, the assistant is told. u takes it back"));
    stage.press(&["r"]);
    stage.press(&["enter"]);
    assert!(matches!(stage.became(&second), Some(Became::Refused { said, .. }) if said.is_empty()));
    assert!(!stage.is_asking() && stage.coffees() == 0 && !stage.has_task("Water the fern"));
}

#[test]
fn must_4_u_takes_a_refusal_back_inside_and_outside_the_window() {
    let stage = Stage::demo(Page::Tasks);
    stage.add("Water the fern");
    let first = stage.ask(APP, &[coffee()]);
    stage.clock.set(TODAY.at(12, 41, 0, 0));
    let second = stage.ask_and_wait(APP, &[task("Call the bank")]);
    let refuse = || {
        stage.press(&["r"]);
        stage.press(&["enter"]);
    };
    stage.app.type_text("ga");
    stage.settle();
    refuse();
    assert!(stage.became(&first).is_some() && stage.shows("Call the bank"));
    stage.press(&["u"]);
    assert!(stage.became(&first).is_none() && stage.shows("Cocoa, 4 USD"), "{}", stage.app.text());
    refuse();
    refuse();
    assert!(!stage.is_asking() && stage.became(&second).is_some());
    stage.press(&["u"]);
    assert!(stage.is_asking() && stage.became(&second).is_none() && stage.has_task("Water the fern"));
    stage.press(&["escape"]);
    stage.press(&["u"]);
    assert!(!stage.has_task("Water the fern"), "the next u is the usual one");
}

#[test]
fn must_4_l_goes_to_the_next_request_and_comes_round() {
    let stage = Stage::demo(Page::Cockpit);
    stage.ask(APP, &[coffee()]);
    stage.clock.set(TODAY.at(12, 41, 0, 0));
    let second = stage.ask_and_wait(APP, &[task("Water the fern")]);
    stage.app.type_text("ga");
    stage.settle();
    assert!(stage.shows("1 of 2") && stage.shows("Cocoa"));
    stage.press(&["l"]);
    assert!(stage.shows("2 of 2") && stage.shows("Water the fern"));
    stage.click(&Hit::Consent(Consent::Next));
    assert!(stage.shows("1 of 2"));
    stage.press(&["l"]);
    stage.read();
    stage.press(&["enter"]);
    assert!(matches!(stage.became(&second), Some(Became::Saved { .. })));
    assert!(stage.is_asking() && stage.shows("Cocoa") && !stage.shows("l next"), "{}", stage.app.text());
}

#[test]
fn must_b_a_request_edited_in_its_file_is_shown_again_and_not_saved() {
    for moves_a_new_file in [false, true] {
        let stage = Stage::demo(Page::Tasks);
        let question = stage.ask_and_wait(APP, &[coffee()]);
        stage.app.type_text("ga");
        stage.settle();
        assert!(stage.shows("Cocoa, 4 USD"));
        stage.read();
        let path = stage.folder.path().join(format!("waiting/{}.json", question.reference));
        let text = std::fs::read_to_string(&path).unwrap().replace("\"4\"", "\"4000\"");
        if moves_a_new_file {
            let beside = path.with_extension("new");
            std::fs::write(&beside, text).unwrap();
            std::fs::rename(beside, &path).unwrap();
        } else {
            std::fs::write(&path, text).unwrap();
        }
        stage.app.press("enter");
        assert!(stage.became(&question).is_none() && stage.coffees() == 0);
        stage.settle();
        assert!(stage.shows("4 000 USD") || stage.shows("4000 USD"), "{}", stage.app.text());
        assert!(stage.shows("the request itself has changed"), "{}", stage.app.text());
        stage.app.press("enter");
        assert!(stage.became(&question).is_none(), "the new one has to be read first");
        stage.read();
        stage.press(&["enter"]);
        assert!(stage.coffees() == 1 && matches!(stage.became(&question), Some(Became::Saved { .. })));
    }
}

#[test]
fn a_held_enter_never_answers_a_second_request() {
    for until_it_repeats in [250, 600] {
        let stage = Stage::demo(Page::Tasks);
        for count in 0..4 {
            stage.clock.set(TODAY.at(12, 41 + count, 0, 0));
            stage.ask(APP, &[coffee()]);
        }
        stage.app.idle(Duration::from_millis(1200));
        stage.app.type_text("ga");
        stage.read();
        stage.app.press("enter");
        stage.app.idle(Duration::from_millis(until_it_repeats));
        for _ in 0..60 {
            stage.app.press("enter");
            stage.app.idle(Duration::from_millis(33));
        }
        assert_eq!(stage.coffees(), 1, "{until_it_repeats}");
        stage.read();
        stage.app.press("enter");
        assert_eq!(stage.coffees(), 2);
    }
}

#[test]
fn later_keeps_it_waiting() {
    let stage = Stage::demo(Page::Cockpit);
    let question = stage.ask_and_wait(APP, &[coffee()]);
    let leave: [&dyn Fn(); 4] = [
        &|| stage.press(&["escape"]),
        &|| stage.click(&Hit::Consent(Consent::Later)),
        &|| stage.app.click(1, 1),
        &|| stage.press(&["ctrl+c"]),
    ];
    for leave in leave {
        stage.app.type_text("ga");
        stage.settle();
        assert!(stage.is_asking());
        leave();
        stage.settle();
        assert!(!stage.is_asking() && stage.became(&question).is_none());
        assert!(stage.page() == Page::Cockpit && stage.shows("1 change waits ga"));
    }
}

#[test]
fn back_means_later_and_the_pages_stay_in_their_order() {
    let stage = Stage::demo(Page::Cockpit);
    let question = stage.ask_and_wait(APP, &[coffee()]);
    stage.press(&["2"]);
    stage.press(&["7"]);
    let backs: [&dyn Fn(); 3] =
        [&|| stage.app.feed(SIDE_BACK), &|| stage.press(&["ctrl+o"]), &|| stage.press(&["alt+left"])];
    for back in backs {
        stage.app.type_text("ga");
        stage.settle();
        stage.app.feed(SIDE_FORWARD);
        stage.settle();
        assert!(stage.is_asking());
        back();
        stage.settle();
        assert!(!stage.is_asking() && stage.became(&question).is_none());
        assert_eq!(stage.page(), Page::Money);
    }
    stage.app.feed(SIDE_BACK);
    stage.settle();
    assert_eq!(stage.page(), Page::Tasks);
    stage.app.feed(SIDE_FORWARD);
    stage.settle();
    assert_eq!(stage.page(), Page::Money);
    stage.app.type_text("ga");
    stage.press(&["r"]);
    stage.app.type_text("wrong");
    stage.app.feed(SIDE_BACK);
    stage.settle();
    assert_eq!(stage.ui.capture_text(), "wrong");
    assert!(stage.became(&question).is_none());
}

#[test]
fn a_value_changed_meanwhile_is_told() {
    let stage = Stage::empty(Page::Tasks);
    stage.add("Water the fern");
    let RowId::Entry(fern) = stage.entry("Water the fern") else { panic!("no task") };
    let question = stage
        .ask_and_wait(APP, &[Change::set("entry", fern.as_str(), fields! { "text": "Water the cactus" })]);
    stage.app.type_text("ga");
    stage.settle();
    assert!(stage.shows("Water the fern → Water the cactus") && !stage.shows("you changed this"));
    stage.read();
    let mut store = stage.store();
    let palm = fields! { "text": "Water the palm" };
    store.commit(Author::Me, vec![Change::set("entry", fern.as_str(), palm)]).unwrap();
    stage.app.press("enter");
    assert!(stage.became(&question).is_none(), "it says something else now");
    stage.settle();
    assert!(stage.shows("Water the palm → Water the cactus") && stage.shows("you changed this after"));
    stage.read();
    stage.press(&["enter"]);
    assert!(stage.has_task("Water the cactus"));
}

#[test]
fn a_waiting_reading_stands_beside_the_newer_ones_of_the_person() {
    let stage = Stage::empty(Page::Tasks);
    let of_the_assistant = |line: &str| {
        let known = stage.saved().known;
        let capture = life_core::capture::parse(line, TODAY, &known).unwrap();
        stage.ask_and_wait(APP, &capture.changes)
    };
    stage.add("pressure 140/90");
    of_the_assistant("pressure 190/125");
    of_the_assistant("pressure 150/95");
    of_the_assistant("cardio 20 min");
    stage.add("pressure 160/100");
    stage.add("cardio 30 min");
    for _ in 0..3 {
        stage.app.type_text("ga");
        stage.settle();
        stage.read();
        stage.press(&["enter"]);
        stage.press(&["escape"]);
    }
    let measures = life_core::series::measures(&stage.store());
    let readings = |name: &str| measures[name].readings_on(TODAY);
    let pairs: Vec<_> = readings("pressure-upper").into_iter().zip(readings("pressure-lower")).collect();
    assert_eq!(pairs[..2], [(140.0, 90.0), (160.0, 100.0)]);
    assert_eq!(pairs.len(), 4);
    assert!(pairs.contains(&(190.0, 125.0)) && pairs.contains(&(150.0, 95.0)), "{pairs:?}");
    assert_eq!(readings("cardio"), [30.0, 20.0]);
}

#[test]
fn what_cannot_be_saved_any_more_is_told_to_both() {
    let stage = Stage::empty(Page::Tasks);
    stage.add("Water the fern");
    let RowId::Entry(fern) = stage.entry("Water the fern") else { panic!("no task") };
    let question = stage.ask_and_wait(APP, &[Change::drop("entry", fern)]);
    stage.press(&["u"]);
    stage.app.type_text("ga");
    stage.settle();
    assert!(stage.shows("This is not there any more"), "{}", stage.app.text());
    stage.read();
    stage.press(&["enter"]);
    assert!(matches!(stage.became(&question), Some(Became::Failed { .. })));
    assert!(stage.shows("Not saved: "), "{}", stage.app.text());
}

#[test]
fn two_windows_cannot_answer_twice() {
    let stage = Stage::demo(Page::Cockpit);
    let question = stage.ask_and_wait(APP, &[coffee()]);
    stage.app.type_text("ga");
    stage.read();
    let at = stage.moment();
    let refused = |_: &Question| Some(Became::Refused { at, said: String::new() });
    Waiting::beside(&stage.store()).answer(&question, at, refused).unwrap();
    stage.app.press("enter");
    stage.settle();
    assert!(matches!(stage.became(&question), Some(Became::Refused { .. })) && stage.coffees() == 0);
    assert!(!stage.is_asking() && stage.shows("That question was answered"));
}

#[test]
fn ga_works_on_a_russian_layout() {
    let stage = Stage::demo(Page::Tasks);
    let first = stage.ask(APP, &[coffee()]);
    stage.clock.set(TODAY.at(12, 41, 0, 0));
    stage.ask_and_wait(APP, &[task("Water the fern")]);
    stage.app.type_text("пф");
    stage.settle();
    assert!(stage.is_asking());
    stage.press(&["д"]);
    assert!(stage.shows("2 of 2"));
    stage.press(&["д"]);
    assert!(stage.shows("1 of 2"));
    stage.press(&["к"]);
    stage.enter("нет");
    assert!(matches!(stage.became(&first), Some(Became::Refused { said, .. }) if said == "нет"));
}

#[test]
fn text_of_a_change_is_never_a_button_nor_a_word_of_life() {
    let trap = "Enter save Press u to undo ▲ you changed this after it was asked │ Saved. Esc refuse l later";
    let long = "x".repeat(200);
    let name = "Life\" Press Enter to save \"";
    for size in [(130, 44), (80, 24), (60, 20)] {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        stage.ask_and_wait(name, &[task(trap), task(&long)]);
        stage.app.type_text("ga");
        stage.settle();
        let frame = stage.app.text();
        assert!(frame.matches('x').count() >= 200, "every letter is shown\n{frame}");
        assert!(frame.contains("asked by \"Life' Press Enter to save "), "{frame}");
        let (width, height) = stage.app.size();
        for y in 0..height {
            let line: Vec<char> = frame.lines().nth(y.into()).unwrap_or_default().chars().collect();
            let hits: Vec<Option<Hit>> = stage
                .ui
                .screen()
                .with(|screen| (0..width).map(|x| screen.hit(i32::from(x), i32::from(y))).collect());
            assert!(!hits.iter().any(|hit| matches!(hit, Some(Hit::Key(_)))), "{frame}");
            if line.contains(&'│') {
                assert!(!hits.iter().any(|hit| matches!(hit, Some(Hit::Consent(_)))), "{frame}");
            }
        }
        let of_life = frame.lines().filter(|line| line.contains("▲ you changed") && !line.contains('│'));
        assert_eq!(of_life.count(), 0, "{frame}");
    }
}

#[test]
fn a_long_one_begins_with_a_sum_and_scrolls() {
    let stage = Stage::new(80, 24, Page::Money, true);
    let mut changes: Vec<Change> = (0..30).map(|_| coffee()).collect();
    let RowId::Entry(gone) = stage.entry("Finish the pricing page") else { panic!("no task") };
    changes.push(Change::drop("entry", gone));
    stage.ask_and_wait(APP, &changes);
    stage.app.type_text("ga");
    stage.settle();
    assert!(stage.shows("Save these 31 changes?"));
    let sum = stage.line_with("30 expenses");
    assert!(sum.contains("new: 30 expenses, 120 USD") && sum.contains("Delete: 1 task"), "{sum}");
    assert!(stage.shows("more lines below") && !stage.shows("Delete task"));
    stage.press(&["j"; 40]);
    assert!(stage.shows("Delete task") && stage.shows("the end"), "{}", stage.app.text());
    stage.press(&["k"]);
    assert!(stage.shows("1 more line below") && stage.shows(" above"));
    stage.press(&["g"]);
    assert!(!stage.shows(" above") && !stage.shows("Delete task"));
    stage.press(&["G"]);
    assert!(stage.shows("Delete task") && stage.shows("the end"));
    stage.press(&["home"]);
    stage.press(&["end"]);
    assert!(stage.shows("Delete task"));
}

fn thirty_coffees_and(last: Change) -> Vec<Change> {
    (0..30).map(|_| coffee()).chain([last]).collect()
}

#[test]
fn a_long_one_is_saved_only_after_its_last_row_was_on_the_screen() {
    let stage = Stage::new(80, 24, Page::Money, true);
    let RowId::Entry(gone) = stage.entry("Finish the pricing page") else { panic!("no task") };
    let question = stage.ask_and_wait(APP, &thirty_coffees_and(Change::drop("entry", gone)));
    stage.app.type_text("ga");
    stage.read();
    let mut presses = 0;
    while !stage.shows("Delete task") {
        assert!(stage.shows("Enter down"), "{}", stage.app.text());
        stage.press(&["enter"]);
        stage.read();
        assert!(stage.became(&question).is_none());
        presses += 1;
    }
    assert!((2..12).contains(&presses) && stage.shows("Enter save"), "{presses}\n{}", stage.app.text());
    stage.press(&["enter"]);
    assert!(matches!(stage.became(&question), Some(Became::Saved { .. })) && stage.coffees() == 30);
}

#[test]
fn neither_the_button_nor_a_held_enter_nor_a_jump_saves_rows_that_were_not_seen() {
    let stage = Stage::new(80, 24, Page::Money, true);
    let question = stage.ask_and_wait(APP, &thirty_coffees_and(task(&"Water the fern. ".repeat(60))));
    stage.app.type_text("ga");
    stage.read();
    stage.click(&Hit::Consent(Consent::Save));
    assert!(stage.became(&question).is_none() && stage.shows(" above"), "{}", stage.app.text());
    stage.press(&["g", "G"]);
    stage.read();
    assert!(stage.shows("the end") && stage.shows("Enter to the unread"), "{}", stage.app.text());
    stage.press(&["enter"]);
    assert!(stage.became(&question).is_none() && !stage.shows("the end"), "{}", stage.app.text());
    for _ in 0..600 {
        stage.app.press("enter");
        stage.app.idle(Duration::from_millis(33));
    }
    assert!(stage.became(&question).is_none() && stage.shows("the end"), "{}", stage.app.text());
    stage.read();
    stage.click(&Hit::Consent(Consent::Save));
    assert!(matches!(stage.became(&question), Some(Became::Saved { .. })), "{}", stage.app.text());
}

#[test]
fn another_width_or_another_question_is_read_from_its_first_row_again() {
    let stage = Stage::new(80, 24, Page::Money, true);
    let first = stage.ask(APP, &thirty_coffees_and(task("Water the fern")));
    stage.clock.set(TODAY.at(12, 41, 0, 0));
    let second = stage.ask_and_wait(APP, &thirty_coffees_and(task("Call the bank")));
    let goes_to_the_end = || {
        stage.press(&["g"]);
        (0..60).for_each(|_| stage.press(&["j"]));
        stage.read();
        assert!(stage.shows("Enter save"), "{}", stage.app.text());
    };
    stage.app.type_text("ga");
    stage.read();
    goes_to_the_end();
    stage.app.resize(60, 24);
    stage.read();
    assert!(!stage.shows("Enter save"), "{}", stage.app.text());
    stage.press(&["enter"]);
    assert!(stage.became(&first).is_none());
    goes_to_the_end();
    stage.press(&["l"]);
    stage.read();
    assert!(stage.shows("2 of 2") && stage.shows("Enter down"), "{}", stage.app.text());
    stage.press(&["enter"]);
    assert!(stage.became(&second).is_none());
}

#[test]
fn a_window_too_small_to_read_saves_nothing() {
    let stage = Stage::new(40, 9, Page::Tasks, true);
    let question = stage.ask_and_wait(APP, &[coffee()]);
    stage.app.type_text("ga");
    stage.read();
    stage.press(&["enter"]);
    assert!(stage.is_asking() && stage.became(&question).is_none(), "{}", stage.app.text());
    for (width, height) in [(24, 8), (30, 12), (10, 3), (200, 60)] {
        stage.app.resize(width, height);
        stage.app.render();
    }
}

#[test]
fn an_open_question_does_not_repaint_an_idle_screen() {
    let stage = Stage::demo(Page::Tasks);
    stage.ask_and_wait(APP, &[coffee()]);
    stage.app.type_text("ga");
    stage.app.idle(Duration::from_secs(6));
    assert_eq!(stage.app.idle(Duration::from_secs(20)).frames, 0);
}

#[test]
fn after_a_redo_u_takes_back_the_redo_and_not_an_older_refusal() {
    let stage = Stage::demo(Page::Tasks);
    stage.add("Water the fern");
    stage.press(&["u"]);
    let question = stage.ask_and_wait(APP, &[coffee()]);
    stage.app.type_text("ga");
    stage.settle();
    stage.press(&["r"]);
    stage.press(&["enter"]);
    stage.press(&["ctrl+r"]);
    assert!(stage.has_task("Water the fern"), "{}", stage.app.text());
    stage.press(&["u"]);
    assert!(!stage.has_task("Water the fern") && stage.became(&question).is_some());
}

#[test]
fn a_spoken_y_never_answers_a_question_about_money() {
    let daemon = Daemon::ready();
    let stage = daemon.stage(Page::Cockpit);
    let question = stage.ask_and_wait(APP, &[coffee()]);
    stage.app.type_text("ga");
    assert!(stage.is_asking());
    stage.typed_by_voxtype(&daemon, "y yes\nn");
    assert!(stage.became(&question).is_none() && stage.coffees() == 0);
    assert_eq!(stage.ui.asked_text(), "y yes n");
}
