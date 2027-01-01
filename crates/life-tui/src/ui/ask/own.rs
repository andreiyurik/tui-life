use super::Ui;
use crate::ask::Tone;
use crate::ui::talk::{CHANGED_MEANWHILE, Written};
use life_agent::talk::new_request;
use life_core::action::one_star_a_day;
use life_core::capture::understood_alone;
use life_core::event::Origin;
use life_core::{Author, Change, Error, fields};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::describe::before_and_after;

const UNDERSTOOD_ALONE: &str = "Life understood this without the assistant";
const SAVED_WITHOUT: &str = "Saved without the assistant";

pub(in crate::ui) struct Understood {
    changes: Vec<Change>,
    shown: Vec<BeforeAndAfter>,
}

fn without_the_last_dot(text: &str) -> &str {
    let text = text.trim_end();
    text.strip_suffix('.').filter(|rest| !rest.ends_with('.')).unwrap_or(text)
}

impl Ui {
    pub(in crate::ui) fn understood(&self, text: &str) -> Option<Understood> {
        let talk = &self.0.talk;
        let has_mentions = !talk.mentions.borrow().ranges(text).is_empty();
        let is_settled = talk.is_asking() || self.is_choosing_who_answers();
        if is_settled || has_mentions || self.is_a_returned_line() {
            return None;
        }
        let is_spoken = talk.written.get() == Written::BySpeech;
        let text = if is_spoken { without_the_last_dot(text) } else { text };
        let capture =
            self.0.screen.with(|screen| understood_alone(text, screen.data.today.day, &screen.data.known))?;
        let changes = one_star_a_day(&self.0.store.borrow(), capture.changes, self.today());
        let shown = before_and_after(&changes, &self.0.store.borrow());
        Some(Understood { changes, shown })
    }

    pub(in crate::ui) fn show_what_is_understood(&self, text: &str) -> bool {
        let understood = self.understood(text);
        self.0.talk.window.show_preview(understood.as_ref().map(|understood| understood.shown.as_slice()));
        understood.is_some()
    }

    pub(in crate::ui) fn save_as_understood(&self, text: &str, understood: Understood) {
        let preview = &self.0.talk.window.preview;
        if !preview.shows(&understood.shown) {
            self.show_hints();
            return;
        }
        if let Some(wait) = preview.time_until_it_is_drawn() {
            let (ui, text) = (self.clone(), text.to_owned());
            self.0.app.set_timeout(wait, move |_| {
                if ui.0.talk.is_open.get() && ui.0.talk.window.input.text().trim() == text {
                    ui.submit_in_the_window();
                }
            });
            return;
        }
        if !preview.may_be_saved() {
            return;
        }
        let Understood { changes, shown } = understood;
        self.keep_changes(text, changes, &shown, UNDERSTOOD_ALONE);
    }

    pub(in crate::ui) fn save_as_a_task(&self, text: &str) {
        let task =
            |line: &str| Change::create("entry", fields! { "type": "task", "text": line, "state": "open" });
        let lines = text.lines().map(str::trim).filter(|line| !line.is_empty());
        let changes: Vec<Change> = lines.map(task).collect();
        let shown = before_and_after(&changes, &self.0.store.borrow());
        self.keep_changes(text, changes, &shown, SAVED_WITHOUT);
    }

    fn keep_changes(&self, text: &str, changes: Vec<Change>, shown: &[BeforeAndAfter], told: &str) {
        let talk = &self.0.talk;
        let said = new_request();
        let origin = Origin::default().said_in(Some(&said));
        let saved = self.0.store.borrow_mut().commit_from(Author::Me, Some(origin), |store| {
            match before_and_after(&changes, store) == shown {
                true => Ok(changes),
                false => Err(Error::invalid(CHANGED_MEANWHILE)),
            }
        });
        if let Err(error) = saved {
            talk.window.tell(&error.not_saved(), Tone::Problem);
            self.reload();
            self.show_hints();
            return;
        }
        self.write_in_the_line("");
        self.keep_the_line();
        self.keep_as_said(text);
        talk.window.begin(&said, text);
        talk.window.save(&said, shown);
        talk.window.tell_of(&said, told, Tone::Quiet);
        talk.undoing.borrow_mut().saved(&said);
        self.reload();
        self.light_what_changed_for(&said);
        self.show_hints();
    }
}
