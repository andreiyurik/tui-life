use super::carry::LINES_A_WHEEL_STEP;
use super::tasks::told;
use super::{Typing, Ui};
use crate::focus::FocusView;
use crate::keys::{Act, on_us_layout};
use crate::page::Page;
use crate::screen::{Drag, Hit, Picker, RowId, Screen};
use crate::tasks::Column;
use crate::timegrid::{Place, later};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::Change;
use life_core::action::move_every_one;
use life_core::event::Value;
use life_core::layout::us_key;
use life_core::project::Project;
use life_core::repeat::Repeat;
use life_core::views::GoalsView;
use opentui::prelude::*;
use std::time::{Duration, Instant};

const WHEEL_PAUSE: Duration = Duration::from_millis(90);
const SECOND_CLICK: Duration = Duration::from_millis(600);

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Press {
    pub x: i32,
    pub y: i32,
    pub hit: Hit,
    pub place: Option<Place>,
    pub was_chosen: bool,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct DayClicked {
    place: (i32, i32),
    day: Date,
    at: Instant,
}

fn entry_of(hit: &Hit) -> Option<&str> {
    match hit {
        Hit::Row(RowId::Entry(reference) | RowId::Leftover(reference)) | Hit::Box(reference) => {
            Some(reference)
        }
        _ => None,
    }
}

fn day_of(hit: &Hit) -> Option<Date> {
    match hit {
        Hit::Day(day) | Hit::Place(Place::Day(day)) => Some(*day),
        _ => None,
    }
}

const KEYS_OF_THE_PICKER: &str = "hjkltegGq[]>? ";
const DAYS_BEGUN_WITH_A_KEY: [&str; 13] = [
    "today",
    "tomorrow",
    "thursday",
    "tuesday",
    "january",
    "june",
    "july",
    "понедельник",
    "пн",
    "послезавтра",
    "пятница",
    "пятницу",
    "пт",
];

fn begins_a_day(typed: &str) -> bool {
    DAYS_BEGUN_WITH_A_KEY.iter().any(|day| day.starts_with(typed))
}

impl Ui {
    pub(super) fn point(&self, event: &MouseEvent) {
        let (x, y) = (i32::from(event.x), i32::from(event.y));
        let hit = self.0.screen.with(|screen| screen.hit(x, y));
        if self.0.screen.with(|screen| screen.help) {
            self.point_at_help(event.kind, x, y, hit);
            return;
        }
        if self.is_asking() && !self.is_reminding() {
            self.point_at_question(event, hit);
            return;
        }
        let hit = match event.kind {
            MouseEventKind::Down(MouseButton::Left) => self.day_clicked_again(x, y, hit),
            MouseEventKind::Up(MouseButton::Left) => self.day_still_pressed(x, y, hit),
            _ => hit,
        };
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) if self.marks_with(event.modifiers, hit.as_ref()) => {}
            MouseEventKind::Down(MouseButton::Left) => self.press_on(x, y, hit),
            MouseEventKind::Down(MouseButton::Right) => self.open_menu(hit),
            MouseEventKind::Drag(MouseButton::Left) => self.drag_over(x, y, hit.as_ref()),
            MouseEventKind::Up(MouseButton::Left) => self.release_on(hit.as_ref()),
            MouseEventKind::Moved => self.hover(hit.as_ref().and_then(day_of)),
            MouseEventKind::ScrollUp if hit == Some(Hit::Sun) => self.wheel_on_sun(Act::Longer),
            MouseEventKind::ScrollDown if hit == Some(Hit::Sun) => self.wheel_on_sun(Act::Shorter),
            MouseEventKind::ScrollUp if self.is_over_columns() => self.wheel_column(x, y, -1),
            MouseEventKind::ScrollDown if self.is_over_columns() => self.wheel_column(x, y, 1),
            MouseEventKind::ScrollLeft if self.is_over_columns() => self.wheel_sideways(-1),
            MouseEventKind::ScrollRight if self.is_over_columns() => self.wheel_sideways(1),
            MouseEventKind::ScrollUp if self.is_over_board() => self.wheel_on_board(x, y, -1),
            MouseEventKind::ScrollDown if self.is_over_board() => self.wheel_on_board(x, y, 1),
            MouseEventKind::ScrollUp if self.is_over_calendar() => self.wheel_over_calendar(x, y, -1),
            MouseEventKind::ScrollDown if self.is_over_calendar() => self.wheel_over_calendar(x, y, 1),
            MouseEventKind::ScrollUp if self.wheel_on_library(x, y, -1, false) => {}
            MouseEventKind::ScrollDown if self.wheel_on_library(x, y, 1, false) => {}
            MouseEventKind::ScrollLeft if self.wheel_on_library(x, y, -1, true) => {}
            MouseEventKind::ScrollRight if self.wheel_on_library(x, y, 1, true) => {}
            MouseEventKind::ScrollUp if self.wheel_on_list(x, y, -1) => {}
            MouseEventKind::ScrollDown if self.wheel_on_list(x, y, 1) => {}
            MouseEventKind::ScrollUp if self.wheel_on_mountains(-1) => {}
            MouseEventKind::ScrollDown if self.wheel_on_mountains(1) => {}
            MouseEventKind::ScrollUp if self.wheel_on_money(x, y, -1) => {}
            MouseEventKind::ScrollDown if self.wheel_on_money(x, y, 1) => {}
            MouseEventKind::ScrollUp => self.wheel(hit.as_ref(), -1),
            MouseEventKind::ScrollDown => self.wheel(hit.as_ref(), 1),
            _ => {}
        }
    }

    fn point_at_help(&self, kind: MouseEventKind, x: i32, y: i32, hit: Option<Hit>) {
        match (kind, hit) {
            (MouseEventKind::Down(MouseButton::Left), Some(hit)) => {
                *self.0.press.borrow_mut() = Some(Press { x, y, hit, place: None, was_chosen: false });
            }
            (MouseEventKind::Down(MouseButton::Left), None) => {
                self.0.press.take();
                self.0.screen.update(|screen| screen.help = false);
            }
            (MouseEventKind::Up(MouseButton::Left), hit) => {
                let press = self.0.press.take().filter(|press| hit.as_ref() == Some(&press.hit));
                if let Some(Press { hit: Hit::Key(act), .. }) = press {
                    self.perform(act);
                }
            }
            _ => {}
        }
    }

    fn day_clicked_again(&self, x: i32, y: i32, hit: Option<Hit>) -> Option<Hit> {
        let now = self.0.app.now();
        let last = self.0.clicked_day.take();
        let day = match hit {
            Some(Hit::Day(day)) if self.is_on_journal() && !self.is_picking() => day,
            _ => return hit,
        };
        let first = last.filter(|last| last.place == (x, y) && now.duration_since(last.at) < SECOND_CLICK);
        let day = first.map_or(day, |first| first.day);
        self.0.clicked_day.set(Some(DayClicked { place: (x, y), day, at: now }));
        Some(Hit::Day(day))
    }

    fn day_still_pressed(&self, x: i32, y: i32, hit: Option<Hit>) -> Option<Hit> {
        let press = self.0.press.borrow();
        let same = press.as_ref().filter(|press| (press.x, press.y) == (x, y));
        same.map(|press| press.hit.clone()).filter(|hit| matches!(hit, Hit::Day(_))).or(hit)
    }

    fn day_to_drop_on(&self, dragged: &str, hit: Option<&Hit>) -> Option<Date> {
        let hit = hit?;
        day_of(hit).or_else(|| {
            self.0.screen.with(|screen| {
                let day = screen.data.journal.day;
                let entries = &screen.data.journal.entries;
                let is_there = |task: &str| entries.iter().any(|entry| entry.reference == task);
                let is_the_day = match hit {
                    Hit::AddHere => true,
                    Hit::Row(RowId::Entry(task)) | Hit::Box(task) => is_there(task),
                    _ => false,
                };
                (screen.is_on_journal() && is_the_day && !is_there(dragged)).then_some(day)
            })
        })
    }

    fn hover(&self, day: Option<Date>) {
        if self.0.screen.with(|screen| screen.hovered_day != day) {
            self.0.screen.update(|screen| screen.hovered_day = day);
        }
    }

    pub(super) fn forget_pointer(&self) {
        if self.0.screen.with(|screen| screen.drag.is_none()) {
            self.hover(None);
        }
    }

    fn wheel_on_sun(&self, act: Act) {
        if !self.is_soon_after_a_wheel() {
            self.perform(act);
        }
    }

    fn wheel_sideways(&self, by: isize) {
        if self.is_soon_after_a_wheel() {
            return;
        }
        if self.is_on_timeline() {
            self.0.screen.update(|screen| {
                let timeline = &screen.tasks.timeline;
                timeline.start_at(later(timeline.window().first, by as i64));
            });
        } else {
            self.turn_side(by);
        }
    }

    pub(super) fn is_soon_after_a_wheel(&self) -> bool {
        let now = self.0.app.now();
        let is_soon = self.0.wheeled_at.get().is_some_and(|last| now.duration_since(last) < WHEEL_PAUSE);
        if !is_soon {
            self.0.wheeled_at.set(Some(now));
        }
        is_soon
    }

    fn wheel_over_calendar(&self, x: i32, y: i32, by: i32) {
        if !(self.wheel_turns_pages(x, y) && self.is_soon_after_a_wheel()) {
            self.wheel_on_calendar(x, y, by);
        }
    }

    fn wheel_on_list(&self, x: i32, y: i32, by: i32) -> bool {
        let list = self.0.screen.with(|screen| screen.list_at(x, y));
        if let Some(list) = list {
            self.0.screen.update(|screen| screen.turn_list(list, by * LINES_A_WHEEL_STEP));
        }
        list.is_some()
    }

    fn wheel(&self, hit: Option<&Hit>, by: i32) {
        let is_calendar = matches!(hit, Some(Hit::Day(_) | Hit::Month(_) | Hit::Today | Hit::Calendar));
        if is_calendar && !self.is_soon_after_a_wheel() {
            self.browse(by);
        }
    }

    fn is_over_board(&self) -> bool {
        self.is_on_board() && !self.is_picking()
    }

    fn is_over_calendar(&self) -> bool {
        self.is_on_calendar() && !self.is_picking()
    }

    fn press_on(&self, x: i32, y: i32, hit: Option<Hit>) {
        let place = self.0.screen.with(|screen| screen.place_at(x, y));
        let is_on_timeline = self.is_on_timeline() && !self.is_picking();
        if (self.is_over_calendar() || is_on_timeline) && self.put_with_a_click(place) {
            return;
        }
        if hit.is_none() && self.is_asking_which() {
            self.perform(Act::Close);
            return;
        }
        let Some(hit) = hit else {
            self.close_picker();
            return;
        };
        let was_chosen = match &hit {
            Hit::Row(id) => self.selected().as_ref() == Some(id),
            Hit::FirstDay(task) | Hit::LastDay(task) => self.selected() == Some(RowId::Entry(task.clone())),
            Hit::Day(day) => self.selected() == Some(RowId::Calendar) && self.shown_day() == *day,
            _ => false,
        };
        let is_over_calendar = self.is_over_calendar();
        let was_chosen = match () {
            () if is_over_calendar => self.press_on_calendar(&hit),
            () if is_on_timeline => self.press_on_timeline(&hit, y) || was_chosen,
            () => was_chosen,
        };
        match &hit {
            Hit::Column(column) => self.focus_column(*column),
            Hit::Page(page) => self.go(*page),
            Hit::FirstDay(task) | Hit::LastDay(task) => {
                self.select(Some(RowId::Entry(task.clone())));
            }
            Hit::TasksView(_) | Hit::Side(_) | Hit::AddTo(_) => {}
            Hit::AddHere | Hit::NewSection | Hit::Rules(_) | Hit::Nothing => {}
            Hit::OnHabit(..) | Hit::Habits | Hit::Library(_) | Hit::Ask(_) | Hit::OnGoal(..) => {}
            Hit::OnBigGoal(..) | Hit::OnBirth(_) | Hit::Sign(_) | Hit::GoalsView(_) => {}
            Hit::OnCockpit(_) | Hit::OnReview(_) | Hit::OnMoney(_) | Hit::OnDesk(_) => {}
            Hit::OnBoard(_) => {}
            Hit::HabitMonth(by) => {
                self.turn_period();
                self.browse_habit(*by);
            }
            Hit::Today if is_on_timeline => {}
            Hit::Timer => self.show_timer(),
            Hit::Sun | Hit::Statistics(..) | Hit::FocusTime => {}
            Hit::ShowOnGoals(_) | Hit::ShowTasks(_) | Hit::ShowTask(_) | Hit::Hours(_) => {}
            Hit::Row(_) if self.holds_a_task() => {}
            _ if is_over_calendar => {}
            Hit::Key(_) | Hit::Turn(..) | Hit::List(_) => {}
            Hit::Act(_)
            | Hit::Answer(_)
            | Hit::Alarm(_)
            | Hit::Consent(_)
            | Hit::Box(_)
            | Hit::Fold(_)
            | Hit::Chip(_)
            | Hit::Drop(_) => {}
            Hit::Row(id) if self.would_slide(id) => {}
            Hit::Row(id) => self.select(Some(id.clone())),
            Hit::Month(by) => self.browse(*by),
            Hit::Today if self.is_picking() => self.pick(self.today()),
            Hit::Today => {
                self.jump();
                self.open_day(self.today());
            }
            Hit::Day(day) if self.is_picking() => self.pick(*day),
            Hit::Day(day) => {
                self.select(Some(RowId::Calendar));
                self.show_day(*day);
            }
            Hit::Calendar => {
                if !self.is_picking() {
                    self.select(Some(RowId::Calendar));
                }
            }
            Hit::Thing(..) | Hit::Edge(..) | Hit::Place(_) | Hit::More(_) | Hit::View(_) | Hit::Period(_) => {
            }
        }
        *self.0.press.borrow_mut() = Some(Press { x, y, hit, place, was_chosen });
    }

    fn drag_over(&self, x: i32, y: i32, hit: Option<&Hit>) {
        let started = self.0.press.borrow().clone();
        let Some(press) = started else { return };
        if self.is_over_calendar() {
            self.drag_on_calendar(&press, x, y);
            return;
        }
        if self.is_on_timeline() && !self.is_picking() {
            self.drag_on_timeline(&press, x, y, hit);
            return;
        }
        if self.is_over_board() {
            let is_carrying = self.0.screen.with(|screen| screen.board.carried.is_some());
            if hit != Some(&press.hit) && (press.x, press.y) != (x, y) || is_carrying {
                self.carry_project(&press.hit, hit);
            }
            return;
        }
        if self.is_on_tasks() {
            let has_moved = hit != Some(&press.hit) && (press.x, press.y) != (x, y);
            let is_carrying = self.0.screen.with(|screen| screen.tasks.carrying.is_some());
            if (has_moved || is_carrying) && !self.is_picking() {
                self.carry(&press.hit, hit);
                self.scroll_while_carrying(x, y, hit);
            }
            return;
        }
        if self.drag_habit(x, y, &press.hit, hit) {
            return;
        }
        if self.0.screen.with(|screen| screen.drag.is_none()) {
            let Some(reference) = entry_of(&press.hit) else { return };
            if hit == Some(&press.hit) || (press.x, press.y) == (x, y) || self.is_picking() {
                return;
            }
            let Some(title) = self.entry_now(reference).map(|entry| entry.text) else { return };
            let reference = reference.to_owned();
            if !self.0.screen.with(|screen| screen.shows_calendar()) {
                self.open_picker_for(&reference);
            }
            self.0.screen.update(|screen| screen.drag = Some(Drag { reference, title }));
        }
        let dragged = self.0.screen.with(|screen| screen.drag.as_ref().map(|drag| drag.reference.clone()));
        self.hover(dragged.and_then(|dragged| self.day_to_drop_on(&dragged, hit)));
    }

    fn release_on(&self, hit: Option<&Hit>) {
        let Some(press) = self.0.press.borrow_mut().take() else { return };
        if (self.is_over_calendar() || self.is_on_timeline()) && self.release_on_calendar() {
            return;
        }
        if self.is_over_board() && self.put_down_project() {
            return;
        }
        if self.drop_habit() {
            return;
        }
        let drag = self.0.screen.with(|screen| screen.drag.clone());
        if let Some(drag) = drag {
            self.0.screen.update(|screen| {
                screen.drag = None;
                screen.hovered_day = None;
            });
            if let Some(day) = self.day_to_drop_on(&drag.reference, hit) {
                self.close_picker();
                self.move_entry(&drag.reference, day);
            }
            return;
        }
        if self.put_down() || hit != Some(&press.hit) {
            return;
        }
        let row = match &press.hit {
            Hit::Row(id) => Some(id.clone()),
            _ => None,
        };
        let is_again = row.is_some() && *self.0.clicked.borrow() == row;
        *self.0.clicked.borrow_mut() = row;
        let is_second_click = press.was_chosen && is_again;
        match &press.hit {
            Hit::Key(act) => {
                self.perform(*act);
                return;
            }
            Hit::Turn(list, by) => {
                self.0.screen.update(|screen| screen.turn_list(*list, *by));
                return;
            }
            _ => {}
        }
        if self.click_on_library(&press.hit, is_second_click) {
            return;
        }
        match press.hit {
            Hit::TasksView(view) => self.show_tasks_view(view),
            Hit::Side(by) => self.turn_side(by),
            Hit::AddTo(key) => self.add_to(key),
            Hit::AddHere => {
                self.select(Some(RowId::Calendar));
                self.open_capture(Typing::New, "");
            }
            Hit::NewSection => self.name_a_section(),
            Hit::Rules(key) => {
                self.select(Some(RowId::Group(key)));
                self.choose_rule();
            }
            Hit::FirstDay(task) | Hit::LastDay(task) => {
                self.click_on_tasks(RowId::Entry(task), press.was_chosen);
            }
            Hit::Period(by) if self.is_on_timeline() => {
                self.turn_period();
                self.turn_days(i64::from(by));
            }
            Hit::Today if self.is_on_timeline() => self.go_on_timeline(self.today()),
            Hit::Place(Place::Day(_)) if self.is_on_timeline() => {
                if press.was_chosen {
                    self.open_capture(Typing::New, "");
                }
            }
            Hit::Row(id) if self.is_on_tasks() => self.click_on_tasks(id, press.was_chosen),
            Hit::Box(task) if self.is_on_tasks() || self.is_on_calendar() => self.finish_clicked(task),
            Hit::Box(task) => self.finish_in_its_list(&task),
            Hit::Fold(task) => {
                self.select(Some(RowId::Entry(task)));
                self.perform(Act::Fold);
            }
            Hit::Chip(detail) => {
                self.focus_column(Column::Details);
                let row = RowId::Detail(detail.clone());
                if self.shows(&row) {
                    self.select(Some(row));
                }
                self.change_detail(&detail);
            }
            Hit::Act(act) if self.is_on_calendar() => self.perform(act),
            Hit::Answer(answer) => self.answer(answer),
            Hit::Alarm(is_again) => self.answer_alarm(is_again),
            Hit::Consent(answer) => self.consent(answer),
            Hit::ShowOnGoals(id) => self.show_on_goals(id),
            Hit::Hours(by) => self.0.screen.update(|screen| screen.calendar.wheel(Column::Tasks, by)),
            _ if self.is_over_calendar() => self.click_on_calendar(press),
            Hit::Statistics(period, day) if self.is_on_focus_statistics() => self.look_at(period, day),
            Hit::Statistics(period, day) => self.open_statistics(period, day),
            Hit::Sun => self.perform(Act::Open),
            Hit::FocusTime => self.show_look(FocusView::FocusTime),
            Hit::ShowTasks(filter) => {
                let from = self.standing();
                self.show_filter(&filter);
                self.remember_where_from(from);
            }
            Hit::ShowTask(task) => self.show_in_list_of(&task),
            Hit::OnGoal(what, goal) => self.do_on_goal(what, &goal),
            Hit::OnBirth(what) => self.do_at_the_birth(what),
            Hit::OnBigGoal(what, goal) => self.do_on_big_goal(what, &goal),
            Hit::GoalsView(view) => {
                self.show_goals_view(view);
                if view == GoalsView::Mountains && self.0.screen.with(|screen| screen.mountains.shows_peaks) {
                    self.show_peaks(false);
                }
            }
            Hit::OnCockpit(what) => self.do_on_cockpit(what),
            Hit::OnReview(what) => self.do_on_review(what),
            Hit::OnMoney(what) => self.do_on_money(what),
            Hit::OnDesk(what) => self.do_on_desk(what),
            Hit::OnBoard(what) => self.do_on_board(what),
            Hit::Ask(typed) => self.ask_in_place(typed),
            Hit::OnHabit(what, id) => self.do_on_habit(&id, what),
            Hit::Row(RowId::Shelf(shelf)) => self.turn_shelf(shelf),
            Hit::Row(id) if self.holds_a_task() => self.offer_to_switch(&id),
            Hit::Act(Act::AddList) if !self.is_on_projects() => self.name_a_list(),
            Hit::Act(Act::AddFilter) => self.draft_a_filter(),
            Hit::Act(act) => self.perform(act),
            Hit::Day(day) if self.is_picking() => {
                self.pick(day);
                if !self.picks_for_a_series() {
                    self.confirm_picker();
                }
            }
            Hit::Row(id @ RowId::File(_)) if is_second_click => self.open_on_projects(&id),
            Hit::Row(RowId::Project(_)) if is_second_click && self.is_on_board() => self.perform(Act::Open),
            Hit::Row(_) if is_second_click => self.open_with_a_click(),
            Hit::Day(_) if press.was_chosen => self.open_capture(Typing::New, ""),
            _ => {}
        }
    }

    pub(super) fn is_picking(&self) -> bool {
        self.0.screen.with(|screen| screen.picker.is_some())
    }

    pub(super) fn shown_day(&self) -> Date {
        self.0.screen.with(|screen| screen.data.journal.day)
    }

    pub(super) fn browse(&self, months: i32) {
        self.0.screen.update(|screen| {
            let month = screen.shown_month().saturating_add(months.months());
            screen.browsed_month = Some(month);
        });
    }

    pub(super) fn open_day(&self, day: Date) {
        self.go(Page::Journal);
        self.show_day(day);
    }

    pub(super) fn enter_day(&self) {
        match self.0.screen.with(|screen| screen.first_open()) {
            Some(first) => self.select(Some(first)),
            None => self.open_capture(Typing::New, ""),
        }
    }

    pub(super) fn step_month(&self, by: i32) {
        if self.is_on_journal() {
            self.show_day(self.shown_day().saturating_add(by.months()));
        }
    }

    pub(super) fn is_on_journal(&self) -> bool {
        self.0.screen.with(|screen| screen.page == Page::Journal && !screen.is_focused)
    }

    pub(super) fn open_picker(&self) {
        let targets = self.targets();
        if targets.len() > 1 {
            let entries = self.entries(&targets);
            let day = entries.iter().filter_map(|entry| entry.day).min();
            self.show_picker(targets, told(&entries), day, false);
        } else if let Some(reference) = self.entry_reference() {
            self.open_picker_for(&reference);
        }
    }

    fn open_picker_for(&self, reference: &str) {
        let Some(entry) = self.entry_now(reference) else { return };
        let repeats = entry.is_repeating() || entry.expected;
        self.show_picker(vec![reference.to_owned()], entry.text, entry.day, repeats);
    }

    pub(super) fn show_picker_for_a_project(&self, project: &Project) {
        self.show_picker(vec![project.list.clone()], project.title.clone(), project.ask_on, false);
        self.change_picker(|picker| picker.is_about_a_project = true);
    }

    fn show_picker(&self, references: Vec<String>, title: String, day: Option<Date>, repeats: bool) {
        self.forget_half_a_command();
        let today = self.today();
        let picker = Picker {
            references,
            repeats,
            is_about_a_project: false,
            title,
            day: day.unwrap_or(today).max(today),
            typed: String::new(),
            earlier: None,
            is_refused: false,
            is_asked_to_stay: false,
        };
        self.0.screen.update(|screen| {
            screen.browsed_month = None;
            screen.hovered_day = None;
            screen.picker = Some(picker);
        });
    }

    fn picks_for_a_series(&self) -> bool {
        self.0.screen.with(|screen| screen.picker.as_ref().is_some_and(|picker| picker.repeats))
    }

    pub(super) fn close_picker(&self) {
        if self.is_picking() {
            self.0.screen.update(|screen| {
                screen.picker = None;
                screen.browsed_month = None;
            });
        }
    }

    pub(super) fn keep_the_picker_open(&self) -> bool {
        let has_typed = self
            .0
            .screen
            .with(|screen| screen.picker.as_ref().is_some_and(|picker| !picker.typed.trim().is_empty()));
        if has_typed {
            self.change_picker(|picker| picker.is_asked_to_stay = true);
        }
        has_typed
    }

    fn pick(&self, day: Date) {
        self.0.screen.update(|screen| {
            screen.browsed_month = None;
            if let Some(picker) = &mut screen.picker {
                picker.day = day;
                picker.typed.clear();
                picker.is_refused = false;
                picker.is_asked_to_stay = false;
            }
        });
    }

    pub(super) fn type_in_picker(&self, key: &KeyEvent) -> bool {
        let Some(picker) = self.0.screen.with(|screen| screen.picker.clone()) else { return false };
        let is_typing = !picker.typed.is_empty();
        let mut typed = picker.typed.clone();
        match key.code {
            _ if key.modifiers.contains(Modifiers::CTRL) || key.modifiers.contains(Modifiers::ALT) => {
                return false;
            }
            KeyCode::Backspace if is_typing => {
                typed.pop();
            }
            KeyCode::Escape if is_typing => typed.clear(),
            KeyCode::Char(letter) if is_typing => typed.push(letter),
            KeyCode::Char(letter) => {
                let KeyCode::Char(us) = on_us_layout(key).code else { return false };
                let small = letter.to_lowercase().next().unwrap_or(letter);
                let begun = picker.earlier.map(|(first, day)| (format!("{first}{small}"), day));
                if let Some((begun, day)) = begun.filter(|(begun, _)| begins_a_day(begun)) {
                    self.pick(day);
                    typed = begun;
                } else if us == 'g' {
                    let is_second =
                        picker.earlier.is_some_and(|(first, _)| us_key(first).unwrap_or(first) == 'g');
                    if is_second {
                        self.pick(picker.day.first_of_month());
                    }
                    let earlier = (!is_second).then_some((small, picker.day));
                    self.change_picker(|picker| picker.earlier = earlier);
                    return true;
                } else if KEYS_OF_THE_PICKER.contains(us) {
                    self.change_picker(|picker| picker.earlier = Some((small, picker.day)));
                    return false;
                } else if letter.is_alphanumeric() || letter == '+' {
                    typed.push(letter);
                } else {
                    return false;
                }
            }
            _ => return false,
        }
        let today = self.today();
        self.0.screen.update(|screen| {
            if let Some(picker) = &mut screen.picker {
                picker.typed = typed;
                picker.earlier = None;
                picker.is_refused = false;
                picker.is_asked_to_stay = false;
                if let Some(day) = picker.day_typed(today) {
                    picker.day = day;
                    screen.browsed_month = None;
                }
            }
        });
        true
    }

    fn change_picker(&self, change: impl FnOnce(&mut Picker)) {
        self.0.screen.update(|screen| screen.picker.as_mut().map(change));
    }

    fn refuses_what_was_typed(&self) -> bool {
        let today = self.today();
        let is_understood =
            |screen: &Screen| screen.picker.as_ref().is_none_or(|picker| picker.is_understood(today));
        if self.0.screen.with(is_understood) {
            return false;
        }
        self.change_picker(|picker| picker.is_refused = true);
        true
    }

    fn confirm_picker(&self) {
        if self.refuses_what_was_typed() {
            return;
        }
        let picker = self.0.screen.with(|screen| screen.picker.clone());
        self.close_picker();
        match picker {
            Some(Picker { references, day, is_about_a_project: true, .. }) => {
                references.first().inspect(|list| self.ask_again_on(list, day));
            }
            Some(Picker { references, day, .. }) if references.len() > 1 => {
                self.plan_tasks(&references, day, &format!("Moved to {}", self.day_told(day)));
            }
            Some(Picker { references, day, .. }) => {
                references.first().inspect(|reference| self.move_entry(reference, day));
            }
            None => {}
        }
    }

    fn move_the_series(&self) {
        if self.refuses_what_was_typed() {
            return;
        }
        let picker = self.0.screen.with(|screen| screen.picker.clone().filter(|picker| picker.repeats));
        let Some(Picker { references, day, title, .. }) = picker else { return };
        self.close_picker();
        let Some(entry) = references.first().and_then(|reference| self.entry_now(reference)) else { return };
        let series = entry.series.as_ref().map_or(Some(entry.clone()), |series| self.entry_now(series));
        let (Some(series), Some(from)) = (series, entry.day) else { return };
        let changes = move_every_one(&self.0.store.borrow(), &series, from, day);
        let rule = changes.last().and_then(|change| match change {
            Change::Set { fields, .. } => Repeat::parse(fields.get("repeat").and_then(Value::as_str)?),
            Change::Drop { .. } => None,
        });
        if changes.is_empty() {
            self.say(&format!("{title} is already planned for this day"));
        } else if self.commit(changes).is_some() {
            let rule = rule.map(|rule| rule.told()).unwrap_or_default();
            self.say(&format!("Every one moved: {title}, {rule}. Press u to undo"));
        }
    }

    pub(super) fn steer_picker(&self, act: Act) -> bool {
        let Some(day) = self.0.screen.with(|screen| screen.picker.as_ref().map(|picker| picker.day)) else {
            return false;
        };
        match act {
            Act::Left => self.pick(day.saturating_sub(1.day())),
            Act::Right => self.pick(day.saturating_add(1.day())),
            Act::Up => self.pick(day.saturating_sub(1.week())),
            Act::Down => self.pick(day.saturating_add(1.week())),
            Act::First => self.pick(day.first_of_month()),
            Act::Last => self.pick(day.last_of_month()),
            Act::PreviousPeriod => self.pick(day.saturating_sub(1.month())),
            Act::NextPeriod => self.pick(day.saturating_add(1.month())),
            Act::Today => self.pick(self.today()),
            Act::Tomorrow => self.pick(self.today().saturating_add(1.day())),
            Act::Toggle | Act::Open => self.confirm_picker(),
            Act::EditAll => self.move_the_series(),
            Act::Close | Act::Quit | Act::Move => self.close_picker(),
            _ => {}
        }
        true
    }

    fn day_told(&self, day: Date) -> String {
        if day == self.today() { "today".to_owned() } else { day.strftime("%A, %-d %B").to_string() }
    }

    fn move_entry(&self, reference: &str, day: Date) {
        let when = self.day_told(day);
        match self.entry_now(reference).filter(|entry| entry.day == Some(day)) {
            Some(entry) => self.say(&format!("{} is already planned for {when}", entry.text)),
            None => self.move_one(reference, day, &format!("Moved to {when}")),
        }
    }
}
