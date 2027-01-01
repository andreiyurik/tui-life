use crate::keys::{Act, keys_in_words};
use crate::theme::{Palette, Rgb};
use opentui::post::ColorMatrix;
use opentui::prelude::{Attributes, Painter, Style};

const LEGIBLE: f32 = 4.5;

#[derive(Clone, Copy, Debug)]
pub struct Ink {
    pub color: Rgb,
    attributes: Attributes,
}

impl Ink {
    pub const fn new(color: Rgb) -> Self {
        Self { color, attributes: Attributes::NONE }
    }

    pub const fn bold(self) -> Self {
        Self { attributes: self.attributes.union(Attributes::BOLD), ..self }
    }

    pub const fn italic(self) -> Self {
        Self { attributes: self.attributes.union(Attributes::ITALIC), ..self }
    }

    pub const fn struck(self) -> Self {
        Self { attributes: self.attributes.union(Attributes::STRIKETHROUGH), ..self }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Area {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl Area {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }

    pub const fn inset(self, x: i32, y: i32) -> Self {
        Self { x: self.x + x, y: self.y + y, width: self.width - 2 * x, height: self.height - 2 * y }
    }

    pub const fn right(self) -> i32 {
        self.x + self.width
    }

    pub const fn bottom(self) -> i32 {
        self.y + self.height
    }

    pub const fn contains(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
}

pub struct Mosaic {
    width: i32,
    colors: Vec<Rgb>,
}

impl Mosaic {
    pub fn new(width: i32, rows: i32, color: Rgb) -> Self {
        let width = width.max(0);
        Self { width, colors: vec![color; (width * 2 * rows.max(0)) as usize] }
    }

    fn halves(&self) -> i32 {
        if self.width == 0 { 0 } else { self.colors.len() as i32 / self.width }
    }

    pub fn fill(&mut self, (x, width): (i32, i32), (top, bottom): (i32, i32), color: Rgb) {
        let (from, to) = (x.max(0), (x + width).min(self.width));
        for half in top.max(0)..bottom.min(self.halves()) {
            let line = half * self.width;
            if from < to {
                self.colors[(line + from) as usize..(line + to) as usize].fill(color);
            }
        }
    }

    pub fn paint(&self, canvas: &mut Canvas<'_, '_>, area: Area, first_row: i32) {
        for row in 0..area.height.min(self.halves() / 2 - first_row) {
            let at =
                |x: i32, low: i32| self.colors[(((row + first_row) * 2 + low) * self.width + x) as usize];
            let mut x = 0;
            while x < self.width.min(area.width) {
                let colors = (at(x, 0), at(x, 1));
                let mut end = x + 1;
                while end < self.width.min(area.width) && (at(end, 0), at(end, 1)) == colors {
                    end += 1;
                }
                canvas.halves(Area::new(area.x + x, area.y + row, end - x, 1), colors);
                x = end;
            }
        }
    }
}

fn is_line_or_block(character: char) -> bool {
    matches!(character, '\u{2500}'..='\u{259f}' | '\u{2800}'..='\u{28ff}')
}

pub struct Written {
    area: Area,
    cells: Vec<bool>,
}

impl Written {
    fn within(area: Area) -> Self {
        Self { area, cells: vec![false; (area.width.max(0) * area.height.max(0)) as usize] }
    }

    fn add(&mut self, place: Area) {
        let area = self.area;
        for y in place.y.max(area.y)..place.bottom().min(area.bottom()) {
            for x in place.x.max(area.x)..place.right().min(area.right()) {
                self.cells[((y - area.y) * area.width + x - area.x) as usize] = true;
            }
        }
    }

    pub fn is_free(&self, x: i32, y: i32) -> bool {
        let area = self.area;
        area.contains(x, y) && !self.cells[((y - area.y) * area.width + x - area.x) as usize]
    }
}

pub struct Canvas<'c, 'p> {
    painter: &'c mut Painter<'p>,
    pub palette: Palette,
    reveal: f32,
    paper: Option<Rgb>,
    keys: Vec<(Area, Act)>,
    written: Option<Written>,
}

impl<'c, 'p> Canvas<'c, 'p> {
    pub fn new(painter: &'c mut Painter<'p>, palette: Palette, reveal: f32) -> Self {
        Self { painter, palette, reveal, paper: None, keys: Vec::new(), written: None }
    }

    pub fn area(&self) -> Area {
        let (width, height) = self.painter.size();
        Area::new(0, 0, width as i32, height as i32)
    }

    pub fn watch(&mut self, area: Area) {
        self.written = Some(Written::within(area));
    }

    pub fn stop_watching(&mut self) -> Option<Written> {
        self.written.take()
    }

    fn write_down(&mut self, place: Area) {
        if let Some(written) = &mut self.written {
            written.add(place);
        }
    }

    pub fn width_of(&self, text: &str) -> i32 {
        self.painter.text_width(text) as i32
    }

    pub fn legible_on(&mut self, paper: Option<Rgb>) -> Option<Rgb> {
        std::mem::replace(&mut self.paper, paper)
    }

    fn legible(&self, color: Rgb) -> Rgb {
        let paper = self.paper.filter(|_| color != self.palette.faint);
        paper.map_or(color, |paper| color.legible_on(paper, LEGIBLE))
    }

    pub fn fill(&mut self, area: Area, color: Rgb) {
        self.write_down(area);
        if area.width > 0 && area.height > 0 {
            self.painter.fill(area.x, area.y, area.width as u32, area.height as u32, color.color());
        }
    }

    fn mixed_with(Rgb(red, green, blue): Rgb, kept: f32) -> ColorMatrix {
        let toward = |channel: u8| f32::from(channel) / 255.0 * (1.0 - kept);
        ColorMatrix {
            rows: [
                [kept, 0.0, 0.0, toward(red)],
                [0.0, kept, 0.0, toward(green)],
                [0.0, 0.0, kept, toward(blue)],
                [0.0, 0.0, 0.0, 1.0],
            ],
            ..ColorMatrix::IDENTITY
        }
    }

    pub fn light(&mut self, area: Area, ink: Rgb, strength: f32) {
        let matrix = Self::mixed_with(ink, 1.0 - strength);
        for y in area.y..area.bottom() {
            self.painter.color_matrix(area.x, y, area.width.max(0) as u32, 1, &matrix);
        }
    }

    pub fn dim(&mut self, area: Area, bright: &[Area]) {
        const KEPT: f32 = 0.45;
        let matrix = Self::mixed_with(self.palette.base, KEPT);
        for y in area.y..area.bottom() {
            let mut x = area.x;
            while x < area.right() {
                if let Some(kept) = bright.iter().find(|kept| kept.contains(x, y)) {
                    x = kept.right();
                    continue;
                }
                let next = bright.iter().filter(|kept| y >= kept.y && y < kept.bottom() && kept.x > x);
                let end = next.map(|kept| kept.x).fold(area.right(), i32::min);
                self.painter.color_matrix(x, y, (end - x) as u32, 1, &matrix);
                x = end;
            }
        }
    }

    pub fn halves(&mut self, area: Area, (upper, lower): (Rgb, Rgb)) {
        if upper == lower {
            self.fill(area, upper);
            return;
        }
        self.write_down(area);
        let style = Style::new().fg(upper.color()).bg(lower.color());
        for x in area.x..area.right() {
            self.painter.cell(x, area.y, '▀', style);
        }
    }

    pub fn cell(&mut self, x: i32, y: i32, character: char, ink: Rgb, paper: Rgb) {
        self.write_down(Area::new(x, y, 1, 1));
        let (ink, paper) = (self.revealed(ink, y), self.revealed(paper, y));
        self.painter.cell(x, y, character, Style::new().fg(ink.color()).bg(paper.color()));
    }

    pub fn text(&mut self, x: i32, y: i32, text: &str, ink: Ink) -> i32 {
        self.write_down(Area::new(x, y, self.width_of(text), 1));
        let shown = self.revealed(ink.color, y);
        if text.chars().all(is_line_or_block) {
            let style = Style::new().fg(shown.color()).add(ink.attributes);
            for (index, character) in text.chars().enumerate() {
                self.painter.cell(x + index as i32, y, character, style);
            }
            return x + text.chars().count() as i32;
        }
        let shown = self.revealed(self.legible(ink.color), y);
        self.painter.text(x, y, text, Style::new().fg(shown.color()).add(ink.attributes));
        x + self.width_of(text)
    }

    pub fn hint(&mut self, x: i32, y: i32, text: &str, ink: Ink) -> i32 {
        for (place, act) in keys_in_words(text) {
            let start = x + self.width_of(&text[..place.start]);
            self.keys.push((Area::new(start, y, self.width_of(&text[place]), 1), act));
        }
        self.text(x, y, text, ink)
    }

    pub fn hint_centered(&mut self, area: Area, y: i32, text: &str, ink: Ink) {
        let text = self.fit(text, area.width);
        self.hint(area.x + (area.width - self.width_of(&text)) / 2, y, &text, ink);
    }

    pub fn press(&mut self, area: Area, act: Act) {
        self.keys.push((area, act));
    }

    pub fn button(&mut self, end: i32, y: i32, text: &str, act: Act) -> i32 {
        let width = self.width_of(text) + 2;
        let area = Area::new(end - width, y, width, 1);
        let accent = self.palette.accent;
        self.fill(area, accent);
        let before = self.legible_on(Some(accent));
        self.text(area.x + 1, y, text, Ink::new(self.palette.on(accent)).bold());
        self.legible_on(before);
        self.press(area, act);
        area.x
    }

    pub fn take_keys(&mut self) -> Vec<(Area, Act)> {
        std::mem::take(&mut self.keys)
    }

    pub fn right(&mut self, end: i32, y: i32, text: &str, ink: Ink) -> i32 {
        let start = end - self.width_of(text);
        self.text(start, y, text, ink);
        start
    }

    pub fn centered(&mut self, area: Area, y: i32, text: &str, ink: Ink) {
        let text = self.fit(text, area.width);
        let x = area.x + (area.width - self.width_of(&text)) / 2;
        self.text(x, y, &text, ink);
    }

    pub fn gradient(&mut self, x: i32, y: i32, text: &str, from: Rgb, to: Rgb) {
        let last = text.chars().count().saturating_sub(1).max(1) as f32;
        for (index, character) in text.chars().enumerate() {
            if character != ' ' {
                self.write_down(Area::new(x + index as i32, y, 1, 1));
                let color = self.revealed(from.mix(to, index as f32 / last), y);
                self.painter.cell(x + index as i32, y, character, Style::new().fg(color.color()));
            }
        }
    }

    pub fn fit(&self, text: &str, width: i32) -> String {
        if self.width_of(text) <= width {
            return text.to_owned();
        }
        let mut fitted = String::new();
        for character in text.chars() {
            fitted.push(character);
            if self.width_of(&fitted) >= width {
                fitted.pop();
                break;
            }
        }
        if width > 0 { format!("{}…", fitted.trim_end()) } else { String::new() }
    }

    pub fn fit_name(&self, name: &str, width: i32) -> String {
        const LONGEST_END: i32 = 14;
        self.fit_with_end(name, width, (width / 3).min(LONGEST_END))
    }

    pub fn fit_file(&self, name: &str, width: i32) -> String {
        const DIGITS_BEFORE_THE_ENDING: i32 = 3;
        const LEAST_BEGINNING: i32 = 3;
        let ending = name.rfind('.').filter(|at| *at > 0).map_or(0, |at| self.width_of(&name[at..]));
        let kept = (ending + DIGITS_BEFORE_THE_ENDING).min(width - LEAST_BEGINNING).max(width / 2);
        self.fit_with_end(name, width, kept)
    }

    pub fn fit_middle(&self, name: &str, width: i32) -> String {
        self.fit_with_end(name, width, width / 2)
    }

    fn fit_with_end(&self, name: &str, width: i32, kept: i32) -> String {
        if self.width_of(name) <= width {
            return name.to_owned();
        }
        let count = name.chars().count();
        let kept = kept.max(0) as usize;
        let end: String = name.chars().skip(count.saturating_sub(kept)).collect();
        format!("{}{end}", self.fit(name, width - self.width_of(&end)))
    }

    pub fn bar(&mut self, area: Area, progress: f64, expected: Option<f64>, color: Rgb) {
        let cells = area.width.max(0);
        let halves = (progress.clamp(0.0, 1.0) * f64::from(cells * 2)).round() as i32;
        let (full, half) = (halves / 2, halves % 2);
        let faint = Ink::new(self.palette.faint);
        self.text(area.x, area.y, &"━".repeat(full as usize), Ink::new(color));
        if half == 1 {
            self.text(area.x + full, area.y, "╸", Ink::new(color));
        }
        self.text(area.x + full + half, area.y, &"─".repeat((cells - full - half).max(0) as usize), faint);
        if let Some(expected) = expected {
            let tick = (expected.clamp(0.0, 1.0) * f64::from(cells - 1)).round() as i32;
            self.text(area.x + tick, area.y, "┃", Ink::new(self.palette.bright));
        }
    }

    fn revealed(&self, color: Rgb, y: i32) -> Rgb {
        if self.reveal >= 1.0 {
            return color;
        }
        let depth = y as f32 / self.painter.height().max(1) as f32;
        self.palette.base.mix(color, self.reveal * 2.0 - depth)
    }
}
