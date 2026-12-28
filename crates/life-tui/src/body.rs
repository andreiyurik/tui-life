mod portrait;
mod shape;

pub use portrait::Portraits;
pub use shape::{Outline, Slice, Tape};

use crate::canvas::Area;
use crate::raster::Size;
use jiff::civil::Date;
use life_core::health::{BODY_FAT, WEIGHT};
use portrait::{room_above, scale_of};
use std::cell::{Cell, RefCell};

const LEAST_ROWS: i32 = 12;
const MOST_ROWS: i32 = 56;
const ROWS_UNDER_THE_BODY: i32 = 3;
const LEAST_HISTORY_ROWS: i32 = 8;
const WIDEST_HISTORY: i32 = 60;
const BETWEEN_SCALES: i32 = 5;
const LABEL_ROWS: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Neck,
    Chest,
    Arm,
    Waist,
    Hips,
    Thigh,
    Weight,
    BodyFat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    Value,
    Correct(Date),
    Target,
    Height,
    Sex,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
}

impl Place {
    pub const ALL: [Self; 8] = [
        Self::Neck,
        Self::Chest,
        Self::Arm,
        Self::Waist,
        Self::Hips,
        Self::Thigh,
        Self::Weight,
        Self::BodyFat,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Neck => "neck",
            Self::Chest => "chest",
            Self::Arm => "arm",
            Self::Waist => "waist",
            Self::Hips => "hips",
            Self::Thigh => "thigh",
            Self::Weight => WEIGHT,
            Self::BodyFat => BODY_FAT,
        }
    }

    pub fn first_words(self) -> &'static str {
        match self {
            Self::Neck => "neck ",
            Self::Chest => "chest ",
            Self::Arm => "arm ",
            Self::Waist => "waist ",
            Self::Hips => "hips ",
            Self::Thigh => "thigh ",
            Self::Weight => "weight ",
            Self::BodyFat => "body-fat ",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Neck => "Neck",
            Self::Chest => "Chest",
            Self::Arm => "Arm",
            Self::Waist => "Waist",
            Self::Hips => "Hips",
            Self::Thigh => "Thigh",
            Self::Weight => "Weight",
            Self::BodyFat => "Body fat",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.name() == name)
    }

    pub fn is_on_the_tape(self) -> bool {
        self.height_on_body().is_some()
    }

    pub fn usual_unit(self) -> &'static str {
        match self {
            Self::Weight => "kg",
            Self::BodyFat => "%",
            _ => "cm",
        }
    }

    pub fn how_to_measure(self) -> &'static str {
        match self {
            Self::Neck => "Around the neck, just below the larynx",
            Self::Chest => "Around the fullest part, arms down",
            Self::Arm => "Around the middle of the upper arm, relaxed",
            Self::Waist => "Around the navel, after breathing out",
            Self::Hips => "Around the widest part",
            Self::Thigh => "Around the widest part of the leg",
            Self::Weight => "In the morning, before breakfast",
            Self::BodyFat => "From your scale, or worked out from the tape",
        }
    }

    pub fn side(self) -> Side {
        match self {
            Self::Chest | Self::Waist | Self::Thigh | Self::Weight => Side::Left,
            Self::Neck | Self::Arm | Self::Hips | Self::BodyFat => Side::Right,
        }
    }

    pub fn height_on_body(self) -> Option<f32> {
        Some(match self {
            Self::Neck => 1.09,
            Self::Chest => 2.24,
            Self::Arm => 2.42,
            Self::Waist => 2.85,
            Self::Hips => 3.62,
            Self::Thigh => 4.82,
            Self::Weight | Self::BodyFat => return None,
        })
    }

    pub fn beside(self, by: isize) -> Self {
        let at = (self as isize + by).rem_euclid(Self::ALL.len() as isize);
        Self::ALL[at as usize]
    }

    fn of_trunk_at(y: f32) -> Option<Self> {
        Some(match y {
            _ if y < 0.98 => return None,
            _ if y < 1.36 => Self::Neck,
            _ if y < 2.45 => Self::Chest,
            _ if y < 3.25 => Self::Waist,
            _ if y < 3.95 => Self::Hips,
            _ if y < 5.60 => Self::Thigh,
            _ if y < 6.80 => return None,
            _ => Self::Weight,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Typed {
    pub place: Place,
    pub asks: Asks,
}

#[derive(Default)]
pub struct HealthPage {
    pub area: Cell<Area>,
    pub typed: Option<Typed>,
    pub portraits: Portraits,
    pub shown_days: RefCell<Vec<Date>>,
}

impl HealthPage {
    pub fn shows(&self, day: Date) -> bool {
        self.shown_days.borrow().contains(&day)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    pub place: Place,
    pub area: Area,
    pub side: Side,
}

impl Label {
    pub fn field_row(self) -> Area {
        Area::new(self.area.x, self.area.bottom() - 1, self.area.width, 1)
    }

    pub fn paper(self) -> Area {
        Area::new(self.area.x - 1, self.area.y, self.area.width + 2, self.area.height)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Figure {
    pub area: Area,
    pub floor: Area,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub figure: Option<Figure>,
    pub labels: Vec<Label>,
    columns: Vec<Vec<Place>>,
    pub note: Area,
    pub history: Option<Area>,
}

#[derive(Clone, Copy)]
struct Manner {
    least_width: i32,
    label: i32,
    beside_body: i32,
    before_history: i32,
    history: i32,
    half_floor: i32,
}

const MANNERS: [Manner; 3] = [
    Manner { least_width: 170, label: 21, beside_body: 7, before_history: 12, history: 46, half_floor: 24 },
    Manner { least_width: 100, label: 17, beside_body: 5, before_history: 8, history: 40, half_floor: 19 },
    Manner { least_width: 0, label: 12, beside_body: 4, before_history: 5, history: 22, half_floor: 20 },
];

fn half_width(rows: i32) -> i32 {
    (shape::WIDEST * scale_of(rows)).ceil() as i32
}

impl Manner {
    fn block(self, rows: i32) -> i32 {
        2 * self.reach(rows)
    }

    fn reach(self, rows: i32) -> i32 {
        (self.label + half_width(rows) + self.beside_body).max(self.half_floor + 1)
    }
}

impl Figure {
    pub fn size(self) -> Size {
        Size { columns: self.area.width, rows: self.area.height }
    }

    pub fn center(self) -> i32 {
        self.area.x + self.area.width / 2
    }

    fn scale(self) -> f32 {
        scale_of(self.area.height)
    }

    fn row_at(self, y: f32) -> i32 {
        let scale = self.scale();
        self.area.y + ((y + room_above(scale)) * scale / 2.0).floor() as i32
    }

    fn slice_at(self, outline: &Outline, row: i32) -> (f32, Slice) {
        let scale = self.scale();
        let y = ((row - self.area.y) as f32 + 0.5) * 2.0 / scale - room_above(scale);
        (y, outline.slice(y))
    }

    pub fn edge_of(self, place: Place) -> Option<i32> {
        let slice = Outline::default().slice(place.height_on_body()?);
        let edge = if place == Place::Arm { slice.outer() } else { slice.trunk() } * self.scale();
        let center = self.center() as f32;
        Some(match place.side() {
            Side::Left => (center - edge - 0.5) as i32,
            Side::Right => (center + edge) as i32,
        })
    }

    pub fn spots(self) -> Vec<(Area, Place)> {
        let outline = Outline::default();
        let (center, scale) = (self.center() as f32, self.scale());
        let mut spots = Vec::new();
        let mut add = |row: i32, from: f32, to: f32, place: Place| {
            let (from, to) = ((center + from * scale).floor() as i32, (center + to * scale).ceil() as i32);
            if from < to {
                spots.push((Area::new(from, row, to - from, 1), place));
            }
        };
        for row in self.area.y..self.area.bottom() {
            let (y, slice) = self.slice_at(&outline, row);
            if let Some((inner, outer)) = slice.arm() {
                add(row, -outer, -inner, Place::Arm);
                add(row, inner, outer, Place::Arm);
            }
            if let Some(place) = Place::of_trunk_at(y) {
                add(row, -slice.trunk(), slice.trunk(), place);
            }
        }
        spots.push((self.floor, Place::Weight));
        spots
    }
}

impl Layout {
    pub fn of(area: Area, chosen: Place) -> Self {
        let manner =
            MANNERS.into_iter().find(|manner| area.width >= manner.least_width).unwrap_or(MANNERS[2]);
        let most = (area.height - ROWS_UNDER_THE_BODY).min(MOST_ROWS);
        let with_history = manner.before_history + manner.history;
        let fits =
            |beside: i32| (LEAST_ROWS..=most).rev().find(|rows| manner.block(*rows) + beside <= area.width);
        let wide_enough = fits(with_history).map(|rows| (rows, true));
        match wide_enough.or_else(|| fits(0).map(|rows| (rows, false))) {
            Some((rows, has_history)) => Self::around_a_body(area, manner, rows, has_history),
            None => Self::in_lines(area, chosen),
        }
    }

    fn around_a_body(area: Area, manner: Manner, rows: i32, has_history: bool) -> Self {
        let (reach, half) = (manner.reach(rows), half_width(rows));
        let block = manner.block(rows);
        let history = (area.width - block - manner.before_history).min(WIDEST_HISTORY);
        let used = if has_history { block + manner.before_history + history } else { block };
        let left = area.x + (area.width - used) / 2;
        let top = area.y + (area.height - rows - ROWS_UNDER_THE_BODY) / 2;
        let center = left + reach;
        let figure = Figure {
            area: Area::new(center - half - 1, top, 2 * (half + 1), rows),
            floor: Area::new(center - manner.half_floor, top + rows, 2 * manner.half_floor + 1, 1),
        };
        let mut labels = Vec::new();
        for side in [Side::Left, Side::Right] {
            let x = match side {
                Side::Left => left,
                Side::Right => center + reach - manner.label,
            };
            let mut free_from = top;
            for place in Place::ALL.into_iter().filter(|place| place.side() == side) {
                let Some(y) = place.height_on_body() else { continue };
                let y = figure.row_at(y).max(free_from);
                labels.push(Label { place, side, area: Area::new(x, y, manner.label, LABEL_ROWS) });
                free_from = y + LABEL_ROWS;
            }
        }
        let on_scale = manner.half_floor - 3;
        for (place, x) in [(Place::Weight, center - manner.half_floor + 1), (Place::BodyFat, center + 3)] {
            let area = Area::new(x, figure.floor.bottom(), on_scale, LABEL_ROWS);
            labels.push(Label { place, side: place.side(), area });
        }
        let in_side = |side: Side| {
            let mut column: Vec<&Label> = labels.iter().filter(|label| label.side == side).collect();
            column.sort_by_key(|label| label.area.y);
            column.into_iter().map(|label| label.place).collect()
        };
        let columns = vec![in_side(Side::Left), in_side(Side::Right)];
        let first = labels.iter().filter(|label| label.side == Side::Left).map(|label| label.area.y).min();
        let note = Area::new(left, top, figure.area.x - left, first.unwrap_or(top) - top);
        let history = has_history.then(|| {
            Area::new(left + block + manner.before_history, area.y.max(top), history, area.bottom() - top)
        });
        Self { figure: Some(figure), labels, columns, note, history }
    }

    fn in_lines(area: Area, chosen: Place) -> Self {
        const NARROWEST: i32 = 15;
        const WIDEST: i32 = 26;
        let columns = if area.width >= 2 * NARROWEST + BETWEEN_SCALES { 2 } else { 1 };
        let width = ((area.width - 2 - (columns - 1) * BETWEEN_SCALES) / columns).clamp(1, WIDEST);
        let sides = [Side::Left, Side::Right];
        let places: Vec<Vec<Place>> = if columns == 2 {
            let of = |side| {
                let tape = Place::ALL.into_iter().filter(move |place| place.side() == side);
                let (whole, tape): (Vec<_>, Vec<_>) = tape.partition(|place| !place.is_on_the_tape());
                [whole, tape].concat()
            };
            sides.map(of).to_vec()
        } else {
            vec![Place::ALL.to_vec()]
        };
        let count = places[0].len() as i32;
        let height = if area.height >= count * (LABEL_ROWS + 1) - 1 { LABEL_ROWS } else { 1 };
        let pitch = if height > 1 { height + 1 } else { 1 };
        let shown = ((area.height + pitch - height) / pitch).clamp(1, count);
        let at = places.iter().find_map(|column| column.iter().position(|place| *place == chosen));
        let first = (at.unwrap_or(0) as i32 + 1 - shown).max(0);
        let mut labels = Vec::new();
        for (column, places) in places.iter().enumerate() {
            let x = area.x + 1 + column as i32 * (width + BETWEEN_SCALES);
            for (row, place) in (0..shown).zip(places.iter().skip(first as usize)) {
                let area = Area::new(x, area.y + row * pitch, width, height);
                labels.push(Label { place: *place, side: sides[column], area });
            }
        }
        let from = area.x + 1 + columns * (width + BETWEEN_SCALES);
        let has_history = area.right() - from >= MANNERS[2].history && area.height >= LEAST_HISTORY_ROWS;
        let history = Area::new(from, area.y, (area.right() - from).min(WIDEST_HISTORY), area.height);
        let below = area.y + shown * pitch;
        Self {
            figure: None,
            labels,
            columns: places,
            note: Area::new(area.x + 1, below, area.width - 2, area.bottom() - below),
            history: has_history.then_some(history),
        }
    }

    pub fn label(&self, place: Place) -> Option<Label> {
        self.labels.iter().find(|label| label.place == place).copied()
    }

    pub fn step(&self, from: Place, way: Way) -> Option<Place> {
        let column = self.columns.iter().position(|places| places.contains(&from))?;
        let along = |by: isize| {
            let at = self.columns[column].iter().position(|place| *place == from)?;
            self.columns[column].get(at.checked_add_signed(by)?).copied()
        };
        let across = |by: isize| {
            let other = self.columns.get(column.checked_add_signed(by)?)?;
            let here = self.label(from)?.area.y;
            let near = self.labels.iter().filter(|label| other.contains(&label.place));
            near.min_by_key(|label| (label.area.y - here).abs()).map(|label| label.place)
        };
        match way {
            Way::Up => along(-1),
            Way::Down => along(1),
            Way::Left => across(-1),
            Way::Right => across(1),
        }
    }

    pub fn first(&self) -> Option<Place> {
        self.columns.iter().filter_map(|places| places.first()).copied().min()
    }

    pub fn last(&self) -> Option<Place> {
        self.columns.iter().filter_map(|places| places.last()).copied().max()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layout(width: i32, height: i32) -> Layout {
        let (_, _, body) = crate::screen::Screen::inside(Area::new(0, 0, width, height));
        Layout::of(body, Place::Weight)
    }

    #[test]
    fn everything_stays_inside_the_page_and_apart_at_every_size() {
        for width in (24..320).step_by(3) {
            for height in 8..90 {
                let (_, _, body) = crate::screen::Screen::inside(Area::new(0, 0, width, height));
                for chosen in Place::ALL {
                    let layout = Layout::of(body, chosen);
                    let inside = |area: Area| {
                        area.x >= body.x - 1
                            && area.right() <= body.right() + 1
                            && area.y >= body.y
                            && area.bottom() <= body.bottom()
                    };
                    let labels: Vec<Area> = layout.labels.iter().map(|label| label.paper()).collect();
                    let figure = layout.figure.iter().flat_map(|figure| [figure.area, figure.floor]);
                    let parts = || labels.iter().copied().chain(layout.history).chain(figure.clone());
                    assert!(parts().all(inside), "{width}x{height} {layout:?}");
                    let is_apart = |one: Area, other: Area| {
                        one.right() <= other.x
                            || other.right() <= one.x
                            || one.bottom() <= other.y
                            || other.bottom() <= one.y
                    };
                    let all: Vec<Area> = parts().collect();
                    for (at, one) in all.iter().enumerate() {
                        assert!(
                            all[at + 1..].iter().all(|other| is_apart(*one, *other)),
                            "{width}x{height} {layout:?}"
                        );
                    }
                    assert!(layout.label(chosen).is_some(), "{width}x{height}");
                }
            }
        }
    }

    #[test]
    fn a_window_of_eighty_columns_still_has_the_body_and_the_history() {
        for (width, height, rows) in [(80, 24, 16), (130, 40, 32), (200, 55, 47)] {
            let layout = layout(width, height);
            assert_eq!(layout.figure.unwrap().area.height, rows, "{width}x{height}");
            assert!(layout.history.is_some() && layout.labels.len() == Place::ALL.len());
        }
        assert_eq!(layout(40, 12).figure, None);
    }

    #[test]
    fn steps_follow_the_places_of_the_labels_and_reach_all_of_them() {
        for (width, height) in [(80, 24), (130, 40), (200, 55), (40, 12), (24, 8)] {
            let layout = layout(width, height);
            let mut reached = vec![Place::Weight];
            let mut next = 0;
            while next < reached.len() {
                for way in [Way::Left, Way::Right, Way::Up, Way::Down] {
                    let to = layout.step(reached[next], way);
                    if let Some(to) = to.filter(|to| !reached.contains(to)) {
                        reached.push(to);
                    }
                }
                next += 1;
            }
            assert_eq!(reached.len(), Place::ALL.len(), "{width}x{height}");
        }
        let wide = layout(130, 40);
        assert_eq!(wide.step(Place::Waist, Way::Down), Some(Place::Thigh));
        assert_eq!(wide.step(Place::Thigh, Way::Down), Some(Place::Weight));
        assert_eq!(wide.step(Place::Weight, Way::Right), Some(Place::BodyFat));
        assert_eq!(wide.step(Place::Neck, Way::Up), None);
    }

    #[test]
    fn every_place_of_the_body_answers_where_it_is_measured() {
        for (width, height) in [(80, 24), (130, 40), (200, 55)] {
            let figure = layout(width, height).figure.unwrap();
            let spots = figure.spots();
            for place in Place::ALL.into_iter().filter(|place| *place != Place::BodyFat) {
                let Some(y) = place.height_on_body() else { continue };
                let row = figure.row_at(y);
                assert!(spots.iter().any(|(area, held)| *held == place && area.y == row), "{place:?}");
            }
            assert!(spots.iter().all(|(area, _)| area.x >= figure.floor.x.min(figure.area.x)));
        }
    }
}
