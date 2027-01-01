use crate::canvas::{Area, Canvas, Ink};
use crate::theme::Palette;
use life_core::complete::Completion;
use opentui::prelude::{Component, Painter};

const GAP: i32 = 3;
const KEY_WIDTH: i32 = 7;
const REVEALED: f32 = 1.0;

pub struct SuggestionList {
    pub palette: Palette,
    completion: Completion,
    at: usize,
    first: usize,
    is_chosen: bool,
    is_run_by_enter: bool,
}

impl SuggestionList {
    pub fn new(palette: Palette) -> Self {
        Self {
            palette,
            completion: Completion::default(),
            at: 0,
            first: 0,
            is_chosen: false,
            is_run_by_enter: false,
        }
    }

    pub fn show(&mut self, completion: Completion) {
        self.completion = completion;
        (self.at, self.first) = (0, 0);
        self.is_chosen = false;
        self.is_run_by_enter = false;
    }

    pub fn show_orders(&mut self, completion: Completion) {
        self.show(completion);
        self.is_run_by_enter = !self.is_empty();
    }

    pub fn is_run_by_enter(&self) -> bool {
        self.is_run_by_enter
    }

    pub fn is_empty(&self) -> bool {
        self.completion.is_empty()
    }

    pub fn at(&self) -> usize {
        self.at
    }

    pub fn is_chosen(&self) -> bool {
        self.is_chosen && !self.is_empty()
    }

    pub fn step(&mut self, by: isize) {
        let count = self.completion.suggestions.len().max(1) as isize;
        self.at = (self.at as isize + by).rem_euclid(count) as usize;
        self.is_chosen = true;
    }

    pub fn accepted(&self, input: &str) -> Option<String> {
        self.completion.apply(input, self.at)
    }

    pub fn rest_of(&self, input: &str) -> String {
        let rest = || {
            let typed = input.get(self.completion.start..).filter(|typed| !typed.is_empty())?;
            let text = &self.completion.suggestions.get(self.at)?.text;
            let (head, rest) = (text.get(..typed.len())?, text.get(typed.len()..)?);
            head.eq_ignore_ascii_case(typed).then(|| rest.to_owned())
        };
        rest().unwrap_or_default()
    }

    fn first_shown(&self, rows: usize) -> usize {
        self.first.clamp((self.at + 1).saturating_sub(rows.max(1)), self.at)
    }

    pub fn turn(&mut self, by: isize, height: usize) {
        let rows = height.saturating_sub(1).max(1);
        let last = self.completion.suggestions.len().saturating_sub(rows);
        self.first = self.first_shown(rows).saturating_add_signed(by).min(last);
        self.at = self.at.clamp(self.first, self.first + rows - 1);
    }

    pub fn point_at(&mut self, row: usize, height: usize) -> bool {
        let rows = height.saturating_sub(1);
        let index = self.first_shown(rows) + row;
        let is_there = row < rows && index < self.completion.suggestions.len();
        if is_there {
            self.at = index;
            self.is_chosen = true;
        }
        is_there
    }

    pub fn height_within(&self, most: i32) -> i32 {
        let rows = (self.completion.suggestions.len() as i32).min(most - 1);
        if rows > 0 { rows + 1 } else { 0 }
    }
}

impl Component for SuggestionList {
    fn paint(&self, painter: &mut Painter<'_>) {
        let palette = self.palette;
        let mut canvas = Canvas::new(painter, palette, REVEALED);
        let area = canvas.area();
        let rows = (area.height - 1).max(0) as usize;
        let suggestions = &self.completion.suggestions;
        let widest = suggestions.iter().map(|suggestion| canvas.width_of(&suggestion.text)).max();
        let names = widest.unwrap_or(0).min(area.width - KEY_WIDTH);
        let first = self.first_shown(rows);
        for (row, (index, suggestion)) in suggestions.iter().enumerate().skip(first).take(rows).enumerate() {
            let y = row as i32;
            let is_selected = index == self.at;
            canvas.legible_on(Some(if is_selected { palette.selection } else { palette.raised }));
            if is_selected {
                canvas.fill(Area::new(0, y, area.width, 1), palette.selection);
                let key = if self.is_chosen || self.is_run_by_enter { "Enter" } else { "Tab" };
                canvas.right(area.width - 1, y, key, Ink::new(palette.accent));
            }
            let name = Ink::new(if is_selected { palette.bright } else { palette.text });
            let text = canvas.fit(&suggestion.text, names);
            canvas.text(1, y, &text, name);
            let start = 1 + names + GAP;
            let about = canvas.fit(&suggestion.about, (area.width - KEY_WIDTH - start).max(0));
            canvas.text(start, y, &about, Ink::new(palette.muted));
        }
        let below = suggestions.len().saturating_sub(first + rows);
        if below > 0 {
            canvas.legible_on(Some(palette.raised));
            canvas.text(1, area.height - 1, &format!("↓ {below} more"), Ink::new(palette.muted));
        }
    }
}
