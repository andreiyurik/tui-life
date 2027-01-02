use super::{CardShown, CardState};
use crate::before_and_after::BeforeAndAfter;
use crate::describe::before_and_after;
use life_core::parcel::print_of;
use life_core::store::Store;
use life_core::{Author, Change, Error, Origin};
use serde::{Deserialize, Serialize};
use serde_json::json;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Card {
    pub fingerprint: String,
    pub changes: Vec<Change>,
    pub shown: Vec<BeforeAndAfter>,
    pub state: CardState,
    #[serde(default)]
    pub problem: String,
    #[serde(default)]
    pub decision: Option<bool>,
}

#[derive(Debug)]
pub enum NotSaved {
    LooksDifferent(Vec<BeforeAndAfter>),
    Problem(Error),
}

impl Card {
    pub fn new(errand: &str, place: usize, changes: Vec<Change>, shown: Vec<BeforeAndAfter>) -> Self {
        let content = json!([errand, place, changes, shown]).to_string();
        Self {
            fingerprint: print_of(content.as_bytes()),
            changes,
            shown,
            state: CardState::Open,
            problem: String::new(),
            decision: None,
        }
    }

    pub fn as_shown(&self) -> CardShown {
        CardShown {
            fingerprint: self.fingerprint.clone(),
            shown: self.shown.clone(),
            state: self.state,
            problem: self.problem.clone(),
        }
    }

    pub fn waits_to_be_carried_out(&self) -> bool {
        self.state == CardState::Open && self.decision == Some(true)
    }

    pub fn refuse(&mut self) {
        if self.state == CardState::Open {
            (self.state, self.decision) = (CardState::Refused, Some(false));
        }
    }

    pub fn save(&self, store: &mut Store, origin: Origin) -> Result<(), NotSaved> {
        store.refresh().map_err(NotSaved::Problem)?;
        if !store.answers_to(&self.fingerprint).is_empty() {
            return Ok(());
        }
        save_approved(store, &self.changes, &self.shown, origin.answering(&self.fingerprint)).map(|_| ())
    }
}

pub fn save_approved(
    store: &mut Store,
    changes: &[Change],
    shown: &[BeforeAndAfter],
    origin: Origin,
) -> Result<Vec<String>, NotSaved> {
    let mut now_shown = None;
    let saved = store.commit_from(Author::Llm, Some(origin.approved()), |store| {
        let now = before_and_after(changes, store);
        if now != shown {
            now_shown = Some(now);
            return Err(Error::invalid("it changed meanwhile"));
        }
        Ok(changes.to_vec())
    });
    match now_shown {
        Some(now) => Err(NotSaved::LooksDifferent(now)),
        None => saved.map_err(NotSaved::Problem),
    }
}
