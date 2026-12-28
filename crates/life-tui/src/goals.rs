use crate::keys::Act;
use crate::raster::Gallery;
use crate::road::Walk;
use crate::screen::{RowId, Screen, counted};
use crate::theme::{Palette, Rgb};
use jiff::civil::Date;
use life_core::capture::Target;
use life_core::goal::{GoalNow, Reached};
use life_core::series::days_between;
use life_core::tasks::List;
use life_core::today::{Entry, EntryState, EntryType};
use std::cell::Cell;

const DAYS_THAT_DO_NOT_MATTER: i64 = 3;

const LONGEST_IN_DAYS: i64 = 13;
const DAYS_IN_A_WEEK: i64 = 7;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnGoal {
    Value,
    Step,
    Edit,
    Show(String),
}

#[derive(Default)]
pub struct GoalsPage {
    pub shown: Option<String>,
    pub walks: Gallery<Walk>,
    pub has_two_columns: Cell<bool>,
}

pub fn time_left(days: i64) -> (Option<i64>, String) {
    match days {
        ..0 => (None, format!("ended {} ago", counted(-days as usize, "day"))),
        0 => (None, "ends today".to_owned()),
        1..=LONGEST_IN_DAYS => (Some(days), if days == 1 { "day left" } else { "days left" }.to_owned()),
        _ => (Some((days + DAYS_IN_A_WEEK - 1) / DAYS_IN_A_WEEK), "weeks left".to_owned()),
    }
}

pub fn time_left_told(days: i64) -> String {
    match time_left(days) {
        (Some(count), words) => format!("{count} {words}"),
        (None, words) => words,
    }
}

pub fn distance_told(goal: &GoalNow) -> String {
    if goal.is_reached() {
        return "you are there".to_owned();
    }
    if goal.points.is_empty() {
        return "not measured yet".to_owned();
    }
    let Some(day) = goal.reaches_on.filter(|_| goal.per_week.is_some()) else {
        return match () {
            () if goal.per_week.is_none() => "just started",
            () => "not at this pace",
        }
        .to_owned();
    };
    match days_between(day, goal.due) {
        0 => "on time".to_owned(),
        early @ 1.. => format!("{} early", counted(early as usize, "day")),
        late => format!("{} late", counted(-late as usize, "day")),
    }
}

pub fn is_behind(goal: &GoalNow) -> bool {
    !goal.on_track() || goal.days_late().is_some_and(|late| late > DAYS_THAT_DO_NOT_MATTER)
}

pub fn color_of(palette: Palette, goal: &GoalNow) -> Rgb {
    if is_behind(goal) { palette.warn } else { palette.good }
}

pub fn color_of_forecast(palette: Palette, goal: &GoalNow) -> Rgb {
    let is_measured = !goal.points.is_empty() || goal.follows_money;
    match (goal.per_week, goal.days_late()) {
        _ if goal.is_reached() => palette.good,
        _ if !is_measured => palette.muted,
        (None, _) => palette.text,
        (Some(_), Some(..=0)) => palette.good,
        (Some(_), Some(1..=DAYS_THAT_DO_NOT_MATTER)) => palette.text,
        (Some(_), _) => palette.warn,
    }
}

impl Screen {
    pub fn reached(&self, reference: &str) -> Option<&Reached> {
        self.data.today.reached.iter().find(|reached| reached.goal.reference == reference)
    }

    pub fn shown_goal(&self) -> Option<&GoalNow> {
        let shown = self.goals.shown.as_deref().and_then(|goal| self.goal(goal));
        shown.or(self.data.today.goals.first())
    }

    pub fn learn_shown_goal(&mut self, id: &RowId) {
        let goal = match id {
            RowId::Goal(goal) => Some(goal.clone()),
            RowId::Entry(task) => self.entry(task).and_then(|entry| entry.goal.clone()),
            _ => None,
        };
        if let Some(goal) = goal.filter(|goal| self.goal(goal).is_some()) {
            self.goals.shown = Some(goal);
        }
    }

    pub fn is_on_a_step(&self) -> bool {
        self.is_on_goals() && matches!(self.selected(), Some(RowId::Entry(_)))
    }

    pub fn steps_of(&self, goal: &str) -> Vec<&Entry> {
        let today = self.data.today.day;
        let leads_there =
            |entry: &&Entry| entry.entry_type == EntryType::Task && entry.goal.as_deref() == Some(goal);
        let tasks = &self.data.tasks;
        let mut open: Vec<&Entry> = tasks.open.iter().filter(leads_there).collect();
        open.sort_by_key(|entry| {
            let day = entry.day.map(|day| day.max(today));
            let is_main = entry.top && day == Some(today);
            let priority = entry.priority.map_or(u8::MAX, |priority| priority as u8);
            (!is_main, day.unwrap_or(Date::MAX), entry.time.clone(), priority, entry.order.clone())
        });
        let done = tasks.done.iter().filter(leads_there);
        open.extend(done.filter(|entry| entry.state == EntryState::Done && entry.day == Some(today)));
        open
    }

    pub fn lists_of(&self, goal: &str) -> Vec<&List> {
        let mut lists: Vec<&List> = Vec::new();
        for step in self.steps_of(goal) {
            let list = step.list.as_deref().and_then(|list| self.data.tasks.list(list));
            if let Some(list) = list.filter(|list| !lists.contains(list)) {
                lists.push(list);
            }
        }
        lists
    }

    pub fn target_of_a_step(&self, goal: &str) -> Target {
        let list = match &self.lists_of(goal)[..] {
            [only] => Some(only.reference.clone()),
            _ => None,
        };
        Target { goal: Some(goal.to_owned()), list, ..Target::default() }
    }

    pub fn goal_rows(&self) -> Vec<RowId> {
        let today = &self.data.today;
        let row = |goal: &GoalNow| RowId::Goal(goal.reference.clone());
        let shelf = (!today.reached.is_empty()).then_some(RowId::Shelf(crate::habits::Shelf::Goals));
        let is_open = self.habits.is_open(crate::habits::Shelf::Goals);
        let reached = today.reached.iter().filter(|_| is_open).map(|reached| row(&reached.goal));
        today.goals.iter().map(row).chain(shelf).chain(reached).collect()
    }

    pub fn step_rows(&self) -> Vec<RowId> {
        let steps = self.shown_goal().map(|goal| self.steps_of(&goal.reference)).unwrap_or_default();
        steps.into_iter().map(|step| RowId::Entry(step.reference.clone())).collect()
    }

    pub fn works_on_the_path(&self, act: Act) -> Option<bool> {
        if !self.is_on_goals() {
            return None;
        }
        let chosen = match self.selected() {
            Some(RowId::Goal(goal)) => Some(goal),
            _ => None,
        };
        let is_open = |goal: &str| self.reached(goal).is_none();
        match act {
            Act::Fold => Some(self.has_something_put_away()),
            Act::AddList => Some(self.shown_goal().is_some_and(|goal| is_open(&goal.reference))),
            Act::AddSubtask => chosen.map(|goal| is_open(goal)),
            Act::ShowInList => chosen.map(|goal| !self.lists_of(goal).is_empty()),
            _ => None,
        }
    }

    fn has_something_put_away(&self) -> bool {
        let (today, archived) = (&self.data.today, &self.data.countdowns.archived);
        match self.selected() {
            Some(RowId::Habit(_)) => !today.resting.is_empty(),
            Some(RowId::Countdown(_)) => !archived.is_empty(),
            Some(RowId::Goal(_) | RowId::Entry(_)) => !today.reached.is_empty(),
            Some(RowId::Shelf(_)) => true,
            _ => false,
        }
    }

    pub fn hints_on_the_path(&self) -> Vec<(&'static str, &'static str)> {
        let mut hints = vec![("?", "all keys"), ("a", "add"), ("Space", self.space_does())];
        let is_closed = matches!(self.selected(), Some(RowId::Goal(goal)) if self.reached(goal).is_some());
        if self.is_on_a_step() {
            hints.extend([("t", "today"), ("!", "main today"), ("gl", "its list"), ("Enter", "open")]);
            hints.extend([("h", "back"), ("m", "move"), ("o", "next step"), ("dd", "drop"), ("u", "undo")]);
        } else if is_closed {
            hints.extend([("Enter", "open"), ("dd", "drop"), ("u", "undo")]);
        } else {
            if !self.step_rows().is_empty() {
                hints.extend([("l", "its steps"), ("gl", "its list")]);
            }
            hints.extend([("A", "next step"), ("Enter", "edit"), ("dd", "drop"), ("Tab", "next panel")]);
            hints.push(("u", "undo"));
        }
        hints.push(("c", "ask"));
        hints
    }

    pub fn key_for_a_step(&self) -> &'static str {
        if matches!(self.selected(), Some(RowId::Goal(_)) | None) { "A" } else { "o" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_left_is_told_in_weeks_and_near_the_end_in_days() {
        let told: Vec<String> = [-3, -1, 0, 1, 13, 14, 15, 34, 700].map(time_left_told).to_vec();
        assert_eq!(
            told,
            [
                "ended 3 days ago",
                "ended 1 day ago",
                "ends today",
                "1 day left",
                "13 days left",
                "2 weeks left",
                "3 weeks left",
                "5 weeks left",
                "100 weeks left"
            ]
        );
    }
}
