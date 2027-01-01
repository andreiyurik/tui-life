use super::super::Ui;
use super::line::SpokenLine;
use crate::ask::Press;
use crate::key_row::{BETWEEN, How, Piece, key, told};
use crate::voxtype::Phase;
use std::time::Duration;

const A_SECOND: Duration = Duration::from_secs(1);
const WRITING: &str = "Writing it down";
const SPEAKING_NEEDS: &str = "Speaking here needs voxtype";
const THROWING_AWAY: &str = "Throwing it away";

impl Ui {
    pub(super) fn show_the_voice(&self) {
        match self.line_for_words() {
            Some(SpokenLine::Window) if self.is_voice_arriving() => self.show_hints(),
            Some(SpokenLine::Window) => self.hear_the_line(),
            Some(SpokenLine::Add) => {
                let text = self.capture_text();
                self.show_preview(&text);
                self.suggest(&text);
            }
            None => {}
        }
    }

    pub(super) fn count_the_seconds(&self) {
        let (ui, turn) = (self.clone(), self.0.voice.turn.get());
        self.0.app.set_timeout(A_SECOND, move |_| {
            let voice = &ui.0.voice;
            let goes_on = voice.turn.get() == turn && !voice.is_given_up.get();
            if goes_on && voice.thrown_away.get().is_none() {
                ui.show_the_seconds();
                ui.count_the_seconds();
            }
        });
    }

    fn show_the_seconds(&self) {
        match self.line_for_words() {
            Some(SpokenLine::Window) => self.show_the_sign_of_the_voice(),
            Some(SpokenLine::Add) => self.show_preview(&self.capture_text()),
            None => {}
        }
    }

    fn seconds(&self) -> String {
        let began = self.0.voice.began.get();
        let passed = began.map_or(0, |began| self.0.app.now().duration_since(began).as_secs());
        format!("{}:{:02}", passed / 60, passed % 60)
    }

    fn is_held(&self) -> bool {
        self.0.voice.reports_release.get() && self.0.voice.key_down.get().is_some()
    }

    fn is_ours(&self) -> bool {
        self.0.voice.file.borrow().is_some()
    }

    pub(in crate::ui) fn told_by_the_voice(&self, text: &str) -> Option<String> {
        let voice = &self.0.voice;
        match voice.phase.get() {
            phase if phase.is_busy() && voice.is_given_up.get() => None,
            Phase::Listening => {
                let how = match () {
                    () if !self.is_ours() => "End it with your dictation key, or Esc throws it away",
                    () if self.is_held() => "Let go and the words come here, Esc throws them away",
                    () => "Space ends it and the words come here, Esc throws them away",
                };
                Some(format!("● Listening {}. {how}", self.seconds()))
            }
            Phase::Writing => Some(WRITING.to_owned()),
            _ if self.is_speaking_missed_in(text) => Some(SPEAKING_NEEDS.to_owned()),
            _ if text.trim().is_empty() => voice.outcome.get().map(str::to_owned),
            _ => None,
        }
    }

    pub(in crate::ui) fn what_space_does(&self) -> Option<&'static str> {
        let voice = &self.0.voice;
        let line = self.line_to_speak_into().filter(|_| !voice.is_given_up.get())?;
        match voice.phase.get() {
            Phase::Listening if self.is_ours() => Some("stop"),
            Phase::Silent if self.text_of(line).is_empty() && !self.is_voice_arriving() => {
                Some(if voice.reports_release.get() { "hold to speak" } else { "speak" })
            }
            _ => None,
        }
    }

    pub(in crate::ui) fn show_the_sign_of_the_voice(&self) {
        self.0.talk.window.show_voice(self.sign_in_the_window());
    }

    fn sign_in_the_window(&self) -> Vec<Piece<Press>> {
        let voice = &self.0.voice;
        match voice.phase.get() {
            phase if phase.is_busy() && voice.is_given_up.get() => self.outcome_beside_an_empty_line(),
            phase if phase.is_busy() && voice.thrown_away.get().is_some() => {
                vec![told(THROWING_AWAY, How::Quiet)]
            }
            Phase::Listening => {
                let mut pieces = vec![
                    told("● ", How::Alarm),
                    told("Listening", How::Bright),
                    told(format!("  {}   ", self.seconds()), How::Told),
                ];
                pieces.extend(self.level_in_bars());
                pieces
            }
            Phase::Writing => vec![told(WRITING, How::Bright)],
            _ if self.is_speaking_missed_in(&self.0.talk.window.input.text()) => {
                vec![told(SPEAKING_NEEDS, How::Quiet)]
            }
            _ if self.asked_text().trim().is_empty() => self.outcome_beside_an_empty_line(),
            _ => self.sign_of_a_correction().unwrap_or_default(),
        }
    }

    fn outcome_beside_an_empty_line(&self) -> Vec<Piece<Press>> {
        let outcome = self.0.voice.outcome.get().filter(|_| self.asked_text().trim().is_empty());
        outcome.map(|outcome| told(outcome, How::Warn)).into_iter().collect()
    }

    fn is_speaking_missed_in(&self, text: &str) -> bool {
        self.0.voice.is_speaking_missed.get() && text == " "
    }

    pub(in crate::ui) fn may_add_speech(&self) -> bool {
        let voice = &self.0.voice;
        let is_ready = voice.phase.get() == Phase::Silent && !self.is_voice_arriving();
        let line = self.line_to_speak_into().filter(|_| is_ready);
        line.is_some_and(|line| !self.text_of(line).is_empty())
    }

    pub(in crate::ui) fn hints_of_the_voice(&self) -> Option<Vec<Piece<Press>>> {
        let voice = &self.0.voice;
        if !self.is_voice_arriving() {
            return None;
        }
        let throw = key("Esc", "throw away", Press::ThrowAway);
        let is_coming = voice.phase.get().is_busy() && voice.thrown_away.get().is_none();
        let mut pieces = match voice.phase.get() {
            Phase::Listening if is_coming && !self.is_ours() => {
                vec![told("Your dictation key ends it", How::Quiet)]
            }
            Phase::Listening if is_coming && self.is_held() => key("let go", "done", Press::Speak).into(),
            Phase::Listening if is_coming => key("Space", "done", Press::Speak).into(),
            _ => vec![told(" Enter ", How::Dimmed), told(" when it is written", How::Quiet)],
        };
        if is_coming {
            pieces.push(told(BETWEEN, How::Quiet));
            pieces.extend(throw);
        }
        Some(pieces)
    }
}
