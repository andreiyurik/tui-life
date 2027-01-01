use super::Ui;
use super::sheet::Content;
use crate::about_you::{NoteSheet, told_where_it_goes};
use life_core::about::About;
use opentui::prelude::*;

impl Ui {
    pub(super) fn open_the_note(&self) {
        if !self.save_the_note() {
            self.show_sheet();
            return;
        }
        let preferences = self.preferences();
        let goes = preferences
            .is_chosen()
            .then(|| told_where_it_goes(preferences.agent().name(), &self.where_words_go()));
        let about = About::of(&self.0.store.borrow());
        let pad = &self.0.overlay.pad;
        pad.set_text(about.text());
        self.open_sheet(Content::AboutYou(Box::new(NoteSheet::new(about, goes))));
        pad.perform(EditorAction::BufferEnd).visible(true).focus();
    }

    pub(super) fn save_the_note(&self) -> bool {
        let changes = match &*self.0.overlay.content.borrow() {
            Some(Content::AboutYou(note)) => note.changes(),
            _ => return true,
        };
        if changes.is_empty() {
            return true;
        }
        let problem = self.try_commit(changes).err();
        let is_saved = problem.is_none();
        if let Some(Content::AboutYou(note)) = &mut *self.0.overlay.content.borrow_mut() {
            match problem {
                Some(problem) => note.failed(problem),
                None => note.is_saved_as(About::of(&self.0.store.borrow())),
            }
        }
        if is_saved {
            let is_u_a_letter = self.0.overlay.is_from_the_window.get() || self.0.talk.is_open.get();
            self.say(if is_u_a_letter { "Saved" } else { "Saved. u takes it back" });
        }
        is_saved
    }

    pub(super) fn save_the_note_and_close(&self) {
        if self.save_the_note() {
            self.close_sheet_and_go_back();
        } else {
            self.show_sheet();
        }
    }

    pub(super) fn discard_what_changed_in_the_note(&self) {
        self.close_sheet_and_go_back();
        self.say("The note stays as it was");
    }

    pub(super) fn close_sheet_and_go_back(&self) {
        let is_from_the_window = self.0.overlay.is_from_the_window.take();
        self.close_sheet();
        if is_from_the_window {
            self.open_the_window();
        }
    }
}
