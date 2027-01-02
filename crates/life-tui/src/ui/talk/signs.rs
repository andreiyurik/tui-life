use super::{Ended, LONGEST_WAIT_FOR_A_LATE_CALL, Phase};
use crate::ask::Tone;
use crate::key_row::How;
use crate::screen::Sign;
use crate::ui::Ui;
use life_agent::destination::Destination;
use std::time::{Duration, Instant};

const BETWEEN_PROVIDER_AND_MODEL: &str = " / ";
const NOBODY_YET: &str = "nobody answers yet";
const PULSE: Duration = Duration::from_millis(120);
const LONGEST_WAIT_FOR_A_STOP: Duration = Duration::from_secs(5);
const LONG_SILENCE: Duration = Duration::from_secs(60);
const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

impl Ui {
    pub(super) fn watch_the_waits(&self) {
        let talk = &self.0.talk;
        let now = self.0.app.now();
        let has_lasted = |since: Option<Instant>, most: Duration| {
            since.is_some_and(|since| now.duration_since(since) >= most)
        };
        if has_lasted(talk.stopped_at.get(), LONGEST_WAIT_FOR_A_STOP) {
            self.close_an_agent_that_does_not_stop();
        } else if has_lasted(talk.waits_for_a_call_since.get(), LONGEST_WAIT_FOR_A_LATE_CALL) {
            self.send_what_is_at_work();
        } else if !talk.proposals.borrow().is_empty() {
            talk.last_heard.set(Some(now));
        } else if has_lasted(talk.last_heard.get(), LONG_SILENCE) {
            talk.last_heard.set(None);
            let name = talk.agent().name();
            let text = format!("{name} has said nothing for a minute. Wait, or press Ctrl+C and ask again");
            talk.window.tell(&text, Tone::Quiet);
        }
    }

    pub(super) fn enter_if_busy(&self, phase: Phase) {
        if self.0.talk.is_busy() {
            self.enter(phase);
        }
    }

    pub(super) fn enter(&self, phase: Phase) {
        let talk = &self.0.talk;
        let was = talk.phase.replace(phase);
        if was != phase {
            self.show_hints();
        }
        if phase != Phase::Resting && was == Phase::Resting {
            talk.last_heard.set(Some(self.0.app.now()));
        }
        if phase != Phase::Resting {
            self.begin_to_pulse();
        }
    }

    pub(super) fn begin_to_pulse(&self) {
        if !self.0.talk.is_pulsing.replace(true) {
            self.pulse();
        }
    }

    pub(super) fn pulse(&self) {
        let talk = &self.0.talk;
        self.show_the_sign();
        if !talk.is_busy() && !talk.phone.is_at_work() {
            talk.is_pulsing.set(false);
            return;
        }
        talk.frame.set((talk.frame.get() + 1) % FRAMES.len());
        if talk.is_busy() {
            self.watch_the_waits();
            self.show_status();
        }
        let ui = self.clone();
        self.0.app.set_timeout(PULSE, move |_| ui.pulse());
    }

    pub(in crate::ui) fn show_the_sign(&self) {
        let talk = &self.0.talk;
        let for_the_phone = talk.phone.is_at_work().then(|| {
            let text = format!("{} for your phone", FRAMES[talk.frame.get()]);
            Sign { text, how: How::Told }
        });
        let sign = match talk.ended.get() {
            _ if talk.is_open.get() => for_the_phone,
            _ if talk.is_asking() => Some(Sign { text: "● waits for your yes".to_owned(), how: How::Warn }),
            _ if talk.is_busy() => {
                Some(Sign { text: format!("{} working", FRAMES[talk.frame.get()]), how: How::Told })
            }
            _ if talk.phone.is_at_work() => for_the_phone,
            Some(Ended::Answered) => Some(Sign { text: "✓ answered".to_owned(), how: How::Good }),
            Some(Ended::Failed) => Some(Sign { text: "● did not finish".to_owned(), how: How::Warn }),
            None => None,
        };
        if self.0.screen.with(|screen| screen.sign != sign) {
            self.0.screen.update(|screen| screen.sign = sign);
        }
    }

    pub(super) fn show_status(&self) {
        let talk = &self.0.talk;
        let at_work = talk.talk.borrow().queue().at_work().map(|request| request.said.clone());
        let does = match talk.phase.get() {
            _ if talk.stopped_at.get().is_some() => "stopping",
            Phase::Resting => return,
            Phase::Starting => "starting",
            Phase::Thinking | Phase::Writing => "working",
        };
        if let Some(said) = at_work {
            talk.window.show_work(&said, FRAMES[talk.frame.get()], does);
        }
    }

    pub(in crate::ui) fn where_words_go(&self) -> Destination {
        let talk = &self.0.talk;
        Destination::of(talk.agent(), talk.models.borrow().as_ref(), &talk.preferences.borrow())
    }

    pub(in crate::ui) fn show_who_answers(&self) {
        let talk = &self.0.talk;
        let (agent, models) = (talk.agent(), talk.models.borrow());
        let preferences = talk.preferences.borrow();
        if !preferences.is_chosen() {
            talk.window.show_who_answers(NOBODY_YET.to_owned());
            return;
        }
        let chosen = preferences.model(agent).map(|chosen| {
            let known = models.as_ref().map(|models| models.current_name().to_owned());
            let name = known.unwrap_or_else(|| chosen.to_owned());
            let short = name.rsplit(BETWEEN_PROVIDER_AND_MODEL).next().unwrap_or(&name);
            format!(", {short}")
        });
        let goes = self.where_words_go();
        talk.window.show_who_answers(format!("{}{}, {goes}", agent.name(), chosen.unwrap_or_default()));
    }

    pub fn is_assistant_busy(&self) -> bool {
        self.0.talk.is_busy()
    }
}
