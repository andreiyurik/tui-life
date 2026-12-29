use crate::canvas::Area;
use crate::screen::RowId;
use crate::tasks::{Column, Spot, TaskRow, TasksPage};
use life_core::Snapshot;
use life_core::arrange::{GroupKey, Sorting, Span};
use life_core::filter::Filter;
use life_core::views::TasksView;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::ops::Range;

const FIELDS_ACROSS: usize = 2;
const FIELDS: usize = 4;

#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub key: GroupKey,
    pub title: String,
    pub count: usize,
    pub at: usize,
    pub tasks: Range<usize>,
}

pub struct Shelves<Key = GroupKey> {
    pub first_lane: Cell<usize>,
    pub shown: RefCell<Vec<(Key, Area)>>,
    is_free: Cell<bool>,
    starts: RefCell<BTreeMap<Key, usize>>,
}

impl<Key> Default for Shelves<Key> {
    fn default() -> Self {
        Self {
            first_lane: Cell::default(),
            shown: RefCell::new(Vec::new()),
            is_free: Cell::default(),
            starts: RefCell::new(BTreeMap::new()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShelvesPlace<Key: Ord = GroupKey> {
    first_lane: usize,
    is_free: bool,
    starts: BTreeMap<Key, usize>,
}

impl<Key: Clone + Ord> Shelves<Key> {
    pub fn place(&self) -> ShelvesPlace<Key> {
        ShelvesPlace {
            first_lane: self.first_lane.get(),
            is_free: self.is_free.get(),
            starts: self.starts.borrow().clone(),
        }
    }

    pub fn stand_at(&self, place: &ShelvesPlace<Key>) {
        self.first_lane.set(place.first_lane);
        self.is_free.set(place.is_free);
        self.starts.borrow_mut().clone_from(&place.starts);
    }

    pub fn follow(&self) {
        self.is_free.set(false);
    }

    pub fn follows(&self) -> bool {
        !self.is_free.get()
    }

    pub fn turn(&self, by: isize, lanes: usize) {
        self.is_free.set(true);
        self.first_lane.set(self.first_lane.get().saturating_add_signed(by).min(lanes.saturating_sub(1)));
    }

    pub fn first_of(&self, key: &Key) -> usize {
        self.starts.borrow().get(key).copied().unwrap_or(0)
    }

    fn lane_at(&self, x: i32, y: i32) -> Option<Key> {
        let shown = self.shown.borrow();
        shown.iter().find(|(_, area)| area.contains(x, y)).map(|(key, _)| key.clone())
    }

    pub fn wheel(&self, (x, y): (i32, i32), by: isize) {
        if let Some(key) = self.lane_at(x, y) {
            self.is_free.set(true);
            let first = self.first_of(&key).saturating_add_signed(by);
            self.starts.borrow_mut().insert(key, first);
        }
    }

    pub fn edge_at(&self, x: i32, y: i32) -> Option<isize> {
        let shown = self.shown.borrow();
        let (_, area) = shown.iter().find(|(_, area)| area.contains(x, y))?;
        match () {
            () if y <= area.y + 1 => Some(-1),
            () if y >= area.bottom() - 1 => Some(1),
            () => None,
        }
    }

    pub fn settled(
        &self,
        key: &Key,
        count: usize,
        chosen: Option<usize>,
        room: i32,
        height_of: impl Fn(usize) -> i32,
    ) -> usize {
        let first_that_shows = |last: usize| {
            let mut left = room;
            let mut first = last;
            loop {
                left -= height_of(first);
                if left < 0 {
                    return (first + 1).min(last);
                }
                if first == 0 {
                    return 0;
                }
                first -= 1;
            }
        };
        let Some(last) = count.checked_sub(1) else { return 0 };
        let mut first = self.first_of(key).min(first_that_shows(last));
        if let Some(chosen) = chosen.filter(|_| self.follows()) {
            first = first.min(chosen).max(first_that_shows(chosen));
        }
        self.starts.borrow_mut().insert(key.clone(), first);
        first
    }
}

pub fn takes_new(key: &GroupKey) -> bool {
    !matches!(
        key,
        GroupKey::Finished
            | GroupKey::Quarter(None)
            | GroupKey::Span(Span::Earlier | Span::NextDays | Span::Later)
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
    First,
    Last,
}

struct Landing {
    key: GroupKey,
    spots: Vec<Spot>,
    home: Option<usize>,
}

impl TasksPage {
    pub fn has_lanes(&self) -> bool {
        matches!(self.view(), TasksView::Board | TasksView::Matrix)
    }

    pub fn lanes(&self) -> Vec<Lane> {
        let mut lanes: Vec<Lane> = Vec::new();
        for (at, row) in self.rows.iter().enumerate() {
            match row {
                TaskRow::Group { key, title, count, .. } => {
                    let (key, title) = (key.clone(), title.clone());
                    lanes.push(Lane { key, title, count: *count, at, tasks: at + 1..at + 1 });
                }
                TaskRow::Task { .. } => match lanes.last_mut() {
                    Some(lane) => lane.tasks.end = at + 1,
                    None => {
                        let (key, title) = (GroupKey::Everything, String::new());
                        lanes.push(Lane { key, title, count: 0, at, tasks: at..at + 1 });
                    }
                },
                TaskRow::Gap | TaskRow::Days => {}
            }
        }
        lanes
    }

    pub fn chosen_lane(&self, lanes: &[Lane]) -> Option<(usize, Option<usize>)> {
        let place = self.place_of_task()?;
        let lane =
            lanes.iter().position(|lane| (lane.at..lane.tasks.end.max(lane.at + 1)).contains(&place))?;
        Some((lane, place.checked_sub(lanes[lane].tasks.start)))
    }

    fn lane_beside(&self, lanes: usize, at: usize, way: Way) -> Option<usize> {
        let is_there = |lane: &usize| *lane < lanes;
        if self.view() != TasksView::Matrix {
            return match way {
                Way::Left => at.checked_sub(1),
                Way::Right => Some(at + 1).filter(is_there),
                _ => None,
            };
        }
        let is_a_field = at < FIELDS;
        match way {
            Way::Left => (is_a_field && !at.is_multiple_of(FIELDS_ACROSS)).then(|| at - 1),
            Way::Right => (is_a_field && at % FIELDS_ACROSS + 1 < FIELDS_ACROSS).then(|| at + 1),
            Way::Up => at.checked_sub(FIELDS_ACROSS),
            Way::Down if at < FIELDS_ACROSS => Some(at + FIELDS_ACROSS).filter(is_there),
            Way::Down if is_a_field => Some(FIELDS).filter(is_there),
            _ => None,
        }
    }

    fn stand_in(&mut self, lane: &Lane, card: Option<usize>) {
        let task =
            card.and_then(|card| self.rows[lane.tasks.clone()].get(card.min(lane.tasks.len().max(1) - 1)));
        let id = task.and_then(TaskRow::id).unwrap_or(RowId::Group(lane.key.clone()));
        self.choose_task(id);
        self.enter(Column::Tasks);
    }

    pub fn step_among_lanes(&mut self, way: Way) -> bool {
        let lanes = self.lanes();
        let Some((at, card)) = self.chosen_lane(&lanes) else {
            if let Some(lane) = lanes.first() {
                self.stand_in(lane, Some(0));
            }
            return !lanes.is_empty();
        };
        let lane = &lanes[at];
        let last = lane.tasks.len().checked_sub(1);
        let inside = match (way, card) {
            (Way::Up, Some(card)) => Some(card.checked_sub(1)),
            (Way::Down, None) => last.map(|_| Some(0)),
            (Way::Down, Some(card)) => (Some(card) < last).then_some(Some(card + 1)),
            (Way::First, _) => Some(last.map(|_| 0)),
            (Way::Last, _) => Some(last),
            _ => None,
        };
        if let Some(card) = inside {
            self.stand_in(lane, card);
            return true;
        }
        let Some(next) = self.lane_beside(lanes.len(), at, way).map(|next| &lanes[next]) else {
            return false;
        };
        let card = match way {
            Way::Up => next.tasks.len().checked_sub(1),
            Way::Down => None,
            _ => card.map(|card| {
                let row = card.saturating_sub(self.shelves.first_of(&lane.key));
                self.shelves.first_of(&next.key) + row
            }),
        };
        self.stand_in(next, card);
        true
    }

    pub fn is_by_hand(&self, data: &Snapshot) -> bool {
        self.which != Filter::Done && self.arrangement(&data.tasks).sort == Sorting::Hand
    }

    fn landings(&self, data: &Snapshot, carried: &[String]) -> Vec<Landing> {
        let is_by_hand = self.is_by_hand(data);
        let Some(first) = carried.first().and_then(|task| self.entry(data, task)) else { return Vec::new() };
        let is_carried = |task: &str| carried.iter().any(|one| one == task);
        let on = |key: &GroupKey| Spot::On(RowId::Group(key.clone()));
        let landing = |lane: Lane, is_folded: bool| {
            let all: Vec<&str> = self.rows[lane.tasks.clone()]
                .iter()
                .filter(|row| !matches!(row, TaskRow::Task { is_subtask: true, .. }))
                .filter_map(TaskRow::task)
                .collect();
            let own = all.iter().position(|task| is_carried(task));
            let home = own.map(|own| all[..own].iter().filter(|task| !is_carried(task)).count());
            let rest: Vec<RowId> = all
                .into_iter()
                .filter(|task| !is_carried(task))
                .map(|task| RowId::Entry(task.to_owned()))
                .collect();
            let takes = match lane.key {
                GroupKey::Finished => self.has_lanes(),
                _ => lane.key.joining(first, &data.tasks, data.today.day).is_some(),
            };
            let spots = match () {
                () if home.is_none() && !takes => Vec::new(),
                () if home.is_some() && (!is_by_hand || lane.key == GroupKey::Finished) => Vec::new(),
                () if lane.key == GroupKey::Finished || !is_by_hand || is_folded => vec![on(&lane.key)],
                () if rest.is_empty() && home.is_none() => vec![on(&lane.key)],
                () => {
                    let top = rest.first().cloned().map(Spot::Before);
                    top.into_iter().chain(rest.into_iter().map(Spot::After)).collect()
                }
            };
            Landing { key: lane.key, spots, home }
        };
        let lanes = self.lanes();
        let folded = |lane: &Lane| lane.tasks.is_empty() && lane.count > 0;
        lanes
            .into_iter()
            .map(|lane| (folded(&lane), lane))
            .map(|(is_folded, lane)| landing(lane, is_folded))
            .collect()
    }

    pub fn carried_to(
        &self,
        data: &Snapshot,
        carried: &[String],
        now: Option<&Spot>,
        way: Way,
    ) -> Option<Option<Spot>> {
        let landings = self.landings(data, carried);
        let holds = |landing: &Landing| landing.spots.iter().position(|spot| Some(spot) == now);
        let found = landings.iter().enumerate().find_map(|(lane, landing)| Some((lane, holds(landing)?)));
        let home = || landings.iter().enumerate().find_map(|(lane, landing)| Some((lane, landing.home?)));
        let own = || {
            let at = self.rows.iter().position(|row| row.task() == carried.first().map(String::as_str))?;
            Some((self.lanes().iter().rposition(|lane| lane.tasks.start <= at)?, 0))
        };
        let (lane, at) = found.or_else(home).or_else(own)?;
        let spots = &landings[lane].spots;
        let named = |lane: usize, at: usize| {
            let landing = &landings[lane];
            if landing.home == Some(at) { Some(None) } else { landing.spots.get(at).cloned().map(Some) }
        };
        let last = spots.len().saturating_sub(1);
        let inside = match way {
            Way::Up => at.checked_sub(1),
            Way::Down => (at < last).then_some(at + 1),
            Way::First => Some(0),
            Way::Last => Some(last),
            Way::Left | Way::Right => None,
        };
        if let Some(at) = inside {
            return named(lane, at);
        }
        let mut next = lane;
        loop {
            let beside = match (self.view(), way) {
                (TasksView::List, Way::Up | Way::Left) => next.checked_sub(1),
                (TasksView::List, _) => Some(next + 1).filter(|next| *next < landings.len()),
                _ => self.lane_beside(landings.len(), next, way),
            };
            next = beside?;
            let landing = &landings[next];
            if landing.home.is_some() && landing.spots.is_empty() {
                return Some(None);
            }
            if let Some(last) = landing.spots.len().checked_sub(1) {
                let at = match way {
                    Way::Up => last,
                    Way::Down => 0,
                    _ => at.min(last),
                };
                return named(next, at);
            }
        }
    }

    pub fn spot_over(&self, data: &Snapshot, carried: &[String], over: &Spot) -> Option<Spot> {
        let (Spot::On(id) | Spot::Before(id) | Spot::After(id)) = over;
        let key = self.key_above(id)?;
        let landing = self.landings(data, carried).into_iter().find(|landing| landing.key == *key)?;
        let last = landing.spots.len().checked_sub(1)?;
        let place = || {
            let is_it = |spot: &Spot| matches!(spot, Spot::Before(one) | Spot::After(one) if one == id);
            landing.spots.iter().rposition(is_it)
        };
        let at = match over {
            _ if matches!(landing.spots[..], [Spot::On(_)]) => 0,
            Spot::On(RowId::Entry(_)) => {
                let below = place()?;
                let is_moving_down = landing.home.is_some_and(|home| below > home);
                if is_moving_down { below } else { below.checked_sub(1)? }
            }
            Spot::On(_) => last,
            Spot::Before(first) if landing.spots.first() == Some(&Spot::Before(first.clone())) => 0,
            Spot::Before(_) => place()?.checked_sub(1)?,
            Spot::After(_) => place()?,
        };
        landing.spots.into_iter().nth(at).filter(|_| landing.home != Some(at))
    }

    pub fn key_above(&self, id: &RowId) -> Option<&GroupKey> {
        self.group_above(self.rows.iter().position(|row| row.is(id))?)
    }
}
