use crate::canvas::{Area, Canvas, Ink};
use crate::screen::{Hit, Screen};

const GAP: i32 = 1;

pub struct Chip {
    key: String,
    name: String,
    hit: Hit,
    is_first: bool,
}

pub fn chip(key: &str, name: impl Into<String>, hit: Hit) -> Chip {
    Chip { key: key.to_owned(), name: name.into(), hit, is_first: false }
}

impl Chip {
    pub fn first(self) -> Self {
        Self { is_first: true, ..self }
    }

    pub fn width(&self, canvas: &Canvas<'_, '_>) -> i32 {
        let key = if self.key.is_empty() { 0 } else { canvas.width_of(&self.key) + 1 };
        key + canvas.width_of(&self.name) + 2
    }

    pub fn paint(&self, canvas: &mut Canvas<'_, '_>, x: i32, y: i32, screen: &Screen) {
        let palette = canvas.palette;
        let area = Area::new(x, y, self.width(canvas), 1);
        let paper = if self.is_first {
            palette.base.mix(palette.accent, 0.35)
        } else {
            palette.raised.mix(palette.text, 0.2)
        };
        canvas.fill(area, paper);
        let before = canvas.legible_on(Some(paper));
        let mut start = x + 1;
        if !self.key.is_empty() {
            start = canvas.text(start, y, &self.key, Ink::new(palette.accent).bold()) + 1;
        }
        canvas.text(start, y, &self.name, Ink::new(palette.bright));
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
