mod before;
mod work;

use crate::agent::{Agent, ToolServer};
use crate::destination::Destination;
use crate::preferences::Preferences;
use crate::session::Link;
use jiff::Zoned;
use life_core::about::About;
use life_core::location::Location;
use life_core::{Author, Origin, Store};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::errands::card::{Card, NotSaved};
use life_tools::errands::shelf::{Errand, Shelf};
use life_tools::errands::{CardState, Hold, Stage, Standing};
use life_tools::outside::IN_THE_CHAT;
use serde_json::Value;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};
use work::{Heard, Work};

const GLANCE: Duration = Duration::from_millis(250);
const BETWEEN_TWO_LOOKS: Duration = Duration::from_secs(2);
const BETWEEN_TWO_TIDIES: Duration = Duration::from_secs(3600);
const LONGEST_GOODBYE: Duration = Duration::from_secs(2);
const CUT_OFF: &str = "Life was closed on the laptop before this was finished";
const CHANGED_TOO_OFTEN: &str = "It changed too often meanwhile. Ask again";
const SOME_OF_IT_WAS_SAVED: &str = "Something of it was saved";

pub type Connects = Arc<dyn Fn(Agent, &ToolServer) -> Result<(Link, Value), String> + Send + Sync>;

pub struct Answerer {
    pub connect: Connects,
    pub shelf: Shelf,
    pub folder: PathBuf,
    pub location: Location,
    pub program: PathBuf,
    pub clock: fn() -> Zoned,
}

#[derive(Clone, Debug, PartialEq)]
pub enum News {
    Began { id: String, words: String },
    Saved { id: String, words: String, shown: Vec<BeforeAndAfter> },
    Ended { id: String, stage: Stage, waits_for_a_yes: bool },
}

pub struct Staying {
    is_closed: Arc<AtomicBool>,
    answering: JoinHandle<()>,
}

impl Drop for Staying {
    fn drop(&mut self) {
        self.is_closed.store(true, Ordering::Relaxed);
        let asked = Instant::now();
        while !self.answering.is_finished() && asked.elapsed() < LONGEST_GOODBYE {
            thread::sleep(GLANCE / 10);
        }
    }
}

impl Answerer {
    pub fn stay(self, tell: impl Fn(News) + Send + 'static) -> Staying {
        let is_closed = Arc::new(AtomicBool::new(false));
        let closed = is_closed.clone();
        let answering = thread::spawn(move || {
            let (sender, heard) = channel();
            let mut desk = AtTheShelf {
                setting: self,
                tell: Box::new(tell),
                store: None,
                work: None,
                found_to_go: None,
                number: 0,
                sender,
                heard,
            };
            desk.stay(&closed);
        });
        Staying { is_closed, answering }
    }
}

struct AtTheShelf {
    setting: Answerer,
    tell: Box<dyn Fn(News) + Send>,
    store: Option<Store>,
    work: Option<Work>,
    found_to_go: Option<(Destination, Destination)>,
    number: u64,
    sender: Sender<(u64, Heard)>,
    heard: Receiver<(u64, Heard)>,
}

impl AtTheShelf {
    fn stay(&mut self, is_closed: &AtomicBool) {
        let mut seat = None;
        let mut seen = None;
        let mut looked: Option<Instant> = None;
        let mut tidied: Option<Instant> = None;
        let is_due = |last: Option<Instant>, after: Duration| last.is_none_or(|last| last.elapsed() >= after);
        while !is_closed.load(Ordering::Relaxed) {
            if !self.setting.shelf.belongs_to(&self.setting.location.root) {
                thread::sleep(GLANCE);
                continue;
            }
            if seat.is_none() {
                seat = self.setting.shelf.take_the_seat().ok().flatten();
                if seat.is_none() {
                    thread::sleep(GLANCE);
                    continue;
                }
                self.cut_off_what_was_at_work();
            }
            if is_due(tidied, BETWEEN_TWO_TIDIES) {
                tidied = Some(Instant::now());
                let _ = self.setting.shelf.tidy();
            }
            let version = Some(self.setting.shelf.version());
            if version != seen || is_due(looked, BETWEEN_TWO_LOOKS) {
                seen = version;
                looked = Some(Instant::now());
                self.look();
            }
            if let Ok(first) = self.heard.recv_timeout(GLANCE) {
                let rest: Vec<(u64, Heard)> = self.heard.try_iter().collect();
                for (number, heard) in std::iter::once(first).chain(rest) {
                    if number == self.number {
                        self.hear(heard);
                    }
                }
            }
            self.watch_the_work();
        }
        self.end(Stage::CutOff, CUT_OFF);
    }

    fn preferences(&self) -> Preferences {
        Preferences::load(&self.setting.folder)
    }

    fn store(&mut self) -> Option<&mut Store> {
        let Location { root, device } = &self.setting.location;
        if self.store.is_none() {
            self.store = Store::open(root, device).ok();
        }
        let store = self.store.as_mut()?;
        store.refresh().ok()?;
        Some(store)
    }

    fn look(&mut self) {
        let Ok(errands) = self.setting.shelf.all() else { return };
        let preferences = self.preferences();
        let agent = preferences.agent();
        let planned = Destination::of(agent, None, &preferences);
        let goes = match &self.found_to_go {
            Some((from, really)) if *from == planned => really.clone(),
            _ => planned.clone(),
        };
        let is_found = self.found_to_go.as_ref().is_some_and(|(from, _)| *from == planned);
        let is_exact = is_found || !planned.is_told_roughly(agent);
        let really = goes.clone();
        let today = (self.setting.clock)().date();
        let used = errands.iter().filter(|errand| errand.begun_on == Some(today)).count();
        let used = u32::try_from(used).unwrap_or(u32::MAX);
        let most = goes.may_cost(agent).then(|| preferences.from_the_phone_a_day());
        let has_note = self.store().is_some_and(|store| !About::of(store).is_empty());
        let is_chosen = preferences.is_chosen();
        let goes = if is_chosen { goes.told_on_the_phone() } else { String::new() };
        let _ = self.setting.shelf.put_standing(&Standing {
            is_open: true,
            who: is_chosen.then(|| agent.name().to_owned()),
            goes: goes.clone(),
            has_note,
            used_today: used,
            most_a_day: most,
        });
        for errand in errands.iter().filter(|errand| errand.cards.iter().any(Card::waits_to_be_carried_out)) {
            self.carry_out(errand);
        }
        self.stop_what_is_not_wanted(&errands);
        for errand in errands.iter().filter(|errand| errand.stage == Stage::Waiting) {
            let hold = match () {
                () if !is_chosen => Some(Hold::NobodyChosen),
                () if is_exact && !really.is_agreed_by(&errand.asked.goes, &planned) => {
                    Some(Hold::GoesElsewhere)
                }
                () if most.is_some_and(|most| used >= most) => Some(Hold::LimitOfTheDay),
                () => None,
            };
            if hold.is_some() || errand.hold.is_some() {
                let _ = self.setting.shelf.change(&errand.from, &errand.asked.id, |errand| {
                    errand.hold = hold;
                    errand.goes = hold.map(|_| goes.clone()).unwrap_or_default();
                });
            }
            if hold.is_none() && self.work.is_none() {
                self.begin(errand, agent, &preferences);
            }
        }
    }

    fn carry_out(&mut self, errand: &Errand) {
        let (from, id) = (&errand.from, &errand.asked.id);
        for card in errand.cards.iter().filter(|card| card.waits_to_be_carried_out()) {
            let saved = match card.decision {
                Some(true) => {
                    let Some(store) = self.store() else { return };
                    Some(card.save(store, Origin::of(IN_THE_CHAT).said_in(Some(id))))
                }
                _ => None,
            };
            let is_saved = matches!(saved, Some(Ok(())));
            let _ = self.setting.shelf.change(from, id, |errand| {
                let place = errand.cards.iter().position(|known| known.fingerprint == card.fingerprint);
                let Some(place) = place else { return };
                let (state, problem) = match saved {
                    None => (CardState::Refused, String::new()),
                    Some(Ok(())) => (CardState::Saved, String::new()),
                    Some(Err(NotSaved::LooksDifferent(shown))) => {
                        match errand.ask(card.changes.clone(), shown) {
                            true => (CardState::Replaced, String::new()),
                            false => (CardState::Failed, CHANGED_TOO_OFTEN.to_owned()),
                        }
                    }
                    Some(Err(NotSaved::Problem(error))) => (CardState::Failed, error.to_string()),
                };
                (errand.cards[place].state, errand.cards[place].problem) = (state, problem);
            });
            if is_saved {
                let (id, words) = (id.clone(), errand.asked.words.clone());
                (self.tell)(News::Saved { id, words, shown: card.shown.clone() });
            }
        }
    }

    fn cut_off_what_was_at_work(&mut self) {
        let errands = self.setting.shelf.all().unwrap_or_default();
        for errand in errands.iter().filter(|errand| errand.stage == Stage::Working) {
            self.close(&errand.from, &errand.asked.id, Stage::CutOff, CUT_OFF);
        }
    }

    fn close(&mut self, from: &str, id: &str, stage: Stage, problem: &str) {
        let has_saved = self.store().is_some_and(|store| {
            let _ = store.commit_from(Author::Llm, None, |_| Ok(Vec::new()));
            store.has_saved_for(id)
        });
        let closed = self.setting.shelf.change(from, id, |errand| {
            if errand.stage != Stage::Working {
                return None;
            }
            errand.stage = match stage {
                Stage::Done | Stage::Failed if errand.is_stop_wanted => Stage::Stopped,
                stage => stage,
            };
            match errand.stage {
                Stage::Stopped => errand.refuse_what_is_open(),
                _ => problem.clone_into(&mut errand.problem),
            }
            let is_shown = !errand.saved.is_empty()
                || !errand.facts.is_empty()
                || errand.cards.iter().any(|card| card.state == CardState::Saved);
            if has_saved && !is_shown {
                errand.note(SOME_OF_IT_WAS_SAVED.to_owned());
            }
            Some((errand.stage, errand.answered().asks()))
        });
        if let Ok(Some(Some((stage, waits_for_a_yes)))) = closed {
            (self.tell)(News::Ended { id: id.to_owned(), stage, waits_for_a_yes });
        }
    }
}
