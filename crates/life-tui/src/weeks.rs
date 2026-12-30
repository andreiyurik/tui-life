use crate::list::ListPlace;
use crate::page::Page;
use crate::screen::{RowId, Screen};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::big_goal::BigGoal;
use life_core::review::{Review, ReviewNote, Weeks, monday_of};
use life_core::series::days_between;
use std::cell::{Cell, RefCell};

pub const QUESTIONS: [&str; 3] = ["What went well?", "What will you change?", "What matters next week?"];
const QUESTIONS_THEN: [&str; 3] = ["What went well?", "What did you want to change?", "What mattered next?"];
pub const WEEKS_A_YEAR: i32 = 52;
pub const YEARS_BETWEEN_GAPS: i32 = 10;
pub const MOST_STILL_ASKED: usize = 2;
const DAYS_A_WEEK: i64 = 7;
const QUARTER: i32 = 13;
const LONGEST_YEAR: i32 = 53;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnReview {
    Question(usize),
    BirthDate,
    MakeTask,
    Visit(Page, Option<RowId>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Steps {
    #[default]
    ByWeek,
    DownTheYears,
    AlongTheYear,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answering {
    pub week: Date,
    pub question: usize,
    pub text: String,
}

#[derive(Default)]
pub struct ReviewPage {
    pub question: Option<usize>,
    pub answering: Option<Answering>,
    pub bars: Cell<i32>,
    pub steps: Cell<Steps>,
    pub lists: RefCell<Vec<ListPlace>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct WeekOfLife {
    pub year: i32,
    pub week: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Life {
    pub born: Date,
    pub years: i32,
}

impl Life {
    pub fn of(weeks: &Weeks) -> Option<Self> {
        let born = weeks.born?;
        let lived = weeks.running.year() - born.year() + 1;
        Some(Self { born, years: i32::from(weeks.years.max(lived)) })
    }

    fn birthday(self, year: i32) -> Date {
        self.born.saturating_add(year.years())
    }

    pub fn cell_of(self, week: Date) -> WeekOfLife {
        let day = week.max(self.born);
        let years = i32::from(day.year() - self.born.year());
        let year = if self.birthday(years) > day { years - 1 } else { years };
        let week = days_between(self.birthday(year), day) / DAYS_A_WEEK;
        WeekOfLife { year, week: (week as i32).min(WEEKS_A_YEAR - 1) }
    }

    pub fn week_at(self, cell: WeekOfLife) -> Date {
        let first = self.birthday(cell.year).saturating_add((i64::from(cell.week) * DAYS_A_WEEK).days());
        monday_of(first.saturating_add(6.days()))
    }

    pub fn number_of(self, week: Date) -> i64 {
        (days_between(monday_of(self.born), week) / DAYS_A_WEEK + 1).max(1)
    }

    pub fn a_year_away(self, week: Date, by: i32) -> Date {
        let at = self.cell_of(week);
        let year = at.year + by;
        if year < 0 { monday_of(self.born) } else { self.week_at(WeekOfLife { year, ..at }) }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifeGrid {
    pub years: i32,
    pub years_in_a_cell: i32,
    pub weeks_in_a_row: i32,
    pub is_whole: bool,
    pub scale: i32,
}

impl LifeGrid {
    pub fn within(years: i32, width: i32, height: i32) -> Option<Self> {
        const LEAST_COLUMNS: i32 = 20;
        const LEAST_ROWS: i32 = 4;
        let whole = |scale: i32| {
            let grid = Self { years, years_in_a_cell: 1, weeks_in_a_row: 2 / scale, is_whole: true, scale };
            (grid.columns() <= width && grid.rows() <= height).then_some(grid)
        };
        if let Some(whole) = whole(2).or_else(|| whole(1)) {
            return Some(whole);
        }
        if width < LEAST_COLUMNS || height < LEAST_ROWS {
            return None;
        }
        let years_in_a_cell = (years + width - 1) / width;
        let weeks_in_a_row = ((WEEKS_A_YEAR + height - 1) / height).max(2);
        Some(Self { years, years_in_a_cell, weeks_in_a_row, is_whole: false, scale: 1 })
    }

    pub fn columns(self) -> i32 {
        self.column_of(self.years - 1) + self.scale
    }

    pub fn rows(self) -> i32 {
        (WEEKS_A_YEAR + self.weeks_in_a_row - 1) / self.weeks_in_a_row
    }

    pub fn column_of(self, year: i32) -> i32 {
        if self.is_whole {
            (year + year / YEARS_BETWEEN_GAPS) * self.scale
        } else {
            year / self.years_in_a_cell
        }
    }

    pub fn row_of(self, week: i32) -> i32 {
        week / self.weeks_in_a_row
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YearGrid {
    pub square: (i32, i32),
    pub step: (i32, i32),
    pub has_names: bool,
}

impl YearGrid {
    pub fn within(width: i32, height: i32) -> Option<Self> {
        const SIZES: [YearGrid; 5] = [
            YearGrid { square: (7, 5), step: (8, 7), has_names: true },
            YearGrid { square: (5, 3), step: (6, 5), has_names: true },
            YearGrid { square: (2, 2), step: (3, 4), has_names: true },
            YearGrid { square: (2, 2), step: (3, 3), has_names: false },
            YearGrid { square: (2, 1), step: (3, 2), has_names: false },
        ];
        SIZES.into_iter().find(|size| size.width() <= width && size.height() <= height)
    }

    pub fn width(self) -> i32 {
        QUARTER * self.step.0 + self.square.0
    }

    pub fn height(self) -> i32 {
        3 * self.step.1 + self.square.1 + i32::from(self.has_names)
    }

    pub fn place_of(self, week: i32) -> (i32, i32) {
        let row = (week / QUARTER).min(3);
        let top = row * self.step.1 + i32::from(self.has_names);
        ((week - row * QUARTER) * self.step.0, top)
    }
}

pub fn year_of(week: Date) -> i16 {
    week.iso_week_date().year()
}

pub fn weeks_of_year(year: i16) -> Vec<Date> {
    let first = Date::new(year, 1, 4).map(monday_of).unwrap_or_default();
    let weeks = (0..LONGEST_YEAR).map(|week| first.saturating_add(week.weeks()));
    weeks.filter(|week| year_of(*week) == year).collect()
}

fn answers(note: Option<&ReviewNote>) -> [Option<&str>; 3] {
    let written = |text: &'_ Option<String>| text.as_deref().filter(|text| !text.is_empty()).is_some();
    let Some(note) = note else { return [None; 3] };
    [&note.went_well, &note.change, &note.focus].map(|text| text.as_deref().filter(|_| written(text)))
}

impl Screen {
    pub fn is_on_review(&self) -> bool {
        self.page == Page::Review && !self.is_focused
    }

    pub fn shown_week(&self) -> Date {
        match self.selected() {
            Some(RowId::Review(week)) => *week,
            _ => self.data.review.week,
        }
    }

    pub fn shown_review(&self) -> Review {
        self.data.review_of(self.shown_week())
    }

    pub fn answers_of(review: &Review) -> [Option<&str>; 3] {
        answers(review.note.as_ref())
    }

    pub fn question(&self, review: &Review) -> Option<usize> {
        let chosen = self.review.question.filter(|question| *question < QUESTIONS.len());
        chosen.or_else(|| Self::answers_of(review).iter().position(Option::is_none))
    }

    pub fn asks_about_goals(&self, week: Date) -> bool {
        week >= self.data.weeks.under_review
    }

    pub fn goals_asked_about(&self) -> Vec<&BigGoal> {
        let mut still = self.data.big_goals.still();
        still.truncate(if self.asks_about_goals(self.shown_week()) { MOST_STILL_ASKED } else { 0 });
        still
    }

    pub fn stops_of_review(&self) -> usize {
        QUESTIONS.len() + self.goals_asked_about().len()
    }

    pub fn stop_of_review(&self) -> Option<usize> {
        self.review.question.filter(|stop| *stop < self.stops_of_review())
    }

    pub fn goal_asked_about(&self) -> Option<&BigGoal> {
        let at = self.stop_of_review()?.checked_sub(QUESTIONS.len())?;
        self.goals_asked_about().get(at).copied()
    }

    pub fn questions(&self, week: Date) -> [&'static str; 3] {
        if self.is_long_ago(week) { QUESTIONS_THEN } else { QUESTIONS }
    }

    pub fn is_long_ago(&self, week: Date) -> bool {
        week < self.data.weeks.under_review
    }

    pub fn is_written_week(&self, week: Date) -> bool {
        week == self.data.weeks.under_review
            || week == self.data.weeks.running
            || self.data.weeks.is_written(week)
    }

    pub fn first_week(&self) -> Date {
        let weeks = &self.data.weeks;
        let written = weeks.written().next().unwrap_or(weeks.under_review);
        match weeks.born {
            Some(born) => monday_of(born),
            None => weeks_of_year(year_of(written)).first().copied().unwrap_or(written),
        }
    }

    pub fn answer_to_plan(&self) -> Option<String> {
        let review = self.shown_review();
        let is_here = self.is_on_review() && !self.is_long_ago(review.week);
        Self::answers_of(&review)[2].filter(|_| is_here).map(str::to_owned)
    }

    pub fn hints_on_review(&self) -> Vec<(&'static str, &'static str)> {
        if self.review.answering.is_some() {
            return vec![("Enter", "save, next question"), ("Tab", "next"), ("Esc", "leave")];
        }
        let mut hints = vec![("?", "all keys")];
        if self.goal_asked_about().is_some() {
            hints.extend([("o", "a step"), ("w", "let it wait"), ("dd", "let it go"), ("Enter", "the goal")]);
            hints.extend([("j k", "question"), ("Esc", "the weeks"), ("u", "undo")]);
            return hints;
        }
        if self.review.question.is_some() {
            hints.extend([("j k", "question"), ("Esc", "the weeks")]);
        } else {
            hints.extend([("hjkl", "week"), ("Tab", "questions")]);
        }
        if self.review_goes_on_below() {
            hints.push(("J K", "scroll"));
        }
        hints.extend([("Space", self.space_does()), ("a", "add")]);
        if self.shown_week() != self.data.weeks.running {
            hints.push(("t", "this week"));
        }
        if self.data.weeks.born.is_none() {
            hints.push(("b", "birth date"));
        }
        if self.answer_to_plan().is_some() {
            hints.push(("o", "make it a task"));
        }
        hints.extend([("v", "statistics"), ("gd", "go to a week"), ("u", "undo"), ("c", "ask")]);
        hints
    }
}

impl Screen {
    fn review_goes_on_below(&self) -> bool {
        let lists = self.review.lists.borrow();
        let mut lists = lists.iter().filter_map(|place| self.scrolled(*place));
        lists.any(|scrolled| scrolled.rows_below() > 0 || scrolled.offset() > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const LIFE: Life = Life { born: date(1994, 5, 27), years: 80 };

    #[test]
    fn every_square_of_a_life_is_one_week_and_leads_back_to_itself() {
        for born in [date(1994, 5, 27), date(1992, 2, 29), date(2000, 1, 1), date(1990, 12, 31)] {
            let life = Life { born, years: 80 };
            let mut weeks = Vec::new();
            for year in 0..80 {
                for week in 0..WEEKS_A_YEAR {
                    let cell = WeekOfLife { year, week };
                    assert_eq!(life.cell_of(life.week_at(cell)), cell, "{born}");
                    weeks.push(life.week_at(cell));
                }
            }
            assert!(weeks.is_sorted_by(|one, next| one < next), "{born}");
        }
    }

    #[test]
    fn weeks_are_counted_from_the_week_of_birth() {
        assert_eq!(LIFE.number_of(date(1994, 5, 23)), 1);
        assert_eq!(LIFE.number_of(date(1994, 5, 30)), 2);
        assert_eq!(LIFE.cell_of(date(1994, 5, 23)), WeekOfLife { year: 0, week: 0 });
        assert_eq!(LIFE.a_year_away(date(1994, 8, 1), -1), date(1994, 5, 23));
        let week = date(2026, 12, 21);
        assert_eq!(LIFE.cell_of(LIFE.a_year_away(week, -1)).year, LIFE.cell_of(week).year - 1);
    }

    #[test]
    fn a_life_fits_the_room_it_gets() {
        let whole = LifeGrid::within(80, 87, 26).unwrap();
        assert!(whole.is_whole && (whole.columns(), whole.rows()) == (87, 26));
        for (years, width, height) in [(80, 40, 14), (120, 87, 26), (120, 40, 13), (80, 87, 20), (30, 25, 4)]
        {
            let grid = LifeGrid::within(years, width, height).unwrap();
            assert!(grid.columns() <= width && grid.rows() <= height, "{grid:?}");
            assert!(grid.row_of(WEEKS_A_YEAR - 1) < grid.rows());
        }
        assert_eq!(LifeGrid::within(80, 12, 30), None);
    }

    #[test]
    fn a_long_year_has_its_last_week_in_the_last_row() {
        assert_eq!((weeks_of_year(2026).len(), weeks_of_year(2025).len()), (53, 52));
        assert_eq!(weeks_of_year(2026)[51], date(2026, 12, 21));
        for (width, height) in [(87, 24), (42, 12), (60, 8)] {
            let grid = YearGrid::within(width, height).unwrap();
            let (x, y) = grid.place_of(52);
            assert!(x + grid.square.0 <= width && y + grid.square.1 <= height, "{grid:?}");
        }
    }
}
