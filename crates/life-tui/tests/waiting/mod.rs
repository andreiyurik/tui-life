use super::*;
use life_agent::outside::waits_instead;
use life_core::waiting::{Answer as Became, Question, Waiting};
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
        waits_instead(&self.store(), changes, by, true, self.moment()).unwrap().unwrap()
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
        self.app.idle(Duration::from_millis(700));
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
    stage.press(&["l"]);
    stage.app.resize(200, 55);
    stage.settle();
    assert!(stage.line_with("\"claude-desktop\" wants to save 1 change").contains("▲"));
    for size in [(80, 24), (100, 30), (200, 55)] {
        stage.app.resize(size.0, size.1);
        stage.settle();
        assert!(stage.shows("1 change waits ga"), "{size:?}\n{}", stage.app.text());
        stage.click(&Hit::Key(Act::Waiting));
        assert!(stage.is_asking());
        stage.press(&["l"]);
    }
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
fn escape_refuses_and_r_sends_the_words_along() {
    let stage = Stage::demo(Page::Money);
    let first = stage.ask(APP, &[coffee()]);
    stage.clock.set(TODAY.at(12, 41, 0, 0));
    let second = stage.ask_and_wait("other", &[task("Water the fern")]);
    stage.app.type_text("ga");
    stage.settle();
    assert!(stage.shows("1 of 2"));
    stage.click(&Hit::Consent(Consent::SayWhy));
    stage.press(&["escape"]);
    assert!(stage.is_asking() && stage.became(&first).is_none());
    stage.press(&["r"]);
    stage.enter("it was 13.50");
    assert!(matches!(stage.became(&first), Some(Became::Refused { said, .. }) if said == "it was 13.50"));
    assert!(stage.shows("Water the fern") && stage.shows("\"claude-desktop\" will be told"));
    stage.press(&["escape"]);
    assert!(matches!(stage.became(&second), Some(Became::Refused { said, .. }) if said.is_empty()));
    assert!(!stage.is_asking() && stage.coffees() == 0 && !stage.has_task("Water the fern"));
}

#[test]
fn words_left_empty_go_back_to_the_question_and_not_past_it() {
    let stage = Stage::demo(Page::Cockpit);
    let question = stage.ask_and_wait(APP, &[coffee()]);
    stage.app.type_text("ga");
    stage.read();
    stage.app.press("r");
    stage.settle();
    stage.app.press("enter");
    stage.app.press("enter");
    stage.settle();
    assert!(stage.is_asking() && stage.became(&question).is_none());
}

#[test]
fn later_keeps_it_waiting() {
    let stage = Stage::demo(Page::Cockpit);
    let question = stage.ask_and_wait(APP, &[coffee()]);
    let leave: [&dyn Fn(); 4] = [
        &|| stage.press(&["l"]),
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
fn what_cannot_be_saved_any_more_is_told_to_both() {
    let stage = Stage::empty(Page::Tasks);
    stage.add("Water the fern");
    let RowId::Entry(fern) = stage.entry("Water the fern") else { panic!("no task") };
    let question = stage.ask_and_wait(APP, &[Change::drop("entry", fern)]);
    stage.press(&["u"]);
    stage.app.type_text("ga");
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
    let refused = |_: &Question| Became::Refused { at, said: String::new() };
    Waiting::beside(&stage.store()).answer(&question.reference, at, refused).unwrap().unwrap();
    stage.app.press("enter");
    stage.settle();
    assert!(matches!(stage.became(&question), Some(Became::Refused { .. })) && stage.coffees() == 0);
    assert!(!stage.is_asking() && stage.shows("That question was answered"));
}

#[test]
fn ga_works_on_a_russian_layout() {
    let stage = Stage::demo(Page::Tasks);
    let first = stage.ask_and_wait(APP, &[coffee()]);
    stage.app.type_text("пф");
    stage.settle();
    assert!(stage.is_asking());
    stage.press(&["д"]);
    assert!(!stage.is_asking());
    stage.app.type_text("пф");
    stage.settle();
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
    assert!(sum.contains("New: 30 expenses, 120 USD") && sum.contains("remove: 1 task"), "{sum}");
    assert!(stage.shows("more lines below") && !stage.shows("Remove task"));
    stage.press(&["j"; 40]);
    assert!(stage.shows("Remove task") && stage.shows("the end"), "{}", stage.app.text());
    stage.press(&["k"]);
    assert!(stage.shows("1 more line below"));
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
