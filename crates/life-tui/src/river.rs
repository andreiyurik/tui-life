use crate::canvas::{Area, Canvas};
use crate::screen::{Hit, RowId, Screen};
use crate::theme::Rgb;
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::money::{River, Transaction, TransactionType};

pub const EIGHTHS: i32 = 8;
const RECENT_SHOWN: usize = 60;
const COST_OF_A_LOST_STREAM: i32 = 4;
const THINNEST_GAP: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Accounts,
    Payments,
    Latest,
}

impl Part {
    pub const ALL: [Self; 3] = [Self::Accounts, Self::Payments, Self::Latest];

    pub fn title(self) -> &'static str {
        match self {
            Self::Accounts => "Accounts",
            Self::Payments => "Coming payments",
            Self::Latest => "Latest",
        }
    }

    pub fn holds(self, id: &RowId) -> bool {
        match self {
            Self::Accounts => matches!(id, RowId::Account(_)),
            Self::Payments => matches!(id, RowId::Bill(_)),
            Self::Latest => matches!(id, RowId::Transaction(_)),
        }
    }

    pub fn how_to_add(self) -> &'static str {
        match self {
            Self::Accounts => "Press a: balance bank 1200 usd",
            Self::Payments => "Press a: bill Rent 800 usd @01-05",
            Self::Latest => "Press a: coffee 4 usd #food",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnMoney {
    Month(Date),
    NetWorth,
    EveryEntry,
    Part(Part),
    Type(&'static str),
    Rate(String),
}

#[derive(Default)]
pub struct MoneyPage {
    pub month: Option<Date>,
    pub category: Option<String>,
    pub shows_worth: bool,
}

impl Screen {
    pub fn is_on_money(&self) -> bool {
        self.page == crate::page::Page::Money && !self.is_focused
    }

    pub fn this_month(&self) -> Date {
        self.data.today.day.first_of_month()
    }

    pub fn money_month(&self) -> Date {
        self.money.month.unwrap_or_else(|| self.this_month())
    }

    pub fn river(&self) -> Option<&River> {
        self.data.money.rivers.get(&self.money_month())
    }

    pub fn first_money_month(&self) -> Date {
        let first = self.data.money.rivers.keys().next().copied();
        first.unwrap_or_else(|| self.this_month()).min(self.this_month())
    }

    pub fn entries_of_money(&self) -> Vec<&Transaction> {
        let all = &self.data.money.transactions;
        let month = self.money_month();
        let today = self.data.today.day;
        let is_of_month = |one: &&Transaction| one.day.first_of_month() == month;
        match &self.money.category {
            Some(category) => {
                let is_spent = |one: &&Transaction| {
                    one.transaction_type == TransactionType::Expense
                        && one.category_name() == category
                        && one.day <= today
                };
                all.iter().filter(is_of_month).filter(is_spent).collect()
            }
            None if self.money.month.is_some() => all.iter().filter(is_of_month).collect(),
            None => {
                let recent = all.iter().enumerate();
                recent
                    .take_while(|(index, one)| *index < RECENT_SHOWN || one.day >= month)
                    .map(|(_, one)| one)
                    .collect()
            }
        }
    }

    pub fn money_panes(&self) -> Vec<Vec<RowId>> {
        let money = &self.data.money;
        let categories = self.river().map(|river| &river.categories[..]).unwrap_or_default();
        vec![
            money.accounts.iter().map(|account| RowId::Account(account.name.clone())).collect(),
            categories.iter().map(|category| RowId::Budget(category.category.clone())).collect(),
            self.entries_of_money().iter().map(|one| RowId::Transaction(one.reference.clone())).collect(),
            money.bills.iter().map(|bill| RowId::Bill(bill.reference.clone())).collect(),
        ]
    }

    pub fn shows_money(&self, id: &RowId) -> bool {
        let money = &self.data.money;
        match id {
            RowId::Transaction(reference) => money.transactions.iter().any(|one| one.reference == *reference),
            RowId::Budget(name) => {
                let mut categories = money.rivers.values().flat_map(|river| &river.categories);
                categories.any(|one| one.category == *name)
            }
            _ => self.rows().contains(id),
        }
    }

    pub fn learn_shown_money(&mut self, id: &RowId) {
        self.money.shows_worth = false;
        if !self.rows().contains(id) {
            self.money.category = None;
        }
        if !self.rows().contains(id) {
            self.money.month = None;
        }
        if let RowId::Transaction(reference) = id
            && !self.rows().contains(id)
        {
            let day = self.transaction(reference).map(|one| one.day.first_of_month());
            self.money.month = day.filter(|month| *month < self.this_month());
        }
        match id {
            RowId::Budget(category) => self.money.category = Some(category.clone()),
            RowId::Account(_) | RowId::Bill(_) => self.money.category = None,
            _ => {}
        }
    }

    pub fn show_money_of(&mut self, month: Date) {
        if month != self.money_month() {
            self.forget_every_scroll();
        }
        self.money.month = Some(month).filter(|month| *month != self.this_month());
        self.choose_something();
    }

    pub fn months_beside(&self, count: i32) -> Vec<Date> {
        let last = self.money_month().saturating_add(2.months()).min(self.this_month());
        let months = (0..count).rev().map(|back| last.saturating_sub(back.months()));
        let mut months: Vec<Date> = months.filter(|month| *month >= self.first_money_month()).collect();
        if last < self.this_month() {
            months.push(self.this_month());
        }
        months
    }

    pub fn entry_of_source(&self, key: &str) -> Option<RowId> {
        let month = self.money_month();
        let mut entries = self.data.money.transactions.iter();
        let newest = entries.find(|one| {
            one.transaction_type == TransactionType::Income
                && one.day.first_of_month() == month
                && one.day <= self.data.today.day
                && one.source_key() == key
        });
        newest.map(|one| RowId::Transaction(one.reference.clone()))
    }

    pub fn hints_on_money(&self) -> Vec<(&'static str, &'static str)> {
        let mut hints = vec![("?", "all keys"), ("a", "add")];
        if self.money.shows_worth {
            hints.extend([("w", "back"), ("[ ]", "month"), ("u", "undo"), ("c", "ask")]);
            return hints;
        }
        let has_row = self.selected().is_some();
        hints.extend(has_row.then(|| ("Space", self.space_does())));
        hints.extend(self.money.category.is_some().then_some(("Esc", "every entry")));
        hints.extend([("Tab", "next part"), ("w", "net worth"), ("[ ]", "month")]);
        hints.extend(self.money.month.is_some().then_some(("t", "this month")));
        if has_row {
            hints.extend([("i", "edit"), ("dd", "drop")]);
        }
        hints.extend([("u", "undo"), ("c", "ask")]);
        hints
    }
}

#[derive(Clone, Debug)]
pub struct Stream {
    pub columns: (i32, i32),
    pub start: (f32, f32),
    pub end: (f32, f32),
    pub colors: (Rgb, Rgb),
    pub turns_by: f32,
    pub hit: Option<Hit>,
}

impl Stream {
    fn at(&self, column: i32) -> Option<(i32, i32, Rgb)> {
        let (from, to) = self.columns;
        if column < from || column >= to {
            return None;
        }
        let along = (column - from) as f32 / (to - from).max(1) as f32;
        let bend = along + 0.5 / (to - from).max(1) as f32;
        let bend = bend * bend * (3.0 - 2.0 * bend);
        let top = self.start.0 + (self.end.0 - self.start.0) * bend;
        let bottom = self.start.1 + (self.end.1 - self.start.1) * bend;
        let top = top.round() as i32;
        let color = self.colors.0.mix(self.colors.1, (along * self.turns_by).min(1.0));
        Some((top, (bottom.round() as i32).max(top + 1), color))
    }
}

pub fn settle(sizes: &[f32], centres: &[f32], (top, bottom): (f32, f32), gap: f32) -> Vec<f32> {
    let mut free_from = top;
    let mut places: Vec<f32> = Vec::with_capacity(sizes.len());
    for (size, centre) in sizes.iter().zip(centres) {
        let place = (centre - size / 2.0).max(free_from);
        free_from = place + size + gap;
        places.push(place);
    }
    let mut free_to = bottom;
    for (place, size) in places.iter_mut().zip(sizes).rev() {
        *place = place.min(free_to - size);
        free_to = *place - gap;
    }
    places
}

fn cost(color: Rgb, base: Rgb) -> i32 {
    if color == base { 1 } else { COST_OF_A_LOST_STREAM }
}

fn most_common(part: &[Rgb], base: Rgb) -> Rgb {
    let weight = |color: Rgb| part.iter().filter(|other| **other == color).count() as i32 * cost(color, base);
    part.iter().copied().max_by_key(|color| weight(*color)).unwrap_or(base)
}

fn split(part: &[Rgb], base: Rgb) -> (usize, Rgb, Rgb) {
    let lost = |kept: Rgb, part: &[Rgb]| -> i32 {
        let costs = part.iter().filter(|color| **color != kept);
        costs.map(|color| cost(*color, base)).sum()
    };
    let splits = (0..=part.len()).map(|lower| {
        let (above, below) = part.split_at(part.len() - lower);
        let (upper, under) = (most_common(above, base), most_common(below, base));
        (lost(upper, above) + lost(under, below), (lower, under, upper))
    });
    splits.min_by_key(|(cost, _)| *cost).map_or((0, base, base), |(_, split)| split)
}

fn close_thin_gaps(column: &mut [Rgb], base: Rgb) {
    let mut last_stream: Option<usize> = None;
    for index in 0..column.len() {
        if column[index] == base {
            continue;
        }
        if let Some(last) = last_stream.filter(|last| index - last - 1 < THINNEST_GAP) {
            let color = column[last];
            column[last + 1..index].fill(color);
        }
        last_stream = Some(index);
    }
}

pub fn paint(canvas: &mut Canvas<'_, '_>, screen: &Screen, area: Area, streams: &[Stream]) {
    const BLOCKS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];
    let base = canvas.palette.base;
    let height = area.height * EIGHTHS;
    for x in area.x..area.right() {
        let mut column = vec![base; height.max(0) as usize];
        let mut hits: Vec<Option<&Hit>> = vec![None; height.max(0) as usize];
        for stream in streams {
            let Some((top, bottom, color)) = stream.at(x) else { continue };
            let (top, bottom) = (top.clamp(0, height) as usize, bottom.clamp(0, height) as usize);
            column[top..bottom].fill(color);
            hits[top..bottom].fill(stream.hit.as_ref());
        }
        close_thin_gaps(&mut column, base);
        for (row, part) in column.chunks(EIGHTHS as usize).enumerate() {
            if part.iter().all(|color| *color == base) {
                continue;
            }
            let y = area.y + row as i32;
            let (lower, ink, paper) = split(part, base);
            canvas.cell(x, y, BLOCKS[lower], ink, paper);
            let inside = &hits[row * EIGHTHS as usize..(row + 1) * EIGHTHS as usize];
            let count = |hit: &Hit| inside.iter().filter(|other| **other == Some(hit)).count();
            if let Some(hit) = inside.iter().flatten().max_by_key(|hit| count(hit)) {
                screen.mark(Area::new(x, y, 1, 1), (*hit).clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BASE: Rgb = Rgb(0, 0, 0);
    const ONE: Rgb = Rgb(200, 0, 0);
    const TWO: Rgb = Rgb(0, 200, 0);

    #[test]
    fn a_thin_stream_is_never_lost_between_empty_eighths() {
        let mut part = [BASE; 8];
        assert_eq!(split(&part, BASE), (0, BASE, BASE));
        part[7] = ONE;
        assert_eq!(split(&part, BASE), (1, ONE, BASE));
        part[7] = BASE;
        part[3] = ONE;
        let (lower, ink, paper) = split(&part, BASE);
        assert!((1..8).contains(&lower) && (ink == ONE || paper == ONE));
        assert_eq!(split(&[ONE, ONE, ONE, TWO, TWO, TWO, TWO, TWO], BASE), (5, TWO, ONE));
        assert_eq!(split(&[ONE; 8], BASE), (0, BASE, ONE));
    }

    #[test]
    fn a_gap_too_thin_to_be_drawn_is_closed_and_a_wide_one_stays() {
        let mut column = [vec![ONE; 3], vec![BASE; 4], vec![TWO; 2], vec![BASE; 5], vec![ONE; 1]].concat();
        close_thin_gaps(&mut column, BASE);
        assert_eq!(column, [vec![ONE; 7], vec![TWO; 2], vec![BASE; 5], vec![ONE; 1]].concat());
    }

    #[test]
    fn stream_ends_stand_near_their_labels_and_never_over_each_other() {
        assert_eq!(settle(&[8.0, 8.0], &[12.0, 36.0], (0.0, 100.0), 2.0), [8.0, 32.0]);
        let places = settle(&[70.0, 6.0, 4.0], &[12.0, 36.0, 60.0], (0.0, 100.0), 3.0);
        assert_eq!(places, [0.0, 73.0, 82.0]);
        let places = settle(&[4.0, 50.0], &[80.0, 95.0], (0.0, 100.0), 3.0);
        assert_eq!(places, [43.0, 50.0]);
    }

    #[test]
    fn a_stream_is_at_least_an_eighth_thick_and_never_turned_over() {
        let stream = Stream {
            columns: (0, 20),
            start: (10.0, 10.1),
            end: (3.0, 3.0),
            colors: (ONE, TWO),
            turns_by: 1.5,
            hit: None,
        };
        assert!((0..20).all(|x| stream.at(x).is_some_and(|(top, bottom, _)| bottom == top + 1)));
        assert!(stream.at(20).is_none());
    }
}
