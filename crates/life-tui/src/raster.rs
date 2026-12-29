use crate::canvas::{Area, Canvas};
use crate::theme::Rgb;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

const COLUMNS: usize = 8;
const LINES: usize = 24;
const SAMPLES: f32 = (COLUMNS * LINES) as f32;
const CALM: f32 = 5.0;
const NEARLY_NONE: f32 = 0.3;
const NEARLY_ALL: f32 = 0.7;
const DRAWINGS_KEPT: usize = 24;
const HALF_LEFT: u8 = 0b01_0101;
const HALF_RIGHT: u8 = 0b10_1010;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub columns: i32,
    pub rows: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    character: char,
    ink: Rgb,
    paper: Rgb,
    shows_the_page: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Drawing {
    size: Size,
    pieces: Vec<Option<Piece>>,
}

impl Drawing {
    pub fn covers(&self, column: i32, row: i32) -> bool {
        let is_inside = (0..self.size.columns).contains(&column) && (0..self.size.rows).contains(&row);
        is_inside && self.pieces[(row * self.size.columns + column) as usize].is_some()
    }

    pub fn shows_the_page(&self, column: i32, row: i32) -> bool {
        let piece = self.pieces.get((row * self.size.columns + column) as usize).copied().flatten();
        piece.is_some_and(|piece| piece.shows_the_page)
    }

    pub fn paper_at(&self, column: i32, row: i32) -> Option<Rgb> {
        let is_drawn = self.covers(column, row);
        is_drawn.then(|| self.pieces[(row * self.size.columns + column) as usize].map(|piece| piece.paper))?
    }

    pub fn characters(&self) -> String {
        self.pieces.iter().flatten().map(|piece| piece.character).collect()
    }

    pub fn paint(&self, canvas: &mut Canvas<'_, '_>, area: Area) {
        for (index, piece) in self.pieces.iter().enumerate() {
            let (column, row) = (index as i32 % self.size.columns, index as i32 / self.size.columns);
            if let Some(Piece { character, ink, paper, .. }) = piece {
                canvas.cell(area.x + column, area.y + row, *character, *ink, *paper);
            }
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct Sum {
    covered: f32,
    color: [f32; 3],
}

impl Sum {
    fn add(&mut self, color: Rgb) {
        self.covered += 1.0;
        for (sum, channel) in self.color.iter_mut().zip([color.0, color.1, color.2]) {
            *sum += f32::from(channel);
        }
    }

    fn and(self, other: Self) -> Self {
        let color = std::array::from_fn(|channel| self.color[channel] + other.color[channel]);
        Self { covered: self.covered + other.covered, color }
    }

    fn without(self, other: Self) -> Self {
        let color = std::array::from_fn(|channel| self.color[channel] - other.color[channel]);
        Self { covered: self.covered - other.covered, color }
    }

    fn on(self, paper: [f32; 3], count: f32) -> [f32; 3] {
        std::array::from_fn(|channel| self.color[channel] + paper[channel] * (count - self.covered))
    }

    fn mean(self) -> [f32; 3] {
        self.color.map(|sum| sum / self.covered.max(1.0))
    }
}

struct Tile {
    corners: [Sum; 6],
    left: [Sum; COLUMNS],
    lower: [Sum; COLUMNS],
    whole: Sum,
    squares: f32,
}

#[derive(Clone, Copy)]
enum Stamp {
    Nothing,
    Corners(u8),
    Left(usize),
    Lower(usize),
}

impl Stamp {
    fn all(is_plain: bool) -> Vec<Self> {
        if is_plain {
            return vec![Self::Nothing, Self::Corners(HALF_LEFT), Self::Lower(4)];
        }
        let corners = (1..=62).map(Self::Corners);
        let left = (2..=6).map(Self::Left);
        std::iter::once(Self::Nothing).chain(corners).chain(left).chain((1..=7).map(Self::Lower)).collect()
    }

    fn character(self) -> char {
        const FIRST_CORNERS: u32 = 0x1fb00;
        let block = |code: u32| char::from_u32(code).unwrap_or(' ');
        match self {
            Self::Nothing => ' ',
            Self::Corners(HALF_LEFT) => '▌',
            Self::Corners(HALF_RIGHT) => '▐',
            Self::Corners(bits) => {
                let skipped = u32::from(bits > HALF_LEFT) + u32::from(bits > HALF_RIGHT);
                block(FIRST_CORNERS + u32::from(bits) - 1 - skipped)
            }
            Self::Left(eighths) => block(0x2590 - eighths as u32),
            Self::Lower(eighths) => block(0x2580 + eighths as u32),
        }
    }

    fn sum_in(self, tile: &Tile) -> (Sum, f32) {
        let eighth = SAMPLES / COLUMNS as f32;
        let all = |sums: &[Sum]| sums.iter().fold(Sum::default(), |all, sum| all.and(*sum));
        match self {
            Self::Nothing => (Sum::default(), 0.0),
            Self::Corners(bits) => {
                let chosen = (0..tile.corners.len()).filter(|bit| bits >> bit & 1 == 1);
                let sum = chosen.map(|bit| tile.corners[bit]).fold(Sum::default(), Sum::and);
                (sum, f32::from(bits.count_ones() as u8) * SAMPLES / tile.corners.len() as f32)
            }
            Self::Left(eighths) => (all(&tile.left[..eighths]), eighths as f32 * eighth),
            Self::Lower(eighths) => (all(&tile.lower[COLUMNS - eighths..]), eighths as f32 * eighth),
        }
    }
}

impl Tile {
    fn best_piece(&self, stamps: &[Stamp], page: Rgb) -> Option<Piece> {
        if self.whole.covered == 0.0 {
            return None;
        }
        let page = [page.0, page.1, page.2].map(f32::from);
        let body = self.whole.mean();
        let settled = |sum: Sum, count: f32| {
            let share = sum.covered / count.max(1.0);
            match share {
                _ if share < NEARLY_NONE => page,
                _ if share > NEARLY_ALL && share < 1.0 => body,
                _ => sum.on(page, count).map(|sum| sum / count.max(1.0)),
            }
        };
        let missed = |color: [f32; 3], sum: Sum, count: f32| -> f32 {
            let seen = sum.on(page, count);
            (0..3).map(|at| color[at] * color[at] * count - 2.0 * color[at] * seen[at]).sum()
        };
        let mut best: Option<(f32, Stamp, [f32; 3], [f32; 3])> = None;
        for stamp in stamps {
            let (inside, count) = stamp.sum_in(self);
            let (outside, rest) = (self.whole.without(inside), SAMPLES - count);
            let (ink, paper) = (settled(inside, count), settled(outside, rest));
            let error = (self.squares + missed(ink, inside, count) + missed(paper, outside, rest)) / SAMPLES;
            let error = if matches!(stamp, Stamp::Nothing) { error } else { error + CALM };
            if best.as_ref().is_none_or(|(least, ..)| error < *least) {
                best = Some((error, *stamp, ink, paper));
            }
        }
        let color =
            |[red, green, blue]: [f32; 3]| Rgb(red.round() as u8, green.round() as u8, blue.round() as u8);
        best.map(|(_, stamp, ink, paper)| Piece {
            character: stamp.character(),
            ink: color(ink),
            paper: color(paper),
            shows_the_page: self.whole.covered < SAMPLES,
        })
    }
}

pub fn corners(bits: u8) -> char {
    match bits & 0b11_1111 {
        0 => ' ',
        0b11_1111 => '█',
        bits => Stamp::Corners(bits).character(),
    }
}

fn square_of(color: Rgb) -> f32 {
    [color.0, color.1, color.2].map(|channel| f32::from(channel).powi(2)).iter().sum()
}

pub fn draw<Line>(
    size: Size,
    page_at: impl Fn(i32, i32) -> Rgb,
    is_plain: bool,
    may_hold: impl Fn(i32, i32) -> bool,
    line_at: impl Fn(f32) -> Line,
    color_at: impl Fn(&Line, f32) -> Option<Rgb>,
) -> Drawing {
    draw_over(None, |_, _| true, size, page_at, is_plain, may_hold, line_at, color_at)
}

#[allow(clippy::too_many_arguments)]
pub fn draw_over<Line>(
    before: Option<&Drawing>,
    is_changed: impl Fn(i32, i32) -> bool,
    size: Size,
    page_at: impl Fn(i32, i32) -> Rgb,
    is_plain: bool,
    may_hold: impl Fn(i32, i32) -> bool,
    line_at: impl Fn(f32) -> Line,
    color_at: impl Fn(&Line, f32) -> Option<Rgb>,
) -> Drawing {
    let before = before.filter(|before| before.size == size);
    let stamps = Stamp::all(is_plain);
    let mut pieces = Vec::with_capacity((size.columns * size.rows).max(0) as usize);
    for row in 0..size.rows {
        let lines: [_; LINES] =
            std::array::from_fn(|line| line_at((row as f32 + (line as f32 + 0.5) / LINES as f32) * 2.0));
        for column in 0..size.columns {
            if let Some(before) = before.filter(|_| !is_changed(column, row)) {
                pieces.push(before.pieces[pieces.len()]);
                continue;
            }
            if !may_hold(column, row) {
                pieces.push(None);
                continue;
            }
            let page = page_at(column, row);
            let page_square = square_of(page);
            let mut tile = Tile {
                corners: Default::default(),
                left: Default::default(),
                lower: Default::default(),
                whole: Sum::default(),
                squares: 0.0,
            };
            for (at, line) in lines.iter().enumerate() {
                for dot in 0..COLUMNS {
                    let x = column as f32 + (dot as f32 + 0.5) / COLUMNS as f32;
                    let Some(color) = color_at(line, x) else {
                        tile.squares += page_square;
                        continue;
                    };
                    tile.corners[at / (LINES / 3) * 2 + dot / (COLUMNS / 2)].add(color);
                    tile.left[dot].add(color);
                    tile.lower[at / (LINES / COLUMNS)].add(color);
                    tile.whole.add(color);
                    tile.squares += square_of(color);
                }
            }
            pieces.push(tile.best_piece(&stamps, page));
        }
    }
    Drawing { size, pieces }
}

pub struct Gallery<Subject> {
    drawn: RefCell<VecDeque<(Subject, Rc<Drawing>)>>,
}

impl<Subject> Default for Gallery<Subject> {
    fn default() -> Self {
        Self { drawn: RefCell::default() }
    }
}

impl<Subject: PartialEq> Gallery<Subject> {
    pub fn get(&self, subject: Subject, draw: impl FnOnce(&Subject) -> Drawing) -> Rc<Drawing> {
        let mut drawn = self.drawn.borrow_mut();
        if let Some((_, drawing)) = drawn.iter().find(|(known, _)| *known == subject) {
            return drawing.clone();
        }
        let drawing = Rc::new(draw(&subject));
        if drawn.len() == DRAWINGS_KEPT {
            drawn.pop_front();
        }
        drawn.push_back((subject, drawing.clone()));
        drawing
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: Rgb = Rgb(20, 20, 30);

    fn disc(is_plain: bool) -> Drawing {
        let is_inside =
            |y: &f32, x: f32| ((x - 8.0).powi(2) + (y - 8.0).powi(2) < 49.0).then_some(Rgb(200, 90, 40));
        draw(Size { columns: 16, rows: 8 }, |_, _| PAGE, is_plain, |_, _| true, |y| y, is_inside)
    }

    #[test]
    fn a_drawing_is_made_once_for_a_subject_and_old_ones_are_let_go() {
        let gallery = Gallery::default();
        let first = gallery.get(1, |_| disc(false));
        assert!(Rc::ptr_eq(&first, &gallery.get(1, |_| disc(false))));
        assert!(!Rc::ptr_eq(&first, &gallery.get(2, |_| disc(false))));
        for subject in 3..100 {
            gallery.get(subject, |_| disc(true));
        }
        assert_eq!(gallery.drawn.borrow().len(), DRAWINGS_KEPT);
    }

    #[test]
    fn plain_terminals_get_only_half_blocks() {
        let used = |is_plain| {
            disc(is_plain).pieces.iter().flatten().map(|piece| piece.character).collect::<String>()
        };
        assert!(used(true).chars().all(|character| " ▌▄".contains(character)), "{}", used(true));
        assert!(used(false).chars().any(|character| !" ▌▄".contains(character)));
    }

    #[test]
    fn corners_are_the_sixty_two_signs_of_the_legacy_block() {
        let signs: Vec<char> = (1..=62).map(|bits| Stamp::Corners(bits).character()).collect();
        assert_eq!((signs[0], signs[20], signs[41], signs[61]), ('\u{1fb00}', '▌', '▐', '\u{1fb3b}'));
    }

    #[test]
    fn what_is_not_drawn_is_not_covered() {
        let drawing = disc(false);
        assert!(
            drawing.covers(8, 4) && !drawing.covers(0, 0) && !drawing.covers(16, 4) && !drawing.covers(8, -1)
        );
    }
}
