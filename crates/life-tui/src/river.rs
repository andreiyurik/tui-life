use crate::canvas::Area;
use crate::flow::{self, Course, Edge, Span};
use crate::screen::{RowId, Screen};
use crate::theme::{Palette, Rgb};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::money::{CategoryNow, River, Transaction, TransactionType, UNSORTED};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const RECENT_SHOWN: usize = 60;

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

type Paths = Rc<Vec<Vec<Span>>>;

struct Laid {
    courses: Vec<Course>,
    columns: usize,
    exact: Edge,
    paths: Paths,
}

#[derive(Default)]
pub struct MoneyPage {
    pub month: Option<Date>,
    pub category: Option<String>,
    pub shows_worth: bool,
    pub shows_year: bool,
    pub river_at: Cell<Area>,
    laid: RefCell<Vec<Laid>>,
    colors: RefCell<Option<(Palette, Rc<Vec<Rgb>>)>>,
}

impl MoneyPage {
    fn colors(&self, palette: Palette) -> Rc<Vec<Rgb>> {
        let mut known = self.colors.borrow_mut();
        if known.as_ref().is_none_or(|(of, _)| *of != palette) {
            *known = Some((palette, Rc::new(palette.of_categories())));
        }
        known.as_ref().map(|(_, colors)| Rc::clone(colors)).unwrap_or_default()
    }

    pub fn paths(&self, courses: Vec<Course>, columns: usize, exact: Edge) -> Paths {
        const MOST_LAID: usize = 64;
        let mut laid = self.laid.borrow_mut();
        let known = laid
            .iter()
            .find(|one| (one.columns, one.exact) == (columns, exact) && one.courses == courses)
            .map(|one| Rc::clone(&one.paths));
        known.unwrap_or_else(|| {
            let paths = Rc::new(flow::paths(&courses, columns, exact));
            if laid.len() == MOST_LAID {
                laid.remove(0);
            }
            laid.push(Laid { courses, columns, exact, paths: Rc::clone(&paths) });
            paths
        })
    }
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
        let month = self.money_month();
        if self.money.shows_year {
            self.data.money.years.get(&month.year())
        } else {
            self.data.money.rivers.get(&month)
        }
    }

    pub fn is_now_on_money(&self) -> bool {
        self.money.month.is_none() && !self.money.shows_year
    }

    pub fn is_in_money_period(&self, day: Date) -> bool {
        let month = self.money_month();
        day.year() == month.year() && (self.money.shows_year || day.month() == month.month())
    }

    pub fn money_period_told(&self) -> String {
        self.money_month().strftime(if self.money.shows_year { "%Y" } else { "%B" }).to_string()
    }

    pub fn months_of_a_step(&self) -> i32 {
        if self.money.shows_year { 12 } else { 1 }
    }

    pub fn categories_by_size(&self) -> Vec<&CategoryNow> {
        let mut categories: Vec<&CategoryNow> =
            self.river().map(|river| river.categories.iter().collect()).unwrap_or_default();
        categories.sort_by(|left, right| (right.spent, &left.category).cmp(&(left.spent, &right.category)));
        categories
    }

    pub fn category_in_sight(&self) -> Option<&str> {
        let selected = match self.selected() {
            Some(RowId::Budget(category)) => Some(category),
            _ => None,
        };
        self.money.category.as_ref().or(selected).map(String::as_str)
    }

    pub fn category_beside(&self, by: isize) -> Option<String> {
        let categories = self.categories_by_size();
        let chosen = self.category_in_sight();
        let at = chosen.and_then(|chosen| categories.iter().position(|one| one.category == chosen));
        let next = match at {
            Some(at) => at.checked_add_signed(by)?,
            None if by > 0 => 0,
            None => return None,
        };
        categories.get(next).map(|one| one.category.clone())
    }

    pub fn colors_of_categories(&self, palette: Palette) -> impl Fn(&str) -> Rgb {
        let colors = self.money.colors(palette);
        let first_seen = &self.data.money.first_seen;
        move |category| {
            let at = first_seen.iter().position(|seen| seen == category);
            match at.filter(|_| category != UNSORTED) {
                Some(at) => colors[at % colors.len()],
                None => palette.muted,
            }
        }
    }

    pub fn first_money_month(&self) -> Date {
        let first = self.data.money.rivers.keys().next().copied();
        first.unwrap_or_else(|| self.this_month()).min(self.this_month())
    }

    pub fn entries_of_money(&self) -> Vec<&Transaction> {
        let all = &self.data.money.transactions;
        let month = self.money_month();
        let today = self.data.today.day;
        let is_of_month = |one: &&Transaction| self.is_in_money_period(one.day);
        match &self.money.category {
            Some(category) => {
                let is_spent = |one: &&Transaction| {
                    one.transaction_type == TransactionType::Expense
                        && one.category_name() == category
                        && one.day <= today
                };
                all.iter().filter(is_of_month).filter(is_spent).collect()
            }
            None if !self.is_now_on_money() => all.iter().filter(is_of_month).collect(),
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
        let categories = self.categories_by_size();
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
            self.money.shows_year = false;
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

    pub fn turn_money_year(&mut self) {
        self.forget_every_scroll();
        self.money.shows_worth = false;
        self.money.shows_year = !self.money.shows_year;
        self.choose_something();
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
        let mut entries = self.data.money.transactions.iter();
        let newest = entries.find(|one| {
            one.transaction_type == TransactionType::Income
                && self.is_in_money_period(one.day)
                && one.day <= self.data.today.day
                && one.source_key() == key
        });
        newest.map(|one| RowId::Transaction(one.reference.clone()))
    }

    pub fn hints_on_money(&self) -> Vec<(&'static str, &'static str)> {
        let step = if self.money.shows_year { "year" } else { "month" };
        let mut hints = vec![("?", "all keys"), ("a", "add")];
        if self.money.shows_worth {
            hints.extend([("w", "back"), ("[ ]", step), ("u", "undo"), ("c", "ask")]);
            return hints;
        }
        let has_row = self.selected().is_some();
        hints.extend(has_row.then(|| ("Space", self.space_does())));
        hints.extend(self.money.category.is_some().then_some(("Esc", "every entry")));
        hints.extend([("Tab", "next part"), ("w", "net worth"), ("[ ]", step)]);
        hints.extend((!self.is_now_on_money()).then_some(("t", "this month")));
        hints.push(("y", if self.money.shows_year { "month" } else { "year" }));
        if has_row {
            hints.extend([("i", "edit"), ("dd", "drop")]);
        }
        hints.extend([("u", "undo"), ("c", "ask")]);
        hints
    }
}
