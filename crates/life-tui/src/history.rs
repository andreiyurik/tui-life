use crate::bookcase::RackType;
use crate::calendar::AGENDA_PERIOD;
use crate::focus::{FocusView, Sorting, Split};
use crate::habits::Shelf;
use crate::lanes::ShelvesPlace;
use crate::list::{ListPlace, Scrolled};
use crate::page::Page;
use crate::screen::{RowId, Screen};
use crate::tasks::{Column, Scroll};
use jiff::civil::Date;
use life_core::filter::Filter;
use life_core::focus::Period;
use life_core::project::Stage;
use life_core::series::days_between;
use life_core::views::{CalendarView, GoalsView, ProjectsView, TasksView};
use std::collections::BTreeMap;

const MOST_STEPS: usize = 200;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Back,
    Forward,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Days {
    first: Date,
    count: i64,
    a_turn: i64,
}

impl Days {
    fn new(first: Date, count: i64) -> Self {
        Self { first, count, a_turn: (count + 1) / 2 }
    }

    fn holds(self, day: Date) -> bool {
        (0..self.count).contains(&days_between(self.first, day))
    }

    fn is_far_from(self, other: Self) -> bool {
        days_between(self.first, other.first).abs() >= self.a_turn.min(other.a_turn)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct TasksPlace {
    which: Filter,
    view: TasksView,
    column: Column,
    list_at: RowId,
    task_at: Option<RowId>,
    detail_at: RowId,
    scrolls: [Scroll; 3],
    shelves: ShelvesPlace,
    day: Date,
    last_day: Date,
    first: Option<Date>,
    waiting: Scroll,
    shown: Option<Days>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CalendarPlace {
    chosen_view: Option<CalendarView>,
    view: CalendarView,
    shown_view: CalendarView,
    came_from: Option<CalendarView>,
    day: Date,
    first: Date,
    minute: Option<u32>,
    length: Option<u32>,
    thing: Option<RowId>,
    column: Column,
    beside: Column,
    is_open: bool,
    is_night_open: bool,
    detail_at: RowId,
    waiting_at: Option<RowId>,
    scrolls: [Scroll; 3],
    shown: Days,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FocusPlace {
    pub view: FocusView,
    pub is_from_timer: bool,
    period: Period,
    day: Date,
    split: Split,
    sorting: Sorting,
    record: Option<RowId>,
    chosen: Option<RowId>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ProjectsPlace {
    pub view: ProjectsView,
    project: Option<RowId>,
    is_large: bool,
    preview_at: (usize, usize),
    is_reading: bool,
    brief_at: i32,
    shows_older: bool,
    shelves: ShelvesPlace<Stage>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct GoalsPlace {
    view: GoalsView,
    month: Option<Date>,
    open_shelves: Vec<Shelf>,
    shown: Option<String>,
    big_goal: Option<String>,
    shows_peaks: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Spot {
    Focus(FocusPlace),
    Tasks(Box<TasksPlace>),
    Calendar(Box<CalendarPlace>),
    Journal(Option<Date>),
    Goals(GoalsPlace),
    Money { month: Option<Date>, category: Option<String>, shows_worth: bool, shows_year: bool },
    Projects(Box<ProjectsPlace>),
    Review { week: Date, question: Option<usize> },
    Library { first_piles: [usize; RackType::COUNT], first_rack: usize },
    Health { is_shape: bool },
    Plain,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub page: Page,
    pub spot: Spot,
    pub opened_from: Option<(Page, RowId)>,
    chosen: Option<RowId>,
    scrolled: BTreeMap<ListPlace, Scrolled>,
    shows_only_details: bool,
}

impl CalendarPlace {
    fn has_the_period_of(&self, other: &Self) -> bool {
        if self.shown_view == other.shown_view {
            return !self.shown.is_far_from(other.shown);
        }
        self.shown.holds(other.day) || other.shown.holds(self.day)
    }

    fn has_the_view_of(&self, other: &Self) -> bool {
        let is_usual = self.chosen_view.is_none() && other.chosen_view.is_none();
        is_usual || self.view == other.view
    }
}

impl Place {
    fn is_the_same_view(&self, other: &Self) -> bool {
        let is_same = match (&self.spot, &other.spot) {
            (Spot::Focus(one), Spot::Focus(two)) => one.view == two.view,
            (Spot::Focus(_), _) | (_, Spot::Focus(_)) => false,
            (Spot::Tasks(one), Spot::Tasks(two)) => {
                let is_among_lists = one.column == Column::Lists && two.column == Column::Lists;
                is_among_lists || (one.which == two.which && one.view == two.view)
            }
            (Spot::Calendar(one), Spot::Calendar(two)) => one.has_the_view_of(two),
            (
                Spot::Money { shows_worth: one, shows_year: year, .. },
                Spot::Money { shows_worth: two, shows_year: other_year, .. },
            ) => (one, year) == (two, other_year),
            (Spot::Projects(one), Spot::Projects(two)) => {
                (one.view, one.is_large, one.is_reading) == (two.view, two.is_large, two.is_reading)
            }
            _ => true,
        };
        self.page == other.page && is_same
    }

    fn is_the_same_period(&self, other: &Self) -> bool {
        match (&self.spot, &other.spot) {
            (Spot::Focus(one), Spot::Focus(two)) => (one.period, one.day) == (two.period, two.day),
            (Spot::Tasks(one), Spot::Tasks(two)) => {
                let is_far = one.shown.zip(two.shown).is_some_and(|(one, two)| {
                    let is_as_long = one.count == two.count;
                    is_as_long && one.is_far_from(two)
                });
                one.which == two.which && !is_far
            }
            (Spot::Calendar(one), Spot::Calendar(two)) => one.has_the_period_of(two),
            (Spot::Journal(one), Spot::Journal(two)) => one == two,
            (Spot::Goals(one), Spot::Goals(two)) => {
                (one.month, one.view, one.shows_peaks) == (two.month, two.view, two.shows_peaks)
            }
            (Spot::Money { month: one, .. }, Spot::Money { month: two, .. }) => one == two,
            (Spot::Review { week: one, .. }, Spot::Review { week: two, .. }) => one == two,
            _ => true,
        }
    }

    fn stands_on_the_same(&self, other: &Self) -> bool {
        let is_same_line = match (&self.spot, &other.spot) {
            (Spot::Tasks(one), Spot::Tasks(two)) => {
                (&one.task_at, one.day, one.first) == (&two.task_at, two.day, two.first)
            }
            (Spot::Calendar(one), Spot::Calendar(two)) => (one.day, &one.thing) == (two.day, &two.thing),
            (Spot::Focus(one), Spot::Focus(two)) => one.record == two.record,
            (Spot::Projects(one), Spot::Projects(two)) => one.project == two.project,
            _ => true,
        };
        is_same_line && self.chosen == other.chosen
    }

    fn looks_like(&self, other: &Self) -> bool {
        let is_the_same_task = match (&self.spot, &other.spot) {
            (Spot::Tasks(one), Spot::Tasks(two)) => {
                (&one.which, &one.task_at, &one.detail_at) == (&two.which, &two.task_at, &two.detail_at)
            }
            _ => false,
        };
        is_the_same_task && self.shows_only_details && other.shows_only_details
    }

    fn is_the_same(&self, other: &Self) -> bool {
        self.is_the_same_view(other) && self.is_the_same_period(other)
    }
}

struct Turning {
    from: Place,
    is_a_step: bool,
}

#[derive(Default)]
pub struct History {
    before: Vec<Place>,
    after: Vec<Place>,
    here: Option<Place>,
    turning: Option<Turning>,
    is_a_turn: bool,
    is_jump: bool,
    is_return: bool,
}

impl History {
    pub fn turns(&mut self) {
        self.is_a_turn = true;
    }

    pub fn jumps(&mut self) {
        self.is_jump = true;
    }

    pub fn returns(&mut self) {
        self.is_return = true;
    }

    pub fn note(&mut self, now: Place) {
        let is_a_turn = std::mem::take(&mut self.is_a_turn);
        let is_jump = std::mem::take(&mut self.is_jump);
        let is_return = std::mem::take(&mut self.is_return);
        let Some(here) = self.here.replace(now.clone()) else { return };
        if is_a_turn && !is_jump && now.is_the_same_view(&here) {
            self.go_on_turning(here, &now);
            return;
        }
        self.turning = None;
        let has_moved = !now.is_the_same(&here) || (is_jump && !now.stands_on_the_same(&here));
        if !has_moved {
            return;
        }
        if is_return && self.before.last().is_some_and(|last| last.is_the_same(&now)) {
            self.before.pop();
            self.after.push(here);
            return;
        }
        self.leave(here);
    }

    fn go_on_turning(&mut self, here: Place, now: &Place) {
        let mut turning = self.turning.take().unwrap_or(Turning { from: here.clone(), is_a_step: false });
        if !turning.is_a_step {
            let left = [here, turning.from.clone()].into_iter().find(|left| !now.is_the_same_period(left));
            turning.is_a_step = left.is_some();
            left.into_iter().for_each(|left| self.leave(left));
        }
        self.turning = Some(turning);
    }

    fn leave(&mut self, place: Place) {
        self.after.clear();
        self.before.push(place);
        if self.before.len() > MOST_STEPS {
            self.before.remove(0);
        }
    }

    pub fn next(&mut self, turn: Turn) -> Option<Place> {
        match turn {
            Turn::Back => self.before.pop(),
            Turn::Forward => self.after.pop(),
        }
    }

    pub fn arrive(&mut self, turn: Turn, now: Place) -> bool {
        let is_the_same =
            self.here.as_ref().is_some_and(|here| here.is_the_same(&now) && here.stands_on_the_same(&now));
        if is_the_same {
            return false;
        }
        let shows = !self.here.as_ref().is_some_and(|here| here.looks_like(&now));
        let left = self.here.replace(now);
        match turn {
            Turn::Back => self.after.extend(left),
            Turn::Forward => self.before.extend(left),
        }
        self.turning = None;
        shows
    }
}

impl Screen {
    pub fn place_now(
        &self,
        journal_day: Option<Date>,
        opened_from: Option<(Page, RowId)>,
        shows_only_details: bool,
    ) -> Place {
        Place {
            page: self.page,
            spot: self.spot(journal_day),
            opened_from,
            chosen: self.chosen.get(&self.page).cloned(),
            scrolled: self.scrolled.borrow().clone(),
            shows_only_details,
        }
    }

    fn spot(&self, journal_day: Option<Date>) -> Spot {
        if self.is_focused {
            let focus = &self.focus;
            return Spot::Focus(FocusPlace {
                view: focus.view,
                is_from_timer: focus.is_from_timer,
                period: focus.period,
                day: focus.day,
                split: focus.split,
                sorting: focus.sorting,
                record: focus.record.clone(),
                chosen: focus.chosen.clone(),
            });
        }
        match self.page {
            Page::Tasks => Spot::Tasks(Box::new(self.spot_on_tasks())),
            Page::Calendar => Spot::Calendar(Box::new(self.spot_on_calendar())),
            Page::Journal => Spot::Journal(journal_day),
            Page::Goals => Spot::Goals(GoalsPlace {
                view: self.goals_view(),
                big_goal: self.mountains.shown.clone(),
                shows_peaks: self.mountains.shows_peaks,
                month: self.habits.month,
                open_shelves: self.habits.open_shelves.clone(),
                shown: self.goals.shown.clone(),
            }),
            Page::Money => Spot::Money {
                month: self.money.month,
                category: self.money.category.clone(),
                shows_worth: self.money.shows_worth,
                shows_year: self.money.shows_year,
            },
            Page::Projects => Spot::Projects(Box::new(ProjectsPlace {
                view: self.tasks.views.projects(),
                project: self.chosen_row(),
                is_large: self.projects.is_large,
                preview_at: self.projects.scrolled,
                is_reading: self.board.is_reading,
                brief_at: self.board.scrolled.get(),
                shows_older: self.board.shows_older,
                shelves: self.board.shelves.place(),
            })),
            Page::Review => Spot::Review { week: self.shown_week(), question: self.review.question },
            Page::Library => {
                let (first_piles, first_rack) = self.library.scrolled();
                Spot::Library { first_piles, first_rack }
            }
            Page::Health => Spot::Health { is_shape: self.health.is_shape },
            Page::Cockpit => Spot::Plain,
        }
    }

    fn spot_on_tasks(&self) -> TasksPlace {
        let tasks = &self.tasks;
        let timeline = &tasks.timeline;
        let window = timeline.window();
        let shown = Days::new(window.first, window.days());
        TasksPlace {
            which: tasks.which.clone(),
            view: tasks.view(),
            column: tasks.column,
            list_at: tasks.list_at.clone(),
            task_at: tasks.task_at.clone(),
            detail_at: tasks.detail_at.clone(),
            scrolls: tasks.scrolls.each_ref().map(std::cell::Cell::get),
            shelves: tasks.shelves.place(),
            day: timeline.day,
            last_day: timeline.last_day,
            first: timeline.first.get(),
            waiting: timeline.waiting.get(),
            shown: (tasks.view() == TasksView::Timeline).then_some(shown),
        }
    }

    fn spot_on_calendar(&self) -> CalendarPlace {
        let page = &self.calendar;
        let days = page.visible_days();
        let chosen_view = self.tasks.views.calendar().view;
        let mut shown = Days::new(days.first().copied().unwrap_or(page.day), days.len() as i64);
        if page.view() == CalendarView::Agenda {
            shown.a_turn = AGENDA_PERIOD;
        }
        CalendarPlace {
            chosen_view,
            view: chosen_view.unwrap_or(page.view()),
            shown_view: page.view(),
            came_from: page.came_from,
            day: page.day,
            first: page.first,
            minute: page.minute,
            length: page.length,
            thing: page.thing.clone(),
            column: page.column,
            beside: page.beside,
            is_open: page.is_open,
            is_night_open: page.is_night_open,
            detail_at: page.detail_at.clone(),
            waiting_at: page.waiting_at.clone(),
            scrolls: page.scrolls.each_ref().map(std::cell::Cell::get),
            shown,
        }
    }

    pub fn stand_again(&mut self, place: &Place) {
        match &place.spot {
            Spot::Tasks(spot) => self.stand_on_tasks(spot),
            Spot::Calendar(spot) => self.stand_on_calendar(spot),
            Spot::Focus(spot) => self.stand_in_focus(spot),
            Spot::Projects(spot) => self.stand_on_projects(spot, place.chosen.as_ref()),
            Spot::Goals(GoalsPlace { view, month, open_shelves, shown, big_goal, shows_peaks }) => {
                self.turn_goals(*view);
                self.mountains.shown.clone_from(big_goal);
                self.mountains.shows_peaks = *shows_peaks;
                self.habits.month = *month;
                self.habits.open_shelves.clone_from(open_shelves);
                self.goals.shown = shown.clone().filter(|goal| self.goal(goal).is_some());
                self.choose_again(place.chosen.as_ref());
            }
            Spot::Money { month, category, shows_worth, shows_year } => {
                self.money.shows_year = *shows_year;
                self.money.month = *month;
                self.money.category.clone_from(category);
                self.choose_again(place.chosen.as_ref());
                self.money.shows_worth = *shows_worth;
            }
            Spot::Review { week, question } => {
                self.choose_row(RowId::Review(*week));
                self.review.question = *question;
            }
            Spot::Library { first_piles, first_rack } => {
                self.choose_again(place.chosen.as_ref());
                self.library.scroll_to(*first_piles, *first_rack);
            }
            Spot::Health { is_shape } => {
                self.health.is_shape = *is_shape;
                self.choose_again(place.chosen.as_ref());
            }
            Spot::Journal(_) | Spot::Plain => self.choose_again(place.chosen.as_ref()),
        }
        self.scrolled.borrow_mut().clone_from(&place.scrolled);
    }

    fn choose_again(&mut self, chosen: Option<&RowId>) {
        let is_there = |id: &&RowId| self.shows(id);
        match chosen.filter(is_there).cloned() {
            Some(chosen) => {
                self.chosen.insert(self.page, chosen);
            }
            None => {
                self.chosen.remove(&self.page);
                self.choose_something();
            }
        }
    }

    fn stand_on_tasks(&mut self, spot: &TasksPlace) {
        let Self { tasks, data, .. } = self;
        if tasks.is_stale() {
            tasks.learn(data);
        }
        if !spot.which.is_there(&data.tasks) {
            self.choose_a_detail();
            return;
        }
        tasks.show(spot.which.clone(), data);
        if tasks.view() != spot.view {
            let has_room_to_plan = tasks.timeline.has_room_to_plan.get();
            tasks.turn_to(spot.view, has_room_to_plan, data);
        }
        if tasks.lists.iter().any(|row| row.id().as_ref() == Some(&spot.list_at)) {
            tasks.list_at.clone_from(&spot.list_at);
        }
        tasks.timeline.stand_on(spot.day, spot.last_day);
        tasks.timeline.first.set(spot.first);
        let is_there = |id: &RowId| tasks.rows.iter().any(|row| row.is(id));
        let has_its_task = spot.task_at.as_ref().is_none_or(is_there);
        if has_its_task && spot.task_at.is_some() {
            tasks.task_at.clone_from(&spot.task_at);
        }
        tasks.detail_at.clone_from(&spot.detail_at);
        let column = if has_its_task || spot.column == Column::Lists { spot.column } else { Column::Tasks };
        tasks.enter(column);
        if has_its_task {
            tasks.shelves.stand_at(&spot.shelves);
            tasks.timeline.waiting.set(spot.waiting);
            for (own, scroll) in tasks.scrolls.iter().zip(spot.scrolls) {
                own.set(scroll);
            }
        }
        self.choose_a_detail();
    }

    pub fn turn_calendar(&mut self, spot: &CalendarPlace) {
        let now = self.tasks.views.calendar().view.unwrap_or(self.calendar.view());
        if now != spot.view {
            self.tasks.views.calendar_mut().view = Some(spot.view);
            self.show_view(spot.view);
        }
    }

    fn stand_on_calendar(&mut self, spot: &CalendarPlace) {
        let page = &mut self.calendar;
        page.came_from = spot.came_from;
        page.day = spot.day;
        page.first = spot.first;
        page.minute = spot.minute;
        page.length = spot.length;
        page.thing.clone_from(&spot.thing);
        page.is_night_open = spot.is_night_open;
        page.beside = spot.beside;
        page.column = spot.column;
        page.is_open = spot.is_open;
        page.detail_at.clone_from(&spot.detail_at);
        page.waiting_at.clone_from(&spot.waiting_at);
        page.is_fresh.set(false);
        for (own, scroll) in page.scrolls.iter().zip(spot.scrolls) {
            own.set(scroll);
        }
        self.learn_calendar();
        self.choose_a_detail();
    }

    fn stand_in_focus(&mut self, spot: &FocusPlace) {
        let focus = &mut self.focus;
        focus.period = spot.period;
        focus.day = spot.day;
        focus.split = spot.split;
        focus.sorting = spot.sorting;
        focus.is_from_timer = spot.is_from_timer;
        focus.record.clone_from(&spot.record);
        if spot.view == FocusView::Timer && !focus.stage().holds_its_task() {
            focus.chosen.clone_from(&spot.chosen);
            self.settle_focus();
        }
        self.choose_something();
    }

    fn stand_on_projects(&mut self, spot: &ProjectsPlace, chosen: Option<&RowId>) {
        let is_there = |screen: &Self, id: &&RowId| screen.rows().contains(id);
        self.board.shows_older = spot.shows_older;
        let project = spot.project.as_ref().filter(|id| is_there(self, id)).cloned();
        let is_known = project.is_some();
        match project {
            Some(project) => self.choose_row(project),
            None => self.choose_something(),
        }
        if let Some(chosen) = chosen.filter(|id| is_known && is_there(self, id)).cloned() {
            self.choose_row(chosen);
        }
        self.board.is_reading = spot.is_reading && is_known;
        self.projects.look_closer(spot.is_large && is_known);
        if is_known {
            self.board.scrolled.set(spot.brief_at);
            self.board.shelves.stand_at(&spot.shelves);
            self.projects.scrolled = spot.preview_at;
        }
    }
}
