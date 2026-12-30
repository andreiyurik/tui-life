use crate::habits::Shelf;
use crate::keys::Act;
use crate::page::Page;
use crate::range::Ranges;
use crate::range::birth::Newborn;
use crate::range::victory::Showing;
use crate::raster::Gallery;
use crate::screen::{RowId, Screen};
use life_core::big_goal::{BigGoal, Draft, Milestone, Next, State, Way};
use life_core::capture::Target;
use life_core::link::{Link, Owner};
use life_core::project::step_order;
use life_core::today::{Entry, EntryType};
use life_core::views::GoalsView;
use std::cell::Cell;

const MOST_STEPS: usize = 6;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnBigGoal {
    Do(Act),
    There(Act),
    Milestone(String),
    OpenLink(String),
    Look,
    OnClimber,
    OnSign,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lit {
    pub goal: String,
    pub share_before: f32,
    pub passed: f32,
}

#[derive(Default)]
pub struct MountainsPage {
    pub shown: Option<String>,
    pub shows_peaks: bool,
    pub is_a_list: Cell<bool>,
    pub ranges: Ranges,
    pub lit: Option<Lit>,
    pub victory: Option<Showing>,
    pub shows: u32,
    pub news: Option<String>,
    pub awaited: Gallery<Newborn>,
    pub kept: Option<String>,
    pub cleared: Option<Draft>,
}

impl Screen {
    pub fn learn_the_kept_draft(&mut self) {
        self.mountains.kept = Draft::kept_in(self.tasks.views.folder()).name().map(str::to_owned);
    }

    pub fn way_to_a_big_goal(&self) -> String {
        match &self.mountains.kept {
            Some(name) => format!("Go on with {name}"),
            None => "Your first big goal".to_owned(),
        }
    }

    pub fn is_on_the_goals_page(&self) -> bool {
        self.page == Page::Goals && !self.is_focused
    }

    pub fn goals_view(&self) -> GoalsView {
        let today = &self.data.today;
        let has_small = !(today.goals.is_empty() && today.habits.is_empty() && today.reached.is_empty());
        let has_big = !self.data.big_goals.all.is_empty();
        let usual = if has_small && !has_big { GoalsView::Goals } else { GoalsView::Mountains };
        self.tasks.views.goals().unwrap_or(usual)
    }

    pub fn is_on_mountains(&self) -> bool {
        self.is_on_the_goals_page() && self.goals_view() == GoalsView::Mountains
    }

    pub fn view_with(&self, id: &RowId) -> Option<GoalsView> {
        let is_on_mountains = self.is_on_mountains();
        let has_shelf = |shelf: Shelf| self.habits.is_open(shelf);
        let is_among_goals = match id {
            RowId::BigGoal(goal) => return self.big_goal(goal).map(|_| GoalsView::Mountains),
            RowId::Milestone(milestone) => return self.milestone(milestone).map(|_| GoalsView::Mountains),
            _ if self.rows().contains(id) => return Some(self.goals_view()),
            _ if !is_on_mountains => false,
            RowId::Goal(_) => self.goal_rows().contains(id),
            RowId::Habit(habit) => {
                self.habit(habit).is_some_and(|habit| habit.is_active() || has_shelf(Shelf::Habits))
            }
            RowId::Countdown(day) => {
                self.countdown(day).is_some_and(|day| day.is_active() || has_shelf(Shelf::Countdowns))
            }
            RowId::Shelf(_) => true,
            _ => false,
        };
        is_among_goals.then_some(GoalsView::Goals)
    }

    pub fn turn_goals(&mut self, view: GoalsView) {
        if self.goals_view() == view {
            return;
        }
        self.tasks.views.show_goals(view);
        self.mountains.shows_peaks = false;
        self.scrolled.borrow_mut().clear();
        self.choose_something();
    }

    pub fn big_goal(&self, reference: &str) -> Option<&BigGoal> {
        self.data.big_goals.get(reference)
    }

    pub fn shown_big_goal(&self) -> Option<&BigGoal> {
        let row = self.big_goals_shown();
        let shown = self.mountains.shown.as_deref();
        row.iter().find(|goal| Some(goal.reference.as_str()) == shown).or(row.first()).copied()
    }

    pub fn has_only_peaks(&self) -> bool {
        self.data.big_goals.ahead().is_empty() && !self.data.big_goals.reached().is_empty()
    }

    pub fn shows_peaks(&self) -> bool {
        self.mountains.shows_peaks || self.has_only_peaks()
    }

    pub fn big_goals_shown(&self) -> Vec<&BigGoal> {
        if self.shows_peaks() { self.data.big_goals.reached() } else { self.data.big_goals.ahead() }
    }

    pub fn learn_shown_big_goal(&mut self, id: &RowId) {
        if let RowId::BigGoal(goal) = id {
            self.mountains.shown = Some(goal.clone());
            if let Some(goal) = self.big_goal(goal) {
                self.mountains.shows_peaks = goal.state == State::Reached;
            }
        } else if let RowId::Milestone(milestone) = id
            && let Some((goal, _)) = self.milestone(milestone)
        {
            self.mountains.shown = Some(goal.reference.clone());
        }
    }

    pub fn milestone(&self, reference: &str) -> Option<(&BigGoal, &Milestone)> {
        self.data.big_goals.all.iter().find_map(|goal| {
            let own = goal.milestones.iter().find(|milestone| milestone.reference == reference)?;
            Some((goal, own))
        })
    }

    pub fn is_inside_a_big_goal(&self) -> bool {
        self.is_on_mountains() && !matches!(self.selected(), Some(RowId::BigGoal(_)) | None)
    }

    pub fn steps_to(&self, goal: &BigGoal) -> Vec<&Entry> {
        let today = self.data.today.day;
        let open = self.data.tasks.open.iter();
        let mut steps: Vec<&Entry> = open
            .filter(|task| task.entry_type == EntryType::Task && task.stands_alone() && !task.expected)
            .filter(|task| self.data.big_goals.leads.of_task(task) == Some(goal.reference.as_str()))
            .collect();
        steps.sort_by(|one, other| step_order(one, today).cmp(&step_order(other, today)));
        if let Next::Step { entry, .. } = &goal.next
            && let Some(at) = steps.iter().position(|step| step.reference == *entry)
        {
            let next = steps.remove(at);
            steps.insert(0, next);
        }
        steps.truncate(MOST_STEPS);
        steps
    }

    pub fn step_ahead_of(&self, goal: &BigGoal) -> Option<&Entry> {
        let Next::Step { entry, .. } = &goal.next else { return None };
        self.data.tasks.open.iter().find(|task| task.reference == *entry)
    }

    pub fn rows_inside(&self, goal: &BigGoal) -> [Vec<RowId>; 2] {
        let milestones =
            goal.milestones.iter().map(|milestone| RowId::Milestone(milestone.reference.clone())).collect();
        let steps = self.steps_to(goal).into_iter().map(|step| RowId::Entry(step.reference.clone()));
        let lists = goal.lists.iter().filter(|list| self.data.projects.get(list).is_some());
        let lists = lists.map(|list| RowId::Project(list.clone()));
        let goals = goal.goals.iter().filter(|own| self.goal(own).is_some());
        let goals = goals.map(|own| RowId::Goal(own.clone()));
        [milestones, steps.chain(lists).chain(goals).collect()]
    }

    pub fn panes_on_mountains(&self) -> Vec<Vec<RowId>> {
        let row = |goal: &&BigGoal| RowId::BigGoal(goal.reference.clone());
        let mut panes = vec![self.big_goals_shown().iter().map(row).collect()];
        if let Some(goal) = self.shown_big_goal().filter(|_| !self.shows_peaks()) {
            panes.extend(self.rows_inside(goal));
        }
        panes
    }

    pub fn target_of_a_big_step(&self, big_goal: &str) -> Target {
        let list = self.big_goal(big_goal).and_then(|goal| goal.project_moved_last(&self.data.projects));
        Target { list: list.map(|project| project.list.clone()), is_a_step: true, ..Target::default() }
    }

    pub fn list_under_the_cursor(&self) -> Option<String> {
        match self.selected()? {
            RowId::Project(list) => Some(list.clone()),
            RowId::List(life_core::filter::Filter::List(list)) => Some(list.clone()),
            _ if self.is_on_projects() => self.project().map(|project| project.list.clone()),
            _ => None,
        }
    }

    pub fn owner_of_links(&self) -> Option<Owner<'_>> {
        if self.is_on_mountains() && !matches!(self.selected(), Some(RowId::Project(_))) {
            return self.shown_big_goal().map(|goal| Owner::BigGoal(&goal.reference));
        }
        match self.selected()? {
            RowId::Project(list) | RowId::List(life_core::filter::Filter::List(list)) => {
                Some(Owner::List(list))
            }
            _ if self.is_on_projects() => self.project().map(|project| Owner::List(&project.list)),
            _ => None,
        }
    }

    pub fn links_here(&self) -> &[Link] {
        self.owner_of_links().map(|owner| self.data.links.on(owner)).unwrap_or_default()
    }

    pub fn space_does_on_a_big_goal(&self, goal: &BigGoal) -> &'static str {
        match goal.way {
            _ if goal.state == State::Reached => "see the day again",
            _ if goal.is_at_its_target() && goal.way == Way::Milestones => "is it the top?",
            _ if goal.is_at_its_target() => "plant the flag",
            _ if goal.state == State::Waiting => "to the front",
            Way::Number => "new number",
            Way::Money => "see the account",
            Way::Milestones => "its milestones",
            Way::Open => "add milestones",
        }
    }

    pub fn hints_on_mountains(&self) -> Vec<(&'static str, &'static str)> {
        if self.shows_peaks() {
            let mut hints = vec![("?", "all keys"), ("h l", "another peak"), ("Enter", "see the day again")];
            hints.push(if self.has_only_peaks() { ("O", "a new big goal") } else { ("z", "goals ahead") });
            hints.extend([("v", "small goals, habits"), ("dd", "let go")]);
            return hints;
        }
        let mut hints = vec![("?", "all keys")];
        let Some(goal) = self.shown_big_goal() else {
            hints.extend([("O", "a big goal"), ("a", "add"), ("v", "small goals, habits"), ("c", "ask")]);
            return hints;
        };
        if self.is_inside_a_big_goal() {
            hints.push(("Space", self.space_does()));
            hints.extend(match self.selected() {
                Some(RowId::Entry(_)) => vec![("Enter", "open"), ("!", "main today"), ("dd", "drop")],
                Some(RowId::Milestone(_)) => vec![("i", "edit"), ("J K", "order"), ("dd", "drop")],
                Some(RowId::Project(_) | RowId::Goal(_)) => vec![("Enter", "open"), ("b", "untie")],
                _ => Vec::new(),
            });
            hints.extend([("o", "next step"), ("A", "milestones"), ("Esc", "back up")]);
            hints.extend([("D", "the goal is reached"), ("u", "undo")]);
            return hints;
        }
        hints.extend([("h l", "another goal"), ("Space", self.space_does()), ("o", "next step")]);
        hints.extend([("A", "milestones"), ("b", "tie a project")]);
        hints.push(("w", if goal.state == State::Waiting { "to the front" } else { "let it wait" }));
        hints.extend([("O", "new big goal"), ("D", "reached")]);
        if !self.data.big_goals.reached().is_empty() {
            hints.push(("z", "peaks"));
        }
        hints.extend([("v", "small goals, habits"), ("i", "edit"), ("u", "undo"), ("c", "ask")]);
        hints
    }
}

const RISE: f32 = 0.5;
const STEPS_OF_RISE: f32 = 6.0;
const TIME_OF_A_RAY: f32 = 0.1;
pub const LAMP_IS_LIT_AFTER: f32 = 1.3;

impl Lit {
    pub fn share_at_a_time(&self, now: f32) -> f32 {
        let risen = ((self.passed / RISE).min(1.0) * STEPS_OF_RISE).floor() / STEPS_OF_RISE;
        self.share_before + (now - self.share_before) * risen
    }

    pub fn is_the_lamp_on(&self) -> bool {
        self.passed >= RISE
    }

    pub fn ray(&self) -> Option<u8> {
        self.is_the_lamp_on().then(|| ((self.passed - RISE) / TIME_OF_A_RAY) as u8)
    }
}
