use super::Ui;
use crate::cockpit::{Closing, OnCockpit};
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{RowId, Screen};
use jiff::ToSpan;
use life_core::one_thing;
use life_core::today::EntryState;

impl Ui {
    pub(super) fn act_on_cockpit(&self, act: Act) -> bool {
        if act == Act::CloseDay {
            self.close_the_day();
            return true;
        }
        if !self.0.screen.with(Screen::is_on_cockpit) {
            return false;
        }
        match (act, self.selected()) {
            (Act::Star | Act::Toggle, Some(RowId::Candidate(task))) => self.choose_the_one(&task),
            (Act::Star, Some(RowId::Entry(task))) => {
                let closing = self.0.screen.with(Screen::closing);
                let is_main =
                    self.entry_now(&task).is_some_and(|entry| entry.top && entry.state == EntryState::Open);
                if !is_main || closing.is_some() {
                    return false;
                }
                self.turn_star(&task);
                self.offer_others_than(task);
            }
            (Act::Close, _) if self.0.screen.with(|screen| screen.cockpit.is_closing) => self.stop_closing(),
            _ => return false,
        }
        true
    }

    fn offer_others_than(&self, task: String) {
        self.0.screen.update(|screen| {
            screen.cockpit.set_aside = Some(task);
            if let Some(first) = screen.candidates().first().filter(|_| screen.is_offering()) {
                screen.select(RowId::Candidate(first.task.reference.clone()));
            }
        });
    }

    fn close_the_day(&self) {
        self.go(Page::Cockpit);
        self.0.screen.update(|screen| {
            screen.cockpit.is_closing = true;
            screen.cockpit.set_aside = None;
            screen.message = None;
            screen.choose_something();
        });
    }

    fn stop_closing(&self) {
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.cockpit.is_closing = false;
            screen.choose_something();
        });
    }

    pub(super) fn choose_the_one(&self, task: &str) {
        let Some(entry) = self.entry_now(task) else { return };
        let today = self.today();
        let is_for_tomorrow = self.0.screen.with(|screen| screen.closing() == Some(Closing::Choosing));
        let day = if is_for_tomorrow { today.saturating_add(1.day()) } else { today };
        if self.commit(one_thing::choose(&entry, day, today)).is_none() {
            return;
        }
        self.0.screen.update(|screen| screen.cockpit.set_aside = None);
        let row = self.row_of_task(task);
        self.select(Some(row).filter(|row| self.shows(row)));
        let said = if is_for_tomorrow { "Main task tomorrow" } else { "Main task today" };
        self.say(&format!("{said}: {}. Press u to undo", entry.text));
    }

    pub(super) fn do_on_cockpit(&self, what: OnCockpit) {
        let main = self.0.screen.with(|screen| screen.main_thing().map(|entry| entry.reference.clone()));
        match (what, main) {
            (OnCockpit::Calendar, _) => self.open_calendar(self.today()),
            (OnCockpit::Goal(goal), _) => self.show_goal(RowId::Goal(goal)),
            (OnCockpit::Choose(task), _) => self.choose_the_one(&task),
            (_, None) => {}
            (OnCockpit::Done, Some(main)) => self.finish_in_its_list(&main),
            (OnCockpit::Focus, Some(main)) => {
                self.select(Some(RowId::Entry(main)));
                self.perform(Act::Focus);
            }
            (OnCockpit::Another, Some(main)) => {
                self.select(Some(RowId::Entry(main.clone())));
                let is_open = self.entry_now(&main).is_some_and(|entry| entry.state == EntryState::Open);
                if is_open {
                    self.perform(Act::Star);
                } else {
                    self.turn_star(&main);
                    self.offer_others_than(main);
                }
            }
        }
    }
}
