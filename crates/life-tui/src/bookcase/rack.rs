use super::{Sizes, Way};
use crate::canvas::Area;
use life_core::library::{Item, ItemState, ItemType};

const WIDEST_PILE: i32 = 36;
const WIDEST_PILE_OF_LONG_TITLES: i32 = 60;
const AROUND_A_TITLE: i32 = 5;
const ROOM_FOR_STARS: i32 = 6;
const BETWEEN_PILES: i32 = 2;
const LEAST_STANDING: i32 = 5;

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
    in_pile: usize,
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
            in_pile: 1,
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
        self.first * self.in_pile
    }

    pub fn after(&self) -> usize {
        let lying = self.items.len() - self.standing;
        lying.saturating_sub((self.first + self.shown) * self.in_pile)
    }

    pub(super) fn position(&self, reference: &str) -> Option<usize> {
        self.items.iter().position(|item| item.reference == reference)
    }

    fn rows_in(&self, pile: usize) -> usize {
        (self.items.len() - self.standing - pile * self.in_pile).min(self.in_pile)
    }

    pub(super) fn pile_and_row(&self, at: usize) -> Option<(usize, usize)> {
        at.checked_sub(self.standing).map(|lying| (lying / self.in_pile, lying % self.in_pile))
    }

    pub(super) fn across_from(&self, (pile, row): (usize, usize), other: usize) -> usize {
        let above_plank = self.rows_in(pile) - 1 - row;
        let last = self.rows_in(other) - 1;
        self.standing + other * self.in_pile + last - above_plank.min(last)
    }

    pub(super) fn beside(&self, at: usize, way: Way) -> Option<usize> {
        match (self.pile_and_row(at), way) {
            (None, Way::Left) => at.checked_sub(1),
            (None, _) if at + 1 < self.standing => Some(at + 1),
            (None, _) => (self.piles > 0).then(|| self.standing + self.first * self.in_pile),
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

    fn widest_pile(&self) -> i32 {
        let wanted = |item: &&Item| {
            let stars = if item.rating.is_some() { ROOM_FOR_STARS } else { 0 };
            item.title.chars().count() as i32 + AROUND_A_TITLE + stars
        };
        let longest = self.items[self.standing..].iter().map(wanted).max().unwrap_or_default();
        longest.clamp(WIDEST_PILE, WIDEST_PILE_OF_LONG_TITLES)
    }

    pub(super) fn lay_out(&mut self, room: (i32, i32), plank: i32, sizes: &Sizes) {
        let (start, end) = room;
        self.plank = plank;
        self.in_pile = sizes.pile;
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
        self.piles = (self.items.len() - self.standing).div_ceil(self.in_pile);
        if self.piles == 0 {
            return;
        }
        if self.standing > 0 {
            x += 1;
        }
        let room = end - x + BETWEEN_PILES;
        self.shown = ((room / sizes.least_pile).max(1) as usize).min(self.piles);
        self.first = self.first.min(self.piles - self.shown);
        let pile_width = (room / self.shown as i32 - BETWEEN_PILES).clamp(1, self.widest_pile());
        for pile in self.first..self.first + self.shown {
            let rows = self.rows_in(pile);
            let from = self.standing + pile * self.in_pile;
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
