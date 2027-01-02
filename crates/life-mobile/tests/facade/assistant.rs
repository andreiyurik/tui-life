use crate::phone::{DEVICE, Phone, TODAY, moment_in, texts};
use jiff::civil::{Date, date};
use jiff::{SignedDuration, Timestamp, Zoned};
use life_core::{Author, Change, Origin, Store, fields};
use life_mobile::{
    AskedLine, Assistant, CameFrom, CardState, Link, LinkError, Moment, RequestState, StepBack, UndoState,
    new_id_of_a_request,
};
use life_sync::{Home, Post, Reach, State};
use life_tools::describe::before_and_after;
use life_tools::errands::pocket::Pocket;
use life_tools::errands::shelf::{Errand, Shelf};
use life_tools::errands::{Asked, Hold, Stage, Standing};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};
use tempfile::TempDir;
use tokio::runtime::Runtime;
use tokio::sync::mpsc::unbounded_channel;

struct Laptop {
    folder: TempDir,
    runtime: Runtime,
}

impl Laptop {
    fn stays() -> Self {
        let laptop = Self { folder: TempDir::new().unwrap(), runtime: Runtime::new().unwrap() };
        let home = Home::new(laptop.folder.path().join("life"), "laptop", laptop.state());
        let post = laptop.runtime.block_on(Post::open(home.with_shelf(laptop.shelf()), Reach::Nearby));
        let (post, (sender, _)) = (Arc::new(post.unwrap()), unbounded_channel());
        laptop.runtime.spawn(async move { post.stay(sender).await });
        laptop
    }

    fn state(&self) -> State {
        State::in_folder(self.folder.path().join("sync"))
    }

    fn shelf(&self) -> Shelf {
        Shelf::in_folder(self.folder.path().join("requests"))
    }

    fn store(&self) -> Store {
        Store::open(self.folder.path().join("life"), "laptop").unwrap()
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut Errand)) {
        let all = self.shelf().all().unwrap();
        let from = &all.iter().find(|errand| errand.asked.id == id).unwrap().from;
        self.shelf().change(from, id, change).unwrap().unwrap();
    }

    fn save_for(&self, id: &str, text: &str) {
        let change = vec![Change::create("entry", fields! { "type": "task", "text": text, "state": "open" })];
        let mut store = self.store();
        let shown = before_and_after(&change, &store);
        let origin = Origin::of("test").said_in(Some(id));
        store.commit_from(Author::Llm, Some(origin), |_| Ok(change)).unwrap();
        self.change(id, |errand| {
            errand.note_what_was_saved(&shown);
            errand.stage = Stage::Done;
        });
    }
}

struct Hand {
    phone: Phone,
    link: Arc<Link>,
    assistant: Arc<Assistant>,
}

impl Hand {
    fn new() -> Self {
        let phone = Phone::new();
        let link = phone.link();
        let assistant = Assistant::of(phone.life.clone(), link.clone());
        Self { phone, link, assistant }
    }

    fn joined_to(laptop: &Laptop) -> Self {
        let hand = Self::new();
        let invited = laptop.state().invite().unwrap().unwrap();
        assert_eq!(hand.link.join(invited.code.to_string()).unwrap().unwrap().trouble, None);
        hand
    }

    fn join(&self, laptop: &Laptop) {
        let invited = laptop.state().invite().unwrap().unwrap();
        let began = Instant::now();
        while let Err(problem) = self.link.join(invited.code.to_string()) {
            assert!(matches!(problem, LinkError::Broken { .. }) && began.elapsed() < Duration::from_secs(10));
        }
    }

    fn ask(&self, words: &str) -> String {
        let id = new_id_of_a_request();
        self.assistant.ask(id.clone(), words.to_owned(), None, String::new(), moment()).unwrap();
        id
    }

    fn line(&self, id: &str) -> AskedLine {
        self.assistant.lines(TODAY).unwrap().into_iter().find(|line| line.id == id).unwrap()
    }

    fn talk(&self) {
        assert_eq!(self.assistant.talk(false, TODAY), Ok(true));
    }
}

fn asked(id: &str, words: &str, said_at: Zoned) -> Asked {
    Asked { id: id.to_owned(), words: words.to_owned(), said_at, goes: String::new(), planned: None }
}

fn moment() -> Moment {
    moment_in("Europe/London", 14, 20)
}

#[test]
fn a_plain_line_is_saved_by_the_phone_itself_and_taken_back() {
    let hand = Hand::new();
    let line = "coffee 4.50 usd".to_owned();
    let seen =
        hand.assistant.understand(line.clone(), CameFrom::Speak, TODAY, TODAY).unwrap().understood.unwrap();
    assert!(seen[0].rows[0].told.contains("4.50 USD"), "{seen:?}");
    let other = hand
        .assistant
        .understand("coffee 5 usd".to_owned(), CameFrom::Speak, TODAY, TODAY)
        .unwrap()
        .understood
        .unwrap();
    assert!(hand.assistant.save_as_understood(line.clone(), CameFrom::Speak, TODAY, other, TODAY).is_err());
    let said = hand.assistant.save_as_understood(line, CameFrom::Speak, TODAY, seen, TODAY).unwrap();
    assert!(matches!(said.back, StepBack::Undo { .. }), "{said:?}");
    hand.phone.undo();
    for (words, came_from) in [("вес 81.4.", CameFrom::Voice), ("weight 81.4", CameFrom::Speak)] {
        assert!(
            hand.assistant
                .understand(words.to_owned(), came_from, TODAY, TODAY)
                .unwrap()
                .understood
                .is_some()
        );
    }
    for words in ["move the dentist to Friday", "how much did I spend on coffee?"] {
        assert_eq!(
            hand.assistant.understand(words.to_owned(), CameFrom::Speak, TODAY, TODAY).unwrap().understood,
            None
        );
    }
    assert!(hand.assistant.lines(TODAY).unwrap().is_empty());
}

#[test]
fn a_line_with_two_sums_is_never_one_expense_and_is_kept_as_it_is_written() {
    let hand = Hand::new();
    let line = "spent 20 on lunch and 5 on the bus";
    let reading = hand.phone.read(line);
    assert!(reading.understood.is_none() && reading.has_several_sums);
    assert!(!hand.phone.read("how much did I spend this week?").has_several_sums);
    let friday = date(2027, 1, 1);
    hand.assistant.save_as_a_task(line.to_owned(), friday).unwrap();
    assert_eq!(texts(&hand.phone.day(friday)), [line]);
    let of_a_day = hand.assistant.understand("Buy film".to_owned(), CameFrom::Speak, friday, TODAY).unwrap();
    assert!(of_a_day.understood.is_some() && hand.phone.read("Buy film").understood.is_none());
}

#[test]
fn a_written_line_without_a_number_is_a_task_of_the_day_in_one_tap() {
    let hand = Hand::new();
    let friday = date(2027, 1, 1);
    let read = |line: &str, day: Date| {
        hand.assistant.understand(line.to_owned(), CameFrom::Write, day, TODAY).unwrap()
    };
    for line in ["Buy milk", "Move the dentist to Friday", "Позвонить маме"] {
        for day in [TODAY, friday] {
            let reading = read(line, day);
            assert!(reading.is_a_plain_task && reading.kind == "task", "{reading:?}");
            assert_eq!(reading.understood.unwrap()[0].name, line);
        }
    }
    let seen = read("Move the dentist to Friday", TODAY).understood.unwrap();
    let line = "Move the dentist to Friday".to_owned();
    let said = hand.assistant.save_as_understood(line.clone(), CameFrom::Write, TODAY, seen, TODAY).unwrap();
    assert_eq!(said.text, "Added task: Move the dentist to Friday, today");
    assert_eq!(texts(&hand.phone.day(TODAY)), [line]);
}

#[test]
fn a_written_line_with_a_number_that_is_not_understood_is_no_plain_task() {
    let hand = Hand::new();
    for (line, has_several_sums) in
        [("spent 20 on lunch and 5 on the bus", true), ("ask Anna about the 3 flats", false)]
    {
        let reading = hand.assistant.understand(line.to_owned(), CameFrom::Write, TODAY, TODAY).unwrap();
        assert!(reading.understood.is_none() && !reading.is_a_plain_task, "{reading:?}");
        assert_eq!(reading.has_several_sums, has_several_sums);
    }
    let note = "note the keys are at Anna's".to_owned();
    let reading = hand.assistant.understand(note, CameFrom::Write, TODAY, TODAY).unwrap();
    assert!(reading.understood.is_some() && !reading.is_a_plain_task, "{reading:?}");
}

#[test]
fn a_spoken_line_is_first_of_all_a_request() {
    let hand = Hand::new();
    for came_from in [CameFrom::Speak, CameFrom::Voice] {
        let reading = hand.assistant.understand("Buy milk".to_owned(), came_from, TODAY, TODAY).unwrap();
        assert!(reading.understood.is_none() && !reading.is_a_plain_task, "{reading:?}");
    }
}

#[test]
fn without_a_laptop_words_wait_and_can_be_taken_back_or_kept_as_a_task_once() {
    let hand = Hand::new();
    assert_eq!((hand.assistant.talk(false, TODAY), hand.assistant.destination()), (Ok(false), Ok(None)));
    let (first, second) = (hand.ask("Move the dentist"), hand.ask("Buy a boat\nSell the boat"));
    let line = hand.line(&first);
    assert_eq!((line.state, line.undo), (RequestState::WaitsForTheLaptop, UndoState::Nothing));
    assert!(line.may_take_back && line.may_keep_as_task && !line.may_ask_again);
    hand.assistant.take_back(first.clone()).unwrap();
    hand.assistant.keep_as_task(second.clone(), TODAY).unwrap();
    assert!(hand.assistant.keep_as_task(second, TODAY).is_err());
    assert!(hand.assistant.lines(TODAY).unwrap().is_empty());
    let store = Store::open(hand.phone.folder.path(), DEVICE).unwrap();
    assert_eq!(store.records("entry").count(), 2);
    assert_eq!(texts(&hand.phone.day(TODAY)), ["Buy a boat", "Sell the boat"]);
}

#[test]
fn words_that_wait_for_an_open_life_become_a_task_once_the_laptop_let_them_go() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let id = hand.ask("Move the dentist");
    hand.talk();
    let line = hand.line(&id);
    assert_eq!(line.state, RequestState::WaitsForLifeToOpen);
    assert!(line.may_take_back && line.may_keep_as_task && !line.may_hide);
    hand.assistant.keep_as_task(id.clone(), TODAY).unwrap();
    let line = hand.line(&id);
    assert_eq!(line.state, RequestState::Stopping);
    assert!(line.becomes_a_task && hand.phone.day(TODAY).entries.is_empty());
    hand.talk();
    assert!(hand.assistant.lines(TODAY).unwrap().is_empty());
    assert_eq!(texts(&hand.phone.day(TODAY)), ["Move the dentist"]);
    assert!(laptop.shelf().all().unwrap().iter().all(|errand| errand.stage == Stage::Stopped));
}

#[test]
fn an_answer_is_undone_as_a_whole_on_the_phone_once_it_has_come() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let id = hand.ask("Remind me about the boat");
    hand.talk();
    assert_eq!(hand.line(&id).state, RequestState::WaitsForLifeToOpen);
    laptop.save_for(&id, "Call Anna about the boat");
    hand.talk();
    let line = hand.line(&id);
    assert_eq!((line.state, line.undo), (RequestState::Done, UndoState::StillComing));
    assert!(!line.may_keep_as_task && line.saved[0].name.contains("Call Anna"));
    hand.link.sync().unwrap();
    assert_eq!(hand.line(&id).undo, UndoState::Undo);
    assert!(hand.assistant.undo(id.clone()).unwrap().text.starts_with("Taken back"));
    let line = hand.line(&id);
    assert!(line.undo == UndoState::Redo && line.is_undo_on_its_way && line.may_hide);
    let known = hand.link.laptop().unwrap().unwrap();
    assert_eq!(hand.phone.life.waiting(known, TODAY).unwrap(), ["Undone: Call Anna about the boat"]);
    hand.link.sync().unwrap();
    assert!(!hand.line(&id).is_undo_on_its_way);
    assert_eq!(laptop.store().records("entry").count(), 0);
    hand.assistant.redo(id.clone()).unwrap();
    assert_eq!(hand.line(&id).undo, UndoState::Undo);
    hand.assistant.hide(id.clone(), true).unwrap();
    assert!(hand.assistant.lines(TODAY).unwrap().is_empty());
    hand.assistant.hide(id.clone(), false).unwrap();
    assert_eq!(hand.line(&id).undo, UndoState::Undo);
}

#[test]
fn a_line_of_another_day_becomes_a_task_of_that_day_by_a_tap_and_by_itself() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let friday = date(2027, 1, 1);
    let ask = |words: &str| {
        let id = new_id_of_a_request();
        hand.assistant.ask(id.clone(), words.to_owned(), Some(friday), String::new(), moment()).unwrap();
        id
    };
    let by_a_tap = ask("Buy flowers");
    assert_eq!(hand.line(&by_a_tap).words, "Buy flowers");
    assert_eq!(hand.line(&by_a_tap).planned, Some(friday));
    hand.assistant.keep_as_task(by_a_tap, TODAY).unwrap();
    assert_eq!(texts(&hand.phone.day(friday)), ["Buy flowers"]);
    let by_itself = ask("Bring the candles");
    hand.talk();
    hand.assistant.keep_as_task(by_itself.clone(), TODAY).unwrap();
    assert!(hand.line(&by_itself).becomes_a_task);
    hand.talk();
    assert_eq!(texts(&hand.phone.day(friday)), ["Buy flowers", "Bring the candles"]);
    assert!(texts(&hand.phone.day(TODAY)).is_empty());
}

#[test]
fn what_becomes_a_task_does_so_by_itself_when_the_laptop_is_forgotten() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let id = hand.ask("Move the dentist");
    hand.talk();
    hand.assistant.keep_as_task(id.clone(), TODAY).unwrap();
    assert!(hand.line(&id).becomes_a_task);
    hand.link.forget().unwrap();
    assert_eq!(hand.assistant.talk(false, TODAY), Ok(false));
    assert_eq!(texts(&hand.phone.day(TODAY)), ["Move the dentist"]);
    assert!(hand.assistant.hide(new_id_of_a_request(), false).is_err());
}

#[test]
fn a_card_is_shown_whole_and_answered_by_name_only_after_it_was_seen_whole() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let id = hand.ask("Write that down about me");
    hand.talk();
    let long = format!("{} THE TAIL", "A harmless beginning of a long line. ".repeat(20));
    let change = vec![Change::create("entry", fields! { "type": "note", "text": long })];
    let shown = before_and_after(&change, &laptop.store());
    laptop.change(&id, |errand| {
        assert!(errand.ask(change, shown));
        errand.stage = Stage::Done;
    });
    hand.talk();
    let line = hand.line(&id);
    assert_eq!(line.state, RequestState::WaitsForYourYes);
    assert!(!line.may_take_back && !line.may_hide);
    let card = line.cards[0].clone();
    assert!(format!("{:?}", card.changes).contains("THE TAIL"), "{card:?}");
    let answer = |saw_whole| hand.assistant.answer_card(id.clone(), card.card.clone(), true, saw_whole);
    assert_eq!((answer(false), answer(true), answer(true)), (Ok(false), Ok(true), Ok(false)));
    assert_eq!(hand.line(&id).cards[0].state, CardState::YesIsOnItsWay);
    hand.talk();
    let decided = laptop.shelf().all().unwrap()[0].cards[0].decision;
    assert_eq!(decided, Some(true));
}

#[test]
fn the_phone_tells_where_words_go_and_asks_when_it_changed() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let seat = laptop.shelf().take_the_seat().unwrap().unwrap();
    let standing = Standing {
        is_open: true,
        who: Some("Claude API".to_owned()),
        goes: "goes to Anthropic".to_owned(),
        has_note: true,
        used_today: 3,
        most_a_day: Some(20),
    };
    laptop.shelf().put_standing(&standing).unwrap();
    let id = hand.ask("Move the dentist");
    hand.talk();
    let told = hand.assistant.destination().unwrap().unwrap();
    assert_eq!((told.laptop.as_str(), told.goes.as_str()), ("laptop", "goes to Anthropic"));
    assert_eq!((told.is_open, told.used_today, told.most_a_day), (true, 3, Some(20)));
    assert_eq!(hand.line(&id).state, RequestState::WaitsForItsTurn);
    laptop.change(&id, |errand| {
        errand.hold = Some(Hold::GoesElsewhere);
        errand.goes = "goes to Anthropic".to_owned();
    });
    hand.talk();
    let asks = RequestState::GoesElsewhere { goes: "goes to Anthropic".to_owned() };
    assert_eq!(hand.line(&id).state, asks);
    hand.assistant.let_it_go_there(id.clone(), "goes to Anthropic".to_owned()).unwrap();
    hand.talk();
    assert_eq!(laptop.shelf().all().unwrap()[0].asked.goes, "goes to Anthropic");
    drop(seat);
}

#[test]
fn a_long_talk_lets_data_through_and_ends_at_once_when_the_phone_is_put_away() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    hand.talk();
    let waiting = {
        let assistant = hand.assistant.clone();
        thread::spawn(move || assistant.talk(true, TODAY))
    };
    thread::sleep(Duration::from_millis(700));
    hand.phone.add("Written meanwhile");
    hand.link.sync().unwrap();
    assert_eq!(laptop.store().records("entry").count(), 1);
    assert!(!waiting.is_finished());
    let began = Instant::now();
    hand.assistant.leave();
    assert_eq!(waiting.join().unwrap(), Ok(true));
    assert!(began.elapsed() < Duration::from_secs(3));
    hand.link.sync().unwrap();
}

#[test]
fn a_request_nobody_answered_is_not_sent_by_itself_after_pairing_anew() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let id = hand.ask("Move the dentist");
    let pocket = Pocket::in_folder(hand.phone.state().join("errands"));
    let known = State::in_folder(hand.phone.state().join("sync")).devices().unwrap()[0].id.to_string();
    assert_eq!(pocket.carry(&known, Timestamp::now(), false).unwrap().asked.len(), 1);
    hand.link.forget().unwrap();
    hand.join(&laptop);
    hand.talk();
    assert!(laptop.shelf().all().unwrap().is_empty());
    let line = hand.line(&id);
    assert_eq!((line.state, line.may_ask_again), (RequestState::Lost, true));
}

#[test]
fn an_answered_request_the_laptop_lost_does_not_keep_the_two_talking_without_a_pause() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let id = hand.ask("Move the dentist");
    hand.talk();
    laptop.change(&id, |errand| errand.stage = Stage::Done);
    hand.talk();
    std::fs::remove_dir_all(laptop.folder.path().join("requests")).unwrap();
    hand.link.forget().unwrap();
    hand.join(&laptop);
    hand.talk();
    let waiting = {
        let assistant = hand.assistant.clone();
        thread::spawn(move || assistant.talk(true, TODAY))
    };
    thread::sleep(Duration::from_secs(1));
    assert!(!waiting.is_finished());
    hand.assistant.leave();
    assert_eq!(waiting.join().unwrap(), Ok(true));
    assert_eq!(hand.line(&id).state, RequestState::Done);
}

#[test]
fn an_answer_that_only_names_facts_has_nothing_to_undo_and_waits_for_nothing() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let id = hand.ask("Take back what you just added");
    hand.talk();
    laptop.change(&id, |errand| {
        errand.note("Taken back: Call Anna".to_owned());
        errand.stage = Stage::Done;
    });
    hand.talk();
    let line = hand.line(&id);
    assert_eq!((line.undo, line.may_keep_as_task, line.may_take_back), (UndoState::Nothing, false, false));
}

#[test]
fn a_second_weight_of_a_day_shows_the_one_it_replaces() {
    let hand = Hand::new();
    let weigh = |words: &str| {
        let seen = hand
            .assistant
            .understand(words.to_owned(), CameFrom::Speak, TODAY, TODAY)
            .unwrap()
            .understood
            .unwrap();
        hand.assistant
            .save_as_understood(words.to_owned(), CameFrom::Speak, TODAY, seen.clone(), TODAY)
            .unwrap();
        seen
    };
    weigh("weight 81.4");
    let seen = weigh("weight 80.9");
    let shown = format!("{:?}", seen[0].rows);
    assert!(shown.contains("81.4") && shown.contains("80.9"), "{shown}");
}

#[test]
fn a_phone_that_left_its_laptop_between_two_talks_can_pair_at_once() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    hand.talk();
    assert_eq!(hand.assistant.talk(true, TODAY), Ok(true));
    hand.link.forget().unwrap();
    assert_eq!(hand.assistant.talk(true, TODAY), Ok(false));
    let invited = laptop.state().invite().unwrap().unwrap();
    assert!(hand.link.join(invited.code.to_string()).is_ok());
}

#[test]
fn words_of_another_laptop_or_of_last_week_are_offered_and_never_dropped() {
    let laptop = Laptop::stays();
    let hand = Hand::joined_to(&laptop);
    let id = hand.ask("Move the dentist");
    hand.talk();
    hand.link.forget().unwrap();
    let line = hand.line(&id);
    assert_eq!(line.state, RequestState::LeftWithAnotherLaptop);
    assert!(line.may_ask_again && line.may_keep_as_task);
    let other = Laptop::stays();
    hand.join(&other);
    hand.talk();
    assert!(other.shelf().all().unwrap().is_empty());
    let again = hand.assistant.ask_again(id).unwrap();
    hand.talk();
    assert_eq!(other.shelf().all().unwrap()[0].asked.id, again);

    let week_ago = Zoned::now().checked_sub(SignedDuration::from_hours(8 * 24)).unwrap();
    let pocket = Pocket::in_folder(hand.phone.state().join("errands"));
    let old = new_id_of_a_request();
    pocket.ask(asked(&old, "Said last week", week_ago)).unwrap();
    hand.talk();
    let line = hand.line(&old);
    assert_eq!((line.state, line.may_ask_again), (RequestState::TooOld, false));
    hand.assistant.keep_as_task(old, TODAY).unwrap();
}
