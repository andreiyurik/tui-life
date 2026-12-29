use super::pointer::Press;
use super::{Typing, Ui};
use crate::calendar::{Draft, Way, row_of_plan};
use crate::choices::{Choice, Pick};
use crate::details::Detail;
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{Hit, RowId, Screen, counted};
use crate::tasks::Column;
use crate::timegrid::{Grip, Place, later, moved_to};
use jiff::civil::Date;
use life_core::action::{self, When};
use life_core::hours::{DAY_LONG, STEP, UNKNOWN_LENGTH, moved_by};
use life_core::occurrence::series_and_day;
use life_core::series::days_between;
use life_core::tasks::INBOX;
use life_core::text::short_length;
use life_core::today::{Entry, EntryType};
use life_core::views::{CalendarView, Layer};
use std::time::Duration;

const PAUSE_AFTER_A_NUDGE: Duration = Duration::from_millis(700);
const LINES_A_WHEEL_STEP: i32 = 2;
const HALF_HOUR: i64 = 30;
const FIRST_TIME_OF_A_DAY: u32 = 540;

#[derive(Clone, Copy)]
pub(super) enum Nudge {
    Start(i64),
    Length(i64),
}

fn days_taken(when: When) -> i64 {
    when.last_day.map_or(1, |last| days_between(when.day, last) + 1)
}

fn changed_length(minutes: Option<u32>, by: i64) -> u32 {
    let step = i64::from(STEP);
    let longer = i64::from(minutes.unwrap_or(UNKNOWN_LENGTH)) + by * step;
    longer.clamp(step, i64::from(DAY_LONG)) as u32
}

fn nudged(when: When, nudge: Nudge, repeats: bool) -> Result<When, &'static str> {
    match (nudge, when.minute.filter(|_| when.last_day.is_none())) {
        (Nudge::Start(by), Some(minute)) => {
            let (day, minute) =
                moved_by(when.day, minute, by * i64::from(STEP)).unwrap_or((when.day, minute));
            Ok(When { day, minute: Some(minute), ..when })
        }
        (Nudge::Length(by), Some(_)) => Ok(When { minutes: Some(changed_length(when.minutes, by)), ..when }),
        (Nudge::Start(by), None) if when.last_day.is_some() => Ok(moved_to(when, later(when.day, by))),
        (Nudge::Start(_), None) => Err("It has no time yet. Press w to carry it to one"),
        (Nudge::Length(_), None) if repeats => Err("Something that repeats is one day long"),
        (Nudge::Length(by), None) => {
            let last = later(when.last_day.unwrap_or(when.day), by);
            Ok(When { last_day: Some(last).filter(|last| *last > when.day), ..when })
        }
    }
}

pub(super) fn nudged_by_days(when: When, nudge: Nudge, repeats: bool) -> Result<When, &'static str> {
    if let Nudge::Start(by) = nudge {
        return Ok(moved_to(when, later(when.day, by)));
    }
    let days = nudged(When { minute: None, ..when }, nudge, repeats)?;
    Ok(When { minute: when.minute, ..days })
}

impl Ui {
    pub(super) fn is_on_timeline(&self) -> bool {
        self.0.screen.with(Screen::is_on_timeline)
    }

    pub(super) fn is_on_calendar(&self) -> bool {
        self.0.screen.with(Screen::is_on_calendar)
    }

    pub(super) fn draft(&self) -> Option<Draft> {
        self.0.screen.with(|screen| screen.draft.clone())
    }

    pub(super) fn forget_draft(&self) {
        self.0.screen.update(|screen| {
            screen.calendar.is_night_open_to_drop = false;
            if let Some(draft) = screen.draft.take().filter(|draft| !draft.is_held() && draft.had_a_day) {
                screen.follow_draft(draft.before);
            }
        });
    }

    pub(super) fn redraft(&self, way: Way, when: When) {
        self.0.screen.update(|screen| {
            if let Some(draft) = &mut screen.draft {
                draft.when = when;
                draft.way = way;
            }
            screen.follow_draft(when);
        });
    }

    pub(super) fn act_on_draft(&self, act: Act) -> bool {
        let Some(draft) = self.draft() else { return false };
        match draft.way {
            Way::Held(_) => {
                if act == Act::Close {
                    self.0.press.borrow_mut().take();
                    self.forget_draft();
                    self.say("Nothing moved");
                }
                true
            }
            Way::Asking => {
                self.answer_which(act, draft);
                true
            }
            Way::Placing => {
                self.carry_with_keys(act, draft);
                true
            }
            Way::Nudged => match act {
                Act::MoveDown | Act::MoveUp | Act::Longer | Act::Shorter => false,
                Act::Close | Act::Undo => {
                    self.forget_draft();
                    self.say(&format!("Back where it was: {}", draft.title));
                    true
                }
                _ => self.settle(),
            },
        }
    }

    pub(super) fn act_on_calendar(&self, act: Act) -> bool {
        if self.act_on_draft(act) {
            return true;
        }
        let column = self.column();
        if column == Column::Details && self.act_in_details(act) {
            return true;
        }
        match act {
            Act::Down => self.0.screen.update(|screen| screen.step_in_time(1)),
            Act::Up => self.0.screen.update(|screen| screen.step_in_time(-1)),
            Act::First => self.0.screen.update(|screen| screen.step_to_the_end(false)),
            Act::Last => self.0.screen.update(|screen| screen.step_to_the_end(true)),
            Act::NextGroup => self.0.screen.update(|screen| screen.step_things(1)),
            Act::PreviousGroup => self.0.screen.update(|screen| screen.step_things(-1)),
            Act::Left | Act::Right if column == Column::Tasks => {
                self.0.screen.update(|screen| screen.step_days(if act == Act::Right { 1 } else { -1 }));
            }
            Act::Left if column == Column::Details => self.leave_details(),
            Act::Right if column == Column::Lists => self.focus_column(Column::Tasks),
            Act::Left | Act::Right => {}
            Act::NextPane => self.next_column(1),
            Act::PreviousPane => self.next_column(-1),
            Act::NextView => self.show_next_view(),
            Act::PreviousPeriod => self.0.screen.update(|screen| screen.step_period(-1)),
            Act::NextPeriod => self.0.screen.update(|screen| screen.step_period(1)),
            Act::Today if self.selected() == Some(RowId::Calendar) => {
                self.jump();
                self.0.screen.update(Screen::go_to_now);
            }
            Act::MoveDown => self.nudge(Nudge::Start(1)),
            Act::MoveUp => self.nudge(Nudge::Start(-1)),
            Act::Longer => self.nudge(Nudge::Length(1)),
            Act::Shorter => self.nudge(Nudge::Length(-1)),
            Act::PickUp => self.pick_up(),
            Act::NoDay => {
                if let Some(reference) = self.entry_reference() {
                    self.take_its_day(&reference);
                }
            }
            Act::ToPlan => self.turn_to_plan(),
            Act::Fold | Act::FoldAll => self.fold_on_calendar(),
            Act::Arrange => self.choose_layers(None),
            Act::Open => self.open_chosen(),
            Act::Toggle => match self.selected() {
                Some(RowId::Calendar | RowId::List(_)) | None => self.open_chosen(),
                Some(_) if column == Column::Lists => self.finish_tasks(&self.targets()),
                Some(_) => self.toggle(),
            },
            Act::Close => return self.step_back_on_calendar(),
            _ => return false,
        }
        true
    }

    pub(super) fn leave_details(&self) {
        self.0.screen.update(|screen| screen.calendar.close_details());
    }

    fn step_back_on_calendar(&self) -> bool {
        if self.0.chat.is_open() {
            return false;
        }
        let page = |test: fn(&Screen) -> bool| self.0.screen.with(test);
        match () {
            () if page(|screen| screen.calendar.is_open) => {
                if !self.return_where_from() {
                    self.leave_details();
                }
            }
            () if self.column() == Column::Lists => self.focus_column(Column::Tasks),
            () if page(|screen| screen.message.is_some()) => return false,
            () => match self.0.screen.with(|screen| screen.calendar.came_from) {
                Some(view) => self.show_view(view),
                None => return false,
            },
        }
        true
    }

    fn next_column(&self, by: isize) {
        let (columns, now) = self.0.screen.with(|screen| {
            let page = &screen.calendar;
            let has_list = screen.choices().shows_to_plan;
            let shown = [(Column::Lists, has_list), (Column::Tasks, true), (Column::Details, page.is_open)];
            let shown: Vec<Column> =
                shown.into_iter().filter(|(_, is_shown)| *is_shown).map(|(column, _)| column).collect();
            (shown, page.column)
        });
        let at = columns.iter().position(|column| *column == now).unwrap_or(0) as isize;
        self.focus_column(columns[(at + by).rem_euclid(columns.len() as isize) as usize]);
    }

    fn show_next_view(&self) {
        let next = self.0.screen.with(|screen| {
            let mut next = screen.calendar.view().next();
            while !screen.calendar.fits(next) {
                next = next.next();
            }
            next
        });
        self.show_view(next);
    }

    pub(super) fn show_view(&self, view: CalendarView) {
        self.0.screen.update(|screen| {
            screen.tasks.views.calendar_mut().view = Some(view);
            screen.calendar.came_from = None;
            if screen.calendar.column == Column::Lists {
                screen.calendar.enter(Column::Tasks);
            }
            screen.show_view(view);
        });
        self.remember_views();
        if !self.0.screen.with(|screen| screen.calendar.fits(view)) {
            self.say(&format!("{} needs a bigger window. It is kept for then", view.name()));
        }
    }

    pub(super) fn zoom_into(&self, day: Date) {
        let from = self.0.screen.with(|screen| screen.calendar.view());
        let into = match from {
            CalendarView::Year => CalendarView::Month,
            CalendarView::Day => CalendarView::Agenda,
            _ => CalendarView::Day,
        };
        self.show_view(into);
        self.0.screen.update(|screen| {
            screen.calendar.start_at(day);
            screen.go_to_day(day);
            screen.calendar.came_from = Some(from);
        });
    }

    pub(super) fn open_calendar(&self, day: Date) {
        self.go(Page::Calendar);
        let today = self.today();
        self.0.screen.update(|screen| match day == today {
            true => screen.go_to_now(),
            false => screen.go_to_day(day),
        });
    }

    pub(super) fn go_on_calendar(&self, day: Date) {
        self.0.screen.update(|screen| screen.go_to_day(day));
    }

    fn open_chosen(&self) {
        let (view, day) = self.0.screen.with(|screen| (screen.calendar.view(), screen.calendar.day));
        match self.selected() {
            Some(RowId::List(_)) => self.fold_on_calendar(),
            Some(RowId::Entry(_)) if self.column() == Column::Lists => self.plan_the_waiting_one(),
            Some(RowId::Entry(_)) => self.focus_column(Column::Details),
            Some(RowId::Calendar) if matches!(view, CalendarView::Month | CalendarView::Year) => {
                self.zoom_into(day);
            }
            Some(RowId::Calendar) | None => self.open_capture(Typing::New, ""),
            Some(_) => self.perform(Act::EditAll),
        }
    }

    fn fold_on_calendar(&self) {
        self.0.screen.update(|screen| {
            if screen.calendar.column != Column::Lists {
                screen.calendar.is_night_open = !screen.calendar.is_night_open;
                screen.calendar.follow(Column::Tasks);
                return;
            }
            let filter = match screen.calendar.waiting_at() {
                Some(RowId::List(filter)) => Some(filter.clone()),
                Some(RowId::Entry(task)) => screen.calendar.list_of_waiting(task),
                _ => None,
            };
            if let Some(filter) = filter {
                screen.fold_waiting(&filter);
            }
        });
    }

    fn turn_to_plan(&self) {
        self.0.screen.update(|screen| {
            let is_shown = screen.is_to_plan_shown();
            screen.tasks.views.calendar_mut().shows_to_plan = !is_shown;
            screen.calendar.enter(if is_shown { Column::Tasks } else { Column::Lists });
            screen.choose_a_detail();
        });
        self.remember_views();
    }

    pub(super) fn choose_layers(&self, stand_on: Option<&Pick>) {
        let choices = self.0.screen.with(|screen| {
            let palette = screen.palette;
            let is_shown = |layer: &Layer| screen.choices().has_on(layer);
            let choice = |label: &str, layer: Layer, mark: &'static str, color| {
                let is_shown = is_shown(&layer);
                Choice::new(label, Pick::Show(layer)).marked(mark, color).current(is_shown)
            };
            let mut choices = vec![
                choice("Finished", Layer::Finished, "■", palette.good),
                choice("Bills", Layer::Bills, "▲", palette.warn),
                choice("Goal deadlines", Layer::Goals, "▲", palette.warn),
                choice("Focus time", Layer::Focus, "▌", palette.accent),
                choice(INBOX, Layer::Inbox, "▽", palette.muted),
            ];
            if !screen.data.countdowns.is_empty() {
                choices.insert(3, choice("Countdowns", Layer::Countdowns, "◆", palette.accent));
            }
            let lists = screen.data.tasks.lists.iter().filter(|list| list.is_active());
            choices.extend(lists.map(|list| {
                choice(&list.title, Layer::List(list.reference.clone()), "●", palette.of_list(list))
            }));
            choices
        });
        self.choose_what_to_turn("What the calendar shows", choices, stand_on);
    }

    pub(super) fn turn_layer(&self, layer: Layer) {
        self.0.screen.update(|screen| {
            screen.tasks.views.calendar_mut().turn(layer.clone());
            screen.learn_calendar();
        });
        self.remember_views();
        self.choose_layers(Some(&Pick::Show(layer)));
    }

    fn nudge(&self, nudge: Nudge) {
        let chosen = self.selected();
        if chosen == Some(RowId::Calendar) {
            self.nudge_the_place(nudge);
            return;
        }
        let has_an_hour = self.0.screen.with(|screen| screen.chosen_when().minute.is_some());
        let is_about_the_grid = self.0.screen.with(|screen| screen.calendar.beside() == Column::Tasks);
        let entry = match (&chosen, self.column()) {
            (Some(RowId::Detail(_)), _) if is_about_the_grid => {
                let shown = self.0.screen.with(|screen| screen.shown_task().map(str::to_owned));
                shown.and_then(|reference| self.entry_now(&reference))
            }
            (Some(RowId::Detail(_)), _) => {
                self.say(if has_an_hour {
                    "It has no time yet. Press Enter in the list to put it at the chosen time"
                } else {
                    "It has no time yet. Press Enter in the list to put it on the chosen day"
                });
                return;
            }
            (Some(RowId::Entry(reference)), Column::Tasks) => self.entry_now(reference),
            (Some(RowId::Entry(_) | RowId::List(_)), _) => {
                self.say(if has_an_hour {
                    "It has no time yet. Press Enter to put it at the chosen time"
                } else {
                    "It has no time yet. Press Enter to put it on the chosen day"
                });
                return;
            }
            _ => None,
        };
        let Some(entry) = entry else {
            self.say("Only tasks and events are moved here");
            return;
        };
        let day = self.0.screen.with(|screen| screen.calendar.day);
        let draft = self.draft().unwrap_or_else(|| Draft::of(&entry, day, Way::Nudged));
        match nudged(draft.when, nudge, draft.repeats) {
            Ok(when) => {
                self.0.screen.update(|screen| {
                    screen.message = None;
                    screen.draft = Some(draft);
                });
                self.redraft(Way::Nudged, when);
                self.settle_after_a_pause();
            }
            Err(why) => self.say(why),
        }
    }

    fn nudge_the_place(&self, nudge: Nudge) {
        let has_time = self.0.screen.update(|screen| {
            let page = &screen.calendar;
            let Some(minute) = page.minute.filter(|_| page.shows_hours()) else { return false };
            let (length, day) = (page.length, page.day);
            match nudge {
                Nudge::Start(by) => {
                    if let Some((day, minute)) = moved_by(day, minute, by * i64::from(STEP)) {
                        screen.calendar.look_at(day);
                        screen.choose_minute(minute, length);
                    }
                }
                Nudge::Length(by) => screen.choose_minute(minute, Some(changed_length(length, by))),
            }
            true
        });
        if !has_time {
            self.say("Choose a time or a thing first");
        }
    }

    pub(super) fn settle_after_a_pause(&self) {
        let number = self.0.nudge_number.get() + 1;
        self.0.nudge_number.set(number);
        let ui = self.clone();
        self.0.app.set_timeout(PAUSE_AFTER_A_NUDGE, move |_| {
            if ui.0.nudge_number.get() == number {
                ui.settle_nudges();
            }
        });
    }

    pub(super) fn settle_nudges(&self) {
        if self.draft().is_some_and(|draft| draft.way == Way::Nudged) {
            self.settle();
        }
    }

    pub(super) fn settle(&self) -> bool {
        let Some(draft) = self.draft() else { return false };
        if !draft.is_different() {
            self.forget_draft();
            return false;
        }
        if draft.repeats {
            self.redraft(Way::Asking, draft.when);
            return true;
        }
        self.put(draft, false);
        false
    }

    fn answer_which(&self, act: Act, draft: Draft) {
        match act {
            Act::Toggle | Act::Open => self.put(draft, false),
            Act::EditAll => self.put(draft, true),
            Act::Close | Act::Quit | Act::Undo => {
                self.forget_draft();
                self.say("Nothing moved");
            }
            _ => {}
        }
    }

    fn put(&self, draft: Draft, is_every_one: bool) {
        self.0.screen.update(|screen| screen.draft = None);
        let Some(entry) = draft.reference.as_deref().and_then(|reference| self.entry_now(reference)) else {
            return;
        };
        let when = draft.when;
        let changes = if is_every_one {
            let series = entry.series.as_ref().map_or(Some(entry.clone()), |series| self.entry_now(series));
            let Some(series) = series else { return };
            action::put_every_one(&self.0.store.borrow(), &series, &entry, when)
        } else {
            action::put_this_one(&entry, when, self.today())
        };
        if changes.is_empty() {
            self.say(&format!("{} is already there", entry.text));
            return;
        }
        let was_listed = self.column() == Column::Lists;
        let next = self.0.screen.with(|screen| screen.next_to_plan());
        let Some(references) = self.commit(changes) else { return };
        let is_on_timeline = self.is_on_timeline();
        let is_listed = was_listed && self.0.screen.with(Screen::is_to_plan_shown);
        if is_on_timeline {
            self.follow_on_timeline(&entry.reference, &references, next, when);
        } else if is_listed {
            self.0.screen.update(|screen| screen.choose_after(when));
        } else {
            self.follow_put(&references, when);
        }
        let place = self.0.screen.with(|screen| screen.place_in_words(when));
        let which = match (is_every_one, draft.repeats) {
            (true, _) => ", every one",
            (false, true) => ", only this one",
            _ => "",
        };
        let title = &entry.text;
        let before = draft.before;
        let has_other_days = draft.had_a_day && days_taken(before) != days_taken(when);
        let is_only_longer = When { minutes: before.minutes, ..when } == before;
        let length = match when.minutes.filter(|_| is_only_longer) {
            _ if has_other_days => Some(counted(days_taken(when) as usize, "day")),
            minutes => minutes.map(short_length),
        };
        self.say(&match length {
            Some(length) => format!("Takes {length} now{which}: {title}, {place}. Press u to undo"),
            None => format!("Moved to {place}{which}: {title}. Press u to undo"),
        });
    }

    fn follow_put(&self, references: &[String], when: When) {
        self.0.screen.update(|screen| {
            let is_new = |reference: &str| {
                let own = series_and_day(reference).map(|(series, _)| series);
                references.iter().any(|new| new == reference || Some(new.as_str()) == own)
            };
            let found = screen.things_on(when.day).find(|plan| is_new(&plan.reference));
            if let Some(id) = found.and_then(row_of_plan) {
                let is_in_details = screen.calendar.column == Column::Details;
                screen.choose_thing(id, when.day);
                if is_in_details {
                    screen.calendar.enter(Column::Details);
                }
            }
        });
    }

    pub(super) fn pick_up(&self) {
        let Some(reference) = self.entry_reference() else { return };
        let Some(entry) = self.entry_now(&reference) else { return };
        if entry.entry_type == EntryType::Note {
            self.say("A note stays on its day");
            return;
        }
        self.start_placing(&entry);
    }

    pub(super) fn start_placing(&self, entry: &Entry) {
        if self.is_on_timeline() {
            self.start_placing_on_timeline(entry);
            return;
        }
        let is_waiting = self.column() == Column::Lists;
        self.0.screen.update(|screen| {
            let chosen = screen.chosen_when();
            let draft = Draft::of(entry, screen.calendar.day, Way::Placing);
            let when = match is_waiting {
                true => moved_to(
                    When { minute: chosen.minute.filter(|_| entry.last_day.is_none()), ..draft.before },
                    chosen.day,
                ),
                false => draft.before,
            };
            screen.message = None;
            screen.draft = Some(Draft { when, ..draft });
            if is_waiting && !screen.is_shown_beside_the_list() {
                screen.calendar.enter(Column::Tasks);
            }
            screen.follow_draft(when);
        });
    }

    fn carry_with_keys(&self, act: Act, draft: Draft) {
        let is_on_timeline = self.is_on_timeline();
        let has_hours = self.0.screen.with(|screen| screen.calendar.shows_hours()) && !is_on_timeline;
        let when = draft.when;
        let by_days = |days: i64| Some(moved_to(when, later(when.day, days)));
        let is_whole_days = when.last_day.is_some();
        let by_minutes = |by: i64| match when.minute {
            _ if is_whole_days || !has_hours => {
                by_days(if by.abs() < HALF_HOUR { by.signum() } else { 7 * by.signum() })
            }
            None => Some(When { minute: Some(FIRST_TIME_OF_A_DAY), ..when }),
            Some(minute) => {
                moved_by(when.day, minute, by).map(|(day, minute)| When { day, minute: Some(minute), ..when })
            }
        };
        let next = match act {
            Act::Left => by_days(-1),
            Act::Right => by_days(1),
            Act::Down => by_minutes(HALF_HOUR),
            Act::Up => by_minutes(-HALF_HOUR),
            Act::MoveDown => by_minutes(i64::from(STEP)),
            Act::MoveUp => by_minutes(-i64::from(STEP)),
            Act::PreviousPeriod => by_days(-7),
            Act::NextPeriod => by_days(7),
            Act::Longer | Act::Shorter => {
                let nudge = Nudge::Length(if act == Act::Longer { 1 } else { -1 });
                let next = if is_on_timeline { nudged_by_days } else { nudged };
                next(when, nudge, draft.repeats).ok()
            }
            Act::Today => Some(moved_to(when, self.today())),
            Act::Tomorrow => Some(moved_to(when, later(self.today(), 1))),
            Act::First if !is_on_timeline => Some(When { minute: None, ..when }),
            Act::Toggle | Act::Open | Act::PickUp => {
                self.settle();
                return;
            }
            Act::Close | Act::Quit | Act::Undo => {
                self.forget_draft();
                self.say("Nothing moved");
                return;
            }
            _ => None,
        };
        if let Some(when) = next {
            self.redraft(Way::Placing, when);
        }
    }

    fn plan_the_waiting_one(&self) {
        let Some(entry) = self.entry_reference().and_then(|reference| self.entry_now(&reference)) else {
            return;
        };
        if !self.0.screen.with(Screen::is_shown_beside_the_list) {
            self.start_placing(&entry);
            return;
        }
        self.start_placing(&entry);
        let when = self.0.screen.with(|screen| {
            let minutes = entry.minutes.or(screen.calendar.length);
            screen.draft.as_ref().map(|draft| When { minutes, ..draft.when })
        });
        if let Some(when) = when {
            self.redraft(Way::Placing, when);
            self.settle();
        }
    }

    pub(super) fn take_its_day(&self, reference: &str) {
        let Some(entry) = self.entry_now(reference) else { return };
        let title = &entry.text;
        if entry.entry_type != EntryType::Task {
            self.say("An event needs its day. dd drops it");
            return;
        }
        let changes = action::without_a_day(&entry);
        if changes.is_empty() {
            self.say("It repeats, so it needs a day");
        } else if entry.day.is_none() && entry.month.is_none() {
            self.say(&format!("{title} has no day yet"));
        } else if self.commit(changes).is_some() {
            let is_shown = self.0.screen.with(|screen| match screen.is_on_timeline() {
                true => screen.tasks.views.timeline().shows_to_plan,
                false => screen.is_to_plan_shown(),
            });
            let where_to = if is_shown { "" } else { ", P shows it" };
            self.say(&format!("No day any more: {title}. Press u to undo{where_to}"));
        }
    }
}

impl Ui {
    pub(super) fn press_on_calendar(&self, hit: &Hit) -> bool {
        self.settle_nudges();
        self.0.screen.update(|screen| {
            let page = &screen.calendar;
            let is_empty = page.thing.is_none() && page.column != Column::Lists;
            let was_chosen = match hit {
                Hit::Thing(id, day) => page.thing.as_ref() == Some(id) && page.day == *day,
                Hit::Edge(task, day) => {
                    page.day == *day && page.thing.as_ref() == Some(&RowId::Entry(task.clone()))
                }
                Hit::Place(Place::Time(day, row)) => {
                    let is_in_row = page.minute.is_some_and(|minute| row.from <= minute && minute < row.to);
                    is_empty && page.day == *day && is_in_row
                }
                Hit::Place(Place::AllDay(day)) => is_empty && page.day == *day && page.minute.is_none(),
                Hit::Place(Place::Day(day)) => {
                    is_empty && page.day == *day && !(page.shows_hours() && page.minute.is_some())
                }
                Hit::Row(id) => page.selected() == Some(id),
                _ => false,
            };
            match hit {
                _ if was_chosen && !matches!(hit, Hit::Row(_)) => screen.calendar.enter(Column::Tasks),
                Hit::Thing(id, day) => screen.choose_thing(id.clone(), *day),
                Hit::Edge(task, day) => screen.choose_thing(RowId::Entry(task.clone()), *day),
                Hit::Place(Place::Day(day)) if page.shows_hours() => screen.choose_place(Place::AllDay(*day)),
                Hit::Place(Place::ToPlan) => screen.calendar.enter(Column::Lists),
                Hit::Place(place) => screen.choose_place(*place),
                Hit::Row(id @ (RowId::Entry(_) | RowId::List(_))) => screen.choose_waiting(id.clone()),
                Hit::Row(id) => screen.select(id.clone()),
                _ => {}
            }
            was_chosen
        })
    }

    pub(super) fn click_on_calendar(&self, press: Press) {
        let view = self.0.screen.with(|screen| screen.calendar.view());
        match press.hit {
            Hit::View(view) => self.show_view(view),
            Hit::Period(by) => {
                self.turn_period();
                self.0.screen.update(|screen| screen.step_period(by));
            }
            Hit::More(day) => self.zoom_into(day),
            Hit::Today => {
                self.jump();
                self.0.screen.update(Screen::go_to_now);
            }
            Hit::Row(RowId::List(_)) => self.fold_on_calendar(),
            Hit::Row(RowId::Detail(Detail::More)) => self.change_detail(&Detail::More),
            Hit::Row(RowId::Detail(detail)) => self.change_detail(&detail),
            Hit::Row(_) if press.was_chosen => self.focus_column(Column::Details),
            Hit::Thing(..) | Hit::Edge(..) if press.was_chosen => self.open_chosen(),
            Hit::Place(Place::Day(day)) if press.was_chosen && view != CalendarView::Agenda => {
                if view == CalendarView::Day {
                    self.open_capture(Typing::New, "")
                } else {
                    self.zoom_into(day)
                }
            }
            Hit::Place(Place::ToPlan) => {}
            Hit::Place(_) if press.was_chosen => self.open_capture(Typing::New, ""),
            _ => {}
        }
    }

    pub(super) fn drag_on_calendar(&self, press: &Press, x: i32, y: i32) {
        let is_still = (press.x, press.y) == (x, y);
        self.0.screen.update(|screen| {
            if screen.draft.is_none() {
                screen.draft = lifted(screen, press).filter(|_| !is_still);
                screen.message = None;
            }
            if !screen.draft.as_ref().is_some_and(Draft::is_held) {
                return;
            }
            let over = place_while_dragging(screen, x, y);
            if let Some(draft) = &mut screen.draft
                && let Way::Held(grip) = draft.way
            {
                draft.over = over;
                draft.when = over.map_or(draft.before, |over| grip.dragged(draft.before, over));
            }
        });
    }

    pub(super) fn release_on_calendar(&self) -> bool {
        let Some(draft) = self.draft().filter(Draft::is_held) else { return false };
        let is_new = matches!(draft.way, Way::Held(Grip::New(..)));
        self.0.screen.update(|screen| {
            if screen.calendar.is_night_open_to_drop {
                screen.open_the_night_to_drop(false, draft.when.minute.unwrap_or(FIRST_TIME_OF_A_DAY));
            }
        });
        match draft.over {
            Some(_) if matches!(draft.way, Way::Held(Grip::NewDays(_))) => {
                self.0.screen.update(|screen| screen.draft = None);
                self.add_on_days(draft.when);
            }
            Some(_) if is_new => {
                self.0.screen.update(|screen| {
                    screen.draft = None;
                    screen.calendar.look_at(draft.when.day);
                    screen.choose_minute(draft.when.minute.unwrap_or(0), draft.when.minutes);
                });
                self.open_capture(Typing::New, "");
            }
            Some(Place::ToPlan) => {
                self.forget_draft();
                if let Some(reference) = draft.reference.as_deref().filter(|_| draft.had_a_day) {
                    self.take_its_day(reference);
                }
            }
            Some(_) => {
                self.settle();
            }
            None => {
                self.forget_draft();
                self.say("Nothing moved");
            }
        }
        true
    }

    pub(super) fn put_with_a_click(&self, place: Option<Place>) -> bool {
        let Some(draft) = self.draft().filter(|draft| draft.way == Way::Placing) else { return false };
        match place.filter(|place| *place != Place::ToPlan) {
            Some(place) => {
                let grip = Grip::Whole { minutes: 0, days: 0 };
                self.redraft(Way::Placing, grip.dragged(draft.when, place));
                self.settle();
            }
            None => {
                self.forget_draft();
                self.say("Nothing moved");
            }
        }
        true
    }

    pub(super) fn is_asking_which(&self) -> bool {
        self.draft().is_some_and(|draft| draft.way == Way::Asking)
    }

    pub(super) fn wheel_on_calendar(&self, x: i32, y: i32, by: i32) {
        self.0.screen.update(|screen| {
            let column = screen.column_at(x, y).unwrap_or_default();
            let turns_pages = matches!(screen.calendar.view(), CalendarView::Month | CalendarView::Year);
            match column {
                Column::Tasks if turns_pages => screen.step_period(by),
                column => screen.calendar.wheel(column, by * LINES_A_WHEEL_STEP),
            }
        });
    }

    pub(super) fn wheel_turns_pages(&self, x: i32, y: i32) -> bool {
        self.0.screen.with(|screen| {
            let turns_pages = matches!(screen.calendar.view(), CalendarView::Month | CalendarView::Year);
            turns_pages && screen.column_at(x, y).unwrap_or_default() == Column::Tasks
        })
    }
}

fn lifted(screen: &Screen, press: &Press) -> Option<Draft> {
    let (reference, is_edge) = match &press.hit {
        Hit::Thing(RowId::Entry(task), _) | Hit::Row(RowId::Entry(task)) | Hit::Box(task) => (task, false),
        Hit::Edge(task, _) => (task, true),
        Hit::Place(Place::Time(day, row)) if row.minutes() <= 60 => return Some(Draft::new(*day, *row)),
        _ => return None,
    };
    let entry = screen.data.entry(reference)?;
    let when = When::of(&entry);
    let has_time = when.is_some_and(|when| when.minute.is_some() && when.last_day.is_none());
    let grip = if is_edge && has_time { Grip::Edge } else { Grip::on(press.place, when) };
    Some(Draft::of(&entry, screen.calendar.day, Way::Held(grip)))
}

fn place_while_dragging(screen: &mut Screen, x: i32, y: i32) -> Option<Place> {
    let Some(hours) = screen.hours_shown().filter(|hours| x >= hours.x && x < hours.right()) else {
        return screen.place_at(x, y);
    };
    if y < hours.y && screen.place_at(x, y).is_some() {
        return screen.place_at(x, y);
    }
    let place = screen.place_at(x, y.clamp(hours.y, hours.bottom() - 1));
    if let Some(Place::Time(_, row)) = place
        && row.minutes() > 60
    {
        screen.open_the_night_to_drop(true, if row.from == 0 { row.to - 1 } else { row.from });
        return Some(screen.nearest_row(place?));
    }
    match () {
        () if y >= hours.bottom() - 1 => screen.calendar.wheel(Column::Tasks, 1),
        () if y <= hours.y => screen.calendar.wheel(Column::Tasks, -1),
        () => {}
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const MONDAY: Date = date(2026, 12, 28);

    fn at(minute: u32, minutes: Option<u32>) -> When {
        When { day: MONDAY, last_day: None, minute: Some(minute), minutes }
    }

    #[test]
    fn a_nudge_moves_by_a_quarter_and_goes_over_midnight() {
        let later = nudged(at(1425, Some(60)), Nudge::Start(1), false).unwrap();
        assert_eq!((later.day, later.minute, later.minutes), (date(2026, 12, 29), Some(0), Some(60)));
        let earlier = nudged(at(0, None), Nudge::Start(-1), false).unwrap();
        assert_eq!((earlier.day, earlier.minute), (date(2026, 12, 27), Some(1425)));
    }

    #[test]
    fn a_nudge_changes_the_length_and_starts_from_half_an_hour() {
        let length = |minutes, by| nudged(at(600, minutes), Nudge::Length(by), false).unwrap().minutes;
        assert_eq!([length(None, 1), length(Some(60), -1), length(Some(15), -1)], [45, 45, 15].map(Some));
    }

    #[test]
    fn things_of_whole_days_grow_and_move_by_days() {
        let day = When { minute: None, ..at(0, None) };
        let two = nudged(day, Nudge::Length(1), false).unwrap();
        assert_eq!(two.last_day, Some(date(2026, 12, 29)));
        assert_eq!(nudged(two, Nudge::Length(-1), false), Ok(day));
        assert_eq!(nudged(two, Nudge::Start(1), false).unwrap().last_day, Some(date(2026, 12, 30)));
        assert!(nudged(day, Nudge::Start(1), false).is_err() && nudged(day, Nudge::Length(1), true).is_err());
    }
}
