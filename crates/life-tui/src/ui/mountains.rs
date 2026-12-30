use super::{Typing, Ui};
use crate::choices::{Choice, Maker, Pick, Tied as Tying};
use crate::keys::Act;
use crate::mountains::OnBigGoal;
use crate::page::Page;
use crate::range::hue_of;
use crate::screen::{RowId, Screen, counted};
use life_core::big_goal::{
    BIG_GOAL, BigGoal, LetGo, MILESTONE, MOST_IN_FRONT, State, Tied, Way, finish_milestone,
    milestones_from_text, put_in_state, take_up_again, tie, untie,
};
use life_core::capture::{self, Capture};
use life_core::event::Value;
use life_core::link::{self, ADDRESS_WANTED, LINK, MOST_LINKS, Owner};
use life_core::lists::beside;
use life_core::money::capitalized;
use life_core::private::Private;
use life_core::text::value_text;
use life_core::views::GoalsView;
use life_core::{Change, fields};
use std::iter::once;

const FOR_SOMETHING_NEW: &str = "For something new, start with: find out ...";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum LinkFor {
    List(String),
    BigGoal(String),
}

impl LinkFor {
    fn of(owner: Owner<'_>) -> Self {
        match owner {
            Owner::List(list) => Self::List(list.to_owned()),
            Owner::BigGoal(goal) => Self::BigGoal(goal.to_owned()),
        }
    }

    fn owner(&self) -> Owner<'_> {
        match self {
            Self::List(list) => Owner::List(list),
            Self::BigGoal(goal) => Owner::BigGoal(goal),
        }
    }
}

pub(super) fn told_link(text: &str) -> String {
    match link::read(text) {
        Some((url, name)) => {
            let name = name.map(|name| format!("{name}: ")).unwrap_or_default();
            format!("Keeps the link {name}{url}. Enter saves it")
        }
        None if text.trim().is_empty() => {
            "Paste a web address, and a name if you like: Studio https://...".to_owned()
        }
        None => ADDRESS_WANTED.to_owned(),
    }
}

impl Tying {
    fn as_tied(&self) -> Tied<'_> {
        match self {
            Self::List(list) => Tied::List(list),
            Self::Goal(goal) => Tied::Goal(goal),
        }
    }
}

impl Ui {
    fn is_on_mountains(&self) -> bool {
        self.0.screen.with(Screen::is_on_mountains)
    }

    fn shown_big_goal(&self) -> Option<BigGoal> {
        self.0.screen.with(|screen| screen.shown_big_goal().cloned())
    }

    fn big_goal(&self, reference: &str) -> Option<BigGoal> {
        self.0.screen.with(|screen| screen.big_goal(reference).cloned())
    }

    pub(super) fn show_goals_view(&self, view: GoalsView) {
        self.0.screen.update(|screen| screen.turn_goals(view));
        self.remember_views();
    }

    pub(super) fn act_on_ties_and_links(&self, act: Act) -> bool {
        if !matches!(act, Act::TakeBreak | Act::OpenLink) || self.is_focused() {
            return false;
        }
        let is_carrying =
            self.0.screen.with(|screen| screen.board.carried.is_some() || screen.tasks.carrying.is_some());
        if is_carrying {
            return false;
        }
        if act == Act::OpenLink {
            let owner = self.0.screen.with(|screen| screen.owner_of_links().map(LinkFor::of));
            return owner.inspect(|owner| self.open_links_of(owner)).is_some();
        }
        let tied = self.0.screen.with(|screen| {
            if screen.is_on_mountains()
                && !matches!(screen.selected(), Some(RowId::Project(_) | RowId::Goal(_)))
            {
                return None;
            }
            match screen.selected() {
                Some(RowId::Goal(goal)) if screen.is_on_the_goals_page() => Some(Tying::Goal(goal.clone())),
                _ => screen.list_under_the_cursor().map(Tying::List),
            }
        });
        tied.inspect(|tied| self.choose_big_goal_for(tied)).is_some()
    }

    pub(super) fn act_on_mountains(&self, act: Act) -> bool {
        if !self.0.screen.with(Screen::is_on_the_goals_page) {
            return false;
        }
        if act == Act::Open && self.see_the_news() {
            return true;
        }
        match act {
            Act::NextView => {
                self.show_goals_view(self.0.screen.with(|screen| screen.goals_view().next()));
                return true;
            }
            Act::AddFilter => {
                self.open_form(BIG_GOAL, None);
                return true;
            }
            _ if !self.is_on_mountains() => return false,
            _ => {}
        }
        if self.0.screen.with(Screen::shows_peaks) {
            return self.act_on_peaks(act);
        }
        let Some(goal) = self.shown_big_goal() else {
            return self.act_without_a_big_goal(act);
        };
        let selected = self.selected();
        match act {
            Act::Left => self.step_among_big_goals(-1),
            Act::Right => self.step_among_big_goals(1),
            Act::Down | Act::Up if self.goes_through_the_list() => {
                self.step_among_big_goals(if act == Act::Down { 1 } else { -1 });
            }
            Act::Down => self.step_inside(&goal, 1),
            Act::Up => self.step_inside(&goal, -1),
            Act::First => self.step_among_big_goals(isize::MIN / 2),
            Act::Last => self.step_among_big_goals(isize::MAX / 2),
            Act::Close
                if self.0.screen.with(|screen| screen.is_inside_a_big_goal() && screen.message.is_none()) =>
            {
                self.select(Some(RowId::BigGoal(goal.reference)));
            }
            Act::AddList => self.start_a_big_step(&goal),
            Act::AddSubtask => self.open_capture(Typing::Milestones(goal.reference), ""),
            Act::TakeBreak => self.choose_what_leads_to(&goal.reference, None),
            Act::PickUp => self.wait_or_go_on(&goal),
            Act::Finish if !matches!(selected, Some(RowId::BigGoal(_)) | None) => {
                self.ask_about_the_top(&goal);
            }
            Act::Finish => self.reach(&goal),
            Act::Fold => self.show_peaks(true),
            Act::ShowInList if !matches!(selected, Some(RowId::Entry(_))) => {
                self.show_project_that_leads_to(&goal)
            }
            _ => return self.act_on_a_row_of_mountains(act, &goal, selected),
        }
        true
    }

    fn act_on_a_row_of_mountains(&self, act: Act, goal: &BigGoal, selected: Option<RowId>) -> bool {
        match (act, selected) {
            (Act::Open, Some(RowId::BigGoal(_))) => self.step_inside(goal, 1),
            (Act::Toggle, Some(RowId::BigGoal(_))) => self.advance_big_goal(goal),
            (Act::Drop, Some(RowId::BigGoal(_))) => self.let_big_goal_go(goal),
            (Act::MoveDown, Some(RowId::BigGoal(_))) => self.order_big_goals(goal, 1),
            (Act::MoveUp, Some(RowId::BigGoal(_))) => self.order_big_goals(goal, -1),
            (Act::Toggle | Act::Open, Some(RowId::Milestone(milestone))) => self.turn_milestone(&milestone),
            (Act::MoveDown, Some(RowId::Milestone(milestone))) => self.order_milestones(goal, &milestone, 1),
            (Act::MoveUp, Some(RowId::Milestone(milestone))) => self.order_milestones(goal, &milestone, -1),
            (Act::Toggle | Act::Open, Some(RowId::Project(list))) => self.show_project(&list),
            (Act::Toggle | Act::Open, Some(RowId::Goal(goal))) => self.show_goal(RowId::Goal(goal)),
            (Act::Drop, Some(RowId::Project(list))) => self.tie_to(&Tying::List(list), None),
            (Act::Drop, Some(RowId::Goal(goal))) => self.tie_to(&Tying::Goal(goal), None),
            (Act::MoveDown | Act::MoveUp, _) => {}
            _ => return false,
        }
        true
    }

    pub(super) fn menu_of_a_big_goal(&self, goal: &str) -> Vec<Choice> {
        let act = |label: &str, key: &str, act: Act| Choice::new(label, Pick::Act(act)).aside(key);
        let Some(goal) = self.big_goal(goal) else { return Vec::new() };
        if goal.state == State::Reached {
            return vec![
                act("See the day again", "Enter", Act::Open),
                act("Open it again", "w", Act::PickUp),
                act("Change", "i", Act::Edit),
                act("Let it go", "dd", Act::Drop),
            ];
        }
        let does = self.0.screen.with(|screen| screen.space_does_on_a_big_goal(&goal));
        let waits = if goal.state == State::Waiting { "To the front" } else { "Let it wait" };
        vec![
            act(&capitalized(does), "Space", Act::Toggle),
            act("Next step", "o", Act::AddList),
            act("Milestones", "A", Act::AddSubtask),
            act("What leads there", "b", Act::TakeBreak),
            act(waits, "w", Act::PickUp),
            act("Reached", "D", Act::Finish),
            act("Change", "i", Act::Edit),
            act("Links", "gx", Act::OpenLink),
            act("Let it go", "dd", Act::Drop),
            act("New big goal", "O", Act::AddFilter),
        ]
    }

    fn act_without_a_big_goal(&self, act: Act) -> bool {
        match act {
            Act::Toggle | Act::Open | Act::AddList | Act::AddSubtask => self.open_form(BIG_GOAL, None),
            Act::TakeBreak | Act::PickUp | Act::Finish | Act::Drop | Act::Edit | Act::EditAll => {
                self.say("Make a big goal first: press O");
            }
            Act::Fold => self.show_peaks(true),
            _ => return false,
        }
        true
    }

    fn act_on_peaks(&self, act: Act) -> bool {
        match act {
            Act::Left | Act::Up => self.step_among_big_goals(-1),
            Act::Right | Act::Down => self.step_among_big_goals(1),
            Act::First => self.step_among_big_goals(isize::MIN / 2),
            Act::Last => self.step_among_big_goals(isize::MAX / 2),
            Act::Close if self.0.screen.with(|screen| screen.message.is_some()) => return false,
            Act::Fold | Act::Close if self.0.screen.with(Screen::has_only_peaks) => {
                if act == Act::Close {
                    return false;
                }
                self.say("Every big goal is reached. O starts a new one");
            }
            Act::Fold | Act::Close => self.show_peaks(false),
            Act::Open | Act::Toggle => {
                if let Some(goal) = self.shown_big_goal() {
                    self.show_victory(&goal);
                }
            }
            Act::PickUp | Act::Finish => {
                if let Some(goal) = self.shown_big_goal() {
                    self.open_big_goal_again(&goal);
                }
            }
            Act::Drop => {
                if let Some(goal) = self.shown_big_goal() {
                    self.let_big_goal_go(&goal);
                }
            }
            Act::AddList | Act::AddSubtask | Act::TakeBreak | Act::MoveDown | Act::MoveUp => {
                self.say("This one is reached. w opens it again");
            }
            _ => return false,
        }
        true
    }

    fn has_peaks(&self) -> bool {
        self.0.screen.with(|screen| !screen.data.big_goals.reached().is_empty())
    }

    pub(super) fn show_peaks(&self, is_shown: bool) {
        if is_shown && !self.has_peaks() {
            if !self.choose_what_was_let_go() {
                self.say("No peak is reached yet. D marks a goal reached");
            }
            return;
        }
        self.0.screen.update(|screen| {
            screen.mountains.shows_peaks = is_shown;
            screen.mountains.shown = None;
            screen.chosen.remove(&Page::Goals);
            let shown = screen.big_goals_shown();
            let chosen = if is_shown { shown.last() } else { shown.first() };
            if let Some(goal) = chosen.map(|goal| goal.reference.clone()) {
                screen.choose_row(RowId::BigGoal(goal));
            }
        });
    }

    pub(super) fn wheel_on_mountains(&self, by: isize) -> bool {
        let is_here = self.is_on_mountains() && !self.is_picking();
        if is_here && !self.is_soon_after_a_wheel() {
            self.step_among_big_goals(by);
        }
        is_here
    }

    fn goes_through_the_list(&self) -> bool {
        self.0.screen.with(|screen| screen.mountains.is_a_list.get() && !screen.is_inside_a_big_goal())
    }

    pub(super) fn step_among_big_goals(&self, by: isize) {
        let next = self.0.screen.with(|screen| {
            let goals = screen.big_goals_shown();
            let shown = screen.shown_big_goal()?;
            let at = goals.iter().position(|goal| goal.reference == shown.reference)? as isize;
            let next = at.saturating_add(by).clamp(0, goals.len() as isize - 1);
            Some(RowId::BigGoal(goals[next as usize].reference.clone()))
        });
        self.select(next);
    }

    fn step_inside(&self, goal: &BigGoal, by: isize) {
        let rows: Vec<RowId> = self.0.screen.with(|screen| {
            once(RowId::BigGoal(goal.reference.clone()))
                .chain(screen.rows_inside(goal).into_iter().flatten())
                .collect()
        });
        if rows.len() == 1 {
            self.say("Nothing is inside yet. o adds the next step, A milestones");
            return;
        }
        let at = self.selected().and_then(|id| rows.iter().position(|row| *row == id)).unwrap_or_default();
        let next = at.saturating_add_signed(by).min(rows.len() - 1);
        self.select(rows.into_iter().nth(next));
    }

    fn advance_big_goal(&self, goal: &BigGoal) {
        match goal.way {
            _ if goal.is_at_its_target() && goal.way != Way::Milestones => self.reach(goal),
            _ if goal.state == State::Waiting => self.wait_or_go_on(goal),
            Way::Number => {
                if let Some(measure) = &goal.measure {
                    self.ask_value(measure);
                }
            }
            Way::Money => {
                let from = self.standing();
                self.go(Page::Money);
                let row = goal.accounts.first().map(|name| RowId::Account(name.clone()));
                self.select(row.filter(|id| self.shows(id)));
                self.remember_where_from(from);
            }
            Way::Milestones if goal.next_milestone().is_none() => self.ask_about_the_top(goal),
            Way::Milestones => {
                let next = goal.next_milestone().or(goal.milestones.last());
                self.select(next.map(|next| RowId::Milestone(next.reference.clone())));
                self.say("Space marks a milestone done");
            }
            Way::Open => self.open_capture(Typing::Milestones(goal.reference.clone()), ""),
        }
    }

    fn turn_milestone(&self, reference: &str) {
        let Some((goal, milestone)) = self.0.screen.with(|screen| {
            screen.milestone(reference).map(|(goal, milestone)| (goal.clone(), milestone.clone()))
        }) else {
            return;
        };
        if milestone.is_passed_by_itself {
            self.say(&format!("{} is passed by the number itself", milestone.title));
            return;
        }
        let is_done = !milestone.is_done;
        let left = goal.milestones.len() - goal.milestones_done() - usize::from(is_done);
        let is_the_last = is_done && left == 0 && goal.way == Way::Milestones;
        if self.commit(vec![finish_milestone(&milestone, is_done)]).is_none() {
            return;
        }
        match () {
            () if !is_done => self.say(&format!("Open again: {}. Press u to undo", milestone.title)),
            () if is_the_last => {
                self.say(&format!("{}. Every milestone is done. Press u to undo", milestone.title));
                self.light_the_lamp(&goal);
                self.ask_about_the_top(&goal);
            }
            () => {
                self.say(&format!(
                    "{}. {} to go. Press u to undo",
                    milestone.title,
                    counted(left, "milestone")
                ));
                self.light_the_lamp(&goal);
            }
        }
    }

    fn ask_about_the_top(&self, goal: &BigGoal) {
        let has_some_ahead =
            self.big_goal(&goal.reference).is_some_and(|goal| goal.next_milestone().is_some());
        let not_yet = match has_some_ahead {
            true => Choice::new("Not yet, go on", Pick::Nothing),
            false => Choice::new("Not yet, add another milestone", Pick::Act(Act::AddSubtask)),
        };
        let choices = vec![not_yet, Choice::new("Yes, on the top", Pick::Act(Act::Finish))];
        self.select(Some(RowId::BigGoal(goal.reference.clone())));
        self.choose(&format!("{}: is this the top?", goal.title), Vec::new(), choices, None);
    }

    pub(super) fn reach(&self, goal: &BigGoal) {
        if self.commit(vec![put_in_state(goal, State::Reached, self.today())]).is_some() {
            self.celebrate(&goal.reference);
        }
    }

    fn open_big_goal_again(&self, goal: &BigGoal) {
        if self.commit(vec![put_in_state(goal, State::Active, self.today())]).is_some() {
            self.forget_the_victory(&goal.reference);
            self.select(Some(RowId::BigGoal(goal.reference.clone())));
            self.say(&format!("Open again: {}. Press u to undo", goal.title));
        }
    }

    pub(super) fn wait_or_go_on(&self, goal: &BigGoal) {
        let state = if goal.state == State::Waiting { State::Active } else { State::Waiting };
        if self.commit(vec![put_in_state(goal, state, self.today())]).is_none() {
            return;
        }
        let row = RowId::BigGoal(goal.reference.clone());
        self.select(Some(row).filter(|id| self.is_on_mountains() && self.shows(id)));
        let in_front = self.0.screen.with(|screen| screen.data.big_goals.in_front().count());
        self.say(&match state {
            State::Waiting => {
                let told = self.big_goal(&goal.reference).map(|goal| goal.told_state()).unwrap_or_default();
                format!("{} {told}. Press u to undo", goal.title)
            }
            _ if in_front > MOST_IN_FRONT => crowded(in_front),
            _ => format!("In front again: {}. Press u to undo", goal.title),
        });
    }

    pub(super) fn let_big_goal_go(&self, goal: &BigGoal) {
        if self.commit(vec![put_in_state(goal, State::Dropped, self.today())]).is_some() {
            self.say(&format!(
                "Let go: {}. Its projects and tasks stay. Press u to bring it back",
                goal.title
            ));
        }
    }

    fn order_big_goals(&self, goal: &BigGoal, by: isize) {
        let order = self.0.screen.with(|screen| {
            let own: Vec<&BigGoal> =
                screen.big_goals_shown().into_iter().filter(|other| other.state == goal.state).collect();
            let at = own.iter().position(|other| other.reference == goal.reference)?;
            let target = own.get(at.checked_add_signed(by)?)?;
            let places: Vec<(&str, &str)> =
                own.iter().map(|goal| (goal.reference.as_str(), goal.order.as_str())).collect();
            beside(&places, &goal.reference, &target.reference, by > 0)
        });
        if let Some(order) = order {
            self.commit(vec![Change::set(BIG_GOAL, &goal.reference, fields! { "order": order })]);
        }
    }

    fn order_milestones(&self, goal: &BigGoal, milestone: &str, by: isize) {
        let own = &goal.milestones;
        let target = own.iter().position(|one| one.reference == milestone);
        let target = target.and_then(|at| at.checked_add_signed(by)).and_then(|at| own.get(at));
        let places: Vec<(&str, &str)> =
            own.iter().map(|one| (one.reference.as_str(), one.order.as_str())).collect();
        let order = target.and_then(|target| beside(&places, milestone, &target.reference, by > 0));
        if let Some(order) = order {
            self.commit(vec![Change::set(MILESTONE, milestone, fields! { "order": order })]);
        }
    }

    pub(super) fn start_a_big_step(&self, goal: &BigGoal) {
        self.open_capture(Typing::BigStep(goal.reference.clone()), "");
    }

    pub(super) fn hint_for_a_big_step(&self, goal: &str) -> String {
        let place = self.0.screen.with(|screen| {
            let goal = screen.big_goal(goal)?;
            Some(match goal.project_moved_last(&screen.data.projects) {
                Some(project) => format!("The next step to {}, in {}", goal.title, project.title),
                None => format!("The next step to {0}. Makes the list {0}", goal.title),
            })
        });
        format!("{}. {FOR_SOMETHING_NEW}", place.unwrap_or_default())
    }

    pub(super) fn add_big_step(&self, goal: &str, understood: Option<Capture>, text: &str) {
        let Some(capture) = understood else { return self.add(None, text) };
        let place = self.0.screen.with(|screen| {
            let goal = screen.big_goal(goal)?;
            goal.place_for_a_step(&screen.data.projects, &screen.data.tasks)
        });
        let Some((list, mut changes)) = place else { return self.add(Some(capture), text) };
        let has_a_list = |change: &Change| match change {
            Change::Set { kind, fields, .. } => kind != "entry" || fields.contains_key("list"),
            Change::Drop { .. } => true,
        };
        let goes_elsewhere = capture.changes.iter().all(has_a_list) && !changes.is_empty();
        if goes_elsewhere {
            changes.clear();
        }
        let steps = capture.changes.iter().cloned().map(|mut change| {
            if !has_a_list(&change)
                && let Change::Set { fields, .. } = &mut change
            {
                fields.extend(fields! { "list": list });
            }
            change
        });
        changes.extend(steps);
        if self.commit(changes).is_some() {
            let title = self.big_goal(goal).map(|goal| goal.title).unwrap_or_default();
            self.say(&match goes_elsewhere {
                true => format!("Added, in a list that does not lead to {title}. b there ties it"),
                false => format!("Next step to {title}: {}. Press u to undo", capture.summary),
            });
        }
    }

    pub(super) fn told_milestones(&self, text: &str, goal: &str) -> String {
        let changes = milestones_from_text(text, goal, None, self.today());
        match changes.len() {
            0 => {
                let title = self.big_goal(goal).map(|goal| goal.title).unwrap_or_default();
                format!("Milestones of {title}, several with commas: Bike rented, Route drawn by May 2027")
            }
            1 => format!("1 milestone: {}. Enter adds it", titles_of(&changes)),
            count => format!("{count} milestones: {}. Enter adds them", titles_of(&changes)),
        }
    }

    pub(super) fn add_milestones(&self, goal: &str, text: &str) {
        let last = self.big_goal(goal).and_then(|goal| Some(goal.milestones.last()?.order.clone()));
        let changes = milestones_from_text(text, goal, last.as_deref(), self.today());
        let count = changes.len();
        if count > 0 && self.commit(changes).is_some() {
            self.say(&format!("Added {}. Press u to undo", counted(count, "milestone")));
        }
    }

    pub(super) fn show_project(&self, list: &str) {
        let from = self.standing();
        self.go(Page::Projects);
        self.select(Some(RowId::Project(list.to_owned())).filter(|id| self.shows(id)));
        self.remember_where_from(from);
    }

    fn show_project_that_leads_to(&self, goal: &BigGoal) {
        let list = self.0.screen.with(|screen| {
            let project = goal.project_moved_last(&screen.data.projects)?;
            Some(project.list.clone())
        });
        match list {
            Some(list) => self.show_project(&list),
            None => self.say("No project leads there yet. b ties one, o makes a list"),
        }
    }

    pub(super) fn choose_big_goal_for(&self, tied: &Tying) {
        let tied = tied.clone();
        let (title, choices) = self.0.screen.with(|screen| {
            let goals = &screen.data.big_goals;
            let now = goals.of_tied(tied.as_tied()).map(|goal| goal.reference.clone());
            let choice = |goal: &&BigGoal| {
                Choice::new(&goal.title, Pick::TieTo(Some(goal.reference.clone())))
                    .aside(goal.told_state())
                    .marked("▲", hue_of(screen.palette, goal.hue))
                    .current(now.as_ref() == Some(&goal.reference))
            };
            let mut choices: Vec<Choice> = goals.ahead().iter().map(choice).collect();
            choices.push(Choice::new("A new big goal", Pick::TieToANewOne));
            if now.is_some() {
                choices.push(Choice::new("Leads to none", Pick::TieTo(None)));
            }
            let title = match &tied {
                Tying::List(list) => screen.data.tasks.list(list).map(|list| list.title.clone()),
                Tying::Goal(goal) => screen.goal(goal).map(|goal| goal.title.clone()),
            };
            (title.unwrap_or_default(), choices)
        });
        self.choose(&format!("{title} leads to"), vec![tied.as_tied().reference()], choices, None);
    }

    pub(super) fn tie_what_was_asked(&self, targets: &[String], big_goal: Option<&str>) {
        if let Some(tied) = targets.first().and_then(|target| tying_of(target)) {
            self.tie_to(&tied, big_goal);
        }
    }

    pub(super) fn make_a_big_goal_for(&self, targets: &[String]) {
        *self.0.ties_next.borrow_mut() = targets.first().and_then(|target| tying_of(target));
        self.open_form(BIG_GOAL, None);
    }

    fn tie_to(&self, tied: &Tying, big_goal: Option<&str>) {
        let named = match tied {
            Tying::List(list) => {
                self.0.screen.with(|screen| screen.data.tasks.list(list).map(|list| list.title.clone()))
            }
            Tying::Goal(goal) => {
                self.0.screen.with(|screen| screen.goal(goal).map(|goal| goal.title.clone()))
            }
        };
        let named = named.unwrap_or_default();
        let change = match big_goal {
            Some(goal) => Some(tie(tied.as_tied(), goal)),
            None => untie(&self.0.store.borrow(), tied.as_tied()),
        };
        let Some(change) = change else { return self.say(&format!("{named} leads to no big goal")) };
        if self.commit(vec![change]).is_none() {
            return;
        }
        let title = big_goal.and_then(|goal| self.big_goal(goal)).map(|goal| goal.title);
        self.say(&match title {
            Some(title) => format!("{named} leads to {title}. Press u to undo"),
            None => format!("{named} leads to no big goal now. Press u to undo"),
        });
    }

    pub(super) fn choose_what_leads_to(&self, goal: &str, stand_on: Option<&Pick>) {
        let (title, choices) = self.0.screen.with(|screen| {
            let (data, goals) = (&screen.data, &screen.data.big_goals);
            let choice = |tied: Tying, title: &str, kind: &str| {
                let now = goals.of_tied(tied.as_tied());
                let is_here = now.is_some_and(|now| now.reference == goal);
                let aside = match now.filter(|_| !is_here) {
                    Some(now) => format!("leads to {}", now.title),
                    None => kind.to_owned(),
                };
                Choice::new(title, Pick::TieHere(tied)).aside(aside).current(is_here)
            };
            let projects = data.projects.all.iter();
            let mut choices: Vec<Choice> = projects
                .map(|project| choice(Tying::List(project.list.clone()), &project.title, "project"))
                .collect();
            let lists = data.tasks.lists.iter().filter(|list| data.projects.get(&list.reference).is_none());
            choices
                .extend(lists.map(|list| choice(Tying::List(list.reference.clone()), &list.title, "list")));
            let small = data.today.goals.iter();
            choices.extend(
                small.map(|goal| choice(Tying::Goal(goal.reference.clone()), &goal.title, "small goal")),
            );
            (screen.big_goal(goal).map(|goal| goal.title.clone()).unwrap_or_default(), choices)
        });
        self.choose_what_to_turn(&format!("What leads to {title}"), choices, stand_on);
        let make: Maker = Box::new(|typed| {
            let title = capitalized(typed);
            let label = format!("Make the project {title}");
            vec![Choice::new(label, Pick::TieANewProject(title)).aside("new")]
        });
        self.make_in_chooser(make);
        self.aim_the_chooser_at(goal);
    }

    pub(super) fn tie_a_new_project(&self, title: &str, targets: &[String]) {
        let Some(goal) = targets.first() else { return };
        let made = self.0.screen.with(|screen| {
            capture::parse(&format!("project {title}"), screen.data.today.day, &screen.data.known)
        });
        let changes = made.map(|made| made.changes).unwrap_or_default();
        let list = changes.iter().find_map(|change| match change {
            Change::Set { kind, reference, .. } if kind == "list" => reference.clone(),
            _ => None,
        });
        let Some(list) = list else {
            return self.complain("A project needs a name with letters, like Website");
        };
        let tied = tie(Tied::List(&list), goal);
        if self.commit(changes.into_iter().chain(once(tied)).collect()).is_some() {
            let to = self.big_goal(goal).map(|goal| goal.title).unwrap_or_default();
            self.say(&format!("New project {title} leads to {to}. Press u to undo"));
        }
    }

    pub(super) fn choose_what_was_let_go(&self) -> bool {
        let choices: Vec<Choice> = self.0.screen.with(|screen| {
            let choice = |gone: &LetGo| {
                let day = gone.since.map(|day| day.strftime("let go on %-d %b %Y").to_string());
                Choice::new(&gone.title, Pick::TakeUpAgain(gone.reference.clone()))
                    .aside(day.unwrap_or_default())
            };
            screen.data.big_goals.let_go.iter().map(choice).collect()
        });
        let has_some = !choices.is_empty();
        if has_some {
            self.choose("Take up again", Vec::new(), choices, None);
        }
        has_some
    }

    pub(super) fn is_let_go(&self, goal: &str) -> bool {
        self.0.screen.with(|screen| screen.data.big_goals.let_go.iter().any(|gone| gone.reference == goal))
    }

    pub(super) fn choose_what_was_let_go_from(&self, goal: &str) {
        self.choose_what_was_let_go();
        self.stand_in_chooser(&Pick::TakeUpAgain(goal.to_owned()));
    }

    pub(super) fn take_up_again(&self, goal: &str) {
        let change = self.0.screen.with(|screen| {
            screen.data.big_goals.let_go.iter().find(|gone| gone.reference == goal).map(take_up_again)
        });
        if let Some(change) = change
            && self.commit(vec![change]).is_some()
        {
            self.go(Page::Goals);
            self.show_goals_view(GoalsView::Mountains);
            self.select(Some(RowId::BigGoal(goal.to_owned())));
            let title = self.big_goal(goal).map(|goal| goal.title).unwrap_or_default();
            self.say(&format!("In front of you again: {title}. Press u to undo"));
        }
    }

    pub(super) fn turn_a_tie(&self, tied: &Tying, targets: &[String]) {
        let Some(goal) = targets.first() else { return };
        let is_here = self.0.screen.with(|screen| {
            screen.data.big_goals.of_tied(tied.as_tied()).is_some_and(|now| now.reference == *goal)
        });
        self.tie_to(tied, (!is_here).then_some(goal));
        self.choose_what_leads_to(goal, Some(&Pick::TieHere(tied.clone())));
    }

    pub(super) fn tie_asked_for(&self, big_goal: &str) -> Option<Change> {
        self.0.ties_next.borrow().as_ref().map(|tied| tie(tied.as_tied(), big_goal))
    }

    pub(super) fn welcome_big_goal(&self, reference: &str) {
        self.select(Some(RowId::BigGoal(reference.to_owned())).filter(|id| self.shows(id)));
        let Some(goal) = self.big_goal(reference) else { return };
        let in_front = self.0.screen.with(|screen| screen.data.big_goals.in_front().count());
        self.say(&match in_front > MOST_IN_FRONT {
            true => crowded(in_front),
            false => format!("{} is in front of you. o adds the first step", goal.title),
        });
        let has_several = self.0.screen.with(|screen| screen.data.known.savings_in(&goal.unit).count() > 1);
        if goal.private() == Some(Private::Money) && goal.accounts.is_empty() && has_several {
            self.choose_accounts_for(reference, None);
        }
    }

    pub(super) fn choose_accounts_for(&self, goal: &str, stand_on: Option<&Pick>) {
        let Some(goal) = self.big_goal(goal) else { return };
        let choices: Vec<Choice> = self.0.screen.with(|screen| {
            let savings = screen.data.known.savings_in(&goal.unit);
            let choice = |account: &life_core::capture::KnownAccount| {
                Choice::new(&account.title, Pick::CountAccount(account.name.clone()))
                    .aside(value_text(account.balance, &account.currency))
                    .current(goal.accounts.contains(&account.name))
            };
            savings.map(choice).collect()
        });
        self.choose_what_to_turn(&format!("Which accounts count for {}?", goal.title), choices, stand_on);
        self.aim_the_chooser_at(&goal.reference);
    }

    pub(super) fn turn_an_account(&self, account: &str, targets: &[String]) {
        let Some(goal) = targets.first().and_then(|goal| self.big_goal(goal)) else { return };
        let mut accounts = goal.accounts.clone();
        if accounts.iter().any(|own| own == account) {
            accounts.retain(|own| own != account);
        } else {
            accounts.push(account.to_owned());
        }
        let nothing = Value::Null;
        let measure = || self.0.screen.with(|screen| screen.data.known.free_measure(&goal.title, &goal.unit));
        let fields = match accounts.is_empty() {
            true => fields! { "accounts": nothing, "measure": measure() },
            false => fields! { "accounts": accounts, "measure": nothing },
        };
        self.commit(vec![Change::set(BIG_GOAL, &goal.reference, fields)]);
        self.choose_accounts_for(&goal.reference, Some(&Pick::CountAccount(account.to_owned())));
    }

    fn open_links_of(&self, owner: &LinkFor) {
        let links = self.0.screen.with(|screen| screen.data.links.on(owner.owner()).to_vec());
        match links.as_slice() {
            [] => self.open_capture(Typing::Link(owner.clone()), ""),
            [only] => self.open_address(&only.url),
            _ => self.choose_link(),
        }
    }

    pub(super) fn choose_link(&self) {
        let owner = self.0.screen.with(|screen| screen.owner_of_links().map(LinkFor::of));
        let Some(owner) = owner else { return self.say("Choose a project or a big goal first") };
        let links = self.0.screen.with(|screen| screen.data.links.on(owner.owner()).to_vec());
        let mut choices: Vec<Choice> = links
            .iter()
            .map(|link| Choice::new(link.told(), Pick::OpenLink(link.url.clone())).aside("open"))
            .collect();
        if links.len() < MOST_LINKS {
            choices.push(Choice::new("Add a link", Pick::AddLink));
        }
        let drop = |link: &link::Link| {
            Choice::new(format!("Take away {}", link.label()), Pick::DropLink(link.reference.clone()))
        };
        choices.extend(links.iter().map(drop));
        self.choose("Links", Vec::new(), choices, None);
    }

    pub(super) fn add_a_link(&self, text: &str) -> bool {
        let owner = self.0.screen.with(|screen| screen.owner_of_links().map(LinkFor::of));
        owner.inspect(|owner| self.open_capture(Typing::Link((*owner).clone()), text)).is_some()
    }

    pub(super) fn save_link(&self, owner: &LinkFor, text: &str) {
        let changes = link::add(&self.0.store.borrow(), owner.owner(), text);
        match changes {
            Err(problem) => {
                self.0.is_unsaved.set(true);
                self.complain(&format!("Not saved. {problem}"));
            }
            Ok(changes) if changes.is_empty() => self.say("This link is kept already"),
            Ok(changes) => {
                if self.commit(changes).is_some() {
                    self.say("Link kept. gx opens it, u takes it back");
                }
            }
        }
    }

    pub(super) fn drop_link(&self, reference: &str) {
        if self.commit(vec![Change::drop(LINK, reference)]).is_some() {
            self.say("Link taken away. Press u to undo");
        }
    }

    pub(super) fn open_address(&self, address: &str) {
        if !link::is_web_address(address) {
            self.say(ADDRESS_WANTED);
            return;
        }
        match (self.0.options.open_link)(address) {
            Ok(()) => self.say(&format!("Opened {address}")),
            Err(error) => self.complain(&format!("Could not open the link: {error}")),
        }
    }

    pub(super) fn do_on_big_goal(&self, what: OnBigGoal, goal: &str) {
        let row = RowId::BigGoal(goal.to_owned());
        match what {
            OnBigGoal::Do(act) => {
                if !self.0.screen.with(|screen| {
                    screen.is_on_mountains()
                        && screen.shown_big_goal().is_some_and(|shown| shown.reference == goal)
                }) {
                    self.select(Some(row));
                }
                self.perform(act);
            }
            OnBigGoal::Milestone(milestone) => {
                self.select(Some(RowId::Milestone(milestone.clone())));
                self.turn_milestone(&milestone);
            }
            OnBigGoal::OpenLink(address) => self.open_address(&address),
            OnBigGoal::There(act) => {
                self.answer_about(goal, act);
            }
            OnBigGoal::Look => {
                let from = self.standing();
                self.go(Page::Goals);
                self.select(Some(row));
                self.remember_where_from(from);
            }
            OnBigGoal::OnClimber => {
                self.select(Some(row));
                self.greet(goal);
            }
        }
    }
}

fn titles_of(changes: &[Change]) -> String {
    let title = |change: &Change| match change {
        Change::Set { fields, .. } => fields.get("title")?.as_str().map(str::to_owned),
        Change::Drop { .. } => None,
    };
    changes.iter().filter_map(title).collect::<Vec<_>>().join(" · ")
}

fn crowded(in_front: usize) -> String {
    format!("{in_front} in front. Could one of them wait? w lets it")
}

fn tying_of(target: &str) -> Option<Tying> {
    let (kind, reference) = target.split_once('/')?;
    match kind {
        "list" => Some(Tying::List(reference.to_owned())),
        "goal" => Some(Tying::Goal(reference.to_owned())),
        _ => None,
    }
}
