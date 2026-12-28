use super::{Typing, Ui};
use crate::goals::OnGoal;
use crate::habits::Shelf;
use crate::keys::Act;
use crate::screen::{RowId, Screen};
use life_core::filter::Filter;
use life_core::goal::GoalNow;
use life_core::one_thing;
use life_core::today::EntryState;
use life_core::{Change, fields};

impl Ui {
    pub(super) fn act_on_goals(&self, act: Act) -> bool {
        if !self.0.screen.with(Screen::is_on_goals) {
            return false;
        }
        let selected = self.selected();
        let goal = match &selected {
            Some(RowId::Goal(goal)) => Some(goal.clone()),
            _ => None,
        };
        let is_on_goals =
            matches!(selected, Some(RowId::Goal(_) | RowId::Entry(_) | RowId::Shelf(Shelf::Goals)));
        let has_reached = self.0.screen.with(|screen| !screen.data.today.reached.is_empty());
        match (act, goal) {
            (Act::AddList, _) => self.start_a_step(None),
            (Act::AddSubtask, Some(goal)) => self.start_a_step(Some(goal)),
            (Act::Right, Some(_)) => match self.0.screen.with(Screen::step_rows).into_iter().next() {
                Some(first) => self.select(Some(first)),
                None => return false,
            },
            (Act::Left, None) if self.0.screen.with(Screen::is_on_a_step) => {
                let goal = self.shown_goal();
                self.select(goal.map(|goal| RowId::Goal(goal.reference)));
            }
            (Act::ShowInList, Some(goal)) => self.show_project_of(&goal),
            (Act::Fold, _) if is_on_goals && has_reached => self.turn_shelf(Shelf::Goals),
            (Act::Star, None) if self.0.screen.with(Screen::is_on_a_step) => {
                if let Some(RowId::Entry(step)) = selected {
                    self.make_main_today(&step);
                }
            }
            _ => return false,
        }
        true
    }

    fn shown_goal(&self) -> Option<GoalNow> {
        self.0.screen.with(|screen| screen.shown_goal().cloned())
    }

    pub(super) fn do_on_goal(&self, what: OnGoal, goal: &str) {
        match what {
            OnGoal::Value => self.advance_goal(goal),
            OnGoal::Step => self.start_a_step(Some(goal.to_owned())),
            OnGoal::Edit => self.edit_fields_of(RowId::Goal(goal.to_owned())),
            OnGoal::Show(list) => self.open_list(list, goal),
        }
    }

    fn start_a_step(&self, goal: Option<String>) {
        let goal = goal.or_else(|| self.shown_goal().map(|goal| goal.reference));
        let is_open = |goal: &String| self.0.screen.with(|screen| screen.reached(goal).is_none());
        match goal {
            Some(goal) if is_open(&goal) => self.open_capture(Typing::Step(goal), ""),
            Some(_) => self.say("This goal is reached. Press Space to open it again"),
            None => self.say("Add a goal first. Press a to type it"),
        }
    }

    fn show_project_of(&self, goal: &str) {
        let list = self.0.screen.with(|screen| {
            let lists = screen.lists_of(goal);
            lists.first().map(|list| list.reference.clone())
        });
        match list {
            Some(list) => self.open_list(list, goal),
            None => self.say("Its steps are in no list yet"),
        }
    }

    fn open_list(&self, list: String, goal: &str) {
        let from = self.standing();
        let step = self.0.screen.with(|screen| {
            let steps = screen.steps_of(goal);
            let inside = steps.iter().find(|step| step.list.as_ref() == Some(&list));
            inside.map(|step| step.reference.clone()).unwrap_or_default()
        });
        self.go(crate::page::Page::Tasks);
        self.0.screen.update(|screen| {
            let filter = Filter::List(list);
            screen.tasks.uncover(&filter, &screen.data);
            screen.tasks.go_to(filter, &step, &screen.data);
        });
        self.remember_where_from(from);
    }

    pub(super) fn make_main_today(&self, reference: &str) {
        let Some(entry) = self.entry_now(reference) else { return };
        let today = self.today();
        let is_main_already = entry.top && entry.day == Some(today);
        let is_step_of_a_task = !entry.stands_alone();
        if is_main_already || is_step_of_a_task || entry.state != EntryState::Open {
            self.turn_star(reference);
            return;
        }
        if self.commit(one_thing::choose(&entry, today, today)).is_some() {
            self.say(&format!("Main task today: {}. Press u to undo", entry.text));
        }
    }

    pub(super) fn open_goal_again(&self, goal: &GoalNow) {
        if self.commit(vec![Change::set("goal", &goal.reference, fields! { "state": "active" })]).is_some() {
            self.select(Some(RowId::Goal(goal.reference.clone())));
            self.say(&format!("Open again: {}. Press u to undo", goal.title));
        }
    }
}
