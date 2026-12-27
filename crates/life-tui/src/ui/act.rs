use super::{Typing, Ui};
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{DayRow, RowId, Screen};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::action::{self, on_day};
use life_core::library::ItemState;
use life_core::need::NeedType;
use life_core::today::{EntryState, EntryType};
use life_core::{Author, Change, Fields, fields};

impl Ui {
    pub fn perform(&self, act: Act) {
        if self.0.screen.with(|screen| screen.help) {
            self.0.screen.update(|screen| screen.help = false);
            if matches!(act, Act::Help | Act::Close | Act::Quit) {
                return;
            }
        }
        self.forget_pointer();
        if self.steer_picker(act) {
            return;
        }
        let is_calendar = self.selected() == Some(RowId::Calendar);
        match act {
            Act::Down if is_calendar => self.show_day(self.shown_day().saturating_add(1.week())),
            Act::Up if is_calendar => self.show_day(self.shown_day().saturating_sub(1.week())),
            Act::First if is_calendar => self.show_day(self.shown_day().first_of_month()),
            Act::Last if is_calendar => self.show_day(self.shown_day().last_of_month()),
            Act::Today if is_calendar => self.show_day(self.today()),
            Act::Month => self.toggle_month(),
            Act::PreviousMonth => self.step_month(-1),
            Act::NextMonth => self.step_month(1),
            Act::GoToDay => self.open_capture(Typing::GoToDay, ""),
            Act::Move => self.open_picker(),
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
            Act::Focus => self.toggle_focus(),
            Act::Toggle => self.toggle(),
            Act::Add => {
                let words = if self.is_focused() { "" } else { self.page().first_words() };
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
            Act::Help => self.0.screen.update(|screen| screen.help = true),
            Act::Close => self.back(),
            Act::Quit => self.0.app.quit(),
        }
    }

    fn rows(&self) -> Vec<RowId> {
        self.0.screen.with(Screen::rows)
    }

    fn lines(&self) -> Vec<RowId> {
        let mut rows = self.rows();
        rows.retain(|id| *id != RowId::Calendar);
        rows
    }

    fn page(&self) -> Page {
        self.0.screen.with(|screen| screen.page)
    }

    fn is_focused(&self) -> bool {
        self.0.screen.with(|screen| screen.is_focused)
    }

    pub(super) fn title_of(&self, id: &RowId) -> String {
        self.0.screen.with(|screen| screen.title_of(id))
    }

    fn back(&self) {
        let has_message = self.0.screen.with(|screen| screen.message.is_some());
        if has_message {
            self.0.screen.update(|screen| screen.message = None);
        } else if self.0.chat.is_open() {
            self.close_chat();
        } else if self.is_focused() {
            self.toggle_focus();
        } else if self.is_on_journal() && self.0.screen.with(|screen| screen.is_month_view) {
            self.toggle_month();
        } else if self.page() == Page::Journal && self.0.journal_day.get().is_some() {
            self.show_day(self.today());
        } else {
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
        self.select(open.or_else(|| panes[next].first().cloned()));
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
        self.0.journal_day.set(Some(day).filter(|day| *day != self.today()));
        self.reload();
        self.0.screen.update(|screen| {
            screen.browsed_month = None;
            if stays_in_calendar {
                screen.select(RowId::Calendar);
            } else {
                screen.leave_calendar();
            }
        });
    }

    fn toggle_focus(&self) {
        self.0.screen.update(|screen| {
            screen.is_focused = !screen.is_focused;
            if screen.is_focused {
                let is_ready = screen.selected_day_row().is_some_and(DayRow::is_open);
                if !is_ready && let Some(first) = screen.first_open() {
                    screen.select(first);
                }
            }
            screen.choose_something();
        });
        self.reveal();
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
            RowId::Entry(_) | RowId::Leftover(_) | RowId::Habit(_) => self.finish(id),
            RowId::Need(need_type, about) => self.take_care(need_type, about),
            RowId::Goal(reference) => self.advance_goal(&reference),
            RowId::Measure(name) => self.open_capture(Typing::New, &format!("{name} ")),
            RowId::Account(name) => self.open_capture(Typing::New, &format!("balance {name} ")),
            RowId::Bill(reference) => self.pay(&reference),
            RowId::Item(reference) => self.advance_item(&reference),
            RowId::Budget(_) | RowId::Transaction(_) | RowId::Review(_) => self.edit(),
        }
    }

    fn finish(&self, id: RowId) {
        let day = self.today();
        let change = self.0.screen.with(|screen| match screen.day_row(&id)? {
            DayRow::Entry(entry) => {
                Some((action::finish_or_reopen(entry, day), entry.state != EntryState::Done))
            }
            DayRow::Leftover(entry) => Some((action::finish_leftover(entry, day), true)),
            DayRow::Habit(habit) => Some((vec![action::check_or_uncheck(habit, day)], !habit.done_today)),
        });
        let Some((changes, done)) = change.filter(|(changes, _)| !changes.is_empty()) else {
            self.say("A note has nothing to finish");
            return;
        };
        if self.commit(changes).is_some() && done {
            let id = match id {
                RowId::Leftover(reference) => RowId::Entry(reference),
                id => id,
            };
            if self.rows().contains(&id) {
                self.select(Some(id.clone()));
                self.sweep(id);
            }
        }
    }

    fn take_care(&self, need_type: NeedType, about: String) {
        let show = |page: Page, id: RowId| {
            self.go(page);
            self.select(Some(id));
        };
        match need_type {
            NeedType::Bill => show(Page::Money, RowId::Bill(about)),
            NeedType::Budget => show(Page::Money, RowId::Budget(about)),
            NeedType::Deadline | NeedType::Behind => show(Page::Goals, RowId::Goal(about)),
            NeedType::Review => {
                let week = self.0.screen.with(|screen| screen.data.review.week);
                show(Page::Review, RowId::Review(week));
                self.edit();
            }
            NeedType::Tape => self.measure_next(),
            NeedType::Weigh => self.open_capture(Typing::New, "weight "),
            NeedType::Rate => self.open_capture(Typing::New, &format!("rate {} ", about.to_lowercase())),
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

    fn advance_goal(&self, reference: &str) {
        let goal = self.0.screen.with(|screen| screen.goal(reference).cloned());
        let Some(goal) = goal else { return };
        if goal.is_reached() {
            if self.commit(vec![Change::set("goal", reference, fields! { "state": "reached" })]).is_some() {
                self.say(&format!("Reached: {}. Well done", goal.title));
            }
        } else if goal.follows_money {
            self.go(Page::Money);
            let row = RowId::Account(goal.measure);
            self.select(Some(row).filter(|id| self.rows().contains(id)));
        } else {
            self.open_capture(Typing::New, &format!("{} ", goal.measure));
        }
    }

    fn pay(&self, reference: &str) {
        let Some(bill) = self.0.screen.with(|screen| screen.bill(reference).cloned()) else { return };
        let next = bill.after_payment();
        let changes = action::pay(&bill, self.today());
        if self.commit(changes).is_some() {
            self.say(&format!("Paid {}, next on {}", bill.title, next.strftime("%-d %B %Y")));
        }
    }

    fn advance_item(&self, reference: &str) {
        let Some(item) = self.0.screen.with(|screen| screen.item(reference).cloned()) else { return };
        let put = |state: ItemState| vec![action::put_item(&item, state, self.today())];
        match item.state {
            ItemState::Want => {
                if self.commit(put(ItemState::Now)).is_some() {
                    self.say(&format!("Started {}", item.title));
                }
            }
            ItemState::Now => {
                if self.commit(put(ItemState::Done)).is_some() {
                    self.say(&format!("Finished {}. Press r to rate it", item.title));
                    self.open_capture(Typing::Takeaway(reference.to_owned()), "");
                }
            }
            ItemState::Done => self.edit(),
        }
    }

    fn rate(&self) {
        let Some(RowId::Item(reference)) = self.selected() else {
            self.say("Only books, films and articles have a rating");
            return;
        };
        let rating = self.0.screen.with(|screen| screen.item(&reference).and_then(|item| item.rating));
        let next = rating.map_or(5.0, |rating| if rating <= 1.0 { 5.0 } else { rating.round() - 1.0 });
        self.commit(vec![Change::set("item", reference, fields! { "rating": next })]);
    }

    fn open_link(&self) {
        let link = match self.selected() {
            Some(RowId::Item(reference)) => {
                self.0.screen.with(|screen| screen.item(&reference).and_then(|item| item.link.clone()))
            }
            _ => None,
        };
        let is_web = |link: &String| link.starts_with("https://") || link.starts_with("http://");
        match link.filter(is_web) {
            None => self.say("There is no web link here"),
            Some(link) => match (self.0.options.open_link)(&link) {
                Ok(()) => self.say(&format!("Opened {link}")),
                Err(error) => self.complain(&format!("Could not open the link: {error}")),
            },
        }
    }

    fn start_subtask(&self) {
        let parent = self.0.screen.with(|screen| match screen.selected_day_row() {
            Some(DayRow::Entry(entry) | DayRow::Leftover(entry)) if entry.entry_type == EntryType::Task => {
                Some(entry.parent.clone().unwrap_or_else(|| entry.reference.clone()))
            }
            _ => None,
        });
        match parent {
            Some(parent) => self.open_capture(Typing::Subtask(parent), ""),
            None => self.say("Choose a task first, then A adds a subtask to it"),
        }
    }

    pub(super) fn entry_reference(&self) -> Option<String> {
        match self.selected()? {
            RowId::Entry(reference) | RowId::Leftover(reference) => Some(reference),
            _ => {
                self.say("That works on tasks, events and notes");
                None
            }
        }
    }

    fn change_entry(&self, fields: Fields, said: &str) {
        let Some(reference) = self.entry_reference() else { return };
        let title = self.selected().map(|id| self.title_of(&id)).unwrap_or_default();
        if self.commit(vec![Change::set("entry", reference, fields)]).is_some() {
            self.say(&format!("{said}: {title}"));
        }
    }

    fn move_to(&self, day: Date, said: &str) {
        self.change_entry(on_day(day), said);
    }

    fn drop_selected(&self) {
        let Some(id) = self.selected() else { return };
        let title = self.title_of(&id);
        let (change, said) = match id {
            RowId::Entry(reference) | RowId::Leftover(reference) => {
                (Change::set("entry", reference, fields! { "state": "dropped" }), "Dropped")
            }
            RowId::Goal(reference) => {
                (Change::set("goal", reference, fields! { "state": "dropped" }), "Dropped")
            }
            RowId::Habit(reference) => {
                (Change::set("habit", reference, fields! { "state": "paused" }), "Paused")
            }
            RowId::Bill(reference) => {
                (Change::set("bill", reference, fields! { "state": "stopped" }), "Stopped")
            }
            RowId::Account(name) => (Change::set("account", name, fields! { "state": "closed" }), "Closed"),
            RowId::Budget(category) => (Change::drop("budget", category), "No longer budgeted"),
            RowId::Transaction(reference) => (Change::drop("transaction", reference), "Dropped"),
            RowId::Item(reference) => (Change::drop("item", reference), "Dropped"),
            RowId::Review(week) => (Change::drop("review", week.to_string()), "Dropped"),
            RowId::Measure(name) => {
                let day = self.0.screen.with(|screen| screen.measure(&name).map(|measure| measure.day));
                let reference = format!("{name}/{}", day.unwrap_or(self.today()));
                (Change::drop("measure", reference), "Dropped the last value of")
            }
            RowId::Calendar => {
                self.say("Choose a line first. Tab goes to the list");
                return;
            }
            RowId::Need(..) => {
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

    fn star(&self) {
        let is_top = self.0.screen.with(|screen| match screen.selected_day_row() {
            Some(DayRow::Entry(entry) | DayRow::Leftover(entry)) => entry.top,
            _ => false,
        });
        self.change_entry(fields! { "top": !is_top }, if is_top { "No longer on top" } else { "On top" });
    }

    fn clear_leftovers(&self) {
        let changes: Vec<Change> = self.0.screen.with(|screen| {
            let leftovers = screen.data.today.leftovers.iter();
            leftovers
                .map(|entry| Change::set("entry", &entry.reference, fields! { "state": "dropped" }))
                .collect()
        });
        if changes.is_empty() {
            self.say("Nothing is left over");
        } else if self.commit(changes).is_some() {
            self.say("Fresh start: everything left over is dropped. Press u to get it back");
        }
    }

    fn step_history(&self, forward: bool) {
        let result = {
            let mut store = self.0.store.borrow_mut();
            if forward { store.redo(Author::Me) } else { store.undo(Author::Me) }
        };
        match result {
            Ok(Some(reverted)) => {
                self.reload();
                let verb = if forward { "Redone" } else { "Undone" };
                let more = if reverted.count > 1 {
                    format!(" and {} more", reverted.count - 1)
                } else {
                    String::new()
                };
                self.say(&format!("{verb}: {}{more}", reverted.text));
            }
            Ok(None) => self.say(if forward { "Nothing to redo" } else { "Nothing to undo" }),
            Err(error) => self.complain(&error.to_string()),
        }
    }

    fn edit(&self) {
        match self.selected() {
            Some(RowId::Entry(reference) | RowId::Leftover(reference)) => {
                let title = self.selected().map(|id| self.title_of(&id)).unwrap_or_default();
                self.open_capture(Typing::Editing(reference), &title);
            }
            Some(_) => self.edit_every_field(),
            None => self.say("Nothing is selected"),
        }
    }

    fn edit_every_field(&self) {
        let Some(id) = self.selected() else { return };
        match id {
            RowId::Entry(reference) | RowId::Leftover(reference) => self.open_form("entry", Some(reference)),
            RowId::Habit(reference) => self.open_form("habit", Some(reference)),
            RowId::Goal(reference) => self.open_form("goal", Some(reference)),
            RowId::Bill(reference) => self.open_form("bill", Some(reference)),
            RowId::Transaction(reference) => self.open_form("transaction", Some(reference)),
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
            RowId::Review(week) => {
                let reference = week.to_string();
                let store = self.0.store.borrow();
                let mut values = store
                    .record("review", &reference)
                    .map(|record| record.fields.clone())
                    .unwrap_or_default();
                drop(store);
                values.extend(fields! { "week": week });
                self.open_form_with("review", Some(reference), Some(values));
            }
            RowId::Measure(name) => {
                let day = self.0.screen.with(|screen| screen.measure(&name).map(|measure| measure.day));
                let reference = format!("{name}/{}", day.unwrap_or(self.today()));
                let exists = self.0.store.borrow().record("measure", &reference).is_some();
                if exists {
                    self.open_form("measure", Some(reference));
                } else {
                    self.say("Life calculates this from your other measures");
                }
            }
            RowId::Need(need_type, about) => self.take_care(need_type, about),
            RowId::Calendar => self.open_capture(Typing::New, ""),
        }
    }
}
