use super::Ui;
use crate::ask::Tone;
use life_agent::talk::new_request;
use life_core::action::one_star_a_day;
use life_core::capture::{self, Capture, Target, understood_alone};
use life_core::event::Origin;
use life_core::{Author, Change, fields};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::describe::before_and_after;

const UNDERSTOOD_ALONE: &str = "Life understood this without the assistant";
const SAVED_WITHOUT: &str = "Saved without the assistant";

impl Ui {
    pub(in crate::ui) fn understood(&self, text: &str) -> Option<Capture> {
        let talk = &self.0.talk;
        if talk.is_asking() || !talk.mentions.borrow().ranges(text).is_empty() {
            return None;
        }
        self.0.screen.with(|screen| understood_alone(text, screen.data.today.day, &screen.data.known))
    }

    pub(in crate::ui) fn told_as_understood(&self, capture: &Capture) -> String {
        let shown = self.shown(&capture.changes);
        let Some(shown) = shown.last() else { return String::new() };
        let told = shown.in_two_columns(false);
        let parts: String = told.rows.iter().map(|row| row.told.as_str()).collect::<Vec<_>>().join("   ");
        format!("{}   {parts}", told.name)
    }

    fn shown(&self, changes: &[Change]) -> Vec<BeforeAndAfter> {
        before_and_after(changes, &self.0.store.borrow())
    }

    pub(in crate::ui) fn save_as_understood(&self, text: &str, capture: Capture) {
        self.save_alone(text, capture, UNDERSTOOD_ALONE);
    }

    pub(in crate::ui) fn save_as_a_task(&self, text: &str) {
        let (today, target) = (self.today(), Target::default());
        let lines: Vec<&str> = text.lines().map(str::trim).filter(|line| !line.is_empty()).collect();
        let several = |lines: &[&str]| {
            self.0.screen.with(|screen| {
                let known = &screen.data.known;
                capture::parse_several(lines.iter().copied(), &target, today, known)
            })
        };
        let plain = || {
            let task = |line: &&str| {
                Change::create("entry", fields! { "type": "task", "text": *line, "state": "open" })
            };
            lines.iter().map(task).collect::<Vec<_>>()
        };
        match several(&lines) {
            Some(capture) => self.save_alone(text, capture, SAVED_WITHOUT),
            None => {
                self.keep_changes(text, plain(), SAVED_WITHOUT);
            }
        }
    }

    fn save_alone(&self, text: &str, capture: Capture, told: &str) {
        if self.keep_changes(text, capture.changes, told) && capture.alarm.is_some() {
            self.close_the_window();
            self.tell_the_alarm(capture.alarm);
        }
    }

    fn keep_changes(&self, text: &str, changes: Vec<Change>, told: &str) -> bool {
        let talk = &self.0.talk;
        let said = new_request();
        let changes = one_star_a_day(&self.0.store.borrow(), changes, self.today());
        let shown = self.shown(&changes);
        let origin = Origin::default().said_in(Some(&said));
        let saved = self.0.store.borrow_mut().commit_from(Author::Me, Some(origin), |_| Ok(changes));
        if let Err(error) = saved {
            talk.window.tell(&error.not_saved(), Tone::Problem);
            return false;
        }
        self.write_in_the_line("");
        self.keep_the_line();
        self.keep_as_said(text);
        talk.window.begin(&said, text);
        talk.window.save(&said, &shown);
        talk.window.tell_of(&said, told, Tone::Quiet);
        talk.undoing.borrow_mut().saved(&said);
        self.reload();
        self.light_what_changed_for(&said);
        self.show_hints();
        true
    }
}
