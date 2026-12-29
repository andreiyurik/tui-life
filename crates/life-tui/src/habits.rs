use crate::screen::{Hit, RowId, Screen};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::habit::{Beside, HabitDay, HabitToday, PartOfDay};
use life_core::views::GoalsView;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnHabit {
    Press,
    More,
    Less,
    Fill,
    Type,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shelf {
    Goals,
    Habits,
    Countdowns,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moving {
    pub reference: String,
    pub title: String,
    pub spot: Option<(String, Beside)>,
}

#[derive(Clone, Debug, Default)]
pub struct HabitsPart {
    pub month: Option<Date>,
    pub open_shelves: Vec<Shelf>,
    pub moving: Option<Moving>,
}

impl HabitsPart {
    pub fn is_open(&self, shelf: Shelf) -> bool {
        self.open_shelves.contains(&shelf)
    }

    pub fn turn(&mut self, shelf: Shelf) {
        if self.is_open(shelf) {
            self.open_shelves.retain(|open| *open != shelf);
        } else {
            self.open_shelves.push(shelf);
        }
    }
}

pub fn mark_of(day: HabitDay) -> &'static str {
    match () {
        () if day.is_done() => "■",
        () if day.is_partly_done() => "▪",
        () => "·",
    }
}

pub fn days_up_to(month: Date, today: Date) -> impl Iterator<Item = Date> {
    let days = month.first_of_month().series(1.day()).take(month.days_in_month() as usize);
    days.take_while(move |day| *day <= today)
}

impl Screen {
    pub fn is_on_goals(&self) -> bool {
        self.is_on_the_goals_page() && self.goals_view() == GoalsView::Goals
    }

    pub fn habit_at(&self, id: &RowId) -> Option<(&HabitToday, Date)> {
        let (reference, day) = match id {
            RowId::Habit(reference) => (reference, self.data.today.day),
            RowId::HabitDay(reference, day) => (reference, *day),
            _ => return None,
        };
        self.habit(reference).map(|habit| (habit, day))
    }

    pub fn habits_of_the_past_day(&self) -> Vec<&HabitToday> {
        let day = self.data.journal.day;
        if day >= self.data.today.day {
            return Vec::new();
        }
        let was_there = |habit: &&HabitToday| habit.since <= day || habit.days.contains_key(&day);
        self.data.today.habits.iter().filter(was_there).collect()
    }

    pub fn selected_habit(&self) -> Option<(&HabitToday, Date)> {
        self.habit_at(self.selected()?)
    }

    pub fn first_words(&self) -> &'static str {
        match self.selected() {
            _ if self.is_on_mountains() => "",
            _ if self.is_on_health() => self.chosen_place().first_words(),
            Some(RowId::Habit(_) | RowId::HabitDay(..) | RowId::Shelf(Shelf::Habits))
                if self.is_on_goals() =>
            {
                "habit "
            }
            Some(RowId::Countdown(_) | RowId::Shelf(Shelf::Countdowns)) if self.is_on_goals() => "countdown ",
            Some(RowId::Collection(_)) | None => self.page.first_words(),
            _ if self.is_on_projects() => "",
            _ => self.page.first_words(),
        }
    }

    pub fn is_on_a_habit_day(&self) -> bool {
        matches!(self.selected(), Some(RowId::HabitDay(..)))
    }

    pub fn habit_month(&self) -> Date {
        let chosen = match self.selected() {
            Some(RowId::HabitDay(_, day)) => Some(*day),
            _ => self.habits.month,
        };
        chosen.unwrap_or(self.data.today.day).first_of_month()
    }

    pub fn habit_days(&self) -> Vec<RowId> {
        let Some((habit, _)) = self.selected_habit().filter(|_| self.is_on_goals()) else {
            return Vec::new();
        };
        let day = |day| RowId::HabitDay(habit.reference.clone(), day);
        days_up_to(self.habit_month(), self.data.today.day).map(day).collect()
    }

    pub fn browse_habit(&mut self, months: i32) {
        let this_month = self.data.today.day.first_of_month();
        let month = self.habit_month().saturating_add(months.months()).min(this_month);
        self.habits.month = Some(month);
        if let Some(RowId::HabitDay(habit, day)) = self.selected().cloned() {
            let moved = day.saturating_add(months.months()).min(self.data.today.day);
            self.select(RowId::HabitDay(habit, moved));
        }
    }

    pub fn has_parts_of_the_day(&self) -> bool {
        self.data.today.habits.iter().any(|habit| habit.part_of_day.is_some())
    }

    pub fn starts_a_part(&self, habit: &HabitToday) -> Option<Option<PartOfDay>> {
        let mut same_part =
            self.data.today.habits.iter().filter(|other| other.part_of_day == habit.part_of_day);
        let is_first = same_part.next().is_some_and(|first| first.reference == habit.reference);
        (is_first && self.has_parts_of_the_day()).then_some(habit.part_of_day)
    }

    pub fn habit_spot_at(&self, x: i32, y: i32, moved: &str) -> Option<(String, Beside)> {
        let habits = &self.data.today.habits;
        let place = |reference: &str| habits.iter().position(|habit| habit.reference == reference);
        let is_inside = matches!(
            self.hit(x, y),
            Some(Hit::Habits | Hit::OnHabit(..) | Hit::Row(RowId::Habit(_) | RowId::Shelf(Shelf::Habits)))
        );
        if !is_inside {
            return None;
        }
        let (row, reference) = self.habit_rows().into_iter().min_by_key(|(row, _)| (row - y).abs())?;
        let (own, target) = (place(moved)?, place(&reference)?);
        let beside = match () {
            () if y < row => Beside::Above,
            () if y > row => Beside::Below,
            () if target < own => Beside::Above,
            () => Beside::Below,
        };
        let is_there_already = habits[own].part_of_day == habits[target].part_of_day
            && match beside {
                Beside::Above => target == own || target == own + 1,
                Beside::Below => target == own || target + 1 == own,
            };
        (!is_there_already).then_some((reference, beside))
    }
}
