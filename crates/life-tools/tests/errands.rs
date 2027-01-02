use jiff::tz::TimeZone;
use jiff::{SignedDuration, Timestamp, Zoned};
use life_core::{Change, Origin, Store, fields};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::describe::before_and_after;
use life_tools::errands::card::{Card, NotSaved};
use life_tools::errands::pocket::{Kept, Pocket};
use life_tools::errands::shelf::{Errand, Shelf};
use life_tools::errands::{
    Answered, Asked, CardState, Carried, Decision, Hold, KEPT_FOR, MOST_LETTERS, MOST_LINES, MOST_NAMED,
    MOST_WAITING, Stage, Standing, is_an_id, new_id,
};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicI64, Ordering};
use tempfile::TempDir;

const LAPTOP: &str = "laptop";
const PHONE: &str = "phone";

struct Pair {
    folder: TempDir,
    shelf: Shelf,
    pocket: Pocket,
}

impl Pair {
    fn new() -> Self {
        let folder = TempDir::new().unwrap();
        let shelf = Shelf::in_folder(folder.path().join("shelf"));
        let pocket = Pocket::in_folder(folder.path().join("pocket"));
        Self { folder, shelf, pocket }
    }

    fn store(&self) -> Store {
        Store::open(self.folder.path().join("life"), LAPTOP).unwrap()
    }

    fn ask(&self, words: &str) -> String {
        self.ask_at(words, Zoned::now())
    }

    fn ask_at(&self, words: &str, said_at: Zoned) -> String {
        let id = new_id();
        self.pocket.ask(Asked { id: id.clone(), said_at, ..asked(words) }).unwrap();
        id
    }

    fn talk(&self) {
        let carried = self.pocket.carry(LAPTOP, Timestamp::now(), false).unwrap();
        let refusals = self.shelf.take(PHONE, &carried).unwrap();
        self.pocket.hear(LAPTOP, self.shelf.told(PHONE, &carried, &refusals).unwrap()).unwrap();
    }

    fn put_a_card(&self, id: &str, price: u32) {
        let (changes, shown) = payment(&self.store(), price);
        self.shelf
            .change(PHONE, id, |errand| {
                assert!(errand.ask(changes, shown));
                errand.stage = Stage::Done;
            })
            .unwrap()
            .unwrap();
    }

    fn is_killed_while_saving(&self, id: &str, store: &mut Store, has_saved: bool) {
        self.shelf
            .change(PHONE, id, |errand| {
                for card in errand.cards.iter_mut().filter(|card| card.decision == Some(true)) {
                    card.is_being_saved |= card.state == CardState::Open;
                    if card.is_being_saved && has_saved {
                        card.save(store, Origin::of("test").said_in(Some(id))).unwrap();
                    }
                }
            })
            .unwrap();
    }

    fn kept(&self, id: &str) -> Kept {
        self.pocket.find(id).unwrap().unwrap()
    }

    fn card(&self, id: &str) -> String {
        self.kept(id).last.unwrap().cards.last().unwrap().fingerprint.clone()
    }

    fn decisions(&self, id: &str) -> Vec<Option<bool>> {
        let errand = self.shelf.all().unwrap().into_iter().find(|errand| errand.asked.id == id).unwrap();
        errand.cards.iter().map(|card| card.decision).collect()
    }
}

fn payment(store: &Store, price: u32) -> (Vec<Change>, Vec<BeforeAndAfter>) {
    let fields = fields! {
        "type": "expense", "text": "Lunch", "amount": price.to_string(), "currency": "USD", "category": "food",
        "day": "2027-01-02"
    };
    let changes = vec![Change::create("transaction", fields)];
    let shown = before_and_after(&changes, store);
    (changes, shown)
}

fn asked(words: &str) -> Asked {
    Asked { id: new_id(), words: words.to_owned(), said_at: Zoned::now(), goes: String::new(), planned: None }
}

fn carrying(asked: Asked) -> Carried {
    Carried { asked: vec![asked], ..Carried::default() }
}

#[test]
fn a_known_request_is_never_taken_a_second_time() {
    let pair = Pair::new();
    let carried = carrying(asked("Move the dentist"));
    for _ in 0..3 {
        assert!(pair.shelf.take(PHONE, &carried).unwrap().is_empty());
    }
    let id = &carried.asked[0].id;
    pair.shelf.change(PHONE, id, |errand| errand.stage = Stage::Done).unwrap();
    let other = Asked { words: "Something else".to_owned(), ..carried.asked[0].clone() };
    pair.shelf.take(PHONE, &carrying(other)).unwrap();
    let all = pair.shelf.all().unwrap();
    assert_eq!((all.len(), all[0].stage, all[0].asked.words.as_str()), (1, Stage::Done, "Move the dentist"));
}

#[test]
fn a_device_sees_and_answers_only_its_own_requests() {
    let pair = Pair::new();
    let id = pair.ask("Pay the rent");
    pair.talk();
    pair.put_a_card(&id, 900);
    pair.talk();
    let stranger = Carried {
        decisions: vec![Decision { id: id.clone(), card: pair.card(&id), is_yes: true, saw_whole: true }],
        stop: vec![id.clone()],
        seen: BTreeMap::from([(id.clone(), 0)]),
        ..Carried::default()
    };
    pair.shelf.take("another", &stranger).unwrap();
    assert_eq!(pair.decisions(&id), [None]);
    let told = pair.shelf.told("another", &stranger, &[]).unwrap();
    assert!(told.answers.iter().all(|answered| answered.cards.is_empty() && answered.text.is_empty()));
}

#[test]
fn a_yes_counts_only_for_the_card_that_was_shown_whole_and_only_once() {
    let pair = Pair::new();
    let (first, second) = (pair.ask("Pay the rent"), pair.ask("Pay for the phone"));
    pair.talk();
    pair.put_a_card(&first, 900);
    pair.put_a_card(&second, 20);
    pair.talk();
    let (rent, phone) = (pair.card(&first), pair.card(&second));
    assert!(!pair.pocket.decide(&first, &rent, true, false).unwrap());
    assert!(!pair.pocket.decide(&second, &rent, true, true).unwrap());
    let yes = |id: &str, card: &str, saw_whole| Carried {
        decisions: vec![Decision { id: id.to_owned(), card: card.to_owned(), is_yes: true, saw_whole }],
        ..Carried::default()
    };
    pair.shelf.take(PHONE, &yes(&first, &rent, false)).unwrap();
    pair.shelf.take(PHONE, &yes(&second, &rent, true)).unwrap();
    pair.shelf.take(PHONE, &yes(&first, "made up", true)).unwrap();
    assert_eq!((pair.decisions(&first), pair.decisions(&second)), (vec![None], vec![None]));

    assert!(pair.pocket.decide(&first, &rent, false, true).unwrap());
    assert!(!pair.pocket.decide(&first, &rent, true, true).unwrap());
    pair.talk();
    pair.shelf.take(PHONE, &yes(&first, &rent, true)).unwrap();
    assert_eq!(pair.decisions(&first), [Some(false)]);
    assert!(pair.pocket.decide(&second, &phone, true, true).unwrap());
    pair.talk();
    assert_eq!(pair.decisions(&second), [Some(true)]);
}

#[test]
fn a_card_is_saved_once_and_shown_again_when_something_changed_meanwhile() {
    let pair = Pair::new();
    let mut store = pair.store();
    let (changes, shown) = payment(&store, 900);
    let card = Card::new("request", 0, changes, shown);
    for _ in 0..3 {
        card.save(&mut store, Origin::of("test").said_in(Some("request"))).unwrap();
    }
    assert_eq!(store.changed_for("request").len(), 1);
    let reference = store.changed_for("request")[0].1.clone();

    let edit = vec![Change::set("transaction", &reference, fields! { "amount": "800" })];
    let card = Card::new("request", 1, edit.clone(), before_and_after(&edit, &store));
    let other = Change::set("transaction", &reference, fields! { "amount": "850" });
    store.commit(life_core::Author::Me, vec![other]).unwrap();
    match card.save(&mut store, Origin::of("test").said_in(Some("request"))) {
        Err(NotSaved::LooksDifferent(now)) => assert_ne!(now, card.shown),
        saved => panic!("{saved:?}"),
    }
    let twin = Card::new("request", 2, edit.clone(), before_and_after(&edit, &store));
    assert_ne!(twin.fingerprint, card.fingerprint);
}

#[test]
fn what_comes_is_bounded_before_it_is_kept() {
    let pair = Pair::new();
    let long = asked(&"a".repeat(MOST_LETTERS + 1));
    let tall = asked(&"a\n".repeat(MOST_LINES + 1));
    let ahead = Asked {
        said_at: Zoned::now().checked_add(SignedDuration::from_hours(25)).unwrap(),
        ..asked("Ahead")
    };
    for wrong in [long, tall, ahead] {
        let refusals = pair.shelf.take(PHONE, &carrying(wrong)).unwrap();
        assert_eq!((refusals.len(), refusals[0].stage, refusals[0].revision), (1, Stage::Failed, 0));
        assert!(!refusals[0].problem.is_empty());
    }
    assert!(pair.shelf.all().unwrap().is_empty());

    let names = ["../../../etc/passwd", "", "A", "0123456789abcdef0123456789abcde/"];
    let many = Carried {
        asked: names.iter().map(|id| Asked { id: (*id).to_owned(), ..asked("x") }).collect(),
        stop: vec!["../x".to_owned(); 1000],
        seen: (0..2000).map(|_| (new_id(), 1)).collect(),
        decisions: (0..2000)
            .map(|_| Decision { id: new_id(), card: String::new(), is_yes: true, saw_whole: true })
            .collect(),
        ..Carried::default()
    };
    let many = many.within_bounds();
    assert!(many.asked.is_empty() && many.stop.is_empty());
    assert_eq!((many.seen.len(), many.decisions.len()), (MOST_NAMED, MOST_NAMED));

    let refused: usize = (0..MOST_WAITING + 5)
        .map(|place| pair.shelf.take(PHONE, &carrying(asked(&place.to_string()))).unwrap().len())
        .sum();
    assert_eq!((pair.shelf.all().unwrap().len(), refused), (MOST_WAITING, 5));
}

#[test]
fn a_moment_in_a_zone_the_laptop_does_not_know_is_still_a_moment() {
    let text =
        |said_at: &str| format!(r#"{{"id":"{}","words":"x","said_at":"{said_at}","goes":""}}"#, new_id());
    let strange: Asked = serde_json::from_str(&text("2027-01-02T10:00:00+02:00[Europe/Atlantis]")).unwrap();
    assert_eq!(strange.said_at.datetime().to_string(), "2027-01-02T10:00:00");
    assert_eq!(strange.said_at.timestamp().to_string(), "2027-01-02T08:00:00Z");
    assert!(serde_json::from_str::<Asked>(&text("yesterday")).is_err());
}

#[test]
fn a_request_taken_back_before_the_laptop_heard_of_it_is_never_done() {
    let pair = Pair::new();
    let id = pair.ask("Never sent");
    pair.pocket.take_back(&id).unwrap();
    assert!(pair.pocket.find(&id).unwrap().is_none());

    let id = pair.ask("Sent into nowhere");
    let lost = pair.pocket.carry(LAPTOP, Timestamp::now(), false).unwrap();
    pair.pocket.take_back(&id).unwrap();
    pair.talk();
    assert_eq!(pair.kept(&id).stage(), Some(Stage::Stopped));
    pair.shelf.take(PHONE, &lost).unwrap();
    assert!(pair.shelf.all().unwrap().iter().all(|errand| errand.stage == Stage::Stopped));
}

#[test]
fn taking_back_a_request_that_waits_for_a_yes_refuses_its_cards() {
    let pair = Pair::new();
    let id = pair.ask("Pay the rent");
    pair.talk();
    pair.put_a_card(&id, 900);
    pair.talk();
    pair.pocket.take_back(&id).unwrap();
    pair.talk();
    assert_eq!(pair.decisions(&id), [Some(false)]);
}

#[test]
fn a_yes_that_did_not_leave_the_phone_is_taken_back_with_its_request() {
    let pair = Pair::new();
    let id = pair.ask("Pay the rent");
    pair.talk();
    pair.put_a_card(&id, 900);
    pair.talk();
    assert!(pair.pocket.decide(&id, &pair.card(&id), true, true).unwrap());
    pair.pocket.take_back(&id).unwrap();
    let carried = pair.pocket.carry(LAPTOP, Timestamp::now(), false).unwrap();
    assert!(carried.decisions.iter().all(|decision| !decision.is_yes));
    pair.talk();
    assert_eq!(pair.decisions(&id), [Some(false)]);
}

#[test]
fn taking_back_refuses_a_yes_the_laptop_has_and_a_card_the_phone_has_not_seen() {
    let pair = Pair::new();
    let (known, unseen) = (pair.ask("Pay the rent"), pair.ask("Pay for the phone"));
    pair.talk();
    pair.put_a_card(&known, 900);
    pair.talk();
    assert!(pair.pocket.decide(&known, &pair.card(&known), true, true).unwrap());
    pair.talk();
    assert_eq!(pair.decisions(&known), [Some(true)]);
    pair.put_a_card(&unseen, 20);
    for id in [&known, &unseen] {
        pair.pocket.take_back(id).unwrap();
    }
    pair.talk();
    for id in [&known, &unseen] {
        assert_eq!(pair.decisions(id), [Some(false)]);
        assert!(pair.kept(id).is_over() && !pair.kept(id).is_stopping);
    }
}

#[test]
fn a_save_cut_by_a_kill_is_never_told_as_refused() {
    for has_saved in [true, false] {
        let pair = Pair::new();
        let id = pair.ask("Pay the rent");
        pair.talk();
        pair.put_a_card(&id, 900);
        pair.talk();
        pair.pocket.decide(&id, &pair.card(&id), true, true).unwrap();
        pair.talk();
        let mut store = pair.store();
        pair.is_killed_while_saving(&id, &mut store, has_saved);
        pair.pocket.take_back(&id).unwrap();
        pair.talk();
        let state = |pair: &Pair| pair.kept(&id).last.unwrap().cards[0].state;
        assert_eq!(state(&pair), CardState::Open);
        let told = pair.shelf.carry_out(PHONE, &id, &mut store).unwrap();
        assert_eq!(told.len(), usize::from(has_saved));
        pair.talk();
        assert_eq!(state(&pair), if has_saved { CardState::Saved } else { CardState::Refused });
        assert_eq!(store.changed_for(&id).len(), usize::from(has_saved));
    }
}

#[test]
fn the_mark_of_a_save_is_written_to_the_shelf_by_itself() {
    let pair = Pair::new();
    let id = pair.ask("Pay the rent");
    pair.talk();
    pair.put_a_card(&id, 900);
    pair.talk();
    pair.pocket.decide(&id, &pair.card(&id), true, true).unwrap();
    pair.talk();
    let mut store = pair.store();
    let revision = || pair.shelf.all().unwrap()[0].revision;
    let before = revision();
    assert_eq!(pair.shelf.carry_out(PHONE, &id, &mut store).unwrap().len(), 1);
    assert_eq!(revision(), before + 2);
}

#[test]
fn an_answered_request_the_laptop_lost_is_not_named_to_it_again() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    pair.talk();
    pair.shelf.change(PHONE, &id, |errand| errand.stage = Stage::Done).unwrap();
    pair.talk();
    pair.shelf.forget(PHONE).unwrap();
    pair.talk();
    assert!(pair.kept(&id).is_over() && !pair.kept(&id).is_lost);
    let carried = pair.pocket.carry(LAPTOP, Timestamp::now(), true).unwrap();
    assert!(carried.seen.is_empty() && carried.asked.is_empty() && carried.stop.is_empty());
}

#[test]
fn a_request_thrown_away_too_late_comes_back_with_what_it_saved() {
    let pair = Pair::new();
    let id = pair.ask("Pay the rent");
    pair.talk();
    pair.put_a_card(&id, 900);
    pair.talk();
    pair.pocket.decide(&id, &pair.card(&id), true, true).unwrap();
    pair.talk();
    pair.shelf.change(PHONE, &id, |errand| errand.cards[0].state = CardState::Saved).unwrap();
    pair.pocket.throw_away(&id).unwrap();
    pair.talk();
    assert!(!pair.kept(&id).is_thrown_away);
}

#[test]
fn the_laptop_hears_that_a_request_it_has_is_too_old_or_became_a_task() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    pair.talk();
    let in_a_week = Timestamp::now() + SignedDuration::from_hours(7 * 24 + 1);
    let carried = pair.pocket.carry(LAPTOP, in_a_week, false).unwrap();
    assert_eq!((carried.stop, carried.seen.len()), (vec![id.clone()], 1));
    assert!(pair.pocket.begin_to_keep_as_a_task(&id, Some(LAPTOP), in_a_week).unwrap().is_some());
    pair.pocket.throw_away(&id).unwrap();
    assert!(pair.pocket.begin_to_keep_as_a_task(&id, Some(LAPTOP), in_a_week).unwrap().is_none());
    pair.talk();
    assert_eq!(pair.shelf.all().unwrap()[0].stage, Stage::Stopped);
    assert!(pair.pocket.all().unwrap().is_empty());
}

#[test]
fn two_taps_at_once_ask_again_only_once() {
    for _ in 0..20 {
        let pair = Pair::new();
        let id = pair.ask("Move the dentist");
        let taps: usize = std::thread::scope(|scope| {
            let tap = || usize::from(pair.pocket.ask_again(&id, "").unwrap().is_some());
            let taps: Vec<_> = (0..4).map(|_| scope.spawn(tap)).collect();
            taps.into_iter().map(|tap| tap.join().unwrap()).sum()
        });
        assert_eq!((taps, pair.pocket.all().unwrap().len()), (1, 1));
    }
}

#[test]
fn a_request_given_to_one_laptop_is_not_given_to_another() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    pair.talk();
    let other = pair.pocket.carry("other", Timestamp::now(), false).unwrap();
    assert!(other.asked.is_empty() && other.seen.is_empty());
    let now = Timestamp::now();
    assert!(pair.kept(&id).is_left_with_another(Some("other")));
    assert!(!pair.kept(&id).may_be_asked_again(Some(LAPTOP), now));
    assert!(pair.pocket.begin_to_keep_as_a_task(&id, Some(LAPTOP), now).unwrap().is_none());
}

#[test]
fn a_request_the_laptop_forgot_is_offered_again_and_not_sent_by_itself() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    pair.talk();
    pair.shelf.forget(PHONE).unwrap();
    pair.talk();
    assert!(pair.kept(&id).is_lost);
    pair.talk();
    assert!(pair.shelf.all().unwrap().is_empty());
    let again = pair.pocket.ask_again(&id, "").unwrap().unwrap();
    assert_ne!(again, id);
    pair.talk();
    assert_eq!(pair.shelf.all().unwrap().len(), 1);
}

#[test]
fn words_that_wait_on_the_laptop_become_a_task_only_after_it_let_them_go() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    pair.talk();
    let keep = || pair.pocket.begin_to_keep_as_a_task(&id, Some(LAPTOP), Timestamp::now()).unwrap();
    assert!(keep().is_none() && pair.kept(&id).is_on_the_way_to_be_a_task());
    pair.talk();
    assert!(pair.kept(&id).is_over() && pair.kept(&id).is_on_the_way_to_be_a_task());
    assert_eq!(keep().unwrap().words, "Move the dentist");
    assert!(pair.shelf.all().unwrap().iter().all(|held| held.stage.is_over()));
}

#[test]
fn a_request_is_written_once_under_its_id_and_a_hidden_one_comes_back() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    pair.pocket.ask(Asked { id: id.clone(), ..asked("Move the dentist") }).unwrap();
    assert_eq!(pair.pocket.all().unwrap().len(), 1);
    pair.pocket.hide(&id, true).unwrap();
    assert!(pair.kept(&id).is_thrown_away);
    pair.pocket.hide(&id, false).unwrap();
    assert!(!pair.kept(&id).is_thrown_away && !pair.kept(&id).is_stopping);
    assert!(pair.pocket.ask(Asked { id: "no id".to_owned(), ..asked("Move the dentist") }).is_err());
}

#[test]
fn a_known_id_with_other_words_is_another_request_and_each_is_written_once() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    let said = |words: &str| pair.pocket.ask(Asked { id: id.clone(), ..asked(words) }).unwrap();
    assert!(!pair.pocket.has_asked(&id, "Move the dentist to Friday").unwrap());
    for words in ["Move the dentist to Friday", " Move the dentist to Friday", "Move the dentist"] {
        said(words);
        assert!(pair.pocket.has_asked(&id, words).unwrap());
    }
    let words: Vec<_> = pair.pocket.all().unwrap().into_iter().map(|kept| kept.asked.words).collect();
    assert_eq!(words.len(), 2, "{words:?}");
    assert!(words.iter().any(|words| words == "Move the dentist to Friday"));
}

#[test]
fn tidying_leaves_a_request_that_has_yet_to_become_its_task() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    pair.talk();
    let in_a_week = Timestamp::now() + SignedDuration::from_hours(7 * 24 + 1);
    let keep = || pair.pocket.begin_to_keep_as_a_task(&id, Some(LAPTOP), Timestamp::now()).unwrap();
    assert!(keep().is_none());
    pair.talk();
    assert!(pair.kept(&id).is_over());
    pair.pocket.tidy(in_a_week).unwrap();
    assert_eq!(keep().unwrap().words, "Move the dentist");
    pair.pocket.throw_away(&id).unwrap();
    assert!(pair.pocket.all().unwrap().is_empty());
}

#[test]
fn a_card_that_comes_while_the_words_become_a_task_asks_for_nothing() {
    let pair = Pair::new();
    let id = pair.ask("Pay the rent");
    pair.talk();
    let keep = || pair.pocket.begin_to_keep_as_a_task(&id, Some(LAPTOP), Timestamp::now()).unwrap();
    let carried = pair.pocket.carry(LAPTOP, Timestamp::now(), false).unwrap();
    pair.put_a_card(&id, 900);
    assert!(keep().is_none());
    pair.shelf.change(PHONE, &id, |errand| errand.stage = Stage::Working).unwrap();
    pair.pocket.hear(LAPTOP, pair.shelf.told(PHONE, &carried, &Vec::new()).unwrap()).unwrap();
    assert!(!pair.kept(&id).waits_for_a_yes());
    assert!(!pair.pocket.decide(&id, &pair.card(&id), true, true).unwrap());
}

#[test]
fn a_hidden_request_can_come_back_after_the_laptop_spoke_of_it_again() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    pair.talk();
    pair.shelf.change(PHONE, &id, |errand| errand.stage = Stage::Done).unwrap();
    pair.talk();
    assert!(pair.pocket.hide(&id, true).unwrap());
    pair.shelf.change(PHONE, &id, |errand| errand.looked += 1).unwrap();
    pair.talk();
    assert!(pair.pocket.hide(&id, false).unwrap() && !pair.kept(&id).is_thrown_away);
    assert!(!pair.pocket.hide(&new_id(), false).unwrap());
}

#[test]
fn words_kept_as_a_task_do_not_also_go_to_the_laptop() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    let words = pair.pocket.begin_to_keep_as_a_task(&id, Some(LAPTOP), Timestamp::now()).unwrap();
    assert_eq!(words.unwrap().words, "Move the dentist");
    pair.talk();
    assert!(pair.shelf.all().unwrap().is_empty());
    pair.pocket.throw_away(&id).unwrap();
    assert!(pair.pocket.all().unwrap().is_empty());
}

#[test]
fn a_changed_destination_waits_for_the_person_and_a_late_yes_to_another_does_not_count() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    pair.talk();
    let hold = |goes: &str| {
        pair.shelf
            .change(PHONE, &id, |errand| {
                errand.hold = Some(Hold::GoesElsewhere);
                goes.clone_into(&mut errand.goes);
            })
            .unwrap();
    };
    hold("goes to A");
    pair.talk();
    pair.pocket.agree_to_go(&id, "goes to B").unwrap();
    assert_eq!(pair.kept(&id).agreed, None);
    pair.pocket.agree_to_go(&id, "goes to A").unwrap();
    hold("goes to B");
    pair.talk();
    let errand = pair.shelf.all().unwrap().remove(0);
    assert_eq!((errand.hold, errand.asked.goes.as_str()), (Some(Hold::GoesElsewhere), ""));
    pair.pocket.agree_to_go(&id, "goes to B").unwrap();
    pair.talk();
    let errand = pair.shelf.all().unwrap().remove(0);
    assert_eq!((errand.hold, errand.asked.goes.as_str()), (None, "goes to B"));
}

static DAYS_LATER: AtomicI64 = AtomicI64::new(0);

fn later() -> Timestamp {
    Timestamp::now() + SignedDuration::from_hours(24 * DAYS_LATER.load(Ordering::SeqCst))
}

#[test]
fn words_are_erased_after_a_week_and_the_phone_still_offers_its_own() {
    let pair = Pair::new();
    let shelf = pair.shelf.clone().with_clock(later);
    let id = pair.ask("Move the dentist");
    let unsent = pair.ask("Said without a laptop");
    pair.pocket.throw_away(&unsent).unwrap();
    pair.talk();
    DAYS_LATER.store(8, Ordering::SeqCst);
    shelf.tidy().unwrap();
    let errand = shelf.all().unwrap().remove(0);
    assert_eq!((errand.stage, errand.asked.words.as_str()), (Stage::Gone, ""));
    assert!(shelf.take(PHONE, &carrying(Asked { id: id.clone(), ..asked("Again") })).unwrap().is_empty());
    let old = carrying(asked("Too old"));
    assert_eq!(shelf.take(PHONE, &old).unwrap()[0].stage, Stage::Gone);

    pair.pocket.tidy(later()).unwrap();
    let kept = pair.kept(&id);
    assert!(kept.is_too_old(later()) && kept.asked.words == "Move the dentist");
    assert!(kept.may_be_kept_as_a_task(Some(LAPTOP), later()));
    assert!(pair.pocket.carry(LAPTOP, later(), false).unwrap().asked.is_empty());
    DAYS_LATER.store(40, Ordering::SeqCst);
    shelf.tidy().unwrap();
    assert!(shelf.all().unwrap().is_empty());
}

#[test]
fn the_phone_hears_that_life_is_open_only_while_somebody_sits_there() {
    let pair = Pair::new();
    assert!(!pair.shelf.standing().is_open);
    let seat = pair.shelf.take_the_seat().unwrap().unwrap();
    assert!(pair.shelf.take_the_seat().unwrap().is_none());
    pair.shelf
        .put_standing(&Standing { is_open: true, who: Some("Ollama".to_owned()), ..Standing::default() })
        .unwrap();
    pair.talk();
    assert!(pair.pocket.standing(LAPTOP).unwrap().is_open && pair.pocket.standing("other").is_none());
    drop(seat);
    pair.talk();
    let standing = pair.pocket.standing(LAPTOP).unwrap();
    assert!(!standing.is_open && standing.who.as_deref() == Some("Ollama"));
}

#[test]
fn ids_are_long_and_do_not_repeat() {
    let ids: BTreeSet<String> = (0..10_000).map(|_| new_id()).collect();
    assert!(ids.len() == 10_000 && ids.iter().all(|id| is_an_id(id)));
}

struct Random(u64);

impl Random {
    fn below(&mut self, most: usize) -> usize {
        self.0 = self.0.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) as usize % most
    }

    fn one_of<T: Clone>(&mut self, all: &[T]) -> Option<T> {
        (!all.is_empty()).then(|| all[self.below(all.len())].clone())
    }
}

thread_local! {
    static HOURS_LATER: Cell<i64> = const { Cell::new(0) };
}

fn in_the_world() -> Timestamp {
    Timestamp::now() + SignedDuration::from_hours(HOURS_LATER.get())
}

struct World {
    pair: Pair,
    begun: BTreeMap<String, u32>,
    asked: Vec<String>,
    never_sent: BTreeSet<String>,
    yes: BTreeSet<String>,
    left_the_phone: BTreeSet<String>,
    forbidden: BTreeSet<String>,
    stopped_on_the_laptop: BTreeSet<String>,
    kept_as_a_task: BTreeSet<String>,
    saved: BTreeMap<String, String>,
    seen_as_saved: BTreeSet<String>,
    on_the_way: Vec<Carried>,
}

impl World {
    fn new() -> Self {
        HOURS_LATER.set(0);
        let mut pair = Pair::new();
        pair.shelf = pair.shelf.with_clock(in_the_world);
        Self {
            pair,
            begun: BTreeMap::new(),
            asked: Vec::new(),
            never_sent: BTreeSet::new(),
            yes: BTreeSet::new(),
            left_the_phone: BTreeSet::new(),
            forbidden: BTreeSet::new(),
            stopped_on_the_laptop: BTreeSet::new(),
            kept_as_a_task: BTreeSet::new(),
            saved: BTreeMap::new(),
            seen_as_saved: BTreeSet::new(),
            on_the_way: Vec::new(),
        }
    }

    fn may_still_be_done(&self, id: &str) -> bool {
        let is_too_old =
            self.pair.pocket.find(id).unwrap().is_some_and(|kept| kept.is_too_old(in_the_world()));
        !is_too_old && !self.kept_as_a_task.contains(id) && !self.stopped_on_the_laptop.contains(id)
    }

    fn carry_out(&mut self, id: &str, killed_after_the_save: Option<bool>) {
        let mut store = self.pair.store();
        let before = store.changed_for(id).len();
        let errand = self.pair.shelf.all().unwrap().into_iter().find(|errand| errand.asked.id == id).unwrap();
        let waiting = errand.cards.iter().filter(|card| card.waits_to_be_carried_out());
        let waiting: Vec<Card> = waiting.cloned().collect();
        if let Some(has_saved) = killed_after_the_save {
            self.pair.is_killed_while_saving(id, &mut store, has_saved);
        } else {
            self.pair.shelf.carry_out(PHONE, id, &mut store).unwrap();
        }
        if store.changed_for(id).len() > before {
            assert!(self.may_still_be_done(id), "saved for a request that was given up");
        }
        for card in waiting.iter().filter(|card| !store.answers_to(&card.fingerprint).is_empty()) {
            assert!(self.yes.contains(&card.fingerprint), "nobody said yes");
            assert!(!self.forbidden.contains(&card.fingerprint), "the yes never left the phone");
            self.saved.insert(card.fingerprint.clone(), id.to_owned());
        }
    }

    fn work_on_the_laptop(&mut self, random: &mut Random, may_be_cut: bool) {
        let Some(errand) = random.one_of(&self.pair.shelf.tidy().unwrap()) else { return };
        let id = errand.asked.id.clone();
        let is_killed = may_be_cut && random.below(3) == 0;
        self.carry_out(&id, is_killed.then(|| random.below(2) == 0));
        let change = |change: fn(&mut Errand)| {
            self.pair.shelf.change(PHONE, &id, change).unwrap().unwrap();
        };
        match errand.stage {
            Stage::Waiting => {
                if self.pair.shelf.begin(PHONE, &id).unwrap() {
                    assert!(self.may_still_be_done(&id), "begun for a request that was given up");
                    *self.begun.entry(id.clone()).or_default() += 1;
                }
            }
            Stage::Working if errand.is_stop_wanted => change(|errand| errand.stage = Stage::Stopped),
            Stage::Working => match random.below(6) {
                0..=2 => self.pair.put_a_card(&id, random.below(1000) as u32 + 1),
                3 => change(|errand| errand.stage = Stage::Done),
                4 => change(|errand| errand.stage = Stage::CutOff),
                _ => change(|errand| errand.text.push('a')),
            },
            _ => {}
        }
    }

    fn leave(&mut self, id: &str, kept: &Kept) {
        if kept.is_undelivered() {
            self.never_sent.insert(id.to_owned());
        }
        let on_the_phone =
            kept.decisions.iter().filter(|(card, is_yes)| **is_yes && !self.left_the_phone.contains(*card));
        self.forbidden.extend(on_the_phone.map(|(card, _)| card.clone()));
    }

    fn act_on_the_phone(&mut self, random: &mut Random) {
        let Some(id) = random.one_of(&self.asked) else { return };
        let Some(kept) = self.pair.pocket.find(&id).unwrap() else { return };
        match random.below(16) {
            0 | 1 => {
                self.leave(&id, &kept);
                self.pair.pocket.take_back(&id).unwrap();
            }
            2 if random.below(2) == 0 => {
                self.leave(&id, &kept);
                self.pair.pocket.throw_away(&id).unwrap();
            }
            3 => {
                let words =
                    self.pair.pocket.begin_to_keep_as_a_task(&id, Some(LAPTOP), in_the_world()).unwrap();
                if words.is_some() {
                    self.leave(&id, &kept);
                    self.kept_as_a_task.insert(id.clone());
                }
                if words.is_some() && random.below(3) > 0 {
                    self.pair.pocket.throw_away(&id).unwrap();
                }
            }
            _ => {
                let cards = kept.last.map(|last| last.cards).unwrap_or_default();
                let Some(card) = random.one_of(&cards) else { return };
                let (is_yes, saw_whole) = (random.below(3) > 0, random.below(4) > 0);
                let is_taken = self.pair.pocket.decide(&id, &card.fingerprint, is_yes, saw_whole).unwrap();
                if is_taken && is_yes {
                    assert!(saw_whole);
                    self.yes.insert(card.fingerprint);
                }
            }
        }
    }

    fn carry(&mut self) -> Carried {
        let carried = self.pair.pocket.carry(LAPTOP, in_the_world(), false).unwrap();
        let yes = carried.decisions.iter().filter(|decision| decision.is_yes);
        self.left_the_phone.extend(yes.map(|decision| decision.card.clone()));
        carried
    }

    fn reach_the_laptop(&mut self, carried: &Carried) -> Vec<Answered> {
        let refusals = self.pair.shelf.take(PHONE, carried).unwrap();
        self.stopped_on_the_laptop.extend(carried.stop.iter().cloned());
        refusals
    }

    fn reach_the_phone(&mut self, carried: &Carried, refusals: &[Answered]) {
        let told = self.pair.shelf.told(PHONE, carried, refusals).unwrap();
        self.pair.pocket.hear(LAPTOP, told).unwrap();
        for kept in self.pair.pocket.all().unwrap().iter().filter(|kept| !kept.is_thrown_away) {
            let cards = kept.last.iter().flat_map(|last| &last.cards);
            let saved = cards.filter(|card| card.state == CardState::Saved);
            self.seen_as_saved.extend(saved.map(|card| card.fingerprint.clone()));
        }
    }

    fn exchange(&mut self, random: &mut Random) {
        let carried = self.carry();
        if random.below(3) == 0 {
            self.on_the_way.push(carried);
            return;
        }
        let refusals = self.reach_the_laptop(&carried);
        if random.below(3) > 0 {
            self.reach_the_phone(&carried, &refusals);
        }
    }

    fn settle(&mut self, random: &mut Random) {
        for _ in 0..200 {
            let carried = self.carry();
            let refusals = self.reach_the_laptop(&carried);
            self.reach_the_phone(&carried, &refusals);
            self.work_on_the_laptop(random, false);
        }
        let carried = self.carry();
        let refusals = self.reach_the_laptop(&carried);
        self.reach_the_phone(&carried, &refusals);
    }
}

#[test]
fn both_sides_agree_after_any_order_of_losses_doubles_presses_and_days() {
    let (mut saves, mut tasks, mut old) = (0, 0, 0);
    for seed in 0..50 {
        let mut random = Random(seed * 7919 + 1);
        let mut world = World::new();
        let days_pass = seed % 2 == 0;
        for step in 0..200 {
            match random.below(9) {
                0 if world.asked.len() < 10 => {
                    let words = format!("Request {step}");
                    let said_at = in_the_world().to_zoned(TimeZone::UTC);
                    world.asked.push(world.pair.ask_at(&words, said_at));
                }
                0..=2 => world.exchange(&mut random),
                3 => {
                    if let Some(carried) = random.one_of(&world.on_the_way) {
                        world.reach_the_laptop(&carried);
                    }
                }
                4 | 5 => world.act_on_the_phone(&mut random),
                6 if days_pass => HOURS_LATER.set(HOURS_LATER.get() + random.below(24) as i64),
                _ => world.work_on_the_laptop(&mut random, true),
            }
        }
        world.settle(&mut random);
        let now = in_the_world();
        assert!(world.begun.values().all(|times| *times == 1), "seed {seed}: {:?}", world.begun);
        assert!(world.never_sent.iter().all(|id| !world.begun.contains_key(id)), "seed {seed}");
        let errands = world.pair.shelf.all().unwrap().into_iter();
        let shelf: BTreeMap<String, _> =
            errands.map(|errand| (errand.asked.id.clone(), errand.answered())).collect();
        for kept in world.pair.pocket.all().unwrap() {
            assert!(!kept.is_lost, "seed {seed}");
            let is_old = now.duration_since(kept.asked.said_at.timestamp()) > KEPT_FOR;
            old += u32::from(is_old);
            if kept.is_undelivered() {
                assert!(is_old || world.kept_as_a_task.contains(&kept.asked.id), "seed {seed}: {kept:?}");
            } else if is_old {
                assert!(kept.is_over(), "seed {seed}: {kept:?}");
            } else {
                assert_eq!(kept.last.as_ref(), shelf.get(&kept.asked.id), "seed {seed}");
            }
        }
        let store = world.pair.store();
        let saved: usize = world.asked.iter().map(|id| store.changed_for(id).len()).sum();
        assert_eq!(saved, world.saved.len(), "seed {seed}: a card was saved twice");
        if !days_pass {
            let unseen = world.saved.keys().filter(|card| !world.seen_as_saved.contains(*card));
            assert_eq!(unseen.count(), 0, "seed {seed}: something was saved and never told");
        }
        (saves, tasks) = (saves + saved, tasks + world.kept_as_a_task.len());
    }
    assert!(saves > 15 && tasks > 15 && old > 15, "{saves} {tasks} {old}");
}
