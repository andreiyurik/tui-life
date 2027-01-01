use crate::keys::{KEY_TO_DISCARD, discards_the_note};
use crate::setup::Move;
use crate::sheet::{Page, Row, Spot, Tone};
use life_agent::destination::Destination;
use life_agent::talk::note::told_when_cut;
use life_core::Change;
use life_core::about::About;
use opentui::prelude::KeyEvent;

pub const EXAMPLE: &str = "For example: I work from home and think best in the morning";
const WHAT_IT_IS: &str = "One line is one fact in your words, never a permission.";
const NOBODY_YET: &str = "Nobody answers yet. Whoever you choose gets this note with each request.";

pub struct NoteSheet {
    opened: About,
    text: String,
    goes: Option<String>,
    problem: Option<String>,
}

pub fn told_where_it_goes(name: &str, goes: &Destination) -> String {
    format!("Each request to {name} has this note and {goes}.")
}

impl NoteSheet {
    pub fn new(about: About, goes: Option<String>) -> Self {
        Self { text: about.text(), opened: about, goes, problem: None }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn changes(&self) -> Vec<Change> {
        self.opened.changes_to(&self.text)
    }

    pub fn is_saved_as(&mut self, about: About) {
        self.opened = about;
        self.problem = None;
    }

    pub fn failed(&mut self, problem: String) {
        self.problem = Some(problem);
    }

    pub fn page(&self) -> Page {
        let goes = self.goes.clone().unwrap_or_else(|| NOBODY_YET.to_owned());
        let told = self.problem.clone().or_else(|| told_when_cut(&self.text));
        let is_changed = self.is_changed();
        let mut hints = vec![("Enter", "new line"), ("Esc", "save and close")];
        if is_changed {
            hints.push((KEY_TO_DISCARD, "close without saving"));
        }
        let rows = vec![
            Row::Title("What should your assistant know about you?".to_owned()),
            Row::Words(WHAT_IT_IS.to_owned(), Tone::Quiet),
            Row::Words(goes, Tone::Plain),
            told.map_or(Row::Space, |told| Row::Words(told, Tone::Warn)),
            Row::Pad,
            Row::Space,
            Row::SaveOrDiscard { is_changed },
        ];
        Page { heading: "About you", rows, hints, ..Page::default() }
    }

    pub fn typed(&mut self, text: &str) {
        text.clone_into(&mut self.text);
        self.problem = None;
    }

    fn is_changed(&self) -> bool {
        !self.changes().is_empty()
    }

    pub fn steer(&self, key: &KeyEvent) -> Move {
        match () {
            () if discards_the_note(key) => self.discard(),
            () if key.matches("escape") || key.matches("ctrl+c") => Move::KeepTheNote,
            () if key.matches("tab") || key.matches("shift+tab") => Move::Stay,
            () => Move::PassOn,
        }
    }

    pub fn click(&self, spot: Spot) -> Move {
        match spot {
            Spot::Next => Move::KeepTheNote,
            Spot::Back => self.discard(),
            _ => Move::Stay,
        }
    }

    fn discard(&self) -> Move {
        if self.is_changed() { Move::DiscardTheNote } else { Move::Stay }
    }
}
