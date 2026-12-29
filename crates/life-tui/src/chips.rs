use crate::canvas::{Area, Canvas, Ink};
use crate::screen::{Hit, Screen};

const GAP: i32 = 1;

pub struct Chip {
    key: String,
    name: String,
    hit: Hit,
    is_first: bool,
    is_quiet: bool,
    is_absent: bool,
    least: i32,
}

pub fn chip(key: &str, name: impl Into<String>, hit: Hit) -> Chip {
    Chip {
        key: key.to_owned(),
        name: name.into(),
        hit,
        is_first: false,
        is_quiet: false,
        is_absent: false,
        least: 0,
    }
}

impl Chip {
    pub fn first(self) -> Self {
        Self { is_first: true, ..self }
    }

    pub fn quiet_unless(self, is_ready: bool) -> Self {
        Self { is_quiet: !is_ready, ..self }
    }

    pub fn absent_unless(self, is_here: bool) -> Self {
        Self { is_absent: !is_here, ..self }
    }

    pub fn at_least(self, least: i32) -> Self {
        Self { least, ..self }
    }

    pub fn width(&self, canvas: &Canvas<'_, '_>) -> i32 {
        let key = if self.key.is_empty() { 0 } else { canvas.width_of(&self.key) + 1 };
        (key + canvas.width_of(&self.name) + 2).max(self.least)
    }

    pub fn paint(&self, canvas: &mut Canvas<'_, '_>, x: i32, y: i32, screen: &Screen) {
        if self.is_absent {
            return;
        }
        let palette = canvas.palette;
        let area = Area::new(x, y, self.width(canvas), 1);
        let paper = match () {
            () if self.is_first => palette.base.mix(palette.accent, 0.35),
            () if self.is_quiet => palette.base.mix(palette.text, 0.04),
            () => palette.raised.mix(palette.text, 0.2),
        };
        let (of_key, of_name) = match self.is_quiet {
            true => (Ink::new(palette.muted), Ink::new(palette.muted)),
            false => (Ink::new(palette.accent).bold(), Ink::new(palette.bright)),
        };
        canvas.fill(area, paper);
        let before = canvas.legible_on(Some(paper));
        let mut start = x + 1;
        if !self.key.is_empty() {
            start = canvas.text(start, y, &self.key, of_key) + 1;
        }
        canvas.text(start, y, &self.name, of_name);
        canvas.legible_on(before);
        screen.mark(area, self.hit.clone());
    }
}

pub fn placed(canvas: &Canvas<'_, '_>, chips: Vec<Chip>, width: i32) -> Vec<Vec<(i32, Chip)>> {
    let mut rows: Vec<Vec<(i32, Chip)>> = Vec::new();
    let mut x = 0;
    for chip in chips {
        let wide = chip.width(canvas);
        if rows.is_empty() || (x > 0 && x + wide > width) {
            rows.push(Vec::new());
            x = 0;
        }
        if let Some(row) = rows.last_mut() {
            row.push((x, chip));
        }
        x += wide + GAP;
    }
    rows
}

pub fn width_of(canvas: &Canvas<'_, '_>, row: &[(i32, Chip)]) -> i32 {
    row.last().map_or(0, |(x, chip)| x + chip.width(canvas))
}
