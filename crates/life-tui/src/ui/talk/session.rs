use super::{Heard, Line, Phase, Wake};
use crate::ask::Tone;
use crate::ui::Ui;
use life_agent::agent::{Agent, ToolServer};
use life_agent::desk::{Desk, Note, Reply};
use life_agent::on_this_computer::{CAUTION_VARIABLE, DESK_VARIABLE};
use life_agent::preferences::Preferences;
use life_agent::session::{Report, Session};
use life_agent::talk::queue::Request;
use std::time::Duration;

const BACK_IN_THE_LINE: &str = "What was not sent is in the line again";
const TOOLS_ARGUMENT: &str = "tools";
const LEAST_BETWEEN_TWO_STOPS: Duration = Duration::from_secs(1);

impl Ui {
    pub(in crate::ui) fn preferences(&self) -> Preferences {
        self.0.talk.preferences.borrow().clone()
    }

    pub(in crate::ui) fn keep_preferences(&self, preferences: &Preferences) {
        if *self.0.talk.preferences.borrow() != *preferences {
            self.0.talk.preferences.replace(preferences.clone());
            self.remember_choice();
            self.show_hints();
        }
    }

    pub(in crate::ui) fn remember_choice(&self) {
        let saved = self.0.talk.preferences.borrow().save(&self.0.options.assistant.folder);
        if let Err(error) = saved {
            self.complain(&format!("Could not remember the choice: {error}"));
        }
    }

    pub(in crate::ui) fn choose_model(&self, wanted: &str) {
        let talk = &self.0.talk;
        let setting = talk.models.borrow().as_ref().and_then(|models| {
            let known = models.choices.iter().any(|model| model.id == wanted);
            known.then(|| models.setting.clone())
        });
        let Some(setting) = setting else {
            talk.window
                .tell(&format!("There is no model {wanted}. Type /model to choose one"), Tone::Problem);
            return;
        };
        if let Some(line) = &*talk.line.borrow() {
            line.session.choose_model(&setting, wanted);
            talk.choices_without_an_answer.update(|open| open + 1);
            talk.is_ready.set(false);
        }
        let agent = talk.agent();
        talk.preferences.borrow_mut().prefer_model(agent, wanted);
        self.remember_choice();
    }

    pub(in crate::ui) fn start_again(&self) {
        let never_sent = self.end_session();
        self.0.talk.window.clear();
        self.0.talk.undoing.borrow_mut().forget();
        self.0.talk.models.take();
        self.0.talk.is_the_note_sent.set(false);
        if self.give_back(never_sent) {
            self.0.talk.window.tell(BACK_IN_THE_LINE, Tone::Quiet);
        }
        self.show_hints();
    }

    pub(super) fn end_session(&self) -> Vec<Request> {
        let talk = &self.0.talk;
        talk.conversation.set(talk.conversation.get() + 1);
        talk.line.take();
        talk.is_ready.set(false);
        talk.choices_without_an_answer.set(0);
        talk.stopped_at.set(None);
        talk.waits_for_a_call_since.set(None);
        let at_work = talk.talk.borrow().queue().at_work().cloned();
        let never_sent = talk.talk.borrow_mut().leave_the_session();
        if let Some(Request { said, .. }) = at_work {
            talk.window.finish(&said);
            self.keep_the_talk(&said);
        }
        self.show_the_queue();
        self.drop_proposals();
        self.enter(Phase::Resting);
        never_sent
    }

    pub(super) fn end_session_after(&self, problem: &str, failed: Option<Request>) {
        let window = &self.0.talk.window;
        let of_the_failed = failed.as_ref().map(|failed| (failed.said.clone(), failed.all_saids()));
        let given_back = failed.into_iter().chain(self.end_session()).collect();
        let is_back = self.give_back(given_back);
        self.0.talk.offers_a_task.set(is_back);
        self.show_hints();
        match of_the_failed {
            Some((said, saids)) => {
                window.tell_of(&said, problem, Tone::Problem);
                window.came_back(&said, saids);
                self.tell_what_is_saved_now();
            }
            None if is_back => window.tell(&format!("{problem}\n{BACK_IN_THE_LINE}"), Tone::Problem),
            None => window.tell(problem, Tone::Problem),
        }
    }

    pub(in crate::ui) fn start_session(&self) {
        let talk = &self.0.talk;
        if talk.is_busy() || self.must_choose_who_answers() {
            return;
        }
        self.enter(Phase::Starting);
        match self.connect() {
            Ok(line) => {
                talk.line.replace(Some(line));
            }
            Err(problem) => self.end_session_after(&problem, None),
        }
    }

    pub(super) fn teller(&self) -> impl Fn(Heard) + Send + Clone + 'static {
        let talk = &self.0.talk;
        let (conversation, proxy, tell) = (talk.conversation.get(), self.0.app.proxy(), talk.tell.clone());
        move |heard| {
            let _ = tell.send((conversation, heard));
            let _ = proxy.send(Wake);
        }
    }

    pub(super) fn connect(&self) -> Result<Line, String> {
        let talk = &self.0.talk;
        let (report, note) = (self.teller(), self.teller());
        self.open_line(
            talk.agent(),
            move |heard| report(Heard::Report(heard)),
            move |heard, reply| note(Heard::Note(heard, reply)),
        )
    }

    pub(in crate::ui) fn open_line(
        &self,
        agent: Agent,
        report: impl Fn(Report) + Send + 'static,
        note: impl Fn(Note, Reply) + Send + Clone + 'static,
    ) -> Result<Line, String> {
        let talk = &self.0.talk;
        let desk = Desk::open(note).map_err(|error| format!("Life could not open its desk: {error}"))?;
        let mut environment = {
            let store = self.0.store.borrow();
            let root = std::path::absolute(store.root()).map_err(|error| error.to_string())?;
            vec![
                ("LIFE_DIR".to_owned(), root.display().to_string()),
                ("LIFE_DEVICE".to_owned(), store.device().to_owned()),
            ]
        };
        environment.push((DESK_VARIABLE.to_owned(), desk.socket().display().to_string()));
        if talk.preferences.borrow().asks_always {
            environment.push((CAUTION_VARIABLE.to_owned(), "1".to_owned()));
        }
        let tools = ToolServer {
            program: self.0.options.assistant.program.clone(),
            arguments: vec![TOOLS_ARGUMENT.to_owned()],
            environment,
        };
        let (link, opening) = (self.0.options.assistant.connect)(agent, &tools)?;
        Ok(Line { session: Session::open(link, opening, report), desk })
    }

    pub(super) fn be_ready(&self) {
        if !self.0.talk.is_ready.replace(true) {
            self.take_the_next_request();
        }
    }

    pub(super) fn prefer(&self, model: &str) -> bool {
        let talk = &self.0.talk;
        let (models, line) = (talk.models.borrow(), talk.line.borrow());
        let (Some(models), Some(line)) = (&*models, &*line) else { return false };
        let is_known = models.choices.iter().any(|known| known.id == model);
        if is_known {
            line.session.choose_model(&models.setting, model);
            talk.choices_without_an_answer.update(|open| open + 1);
        }
        is_known
    }

    pub(in crate::ui) fn stop_the_assistant(&self) {
        let talk = &self.0.talk;
        let now = self.0.app.now();
        match talk.stopped_at.get() {
            Some(stopped) if now.duration_since(stopped) >= LEAST_BETWEEN_TWO_STOPS => {
                self.close_an_agent_that_does_not_stop();
                return;
            }
            Some(_) => return,
            None => {}
        }
        if talk.is_asking() {
            self.forget_an_answer_without_its_card();
        }
        let at_work = self.request_at_work();
        let waiting = talk.talk.borrow_mut().stop();
        self.show_the_queue();
        let is_back = self.give_back(waiting);
        if is_back {
            talk.window.tell(BACK_IN_THE_LINE, Tone::Quiet);
        }
        if talk.phase.get() == Phase::Starting {
            self.end_session();
            talk.window.tell_it_stopped(at_work.as_deref());
            return;
        }
        talk.tell_the_desk_what_is_wanted();
        if !talk.talk.borrow().is_sent() {
            self.finish_the_request(false);
            self.enter(Phase::Resting);
            talk.window.tell_it_stopped(at_work.as_deref());
            return;
        }
        if let Some(line) = &*talk.line.borrow() {
            line.session.stop();
        }
        talk.stopped_at.set(Some(now));
        self.drop_proposals();
    }

    pub(super) fn close_an_agent_that_does_not_stop(&self) {
        let name = self.0.talk.agent().name();
        self.end_session_after(
            &format!("{name} did not stop, so Life closed it. Your next message starts it again"),
            None,
        );
    }
}
