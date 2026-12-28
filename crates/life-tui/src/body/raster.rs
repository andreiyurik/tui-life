use super::shape::{Dressed, HEADS_WITH_ROOM, Outline, Tape, Wardrobe};
use crate::canvas::{Area, Canvas};
use crate::theme::{Palette, Rgb};
use std::cell::RefCell;
use std::rc::Rc;

const COLUMNS: usize = 8;
const LINES: usize = 24;
const SAMPLES: f32 = (COLUMNS * LINES) as f32;
const CALM: f32 = 5.0;
const NEARLY_NONE: f32 = 0.3;
const NEARLY_ALL: f32 = 0.7;
const HALF_LEFT: u8 = 0b01_0101;
const HALF_RIGHT: u8 = 0b10_1010;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Size {
    pub columns: i32,
    pub rows: i32,
}

impl Size {
    pub fn scale(self) -> f32 {
        scale_of(self.rows)
    }
}

pub fn scale_of(rows: i32) -> f32 {
    (rows as f32 * 2.0 - 0.4) / HEADS_WITH_ROOM
}

pub fn room_above(scale: f32) -> f32 {
    if scale < 6.0 { 0.0 } else { 0.05 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Piece {
    character: char,
    ink: Rgb,
    paper: Rgb,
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

    pub fn paint(&self, canvas: &mut Canvas<'_, '_>, area: Area) {
        for (index, piece) in self.pieces.iter().enumerate() {
            let (column, row) = (index as i32 % self.size.columns, index as i32 / self.size.columns);
            if let Some(Piece { character, ink, paper }) = piece {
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
        })
    }
}

pub fn draw(size: Size, palette: Palette, tape: Option<Tape>, is_plain: bool) -> Drawing {
    let (outline, wardrobe, stamps) = (Outline::default(), Wardrobe::of(palette), Stamp::all(is_plain));
    let scale = size.scale();
    let dressed = Dressed { wardrobe: &wardrobe, scale, tape, paper: palette.base };
    let page = palette.base;
    let page_square: f32 = [page.0, page.1, page.2].map(|channel| f32::from(channel).powi(2)).iter().sum();
    let mut pieces = Vec::with_capacity((size.columns * size.rows).max(0) as usize);
    for row in 0..size.rows {
        let slices: [_; LINES] = std::array::from_fn(|line| {
            let y = (row as f32 + (line as f32 + 0.5) / LINES as f32) * 2.0 / scale - room_above(scale);
            outline.slice(y)
        });
        for column in 0..size.columns {
            let mut tile = Tile {
                corners: Default::default(),
                left: Default::default(),
                lower: Default::default(),
                whole: Sum::default(),
                squares: 0.0,
            };
            for (line, slice) in slices.iter().enumerate() {
                for dot in 0..COLUMNS {
                    let x = column as f32 + (dot as f32 + 0.5) / COLUMNS as f32 - size.columns as f32 / 2.0;
                    let Some(color) = dressed.color_at(slice, x / scale) else {
                        tile.squares += page_square;
                        continue;
                    };
                    tile.corners[line / (LINES / 3) * 2 + dot / (COLUMNS / 2)].add(color);
                    tile.left[dot].add(color);
                    tile.lower[line / (LINES / COLUMNS)].add(color);
                    tile.whole.add(color);
                    tile.squares += [color.0, color.1, color.2]
                        .map(|channel| f32::from(channel).powi(2))
                        .iter()
                        .sum::<f32>();
                }
            }
            pieces.push(tile.best_piece(&stamps, page));
        }
    }
    Drawing { size, pieces }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Look {
    size: Size,
    palette: Palette,
    is_plain: bool,
}

type Drawn = Vec<(Option<Tape>, Rc<Drawing>)>;

#[derive(Default)]
pub struct Portraits {
    drawn: RefCell<Option<(Look, Drawn)>>,
}

impl Portraits {
    pub fn get(&self, size: Size, palette: Palette, tape: Option<Tape>, is_plain: bool) -> Rc<Drawing> {
        let look = Look { size, palette, is_plain };
        let mut kept = self.drawn.borrow_mut();
        if kept.as_ref().is_none_or(|(known, _)| *known != look) {
            *kept = Some((look, Vec::new()));
        }
        let (_, drawn) = kept.get_or_insert_with(|| (look, Vec::new()));
        if let Some((_, drawing)) = drawn.iter().find(|(known, _)| *known == tape) {
            return drawing.clone();
        }
        let drawing = Rc::new(draw(size, palette, tape, is_plain));
        drawn.push((tape, drawing.clone()));
        drawing
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::Place;

    const SMALL: Size = Size { columns: 16, rows: 16 };

    fn tape() -> Option<Tape> {
        Some(Tape { place: Place::Waist, color: Palette::default().good })
    }

    #[test]
    fn a_portrait_is_drawn_once_for_a_size_a_palette_and_a_place() {
        let portraits = Portraits::default();
        let palette = Palette::default();
        let first = portraits.get(SMALL, palette, tape(), false);
        assert!(Rc::ptr_eq(&first, &portraits.get(SMALL, palette, tape(), false)));
        assert!(!Rc::ptr_eq(&first, &portraits.get(SMALL, palette, None, false)));
        assert!(Rc::ptr_eq(&first, &portraits.get(SMALL, palette, tape(), false)));
        let wider = Size { columns: 28, rows: 32 };
        assert!(!Rc::ptr_eq(&first, &portraits.get(wider, palette, tape(), false)));
    }

    #[test]
    fn plain_terminals_get_only_half_blocks() {
        let drawing = draw(Size { columns: 28, rows: 32 }, Palette::default(), tape(), true);
        let used = drawing.pieces.iter().flatten().map(|piece| piece.character);
        assert!(used.clone().all(|character| " ▌▄".contains(character)));
        assert!(used.count() > 200);
    }

    #[test]
    fn corners_are_the_sixty_two_signs_of_the_legacy_block() {
        let signs: Vec<char> = (1..=62).map(|bits| Stamp::Corners(bits).character()).collect();
        assert_eq!((signs[0], signs[20], signs[41], signs[61]), ('\u{1fb00}', '▌', '▐', '\u{1fb3b}'));
    }
}
