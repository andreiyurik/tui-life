use crate::canvas::Area;
use crate::raster::{Drawing, Size, draw};
use crate::theme::{Palette, Rgb};
use std::f32::consts::{FRAC_PI_2, FRAC_PI_3, PI};

const ROOM_FOR_FLAG: f32 = 7.0;
const HALF_ROAD: f32 = 1.5;
const HALF_POST: f32 = 3.5;
const HALF_CELL: f32 = 0.5;
const HALF_DIAGONAL: f32 = 1.2;
const YOU: f32 = 2.5;
const YOU_INSIDE: f32 = 1.5;
const CLOTH: f32 = 5.5;
const LEAST_ROWS_TO_WIND: i32 = 13;
const LEAST_ROWS: i32 = 7;
const STEEP: f32 = 1.4;
const CLOSE_TO_A_MARK: f32 = 3.2;
const WRONG_SIDE: f32 = 3.0;
const GAP: f32 = 0.9;
const MOST_STEPS_APART: i32 = 60;
const STEPS_FOR_THE_WRONG_WAY: i32 = 20;

type Point = (f32, f32);

#[derive(Clone, Copy, Debug, PartialEq)]
enum Piece {
    Line { from: Point, to: Point },
    Arc { center: Point, radius: f32, from: f32, sweep: f32 },
}

impl Piece {
    fn length(self) -> f32 {
        match self {
            Self::Line { from, to } => (to.0 - from.0).hypot(to.1 - from.1),
            Self::Arc { radius, sweep, .. } => radius * sweep.abs(),
        }
    }

    fn at(self, share: f32) -> Point {
        match self {
            Self::Line { from, to } => (from.0 + (to.0 - from.0) * share, from.1 + (to.1 - from.1) * share),
            Self::Arc { center, radius, from, sweep } => {
                let angle = from + sweep * share;
                (center.0 + radius * angle.cos(), center.1 + radius * angle.sin())
            }
        }
    }

    fn nearest(self, (x, y): Point) -> Option<(f32, f32)> {
        match self {
            Self::Line { from, to } => {
                let (dx, dy) = (to.0 - from.0, to.1 - from.1);
                let share = (((x - from.0) * dx + (y - from.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                let near = self.at(share);
                Some(((x - near.0).hypot(y - near.1), share))
            }
            Self::Arc { center, radius, from, sweep } => {
                let turned = ((y - center.1).atan2(x - center.0) - from) * sweep.signum();
                let share = turned.rem_euclid(2.0 * PI) / sweep.abs();
                let away = ((x - center.0).hypot(y - center.1) - radius).abs();
                (share <= 1.0).then_some((away, share))
            }
        }
    }

    fn reaches(self, y: f32, by: f32) -> bool {
        let (top, bottom) = match self {
            Self::Line { from, to } => (from.1.min(to.1), from.1.max(to.1)),
            Self::Arc { center, radius, .. } => (center.1 - radius, center.1 + radius),
        };
        (top - by..=bottom + by).contains(&y)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Road {
    pieces: Vec<(Piece, f32)>,
    length: f32,
    pub size: Size,
}

fn on_a_line(y: f32) -> f32 {
    y.floor() + HALF_CELL
}

impl Road {
    pub const LEAST_COLUMNS: i32 = 34;

    pub fn rows_within(rows: i32) -> i32 {
        match rows {
            _ if rows < LEAST_ROWS => 0,
            _ if rows < LEAST_ROWS_TO_WIND => rows.min(LEAST_ROWS + 1),
            _ => rows,
        }
    }

    pub fn within(columns: i32, rows: i32) -> Option<Self> {
        if columns < Self::LEAST_COLUMNS || rows < LEAST_ROWS {
            return None;
        }
        let (left, right) = (YOU, columns as f32 - ROOM_FOR_FLAG);
        let high = 5.5;
        let pieces = if rows < LEAST_ROWS_TO_WIND {
            let low = high + 6.0;
            let radius = low - high;
            let run = 2.0 * radius * FRAC_PI_3.sin();
            let bend = left + (right - left) * 0.36;
            vec![
                Piece::Line { from: (left, low), to: (bend, low) },
                Piece::Arc { center: (bend, low - radius), radius, from: FRAC_PI_2, sweep: -FRAC_PI_3 },
                Piece::Arc {
                    center: (bend + run, low),
                    radius,
                    from: FRAC_PI_2 + 2.0 * FRAC_PI_3,
                    sweep: FRAC_PI_3,
                },
                Piece::Line { from: (bend + run, high), to: (right, high) },
            ]
        } else {
            let low = on_a_line(rows as f32 * 2.0 - 4.5);
            let middle = on_a_line((high + low) / 2.0);
            let (above, below) = ((middle - high) / 2.0, (low - middle) / 2.0);
            let (first, last) = (left + above, right - below);
            vec![
                Piece::Line { from: (left, low), to: (last, low) },
                Piece::Arc { center: (last, low - below), radius: below, from: FRAC_PI_2, sweep: -PI },
                Piece::Line { from: (last, middle), to: (first, middle) },
                Piece::Arc { center: (first, middle - above), radius: above, from: FRAC_PI_2, sweep: PI },
                Piece::Line { from: (first, high), to: (right, high) },
            ]
        };
        let length = pieces.iter().map(|piece| piece.length()).sum::<f32>();
        let mut before = 0.0;
        let pieces = pieces
            .into_iter()
            .map(|piece| {
                let start = before;
                before += piece.length();
                (piece, start)
            })
            .collect();
        Some(Self { pieces, length, size: Size { columns, rows } })
    }

    pub fn at(&self, share: f32) -> Point {
        let along = share.clamp(0.0, 1.0) * self.length;
        let held = self.pieces.iter().rev().find(|(_, start)| *start <= along).or(self.pieces.first());
        held.map_or((0.0, 0.0), |(piece, start)| piece.at(((along - start) / piece.length()).min(1.0)))
    }

    pub fn length(&self) -> f32 {
        self.length
    }

    fn is_steep(&self, share: f32) -> bool {
        let step = 1.0 / self.length;
        let (before, after) = (self.at(share - step), self.at(share + step));
        (after.1 - before.1).abs() > (after.0 - before.0).abs() * STEEP
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pace {
    Good,
    Behind,
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    pub road: Road,
    pub you: f32,
    pub today: Option<f32>,
    pub stones: Vec<f32>,
    pub pace: Pace,
    pub palette: Palette,
    pub is_plain: bool,
}

struct Marks {
    you: Option<Point>,
    today: Option<Point>,
    is_today_steep: bool,
    end: Point,
}

impl Marks {
    fn are_near(&self, (x, y): Point) -> bool {
        let is_near = |mark: Point| (x - mark.0).abs() < ROOM_FOR_FLAG && (y - mark.1).abs() < ROOM_FOR_FLAG;
        is_near(self.end) || self.you.is_some_and(is_near) || self.today.is_some_and(is_near)
    }
}

struct Paints {
    done: Rgb,
    late: Rgb,
    ahead: Rgb,
    passed: Rgb,
}

fn cell_of((x, y): Point) -> Point {
    (on_a_line(x), on_a_line(y))
}

impl Walk {
    pub fn color(&self) -> Rgb {
        if self.pace == Pace::Behind { self.palette.warn } else { self.palette.good }
    }

    fn touches_you(&self, share: f32) -> bool {
        let (you, post) = (cell_of(self.road.at(self.you)), cell_of(self.road.at(share)));
        let (across, down) =
            if self.road.is_steep(share) { (HALF_POST, HALF_CELL) } else { (HALF_CELL, HALF_POST) };
        let (aside, above) = ((you.0 - post.0).abs(), (you.1 - post.1).abs());
        aside < YOU + across + GAP && above < YOU + down + GAP
    }

    pub fn today_apart(&self) -> Option<f32> {
        let today = self.today?;
        if self.pace == Pace::Closed || !self.touches_you(today) {
            return Some(today);
        }
        let way = if today >= self.you { 1.0 } else { -1.0 };
        let step = HALF_CELL / self.road.length;
        let places = (1..MOST_STEPS_APART).flat_map(|count| {
            let away = count as f32 * step;
            [(self.you + way * away, count), (self.you - way * away, count + STEPS_FOR_THE_WRONG_WAY)]
        });
        let free = places.filter(|(share, _)| (0.0..=1.0).contains(share) && !self.touches_you(*share));
        free.min_by_key(|(_, cost)| *cost).map(|(share, _)| share).or(Some(today))
    }

    fn paints(&self) -> Paints {
        let Palette { raised, text, warn, .. } = self.palette;
        let color = self.color();
        Paints {
            done: color,
            late: raised.mix(warn, 0.38),
            ahead: raised.mix(text, 0.20),
            passed: color.mix(raised, 0.55),
        }
    }

    pub fn draw(&self) -> Drawing {
        let paints = self.paints();
        let reach = HALF_ROAD + 0.1;
        let line_at = |y: f32| {
            let near = self.road.pieces.iter().filter(|(piece, _)| piece.reaches(y, reach));
            (y, near.copied().collect::<Vec<_>>())
        };
        let stones: Vec<(Point, Rgb)> = self
            .stones
            .iter()
            .filter(|share| self.shows_stone(**share))
            .map(|share| {
                let color = if *share < self.you { paints.passed } else { self.palette.bright };
                (cell_of(self.road.at(*share)), color)
            })
            .collect();
        let today = self.today_apart();
        let marks = Marks {
            you: (self.pace != Pace::Closed).then(|| cell_of(self.road.at(self.you))),
            today: today.filter(|_| self.pace != Pace::Closed).map(|today| cell_of(self.road.at(today))),
            is_today_steep: today.is_some_and(|today| self.road.is_steep(today)),
            end: cell_of(self.road.at(1.0)),
        };
        let may_hold = |column: i32, row: i32| {
            let cell = (column as f32 + 0.5, row as f32 * 2.0 + 1.0);
            let nearest = self.road.pieces.iter().filter_map(|(piece, _)| piece.nearest(cell));
            marks.are_near(cell) || nearest.map(|(away, _)| away).any(|away| away < HALF_ROAD + HALF_DIAGONAL)
        };
        draw(
            self.road.size,
            |_, _| self.palette.raised,
            self.is_plain,
            may_hold,
            line_at,
            |(y, near), x| {
                self.mark_at((x, *y), &marks).or_else(|| {
                    let on_road = self.road_at((x, *y), near, &paints)?;
                    let is_on =
                        |place: Point| (x - place.0).abs() < HALF_CELL && (y - place.1).abs() < HALF_CELL;
                    let stone = stones.iter().find(|(place, _)| is_on(*place)).map(|(_, color)| *color);
                    Some(stone.unwrap_or(on_road))
                })
            },
        )
    }

    pub fn shows_stone(&self, share: f32) -> bool {
        let is_clear = |mark: f32| (share - mark).abs() * self.road.length > CLOSE_TO_A_MARK;
        let is_on_a_side =
            share < self.you || self.today.is_none_or(|today| share > today) || self.pace != Pace::Behind;
        (0.0..1.0).contains(&share)
            && is_on_a_side
            && is_clear(1.0)
            && (self.pace == Pace::Closed || (is_clear(self.you) && self.today_apart().is_none_or(is_clear)))
    }

    fn road_at(&self, point: Point, near: &[(Piece, f32)], paints: &Paints) -> Option<Rgb> {
        let mut nearest: Option<(f32, f32)> = None;
        for (piece, start) in near {
            if let Some((away, share)) = piece.nearest(point)
                && away <= HALF_ROAD
                && nearest.is_none_or(|(least, _)| away < least)
            {
                nearest = Some((away, (start + share * piece.length()) / self.road.length));
            }
        }
        let (_, share) = nearest?;
        Some(match () {
            () if share <= self.you => {
                let raised = self.palette.raised;
                raised.mix(paints.done, 0.5).mix(paints.done, share / self.you.max(0.01))
            }
            () if self.pace == Pace::Behind && self.today.is_some_and(|today| share <= today) => paints.late,
            () => paints.ahead,
        })
    }

    fn mark_at(&self, (x, y): Point, marks: &Marks) -> Option<Rgb> {
        let palette = self.palette;
        let end = marks.end;
        if let Some(you) = marks.you {
            let (aside, above) = ((x - you.0).abs(), (y - you.1).abs());
            let (near, far) = (aside.min(above), aside.max(above));
            if far < YOU && near < YOU_INSIDE {
                let is_state = (HALF_CELL..YOU_INSIDE).contains(&far);
                return Some(if is_state { self.color() } else { palette.bright });
            }
        }
        let (over, up) = (x - end.0, end.1 - y);
        if over.abs() < HALF_CELL && (-1.5..5.5).contains(&up) {
            return Some(palette.bright);
        }
        let cloth = if (up - 4.0).abs() < HALF_CELL { CLOTH - 1.0 } else { CLOTH };
        if (HALF_CELL..cloth).contains(&over) && (2.5..5.5).contains(&up) {
            return Some(palette.accent);
        }
        if let Some(today) = marks.today {
            let (dx, dy) = ((x - today.0).abs(), (y - today.1).abs());
            let (along, across) = if marks.is_today_steep { (dy, dx) } else { (dx, dy) };
            if along < HALF_CELL && across < HALF_POST {
                return Some(palette.bright);
            }
        }
        None
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prefers {
    Above,
    Below,
}

pub struct Signs<'a> {
    drawing: &'a Drawing,
    size: Size,
    taken: Vec<Area>,
}

impl<'a> Signs<'a> {
    pub fn on(drawing: &'a Drawing, size: Size) -> Self {
        Self { drawing, size, taken: Vec::new() }
    }

    fn is_free(&self, place: Area) -> bool {
        let around = place.x - 1..place.right() + 1;
        let is_open = around.clone().all(|column| !self.drawing.covers(column, place.y));
        let is_apart =
            |other: &Area| other.y != place.y || other.right() + 1 < around.start || around.end < other.x - 1;
        is_open && self.taken.iter().all(is_apart)
    }

    pub fn put(&mut self, (x, y): Point, width: i32, prefers: Prefers, reach: f32) -> Option<Area> {
        let cost = |place: Area| {
            let (left, right) = (place.x as f32, place.right() as f32);
            let middle = place.y as f32 * 2.0 + 1.0;
            let gap = (left - x).max(x - right).max(0.0);
            let is_wrong = (prefers == Prefers::Above) != (middle < y);
            let away = gap.hypot(middle - y);
            let aside = ((left + right) / 2.0 - x).abs() * 0.12;
            (away, away + aside + if is_wrong { WRONG_SIDE } else { 0.0 })
        };
        let rows = 0..self.size.rows;
        let places = rows.flat_map(|row| {
            (0..=self.size.columns - width).map(move |column| Area::new(column, row, width, 1))
        });
        let mut nearest_first = places
            .map(|place| (place, cost(place)))
            .filter(|(_, (away, _))| *away <= reach)
            .collect::<Vec<_>>();
        nearest_first.sort_by(|(_, (_, one)), (_, (_, other))| one.total_cmp(other));
        let place = nearest_first.into_iter().map(|(place, _)| place).find(|place| self.is_free(*place));
        self.taken.extend(place);
        place
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(i32, i32); 7] = [(34, 7), (68, 7), (68, 8), (60, 13), (60, 16), (90, 21), (110, 30)];

    fn walk(columns: i32, rows: i32, you: f32, today: f32) -> Walk {
        let pace = if you + 0.05 < today { Pace::Behind } else { Pace::Good };
        Walk {
            road: Road::within(columns, rows).unwrap(),
            you,
            today: Some(today),
            stones: (1..14).map(|week| week as f32 / 14.0).collect(),
            pace,
            palette: Palette::default(),
            is_plain: false,
        }
    }

    #[test]
    fn the_road_is_one_line_from_the_start_to_the_flag() {
        for (columns, rows) in SIZES {
            let road = Road::within(columns, rows).unwrap();
            let points: Vec<Point> = (0..=1000).map(|step| road.at(step as f32 / 1000.0)).collect();
            let step = road.length() / 1000.0;
            for pair in points.windows(2) {
                let walked = (pair[1].0 - pair[0].0).hypot(pair[1].1 - pair[0].1);
                assert!(walked <= step * 1.05, "{columns}x{rows} jumps at {:?}", pair[0]);
            }
            assert!(points[1000].0 > points[0].0 && points[1000].1 < points[0].1);
        }
        assert!(Road::within(33, 20).is_none() && Road::within(60, 6).is_none());
    }

    #[test]
    fn you_today_and_the_flag_stay_inside_at_every_share() {
        for (columns, rows) in SIZES {
            let road = Road::within(columns, rows).unwrap();
            for share in [-1.0, 0.0, 0.3, 0.5, 1.0, 7.5] {
                let (x, y) = cell_of(road.at(share));
                assert!(x - YOU >= -1.1 && x + ROOM_FOR_FLAG - 1.0 <= columns as f32, "{share} {x}");
                assert!(y - HALF_POST >= 0.0 && y + YOU <= rows as f32 * 2.0, "{columns}x{rows} {share} {y}");
            }
        }
    }

    #[test]
    fn you_and_today_never_touch() {
        for (columns, rows) in SIZES {
            for you in 0..=20 {
                for away in -20..=20 {
                    let (you, today) =
                        (you as f32 / 20.0, (you as f32 / 20.0 + away as f32 / 200.0).clamp(0.0, 1.0));
                    let walk = walk(columns, rows, you, today);
                    let shown = walk.today_apart().unwrap();
                    assert!((0.0..=1.0).contains(&shown));
                    assert!(!walk.touches_you(shown), "{columns}x{rows} {you} {today}");
                }
            }
        }
    }

    #[test]
    fn both_signs_find_a_place_that_covers_neither_the_road_nor_each_other() {
        for (columns, rows) in SIZES {
            for you in 0..=5 {
                for today in 0..=5 {
                    let walk = walk(columns, rows, you as f32 / 5.0, today as f32 / 5.0);
                    let drawing = walk.draw();
                    let mut signs = Signs::on(&drawing, walk.road.size);
                    let own = signs.put(walk.road.at(walk.you), 9, Prefers::Above, 99.0).unwrap();
                    let other =
                        signs.put(walk.road.at(today as f32 / 5.0), 11, Prefers::Below, 99.0).unwrap();
                    assert!(own.y != other.y || own.right() < other.x || other.right() < own.x);
                    for place in [own, other] {
                        assert!(place.x >= 0 && place.right() <= columns && (0..rows).contains(&place.y));
                        assert!((place.x..place.right()).all(|column| !drawing.covers(column, place.y)));
                    }
                }
            }
        }
    }

    #[test]
    fn stones_stand_apart_from_the_marks_and_never_on_what_is_late() {
        let walk = walk(60, 16, 0.3, 0.6);
        let shown: Vec<f32> = walk.stones.iter().copied().filter(|share| walk.shows_stone(*share)).collect();
        assert!(shown.iter().all(|share| *share < 0.3 || *share > 0.6), "{shown:?}");
        assert!(shown.len() >= 7);
    }
}
