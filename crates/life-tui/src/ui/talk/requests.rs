use super::{Ended, Heard, LONGEST_WAIT_FOR_A_LATE_CALL, Phase};
use crate::ask::Tone;
use crate::ui::Ui;
use crate::ui::whereabouts::topic_of;
use life_agent::session::Trouble;
use life_agent::talk::new_request;
use life_agent::talk::queue::{Mentioned, Request};

const CUT_OFF: &str = "The last request was cut off";
const NOTHING_OF_IT_WAS_SAVED: &str = "Nothing of it was saved, and your words are in the line again";
const SOME_OF_IT_WAS_SAVED: &str = "Something of it was saved. Ctrl+Z takes it back";

impl Ui {
    pub(in crate::ui) fn tell_what_was_cut_off(&self) {
        let talk = &self.0.talk;
        let taken = talk.talk.borrow_mut().take_what_was_cut_off();
        let cut_off = taken.unwrap_or_else(|error| {
            self.complain(&format!("Could not read the last talk: {error}"));
            Vec::new()
        });
        for exchange in cut_off {
            let said = &exchange.said;
            talk.repeats.borrow_mut().break_off(said, &exchange.you);
            let (shown, mentioned) =
                exchange.at_work.map(|at_work| (at_work.shown, at_work.mentioned)).unwrap_or_default();
            talk.mentions.borrow_mut().remember(mentioned);
            talk.window.begin(said, &exchange.you);
            talk.ended.set(Some(Ended::Failed));
            if !self.0.store.borrow().has_saved_for(said) {
                talk.window.tell(&format!("{CUT_OFF}\n{NOTHING_OF_IT_WAS_SAVED}"), Tone::Problem);
                self.give_back_words(vec![exchange.you]);
                continue;
            }
            talk.undoing.borrow_mut().saved(said);
            let told = if shown.is_empty() {
                format!("{CUT_OFF}\n{SOME_OF_IT_WAS_SAVED}")
            } else {
                CUT_OFF.to_owned()
            };
            talk.window.save(said, &shown);
            talk.window.tell(&told, Tone::Problem);
        }
        self.show_the_sign();
    }

    pub(in crate::ui) fn correct_the_request(&self, words: &str) {
        let talk = &self.0.talk;
        talk.talk.borrow_mut().correct(words, talk.mentions.borrow().in_text(words));
        if let Some(said) = self.request_at_work() {
            talk.window.correct(&said, words);
        }
    }

    pub(in crate::ui) fn send(
        &self,
        shown: &str,
        message: &str,
        mentioned: Vec<Mentioned>,
        again: Vec<String>,
    ) {
        let said = new_request();
        self.0.talk.repeats.borrow_mut().ask_again(&said, again);
        self.0.talk.talk.borrow_mut().ask(Request {
            said,
            shown: shown.to_owned(),
            message: message.to_owned(),
            whereabouts: self.whereabouts(),
            topic: self.0.screen.with(topic_of),
            mentioned,
        });
        self.take_the_next_request();
    }

    pub(super) fn take_the_next_request(&self) {
        let talk = &self.0.talk;
        let started = talk.talk.borrow_mut().start_next().cloned();
        if let Some(Request { said, shown, .. }) = started {
            talk.window.begin(&said, &shown);
            talk.window.set_to_work(&said);
        }
        self.show_the_queue();
        if talk.talk.borrow().queue().at_work().is_none() {
            talk.tell_the_desk_what_is_wanted();
            self.enter(Phase::Resting);
        } else if talk.line.borrow().is_none() {
            self.start_session();
        } else if talk.is_ready.get() {
            self.send_what_is_at_work();
        } else if !talk.is_busy() {
            self.enter(Phase::Starting);
        }
        self.show_status();
    }

    pub(super) fn send_what_is_at_work(&self) {
        let talk = &self.0.talk;
        let said = {
            let talk = talk.talk.borrow();
            talk.queue().wanted().filter(|_| !talk.is_sent()).map(str::to_owned)
        };
        let Some(said) = said else { return };
        self.enter(Phase::Thinking);
        let now = self.0.app.now();
        let since = talk.waits_for_a_call_since.get().unwrap_or(now);
        let tell = self.teller();
        let may_begin =
            talk.line.borrow().as_ref().is_none_or(|line| {
                line.desk.begin_or_tell_once_quiet(&said, move || tell(Heard::NoCallIsOpen))
            });
        if !may_begin && now.duration_since(since) < LONGEST_WAIT_FOR_A_LATE_CALL {
            talk.waits_for_a_call_since.set(Some(since));
            return;
        }
        talk.waits_for_a_call_since.set(None);
        talk.last_heard.set(Some(now));
        talk.tell_the_desk_what_is_wanted();
        let with = talk.agent().hears_as(talk.models.borrow().as_ref());
        let prompt = talk.talk.borrow_mut().prompt(with.as_deref(), self.now().timestamp());
        let Some(prompt) = prompt else { return };
        let kept = talk.talk.borrow().keep_as_new(&said);
        self.complain_if_not_kept(kept);
        let is_sent = talk.line.borrow().as_ref().is_some_and(|line| line.session.prompt(&[prompt]));
        if !is_sent {
            self.hear_trouble(Trouble::Left(String::new()));
        }
    }

    pub(super) fn keep_the_talk(&self, said: &str) {
        let kept = self.0.talk.talk.borrow().keep(said);
        self.complain_if_not_kept(kept);
    }

    pub(super) fn complain_if_not_kept(&self, kept: life_core::Result<()>) {
        if let Err(error) = kept {
            self.complain(&format!("Could not keep this talk for later: {error}"));
        }
    }

    pub(super) fn finish_the_request(&self, is_answered: bool) -> Option<Request> {
        let talk = &self.0.talk;
        let finished = talk.talk.borrow_mut().finish(is_answered);
        talk.stopped_at.set(None);
        talk.waits_for_a_call_since.set(None);
        talk.tell_the_desk_what_is_wanted();
        if let Some(finished) = &finished {
            match is_answered {
                true => talk.repeats.borrow_mut().answered(&finished.said),
                false => talk.repeats.borrow_mut().break_off(&finished.said, &finished.shown),
            }
            let ended = if is_answered { Ended::Answered } else { Ended::Failed };
            talk.ended.set((!talk.is_open.get()).then_some(ended));
            talk.window.finish(&finished.said);
            self.keep_the_talk(&finished.said);
        }
        finished
    }

    pub(super) fn request_at_work(&self) -> Option<String> {
        self.0.talk.talk.borrow().queue().at_work().map(|request| request.said.clone())
    }

    pub(in crate::ui) fn show_the_queue(&self) {
        let talk = self.0.talk.talk.borrow();
        let waiting = talk.queue().waiting().map(|request| (request.said.clone(), request.shown.clone()));
        self.0.talk.window.show_waiting(&waiting.collect::<Vec<_>>());
    }

    pub(in crate::ui) fn take_from_the_queue(&self, said: Option<&str>) {
        let taken = {
            let mut talk = self.0.talk.talk.borrow_mut();
            let last = talk.queue().waiting().last().map(|request| request.said.clone());
            said.map(str::to_owned).or(last).and_then(|said| talk.take_from_the_queue(&said))
        };
        self.show_the_queue();
        self.give_back(taken.into_iter().collect());
        self.show_hints();
    }
}
