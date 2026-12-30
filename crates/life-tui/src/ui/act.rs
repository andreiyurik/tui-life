use super::{Typing, Ui, row_for};
use crate::habits::OnHabit;
use crate::history::Turn;
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{DayRow, RowId, Screen, counted};
use crate::tasks::Column;
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::action;
use life_core::filter::Filter;
use life_core::focus::Period;
use life_core::lifetime::BORN;
use life_core::need::NeedType;
use life_core::occurrence::occurrence_ref;
use life_core::store::Reverted;
use life_core::text::days_told;
use life_core::today::{Entry, EntryState, EntryType};
use life_core::tracked::TRACKED;
use life_core::views::GoalsView;
use life_core::{Author, Change, fields};

fn steps_closed(changes: &[Change]) -> usize {
    let is_finished = |change: &&Change| {
        matches!(change, Change::Set { kind, fields, .. }
            if kind == "entry" && fields.get("state").and_then(|state| state.as_str()) == Some("done"))
    };
    changes.iter().filter(is_finished).count().saturating_sub(1)
}

fn with_steps(title: &str, steps: usize) -> String {
    match steps {
        0 => title.to_owned(),
        steps => format!("{title} and {}", counted(steps, "open step")),
    }
}

pub(super) fn done_words(title: &str) -> String {
    format!("Done: {title}, u to undo")
}

fn is_left_over(entry: &Entry, today: Date) -> bool {
    entry.state == EntryState::Open && entry.final_day().is_some_and(|planned| planned < today)
}

fn turn_of(act: Act) -> Option<Turn> {
    match act {
        Act::Back => Some(Turn::Back),
        Act::Forward => Some(Turn::Forward),
        _ => None,
    }
}

const fn is_turning(act: Act) -> bool {
    matches!(act, Act::PreviousPeriod | Act::NextPeriod | Act::Left | Act::Right | Act::Up | Act::Down)
}

impl Ui {
    pub fn perform(&self, act: Act) {
        if matches!(act, Act::Open | Act::Toggle | Act::Close) {
            if self.go_to_the_mountains() {
                return;
            }
        } else {
            self.leave_the_end();
        }
        if let Some(turn) = turn_of(act) {
            self.turn(turn);
            return;
        }
        if act == Act::Close {
            self.0.history.borrow_mut().returns();
        }
        if self.0.screen.with(|screen| screen.help) {
            self.0.screen.update(|screen| screen.help = false);
            if matches!(act, Act::Help | Act::Close | Act::Quit) {
                return;
            }
        }
        if is_turning(act) {
            self.turn_period();
        }
        self.forget_pointer();
        if act == Act::Find {
            self.open_finder();
            return;
        }
        if self.steer_picker(act) {
            return;
        }
        if act == Act::Waiting {
            self.open_questions();
            return;
        }
        if self.act_on_ties_and_links(act) {
            return;
        }
        if self.is_on_tasks() && self.act_on_tasks(act) {
            return;
        }
        if self.is_on_calendar() && self.act_on_calendar(act) {
            return;
        }
        if self.is_focused() && self.act_on_focus(act) {
            return;
        }
        if self.is_on_projects() && self.act_on_projects(act) {
            return;
        }
        if self.act_on_mountains(act) || self.act_on_goals(act) {
            return;
        }
        if self.act_on_cockpit(act) {
            return;
        }
        if self.act_on_review(act) || self.act_on_money(act) {
            return;
        }
        if self.act_on_library(act) || self.act_on_health(act) {
            return;
        }
        if self.act_on_habits(act) {
            return;
        }
        let is_calendar = self.selected() == Some(RowId::Calendar);
        match act {
            Act::Down if is_calendar => self.show_day(self.shown_day().saturating_add(1.week())),
            Act::Up if is_calendar => self.show_day(self.shown_day().saturating_sub(1.week())),
            Act::First if is_calendar => self.show_day(self.shown_day().first_of_month()),
            Act::Last if is_calendar => self.show_day(self.shown_day().last_of_month()),
            Act::Today if is_calendar => {
                self.jump();
                self.show_day(self.today());
            }
            Act::NextView if self.page() == Page::Review => {
                let week = self.0.screen.with(Screen::shown_week);
                self.open_statistics(Period::Week, week);
            }
            Act::NextView => {
                let day = if self.is_on_journal() { self.shown_day() } else { self.today() };
                self.open_calendar(day);
            }
            Act::PreviousPeriod => self.step_month(-1),
            Act::NextPeriod => self.step_month(1),
            Act::GoToDay => self.open_capture(Typing::GoToDay, ""),
            Act::Move => self.open_picker(),
            Act::Skip => self.skip(),
            Act::PutInList => self.choose_place(),
            Act::Priority => self.choose_priority(),
            Act::Tag => self.choose_tag(),
            Act::ShowInList => self.show_in_list(),
            Act::Down => self.step(1),
            Act::Up => self.step(-1),
            Act::First => self.select(self.lines().into_iter().next()),
            Act::Last => self.select(self.lines().into_iter().next_back()),
            Act::Left => self.sideways(-1),
            Act::Right => self.sideways(1),
            Act::NextPane => self.step_pane(1),
            Act::PreviousPane => self.step_pane(-1),
            Act::Go(page) => self.go(page),
            Act::NextPage => self.go(self.page().beside(1)),
            Act::PreviousPage => self.go(self.page().beside(-1)),
            Act::Focus => self.open_focus(),
            Act::Toggle => self.toggle(),
            Act::Open => self.open_selected(),
            Act::Add | Act::AddList | Act::AddFilter => {
                let words = if self.is_focused() { "" } else { self.0.screen.with(Screen::first_words) };
                self.open_capture(Typing::New, words);
            }
            Act::Chat => self.open_chat(),
            Act::Settings => self.open_settings(),
            Act::AddSubtask => self.start_subtask(),
            Act::Edit => self.edit(),
            Act::EditAll => self.edit_every_field(),
            Act::Star => self.star(),
            Act::Tomorrow => {
                self.move_to(self.today().tomorrow().unwrap_or(self.today()), "Moved to tomorrow");
            }
            Act::Today => self.move_to(self.today(), "Planned for today"),
            Act::Drop => self.drop_selected(),
            Act::ClearLeftovers => self.clear_leftovers(),
            Act::Rate => self.rate(),
            Act::OpenLink => self.open_link(),
            Act::Undo => self.step_history(false),
            Act::Redo => self.step_history(true),
            Act::Find => self.open_finder(),
            Act::Help => {
                self.forget_half_a_command();
                self.0.screen.update(|screen| screen.help = true);
            }
            Act::Close => self.back(),
            Act::Quit => self.0.app.quit(),
            Act::CloseDay | Act::Waiting | Act::Back | Act::Forward => {}
            Act::Fill => self.say("That key fills the day of a habit. Choose a habit first"),
            Act::Fold if self.page() == Page::Goals => self.say("Nothing is put away here yet"),
            Act::MoveDown | Act::MoveUp | Act::Fold | Act::NextGroup | Act::PreviousGroup | Act::Arrange => {
                self.say("That key works in Tasks and in the Calendar. Press 2 or 3")
            }
            Act::Finish => self.say("That key works on the Kanban of projects. Press 0 to open it"),
            Act::Mark | Act::FoldAll => self.say("That key works on the Tasks page. Press 2 to open it"),
            Act::Target => self.say("That key sets a target on the Health page. Press 6 to open it"),
            Act::StopTimer => self.go(Page::Projects),
            Act::OpenFolder => self.say("That key works on the Projects page. Press 0 to open it"),
            Act::TakeBreak => self.say("That key works in Focus. Press f to open it"),
            Act::PickUp if self.is_on_tasks() => self.say("Choose a task first, then w carries it"),
            Act::Longer | Act::Shorter | Act::PickUp | Act::NoDay | Act::ToPlan if !self.is_on_tasks() => {
                self.say("That key works in the Calendar. Press 3 to open it");
            }
            Act::Longer | Act::Shorter | Act::PickUp | Act::NoDay | Act::ToPlan => {
                self.say("That key works on the Timeline. v goes to the next view");
            }
            Act::Closer | Act::Farther => {
                self.say("That key works on the Timeline. Press 2, then v goes to the next view");
            }
        }
    }

    fn rows(&self) -> Vec<RowId> {
        self.0.screen.with(Screen::rows)
    }

    fn lines(&self) -> Vec<RowId> {
        let mut rows = self.rows();
        let has_habit_days = self.is_on_journal();
        rows.retain(|id| match id {
            RowId::Calendar => false,
            RowId::HabitDay(..) => has_habit_days,
            _ => true,
        });
        let is_beside =
            self.0.screen.with(|screen| screen.is_on_goals() && screen.goals.has_two_columns.get());
        if is_beside {
            let is_on_a_step = matches!(self.selected(), Some(RowId::Entry(_)));
            rows.retain(|id| matches!(id, RowId::Entry(_)) == is_on_a_step);
        }
        rows
    }

    pub(super) fn page(&self) -> Page {
        self.0.screen.with(|screen| screen.page)
    }

    pub(super) fn is_focused(&self) -> bool {
        self.0.screen.with(|screen| screen.is_focused)
    }

    pub(super) fn title_of(&self, id: &RowId) -> String {
        self.0.screen.with(|screen| screen.title_of(id))
    }

    pub(super) fn title_of_entry(&self, reference: &str) -> String {
        self.title_of(&RowId::Entry(reference.to_owned()))
    }

    fn back(&self) {
        let has_message = self.0.screen.with(|screen| screen.message.is_some());
        if has_message {
            self.0.screen.update(|screen| screen.message = None);
        } else if self.0.chat.is_open() {
            self.close_chat();
        } else if self.is_on_focus_statistics() {
            self.leave_statistics();
        } else if self.is_focused() {
            self.leave_focus();
        } else if self.page() == Page::Journal && self.0.journal_day.get().is_some() {
            self.show_day(self.today());
        } else if !self.return_where_from() {
            self.go(Page::Cockpit);
        }
    }

    fn step(&self, by: isize) {
        let rows = self.lines();
        let at = self.selected().and_then(|id| rows.iter().position(|row| *row == id));
        let next = at.map_or(0, |at| at.saturating_add_signed(by).min(rows.len().saturating_sub(1)));
        self.select(rows.into_iter().nth(next));
    }

    fn step_pane(&self, by: isize) {
        let panes = self.0.screen.with(Screen::panes);
        if panes.is_empty() {
            return;
        }
        let at = self.selected().and_then(|id| panes.iter().position(|pane| pane.contains(&id)));
        let next = at.map_or(0, |at| (at as isize + by).rem_euclid(panes.len() as isize) as usize);
        let open = self.0.screen.with(Screen::first_open).filter(|id| panes[next].contains(id));
        let whole = match self.selected() {
            Some(RowId::HabitDay(habit, _)) => Some(RowId::Habit(habit)),
            _ => None,
        };
        let entrance = match panes[next].last() {
            Some(last @ RowId::HabitDay(..)) if !self.is_on_journal() => Some(last),
            _ => panes[next].iter().find(|id| whole.as_ref() == Some(id)).or(panes[next].first()),
        };
        self.select(open.or_else(|| entrance.cloned()));
    }

    fn sideways(&self, by: i64) {
        if self.is_on_journal() {
            self.show_day(self.shown_day().saturating_add(by.days()));
        } else {
            self.step_pane(by as isize);
        }
    }

    pub(super) fn show_day(&self, day: Date) {
        let stays_in_calendar = self.selected() == Some(RowId::Calendar);
        let habit = match self.selected() {
            Some(RowId::Habit(habit) | RowId::HabitDay(habit, _)) if self.is_on_journal() => Some(habit),
            _ => None,
        };
        self.0.journal_day.set(Some(day).filter(|day| *day != self.today()));
        self.reload();
        self.0.screen.update(|screen| {
            screen.browsed_month = None;
            if stays_in_calendar {
                screen.select(RowId::Calendar);
            } else {
                screen.leave_calendar();
            }
            let same = habit.map(|habit| match day == screen.data.today.day {
                true => RowId::Habit(habit),
                false => RowId::HabitDay(habit, day),
            });
            if let Some(same) = same.filter(|same| screen.rows().contains(same)) {
                screen.select(same);
            }
        });
    }

    pub(super) fn toggle(&self) {
        let Some(id) = self.selected() else {
            if self.is_on_journal() {
                self.open_capture(Typing::New, "");
            }
            return;
        };
        match id {
            RowId::Calendar => self.enter_day(),
            RowId::Entry(_) | RowId::Leftover(_) => self.finish(id),
            RowId::Candidate(task) => self.choose_the_one(&task),
            RowId::Habit(_) | RowId::HabitDay(..) | RowId::Countdown(_) | RowId::Shelf(_) => {
                self.act_on_habits(Act::Toggle);
            }
            RowId::Waiting => self.open_questions(),
            RowId::Need(need_type, about) => self.take_care(need_type, about),
            RowId::Goal(reference) => self.advance_goal(&reference),
            RowId::BigGoal(_) | RowId::Milestone(_) => {
                self.act_on_mountains(Act::Toggle);
            }
            RowId::Measure(name) => self.measure(&name),
            RowId::MeasureDay(name, day) => self.correct(&name, Some(day)),
            RowId::Account(name) => self.ask_value(&format!("balance {name}")),
            RowId::Bill(reference) => self.pay(&reference),
            RowId::Item(reference) => self.advance_item(&reference),
            RowId::Budget(_) | RowId::Transaction(_) | RowId::Session(_) | RowId::Review(_) => self.edit(),
            RowId::List(_) | RowId::Folder(_) | RowId::Group(_) | RowId::Detail(_) => {}
            RowId::Project(_)
            | RowId::Collection(_)
            | RowId::Attachment(_)
            | RowId::File(_)
            | RowId::MoreFiles(_) => {
                self.open_on_projects(&id);
            }
        }
    }

    fn open_selected(&self) {
        match self.selected() {
            Some(RowId::Entry(reference) | RowId::Leftover(reference) | RowId::Candidate(reference)) => {
                self.open_details(&reference);
            }
            Some(id @ RowId::Goal(_)) if self.page() != Page::Goals => self.show_goal(id),
            Some(RowId::Goal(_) | RowId::Bill(_) | RowId::Item(_)) => self.edit_every_field(),
            _ => self.toggle(),
        }
    }

    pub(super) fn open_with_a_click(&self) {
        match self.selected() {
            Some(id @ RowId::HabitDay(..)) => self.do_on_habit(&id, OnHabit::Press),
            Some(RowId::Habit(_) | RowId::Countdown(_)) => {
                self.act_on_habits(Act::Open);
            }
            _ => self.open_selected(),
        }
    }

    pub(super) fn show_goal(&self, id: RowId) {
        let from = self.standing();
        self.go(Page::Goals);
        self.show_goals_view(GoalsView::Goals);
        self.select(Some(id));
        self.remember_where_from(from);
    }

    fn open_details(&self, reference: &str) {
        let Some(entry) = self.entry_now(reference) else { return };
        if entry.entry_type == EntryType::Note {
            self.edit_every_field();
            return;
        }
        let from = self.standing();
        let whole = entry.series.clone().filter(|_| entry.expected);
        if self.show_entry(whole.as_deref().unwrap_or(reference)) {
            self.focus_column(Column::Details);
        }
        self.remember_where_from(from);
    }

    pub(super) fn standing(&self) -> Option<(Page, RowId)> {
        self.0.screen.with(|screen| Some((screen.page, screen.selected()?.clone())))
    }

    pub(super) fn remember_where_from(&self, from: Option<(Page, RowId)>) {
        *self.0.opened_from.borrow_mut() = from.filter(|(page, _)| *page != self.page());
    }

    pub(super) fn return_where_from(&self) -> bool {
        let Some((page, id)) = self.0.opened_from.borrow_mut().take() else { return false };
        self.go(page);
        self.select(Some(id).filter(|id| self.shows(id)));
        true
    }

    pub(super) fn row_of_task(&self, reference: &str) -> RowId {
        let leftover = RowId::Leftover(reference.to_owned());
        if self.shows(&leftover) { leftover } else { RowId::Entry(reference.to_owned()) }
    }

    pub(super) fn finish_in_its_list(&self, reference: &str) {
        let id = self.row_of_task(reference);
        self.select(Some(id.clone()));
        self.finish(id);
    }

    fn finish(&self, id: RowId) {
        let day = self.today();
        let row = self.0.screen.with(|screen| match screen.day_row(&id)? {
            DayRow::Entry(entry) if screen.is_on_the_goals_page() && is_left_over(entry, day) => {
                Some((action::finish_leftover(entry, day), true, entry.clone()))
            }
            DayRow::Entry(entry) => {
                let changes = action::finish_or_reopen(entry, day);
                Some((changes, entry.state != EntryState::Done, entry.clone()))
            }
            DayRow::Leftover(entry) => Some((action::finish_leftover(entry, day), true, entry.clone())),
            DayRow::Habit(_) => None,
        });
        let Some((changes, done, entry)) = row else { return };
        if changes.is_empty() {
            let ahead = entry.day.filter(|_| action::is_too_early(&entry, day));
            self.say(&match ahead {
                Some(day) => format!("Too early: this one comes on {}", day.strftime("%A, %-d %B")),
                None => "A note has nothing to finish".to_owned(),
            });
            return;
        }
        let steps = steps_closed(&changes);
        if self.commit(changes).is_none() {
            return;
        }
        if !done {
            self.say(&format!("Open again: {}", entry.text));
        } else {
            self.say_done(&self.told_done(&entry, steps));
            let id = self.finished_row(&entry);
            if self.shows(&id) {
                self.select(Some(id.clone()));
                self.sweep(id);
            }
        }
    }

    fn told_done(&self, entry: &Entry, steps: usize) -> String {
        let after =
            if entry.is_repeating() { format!(". {}", self.what_comes_after(entry)) } else { String::new() };
        format!("{}{after}", done_words(&with_steps(&entry.text, steps)))
    }

    fn finished_row(&self, entry: &Entry) -> RowId {
        let own = entry.day.map(|day| RowId::Entry(occurrence_ref(&entry.reference, day)));
        own.filter(|own| self.shows(own)).unwrap_or(RowId::Entry(entry.reference.clone()))
    }

    pub(super) fn what_comes_after(&self, entry: &Entry) -> String {
        let next =
            self.entry_now(&entry.reference).filter(|next| next.is_repeating() && next.day != entry.day);
        match next.and_then(|next| next.day) {
            Some(day) => format!("Next on {}", day.strftime("%A, %-d %B")),
            None => "That was the last one".to_owned(),
        }
    }

    pub(super) fn finish_named(&self, reference: &str) {
        let day = self.today();
        let Some(entry) = self.entry_now(reference) else { return };
        let is_done = entry.state == EntryState::Done;
        let changes = if is_left_over(&entry, day) {
            action::finish_leftover(&entry, day)
        } else {
            action::finish_or_reopen(&entry, day)
        };
        let steps = steps_closed(&changes);
        if changes.is_empty() {
            self.say("It can be finished on its day");
        } else if self.commit(changes).is_some() {
            if is_done {
                self.say(&format!("Open again: {}", entry.text));
                return;
            }
            self.say_done(&self.told_done(&entry, steps));
        }
    }

    fn skip(&self) {
        let Some(reference) = self.entry_reference() else { return };
        let Some(entry) = self.entry_now(&reference) else { return };
        let changes = action::skip(&entry, self.today());
        if changes.is_empty() {
            self.say("Only something that repeats can be skipped");
        } else if self.commit(changes).is_some() {
            let after = match entry.day.filter(|_| !entry.is_repeating()) {
                Some(day) => format!("The one on {} is gone", day.strftime("%A, %-d %B")),
                None => self.what_comes_after(&entry),
            };
            self.say(&format!("Skipped: {}. {after}", entry.text));
        }
    }

    fn take_care(&self, need_type: NeedType, about: String) {
        self.0.history.borrow_mut().jumps();
        let show = |page: Page, id: RowId| {
            self.go(page);
            self.select(Some(id));
        };
        match need_type {
            NeedType::Bill => show(Page::Money, RowId::Bill(about)),
            NeedType::Budget => show(Page::Money, RowId::Budget(about)),
            NeedType::Deadline | NeedType::Behind => self.show_goal(RowId::Goal(about)),
            NeedType::Ask => self.show_on_board(about),
            NeedType::Review => {
                let week = self.0.screen.with(|screen| screen.data.review.week);
                show(Page::Review, RowId::Review(week));
                self.edit();
            }
            NeedType::Tape => {
                self.go(Page::Health);
                self.measure_all();
            }
            NeedType::Weigh => self.ask_value("weight"),
            NeedType::Rate => self.ask_value(&format!("rate {}", about.to_lowercase())),
            NeedType::Balances => {
                let oldest = self.0.screen.with(|screen| {
                    let accounts = screen.data.money.accounts.iter();
                    let counted = accounts.filter(|account| account.counted_on.is_some());
                    counted.min_by_key(|account| account.counted_on).map(|account| account.name.clone())
                });
                if let Some(name) = oldest {
                    show(Page::Money, RowId::Account(name));
                }
            }
        }
    }

    pub(super) fn advance_goal(&self, reference: &str) {
        let goal = self.0.screen.with(|screen| screen.goal(reference).cloned());
        let Some(goal) = goal else { return };
        let is_closed = self.0.screen.with(|screen| screen.reached(reference).is_some());
        if is_closed {
            self.open_goal_again(&goal);
        } else if goal.is_reached() {
            if self.commit(vec![Change::set("goal", reference, fields! { "state": "reached" })]).is_some() {
                self.say(&format!("Reached: {}. Well done. Press u to undo", goal.title));
            }
        } else if goal.follows_money {
            self.go(Page::Money);
            let row = RowId::Account(goal.measure);
            self.select(Some(row).filter(|id| self.rows().contains(id)));
        } else {
            self.ask_value(&goal.measure);
        }
    }

    fn pay(&self, reference: &str) {
        let Some(bill) = self.0.screen.with(|screen| screen.bill(reference).cloned()) else { return };
        let next = bill.after_payment();
        let changes = action::pay(&bill, self.today());
        if self.commit(changes).is_some() {
            self.say(&format!(
                "Paid {}, next on {}. Press u to undo",
                bill.title,
                next.strftime("%-d %B %Y")
            ));
        }
    }

    fn start_subtask(&self) {
        let parent = self.0.screen.with(|screen| match screen.selected_day_row() {
            Some(DayRow::Entry(entry) | DayRow::Leftover(entry)) if entry.entry_type == EntryType::Task => {
                let whole = entry.series.clone().filter(|_| entry.expected);
                Some(whole.or(entry.parent.clone()).unwrap_or_else(|| entry.reference.clone()))
            }
            _ => None,
        });
        match parent {
            Some(parent) => self.open_capture(Typing::Subtask(parent), ""),
            None => self.say("Choose a task first, then A adds a subtask to it"),
        }
    }

    pub(super) fn entry_reference(&self) -> Option<String> {
        let reference = self.0.screen.with(|screen| {
            let named = screen.selected().and_then(|id| screen.entry_named_by(id));
            named.map(str::to_owned)
        });
        if reference.is_none() {
            self.say("That works on tasks, events and notes");
        }
        reference
    }

    fn move_to(&self, day: Date, said: &str) {
        let Some(reference) = self.entry_reference() else { return };
        self.move_one(&reference, day, said);
    }

    pub(super) fn move_one(&self, reference: &str, day: Date, said: &str) {
        let Some(entry) = self.entry_now(reference) else { return };
        let changes = action::move_this_one(&entry, day, self.today());
        let is_only_this_one = entry.expected
            || matches!(changes.first(), Some(Change::Set { reference: Some(own), .. }) if *own != entry.reference);
        let is_there_already = entry.day == Some(day) && entry.last_day.is_none() && !entry.is_repeating();
        if changes.is_empty() || is_there_already {
            self.say(&format!("{} is already planned for this day", entry.text));
        } else if self.commit(changes).is_some() {
            let only = if is_only_this_one { ", only this one" } else { "" };
            self.say(&format!("{said}{only}: {}. Press u to undo", entry.text));
        }
    }

    fn drop_selected(&self) {
        let Some(id) = self.selected() else { return };
        let title = self.title_of(&id);
        if self.stop_repeating(&id) {
            return;
        }
        if self.drop_with_its_subtasks(&id) {
            return;
        }
        let (change, said) = match id {
            RowId::Entry(_) | RowId::Leftover(_) | RowId::Candidate(_) => return,
            RowId::Goal(reference) => {
                (Change::set("goal", reference, fields! { "state": "dropped" }), "Dropped")
            }
            RowId::Milestone(reference) => {
                (Change::set("milestone", reference, fields! { "state": "dropped" }), "Dropped")
            }
            RowId::BigGoal(_) => return,
            RowId::Bill(reference) => {
                (Change::set("bill", reference, fields! { "state": "stopped" }), "Stopped")
            }
            RowId::Account(name) => (Change::set("account", name, fields! { "state": "closed" }), "Closed"),
            RowId::Budget(category) => (Change::drop("budget", category), "No longer budgeted"),
            RowId::Transaction(reference) => (Change::drop("transaction", reference), "Dropped"),
            RowId::Session(reference) => (Change::drop("focus", reference), "Dropped"),
            RowId::Item(reference) => (Change::drop("item", reference), "Dropped"),
            RowId::Review(week) => (Change::drop("review", week.to_string()), "Dropped"),
            RowId::Measure(name) => {
                let said = match self.readings_of_the_last_day(&name) {
                    1 => format!("Dropped the last value of: {title}"),
                    count => format!("Dropped all {count} readings of the last day of: {title}"),
                };
                self.drop_measure(&name, None, &said);
                return;
            }
            RowId::MeasureDay(name, day) => {
                let said = match self.readings_on(&name, day) {
                    1 => format!("Dropped: {title}"),
                    count => format!("Dropped all {count} readings of: {title}"),
                };
                self.drop_measure(&name, Some(day), &said);
                return;
            }
            RowId::Calendar => {
                let how =
                    if self.is_on_calendar() { "{ and } go between things" } else { "Tab goes to the list" };
                self.say(&format!("Choose a line first. {how}"));
                return;
            }
            RowId::List(_) | RowId::Folder(_) | RowId::Group(_) | RowId::Detail(_) => return,
            RowId::Project(_)
            | RowId::Collection(_)
            | RowId::Attachment(_)
            | RowId::File(_)
            | RowId::MoreFiles(_) => {
                self.let_go_on_projects(&id);
                return;
            }
            RowId::Habit(_) | RowId::HabitDay(..) | RowId::Countdown(_) => {
                self.act_on_habits(Act::Drop);
                return;
            }
            RowId::Shelf(_) => {
                self.say("Open it with Enter, then choose one of them");
                return;
            }
            RowId::Need(..) | RowId::Waiting => {
                self.say("This goes away once you take care of it. Press Space");
                return;
            }
        };
        if let Change::Drop { kind, reference } = &change
            && self.0.store.borrow().record(kind, reference).is_none()
        {
            self.say("There is nothing to drop here");
            return;
        }
        if self.commit(vec![change]).is_some() {
            self.say(&format!("{said}: {title}. Press u to undo"));
        }
    }

    fn drop_with_its_subtasks(&self, id: &RowId) -> bool {
        let (RowId::Entry(reference) | RowId::Leftover(reference) | RowId::Candidate(reference)) = id else {
            return false;
        };
        self.drop_named(reference);
        true
    }

    fn stop_repeating(&self, id: &RowId) -> bool {
        let (RowId::Entry(reference) | RowId::Leftover(reference) | RowId::Candidate(reference)) = id else {
            return false;
        };
        let Some(series) = self.entry_now(reference).filter(Entry::is_repeating) else { return false };
        let changes = action::stop(&self.0.store.borrow(), &series);
        if self.commit(changes).is_some() {
            self.say(&format!("No longer repeats: {}. Press u to undo, n skips just one", series.text));
        }
        true
    }

    fn star(&self) {
        let Some(reference) = self.entry_reference() else { return };
        self.turn_star(&reference);
    }

    pub(super) fn turn_star(&self, reference: &str) {
        let Some(entry) = self.main_of(reference) else { return };
        if entry.entry_type != EntryType::Task {
            self.say("Only a task can be the main one");
            return;
        }
        if entry.state == EntryState::Done && !entry.top {
            self.say("It is done already. Space opens it again, then ! makes it the main one");
            return;
        }
        let star = Change::set("entry", &entry.reference, fields! { "top": !entry.top });
        if self.commit(vec![star]).is_some() {
            let said = if entry.top { "No longer the main task" } else { "Main task" };
            self.say(&format!("{said}: {}. Press u to undo", entry.text));
        }
    }

    fn main_of(&self, reference: &str) -> Option<Entry> {
        let entry = self.entry_now(reference)?;
        match entry.parent.as_deref().filter(|_| !entry.stands_alone()) {
            Some(parent) => self.entry_now(parent),
            None => Some(entry),
        }
    }

    fn clear_leftovers(&self) {
        let let_go = |entry: &Entry| {
            if entry.is_repeating() {
                return action::skip(entry, self.today());
            }
            action::let_go(&self.0.store.borrow(), entry)
        };
        let leftovers = self.0.screen.with(|screen| screen.data.today.leftovers.clone());
        let changes: Vec<Change> = leftovers.iter().flat_map(let_go).collect();
        if changes.is_empty() {
            self.say("Nothing is left over");
        } else if self.commit(changes).is_some() {
            self.say("Fresh start: everything left over is dropped. Press u to get it back");
        }
    }

    fn select_what_came_back(&self, reverted: &Reverted, forward: bool) {
        if reverted.kind == TRACKED && self.is_on_health() {
            let row = RowId::Measure(reverted.reference.clone());
            self.select(Some(row).filter(|id| self.shows(id)));
            return;
        }
        let is_back =
            reverted.was_gone || (!forward && matches!(reverted.kind.as_str(), "entry" | "project"));
        if !is_back {
            return;
        }
        let change = Change::set(&reverted.kind, &reverted.reference, fields! {});
        let measured = || self.row_of_measure(&reverted.reference).filter(|_| reverted.kind == "measure");
        let back = row_for(&change, &reverted.reference).or_else(measured).map(|id| match id {
            RowId::Entry(task) => self.row_of_task(&task),
            RowId::List(Filter::List(list)) if self.is_on_projects() => RowId::Project(list),
            id => id,
        });
        self.select(back.filter(|id| self.shows(id)));
    }

    fn step_history(&self, forward: bool) {
        if !forward && self.take_back_a_refusal() {
            return;
        }
        let result = {
            let mut store = self.0.store.borrow_mut();
            if forward { store.redo(Author::Me) } else { store.undo(Author::Me) }
        };
        match result {
            Ok(Some(reverted)) => {
                self.forget_the_refusal();
                self.reload();
                self.select_what_came_back(&reverted, forward);
                self.bring_back_in_focus(&reverted, forward);
                let text = match (reverted.kind.as_str(), reverted.reference.parse::<Date>()) {
                    ("review", Ok(week)) => {
                        format!("the review of {}", days_told(week, week.saturating_add(6.days())))
                    }
                    ("setting", _) if reverted.reference == BORN => "the birth date".to_owned(),
                    _ => reverted.text.clone(),
                };
                let verb = if forward { "Redone" } else { "Undone" };
                let more = if reverted.count > 1 {
                    format!(" and {} more", reverted.count - 1)
                } else {
                    String::new()
                };
                self.say(&format!("{verb}: {text}{more}"));
            }
            Ok(None) => self.say(if forward { "Nothing to redo" } else { "Nothing to undo" }),
            Err(error) => self.complain(&error.not_saved()),
        }
    }

    fn edit(&self) {
        match self.selected() {
            Some(RowId::Entry(reference) | RowId::Leftover(reference) | RowId::Candidate(reference)) => {
                let title = self.selected().map(|id| self.title_of(&id)).unwrap_or_default();
                self.open_capture(Typing::Editing(reference), &title);
            }
            Some(_) => self.edit_every_field(),
            None => self.say("Nothing is selected"),
        }
    }

    fn edit_every_field(&self) {
        if let Some(id) = self.selected() {
            self.edit_fields_of(id);
        }
    }

    pub(super) fn edit_fields_of(&self, id: RowId) {
        match id {
            RowId::Entry(reference) | RowId::Leftover(reference) | RowId::Candidate(reference) => {
                self.open_form("entry", Some(reference));
            }
            RowId::Habit(reference) | RowId::HabitDay(reference, _) => {
                self.open_form("habit", Some(reference));
            }
            RowId::Countdown(reference) => self.open_form("countdown", Some(reference)),
            RowId::Goal(reference) => self.open_form("goal", Some(reference)),
            RowId::BigGoal(reference) => self.open_form("big_goal", Some(reference)),
            RowId::Milestone(reference) => self.open_form("milestone", Some(reference)),
            RowId::Bill(reference) => self.open_form("bill", Some(reference)),
            RowId::Transaction(reference) => self.open_form("transaction", Some(reference)),
            RowId::Session(reference) => self.open_form("focus", Some(reference)),
            RowId::Item(reference) => self.open_form("item", Some(reference)),
            RowId::Account(name) => self.open_form("account", Some(name)),
            RowId::Budget(category) => {
                let known = self.0.store.borrow().record("budget", &category).is_some();
                if known {
                    self.open_form("budget", Some(category));
                } else {
                    self.open_capture(Typing::New, &format!("budget {category} "));
                }
            }
            RowId::Review(_) => self.write_answer(self.asked_question()),
            RowId::Measure(name) => self.correct(&name, None),
            RowId::MeasureDay(name, day) => self.correct(&name, Some(day)),
            RowId::Waiting => self.open_questions(),
            RowId::Need(need_type, about) => self.take_care(need_type, about),
            RowId::Calendar => self.open_capture(Typing::New, ""),
            RowId::Project(list) => self.open_form("list", Some(list)),
            RowId::Attachment(_) | RowId::File(_) => self.say("Life never changes files. Enter opens it"),
            RowId::List(_) | RowId::Folder(_) | RowId::Group(_) | RowId::Detail(_) | RowId::Shelf(_) => {}
            RowId::MoreFiles(_) | RowId::Collection(_) => {}
        }
    }
}
