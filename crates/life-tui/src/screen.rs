use crate::alarm;
use crate::birth::{Birth, OnBirth};
use crate::board::{BoardPage, OnBoard};
use crate::body::{Asks, GARMIN, HealthPage, Place as BodyPlace, Typed};
use crate::bookcase::{LibraryPage, OnLibrary, Thought};
use crate::calendar::{CalendarPage, Draft, Way};
use crate::canvas::{Area, Canvas, Ink};
use crate::cockpit::{Closing, CockpitPage, OnCockpit};
use crate::consent::{self, Asking, Consent, Waits};
use crate::desk::OnDesk;
use crate::details::{self, Detail, Room};
use crate::focus::{FocusPage, Stage};
use crate::goals::{GoalsPage, OnGoal};
use crate::habits::{HabitsPart, OnHabit, Shelf};
use crate::key_row::How;
use crate::keys::{Act, HelpLine, WIDTH_OF_HELP, WIDTH_OF_KEYS, Where, act_of_words, help_lines, keys_shown};
use crate::list::{ListPlace, Scrolled, nested};
use crate::mountains::{MountainsPage, OnBigGoal};
use crate::page::Page;
use crate::pages;
use crate::panel::card;
use crate::pixels::Squares;
use crate::projects::ProjectsPage;
use crate::reminder::{self, Answer, Reminding};
use crate::river::{MoneyPage, OnMoney};
use crate::said;
use crate::sign_picker::SignPicker;
use crate::tasks::{Carried, Column, Scroll, Spot, TasksPage};
use crate::theme::Palette;
use crate::timegrid::Place;
use crate::weeks::{OnReview, ReviewPage};
use jiff::ToSpan;
use jiff::civil::{Date, DateTime};
use life_core::Snapshot;
use life_core::arrange::GroupKey;
use life_core::calendar::day_to_go;
use life_core::capture::RECIPES;
use life_core::countdown::Countdown;
use life_core::files::{FileType, name_of};
use life_core::filter::Filter;
use life_core::focus::Period;
use life_core::goal::GoalNow;
use life_core::habit::{HabitState, PartOfDay};
use life_core::health::Alarm;
use life_core::health::MeasureNow;
use life_core::library::{Item, ItemState};
use life_core::money::{Bill, Transaction};
use life_core::need::NeedType;
use life_core::today::{Entry, EntryState, EntryType, HabitToday};
use life_core::views::{CalendarView, GoalsView, TasksView, Views};
use opentui::prelude::{Component, Painter};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;

const SHORTEST_SAID: i32 = 16;
const ROOM_FOR_STOPS: i32 = 40;
const FOR_ALL_KEYS: &str = "?";
const TO_FIND: &str = "/";
const KEY_OF_WAITING: &str = "ga";
pub const LOOK: &str = "look";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowId {
    Calendar,
    Entry(String),
    Leftover(String),
    Candidate(String),
    Habit(String),
    HabitDay(String, Date),
    Countdown(String),
    Shelf(Shelf),
    Waiting,
    Need(NeedType, String),
    Goal(String),
    BigGoal(String),
    Milestone(String),
    Measure(String),
    MeasureDay(String, Date),
    Account(String),
    Bill(String),
    Budget(String),
    Transaction(String),
    Item(String),
    Review(Date),
    Session(String),
    List(Filter),
    Folder(String),
    Group(GroupKey),
    Detail(Detail),
    Project(String),
    Attachment(String),
    File(PathBuf),
    MoreFiles(FileType),
    Collection(FileType),
}

#[derive(Clone, Copy)]
pub enum DayRow<'a> {
    Entry(&'a Entry),
    Leftover(&'a Entry),
    Habit(&'a HabitToday),
}

impl<'a> DayRow<'a> {
    pub fn title(self) -> &'a str {
        match self {
            Self::Entry(entry) | Self::Leftover(entry) => &entry.text,
            Self::Habit(habit) => &habit.title,
        }
    }

    pub fn is_open(self) -> bool {
        match self {
            Self::Entry(entry) => entry.state == EntryState::Open && entry.entry_type != EntryType::Note,
            Self::Leftover(_) => true,
            Self::Habit(habit) => !habit.done_today,
        }
    }
}

struct LeftoverGone {
    reference: String,
    others: Vec<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cover {
    Nothing,
    Line,
    Window,
}

pub const LEAST_FOR_A_SIGN: i32 = 60;
const LIGHT_OF_A_CHANGE: f32 = 0.16;
const KEY_OF_THE_WINDOW: &str = " Ctrl+L ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sign {
    pub text: String,
    pub how: How,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Message {
    pub text: String,
    pub is_problem: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hit {
    Row(RowId),
    Page(Page),
    Day(Date),
    Thing(RowId, Date),
    Edge(String, Date),
    Place(Place),
    More(Date),
    View(CalendarView),
    TasksView(TasksView),
    FirstDay(String),
    LastDay(String),
    Side(isize),
    AddTo(GroupKey),
    AddHere,
    NewSection,
    Rules(GroupKey),
    Period(i32),
    Month(i32),
    Today,
    Calendar,
    Act(Act),
    Key(Act),
    Turn(ListPlace, i32),
    List(ListPlace),
    Answer(Answer),
    Alarm(bool),
    Consent(Consent),
    Column(Column),
    Box(String),
    OnHabit(OnHabit, RowId),
    Habits,
    HabitMonth(i32),
    Fold(String),
    Chip(Detail),
    Drop(Spot),
    Timer,
    Sun,
    Statistics(Period, Date),
    FocusTime,
    ShowOnGoals(RowId),
    ShowTasks(Filter),
    Hours(i32),
    ShowTask(String),
    Library(OnLibrary),
    OnGoal(OnGoal, String),
    OnBigGoal(OnBigGoal, String),
    OnBirth(OnBirth),
    Sign(usize),
    GoalsView(GoalsView),
    OnCockpit(OnCockpit),
    OnReview(OnReview),
    OnMoney(OnMoney),
    OnDesk(OnDesk),
    OnBoard(OnBoard),
    Ask(Typed),
    Nothing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picker {
    pub references: Vec<String>,
    pub title: String,
    pub day: Date,
    pub repeats: bool,
    pub is_about_a_project: bool,
    pub typed: String,
    pub earlier: Option<(char, Date)>,
    pub is_refused: bool,
    pub is_asked_to_stay: bool,
}

impl Picker {
    pub fn day_typed(&self, today: Date) -> Option<Date> {
        let day = day_to_go(&self.typed, today, today)?;
        let is_a_number = self.typed.trim().parse::<u8>().is_ok();
        Some(if is_a_number && day < today { day.saturating_add(1.month()) } else { day })
    }

    pub fn is_understood(&self, today: Date) -> bool {
        self.typed.trim().is_empty() || self.day_typed(today).is_some()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drag {
    pub reference: String,
    pub title: String,
}

pub struct Screen {
    pub data: Snapshot,
    pub page: Page,
    pub is_focused: bool,
    pub palette: Palette,
    pub now: DateTime,
    pub reveal: f32,
    pub sweep: Option<(RowId, f32)>,
    pub help: bool,
    pub hears_voxtype: bool,
    pub message: Option<Message>,
    pub is_line_below: bool,
    pub cover: Cover,
    pub chosen_place: Cell<Option<Area>>,
    pub pending_keys: String,
    pub is_demo: bool,
    pub issue_count: usize,
    pub browsed_month: Option<Date>,
    pub hovered_day: Option<Date>,
    pub picker: Option<Picker>,
    pub drag: Option<Drag>,
    pub alarm: Option<Alarm>,
    pub reminding: Option<Reminding>,
    pub waits: Option<Waits>,
    pub asking: Option<Asking>,
    pub sign: Option<Sign>,
    pub lit: Vec<RowId>,
    pub is_lit_softly: bool,
    pub tasks: TasksPage,
    pub calendar: CalendarPage,
    pub draft: Option<Draft>,
    pub focus: FocusPage,
    pub habits: HabitsPart,
    pub goals: GoalsPage,
    pub mountains: MountainsPage,
    pub birth: Option<Birth>,
    pub sign_picker: Option<SignPicker>,
    pub cockpit: CockpitPage,
    pub projects: ProjectsPage,
    pub board: BoardPage,
    pub review: ReviewPage,
    pub money: MoneyPage,
    pub library: LibraryPage,
    pub health: HealthPage,
    pub squares: Squares,
    pub writing: Option<(Detail, i32)>,
    pub writing_hint: Option<Message>,
    pub can_undo: bool,
    pub(crate) chosen: BTreeMap<Page, RowId>,
    hits: RefCell<Vec<(Area, Hit)>>,
    pub(crate) scrolled: RefCell<BTreeMap<ListPlace, Scrolled>>,
}

impl Screen {
    pub fn new(
        data: Snapshot,
        now: DateTime,
        palette: Palette,
        page: Page,
        views: Views,
        is_demo: bool,
    ) -> Self {
        let data_day = data.today.day;
        let mut screen = Self {
            calendar: CalendarPage::new(data.today.day),
            draft: None,
            focus: FocusPage::new(data.today.day),
            habits: HabitsPart::default(),
            goals: GoalsPage::default(),
            mountains: MountainsPage::default(),
            birth: None,
            sign_picker: None,
            cockpit: CockpitPage::default(),
            projects: ProjectsPage::default(),
            board: BoardPage::default(),
            review: ReviewPage::default(),
            money: MoneyPage::default(),
            library: LibraryPage::default(),
            health: HealthPage::default(),
            squares: Squares::default(),
            data,
            page,
            is_focused: false,
            palette,
            now,
            reveal: 1.0,
            sweep: None,
            help: false,
            hears_voxtype: false,
            message: None,
            is_line_below: false,
            cover: Cover::Nothing,
            chosen_place: Cell::new(None),
            pending_keys: String::new(),
            is_demo,
            issue_count: 0,
            browsed_month: None,
            hovered_day: None,
            picker: None,
            drag: None,
            alarm: None,
            reminding: None,
            waits: None,
            asking: None,
            sign: None,
            lit: Vec::new(),
            is_lit_softly: false,
            tasks: TasksPage::new(views, data_day),
            writing: None,
            writing_hint: None,
            can_undo: false,
            chosen: BTreeMap::new(),
            hits: RefCell::default(),
            scrolled: RefCell::default(),
        };
        screen.go_to_now();
        screen.open(page);
        screen.learn_the_kept_draft();
        screen
    }

    fn place(&self) -> Page {
        if self.is_focused { Page::Cockpit } else { self.page }
    }

    pub fn is_on_tasks(&self) -> bool {
        self.place() == Page::Tasks
    }

    pub fn open(&mut self, page: Page) {
        self.scrolled.borrow_mut().clear();
        self.stop_closing();
        self.cockpit.is_light_open = false;
        self.page = page;
        self.is_focused = false;
        self.draft.take_if(|draft| draft.way != Way::Nudged);
        self.choose_something();
    }

    pub fn is_on_today(&self) -> bool {
        self.data.journal.day == self.data.today.day
    }

    pub fn shown_month(&self) -> Date {
        let chosen = self.picker.as_ref().map_or(self.data.journal.day, |picker| picker.day);
        self.browsed_month.unwrap_or(chosen).first_of_month()
    }

    pub fn shows_calendar(&self) -> bool {
        self.hits.borrow().iter().any(|(_, hit)| matches!(hit, Hit::Day(_)))
    }

    pub fn day_of_selected(&self) -> Option<Date> {
        match self.selected()? {
            RowId::Entry(reference) | RowId::Leftover(reference) | RowId::Candidate(reference) => {
                self.entry(reference)?.day
            }
            _ => None,
        }
    }

    pub fn shown_task(&self) -> Option<&str> {
        if self.is_on_calendar() { self.calendar.shown_task() } else { self.tasks.shown_task() }
    }

    pub fn detail_at(&self) -> Option<&RowId> {
        if self.is_on_calendar() {
            Some(self.calendar.detail_at())
        } else {
            self.tasks.chosen_in(Column::Details)
        }
    }

    pub fn place_beside_details(&self) -> String {
        match self.is_on_calendar() {
            true if self.calendar.beside() == Column::Lists => "To plan".to_owned(),
            true => "Calendar".to_owned(),
            false => self.tasks.which.title(&self.data.tasks),
        }
    }

    pub fn column_beside_details(&self) -> Column {
        if self.is_on_calendar() { self.calendar.beside() } else { Column::Tasks }
    }

    pub fn is_in_details(&self) -> bool {
        self.column() == Column::Details
    }

    pub fn column(&self) -> Column {
        if self.is_on_calendar() { self.calendar.column } else { self.tasks.column }
    }

    pub fn details_scroll(&self) -> &Cell<Scroll> {
        let scrolls = if self.is_on_calendar() { &self.calendar.scrolls } else { &self.tasks.scrolls };
        &scrolls[Column::Details as usize]
    }

    pub fn entry_named_by<'a>(&'a self, id: &'a RowId) -> Option<&'a str> {
        match id {
            RowId::Entry(reference) | RowId::Leftover(reference) | RowId::Candidate(reference) => {
                Some(reference)
            }
            RowId::Detail(Detail::Subtask(reference)) => Some(reference),
            RowId::Detail(_) => self.shown_task(),
            _ => None,
        }
    }

    pub fn leave_calendar(&mut self) {
        self.chosen.remove(&self.place());
        self.choose_something();
    }

    pub fn panes(&self) -> Vec<Vec<RowId>> {
        let Snapshot { today, journal, library, review, needs, countdowns, .. } = &self.data;
        let entries = |entries: &[Entry]| -> Vec<RowId> {
            let shows_subtasks = !self.is_on_cockpit();
            let listed = entries.iter().filter(|entry| self.is_listed_here(entry));
            let with_subtasks = listed.flat_map(|entry| {
                std::iter::once(entry).chain(nested(entry).filter(move |_| shows_subtasks))
            });
            with_subtasks.map(|entry| RowId::Entry(entry.reference.clone())).collect()
        };
        let later = || self.later().iter().map(|entry| RowId::Entry(entry.reference.clone())).collect();
        let leftovers = || today.leftovers.iter().map(|entry| RowId::Leftover(entry.reference.clone()));
        let habits = || today.habits.iter().map(|habit| RowId::Habit(habit.reference.clone())).collect();
        let goals = || today.goals.iter().map(|goal| RowId::Goal(goal.reference.clone())).collect();
        let every_countdown = || {
            let archived = &countdowns.archived;
            let shelf = (!archived.is_empty()).then_some(RowId::Shelf(Shelf::Countdowns));
            let archived = archived.iter().filter(|_| self.habits.is_open(Shelf::Countdowns));
            let row = |countdown: &Countdown| RowId::Countdown(countdown.reference.clone());
            countdowns.active.iter().map(row).chain(shelf).chain(archived.map(row)).collect::<Vec<_>>()
        };
        let habits_and_resting = || {
            let shelf = (!today.resting.is_empty()).then_some(RowId::Shelf(Shelf::Habits));
            let resting = today.resting.iter().filter(|_| self.habits.is_open(Shelf::Habits));
            let resting = resting.map(|habit| RowId::Habit(habit.reference.clone()));
            let active: Vec<RowId> = habits();
            active.into_iter().chain(shelf).chain(resting).collect::<Vec<_>>()
        };
        let day = || entries(&today.entries).into_iter().chain(leftovers()).collect::<Vec<_>>();
        let dues = || {
            let dues = self.data.calendar.due_on(journal.day).filter(|plan| !plan.expected);
            dues.map(pages::journal::due_row).collect::<Vec<_>>()
        };
        let days_that_matter = || {
            let near = countdowns.on(journal.day);
            near.map(|(countdown, _)| RowId::Countdown(countdown.reference.clone())).collect::<Vec<_>>()
        };
        if self.is_focused {
            let mut panes = self.panes_in_focus();
            panes.retain(|pane| !pane.is_empty());
            return panes;
        }
        let calendar = || if self.shows_calendar() { vec![RowId::Calendar] } else { Vec::new() };
        let mut panes: Vec<Vec<RowId>> = match self.page {
            Page::Cockpit => {
                let needs = needs.iter().map(|need| RowId::Need(need.need_type, need.about.clone()));
                let near = countdowns.shown_today();
                let near = near.map(|countdown| RowId::Countdown(countdown.reference.clone()));
                let needs = self.waits.iter().map(|_| RowId::Waiting).chain(needs);
                self.panes_in_cockpit(vec![day(), needs.collect(), habits(), goals(), near.collect()])
            }
            Page::Journal if self.is_on_today() => {
                let mut day = entries(&today.entries);
                day.extend(days_that_matter());
                day.extend(dues());
                day.extend(leftovers());
                vec![day, habits(), calendar(), later()]
            }
            Page::Journal => {
                let day = entries(&journal.entries).into_iter().chain(days_that_matter()).chain(dues());
                let habits = self.habits_of_the_past_day().into_iter();
                let habits = habits.map(|habit| RowId::HabitDay(habit.reference.clone(), journal.day));
                vec![day.collect(), habits.collect(), calendar(), later()]
            }
            Page::Goals if self.is_on_mountains() => self.panes_on_mountains(),
            Page::Goals => vec![
                self.goal_rows(),
                self.step_rows(),
                habits_and_resting(),
                self.habit_days(),
                every_countdown(),
            ],
            Page::Health => {
                let places = self.places_shown().into_iter();
                let places = places.map(|place| RowId::Measure(place.name().to_owned())).collect();
                vec![places, self.days_measured()]
            }
            Page::Money => self.money_panes(),
            Page::Library => {
                let row = |item: &Item| RowId::Item(item.reference.clone());
                let racks = self.library.rows(library).into_iter();
                racks.map(|items| items.into_iter().map(row).collect()).collect()
            }
            Page::Tasks | Page::Calendar => Vec::new(),
            Page::Review => {
                let earlier = review.earlier.iter().map(|note| note.week);
                let shown = self.shown_week();
                let mut weeks: Vec<Date> = std::iter::once(review.week).chain(earlier).collect();
                if !weeks.contains(&shown) {
                    weeks.push(shown);
                }
                vec![weeks.into_iter().map(RowId::Review).collect()]
            }
            Page::Projects if self.is_on_board() => self.panes_on_board(),
            Page::Projects => vec![self.project_rows(), self.rows_of_project()],
        };
        panes.retain(|pane| !pane.is_empty());
        panes
    }

    fn days_measured(&self) -> Vec<RowId> {
        let place = self.chosen_place();
        let measure = self.measured(place).filter(|_| !self.is_worked_out(place));
        let days = measure.into_iter().flat_map(|measure| &measure.points);
        days.map(|(day, _)| RowId::MeasureDay(place.name().to_owned(), *day)).collect()
    }

    pub fn is_on_health(&self) -> bool {
        self.page == Page::Health && !self.is_focused
    }

    pub fn rows(&self) -> Vec<RowId> {
        self.panes().into_iter().flatten().collect()
    }

    pub fn selected(&self) -> Option<&RowId> {
        match () {
            () if self.is_focused => self.selected_in_focus(),
            () if self.is_on_tasks() => self.tasks.selected(),
            () if self.is_on_calendar() => self.calendar.selected(),
            () => self.chosen.get(&self.place()),
        }
    }

    pub fn select(&mut self, id: RowId) {
        if self.is_focused {
            self.select_in_focus(Some(id));
        } else if self.is_on_tasks() {
            self.tasks.select(id, &self.data);
        } else if self.is_on_calendar() {
            self.select_on_calendar(id);
        } else {
            self.choose_row(id);
        }
    }

    pub fn choose_row(&mut self, id: RowId) {
        if self.is_on_the_goals_page()
            && let Some(view) = self.view_with(&id)
        {
            self.turn_goals(view);
        }
        if self.is_on_goals() {
            self.learn_shown_goal(&id);
        }
        if self.is_on_mountains() {
            self.learn_shown_big_goal(&id);
        }
        if self.is_on_money() {
            self.learn_shown_money(&id);
        }
        if self.is_closing() && !self.rows().contains(&id) {
            self.stop_closing();
        }
        match &id {
            RowId::Project(_) | RowId::Collection(_) => {
                if self.chosen_row().as_ref() != Some(&id) {
                    self.scrolled.borrow_mut().clear();
                }
                match &id {
                    RowId::Project(list) => {
                        self.projects.choose(list);
                        self.learn_shown_stage(list);
                    }
                    RowId::Collection(file_type) => self.projects.choose_all(*file_type),
                    _ => {}
                }
            }
            RowId::Review(_) if !self.is_selected(&id) => {
                self.review.question = None;
                self.forget_scrolled(&self.review.lists.borrow());
            }
            _ => {}
        }
        self.chosen.insert(self.place(), id);
    }

    pub fn is_selected(&self, id: &RowId) -> bool {
        self.selected() == Some(id)
    }

    pub fn is_pane_active(&self, holds: impl Fn(&RowId) -> bool) -> bool {
        self.selected().is_some_and(holds)
    }

    pub fn shows(&self, id: &RowId) -> bool {
        match () {
            () if self.is_on_tasks() => self.tasks.shows(id),
            () if self.is_on_calendar() => self.visible_day_of(id).is_some() || self.is_waiting(id),
            () if self.is_on_review() => matches!(id, RowId::Review(_)),
            () if self.is_on_money() => self.shows_money(id),
            () if self.is_on_the_goals_page() => self.view_with(id).is_some(),
            () => self.rows().contains(id),
        }
    }

    fn stops_in_details(&self) -> Vec<Detail> {
        let task = self.shown_task().and_then(|task| self.entry(task));
        let count = |text: &str| text.chars().count() as i32;
        let room = Room { width: ROOM_FOR_STOPS, ..Room::default() };
        task.map(|task| details::stops(&details::rows(self, task, room, &count))).unwrap_or_default()
    }

    pub fn step_detail(&mut self, by: isize) {
        let stops = self.stops_in_details();
        if self.is_on_calendar() {
            self.calendar.step_detail(&stops, by);
        } else {
            self.tasks.step_detail(&stops, by);
        }
    }

    pub fn choose_a_detail(&mut self) {
        self.step_detail(0);
    }

    pub fn choose_something(&mut self) {
        if self.is_on_calendar() {
            self.learn_calendar();
            return;
        }
        if self.is_on_tasks() {
            if self.tasks.is_stale() {
                self.tasks.learn(&self.data);
            }
            return;
        }
        let rows = self.rows();
        if self.selected().is_some_and(|id| rows.contains(id)) {
            return;
        }
        if self.is_focused {
            let first = self.first_open();
            self.select_in_focus(first);
            return;
        }
        match self.first_open() {
            Some(RowId::Budget(_)) => {
                self.money.category = None;
                self.chosen.remove(&self.place());
            }
            Some(id) => self.choose_row(id),
            None => {
                self.chosen.remove(&self.place());
            }
        }
    }

    pub fn tell_of_waiting(&mut self, waits: Option<Waits>) {
        let before = self.rows();
        let place = self.selected().and_then(|selected| before.iter().position(|row| row == selected));
        self.waits = waits;
        if self.is_on_cockpit() && !self.is_focused {
            self.stand_near(place);
        }
    }

    pub fn replace_data(&mut self, data: Snapshot) {
        self.tasks.forget();
        if self.is_on_tasks() {
            self.data = data;
            self.tasks.learn(&self.data);
            self.choose_a_detail();
            return;
        }
        if self.is_on_calendar() {
            self.data = data;
            self.learn_calendar();
            self.choose_a_detail();
            return;
        }
        let next = self.leftover_after_this_one();
        let before = self.rows();
        let place = self.selected().and_then(|selected| before.iter().position(|row| row == selected));
        let was_under_review = self.selected() == Some(&RowId::Review(self.data.review.week));
        self.data = data;
        if was_under_review && self.is_on_review() {
            self.choose_row(RowId::Review(self.data.review.week));
        }
        self.projects.keep_only(&self.data.projects.all);
        self.habits.month.take_if(|month| *month > self.data.today.day);
        if let Some(was) = next.filter(|_| !self.shows_selected()) {
            self.stand_after_a_leftover(was);
            return;
        }
        self.stand_near(place);
    }

    fn shows_selected(&self) -> bool {
        self.selected().is_some_and(|id| self.rows().contains(id))
    }

    fn leftover_after_this_one(&self) -> Option<LeftoverGone> {
        let Some(RowId::Leftover(gone)) = self.selected() else { return None };
        let all: Vec<&String> = self.data.today.leftovers.iter().map(|entry| &entry.reference).collect();
        let at = all.iter().position(|reference| *reference == gone)?;
        let others = all[at + 1..].iter().chain(all[..at].iter().rev());
        Some(LeftoverGone { reference: gone.clone(), others: others.map(|other| (*other).clone()).collect() })
    }

    fn stand_after_a_leftover(&mut self, was: LeftoverGone) {
        let rows = self.rows();
        let own = self.is_focused.then_some(RowId::Entry(was.reference));
        let others = was.others.into_iter().map(RowId::Leftover);
        let harmless = (!self.is_focused).then_some(RowId::Calendar);
        match own.into_iter().chain(others).chain(harmless).find(|id| rows.contains(id)) {
            Some(next) => self.select(next),
            None if self.is_focused => self.choose_something(),
            None => {
                self.chosen.remove(&self.place());
            }
        }
    }

    pub fn stand_near(&mut self, place: Option<usize>) {
        let rows = self.rows();
        if self.selected().is_none_or(|id| !rows.contains(id)) {
            let near = match self.is_on_board() {
                true => self.near_on_board(place),
                false => self.near_on_the_desk(place),
            };
            if let Some(near) = near {
                self.select(near);
                return;
            }
            match place.and_then(|place| rows.get(place.min(rows.len().saturating_sub(1)))) {
                Some(id) => self.select(id.clone()),
                None => self.choose_something(),
            }
        }
    }

    pub fn first_open(&self) -> Option<RowId> {
        let rows = self.rows();
        if self.is_on_statistics() {
            return rows.first().cloned();
        }
        if self.is_on_board() {
            return self.first_on_board();
        }
        if self.is_on_health() {
            return Some(RowId::Measure(self.chosen_place().name().to_owned()));
        }
        if !self.is_focused && !matches!(self.page, Page::Cockpit | Page::Journal) {
            return rows.first().cloned();
        }
        let is_open_task = |id: &&RowId| match self.day_row(id) {
            Some(DayRow::Entry(entry)) => entry.is_open_task(),
            _ => false,
        };
        let rows: Vec<RowId> = if self.page == Page::Journal {
            let is_wanted = |id: &RowId| self.is_on_shown_day(id) && !matches!(id, RowId::HabitDay(..));
            rows.into_iter().filter(is_wanted).collect()
        } else {
            rows
        };
        let is_open = |id: &&RowId| self.day_row(id).is_some_and(DayRow::is_open);
        if self.is_on_cockpit() && self.is_day_closed() {
            return rows.iter().find(|id| !matches!(id, RowId::Entry(_) | RowId::Leftover(_))).cloned();
        }
        rows.iter().find(is_open_task).or_else(|| rows.iter().find(is_open)).or(rows.first()).cloned()
    }

    pub fn later(&self) -> Vec<&Entry> {
        let journal = &self.data.journal;
        let is_on_the_day =
            |entry: &Entry| journal.entries.iter().any(|shown| shown.reference == entry.reference);
        journal.later.iter().filter(|entry| !is_on_the_day(entry)).collect()
    }

    fn is_on_shown_day(&self, id: &RowId) -> bool {
        match id {
            RowId::Calendar => false,
            RowId::Entry(reference) => {
                !self.data.journal.later.iter().any(|later| later.reference == *reference)
                    || self.data.journal.entries.iter().any(|entry| {
                        entry.reference == *reference
                            || nested(entry).any(|subtask| subtask.reference == *reference)
                    })
            }
            _ => true,
        }
    }

    pub fn entry(&self, reference: &str) -> Option<&Entry> {
        if self.is_on_tasks() {
            return self.tasks.entry(&self.data, reference);
        }
        if self.is_on_calendar() {
            return self.calendar.entry(&self.data, reference);
        }
        let Snapshot { today, journal, tasks, .. } = &self.data;
        let guest = self.focus.guest.iter().filter(|_| self.is_focused);
        let known = [&today.entries, &journal.entries, &journal.later, &today.leftovers, &tasks.open]
            .into_iter()
            .flatten()
            .flat_map(|entry| std::iter::once(entry).chain(&entry.subtasks));
        known.chain(guest).find(|entry| entry.reference == reference)
    }

    pub fn day_row(&self, id: &RowId) -> Option<DayRow<'_>> {
        match id {
            RowId::Entry(reference) | RowId::Candidate(reference) => self.entry(reference).map(DayRow::Entry),
            RowId::Leftover(reference) => self.entry(reference).map(DayRow::Leftover),
            RowId::Habit(reference) | RowId::HabitDay(reference, _) => {
                self.habit(reference).map(DayRow::Habit)
            }
            RowId::Detail(_) => self.entry(self.entry_named_by(id)?).map(DayRow::Entry),
            _ => None,
        }
    }

    pub fn selected_entry(&self) -> Option<&Entry> {
        match self.selected_day_row()? {
            DayRow::Entry(entry) | DayRow::Leftover(entry) => Some(entry),
            DayRow::Habit(_) => None,
        }
    }

    pub fn selected_day_row(&self) -> Option<DayRow<'_>> {
        self.day_row(self.selected()?)
    }

    pub fn habit(&self, reference: &str) -> Option<&HabitToday> {
        self.data.today.habit(reference)
    }

    pub fn countdown(&self, reference: &str) -> Option<&Countdown> {
        self.data.countdowns.get(reference)
    }

    pub fn goal(&self, reference: &str) -> Option<&GoalNow> {
        let open = self.data.today.goals.iter().find(|goal| goal.reference == reference);
        open.or_else(|| self.reached(reference).map(|reached| &reached.goal))
    }

    pub fn bill(&self, reference: &str) -> Option<&Bill> {
        self.data.money.bills.iter().find(|bill| bill.reference == reference)
    }

    pub fn transaction(&self, reference: &str) -> Option<&Transaction> {
        self.data.money.transactions.iter().find(|transaction| transaction.reference == reference)
    }

    pub fn item(&self, reference: &str) -> Option<&Item> {
        self.data.library.items.iter().find(|item| item.reference == reference)
    }

    pub fn measure(&self, name: &str) -> Option<&MeasureNow> {
        self.data.health.measure(name)
    }

    pub fn title_of(&self, id: &RowId) -> String {
        let named = life_core::money::capitalized;
        let found = match id {
            RowId::Calendar if self.is_on_calendar() => Some(self.place_in_words(self.chosen_when())),
            RowId::Calendar if self.is_on_timeline() => Some(self.place_in_words(self.tasks.timeline.when())),
            RowId::Calendar => Some(self.data.journal.day.strftime("%A %-d %B %Y").to_string()),
            RowId::Entry(_)
            | RowId::Leftover(_)
            | RowId::Candidate(_)
            | RowId::Habit(_)
            | RowId::HabitDay(..)
            | RowId::Detail(_) => self.day_row(id).map(|row| row.title().to_owned()),
            RowId::Countdown(reference) => self.countdown(reference).map(|countdown| countdown.title.clone()),
            RowId::Shelf(Shelf::Goals) => Some("Reached goals".to_owned()),
            RowId::Shelf(Shelf::Habits) => Some("Habits at rest".to_owned()),
            RowId::Shelf(Shelf::Countdowns) => Some("Archived countdowns".to_owned()),
            RowId::List(filter) => Some(filter.title(&self.data.tasks)),
            RowId::Folder(name) => Some(name.clone()),
            RowId::Group(key) => Some(key.title(&self.data.tasks, self.data.today.day)),
            RowId::Waiting => self.waits.as_ref().map(|waits| waits.first.clone()),
            RowId::Need(need_type, about) => self
                .data
                .needs
                .iter()
                .find(|need| need.need_type == *need_type && need.about == *about)
                .map(|need| need.text.clone()),
            RowId::Goal(reference) => self.goal(reference).map(|goal| goal.title.clone()),
            RowId::BigGoal(reference) => self.big_goal(reference).map(|goal| goal.title.clone()),
            RowId::Milestone(reference) => self.milestone(reference).map(|(_, own)| own.title.clone()),
            RowId::Measure(name) => {
                let place = self.place_named(name).map(|place| place.title().to_owned());
                Some(place.unwrap_or_else(|| named(name)))
            }
            RowId::MeasureDay(name, day) => {
                let title = self.title_of(&RowId::Measure(name.clone()));
                Some(format!("{title} on {}", day.strftime("%-d %B %Y")))
            }
            RowId::Budget(name) => Some(named(name)),
            RowId::Account(name) => {
                let mut accounts = self.data.money.accounts.iter();
                accounts.find(|account| account.name == *name).map(|account| account.title.clone())
            }
            RowId::Bill(reference) => self.bill(reference).map(|bill| bill.title.clone()),
            RowId::Transaction(reference) => self.transaction(reference).map(|spent| spent.text.clone()),
            RowId::Item(reference) => self.item(reference).map(|item| item.title.clone()),
            RowId::Session(reference) => {
                self.data.focus.session(reference).map(|session| session.name().to_owned())
            }
            RowId::Review(week) => Some(format!("Week of {}", week.strftime("%-d %B"))),
            RowId::Project(list) => self.data.projects.get(list).map(|project| project.title.clone()),
            RowId::Attachment(reference) => self.attachment(reference).map(|held| held.path.clone()),
            RowId::File(path) => Some(name_of(path)),
            RowId::Collection(file_type) | RowId::MoreFiles(file_type) => Some(file_type.title().to_owned()),
        };
        found.unwrap_or_default()
    }

    pub fn space_does(&self) -> &'static str {
        let Some(id) = self.selected() else { return "done" };
        if self.is_on_projects()
            && let Some(does) = self.space_does_on_projects(id)
        {
            return does;
        }
        match id {
            RowId::Habit(_) | RowId::HabitDay(..) => self.space_does_on_habit(id),
            RowId::Countdown(_) if self.is_on_goals() => "edit",
            RowId::Countdown(_) => "open",
            RowId::Shelf(shelf) => {
                if self.habits.is_open(*shelf) {
                    "hide"
                } else {
                    "show"
                }
            }
            RowId::Calendar if self.is_on_calendar() => "add here",
            RowId::Calendar => "to the list",
            RowId::Entry(reference) if self.entry(reference).is_some_and(|entry| entry.expected) => {
                "done on its day"
            }
            RowId::Entry(_) | RowId::Leftover(_) => "done",
            RowId::Candidate(_) => "choose",
            RowId::Waiting => LOOK,
            RowId::Need(need_type, _) => action_of_need(*need_type),
            RowId::Goal(reference) if self.reached(reference).is_some() => "open again",
            RowId::Goal(reference) => match self.goal(reference) {
                Some(goal) if goal.is_reached() => "reached",
                Some(goal) if goal.follows_money => "see the account",
                _ => "new value",
            },
            RowId::BigGoal(reference) => {
                self.big_goal(reference).map_or("open", |goal| self.space_does_on_a_big_goal(goal))
            }
            RowId::Milestone(reference) => match self.milestone(reference) {
                Some((_, milestone)) if milestone.is_passed_by_itself => "passed by its number",
                Some((_, milestone)) if milestone.is_done => "not done",
                _ => "done",
            },
            RowId::Measure(name) if name == GARMIN => "open",
            RowId::Measure(_) => "new value",
            RowId::MeasureDay(..) => "correct",
            RowId::Account(_) => "new balance",
            RowId::Bill(_) => "paid",
            RowId::Budget(_) | RowId::Transaction(_) | RowId::Session(_) => "edit",
            RowId::Item(reference) => match self.item(reference).map(|item| item.state) {
                Some(ItemState::Want) => "start",
                Some(ItemState::Now) => "finish",
                _ => "edit",
            },
            RowId::Review(week) if self.data.weeks.has_note(*week) => "change",
            RowId::Review(_) => "write",
            RowId::File(_) => "look closer",
            RowId::List(_) | RowId::Project(_) | RowId::Collection(_) | RowId::Attachment(_) => "open",
            RowId::Folder(_) | RowId::Group(_) | RowId::MoreFiles(_) => "fold",
            RowId::Detail(Detail::Title | Detail::Subtask(_)) => "done",
            RowId::Detail(_) => "change",
        }
    }

    pub fn does(&self, act: Act) -> Option<&'static str> {
        let selected = self.selected();
        let is_habit = self.selected_habit().is_some();
        let countdown = match selected {
            Some(RowId::Countdown(reference)) => self.countdown(reference),
            _ => None,
        };
        match act {
            Act::Edit if self.is_light_open() => Some("another place"),
            Act::Toggle => Some(self.space_does()),
            Act::AddSubtask if self.is_on_goals() && matches!(selected, Some(RowId::Goal(_))) => {
                Some("add the next step")
            }
            Act::Star if matches!(selected, Some(RowId::Candidate(_))) => Some("make it the main task"),
            Act::Shorter if is_habit => Some("take one back"),
            Act::Tomorrow | Act::NoDay if self.is_on_board() => self.move_on_board(act),
            Act::PickUp if self.is_on_board() => Some("carry it to another column"),
            Act::NoDay => self.one_step_back(),
            Act::Target if self.is_on_health() => Some("set a target"),
            Act::Edit if matches!(selected, Some(RowId::Measure(_))) => Some("correct the last value"),
            Act::Drop if matches!(selected, Some(RowId::Measure(_))) => Some("drop the last value"),
            Act::Drop if matches!(selected, Some(RowId::MeasureDay(..))) => Some("drop this value"),
            Act::Fill => Some("fill the whole day"),
            Act::Drop if is_habit => Some("pause, archive or remove"),
            Act::Drop if countdown.is_some() => Some("archive or remove"),
            Act::Drop if matches!(selected, Some(RowId::Project(_))) => Some("archive or delete the list"),
            Act::Drop if matches!(selected, Some(RowId::Attachment(_))) => {
                Some("take it off, the files stay")
            }
            Act::Star => {
                countdown.map(|one| if one.pinned { "no longer pinned" } else { "pin in the Cockpit" })
            }
            _ => None,
        }
    }

    fn space_does_on_habit(&self, id: &RowId) -> &'static str {
        let Some((habit, day)) = self.habit_at(id) else { return "done" };
        let is_counted = habit.daily.as_ref().is_some_and(|daily| !daily.is_done_at_once());
        match () {
            () if matches!(id, RowId::Habit(_)) && !habit.is_active() => "go on",
            () if is_counted => "one more",
            () if habit.on(day).is_done() => "not done",
            () => "done",
        }
    }

    fn hints_on_habit(&self, id: &RowId) -> Vec<(&'static str, &'static str)> {
        let habit = self.habit_at(id).map(|(habit, _)| habit);
        let has_amount = habit.is_some_and(|habit| habit.daily.is_some());
        let is_resting = habit.is_some_and(|habit| habit.state != HabitState::Active);
        let mut hints = vec![("?", "all keys"), ("a", "add"), ("Space", self.space_does())];
        if has_amount && !(is_resting && matches!(id, RowId::Habit(_))) {
            hints.extend([("-", "one less"), ("X", "all"), ("Enter", "amount")]);
        }
        if self.is_on_journal() && matches!(id, RowId::HabitDay(..)) {
            hints.extend([("h l", "day"), ("v", "calendar"), ("u", "undo")]);
            return hints;
        }
        if matches!(id, RowId::HabitDay(..)) {
            hints.extend([("hjkl", "day"), ("[ ]", "month"), ("Esc", "back"), ("u", "undo")]);
            return hints;
        }
        if self.is_on_goals() {
            hints.push(("l", "its days"));
        }
        if !is_resting {
            hints.push(("J K", "order"));
        }
        hints.extend([("i", "edit"), ("dd", "pause or archive"), ("u", "undo")]);
        hints
    }

    pub fn habit_rows(&self) -> Vec<(i32, String)> {
        let hits = self.hits.borrow();
        let active = |reference: &String| {
            let habit = self.habit(reference)?;
            habit.is_active().then(|| reference.clone())
        };
        let row = |(area, hit): &(Area, Hit)| match hit {
            Hit::Row(RowId::Habit(reference)) => Some((area.y, active(reference)?)),
            _ => None,
        };
        hits.iter().filter_map(row).collect()
    }

    pub fn is_on_journal(&self) -> bool {
        self.page == Page::Journal && !self.is_focused
    }

    pub fn sweep_of(&self, id: &RowId) -> Option<f32> {
        self.sweep.as_ref().filter(|(swept, _)| swept == id).map(|(_, progress)| *progress)
    }

    pub fn mark(&self, area: Area, hit: Hit) {
        self.hits.borrow_mut().push((area, hit));
    }

    pub fn mark_row(&self, area: Area, id: RowId) {
        self.mark(area, Hit::Row(id));
    }

    pub fn scrolled(&self, place: ListPlace) -> Option<Scrolled> {
        self.scrolled.borrow().get(&place).cloned()
    }

    pub fn keep_scrolled(&self, place: ListPlace, scrolled: Scrolled) {
        self.scrolled.borrow_mut().insert(place, scrolled);
    }

    pub fn list_at(&self, x: i32, y: i32) -> Option<ListPlace> {
        let hits = self.hits.borrow();
        hits.iter().filter(|(area, _)| area.contains(x, y)).find_map(|(_, hit)| match hit {
            Hit::List(place) => Some(*place),
            _ => None,
        })
    }

    pub fn forget_every_scroll(&self) {
        self.scrolled.borrow_mut().clear();
    }

    pub fn forget_scrolled(&self, places: &[ListPlace]) {
        self.scrolled.borrow_mut().retain(|place, _| !places.contains(place));
    }

    pub fn turn_list(&self, place: ListPlace, by: i32) {
        if let Some(scrolled) = self.scrolled.borrow_mut().get_mut(&place) {
            scrolled.turn(by);
        }
    }

    pub fn forget_hits(&self) {
        self.hits.borrow_mut().clear();
    }

    pub fn column_at(&self, x: i32, y: i32) -> Option<Column> {
        let hits = self.hits.borrow();
        hits.iter().rev().filter(|(area, _)| area.contains(x, y)).find_map(|(_, hit)| match hit {
            Hit::Column(column) => Some(*column),
            _ => None,
        })
    }

    pub fn place_at(&self, x: i32, y: i32) -> Option<Place> {
        let hits = self.hits.borrow();
        hits.iter().filter(|(area, _)| area.contains(x, y)).find_map(|(_, hit)| match hit {
            Hit::Place(place) => Some(*place),
            _ => None,
        })
    }

    pub fn shows_column(&self, column: Column) -> bool {
        self.hits.borrow().iter().any(|(_, hit)| *hit == Hit::Column(column))
    }

    pub fn hours_shown(&self) -> Option<Area> {
        let hits = self.hits.borrow();
        let hours = hits.iter().filter(|(_, hit)| matches!(hit, Hit::Place(Place::Time(..))));
        hours.map(|(area, _)| *area).reduce(|one, other| {
            let (x, y) = (one.x.min(other.x), one.y.min(other.y));
            let (right, bottom) = (one.right().max(other.right()), one.bottom().max(other.bottom()));
            Area::new(x, y, right - x, bottom - y)
        })
    }

    pub fn hit(&self, x: i32, y: i32) -> Option<Hit> {
        let hits = self.hits.borrow();
        let mut under = hits.iter().filter(|(area, _)| area.contains(x, y)).map(|(_, hit)| hit);
        under.find(|hit| !matches!(hit, Hit::List(_))).cloned()
    }

    fn paint_header(&self, canvas: &mut Canvas<'_, '_>, area: Area) {
        const ROOM_FOR_NAMES: i32 = 109;
        const ROOM_FOR_TITLE: i32 = 132;
        let palette = canvas.palette;
        let sign = self.focus.sign(self.rhythm());
        let room = area.width - sign.as_ref().map_or(0, |sign| canvas.width_of(sign) + 4);
        let shows_names = room >= ROOM_FOR_NAMES;
        let mut x = area.x;
        if room >= ROOM_FOR_TITLE {
            x = canvas.text(x, area.y, "L I F E", Ink::new(palette.accent).bold()) + 3;
        }
        for page in Page::ALL {
            let start = x;
            let is_here = page == self.page;
            x = canvas.text(
                x,
                area.y,
                page.key(),
                Ink::new(if is_here { palette.accent } else { palette.muted }),
            );
            if shows_names || is_here {
                let ink = if is_here { Ink::new(palette.bright).bold() } else { Ink::new(palette.muted) };
                x = canvas.text(x + 1, area.y, page.name(), ink);
            }
            if is_here {
                canvas.text(start, area.y + 1, &"▔".repeat((x - start) as usize), Ink::new(palette.accent));
            }
            self.mark(Area::new(start - 1, area.y, x - start + 2, 1), Hit::Page(page));
            x += 2;
        }
        let clock = self.now.strftime("%H:%M").to_string();
        let mut end = canvas.right(area.right(), area.y, &clock, Ink::new(palette.bright).bold()) - 2;
        if let Some(sign) = sign {
            end = self.paint_sign(canvas, end, area.y, &sign);
        }
        let day = self.data.today.day;
        let formats = ["%A, %-d %B", "%a %-d %b"];
        let date = formats.iter().map(|format| day.strftime(format).to_string());
        if let Some(date) = date.into_iter().find(|date| canvas.width_of(date) < end - x) {
            let start = canvas.right(end, area.y, &date, Ink::new(palette.muted));
            self.mark(Area::new(start, area.y, area.right() - start, 1), Hit::Today);
        }
    }

    fn paint_sign(&self, canvas: &mut Canvas<'_, '_>, end: i32, y: i32, sign: &str) -> i32 {
        let palette = canvas.palette;
        let stage = self.focus.stage();
        let paused = matches!(stage, Stage::Paused | Stage::BreakPaused | Stage::Waiting);
        let color = match () {
            () if paused => palette.muted,
            () if stage.is_break() => palette.cool,
            () => palette.accent,
        };
        let text = format!(" {sign} ");
        let start = end - canvas.width_of(&text);
        let area = Area::new(start, y, end - start, 1);
        let ink = if stage.is_over() || stage == Stage::Unsure {
            canvas.fill(area, color);
            Ink::new(palette.on(color)).bold()
        } else {
            Ink::new(color).bold()
        };
        canvas.text(start, y, &text, ink);
        self.mark(area, Hit::Timer);
        start - 1
    }

    fn hints_on_tasks(&self) -> Vec<(&'static str, &'static str)> {
        let page = &self.tasks;
        if !page.marked.is_empty() {
            let mut hints = vec![("Space", "done"), (">", "tomorrow"), ("m", "day"), ("M", "list")];
            hints.extend([("p", "priority"), ("#", "tag"), ("dd", "drop"), ("Esc", "no marks")]);
            return hints;
        }
        let mut hints = vec![("?", "all keys"), ("a", "add")];
        if page.column == Column::Tasks && page.view() != TasksView::List {
            hints.extend(self.hints_on_view());
            return hints;
        }
        match page.selected() {
            Some(RowId::List(Filter::List(_))) => hints.extend([
                ("Enter", "open"),
                ("i", "rename"),
                ("p", "color"),
                ("M", "folder"),
                ("A", "section"),
                ("J K", "order"),
                ("dd", "archive or drop"),
                ("o", "new list"),
            ]),
            Some(RowId::List(Filter::Own(_))) => hints.extend([
                ("Enter", "open"),
                ("e", "change it"),
                ("i", "rename"),
                ("p", "color"),
                ("J K", "order"),
                ("dd", "remove"),
                ("O", "new filter"),
            ]),
            Some(RowId::Folder(_)) => hints.extend([("Enter", "fold"), ("i", "rename"), ("o", "new list")]),
            Some(RowId::List(_)) => hints.extend([
                ("Enter", "open"),
                ("o", "new list"),
                ("O", "new filter"),
                ("S", "group and sort"),
            ]),
            Some(RowId::Group(GroupKey::Section(Some(_)))) => hints.extend([
                ("z", "fold"),
                ("i", "rename"),
                ("J K", "order"),
                ("A", "new section"),
                ("dd", "remove"),
            ]),
            Some(RowId::Group(_)) => hints.extend([("z", "fold"), ("S", "group and sort")]),
            Some(RowId::Detail(detail)) => {
                hints.extend([("Enter", "change"), ("Esc", "back")]);
                if matches!(detail, Detail::Title | Detail::Subtask(_)) {
                    hints.push(("Space", "done"));
                }
                if *detail == Detail::Goal {
                    hints.push(("gl", "the goal"));
                }
                hints.push(("A", "subtask"));
                if matches!(detail, Detail::Subtask(_)) {
                    hints.extend([("J K", "order"), ("dd", "drop")]);
                }
            }
            Some(_) => {
                hints.extend([("Space", "done"), ("Enter", "details"), ("h", "lists"), ("v", "next view")]);
                hints.extend([
                    ("m", "day"),
                    ("M", "list"),
                    ("p", "priority"),
                    ("J K", "order"),
                    ("V", "mark several"),
                ]);
            }
            None => hints.extend([("h", "lists"), ("S", "group and sort"), ("u", "undo")]),
        }
        hints
    }

    fn hints_on_view(&self) -> Vec<(&'static str, &'static str)> {
        let page = &self.tasks;
        let is_on_a_task = matches!(page.selected(), Some(RowId::Entry(_)));
        let next = ("v", "next view");
        let shows_done = !page.views.is_group_folded(&page.which, &GroupKey::Finished);
        let turn_done = ("z", if shows_done { "hide done" } else { "show done" });
        match (page.view(), page.selected()) {
            (TasksView::Timeline, Some(RowId::Calendar)) => {
                vec![
                    ("h l", "day"),
                    ("+ -", "length"),
                    ("[ ]", "turn"),
                    ("( )", "scale"),
                    next,
                    ("P", "to plan"),
                ]
            }
            (TasksView::Timeline, _) if page.is_among_waiting() => {
                vec![
                    ("Enter", "put on the day"),
                    ("w", "carry"),
                    ("Space", "done"),
                    ("h", "back"),
                    ("P", "close"),
                ]
            }
            (TasksView::Timeline, Some(RowId::Group(_))) => {
                vec![("z", "fold"), ("S", "group and sort"), ("( )", "scale"), next, ("P", "to plan")]
            }
            (TasksView::Timeline, _) => vec![
                ("J K", "day"),
                ("+ -", "length"),
                ("w", "carry"),
                ("Enter", "details"),
                next,
                ("( )", "scale"),
                ("P", "to plan"),
                ("Space", "done"),
            ],
            (TasksView::Matrix, Some(RowId::Group(_))) => {
                vec![("S", "its rule"), ("i", "rename"), next, ("z", "tasks in no field"), ("h", "lists")]
            }
            (TasksView::Matrix, _) => {
                vec![
                    ("w", "carry"),
                    ("Space", "done"),
                    ("Enter", "details"),
                    ("S", "rules"),
                    next,
                    ("m", "day"),
                ]
            }
            (_, Some(RowId::Group(GroupKey::Section(Some(_))))) => {
                vec![("J K", "move the column"), ("i", "rename"), ("A", "new column"), next, ("dd", "remove")]
            }
            _ if is_on_a_task => vec![
                ("w", "carry"),
                ("Space", "done"),
                ("Enter", "details"),
                ("J K", "order"),
                next,
                ("m", "day"),
                turn_done,
                ("S", "group and sort"),
            ],
            _ => vec![("S", "group and sort"), next, turn_done, ("h", "lists")],
        }
    }

    fn hints(&self) -> Vec<(&'static str, &'static str)> {
        if let Some(hints) = self.hints_of_a_birth() {
            return hints;
        }
        if self.is_on_tasks() {
            return self.hints_on_tasks();
        }
        if self.is_on_calendar() {
            return self.hints_on_calendar();
        }
        if self.is_on_board() {
            return self.hints_on_board();
        }
        if self.is_on_projects() {
            return self.hints_on_projects();
        }
        if self.is_on_statistics() && !self.is_on_focus_time() {
            let back = if self.focus.is_from_timer { "timer" } else { "back" };
            return vec![
                ("?", "all keys"),
                ("v", "period"),
                ("h l", "before, after"),
                ("S", "lists, tags, priority"),
                ("t", "now"),
                ("gd", "a day"),
                ("Tab", "Monk mode"),
                ("Esc", back),
            ];
        }
        if self.is_on_statistics() {
            return vec![
                ("?", "all keys"),
                ("v", "period"),
                ("h l", "before, after"),
                ("a", "add"),
                ("i", "correct"),
                ("dd", "drop"),
                ("S", "tasks, lists, tags"),
                ("gd", "a day"),
                ("Esc", "timer"),
            ];
        }
        if self.is_on_timer()
            && let Some(run) = self.focus.run()
        {
            let is_paused = run.is_paused();
            return vec![
                ("?", "all keys"),
                ("a", "add"),
                ("Esc", if is_paused { "leave" } else { "leave, the time goes on" }),
                ("u", "undo"),
                ("c", "ask"),
            ];
        }
        if self.is_on_timer() {
            let mut hints =
                vec![("?", "all keys"), ("a", "add"), ("Esc", "back"), ("j k", "another one"), ("c", "ask")];
            if self.selected().is_some() {
                hints.extend([(">", "tomorrow"), ("dd", "drop")]);
            }
            hints.push(("u", "undo"));
            return hints;
        }
        if self.is_on_health() {
            return self.hints_on_health();
        }
        if self.is_on_money() {
            return self.hints_on_money();
        }
        if self.is_light_open() {
            return vec![("i", "another place"), ("Esc", "back"), ("?", "all keys")];
        }
        if (self.is_on_library() || self.is_on_cockpit()) && self.selected().is_none() {
            let mut hints = vec![("?", "all keys"), ("a", "add"), ("c", "ask")];
            hints.extend(self.can_undo.then_some(("u", "undo")));
            return hints;
        }
        if let Some(closing) =
            self.closing().filter(|_| self.is_on_cockpit()).filter(|closing| *closing != Closing::Closed)
        {
            return self.hints_while_closing(closing);
        }
        if self.is_on_mountains() {
            return self.hints_on_mountains();
        }
        let is_on_the_path = matches!(self.selected(), Some(RowId::Entry(_) | RowId::Goal(_)));
        if self.is_on_goals() && is_on_the_path {
            return self.hints_on_the_path();
        }
        let mut hints = vec![("?", "all keys"), ("a", "add"), ("c", "ask"), ("Space", self.space_does())];
        if self.is_on_cockpit() && self.can_close_the_day() {
            hints.push(("E", "close the day"));
        }
        match self.selected() {
            Some(RowId::Candidate(_)) => {
                hints.retain(|(key, _)| *key != "Space");
                hints.extend([
                    ("!", "choose"),
                    ("j k", "another one"),
                    ("Enter", "open"),
                    ("Tab", "next panel"),
                ]);
                hints.extend(self.is_replacing().then_some(("Esc", "keep the first")));
                hints.push(("u", "undo"));
            }
            Some(RowId::Entry(_) | RowId::Leftover(_)) => {
                let entry = self.selected_entry();
                if entry.is_some_and(Entry::is_open_task) {
                    let is_main = entry.is_some_and(|entry| entry.top);
                    hints.push((
                        "!",
                        match is_main {
                            true if self.is_on_cockpit() => "another one",
                            true => "not main",
                            false => "main",
                        },
                    ));
                }
                hints.extend([("Enter", "open"), (">", "tomorrow")]);
                hints.extend(self.is_on_cockpit().then_some(("z", "light")));
                if entry.is_some_and(can_be_skipped) {
                    hints.push(("n", "skip once"));
                }
                hints.extend([
                    ("m", "move"),
                    ("A", "subtask"),
                    ("dd", "drop"),
                    ("u", "undo"),
                    ("f", "Monk mode"),
                ]);
            }
            Some(RowId::Calendar) => {
                hints.extend([("hjkl", "choose"), ("[ ]", "month"), ("t", "today"), ("gd", "go to a day")]);
                hints.push(("v", "calendar"));
                return hints;
            }
            Some(id @ (RowId::Habit(_) | RowId::HabitDay(..))) => {
                let id = id.clone();
                return self.hints_on_habit(&id);
            }
            Some(RowId::Countdown(_)) => {
                hints.extend([("!", "pin"), ("dd", "archive or remove"), ("u", "undo")]);
            }
            Some(RowId::Shelf(_)) => hints.extend([("Tab", "next panel"), ("u", "undo")]),
            Some(RowId::Need(..) | RowId::Waiting) => hints.extend([("Tab", "next panel"), ("u", "undo")]),
            Some(RowId::Item(reference)) => return self.hints_on_item(reference),
            Some(RowId::Review(_)) => return self.hints_on_review(),
            None => hints.push(("u", "undo")),
            Some(_) => hints.extend([("i", "edit"), ("dd", "drop"), ("Tab", "next panel"), ("u", "undo")]),
        }
        if self.page == Page::Journal && !self.is_focused {
            hints.insert(3, ("h l", "day"));
            hints.push(("v", "calendar"));
        }
        hints
    }

    fn hints_on_health(&self) -> Vec<(&'static str, &'static str)> {
        if let Some(typed) = self.health.typed {
            let next = match typed.asks {
                Asks::Correct(_) => return vec![("Enter", "save"), ("Esc", "leave")],
                Asks::Height if typed.place != BodyPlace::BodyFat => {
                    return vec![("Enter", "save"), ("Esc", "leave")];
                }
                Asks::Target => "save, next target",
                Asks::Height | Asks::Sex => "save, next question",
                Asks::Value => "save, next place",
            };
            return vec![("Enter", "save"), ("Tab", next), ("Esc", "leave")];
        }
        if self.day_in_history().is_none() && matches!(self.selected(), Some(RowId::MeasureDay(..))) {
            return vec![("?", "all keys"), ("a", "add"), ("Space", "new value"), ("hjkl", "move")];
        }
        let mut hints = vec![("?", "all keys"), ("a", "add"), ("Space", self.space_does())];
        if self.day_in_history().is_some() {
            hints.extend([("j k", "day"), ("h", "back"), ("dd", "drop"), ("u", "undo"), ("c", "ask")]);
            return hints;
        }
        let is_measured = self.measured(self.chosen_place()).is_some();
        hints.push(("hjkl", "move"));
        if self.is_tape_due() {
            hints.push(("o", "measure all"));
        }
        if is_measured && self.chosen_place().takes_a_target() {
            hints.push(("T", "target"));
        }
        if is_measured && !self.is_worked_out(self.chosen_place()) {
            hints.extend([("i", "correct"), ("dd", "drop the last")]);
        }
        hints.push(("u", "undo"));
        if !self.is_tape_due() {
            hints.push(("o", "measure all"));
        }
        let shape = if self.health.is_shape { "back" } else { "shape" };
        hints.extend([("S", shape), ("O", "add a measure"), ("z", "hide")]);
        hints.extend(self.health.watch.is_connected.then_some(("r", "fetch")));
        hints.push(("c", "ask"));
        hints
    }

    fn told_while_measuring(&self) -> Option<&'static str> {
        let typed = self.health.typed.filter(|_| self.is_on_health())?;
        Some(match typed.asks {
            Asks::Value => typed.place.how_to_measure(),
            Asks::Correct(_) => "Empty leaves it as it was",
            Asks::Target => "Empty takes the target away",
            Asks::Height if typed.place != BodyPlace::BodyFat => "The waist is compared with your height",
            Asks::Height | Asks::Sex => "Body fat is worked out from height, sex, waist and neck",
        })
    }

    fn hints_on_item(&self, reference: &str) -> Vec<(&'static str, &'static str)> {
        let item = self.item(reference);
        let mut hints = vec![("?", "all keys"), ("a", "add")];
        if item.is_some_and(|item| item.state != ItemState::Done) {
            hints.push(("Space", self.space_does()));
        }
        hints.extend([("r", "rate"), ("i", "edit")]);
        if item.is_some_and(|item| item.link.is_some()) {
            hints.push(("gx", "open the link"));
        }
        if let Some(back) = self.one_step_back() {
            hints.push(("<", back));
        }
        if let Some(item) = item {
            hints.push(("w", if Thought::wanted_for(item) == Thought::Why { "why" } else { "remember" }));
        }
        hints.extend([("dd", "drop"), ("u", "undo"), ("c", "ask")]);
        hints
    }

    pub fn one_step_back(&self) -> Option<&'static str> {
        match self.selected_item()?.state {
            ItemState::Done => Some("back to now"),
            ItemState::Now => Some("back to want"),
            ItemState::Want => None,
        }
    }

    fn carrying_told(&self) -> Option<String> {
        if self.is_on_board() {
            return self.carried_project_told();
        }
        let page = &self.tasks;
        let carrying = page.carrying.as_ref()?;
        let title = &carrying.title;
        let keys = if carrying.is_by_keys { ". Enter puts it here, Esc cancels" } else { "" };
        let lane = |id: &RowId| {
            let key = page.key_above(id).filter(|_| page.has_lanes())?;
            Some(key.title(&self.data.tasks, self.data.today.day)).filter(|title| !title.is_empty())
        };
        Some(match &carrying.spot {
            None if carrying.is_by_keys => {
                format!("Carry {title}: hjkl move it, Enter puts it there, Esc cancels")
            }
            None if page.view() == TasksView::Matrix => {
                format!("Drop it in another field or on a list: {title}")
            }
            None if page.has_lanes() => format!("Drop it between two cards or on a list: {title}"),
            None => format!("Drop it on a list, a group or between two lines: {title}"),
            Some(Spot::On(id)) => format!("Move to {}: {title}{keys}", self.title_of(id)),
            Some(Spot::Before(id) | Spot::After(id)) => match &carrying.what {
                Carried::List(_) => format!("Move the list {title} here"),
                Carried::Filter(_) => format!("Move the filter {title} here"),
                Carried::Section(_) => format!("Move the column {title} here"),
                Carried::Tasks(_) => match lane(id) {
                    Some(lane) => format!("Move to {lane}: {title}{keys}"),
                    None => format!("Move here: {title}{keys}"),
                },
            },
        })
    }

    fn paint_footer(&self, canvas: &mut Canvas<'_, '_>, area: Area) {
        let palette = canvas.palette;
        let mut end = area.right();
        if self.is_demo {
            end = canvas.right(end, area.y, "demo data", Ink::new(palette.warn)) - 2;
        }
        if let Some(sign) = self.sign.as_ref().filter(|_| canvas.area().width >= LEAST_FOR_A_SIGN) {
            let (right, paper) = (end, palette.accent);
            let key =
                Area::new(end - KEY_OF_THE_WINDOW.len() as i32, area.y, KEY_OF_THE_WINDOW.len() as i32, 1);
            canvas.fill(key, paper);
            canvas.text(key.x, area.y, KEY_OF_THE_WINDOW, Ink::new(palette.on(paper)).bold());
            let ink = match sign.how {
                How::Warn => Ink::new(palette.warn).bold(),
                How::Good => Ink::new(palette.good),
                _ => Ink::new(palette.text),
            };
            end = canvas.right(key.x - 2, area.y, &sign.text, ink);
            self.mark(Area::new(end, area.y, right - end, 1), Hit::Key(Act::Ask));
            end -= 2;
        }
        if !self.pending_keys.is_empty() {
            end = canvas.right(end, area.y, &self.pending_keys, Ink::new(palette.accent).bold()) - 2;
        }
        let room = end - area.x;
        let is_measuring = self.is_on_health() && self.health.typed.is_some();
        let reminding = self.reminding.as_ref().filter(|reminding| !reminding.is_open);
        if let Some(hint) = self.writing_hint.as_ref().filter(|hint| hint.is_problem || reminding.is_none()) {
            let color = if hint.is_problem { palette.warn } else { palette.muted };
            let x = canvas.text(area.x, area.y, &canvas.fit(&hint.text, room), Ink::new(color)) + 3;
            let leave = Area::new(x, area.y, canvas.width_of("Esc leave"), 1);
            if is_measuring && hint.is_problem && leave.right() <= end {
                let x = canvas.text(x, area.y, "Esc", Ink::new(palette.bright));
                canvas.text(x + 1, area.y, "leave", Ink::new(palette.muted));
                self.mark(leave, Hit::Key(Act::Close));
            }
            return;
        }
        if let Some(text) = self.carrying_told() {
            canvas.text(area.x, area.y, &canvas.fit(&text, room), Ink::new(palette.accent));
            return;
        }
        if let Some(text) = self.draft_told() {
            canvas.text(area.x, area.y, &canvas.fit(&text, room), Ink::new(palette.accent));
            return;
        }
        if let Some(moving) = &self.habits.moving {
            let text = match &moving.spot {
                Some((target, _)) => {
                    let part = self.habit(target).and_then(|habit| habit.part_of_day);
                    let own = self.habit(&moving.reference).and_then(|habit| habit.part_of_day);
                    let title = PartOfDay::title(part).to_lowercase();
                    let place = if part == own { "here".to_owned() } else { format!("to {title}") };
                    format!("Move {place}: {}", moving.title)
                }
                None => format!("Drop it above or below another habit: {}", moving.title),
            };
            canvas.text(area.x, area.y, &canvas.fit(&text, room), Ink::new(palette.accent));
            return;
        }
        if let Some(drag) = &self.drag {
            let text = match self.hovered_day {
                Some(day) => format!("Move to {}: {}", day.strftime("%A, %-d %B"), drag.title),
                None => format!("Drop it on a day: {}", drag.title),
            };
            canvas.text(area.x, area.y, &canvas.fit(&text, room), Ink::new(palette.accent));
            return;
        }
        let line = if self.is_line_below { area } else { Area { y: area.y - 1, ..area } };
        let is_told = reminding.is_some() || self.message.is_some();
        if !is_told {
            pages::goals::birth::paint_what_is_kept(canvas, line, self);
        }
        if is_told && !is_measuring {
            canvas.fill(line, palette.base);
            self.hits.borrow_mut().insert(0, (line, Hit::Nothing));
            self.paint_told(canvas, line, if self.is_line_below { room } else { area.width });
            if self.is_line_below {
                return;
            }
        }
        if self.issue_count > 0 {
            let sign = format!("{}: life check", counted(self.issue_count, "problem"));
            end = canvas.right(end, area.y, &sign, Ink::new(palette.warn)) - 2;
        }
        if let Some(waits) = &self.waits {
            let after = canvas.right(end, area.y, KEY_OF_WAITING, Ink::new(palette.bright)) - 1;
            let start = canvas.right(after, area.y, &waits.sign(), Ink::new(palette.warn));
            canvas.press(Area::new(start, area.y, end - start, 1), Act::Waiting);
            end = start - 2;
        }
        let mut hints = self.hints();
        if hints.first().is_some_and(|(key, _)| *key == FOR_ALL_KEYS) {
            hints.insert(1, (TO_FIND, "find"));
        }
        let mut x = area.x;
        for (key, does) in hints {
            if x + canvas.width_of(key) + canvas.width_of(does) + 1 > end {
                break;
            }
            let start = x;
            x = canvas.text(x, area.y, key, Ink::new(palette.text)) + 1;
            let end_of_hint = canvas.text(x, area.y, does, Ink::new(palette.muted));
            let keys = keys_shown(key);
            for (at, one, act) in &keys {
                let place = Area::new(start + canvas.width_of(&key[..*at]), area.y, canvas.width_of(one), 1);
                canvas.press(place, *act);
            }
            if let Some(act) = act_of_words(&keys) {
                canvas.press(Area::new(x - 1, area.y, end_of_hint - x + 1, 1), act);
            }
            x = end_of_hint + 3;
        }
        if let Some(told) = self.told_while_measuring().filter(|told| x + canvas.width_of(told) <= end) {
            canvas.text(x, area.y, told, Ink::new(palette.accent));
        }
    }

    fn paint_told(&self, canvas: &mut Canvas<'_, '_>, line: Area, room: i32) {
        let palette = canvas.palette;
        canvas.legible_on(Some(palette.base));
        self.paint_told_on_base(canvas, line, room);
        canvas.legible_on(None);
    }

    fn paint_told_on_base(&self, canvas: &mut Canvas<'_, '_>, line: Area, room: i32) {
        let palette = canvas.palette;
        if let Some(reminding) = self.reminding.as_ref().filter(|reminding| !reminding.is_open) {
            let text = format!("♪ {}: {}", reminding.title, reminding.when);
            canvas.text(line.x, line.y, &canvas.fit(&text, room), Ink::new(palette.accent).bold());
            return;
        }
        if let Some(message) = &self.message {
            let color = if message.is_problem { palette.warn } else { palette.good };
            let (said, keys) = message.text.split_at(said::before_keys(&message.text));
            let keys = canvas.fit(keys, room - canvas.width_of(said).min(SHORTEST_SAID));
            let said = canvas.fit(said, room - canvas.width_of(&keys));
            let x = canvas.text(line.x, line.y, &said, Ink::new(color));
            canvas.hint(x, line.y, &keys, Ink::new(color));
        }
    }

    pub fn is_listed_here(&self, entry: &Entry) -> bool {
        !(self.is_on_cockpit() && entry.is_kept_for_a_project())
    }

    pub fn is_told(&self, told: Where) -> bool {
        if told == Where::BesideVoxtype {
            return self.hears_voxtype && !self.is_focused;
        }
        told.holds(
            self.page,
            self.is_focused,
            self.tasks.view(),
            self.tasks.views.projects(),
            self.goals_view(),
        )
    }

    fn paint_help(&self, canvas: &mut Canvas<'_, '_>, area: Area) {
        const GAP: i32 = WIDTH_OF_KEYS as i32;
        const KEYS_WIDTH: i32 = GAP + WIDTH_OF_HELP as i32 + 1;
        const RECIPES_GAP: i32 = 17;
        const RECIPES_WIDTH: i32 = 62;
        const BESIDE_FROM: i32 = 90;
        let palette = canvas.palette;
        let keys = help_lines(|told| self.is_told(told));
        let recipes: Vec<(&str, &str)> =
            RECIPES.iter().map(|recipe| (recipe.makes, recipe.example)).collect();
        let columns = ((area.width - 6) / KEYS_WIDTH).clamp(1, 2);
        let fits_beside = area.width >= BESIDE_FROM && area.height >= keys.len() as i32 + 5;
        let rows = if fits_beside {
            keys.len().max(recipes.len()) as i32
        } else {
            (keys.len() as i32 + columns - 1) / columns
        };
        let width = if fits_beside { KEYS_WIDTH + RECIPES_WIDTH } else { columns * KEYS_WIDTH } + 6;
        let (width, height) = (width.min(area.width), (rows + 6).min(area.height));
        let window = Area::new((area.width - width) / 2, (area.height - height) / 2, width, height);
        self.forget_hits();
        canvas.fill(window, palette.base);
        card(canvas, window);
        let top = window.y + 1;
        let is_cut = top + 2 + rows > window.bottom() - 1;
        let end = window.bottom() - 1 - i32::from(is_cut);
        canvas.text(window.x + 3, top, "Keys", Ink::new(palette.accent).bold());
        let line = |canvas: &mut Canvas<'_, '_>, (x, y): (i32, i32), [name, text]: [&str; 2], gap: i32| {
            let room = window.right() - 1 - x;
            if y < end {
                canvas.text(x, y, &canvas.fit(name, room), Ink::new(palette.bright));
                canvas.text(x + gap, y, &canvas.fit(text, room - gap), Ink::new(palette.muted));
            }
        };
        if is_cut {
            let more = canvas.fit("↓ more in a taller window", window.width - 4);
            canvas.text(window.x + 3, end, &more, Ink::new(palette.muted));
        }
        for (index, HelpLine { shown, does, act }) in keys.iter().enumerate() {
            let (column, row) = (index as i32 / rows, index as i32 % rows);
            let (x, y) = (window.x + 3 + column * KEYS_WIDTH, top + 2 + row);
            line(canvas, (x, y), [shown, does], GAP);
            if let Some(act) = act.filter(|_| y < end) {
                self.mark(Area::new(x, y, KEYS_WIDTH - 1, 1), Hit::Key(act));
            }
        }
        self.mark(window, Hit::Nothing);
        if fits_beside {
            let x = window.x + 3 + KEYS_WIDTH;
            canvas.text(x, top, "Press a and type", Ink::new(palette.accent).bold());
            for (index, (makes, example)) in recipes.iter().enumerate() {
                line(canvas, (x, top + 2 + index as i32), [makes, example], RECIPES_GAP);
            }
        }
    }
}

impl Screen {
    fn light_what_changed(&self, canvas: &mut Canvas<'_, '_>) {
        let strength = if self.is_lit_softly { LIGHT_OF_A_CHANGE / 2.0 } else { LIGHT_OF_A_CHANGE };
        for (area, hit) in self.hits.borrow().iter().filter(|_| !self.lit.is_empty()) {
            if matches!(hit, Hit::Row(row) if self.lit.contains(row)) {
                canvas.light(*area, canvas.palette.good, strength);
            }
        }
    }

    fn dim_the_page(&self, canvas: &mut Canvas<'_, '_>, area: Area) {
        if self.cover == Cover::Nothing && !self.help {
            return;
        }
        let chosen = self.chosen_place.get().filter(|_| self.cover == Cover::Line);
        let told = self.message.is_some().then(|| Area::new(0, area.height - 2, area.width, 1));
        let bright: Vec<Area> = chosen.into_iter().chain(told).collect();
        canvas.dim(area, &bright);
    }

    pub fn inside(area: Area) -> (i32, Area, Area) {
        let side = if area.width >= 80 { 3 } else { 1 };
        let content = Area::new(side, 1, area.width - 2 * side, area.height - 3);
        (side, content, Area::new(content.x, content.y + 2, content.width, content.height - 2))
    }
}

impl Component for Screen {
    fn paint(&self, painter: &mut Painter<'_>) {
        self.forget_hits();
        self.chosen_place.set(None);
        let mut canvas = Canvas::new(painter, self.palette, self.reveal);
        let area = canvas.area();
        canvas.fill(area, self.palette.base);
        if area.width < 24 || area.height < 8 {
            canvas.centered(area, area.height / 2, "Make the window bigger", Ink::new(self.palette.muted));
            return;
        }
        let (side, content, body) = Self::inside(area);
        if let Some(showing) = &self.mountains.victory {
            showing.paint(&mut canvas, self.squares == Squares::Joined);
            consent::paint(&mut canvas, area, self);
            reminder::paint(&mut canvas, area, self);
            alarm::paint(&mut canvas, area, self);
            return;
        }
        if self.is_focused {
            pages::focus::paint(&mut canvas, Area::new(0, 0, area.width, area.height - 2), self);
        } else {
            self.paint_header(&mut canvas, content);
            match self.page {
                _ if self.sign_picker.is_some() || self.birth.is_some() => {
                    pages::goals::paint_a_birth(&mut canvas, body, self);
                }
                Page::Cockpit => pages::cockpit::paint(&mut canvas, body, self),
                Page::Tasks => pages::tasks::paint(&mut canvas, body, self),
                Page::Calendar => pages::calendar::paint(&mut canvas, body, self),
                Page::Journal => pages::journal::paint(&mut canvas, body, self),
                Page::Goals => {
                    pages::goals::paint_switch(&mut canvas, Area { y: body.y - 1, height: 1, ..body }, self);
                    pages::goals::paint(&mut canvas, body, self);
                }
                Page::Health => pages::health::paint(&mut canvas, body, self),
                Page::Money => pages::money::paint(&mut canvas, body, self),
                Page::Library => pages::library::paint(&mut canvas, body, self),
                Page::Review => pages::review::paint(&mut canvas, body, self),
                Page::Projects => pages::projects::paint(&mut canvas, body, self),
            }
        }
        self.paint_footer(&mut canvas, Area::new(side + 1, area.height - 1, content.width - 2, 1));
        let keys = canvas.take_keys().into_iter().map(|(area, act)| (area, Hit::Key(act)));
        drop(self.hits.borrow_mut().splice(..0, keys));
        pages::small_month::paint_picker(&mut canvas, area, self);
        pages::calendar::paint_question(&mut canvas, area, self);
        self.dim_the_page(&mut canvas, area);
        self.light_what_changed(&mut canvas);
        if self.help {
            self.paint_help(&mut canvas, area);
        }
        consent::paint(&mut canvas, area, self);
        reminder::paint(&mut canvas, area, self);
        alarm::paint(&mut canvas, area, self);
    }
}

pub const fn action_of_need(need_type: NeedType) -> &'static str {
    match need_type {
        NeedType::Bill => "open bill",
        NeedType::Budget => "open budget",
        NeedType::Deadline | NeedType::Behind => "open goal",
        NeedType::Ask => "ask again",
        NeedType::Review => "write",
        NeedType::Tape => "measure",
        NeedType::Weigh => "weigh in",
        NeedType::Balances => "count",
        NeedType::Rate => "type the rate",
    }
}

pub fn can_be_skipped(entry: &Entry) -> bool {
    entry.comes_from_a_series() && entry.state == EntryState::Open
}

pub fn counted(count: usize, noun: &str) -> String {
    life_core::need::counted(count as i64, noun)
}
