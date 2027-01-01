use crate::canvas::{Area, Canvas, Ink};
use crate::panel::wrapped;
use crate::theme::{Palette, Rgb};
use opentui::prelude::{Component, Painter};
use std::cell::RefCell;

pub const PADDING: i32 = 3;
pub const MOST_ROWS_READ: i32 = 2;
const GAP: i32 = 3;
const LEAST_CHIP: i32 = 4;
const REVEALED: f32 = 1.0;
const SAVED: &str = " ✓ Saved ";
const WHITE: Rgb = Rgb(255, 255, 255);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Kind,
    Told,
    Quiet,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Understood {
    pub text: String,
    pub tone: Tone,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reading {
    pub understood: Vec<Understood>,
    pub words: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    Open,
    Refused,
    Saved,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Enter,
    More,
    Speak,
    Close,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rows {
    pub line: i32,
    pub reading: i32,
    pub list: i32,
}

impl Rows {
    pub const ROOMY: Self = Self { line: 2, reading: 4, list: 6 };
    pub const TIGHT: Self = Self { line: 1, reading: 2, list: 4 };
}

pub struct TypingWindow {
    pub palette: Palette,
    pub title: String,
    pub reading: Reading,
    pub rows: Rows,
    pub is_framed: bool,
    pub is_showing_more: bool,
    pub is_taking: bool,
    pub enter: &'static str,
    pub speak: Option<(&'static str, &'static str)>,
    pub drawn: f32,
    pub outcome: Outcome,
    presses: RefCell<Vec<(Area, Press)>>,
}

pub fn paper(palette: Palette) -> Rgb {
    if palette.is_dark() { palette.raised.mix(palette.text, 0.06) } else { palette.base.mix(WHITE, 0.85) }
}

impl TypingWindow {
    pub fn new(palette: Palette) -> Self {
        Self {
            palette,
            title: String::new(),
            reading: Reading::default(),
            rows: Rows::ROOMY,
            is_framed: true,
            is_showing_more: false,
            is_taking: false,
            enter: "save",
            speak: None,
            drawn: REVEALED,
            outcome: Outcome::Open,
            presses: RefCell::default(),
        }
    }

    pub fn pressed(&self, x: i32, y: i32) -> Option<Press> {
        self.presses.borrow().iter().find(|(area, _)| area.contains(x, y)).map(|(_, press)| *press)
    }

    fn border_color(&self) -> Rgb {
        match self.outcome {
            Outcome::Open => self.palette.accent,
            Outcome::Refused => self.palette.warn,
            Outcome::Saved => self.palette.good,
        }
    }

    fn paint_border(&self, canvas: &mut Canvas<'_, '_>, area: Area) {
        let ink = Ink::new(self.border_color());
        let middle = area.width as f32 / 2.0;
        let is_drawn = |x: i32| ((x as f32 + 0.5 - middle) / middle).abs() <= self.drawn;
        let last = area.width - 1;
        for x in (0..area.width).filter(|x| is_drawn(*x)) {
            let (upper, lower) = match x {
                0 => ("╭", "╰"),
                x if x == last => ("╮", "╯"),
                _ => ("─", "─"),
            };
            canvas.text(x, 0, upper, ink);
            canvas.text(x, area.height - 1, lower, ink);
        }
        for y in (1..area.height - 1).filter(|_| is_drawn(0)) {
            canvas.text(0, y, "│", ink);
            canvas.text(last, y, "│", ink);
        }
    }

    fn label(&self, canvas: &mut Canvas<'_, '_>, place: Area, (key, does, press): (&str, &str, Press)) {
        canvas.fill(place, self.palette.raised);
        let x = canvas.text(place.x + 1, place.y, key, Ink::new(self.palette.accent).bold());
        canvas.text(x + 1, place.y, does, Ink::new(self.palette.text));
        self.presses.borrow_mut().push((place, press));
    }

    fn paint_labels(&self, canvas: &mut Canvas<'_, '_>, area: Area) {
        let title = format!(" {} ", canvas.fit(&self.title, area.width - 6));
        canvas.fill(Area::new(2, 0, canvas.width_of(&title), 1), self.palette.raised);
        canvas.text(2, 0, &title, Ink::new(self.border_color()).bold());
        let y = area.height - 1;
        if self.outcome == Outcome::Saved {
            canvas.fill(Area::new(2, y, SAVED.chars().count() as i32, 1), self.palette.raised);
            canvas.text(2, y, SAVED, Ink::new(self.palette.good).bold());
            return;
        }
        let does = if self.is_taking { "take" } else { self.enter };
        let width = |key: &str, does: &str| (key.len() + does.len() + 3) as i32;
        let enter = Area::new(2, y, width("Enter", does), 1);
        let close = width("Esc", "close");
        self.label(canvas, enter, ("Enter", does, Press::Enter));
        let close = Area::new(area.width - 2 - close, y, close, 1);
        self.label(canvas, close, ("Esc", "close", Press::Close));
        let more = self.is_showing_more.then_some(("Tab", "shows more", Press::More));
        let speak = self.speak.map(|(key, does)| (key, does, Press::Speak));
        let mut x = enter.right() + 1;
        for (key, does, press) in more.into_iter().chain(speak) {
            let place = Area::new(x, y, width(key, does), 1);
            if place.right() < close.x {
                self.label(canvas, place, (key, does, press));
                x = place.right() + 1;
            }
        }
    }

    fn paint_understood(&self, canvas: &mut Canvas<'_, '_>, area: Area) -> i32 {
        let mut x = area.x;
        for one in &self.reading.understood {
            let start = if x == area.x { x } else { x + GAP };
            let room = area.right() - start;
            if room < LEAST_CHIP {
                break;
            }
            let ink = match one.tone {
                Tone::Kind => Ink::new(self.palette.accent).bold(),
                Tone::Told => Ink::new(self.palette.text),
                Tone::Quiet => Ink::new(self.palette.muted),
            };
            x = canvas.text(start, area.y, &canvas.fit(&one.text, room), ink);
        }
        x
    }

    fn paint_reading(&self, canvas: &mut Canvas<'_, '_>, area: Area) {
        let is_refused = self.outcome == Outcome::Refused;
        let ink = Ink::new(if is_refused { self.palette.warn } else { self.palette.muted });
        let words = &self.reading.words;
        if self.reading.understood.is_empty() {
            let mut lines = wrapped(canvas, words, area.width);
            if lines.len() as i32 > area.height {
                let rest = lines.split_off(area.height.max(1) as usize - 1).join(" ");
                lines.push(canvas.fit(&rest, area.width));
            }
            let first = self.first_row(area, lines.len() as i32);
            for (y, line) in (first..).zip(&lines) {
                canvas.text(area.x, y, line, ink);
            }
            return;
        }
        let beside = |canvas: &Canvas<'_, '_>| {
            let understood = &self.reading.understood;
            let taken: i32 = understood.iter().map(|one| canvas.width_of(&one.text) + GAP).sum();
            taken + canvas.width_of(words) <= area.width
        };
        let is_beside = words.is_empty() || beside(canvas);
        let y = self.first_row(area, if is_beside { 1 } else { 2 });
        let end = self.paint_understood(canvas, Area { y, height: 1, ..area });
        let (x, y) = if is_beside { (end + GAP, y) } else { (area.x, y + 1) };
        canvas.text(x, y, &canvas.fit(words, area.right() - x), ink);
    }

    fn first_row(&self, area: Area, count: i32) -> i32 {
        if self.is_framed && self.rows == Rows::TIGHT { area.bottom() - count.max(1) } else { area.y }
    }
}

impl Component for TypingWindow {
    fn paint(&self, painter: &mut Painter<'_>) {
        self.presses.borrow_mut().clear();
        let mut canvas = Canvas::new(painter, self.palette, REVEALED);
        let area = canvas.area();
        canvas.fill(area, self.palette.raised);
        if self.is_framed {
            self.paint_border(&mut canvas, area);
            self.paint_labels(&mut canvas, area);
        }
        let reading = Area::new(PADDING, self.rows.reading, area.width - 2 * PADDING, MOST_ROWS_READ);
        self.paint_reading(&mut canvas, reading);
    }
}
