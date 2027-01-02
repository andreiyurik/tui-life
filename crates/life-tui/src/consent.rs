use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{Chip, chip, placed, width_of};
use crate::screen::{Hit, Screen};
use life_core::need::counted;
use life_core::waiting::Question;
use life_tools::outside::ToldNow;
use std::cell::Cell;

const WIDTH: i32 = 76;
const SIDE: i32 = 3;
const BAR: &str = "│ ";
const BAR_WIDTH: i32 = 2;
const CHANGED_SINCE: &str = "▲ you changed this after it was asked";
const CHANGED_IN_THE_WINDOW: &str = "▲ the request itself has changed, read it again";
const SAVE: &str = "save";
const GO_DOWN: &str = "down";
const GO_TO_THE_UNREAD: &str = "to the unread";
const TOO_SMALL: &str = "Make the window bigger to read it";
pub const MOST_LINES_WITHOUT_A_SUM: usize = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Consent {
    Save,
    Refuse,
    Next,
    Later,
}

impl Consent {
    pub fn to(key: char) -> Option<Self> {
        match key {
            'r' => Some(Self::Refuse),
            'l' => Some(Self::Next),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waits {
    pub changes: usize,
    pub first: String,
}

impl Waits {
    pub fn sign(&self) -> String {
        let wait = if self.changes == 1 { "waits" } else { "wait" };
        format!("{} {wait}", counted(self.changes as i64, "change"))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Seen {
    width: i32,
    rows: usize,
    of: usize,
    on_the_screen: usize,
}

impl Seen {
    fn at_width(self, width: i32, of: usize) -> Self {
        if self.width == width { Self { of, ..self } } else { Self { width, of, ..Self::default() } }
    }

    fn with(self, from: usize, on_the_screen: usize) -> Self {
        let end = (from + on_the_screen).min(self.of);
        let rows = if from <= self.rows { self.rows.max(end) } else { self.rows };
        Self { rows, on_the_screen, ..self }
    }

    pub fn is_all(self) -> bool {
        self.of > 0 && self.rows >= self.of
    }

    pub fn goes_on_from(self) -> usize {
        self.rows.saturating_sub(usize::from(self.on_the_screen > 1))
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Asking {
    pub question: Question,
    pub asker: String,
    pub when: String,
    pub changes: usize,
    pub lines: Vec<ToldNow>,
    pub sum: String,
    pub has_changed: bool,
    pub place: usize,
    pub count: usize,
    pub from: Cell<usize>,
    pub is_readable: Cell<bool>,
    pub seen: Cell<Seen>,
}

impl Asking {
    pub fn says_the_same_as(&self, other: &Self) -> bool {
        self.question == other.question && self.lines == other.lines
    }

    fn enter_does(&self) -> &'static str {
        match self.seen.get() {
            seen if seen.is_all() => SAVE,
            seen if self.from.get() <= seen.rows => GO_DOWN,
            _ => GO_TO_THE_UNREAD,
        }
    }

    fn answers(&self, enter_does: &str) -> Vec<Chip> {
        let answer = |key: &str, name: &str, answer: Consent| chip(key, name, Hit::Consent(answer));
        vec![
            answer("Enter", enter_does, Consent::Save).quiet_unless(self.is_readable.get()),
            answer("r", "refuse", Consent::Refuse),
            answer("Esc", "later", Consent::Later),
            answer("l", "next", Consent::Next).absent_unless(self.count > 1),
        ]
    }
}

enum Row {
    Told(String),
    ChangedSince,
}

fn broken(canvas: &Canvas<'_, '_>, text: &str, width: i32) -> Vec<String> {
    let mut lines = vec![String::new()];
    let mut used = 0;
    for word in text.split_whitespace() {
        let wide = canvas.width_of(word);
        if used > 0 && used + 1 + wide > width {
            lines.push(String::new());
            used = 0;
        }
        if used > 0
            && let Some(line) = lines.last_mut()
        {
            line.push(' ');
            used += 1;
        }
        if used + wide <= width {
            if let Some(line) = lines.last_mut() {
                line.push_str(word);
            }
            used += wide;
            continue;
        }
        for letter in word.chars() {
            let wide = canvas.width_of(letter.encode_utf8(&mut [0; 4]));
            if used + wide > width {
                lines.push(String::new());
                used = 0;
            }
            if let Some(line) = lines.last_mut() {
                line.push(letter);
            }
            used += wide;
        }
    }
    lines
}

fn rows_of(canvas: &Canvas<'_, '_>, asking: &Asking, width: i32) -> Vec<Row> {
    let mut rows = Vec::new();
    for line in &asking.lines {
        let told = broken(canvas, &line.text, width - BAR_WIDTH - 2);
        let told = told.into_iter().enumerate();
        rows.extend(told.map(|(at, text)| Row::Told(if at == 0 { text } else { format!("  {text}") })));
        if line.is_changed_since {
            rows.push(Row::ChangedSince);
        }
    }
    rows
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let Some(asking) = &screen.asking else { return };
    screen.forget_hits();
    let palette = canvas.palette;
    let paper = palette.raised.mix(palette.text, 0.08);
    let width = WIDTH.min(area.width);
    let room = width - 2 * SIDE;
    let rows = rows_of(canvas, asking, room);
    let chips_height = placed(canvas, asking.answers(GO_TO_THE_UNREAD), room).len() as i32;
    let around = 6 + chips_height + i32::from(asking.has_changed);
    let is_long = asking.changes > MOST_LINES_WITHOUT_A_SUM;
    let has_a_sum = is_long || around + rows.len() as i32 > area.height;
    let sum = if has_a_sum { broken(canvas, &asking.sum, room) } else { Vec::new() };
    let around = around + if sum.is_empty() { 0 } else { sum.len() as i32 + 1 };
    let is_whole = around + rows.len() as i32 <= area.height;
    let shown = if is_whole { rows.len() as i32 } else { area.height - around - 1 };
    asking.is_readable.set(shown > 0);
    let shown = shown.max(1);
    let height = (around + shown + i32::from(!is_whole)).min(area.height);
    let window = Area::new((area.width - width) / 2, (area.height - height) / 2, width, height);
    canvas.fill(window, paper);
    let before = canvas.legible_on(Some(paper));
    let (x, end) = (window.x + SIDE, window.right() - SIDE);
    let mut y = window.y + 1;
    let title = match asking.changes {
        1 => "Save this change?".to_owned(),
        many => format!("Save these {many} changes?"),
    };
    canvas.text(x, y, &canvas.fit(&title, room), Ink::new(palette.accent).bold());
    let place = format!("{} of {}", asking.place, asking.count);
    if asking.count > 1 && canvas.width_of(&title) + canvas.width_of(&place) + 2 <= room {
        canvas.right(end, y, &place, Ink::new(palette.muted));
    }
    y += 1;
    let asked = format!("asked by {}, {}", asking.asker, asking.when);
    canvas.text(x, y, &canvas.fit(&asked, room), Ink::new(palette.muted));
    y += 1;
    if asking.has_changed {
        canvas.text(x, y, &canvas.fit(CHANGED_IN_THE_WINDOW, room), Ink::new(palette.warn).bold());
        y += 1;
    }
    y += 1;
    if asking.is_readable.get() {
        for line in &sum {
            canvas.text(x, y, line, Ink::new(palette.bright).bold());
            y += 1;
        }
        y += i32::from(!sum.is_empty());
        let last = rows.len().saturating_sub(shown as usize);
        let from = asking.from.get().min(last);
        asking.from.set(from);
        asking.seen.set(asking.seen.get().at_width(room, rows.len()).with(from, shown as usize));
        for row in rows.iter().skip(from).take(shown as usize) {
            match row {
                Row::Told(text) => {
                    let start = canvas.text(x, y, BAR, Ink::new(palette.cool));
                    canvas.text(start, y, text, Ink::new(palette.bright));
                }
                Row::ChangedSince => {
                    canvas.text(x, y, &canvas.fit(CHANGED_SINCE, room), Ink::new(palette.warn));
                }
            }
            y += 1;
        }
        if !is_whole {
            let told = match (from, last - from) {
                (above, 0) => format!("the end, ↑ {above} above, k goes up"),
                (0, below) => format!("↓ {} below, j goes down", counted(below as i64, "more line")),
                (above, below) => format!("↑ {above} above · ↓ {} below", counted(below as i64, "more line")),
            };
            canvas.text(x, y, &canvas.fit(&told, room), Ink::new(palette.warn));
            y += 1;
        }
    } else {
        canvas.text(x, y, &canvas.fit(TOO_SMALL, room), Ink::new(palette.warn));
        y += 1;
    }
    canvas.legible_on(before);
    y += 1;
    for row in placed(canvas, asking.answers(asking.enter_does()), room) {
        if y < window.bottom() && width_of(canvas, &row) <= room {
            for (across, chip) in row {
                chip.paint(canvas, x + across, y, screen);
            }
        }
        y += 1;
    }
    screen.mark(window, Hit::Nothing);
}
