use crate::ask::Press;
use crate::canvas::{Area, Canvas, Ink};
use crate::key_row::Presses;
use crate::theme::Palette;
use life_agent::agent::{Agent, Standing};
use opentui::prelude::{Component, Painter};
use std::cmp::Reverse;
use std::collections::BTreeMap;

const REVEALED: f32 = 1.0;
const NAME: i32 = 2;
const WHERE: i32 = 15;
const ROOMY_FROM: i32 = 70;
const ROOMY_ENOUGH_FOR_A_SIGN: i32 = 60;
const QUESTION: &str = "Who should answer?";
const WHAT_GOES: &str = "What you type, and what it reads to answer:";
const LOOKING: &str = "Looking at what is on this computer…";

pub struct WhoAnswers {
    pub palette: Palette,
    pub presses: Presses<Press>,
    goes: BTreeMap<Agent, (String, &'static str)>,
    standing: BTreeMap<Agent, Standing>,
    offered: Vec<Agent>,
    at: usize,
}

impl WhoAnswers {
    pub fn new(palette: Palette) -> Self {
        Self {
            palette,
            presses: Presses::new(),
            goes: BTreeMap::new(),
            standing: BTreeMap::new(),
            offered: Vec::new(),
            at: 0,
        }
    }

    pub fn look(&mut self, goes: BTreeMap<Agent, (String, &'static str)>) {
        self.goes = goes;
        self.standing.clear();
        self.offered.clear();
        self.at = 0;
    }

    pub fn hear(&mut self, agent: Agent, standing: Standing) {
        self.standing.insert(agent, standing);
        if self.standing.len() == Agent::ALL.len() {
            self.offer_what_is_known();
        }
    }

    pub fn offer_what_is_known(&mut self) {
        if self.offered.is_empty() {
            let mut offered = Agent::ALL.to_vec();
            offered.sort_by_key(|agent| Reverse(self.is_found(*agent)));
            self.offered = offered;
        }
    }

    pub fn is_found(&self, agent: Agent) -> bool {
        matches!(self.standing.get(&agent), Some(Standing::Ready(_)))
    }

    pub fn chosen(&self) -> Option<Agent> {
        self.offered.get(self.at).copied()
    }

    pub fn step(&mut self, by: isize) {
        let last = self.offered.len().saturating_sub(1);
        self.at = self.at.saturating_add_signed(by).min(last);
    }

    pub fn point_at(&mut self, index: usize) {
        self.at = index;
    }

    fn fits_beside(&self, agent: Agent, standing: &Standing, width: i32) -> bool {
        let (Standing::Ready(told) | Standing::Missing(told)) = standing;
        let letters = |text: &str| text.chars().count() as i32;
        let is_fitting = |goes: i32| WHERE + goes + 2 + letters(told) < width;
        self.goes.get(&agent).is_none_or(|(goes, price)| {
            let may_hide_the_price = width >= ROOMY_ENOUGH_FOR_A_SIGN && self.is_found(agent);
            is_fitting(letters(goes) + letters(price)) || (may_hide_the_price && is_fitting(letters(goes)))
        })
    }

    fn is_nothing_found(&self) -> bool {
        !self.offered.is_empty() && !self.offered.iter().any(|agent| self.is_found(*agent))
    }

    pub fn rows(&self) -> i32 {
        2 + self.offered.len().max(1) as i32 + i32::from(self.is_nothing_found())
    }
}

impl Component for WhoAnswers {
    fn paint(&self, painter: &mut Painter<'_>) {
        let palette = self.palette;
        let mut canvas = Canvas::new(painter, palette, REVEALED);
        canvas.legible_on(Some(palette.raised));
        let width = canvas.area().width;
        let is_roomy = width >= ROOMY_FROM;
        let quiet = Ink::new(palette.muted);
        let after = canvas.text(0, 0, QUESTION, Ink::new(palette.bright).bold()) + 2;
        let later = if is_roomy {
            "You can change it later in Settings: key s, or /settings here"
        } else {
            "Change it later in Settings"
        };
        let later = canvas.fit(later, width - after);
        canvas.text(after, 0, &later, quiet);
        canvas.text(0, 1, &canvas.fit(WHAT_GOES, width), Ink::new(palette.text));
        let mut y = 2;
        if self.offered.is_empty() {
            canvas.text(0, y, &canvas.fit(LOOKING, width), quiet);
        }
        if self.is_nothing_found() {
            let told = if is_roomy {
                "None was found on this computer. Choose one to see what it needs"
            } else {
                "None found here. Choose one to see what it needs"
            };
            canvas.text(0, y, &canvas.fit(told, width), Ink::new(palette.warn));
            y += 1;
        }
        let mut presses = Vec::new();
        for (index, agent) in self.offered.iter().copied().enumerate() {
            let line = Area::new(0, y, width, 1);
            let is_chosen = index == self.at;
            let paper = if is_chosen { palette.selection } else { palette.raised };
            canvas.fill(line, paper);
            canvas.legible_on(Some(paper));
            if self.is_found(agent) {
                canvas.text(0, y, "✓", Ink::new(palette.good));
            }
            let name = Ink::new(if is_chosen { palette.bright } else { palette.text });
            canvas.text(NAME, y, agent.name(), if is_chosen { name.bold() } else { name });
            let mut end = width;
            if let Some(Standing::Ready(told) | Standing::Missing(told)) =
                self.standing.get(&agent).filter(|told| is_roomy || self.fits_beside(agent, told, width))
            {
                let ink = Ink::new(if self.is_found(agent) { palette.good } else { palette.muted });
                end = canvas.right(width - 1, y, told, ink) - 2;
            }
            if let Some((goes, price)) = self.goes.get(&agent) {
                let room = end - WHERE;
                let in_full = [goes, *price].concat();
                let fits = in_full.chars().count() as i32 <= room;
                let told = canvas.fit(if fits { &in_full } else { goes }, room);
                canvas.text(WHERE, y, &told, Ink::new(palette.text));
            }
            presses.push((line, Press::ChooseWho(index)));
            y += 1;
        }
        self.presses.replace(presses);
    }
}
