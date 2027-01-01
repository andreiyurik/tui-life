use crate::setup::Move;
use crate::sheet::{Page, Row, Spot, Tone};
use life_agent::talk::note::told_when_cut;
use life_core::Change;
use life_core::about::About;
use opentui::prelude::KeyEvent;

pub const EXAMPLE: &str = "For example: I work from home and think best in the morning";
const WHAT_IT_IS: &str = "One line is one fact, in your own words. It is read as a fact and never as a permission: money, goals and deletions still wait for your yes.";
const NOBODY_YET: &str = "Nobody answers yet. Whoever you choose gets this note with each request.";

pub struct NoteSheet {
    opened: About,
    text: String,
    goes: Option<String>,
    problem: Option<String>,
}

pub fn told_where_it_goes(name: &str, goes: &str) -> String {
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
        let mut rows = vec![
            Row::Title("What should your assistant know about you?".to_owned()),
            Row::Words(WHAT_IT_IS.to_owned(), Tone::Quiet),
            Row::Words(goes, Tone::Plain),
            Row::Space,
            Row::Pad,
        ];
        let told = self.problem.clone().or_else(|| told_when_cut(&self.text));
        rows.push(told.map_or(Row::Space, |told| Row::Words(told, Tone::Warn)));
        rows.push(Row::Buttons { next: "Save".to_owned(), next_key: "Esc", back: String::new() });
        Page {
            heading: "About you",
            rows,
            hints: vec![("Enter", "new line"), ("Esc", "save and close")],
            ..Page::default()
        }
    }

    pub fn typed(&mut self, text: &str) {
        text.clone_into(&mut self.text);
        self.problem = None;
    }

    pub fn steer(key: &KeyEvent) -> Move {
        match () {
            () if key.matches("escape") || key.matches("ctrl+c") => Move::KeepTheNote,
            () if key.matches("tab") || key.matches("shift+tab") => Move::Stay,
            () => Move::PassOn,
        }
    }

    pub fn click(spot: Spot) -> Move {
        if spot == Spot::Next { Move::KeepTheNote } else { Move::Stay }
    }
}
