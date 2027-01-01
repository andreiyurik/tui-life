use super::{Typing, Ui};
use crate::cockpit::OnCockpit;
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{RowId, Screen};
use jiff::civil::Date;
use life_core::one_thing;
use life_core::today::{Entry, EntryState};
use life_core::{Change, fields};

pub(super) fn told_choice(entry: &Entry, day: Date, today: Date) -> String {
    let named = if day == today { "today" } else { "tomorrow" };
    let text = &entry.text;
    if entry.day.is_some() && !entry.is_on(day) {
        return format!("Moved to {named} as the main task: {text}. Press u to undo");
    }
    format!("Main task {named}: {text}. Press u to undo")
}

impl Ui {
    pub(super) fn act_on_cockpit(&self, act: Act) -> bool {
        if act == Act::CloseDay {
            self.close_the_day();
            return true;
        }
        if !self.0.screen.with(Screen::is_on_cockpit) {
            return false;
        }
        let is_light_open = self.0.screen.with(Screen::is_light_open);
        match (act, self.selected()) {
            (Act::Close, _) if is_light_open => self.close_the_light(),
            (Act::Edit, _) if is_light_open => self.choose_a_place(),
            (Act::Fold, _) => self.turn_the_light(),
            (Act::Star | Act::Toggle, Some(RowId::Candidate(task))) => self.choose_the_one(&task),
            (Act::Star, Some(RowId::Entry(task))) => {
                let closing = self.0.screen.with(Screen::closing);
                let is_main =
                    self.entry_now(&task).is_some_and(|entry| entry.top && entry.state == EntryState::Open);
                if !is_main || closing.is_some() {
                    return false;
                }
                self.offer_others_than(task);
            }
            (Act::Close, _) if self.0.screen.with(Screen::is_replacing) => {
                self.0.screen.update(|screen| {
                    screen.keep_the_main_one();
                    let main = screen.main_thing().map(|main| RowId::Entry(main.reference.clone()));
                    if let Some(main) = main {
                        screen.select(main);
                    }
                });
            }
            (Act::Close, _) if self.0.screen.with(Screen::is_closing) => self.stop_closing(),
            _ => return false,
        }
        true
    }

    fn offer_others_than(&self, task: String) {
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.cockpit.set_aside = Some((screen.data.today.day, task));
            if let Some(first) = screen.candidates().first().filter(|_| screen.is_offering()) {
                screen.select(RowId::Candidate(first.task.reference.clone()));
            }
        });
    }

    fn close_the_day(&self) {
        self.go(Page::Cockpit);
        self.0.screen.update(|screen| {
            screen.cockpit.closing_day = Some(screen.data.today.day);
            screen.cockpit.set_aside = None;
            screen.message = None;
            screen.choose_something();
        });
    }

    fn stop_closing(&self) {
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.stop_closing();
            screen.choose_something();
        });
    }

    pub(super) fn choose_the_one(&self, task: &str) {
        let Some(entry) = self.entry_now(task) else { return };
        let today = self.today();
        let day = self.0.screen.with(Screen::day_to_choose_for);
        let earlier = self.0.screen.with(Screen::replaced);
        let mut changes = one_thing::choose(&entry, day, today);
        changes.extend(earlier.map(|main| Change::set("entry", main, fields! { "top": false })));
        if self.commit(changes).is_none() {
            return;
        }
        self.0.screen.update(|screen| screen.cockpit.set_aside = None);
        let row = self.row_of_task(task);
        self.select(Some(row).filter(|row| self.shows(row)));
        self.say(&told_choice(&entry, day, today));
    }

    pub(super) fn do_on_cockpit(&self, what: OnCockpit) {
        let main = self.0.screen.with(|screen| screen.main_thing().map(|entry| entry.reference.clone()));
        match (what, main) {
            (OnCockpit::Calendar, _) => self.open_calendar(self.today()),
            (OnCockpit::Goal(goal), _) => self.show_goal(RowId::Goal(goal)),
            (OnCockpit::Choose(task), _) => self.choose_the_one(&task),
            (OnCockpit::Try(example), _) => self.open_capture(Typing::New, example),
            (OnCockpit::StepTo(goal), _) => self.open_capture(Typing::Step(goal), ""),
            (OnCockpit::Ask(question), _) => {
                self.open_the_window();
                if self.asked_text().is_empty() {
                    self.write_in_the_line(question);
                }
            }
            (_, None) => {}
            (OnCockpit::Done, Some(main)) => self.finish_in_its_list(&main),
            (OnCockpit::Focus, Some(main)) => {
                self.select(Some(RowId::Entry(main)));
                self.perform(Act::Focus);
            }
            (OnCockpit::Another, Some(main)) => {
                self.select(Some(RowId::Entry(main.clone())));
                self.offer_others_than(main);
            }
        }
    }
}
