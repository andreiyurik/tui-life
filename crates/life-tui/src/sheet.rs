use crate::bigtext;
use crate::canvas::{Area, Canvas, Ink};
use crate::keys::KEY_TO_DISCARD;
use crate::theme::{Palette, Rgb};
use opentui::prelude::{Component, Painter};
use std::cell::RefCell;

const WIDEST_TICK: i32 = 19;
const WIDEST: i32 = 104;
const RAIL_WIDTH: i32 = 18;
const WIDE_ENOUGH_FOR_RAIL: i32 = 78;
const LABEL_WIDTH: i32 = 23;
const LABEL_WIDTH_WHEN_NARROW: i32 = 14;
const NARROW: i32 = 46;
const FRAME: i32 = 3;
const TOP: i32 = 4;
const BOTTOM: i32 = 2;
const LEAST_ROWS_OF_A_PAD: i32 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Step(usize),
    Field(usize),
    Pick(usize, usize),
    Line(usize),
    Item(usize),
    Next,
    Back,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tone {
    #[default]
    Plain,
    Quiet,
    Good,
    Warn,
    Accent,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Space,
    Big(String),
    Title(String),
    Words(String, Tone),
    Told(Spot, String),
    Field(Field),
    Picks { index: usize, label: String, options: Vec<String>, chosen: usize, is_active: bool },
    Item(Item),
    Buttons { next: String, next_key: &'static str, back: String },
    SaveOrDiscard { is_changed: bool },
    Fact(String, String),
    Pad,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Field {
    pub index: usize,
    pub label: String,
    pub value: String,
    pub ghost: String,
    pub is_active: bool,
    pub is_secret: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub index: usize,
    pub mark: Option<bool>,
    pub is_a_tick: bool,
    pub name: String,
    pub note: String,
    pub aside: String,
    pub tone: Tone,
    pub is_active: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    Ahead,
    Skipped,
    Answered,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Page {
    pub heading: &'static str,
    pub aside: String,
    pub steps: Vec<(&'static str, StepState)>,
    pub at: usize,
    pub rows: Vec<Row>,
    pub hints: Vec<(&'static str, &'static str)>,
}

struct Frame {
    whole: Area,
    rail: Option<Area>,
    body: Area,
}

struct Placed<'a> {
    row: &'a Row,
    y: i32,
    height: i32,
}

pub struct Sheet {
    pub palette: Palette,
    pub reveal: f32,
    page: Page,
    hits: RefCell<Vec<(Area, Spot)>>,
}

impl Row {
    fn is_active(&self) -> bool {
        match self {
            Self::Field(field) => field.is_active,
            Self::Picks { is_active, .. } => *is_active,
            Self::Item(item) => item.is_active,
            Self::Words(_, tone) => *tone == Tone::Warn,
            _ => false,
        }
    }

    fn height(&self, width: i32) -> i32 {
        match self {
            Self::Big(text) => bigtext::render(text).map_or(1, |rows| rows.len() as i32),
            Self::Words(text, _) => wrapped(text, width).len() as i32,
            Self::Fact(_, text) => (wrapped(text, room_beside_label(width)).len() as i32).max(1),
            Self::Pad => 0,
            _ => 1,
        }
    }
}

fn wrapped(text: &str, width: i32) -> Vec<String> {
    let width = width.max(1) as usize;
    let mut lines: Vec<String> = Vec::new();
    for paragraph in text.lines() {
        lines.push(String::new());
        for word in paragraph.split_whitespace() {
            let line = lines.last_mut().expect("a line was just added");
            let is_first = line.is_empty();
            if !is_first && line.chars().count() + 1 + word.chars().count() > width {
                lines.push(word.to_owned());
                continue;
            }
            if !is_first {
                line.push(' ');
            }
            line.push_str(word);
        }
    }
    lines
}

fn frame(width: i32, height: i32, has_steps: bool) -> Frame {
    let across = WIDEST.min(width - 2 * if width >= WIDE_ENOUGH_FOR_RAIL { FRAME } else { 1 }).max(1);
    let whole = Area::new((width - across) / 2, 1, across, height - 2);
    let shows_rail = has_steps && width >= WIDE_ENOUGH_FOR_RAIL;
    let left = if shows_rail { RAIL_WIDTH + FRAME } else { 0 };
    let top = whole.y + TOP - 1;
    let tall = (height - top - BOTTOM).max(1);
    Frame {
        whole,
        rail: shows_rail.then(|| Area::new(whole.x, top, RAIL_WIDTH, tall)),
        body: Area::new(whole.x + left, top, across - left, tall),
    }
}

fn label_width(body_width: i32) -> i32 {
    if body_width < NARROW { LABEL_WIDTH_WHEN_NARROW } else { LABEL_WIDTH }
}

fn room_beside_label(body_width: i32) -> i32 {
    body_width - label_width(body_width) - 1
}

fn placed(rows: &[Row], body: Area) -> Vec<Placed<'_>> {
    let taken: i32 = rows.iter().map(|row| row.height(body.width)).sum();
    let rows_of_a_pad = (body.height - taken).max(LEAST_ROWS_OF_A_PAD);
    let mut y = body.y;
    let mut placed: Vec<Placed<'_>> = rows
        .iter()
        .map(|row| {
            let height = if *row == Row::Pad { rows_of_a_pad } else { row.height(body.width) };
            y += height;
            Placed { row, y: y - height, height }
        })
        .collect();
    let too_much = y - body.bottom();
    if too_much > 0 {
        let active = placed.iter().rfind(|one| one.row.is_active()).map_or(body.y, |one| one.y + one.height);
        let hidden = (active + 1 - body.bottom()).clamp(0, too_much);
        for one in &mut placed {
            one.y -= hidden;
        }
    }
    placed
}

impl Sheet {
    pub fn new(palette: Palette) -> Self {
        Self { palette, reveal: 1.0, page: Page::default(), hits: RefCell::default() }
    }

    pub fn page(&self) -> &Page {
        &self.page
    }

    pub fn show(&mut self, page: Page) {
        self.page = page;
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Spot> {
        self.hits.borrow().iter().rev().find(|(area, _)| area.contains(x, y)).map(|(_, spot)| *spot)
    }

    pub fn place_of_input(&self, (width, height): (u16, u16)) -> Option<Area> {
        let body = frame(i32::from(width), i32::from(height), !self.page.steps.is_empty()).body;
        let rows = placed(&self.page.rows, body);
        let active = rows.iter().find(|one| matches!(one.row, Row::Field(field) if field.is_active))?;
        let left = label_width(body.width) + 1;
        let area = Area::new(body.x + left, active.y, body.width - left - 1, 1);
        (area.width > 0 && area.y >= body.y && area.y < body.bottom()).then_some(area)
    }

    pub fn place_of_the_pad(&self, (width, height): (u16, u16)) -> Option<Area> {
        let body = frame(i32::from(width), i32::from(height), !self.page.steps.is_empty()).body;
        let pad = placed(&self.page.rows, body).into_iter().find(|one| *one.row == Row::Pad)?;
        Some(Area::new(body.x + 1, pad.y, (body.width - 2).max(1), pad.height))
    }

    fn mark(&self, area: Area, spot: Spot) {
        self.hits.borrow_mut().push((area, spot));
    }

    fn paint_steps(&self, canvas: &mut Canvas<'_, '_>, rail: Area) {
        let palette = canvas.palette;
        for (index, (name, state)) in self.page.steps.iter().enumerate() {
            let y =
                rail.y + index as i32 * if rail.height >= 2 * self.page.steps.len() as i32 { 2 } else { 1 };
            let is_here = index == self.page.at;
            let (sign, color) = match state {
                _ if is_here => ("●", palette.accent),
                StepState::Answered => ("✓", palette.good),
                StepState::Skipped => ("·", palette.muted),
                StepState::Ahead => ("○", palette.faint),
            };
            canvas.text(rail.x, y, sign, Ink::new(color));
            let ink = match state {
                _ if is_here => Ink::new(palette.bright).bold(),
                StepState::Ahead => Ink::new(palette.muted),
                _ => Ink::new(palette.text),
            };
            canvas.text(rail.x + 3, y, &canvas.fit(name, rail.width - 3), ink);
            self.mark(Area::new(rail.x, y, rail.width, 1), Spot::Step(index));
        }
    }

    fn paint_row(&self, canvas: &mut Canvas<'_, '_>, body: Area, placed: &Placed<'_>) {
        let palette = canvas.palette;
        let y = placed.y;
        let line = Area::new(body.x, y, body.width, 1);
        match placed.row {
            Row::Space => {}
            Row::Pad => canvas.fill(Area { height: placed.height, ..line }, palette.raised),
            Row::Big(text) => {
                for (index, part) in bigtext::render(text).into_iter().flatten().enumerate() {
                    canvas.gradient(body.x, y + index as i32, &part, palette.accent, palette.cool);
                }
            }
            Row::Title(text) => {
                canvas.text(body.x, y, &canvas.fit(text, body.width), Ink::new(palette.bright).bold());
            }
            Row::Words(text, tone) => {
                paint_wrapped(canvas, body, (body.x, y), text, color(palette, *tone));
            }
            Row::Told(spot, text) => {
                canvas.text(body.x, y, "✓", Ink::new(palette.good));
                canvas.text(body.x + 3, y, &canvas.fit(text, body.width - 3), Ink::new(palette.text));
                self.mark(line, *spot);
            }
            Row::Field(field) => self.paint_field(canvas, body, y, field),
            Row::Picks { index, label, options, chosen, is_active } => {
                paint_label(canvas, body, y, label, *is_active);
                self.mark(line, Spot::Field(*index));
                let mut x = body.x + label_width(body.width) + 1;
                let wide = |names: &[String]| names.iter().map(|name| canvas.width_of(name) + 3).sum::<i32>();
                let room = body.right() - x + 1;
                let first = (0..*chosen).find(|first| wide(&options[*first..=*chosen]) <= room);
                let first = first.unwrap_or(*chosen);
                for (option, name) in options.iter().enumerate().skip(first) {
                    let shown = format!(" {name} ");
                    let width = canvas.width_of(&shown);
                    if x + width > body.right() {
                        break;
                    }
                    let is_chosen = option == *chosen;
                    if is_chosen {
                        let shade = if *is_active { palette.selection } else { palette.raised };
                        canvas.fill(Area::new(x, y, width, 1), shade);
                    }
                    let ink =
                        if is_chosen { Ink::new(palette.bright).bold() } else { Ink::new(palette.muted) };
                    canvas.text(x, y, &shown, ink);
                    self.mark(Area::new(x, y, width, 1), Spot::Pick(*index, option));
                    x += width + 1;
                }
            }
            Row::Item(item) => self.paint_item(canvas, line, item),
            Row::Fact(label, text) => {
                if y >= body.y {
                    paint_label(canvas, body, y, label, false);
                }
                paint_wrapped(canvas, body, (body.x + label_width(body.width) + 1, y), text, palette.bright);
            }
            Row::Buttons { next, next_key, back } => {
                self.paint_buttons(
                    canvas,
                    (body.x, y),
                    [(next, next_key, Spot::Next), (back, "Esc", Spot::Back)],
                );
            }
            Row::SaveOrDiscard { is_changed } => {
                let discard = if *is_changed { "Discard changes" } else { "" };
                let buttons = [("Save", "Esc", Spot::Next), (discard, KEY_TO_DISCARD, Spot::Back)];
                self.paint_buttons(canvas, (body.x, y), buttons);
            }
        }
    }

    fn paint_buttons(
        &self,
        canvas: &mut Canvas<'_, '_>,
        (x, y): (i32, i32),
        buttons: [(&str, &str, Spot); 2],
    ) {
        let palette = canvas.palette;
        let mut x = x;
        for ((text, key, spot), shade) in buttons.into_iter().zip([palette.selection, palette.raised]) {
            if text.is_empty() {
                continue;
            }
            let width = canvas.width_of(text) + canvas.width_of(key) + 6;
            canvas.fill(Area::new(x, y, width, 1), shade);
            let after = canvas.text(x + 2, y, text, Ink::new(palette.bright).bold());
            canvas.text(after + 2, y, key, Ink::new(palette.muted));
            self.mark(Area::new(x, y, width, 1), spot);
            x += width + 2;
        }
    }

    fn paint_field(&self, canvas: &mut Canvas<'_, '_>, body: Area, y: i32, field: &Field) {
        let palette = canvas.palette;
        paint_label(canvas, body, y, &field.label, field.is_active);
        let left = body.x + label_width(body.width);
        let own = Area::new(left, y, body.right() - left, 1);
        canvas.fill(own, if field.is_active { palette.selection } else { palette.raised });
        self.mark(Area::new(body.x, y, body.width, 1), Spot::Field(field.index));
        let room = own.width - 2;
        if field.value.is_empty() {
            canvas.text(left + 1, y, &canvas.fit(&field.ghost, room), Ink::new(palette.muted));
        } else if field.is_secret {
            let dots = field.value.chars().count().min((room - 1).max(0) as usize);
            canvas.text(left + 1, y, &"•".repeat(dots), Ink::new(palette.bright));
        } else if !field.is_active {
            canvas.text(left + 1, y, &canvas.fit(&field.value, room), Ink::new(palette.bright));
        }
    }

    fn paint_item(&self, canvas: &mut Canvas<'_, '_>, line: Area, item: &Item) {
        let palette = canvas.palette;
        if item.is_active {
            canvas.fill(Area::new(line.x - 1, line.y, line.width + 1, 1), palette.selection);
        }
        let (sign, ink) = match item.mark {
            Some(true) if item.is_a_tick => ("[x]", Ink::new(palette.accent)),
            Some(false) if item.is_a_tick => ("[ ]", Ink::new(palette.muted)),
            Some(true) => ("●", Ink::new(palette.accent)),
            Some(false) => ("○", Ink::new(palette.muted)),
            None => ("›", Ink::new(palette.accent)),
        };
        canvas.text(line.x, line.y, sign, ink);
        let (from, column) = if item.is_a_tick { (line.x + 4, WIDEST_TICK) } else { (line.x + 3, 14) };
        let mut end = line.right() - 1;
        if !item.aside.is_empty() {
            let aside = canvas.fit(&item.aside, line.width / 2);
            end = canvas.right(end, line.y, &aside, Ink::new(color(palette, item.tone))) - 2;
        }
        let name = canvas.fit(&item.name, end - from);
        let after = canvas.text(from, line.y, &name, Ink::new(palette.bright));
        let start = (from + column).max(after + 2);
        if !item.note.is_empty() && end - start >= 8 {
            canvas.text(start, line.y, &canvas.fit(&item.note, end - start), Ink::new(palette.muted));
        }
        self.mark(line, Spot::Item(item.index));
    }

    fn paint_hints(&self, canvas: &mut Canvas<'_, '_>, line: Area) {
        let palette = canvas.palette;
        let mut x = line.x;
        for (key, does) in &self.page.hints {
            if x + canvas.width_of(key) + canvas.width_of(does) + 1 > line.right() {
                break;
            }
            x = canvas.text(x, line.y, key, Ink::new(palette.text)) + 1;
            x = canvas.text(x, line.y, does, Ink::new(palette.muted)) + 3;
        }
    }
}

fn paint_wrapped(canvas: &mut Canvas<'_, '_>, body: Area, (x, y): (i32, i32), text: &str, color: Rgb) {
    let room = body.right() - x;
    for (index, part) in wrapped(text, room).iter().enumerate() {
        let y = y + index as i32;
        if y >= body.y && y < body.bottom() {
            canvas.text(x, y, &canvas.fit(part, room), Ink::new(color));
        }
    }
}

fn paint_label(canvas: &mut Canvas<'_, '_>, body: Area, y: i32, label: &str, is_active: bool) {
    let palette = canvas.palette;
    let ink = Ink::new(if is_active { palette.accent } else { palette.muted });
    canvas.text(body.x, y, &canvas.fit(label, label_width(body.width) - 1), ink);
}

fn color(palette: Palette, tone: Tone) -> Rgb {
    match tone {
        Tone::Plain => palette.text,
        Tone::Quiet => palette.muted,
        Tone::Good => palette.good,
        Tone::Warn => palette.warn,
        Tone::Accent => palette.accent,
    }
}

impl Component for Sheet {
    fn paint(&self, painter: &mut Painter<'_>) {
        self.hits.borrow_mut().clear();
        let palette = self.palette;
        let mut canvas = Canvas::new(painter, palette, self.reveal);
        let window = canvas.area();
        canvas.fill(window, palette.base);
        let has_steps = !self.page.steps.is_empty();
        let Frame { whole, rail, body } = frame(window.width, window.height, has_steps);
        let after = canvas.text(whole.x, whole.y, "L I F E", Ink::new(palette.accent).bold()) + 3;
        let after = canvas.text(after, whole.y, self.page.heading, Ink::new(palette.bright).bold()) + 2;
        if after + canvas.width_of(&self.page.aside) <= whole.right() {
            canvas.right(whole.right(), whole.y, &self.page.aside, Ink::new(palette.muted));
        }
        if has_steps {
            let done = self.page.at as f64 / (self.page.steps.len() - 1).max(1) as f64;
            canvas.bar(Area::new(whole.x, whole.y + 1, whole.width, 1), done, None, palette.accent);
        }
        if let Some(rail) = rail {
            self.paint_steps(&mut canvas, rail);
        }
        for placed in placed(&self.page.rows, body) {
            if placed.y < body.bottom() && placed.y + placed.height > body.y {
                self.paint_row(&mut canvas, body, &placed);
            }
        }
        self.paint_hints(&mut canvas, Area::new(whole.x, window.height - 1, whole.width, 1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(index: usize, is_active: bool) -> Row {
        Row::Field(Field { index, is_active, ..Field::default() })
    }

    #[test]
    fn the_active_field_stays_in_sight_when_there_is_too_much_to_show() {
        let mut sheet = Sheet::new(Palette::default());
        let rows = |active: usize| (0..40).map(|index| field(index, index == active)).collect::<Vec<_>>();
        for active in [0, 5, 20, 39] {
            sheet.show(Page { rows: rows(active), ..Page::default() });
            let place = sheet.place_of_input((80, 24)).unwrap();
            assert!((4..23).contains(&place.y), "{active} is at {}", place.y);
        }
    }

    #[test]
    fn words_are_wrapped_and_never_lost() {
        let lines = wrapped("one two three\nfour", 7);
        assert_eq!(lines, ["one two", "three", "four"]);
    }
}
