use jiff::{SignedDuration, Timestamp, Zoned};
use life_core::{Change, Origin, Store, fields};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::describe::before_and_after;
use life_tools::errands::card::{Card, NotSaved};
use life_tools::errands::pocket::{Kept, Pocket};
use life_tools::errands::shelf::Shelf;
use life_tools::errands::{
    Asked, CardState, Carried, Decision, Hold, MOST_LETTERS, MOST_LINES, MOST_NAMED, MOST_WAITING, Stage,
    Standing, is_an_id, new_id,
};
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
        self.pocket.ask(words, "", Zoned::now()).unwrap()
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
    Asked { id: new_id(), words: words.to_owned(), said_at: Zoned::now(), goes: String::new() }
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
fn words_kept_as_a_task_do_not_also_go_to_the_laptop() {
    let pair = Pair::new();
    let id = pair.ask("Move the dentist");
    let words = pair.pocket.begin_to_keep_as_a_task(&id, Some(LAPTOP), Timestamp::now()).unwrap();
    assert_eq!(words.as_deref(), Some("Move the dentist"));
    pair.talk();
    assert!(pair.shelf.all().unwrap().is_empty());
    pair.pocket.take_out(&id).unwrap();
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
    let unsent = pair.pocket.ask("Said without a laptop", "", Zoned::now()).unwrap();
    pair.pocket.take_out(&unsent).unwrap();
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

struct World {
    pair: Pair,
    begun: BTreeMap<String, u32>,
    asked: Vec<String>,
    never_sent: BTreeSet<String>,
    yes: BTreeSet<String>,
    saved: BTreeMap<String, u32>,
    on_the_way: Vec<Carried>,
}

impl World {
    fn work_on_the_laptop(&mut self, random: &mut Random) {
        let Some(errand) = random.one_of(&self.pair.shelf.all().unwrap()) else { return };
        let id = errand.asked.id.clone();
        for card in errand.cards.iter().filter(|card| card.waits_to_be_carried_out()) {
            let is_yes = card.decision == Some(true);
            if is_yes {
                let mut store = self.pair.store();
                card.save(&mut store, Origin::of("test").said_in(Some(&id))).unwrap();
                let times = store.changed_for(&id).len();
                self.saved.insert(card.fingerprint.clone(), 1);
                assert!(times <= errand.cards.len());
                assert!(self.yes.contains(&card.fingerprint), "nobody said yes");
            }
            if random.below(3) == 0 {
                return;
            }
            self.pair
                .shelf
                .change(PHONE, &id, |errand| {
                    let known = errand.cards.iter_mut().find(|known| known.fingerprint == card.fingerprint);
                    known.unwrap().state = if is_yes { CardState::Saved } else { CardState::Refused };
                })
                .unwrap();
        }
        match errand.stage {
            Stage::Waiting => {
                *self.begun.entry(id.clone()).or_default() += 1;
                self.pair.shelf.change(PHONE, &id, |errand| errand.stage = Stage::Working).unwrap();
            }
            Stage::Working if errand.is_stop_wanted => {
                self.pair.shelf.change(PHONE, &id, |errand| errand.stage = Stage::Stopped).unwrap();
            }
            Stage::Working => match random.below(4) {
                0 => self.pair.put_a_card(&id, random.below(1000) as u32 + 1),
                1 => drop(self.pair.shelf.change(PHONE, &id, |errand| errand.stage = Stage::Done).unwrap()),
                2 => drop(self.pair.shelf.change(PHONE, &id, |errand| errand.stage = Stage::CutOff).unwrap()),
                _ => drop(self.pair.shelf.change(PHONE, &id, |errand| errand.text.push('a')).unwrap()),
            },
            _ => {}
        }
    }

    fn act_on_the_phone(&mut self, random: &mut Random) {
        let Some(id) = random.one_of(&self.asked) else { return };
        let Some(kept) = self.pair.pocket.find(&id).unwrap() else { return };
        match random.below(4) {
            0 => {
                if kept.is_undelivered() {
                    self.never_sent.insert(id.clone());
                }
                self.pair.pocket.take_back(&id).unwrap();
            }
            1 if random.below(4) == 0 => {
                if kept.is_undelivered() {
                    self.never_sent.insert(id.clone());
                }
                self.pair.pocket.throw_away(&id).unwrap();
            }
            _ => {
                let cards = kept.last.map(|last| last.cards).unwrap_or_default();
                let Some(card) = random.one_of(&cards) else { return };
                let (is_yes, saw_whole) = (random.below(2) == 0, random.below(4) > 0);
                let is_taken = self.pair.pocket.decide(&id, &card.fingerprint, is_yes, saw_whole).unwrap();
                if is_taken && is_yes {
                    assert!(saw_whole);
                    self.yes.insert(card.fingerprint);
                }
            }
        }
    }

    fn exchange(&mut self, random: &mut Random) {
        let carried = self.pair.pocket.carry(LAPTOP, Timestamp::now(), false).unwrap();
        if random.below(3) == 0 {
            self.on_the_way.push(carried);
            return;
        }
        let refusals = self.pair.shelf.take(PHONE, &carried).unwrap();
        if random.below(3) == 0 {
            return;
        }
        let told = self.pair.shelf.told(PHONE, &carried, &refusals).unwrap();
        self.pair.pocket.hear(LAPTOP, told).unwrap();
    }

    fn deliver_late_or_twice(&mut self, random: &mut Random) {
        if let Some(carried) = random.one_of(&self.on_the_way) {
            self.pair.shelf.take(PHONE, &carried).unwrap();
        }
    }
}

#[test]
fn both_sides_agree_after_any_order_of_losses_doubles_and_presses() {
    for seed in 0..40 {
        let mut random = Random(seed * 7919 + 1);
        let mut world = World {
            pair: Pair::new(),
            begun: BTreeMap::new(),
            asked: Vec::new(),
            never_sent: BTreeSet::new(),
            yes: BTreeSet::new(),
            saved: BTreeMap::new(),
            on_the_way: Vec::new(),
        };
        for step in 0..150 {
            match random.below(8) {
                0 if world.asked.len() < 8 => {
                    let id = world.pair.ask(&format!("Request {step}"));
                    world.asked.push(id);
                }
                0..=2 => world.exchange(&mut random),
                3 => world.deliver_late_or_twice(&mut random),
                4 | 5 => world.act_on_the_phone(&mut random),
                _ => world.work_on_the_laptop(&mut random),
            }
        }
        for _ in 0..200 {
            world.pair.talk();
            world.work_on_the_laptop(&mut random);
        }
        world.pair.talk();
        assert!(world.begun.values().all(|times| *times == 1), "seed {seed}: {:?}", world.begun);
        assert!(world.never_sent.iter().all(|id| !world.begun.contains_key(id)), "seed {seed}");
        let shelf: BTreeMap<String, _> = world
            .pair
            .shelf
            .all()
            .unwrap()
            .into_iter()
            .map(|errand| (errand.asked.id.clone(), errand.answered()))
            .collect();
        for kept in world.pair.pocket.all().unwrap() {
            assert!(!kept.is_lost, "seed {seed}");
            let last = kept.last.unwrap_or_else(|| panic!("seed {seed}: nothing was heard"));
            assert_eq!(Some(&last), shelf.get(&kept.asked.id), "seed {seed}");
        }
        let store = world.pair.store();
        let saved: usize = shelf.keys().map(|id| store.changed_for(id).len()).sum();
        assert_eq!(saved, world.saved.len(), "seed {seed}: a card was saved twice");
    }
}
