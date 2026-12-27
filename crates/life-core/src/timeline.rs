use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use serde::{Deserialize, Serialize};

use crate::series::days_between;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scale {
    Days,
    #[default]
    Weeks,
    Months,
}

impl Scale {
    pub const ALL: [Self; 3] = [Self::Days, Self::Weeks, Self::Months];

    pub fn name(self) -> &'static str {
        match self {
            Self::Days => "days",
            Self::Weeks => "weeks",
            Self::Months => "months",
        }
    }

    pub fn cells_a_day(self) -> i32 {
        match self {
            Self::Days => 8,
            Self::Weeks => 3,
            Self::Months => 1,
        }
    }

    pub fn days_a_period(self) -> i64 {
        match self {
            Self::Days => 7,
            Self::Weeks => 28,
            Self::Months => 91,
        }
    }

    pub fn days_before_today(self) -> i64 {
        match self {
            Self::Days => 1,
            Self::Weeks => 3,
            Self::Months => 14,
        }
    }

    pub fn stepped(self, by: isize) -> Option<Self> {
        Self::ALL.get((self as usize).checked_add_signed(by)?).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bar {
    Before,
    After,
    Shown { from: i32, to: i32, starts_before: bool, ends_after: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TitlePlace {
    Inside,
    Right(i32),
    Left(i32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub first: Date,
    pub width: i32,
    pub scale: Scale,
}

impl Window {
    pub fn days(self) -> i64 {
        i64::from((self.width / self.scale.cells_a_day()).max(1))
    }

    pub fn last(self) -> Date {
        self.first.saturating_add((self.days() - 1).days())
    }

    pub fn every_day(self) -> impl Iterator<Item = (i32, Date)> {
        let cells = (0..).step_by(self.scale.cells_a_day() as usize);
        cells.zip(self.first.series(1.day()).take(self.days() as usize))
    }

    pub fn holds(self, day: Date) -> bool {
        (self.first..=self.last()).contains(&day)
    }

    pub fn cell_of(self, day: Date) -> i32 {
        days_between(self.first, day) as i32 * self.scale.cells_a_day()
    }

    pub fn day_at(self, cell: i32) -> Date {
        let day = cell.div_euclid(self.scale.cells_a_day());
        self.first.saturating_add(i64::from(day).clamp(0, self.days() - 1).days())
    }

    pub fn bar(self, first: Date, last: Date) -> Bar {
        let last = last.max(first);
        match () {
            () if last < self.first => Bar::Before,
            () if first > self.last() => Bar::After,
            () => Bar::Shown {
                from: self.cell_of(first.max(self.first)),
                to: self.cell_of(last.min(self.last())) + self.scale.cells_a_day(),
                starts_before: first < self.first,
                ends_after: last > self.last(),
            },
        }
    }

    pub fn title_place(self, (from, to): (i32, i32), title: i32) -> TitlePlace {
        let (right, left) = (self.width - to - 1, from - 1);
        match () {
            () if title + 2 <= to - from => TitlePlace::Inside,
            () if title <= right || right >= left => TitlePlace::Right(right.max(0)),
            () => TitlePlace::Left(left),
        }
    }

    pub fn showing(self, first: Date, last: Date) -> Self {
        let is_seen = matches!(self.bar(first, last), Bar::Shown { .. });
        let margin = (self.days() / 4).min(self.scale.days_before_today());
        if is_seen { self } else { Self { first: first.saturating_sub(margin.days()), ..self } }
    }

    pub fn months(self) -> Vec<(i32, Date)> {
        self.every_day().filter(|(cell, day)| *cell == 0 || day.day() == 1).collect()
    }
}

pub fn is_weekend(day: Date) -> bool {
    matches!(day.weekday(), Weekday::Saturday | Weekday::Sunday)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const SUNDAY: Date = date(2026, 12, 27);

    fn window(width: i32, scale: Scale) -> Window {
        Window { first: SUNDAY, width, scale }
    }

    #[test]
    fn a_bar_covers_every_day_from_the_first_to_the_last() {
        let weeks = window(30, Scale::Weeks);
        assert_eq!((weeks.days(), weeks.last()), (10, date(2027, 1, 5)));
        let whole = |from, to| Bar::Shown { from, to, starts_before: false, ends_after: false };
        assert_eq!(weeks.bar(SUNDAY, SUNDAY), whole(0, 3));
        assert_eq!(weeks.bar(date(2026, 12, 28), date(2026, 12, 30)), whole(3, 12));
        assert_eq!(weeks.bar(date(2027, 1, 5), date(2027, 1, 5)), whole(27, 30));
        assert_eq!(window(30, Scale::Months).bar(SUNDAY, date(2026, 12, 31)), whole(0, 5));
    }

    #[test]
    fn a_bar_is_cut_at_the_edges_and_says_so() {
        let days = window(35, Scale::Days);
        assert_eq!((days.days(), days.last()), (4, date(2026, 12, 30)), "half a day is not shown");
        let early = date(2026, 12, 1);
        let late = date(2027, 2, 1);
        assert_eq!(
            days.bar(early, SUNDAY),
            Bar::Shown { from: 0, to: 8, starts_before: true, ends_after: false }
        );
        assert_eq!(
            days.bar(early, late),
            Bar::Shown { from: 0, to: 32, starts_before: true, ends_after: true }
        );
        assert_eq!(
            days.bar(date(2026, 12, 30), late),
            Bar::Shown { from: 24, to: 32, starts_before: false, ends_after: true }
        );
        assert_eq!(days.bar(early, date(2026, 12, 26)), Bar::Before);
        assert_eq!(days.bar(date(2026, 12, 31), late), Bar::After);
        assert_eq!(days.bar(SUNDAY, early), days.bar(SUNDAY, SUNDAY), "a wrong end is no end");
    }

    #[test]
    fn a_cell_belongs_to_a_day_also_outside_the_window() {
        let weeks = window(30, Scale::Weeks);
        let days = [-5, 0, 2, 3, 29, 400].map(|cell| weeks.day_at(cell));
        let last = date(2027, 1, 5);
        assert_eq!(days, [SUNDAY, SUNDAY, SUNDAY, date(2026, 12, 28), last, last]);
        for (cell, day) in weeks.every_day() {
            assert_eq!((weeks.cell_of(day), weeks.day_at(cell)), (cell, day));
        }
    }

    #[test]
    fn a_title_stands_in_its_bar_or_where_there_is_more_room() {
        let months = window(60, Scale::Months);
        assert_eq!(months.title_place((10, 30), 18), TitlePlace::Inside);
        assert_eq!(months.title_place((10, 30), 19), TitlePlace::Right(29));
        assert_eq!(months.title_place((40, 45), 20), TitlePlace::Left(39));
        assert_eq!(months.title_place((0, 60), 80), TitlePlace::Right(0));
    }

    #[test]
    fn the_window_moves_only_when_the_bar_is_out_of_sight() {
        let weeks = window(60, Scale::Weeks);
        assert_eq!(weeks.showing(date(2027, 1, 3), date(2027, 3, 1)), weeks);
        assert_eq!(weeks.showing(date(2027, 3, 10), date(2027, 3, 10)).first, date(2027, 3, 7));
        assert_eq!(weeks.showing(date(2026, 12, 1), date(2026, 12, 2)).first, date(2026, 11, 28));
    }

    #[test]
    fn months_are_named_at_their_first_day_and_weekends_are_known() {
        let months = window(60, Scale::Months).months();
        assert_eq!(months, [(0, SUNDAY), (5, date(2027, 1, 1)), (36, date(2027, 2, 1))]);
        assert_eq!([26, 27, 28].map(|day| is_weekend(date(2026, 12, day))), [true, true, false]);
        assert_eq!([Scale::Days.stepped(-1), Scale::Days.stepped(1)], [None, Some(Scale::Weeks)]);
    }
}
