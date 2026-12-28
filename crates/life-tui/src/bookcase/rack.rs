use super::{Sizes, Way};
use crate::canvas::Area;
use life_core::library::{Item, ItemState, ItemType};

const LEAST_WANTED: i32 = 30;
const MOST_WANTED: i32 = 80;
pub const AROUND_A_TITLE: i32 = 5;
pub const AROUND_A_RATED_TITLE: i32 = 13;
const BETWEEN_PILES: i32 = 2;
const LEAST_STANDING: i32 = 5;
const LEAST_SHOWN: usize = 2;

fn start_among(lying: usize, piles: usize, pile: usize) -> usize {
    if piles == 0 {
        return 0;
    }
    let pile = pile.min(piles);
    pile * (lying / piles) + pile.min(lying % piles)
}

fn squeezed(mut widths: Vec<i32>, room: i32) -> Vec<i32> {
    let mut by_need: Vec<usize> = (0..widths.len()).collect();
    by_need.sort_by_key(|pile| widths[*pile]);
    let mut left = room;
    for (done, pile) in by_need.iter().enumerate() {
        let share = left / (by_need.len() - done) as i32;
        widths[*pile] = widths[*pile].min(share).max(1);
        left -= widths[*pile];
    }
    widths
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RackType {
    Books,
    Films,
    Articles,
    Finished,
}

impl RackType {
    pub(super) const COUNT: usize = 4;

    pub fn takes(self) -> Option<ItemType> {
        match self {
            Self::Books => Some(ItemType::Book),
            Self::Films => Some(ItemType::Film),
            Self::Articles => Some(ItemType::Article),
            Self::Finished => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Place<'a> {
    pub item: &'a Item,
    pub area: Area,
    pub lies: bool,
}

#[derive(Clone, Debug)]
pub struct Rack<'a> {
    pub rack_type: RackType,
    pub items: Vec<&'a Item>,
    pub plank: i32,
    pub places: Vec<Place<'a>>,
    pub empty_place: Option<Area>,
    standing: usize,
    lying: usize,
    pub(super) piles: usize,
    pub(super) first: usize,
    pub(super) shown: usize,
}

impl<'a> Rack<'a> {
    pub(super) fn new(rack_type: RackType, mut items: Vec<&'a Item>) -> Self {
        if rack_type != RackType::Finished {
            items.sort_by_key(|item| (item.state, item.item_type != ItemType::Film));
        }
        Self {
            rack_type,
            items,
            plank: 0,
            places: Vec::new(),
            empty_place: None,
            standing: 0,
            lying: 0,
            piles: 0,
            first: 0,
            shown: 0,
        }
    }

    pub fn now(&self) -> usize {
        self.items.iter().filter(|item| item.state == ItemState::Now).count()
    }

    pub fn title(&self) -> &'static str {
        match self.rack_type {
            RackType::Books => "Books to read",
            RackType::Films if self.items.iter().any(|item| item.item_type == ItemType::Article) => {
                "Films and articles"
            }
            RackType::Films => "Films to watch",
            RackType::Articles => "Articles to read",
            RackType::Finished => "Finished",
        }
    }

    pub fn shown_piles(&self) -> usize {
        self.shown
    }

    pub fn before(&self) -> usize {
        self.start_of(self.first) - self.standing
    }

    pub fn after(&self) -> usize {
        self.items.len() - self.start_of(self.first + self.shown)
    }

    pub(super) fn position(&self, reference: &str) -> Option<usize> {
        self.items.iter().position(|item| item.reference == reference)
    }

    fn start_of(&self, pile: usize) -> usize {
        self.standing + start_among(self.lying, self.piles, pile)
    }

    fn rows_in(&self, pile: usize) -> usize {
        self.start_of(pile + 1) - self.start_of(pile)
    }

    pub(super) fn pile_and_row(&self, at: usize) -> Option<(usize, usize)> {
        let pile = (0..self.piles).rev().find(|pile| self.start_of(*pile) <= at)?;
        Some((pile, at - self.start_of(pile)))
    }

    pub(super) fn across_from(&self, (pile, row): (usize, usize), other: usize) -> usize {
        let above_plank = self.rows_in(pile) - 1 - row;
        let last = self.rows_in(other) - 1;
        self.start_of(other) + last - above_plank.min(last)
    }

    pub(super) fn beside(&self, at: usize, way: Way) -> Option<usize> {
        match (self.pile_and_row(at), way) {
            (None, Way::Left) => at.checked_sub(1),
            (None, _) if at + 1 < self.standing => Some(at + 1),
            (None, _) => (self.piles > 0).then(|| self.start_of(self.first)),
            (Some((0, _)), Way::Left) => self.standing.checked_sub(1),
            (Some(from @ (pile, _)), Way::Left) => Some(self.across_from(from, pile - 1)),
            (Some(from @ (pile, _)), _) => (pile + 1 < self.piles).then(|| self.across_from(from, pile + 1)),
        }
    }

    pub(super) fn within_pile(&self, at: usize, way: Way) -> Option<usize> {
        let (pile, row) = self.pile_and_row(at)?;
        match way {
            Way::Up => (row > 0).then(|| at - 1),
            _ => (row + 1 < self.rows_in(pile)).then_some(at + 1),
        }
    }

    fn wanted_widths(&self, piles: usize) -> Vec<i32> {
        let wanted = |item: &&Item| {
            let around = if item.rating.is_some() { AROUND_A_RATED_TITLE } else { AROUND_A_TITLE };
            item.title.chars().count() as i32 + around
        };
        let lying = &self.items[self.standing..];
        let start = |pile| start_among(self.lying, piles, pile);
        let longest = |pile| lying[start(pile)..start(pile + 1)].iter().map(wanted).max().unwrap_or_default();
        (0..piles).map(|pile| longest(pile).clamp(LEAST_WANTED, MOST_WANTED)).collect()
    }

    fn divide(&mut self, room: i32, sizes: &Sizes) {
        self.lying = self.items.len() - self.standing;
        let with_gaps = |widths: &[i32]| widths.iter().map(|width| width + BETWEEN_PILES).sum::<i32>();
        let is_finished = self.rack_type == RackType::Finished;
        let for_stars = if is_finished { AROUND_A_RATED_TITLE - AROUND_A_TITLE } else { 0 };
        let most = (room / (sizes.least_pile + for_stars)).max(1) as usize;
        let fewest = self.lying.div_ceil(sizes.tallest_pile());
        if fewest <= most {
            let usual = self.lying.div_ceil(sizes.pile).min(most);
            let fits = |piles: &usize| with_gaps(&self.wanted_widths(*piles)) <= room;
            self.piles = (fewest..=usual).rev().find(fits).unwrap_or(fewest);
            self.shown = self.piles;
        } else {
            self.piles = fewest;
            let usual_width = with_gaps(&self.wanted_widths(fewest)) / fewest as i32;
            self.shown = ((room / usual_width) as usize).clamp(most.min(LEAST_SHOWN), most);
        }
        self.first = self.first.min(self.piles - self.shown);
    }

    pub(super) fn lay_out(&mut self, room: (i32, i32), plank: i32, sizes: &Sizes) {
        let (start, end) = room;
        self.plank = plank;
        let width = |item: &Item| sizes.of_one(item.item_type).0 + 1;
        let empty = self.rack_type.takes().map(|taken| sizes.of_one(taken));
        let can_stand = sizes.book.1 >= LEAST_STANDING;
        let all: i32 = self.items.iter().map(|item| width(item)).sum();
        let all_stand = can_stand && all + empty.map_or(0, |(width, _)| width) <= end - start;
        self.standing = if all_stand {
            self.items.len()
        } else {
            let mut used = 0;
            let now = self.items.iter().take_while(|item| can_stand && item.state == ItemState::Now);
            now.take_while(|item| {
                used += width(item);
                used + 1 + sizes.least_pile - BETWEEN_PILES <= end - start
            })
            .count()
        };
        let mut x = start;
        for item in &self.items[..self.standing] {
            let (wide, high) = sizes.of_one(item.item_type);
            self.places.push(Place { item, area: Area::new(x, plank - high, wide, high), lies: false });
            x += wide + 1;
        }
        self.empty_place =
            empty.filter(|_| all_stand).map(|(wide, high)| Area::new(x, plank - high, wide, high));
        if self.standing > 0 {
            x += 1;
        }
        let room = end - x + BETWEEN_PILES;
        self.divide(room, sizes);
        let mut widths = self.wanted_widths(self.piles);
        widths.truncate(self.first + self.shown);
        let widths = squeezed(widths.split_off(self.first), room - self.shown as i32 * BETWEEN_PILES);
        for (pile, pile_width) in (self.first..).zip(widths) {
            let rows = self.rows_in(pile);
            let from = self.start_of(pile);
            for (row, item) in self.items[from..from + rows].iter().enumerate() {
                let area = Area::new(x, plank - (rows - row) as i32, pile_width, 1);
                self.places.push(Place { item, area, lies: true });
            }
            x += pile_width + BETWEEN_PILES;
        }
    }

    pub(super) fn nearest(&self, center: i32, way: Way) -> Option<&'a Item> {
        let is_at_edge = |place: &&Place<'_>| {
            let row = self.position(&place.item.reference).and_then(|at| self.pile_and_row(at));
            row.is_none_or(|(pile, row)| match way {
                Way::Up => row + 1 == self.rows_in(pile),
                _ => row == 0,
            })
        };
        let distance = |place: &&Place<'_>| {
            let area = place.area;
            let outside = (area.x - center).max(center - area.right() + 1).max(0);
            (outside, (area.x + area.width / 2 - center).abs())
        };
        self.places.iter().filter(is_at_edge).min_by_key(distance).map(|place| place.item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn piles_differ_by_one_at_most_and_hold_everything() {
        for lying in 1..60 {
            for piles in 1..=lying {
                let heights: Vec<usize> = (0..piles)
                    .map(|pile| start_among(lying, piles, pile + 1) - start_among(lying, piles, pile))
                    .collect();
                assert_eq!(heights.iter().sum::<usize>(), lying);
                assert!(heights[0] - heights[piles - 1] <= 1, "{heights:?}");
            }
        }
    }

    #[test]
    fn only_the_widest_piles_give_way_when_there_is_too_little_room() {
        assert_eq!(squeezed(vec![30, 60, 40], 130), [30, 60, 40]);
        assert_eq!(squeezed(vec![30, 60, 40], 110), [30, 40, 40]);
        assert_eq!(squeezed(vec![30, 60, 40], 60), [20, 20, 20]);
    }
}
