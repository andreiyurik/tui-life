mod place;
mod portrait;
mod shape;

pub use life_core::vital::GARMIN;
pub use place::{Place, Side};
pub use portrait::Portraits;
pub use shape::{Outline, Slice, Tape};

use crate::canvas::Area;
use crate::raster::Size;
use crate::watching::WatchShown;
use jiff::civil::Date;
use portrait::{room_above, scale_of};
use std::cell::{Cell, RefCell};

const LEAST_ROWS: i32 = 12;
const MOST_ROWS: i32 = 56;
const ROWS_UNDER_THE_BODY: i32 = 3;
const LEAST_HISTORY_ROWS: i32 = 8;
const WIDEST_HISTORY: i32 = 60;
const BETWEEN_SCALES: i32 = 5;
const BETWEEN_PLATES: i32 = 2;
const WIDEST_PLATE: i32 = 20;
const LABEL_ROWS: i32 = 2;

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
    pub is_shape: bool,
    pub watch: WatchShown,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Shape,
    Add,
    More(usize, Place),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    pub chosen: Place,
    pub is_shape: bool,
    pub places: Vec<Place>,
}

impl Wanted {
    fn stands_on_the_shape(&self) -> bool {
        self.is_shape && (self.chosen.is_on_the_tape() || self.chosen.is_a_plate())
    }

    fn holds(&self, place: Place) -> bool {
        self.places.contains(&place)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    pub figure: Option<Figure>,
    pub labels: Vec<Label>,
    columns: Vec<Vec<Place>>,
    plates: Vec<Place>,
    pub buttons: Vec<(Area, Button)>,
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
    Manner { least_width: 100, label: 17, beside_body: 5, before_history: 6, history: 40, half_floor: 19 },
    Manner { least_width: 0, label: 15, beside_body: 2, before_history: 4, history: 22, half_floor: 20 },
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

    pub fn edge_of(self, place: Place, side: Side) -> Option<i32> {
        let slice = Outline::default().slice(place.height_on_body()?);
        let is_on_the_arm = matches!(place, Place::Arm | Place::Strength);
        let edge = if is_on_the_arm { slice.outer() } else { slice.trunk() } * self.scale();
        let center = self.center() as f32;
        Some(match side {
            Side::Left => (center - edge - 0.5) as i32,
            Side::Right => (center + edge) as i32,
        })
    }

    pub fn spots(self, is_shape: bool) -> Vec<(Area, Place)> {
        let outline = Outline::default();
        let (center, scale) = (self.center() as f32, self.scale());
        let mut spots = Vec::new();
        let mut add = |row: i32, from: f32, to: f32, place: Place| {
            let (from, to) = ((center + from * scale).floor() as i32, (center + to * scale).ceil() as i32);
            if from < to {
                spots.push((Area::new(from, row, to - from, 1), place));
            }
        };
        let arm = if is_shape { Place::Arm } else { Place::Strength };
        for row in self.area.y..self.area.bottom() {
            let (y, slice) = self.slice_at(&outline, row);
            if let Some((inner, outer)) = slice.arm() {
                add(row, -outer, -inner, arm);
                add(row, inner, outer, arm);
            }
            let trunk = if is_shape { Place::of_trunk_at(y) } else { Place::of_front_at(y) };
            if let Some(place) = trunk {
                add(row, -slice.trunk(), slice.trunk(), place);
            }
        }
        spots.push((self.floor, Place::Weight));
        spots
    }
}

fn window_on(count: usize, room: usize, at: usize) -> std::ops::Range<usize> {
    let first = (at + 1).saturating_sub(room).min(count.saturating_sub(room));
    first..(first + room).min(count)
}

impl Layout {
    pub fn of(area: Area, wanted: &Wanted) -> Self {
        let manner =
            MANNERS.into_iter().find(|manner| area.width >= manner.least_width).unwrap_or(MANNERS[2]);
        let most = (area.height - ROWS_UNDER_THE_BODY).min(MOST_ROWS);
        let with_history = manner.before_history + manner.history;
        let fits =
            |beside: i32| (LEAST_ROWS..=most).rev().find(|rows| manner.block(*rows) + beside <= area.width);
        let wide_enough = fits(with_history).map(|rows| (rows, true));
        match wide_enough.or_else(|| fits(0).map(|rows| (rows, false))) {
            Some((rows, has_history)) => Self::around_a_body(area, wanted, manner, rows, has_history),
            None => Self::in_lines(area, wanted),
        }
    }

    fn around_a_body(area: Area, wanted: &Wanted, manner: Manner, rows: i32, has_history: bool) -> Self {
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
        let is_shape = wanted.stands_on_the_shape();
        let front = if is_shape { &Place::ON_THE_TAPE[..] } else { &Place::IN_FRONT[..] };
        let mut layout = Self {
            figure: Some(figure),
            labels: Vec::new(),
            columns: Vec::new(),
            plates: Vec::new(),
            buttons: Vec::new(),
            note: Area::default(),
            history: has_history.then(|| {
                Area::new(left + block + manner.before_history, area.y.max(top), history, area.bottom() - top)
            }),
        };
        for side in [Side::Left, Side::Right] {
            let x = match side {
                Side::Left => left,
                Side::Right => center + reach - manner.label,
            };
            let mut free_from = top;
            let mut column = Vec::new();
            for place in front.iter().copied().filter(|place| place.side() == side && wanted.holds(*place)) {
                let Some(y) = place.height_on_body() else { continue };
                let y = figure.row_at(y).max(free_from);
                layout.labels.push(Label { place, side, area: Area::new(x, y, manner.label, LABEL_ROWS) });
                free_from = y + LABEL_ROWS;
                column.push(place);
            }
            let room = Area::new(x, free_from, manner.label, figure.floor.y - free_from);
            let is_listed = |place: &Place| !place.is_a_plate() && !front.contains(place) && !is_shape;
            let listed = wanted.places.iter().copied().filter(is_listed);
            let listed: Vec<Place> =
                listed.filter(|place| place.is_on_the_tape() == (side == Side::Left)).collect();
            layout.list(room, side, &listed, wanted.chosen);
            column.extend(listed);
            layout.columns.push(column);
        }
        let first = layout.labels.iter().filter(|label| label.side == Side::Left);
        let first = first.map(|label| label.area.y).min();
        layout.note = Area::new(left, top, figure.area.x - left, first.unwrap_or(top + rows / 3) - top);
        layout.put_plates(figure, block, wanted);
        layout
    }

    fn list(&mut self, room: Area, side: Side, places: &[Place], chosen: Place) {
        let mut rows = room.y..room.bottom();
        let row = |y: i32| Area { y, height: 1, ..room };
        if side == Side::Left {
            if rows.len() > places.len().min(2) + 2 {
                rows.end -= 1;
                self.buttons.push((row(rows.end), Button::Add));
            }
            if rows.len() > places.len().min(2) + 1 {
                rows.start += i32::from(rows.len() > places.len() + 2);
                self.buttons.push((row(rows.start), Button::Shape));
                rows.start += 1;
            }
        } else if rows.len() > places.len() {
            let spare = (rows.len() - places.len()) as i32;
            rows.start += (spare - spare / 3).max(1);
        }
        let room = rows.len();
        let is_too_much = places.len() > room;
        let shown = if is_too_much { room.saturating_sub(1).max(1) } else { room };
        let at = places.iter().position(|place| *place == chosen).unwrap_or(0);
        let window = window_on(places.len(), shown, at);
        for (y, place) in rows.clone().zip(&places[window.clone()]) {
            self.labels.push(Label { place: *place, side, area: row(y) });
        }
        if is_too_much && room > 1 {
            let next = places.get(window.end).copied().unwrap_or(places[0]);
            self.buttons.push((row(rows.end - 1), Button::More(places.len() - window.len(), next)));
        }
    }

    fn put_plates(&mut self, figure: Figure, block: i32, wanted: &Wanted) {
        let width = ((block - 2 * BETWEEN_PLATES) / 3).min(WIDEST_PLATE);
        let widths = if width < WIDEST_PLATE { [width + 1, width, width - 1] } else { [width; 3] };
        let mut x = figure.center() - (3 * width + 2 * BETWEEN_PLATES) / 2;
        for (place, width) in Place::PLATES.into_iter().zip(widths) {
            if wanted.holds(place) {
                let area = Area::new(x, figure.floor.bottom(), width, LABEL_ROWS);
                self.labels.push(Label { place, side: place.side(), area });
                self.plates.push(place);
            }
            x += width + BETWEEN_PLATES;
        }
    }

    fn in_lines(area: Area, wanted: &Wanted) -> Self {
        const NARROWEST: i32 = 15;
        const WIDEST: i32 = 26;
        let columns = if area.width >= 2 * NARROWEST + BETWEEN_SCALES { 2 } else { 1 };
        let width = ((area.width - 2 - (columns - 1) * BETWEEN_SCALES) / columns).clamp(1, WIDEST);
        let sides = [Side::Left, Side::Right];
        let mut whole = wanted.places.clone();
        whole.sort_by_key(|place| place.rank_in_lines());
        let mut places: Vec<Vec<Place>> = if columns == 2 {
            let of = |side| whole.iter().copied().filter(move |place| place.side() == side).collect();
            sides.map(of).to_vec()
        } else {
            vec![whole]
        };
        places.retain(|column| !column.is_empty());
        let count = places.iter().map(Vec::len).max().unwrap_or(1) as i32;
        let height = if area.height >= count * (LABEL_ROWS + 1) - 1 { LABEL_ROWS } else { 1 };
        let pitch = if height > 1 { height + 1 } else { 1 };
        let shown = ((area.height + pitch - height) / pitch).clamp(1, count);
        let mut labels = Vec::new();
        for (column, places) in places.iter().enumerate() {
            let x = area.x + 1 + column as i32 * (width + BETWEEN_SCALES);
            let at = places.iter().position(|place| *place == wanted.chosen).unwrap_or(0);
            let window = window_on(places.len(), shown as usize, at);
            for (row, place) in (0..shown).zip(&places[window]) {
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
            plates: Vec::new(),
            buttons: Vec::new(),
            note: Area::new(area.x + 1, below, area.width - 2, area.bottom() - below),
            history: has_history.then_some(history),
        }
    }

    pub fn label(&self, place: Place) -> Option<Label> {
        self.labels.iter().find(|label| label.place == place).copied()
    }

    pub fn step(&self, from: Place, way: Way) -> Option<Place> {
        let is_right = matches!(way, Way::Right | Way::Down);
        let by = if is_right { 1 } else { -1 };
        if let Some(at) = self.plates.iter().position(|place| *place == from) {
            return match way {
                Way::Left | Way::Right => self.plates.get(at.checked_add_signed(by)?).copied(),
                Way::Up => {
                    let column = if at + 1 == self.plates.len() && at > 0 { 1 } else { 0 };
                    let last = |column: usize| self.columns.get(column)?.last().copied();
                    last(column).or_else(|| last(1 - column))
                }
                Way::Down => None,
            };
        }
        let column = self.columns.iter().position(|places| places.contains(&from))?;
        if matches!(way, Way::Left | Way::Right) {
            let other = self.columns.get(column.checked_add_signed(by)?)?;
            let here = self.label(from)?.area.y;
            let near = self.labels.iter().filter(|label| other.contains(&label.place));
            return near.min_by_key(|label| (label.area.y - here).abs()).map(|label| label.place);
        }
        let at = self.columns[column].iter().position(|place| *place == from)?;
        let along = at.checked_add_signed(by).and_then(|at| self.columns[column].get(at).copied());
        let below = if column == 0 { self.plates.first() } else { self.plates.last() };
        along.or_else(|| below.copied().filter(|_| way == Way::Down))
    }

    pub fn first(&self) -> Option<Place> {
        self.columns.iter().find_map(|places| places.first()).copied()
    }

    pub fn last(&self) -> Option<Place> {
        self.plates.last().or_else(|| self.columns.last()?.last()).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZES: [(i32, i32); 3] = [(80, 24), (130, 40), (200, 55)];
    const USUAL: [Place; 9] = [
        Place::Sleep,
        Place::Endurance,
        Place::Strength,
        Place::Waist,
        Place::Pressure,
        Place::Weight,
        Place::BodyFat,
        Place::Garmin,
        Place::Ldl,
    ];

    fn body(width: i32, height: i32) -> Area {
        crate::screen::Screen::inside(Area::new(0, 0, width, height)).2
    }

    fn wanted(places: &[Place], is_shape: bool, chosen: Place) -> Wanted {
        let is_wanted = |place: &Place| places.contains(place) || *place == chosen;
        Wanted { chosen, is_shape, places: Place::ALL.into_iter().filter(is_wanted).collect() }
    }

    fn usual(width: i32, height: i32) -> Layout {
        Layout::of(body(width, height), &wanted(&USUAL, false, Place::Weight))
    }

    #[test]
    fn everything_stays_inside_the_page_and_apart_at_every_size() {
        for width in (24..320).step_by(3) {
            for height in 8..90 {
                let body = body(width, height);
                for chosen in Place::ALL {
                    for (places, is_shape) in
                        [(&USUAL[..], false), (&Place::ALL[..], false), (&USUAL[..], true)]
                    {
                        let layout = Layout::of(body, &wanted(places, is_shape, chosen));
                        let inside = |area: Area| {
                            area.x >= body.x - 1
                                && area.right() <= body.right() + 1
                                && area.y >= body.y
                                && area.bottom() <= body.bottom()
                        };
                        let labels: Vec<Area> = layout.labels.iter().map(|label| label.paper()).collect();
                        let buttons = layout.buttons.iter().map(|(area, _)| *area);
                        let figure = layout.figure.iter().flat_map(|figure| [figure.area, figure.floor]);
                        let parts = labels.iter().copied().chain(layout.history).chain(figure).chain(buttons);
                        let all: Vec<Area> = parts.collect();
                        assert!(all.iter().copied().all(inside), "{width}x{height} {chosen:?} {layout:?}");
                        let is_apart = |one: Area, other: Area| {
                            one.right() <= other.x
                                || other.right() <= one.x
                                || one.bottom() <= other.y
                                || other.bottom() <= one.y
                        };
                        for (at, one) in all.iter().enumerate() {
                            assert!(
                                all[at + 1..].iter().all(|other| is_apart(*one, *other)),
                                "{width}x{height} {chosen:?} {one:?} {layout:?}"
                            );
                        }
                        assert!(layout.label(chosen).is_some(), "{width}x{height} {chosen:?} {layout:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_window_of_eighty_columns_still_has_the_body_and_the_history() {
        for ((width, height), rows) in SIZES.into_iter().zip([16, 32, 47]) {
            let layout = usual(width, height);
            assert_eq!(layout.figure.unwrap().area.height, rows, "{width}x{height}");
            assert!(layout.history.is_some() && layout.labels.len() == USUAL.len(), "{width}x{height}");
            assert_eq!(layout.buttons.len(), 2, "{width}x{height}");
        }
        assert_eq!(usual(40, 12).figure, None);
    }

    #[test]
    fn steps_follow_the_places_of_the_labels_and_reach_all_of_them() {
        for (width, height) in [(80, 24), (130, 40), (200, 55), (40, 12), (24, 8)] {
            for (places, is_shape) in [(&USUAL[..], false), (&Place::ALL[..], false), (&USUAL[..], true)] {
                let of = |chosen: Place| Layout::of(body(width, height), &wanted(places, is_shape, chosen));
                let mut reached = vec![Place::Weight];
                let mut next = 0;
                while next < reached.len() {
                    for way in [Way::Left, Way::Right, Way::Up, Way::Down] {
                        let to = of(reached[next]).step(reached[next], way);
                        if let Some(to) = to.filter(|to| !reached.contains(to)) {
                            reached.push(to);
                        }
                    }
                    next += 1;
                }
                for label in of(Place::Weight).labels {
                    assert!(reached.contains(&label.place), "{width}x{height} {:?}", label.place);
                }
            }
        }
        let wide = usual(130, 40);
        assert_eq!(wide.step(Place::Waist, Way::Down), Some(Place::Pressure));
        assert_eq!(wide.step(Place::Pressure, Way::Right), Some(Place::Weight));
        assert_eq!(wide.step(Place::Weight, Way::Right), Some(Place::BodyFat));
        assert_eq!(wide.step(Place::BodyFat, Way::Up), Some(Place::Ldl));
        assert_eq!((wide.step(Place::Sleep, Way::Up), wide.step(Place::BodyFat, Way::Right)), (None, None));
    }

    #[test]
    fn every_place_of_the_body_answers_where_it_is_measured() {
        for (width, height) in SIZES {
            let figure = usual(width, height).figure.unwrap();
            for (places, is_shape) in [(&Place::ON_THE_TAPE[..], true), (&Place::IN_FRONT[..], false)] {
                let spots = figure.spots(is_shape);
                for place in places {
                    let row = figure.row_at(place.height_on_body().unwrap());
                    assert!(spots.iter().any(|(area, held)| held == place && area.y == row), "{place:?}");
                }
                assert!(spots.iter().all(|(area, _)| area.x >= figure.floor.x.min(figure.area.x)));
            }
        }
    }
}
