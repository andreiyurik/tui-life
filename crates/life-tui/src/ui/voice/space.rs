use super::super::Ui;
use super::{FASTER_THAN_A_HAND, LONGEST_START, NOT_STARTED, News, Wake};
use crate::keys::{Asking, key_of_the_window, on_us_layout};
use crate::voxtype::{Phase, take_words};
use opentui::input::KeyEventKind;
use opentui::prelude::*;
use std::time::Duration;

const LONGER_THAN_BETWEEN_REPEATS: Duration = Duration::from_millis(120);
const TOO_SHORT_TO_SPEAK: Duration = Duration::from_millis(400);

impl Ui {
    pub(super) fn type_the_space_before(&self) {
        if self.0.voice.has_a_space_before.take()
            && let Some(line) = self.line_to_speak_into()
        {
            self.insert_into(line, " ");
        }
    }

    pub(in crate::ui) fn speaks_with(&self, key: &KeyEvent) -> bool {
        let voice = &self.0.voice;
        let adds = key_of_the_window(key) == Some(Asking::Speak);
        let Some(line) = self.line_to_speak_into().filter(|_| adds || key.matches("space")) else {
            return false;
        };
        if voice.orders.is_none() || voice.phase.get() == Phase::Absent {
            self.miss_speaking(adds || !self.text_of(line).is_empty());
            return false;
        }
        if voice.is_given_up.get() {
            return false;
        }
        let is_ours = voice.file.borrow().is_some();
        let is_held = key.kind == KeyEventKind::Repeat;
        match voice.phase.get() {
            Phase::Listening | Phase::Silent if is_ours && !is_held => self.end_after_the_last_repeat(),
            Phase::Silent if adds && !is_ours && !self.is_voice_arriving() => {
                if !is_held {
                    voice.key_down.set(Some((on_us_layout(key).code, self.0.app.now())));
                    self.start_to_speak();
                }
            }
            Phase::Silent if !is_ours && !self.is_voice_arriving() && self.text_of(line).is_empty() => {
                if !is_held {
                    self.speak_unless_letters_follow(key.code);
                }
            }
            _ => return is_ours || adds,
        }
        true
    }

    fn miss_speaking(&self, is_about_something_else: bool) {
        let voice = &self.0.voice;
        if !is_about_something_else {
            voice.is_speaking_missed.set(!voice.is_told_what_speaking_needs.replace(true));
        }
    }

    fn speak_unless_letters_follow(&self, code: KeyCode) {
        let voice = &self.0.voice;
        voice.has_a_space_before.set(true);
        voice.key_down.set(Some((code, self.0.app.now())));
        let ui = self.clone();
        self.0.app.set_timeout(FASTER_THAN_A_HAND, move |_| {
            let voice = &ui.0.voice;
            if voice.has_a_space_before.take() && voice.key_down.get().is_some() {
                ui.start_to_speak();
            }
        });
    }

    fn end_after_the_last_repeat(&self) {
        let asked = self.0.voice.end_asked.get() + 1;
        self.0.voice.end_asked.set(asked);
        let ui = self.clone();
        self.0.app.set_timeout(LONGER_THAN_BETWEEN_REPEATS, move |_| {
            if ui.0.voice.end_asked.get() == asked {
                ui.end_the_speaking();
            }
        });
    }

    fn end_the_speaking(&self) {
        let voice = &self.0.voice;
        voice.key_down.set(None);
        if voice.file.borrow().is_none() {
            return;
        }
        match (voice.phase.get(), &voice.orders) {
            (Phase::Listening, Some(orders)) => orders.stop(),
            (Phase::Silent, _) => voice.is_let_go.set(true),
            _ => {}
        }
    }

    pub(super) fn end_what_was_let_go_already(&self) {
        if self.0.voice.is_let_go.take() {
            self.end_the_speaking();
        }
    }

    pub(in crate::ui) fn hear_a_key_let_go(&self, key: &KeyEvent) {
        let voice = &self.0.voice;
        voice.reports_release.set(true);
        let Some((_, pressed)) = voice.key_down.get().filter(|(code, _)| *code == on_us_layout(key).code)
        else {
            return;
        };
        let is_short = self.0.app.now().duration_since(pressed) < TOO_SHORT_TO_SPEAK;
        voice.was_too_short.set(is_short);
        voice.key_down.set(None);
        self.end_the_speaking();
    }

    pub(in crate::ui) fn stop_when_the_key_is_out_of_sight(&self) {
        let voice = &self.0.voice;
        if voice.reports_release.get() && voice.key_down.take().is_some() {
            self.end_the_speaking();
        }
    }

    pub(in crate::ui) fn speak_or_stop(&self) {
        let voice = &self.0.voice;
        self.look_before_a_key_acts();
        match (voice.phase.get(), &voice.orders) {
            _ if voice.is_given_up.get() => {}
            (Phase::Listening, Some(orders)) => orders.stop(),
            (Phase::Silent, _) => self.start_to_speak(),
            _ => {}
        }
    }

    fn start_to_speak(&self) {
        let voice = &self.0.voice;
        let (Some(voxtype), Some(orders)) = (&voice.voxtype, &voice.orders) else { return };
        if self.is_voice_arriving() {
            return;
        }
        voice.is_let_go.set(false);
        voice.was_too_short.set(false);
        let file = voxtype.file_for_words();
        let _ = take_words(&file);
        let (proxy, tell) = (self.0.app.proxy(), voice.tell.clone());
        orders.start_into(&file, move || {
            let _ = tell.send(News::NotStarted);
            let _ = proxy.send(Wake);
        });
        voice.file.replace(Some(file));
        let (ui, turn) = (self.clone(), voice.turn.get());
        self.0.app.set_timeout(LONGEST_START, move |_| {
            if ui.0.voice.turn.get() == turn && ui.0.voice.file.take().is_some() {
                ui.end_the_voice(NOT_STARTED);
            }
        });
    }
}
