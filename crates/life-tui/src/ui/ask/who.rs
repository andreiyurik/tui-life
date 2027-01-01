use super::Ui;
use crate::ask::Press;
use crate::connections::where_and_for_what;
use crate::key_row::{BETWEEN, How, Piece, button, key, told};
use crate::who_answers::WhoAnswers;
use life_agent::agent::Agent;
use life_agent::destination::Destination;
use life_core::about::About;
use life_core::complete::Completion;
use std::time::Duration;

const LONGEST_LOOK: Duration = Duration::from_secs(2);

impl Ui {
    pub(in crate::ui) fn look_who_could_answer(&self) {
        if self.0.talk.preferences.borrow().is_chosen() {
            return;
        }
        let who = &self.0.talk.window.who;
        let goes = {
            let preferences = self.0.talk.preferences.borrow();
            Agent::ALL
                .map(|agent| (agent, where_and_for_what(agent, &Destination::of(agent, None, &preferences))))
        };
        who.update(|who| who.look(goes.into()));
        self.find_out_who_is_here();
        let ui = self.clone();
        self.0.app.set_timeout(LONGEST_LOOK, move |_| {
            ui.0.talk.window.who.update(WhoAnswers::offer_what_is_known);
            ui.show_hints();
        });
    }

    pub(in crate::ui) fn is_choosing_who_answers(&self) -> bool {
        let talk = &self.0.talk;
        let is_untouched = talk.window.input.text().trim().is_empty() && !talk.window.has_turns();
        !talk.preferences.borrow().is_chosen()
            && !talk.is_asking()
            && (is_untouched || talk.wants_an_answer.get())
    }

    pub(in crate::ui) fn must_choose_who_answers(&self) -> bool {
        let is_chosen = self.0.talk.preferences.borrow().is_chosen();
        if !is_chosen {
            self.0.talk.wants_an_answer.set(true);
            self.0.talk.window.offer(Completion::default());
            self.place_the_window();
            self.show_hints();
        }
        !is_chosen
    }

    pub(in crate::ui) fn step_who_answers(&self, by: isize) {
        self.0.talk.window.who.update(|who| who.step(by));
        self.show_hints();
    }

    pub(in crate::ui) fn choose_who_answers(&self) {
        let talk = &self.0.talk;
        let chosen = talk.window.who.with(|who| who.chosen().map(|agent| (agent, who.is_found(agent))));
        let Some((agent, is_found)) = chosen else { return };
        talk.wants_an_answer.set(false);
        if is_found && agent.is_own_program() {
            talk.preferences.borrow_mut().prefer_agent(agent);
            self.remember_choice();
            self.show_hints();
            return;
        }
        self.close_the_window();
        self.open_settings_of(agent);
        self.0.overlay.is_from_the_window.set(true);
    }

    pub(super) fn show_who_could_answer(&self) -> Option<Vec<Piece<Press>>> {
        let is_choosing = self.is_choosing_who_answers();
        let window = &self.0.talk.window;
        window.show_who_could_answer(is_choosing);
        let agent = window.who.with(|who| who.chosen());
        is_choosing.then(|| {
            agent.map_or_else(Vec::new, |agent| {
                let choose = button("Enter", &format!("choose {}", agent.name()), Press::Send);
                let others = [told(BETWEEN, How::Quiet), told("↑ ↓  the others", How::Quiet)];
                choose.into_iter().chain(others).collect()
            })
        })
    }

    pub(super) fn show_that_the_note_goes_along(&self, is_understood: bool) {
        let talk = &self.0.talk;
        let goes = talk.preferences.borrow().is_chosen() && !talk.is_the_note_sent.get();
        let is_shown = goes && !is_understood && !talk.is_asking();
        let has_note = is_shown && !About::of(&self.0.store.borrow()).is_empty();
        let pieces = has_note.then(|| {
            let words = format!("Each request has your note and {}", self.where_words_go());
            let first = [told(words, How::Quiet), told(BETWEEN, How::Quiet)];
            first.into_iter().chain(key("/about", "opens it", Press::AboutYou)).collect()
        });
        talk.window.show_what_goes_along(pieces.unwrap_or_default());
    }
}
