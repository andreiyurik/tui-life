use super::{Typing, Ui};
use crate::voxtype::{Orders, Phase, Voxtype, Watch, take_words};
use opentui::input::KeyEventKind;
use opentui::prelude::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const UNTIL_THE_LAST_LETTER: Duration = Duration::from_millis(400);
const FASTER_THAN_A_HAND: Duration = Duration::from_millis(40);
const LONGEST_START: Duration = Duration::from_secs(5);
const LISTENING: &str = "● Listening. The words come here when you stop, Esc throws them away";
const WRITING: &str = "Writing it down";
const NOTHING_CAME: &str = "Nothing was heard. Say it once more or type it";
const VOXTYPE_IS_GONE: &str = "voxtype has stopped, so nothing was written. Type it here";
const NOT_STARTED: &str = "voxtype did not start to listen. Type it here";
const KEYS_WAIT: &str = "Keys wait until voxtype has finished";
const KEPT: &str = "What you said is kept. Press a, then Up";

struct Wake;

enum News {
    Phase(Phase),
    NotStarted,
}

pub(super) struct Voice {
    voxtype: Option<Voxtype>,
    orders: Option<Orders>,
    watch: OnceCell<Arc<Watch>>,
    heard: Receiver<News>,
    tell: Sender<News>,
    phase: Cell<Phase>,
    last_sign: Cell<Option<Instant>>,
    last_key: Cell<Option<Instant>>,
    is_thrown_away: Cell<bool>,
    without_a_place: RefCell<String>,
    file: RefCell<Option<PathBuf>>,
    outcome: Cell<Option<&'static str>>,
    turn: Cell<u64>,
}

impl Voice {
    pub(super) fn new(voxtype: Option<Voxtype>) -> Self {
        let (tell, heard) = channel();
        Self {
            orders: voxtype.clone().map(Orders::to),
            voxtype,
            watch: OnceCell::new(),
            heard,
            tell,
            phase: Cell::default(),
            last_sign: Cell::new(None),
            last_key: Cell::new(None),
            is_thrown_away: Cell::new(false),
            without_a_place: RefCell::default(),
            file: RefCell::default(),
            outcome: Cell::new(None),
            turn: Cell::new(0),
        }
    }
}

impl Ui {
    pub(super) fn listen_to_the_voice(&self) {
        let Some(voxtype) = self.0.voice.voxtype.clone() else { return };
        let ui = self.clone();
        self.0.app.on_message(move |_, _: &Wake| ui.hear_the_voice());
        let (proxy, tell) = (self.0.app.proxy(), self.0.voice.tell.clone());
        let watch = Watch::over(voxtype, move |phase| {
            tell.send(News::Phase(phase)).is_ok() && proxy.send(Wake).is_ok()
        });
        let _ = self.0.voice.watch.set(watch);
    }

    pub(super) fn is_voice_arriving(&self) -> bool {
        let voice = &self.0.voice;
        let is_fresh = |sign: Instant| self.0.app.now().duration_since(sign) < UNTIL_THE_LAST_LETTER;
        let is_called = voice.phase.get().is_busy() || voice.file.borrow().is_some();
        is_called || voice.last_sign.get().is_some_and(is_fresh)
    }

    fn hear_the_voice(&self) {
        while let Ok(news) = self.0.voice.heard.try_recv() {
            match news {
                News::Phase(phase) => self.follow_the_voice(phase),
                News::NotStarted => {
                    self.0.voice.file.take();
                    self.end_the_voice(NOT_STARTED);
                }
            }
        }
    }

    fn follow_the_voice(&self, phase: Phase) {
        let voice = &self.0.voice;
        let before = voice.phase.replace(phase);
        if phase.is_busy() {
            if !before.is_busy() {
                voice.is_thrown_away.set(false);
                voice.turn.set(voice.turn.get() + 1);
            }
            self.make_room_for_the_voice();
            self.show_the_voice();
        } else if before.is_busy() {
            voice.last_sign.set(Some(self.0.app.now()));
            self.write_from_the_file();
            self.end_the_voice(if phase == Phase::Absent { VOXTYPE_IS_GONE } else { NOTHING_CAME });
        }
    }

    pub(super) fn make_room_for_the_voice(&self) {
        let voice = &self.0.voice;
        let is_ours = voice.phase.get().is_busy() && !self.0.is_away.get() && !voice.is_thrown_away.get();
        if is_ours && !self.is_typing() {
            self.end_the_walk();
            self.end_victory();
            self.open_capture(Typing::New, "");
        }
    }

    pub(super) fn is_taken_by_the_voice(&self, key: &KeyEvent) -> bool {
        self.look_before_a_key_acts();
        self.feel_the_burst();
        if key.kind == KeyEventKind::Release || !self.is_voice_arriving() {
            return false;
        }
        if key.matches("escape") || key.matches("ctrl+c") {
            return self.throw_the_voice_away();
        }
        let typed = match key.code {
            _ if key.modifiers.contains(Modifiers::CTRL) => return false,
            KeyCode::Char(letter) => letter,
            KeyCode::Enter | KeyCode::LineFeed | KeyCode::Tab => ' ',
            _ => return self.0.app.focused().is_none(),
        };
        if self.0.app.focused().is_none() {
            self.keep_without_a_place(typed);
            return true;
        }
        let is_plain = key.code == KeyCode::Char(typed) && !key.modifiers.contains(Modifiers::ALT);
        if !is_plain {
            self.0.app.defer(move |cx| cx.app().dispatch(Event::Key(KeyCode::Char(typed).into())));
        }
        !is_plain
    }

    fn look_before_a_key_acts(&self) {
        let voice = &self.0.voice;
        if let Some(watch) = voice.watch.get() {
            watch.look();
        }
        self.hear_the_voice();
    }

    fn feel_the_burst(&self) {
        let (voice, now) = (&self.0.voice, self.0.app.now());
        let before = voice.last_key.replace(Some(now));
        let is_a_burst = before.is_some_and(|before| now.duration_since(before) < FASTER_THAN_A_HAND);
        if is_a_burst && self.is_voice_arriving() {
            voice.last_sign.set(Some(now));
        }
    }

    fn keep_without_a_place(&self, typed: char) {
        if self.0.voice.is_thrown_away.get() {
            self.say(KEYS_WAIT);
        } else {
            self.0.voice.without_a_place.borrow_mut().push(typed);
        }
    }

    fn throw_the_voice_away(&self) -> bool {
        let voice = &self.0.voice;
        voice.without_a_place.take();
        voice.is_thrown_away.set(true);
        let is_called = voice.file.take().is_some() || voice.phase.get().is_busy();
        if let Some(orders) = voice.orders.as_ref().filter(|_| is_called) {
            orders.cancel();
        }
        self.0.app.focused().is_none()
    }

    fn end_the_voice(&self, reason: &'static str) {
        let voice = &self.0.voice;
        if self.is_voice_arriving() {
            let (ui, turn) = (self.clone(), voice.turn.get());
            self.0.app.set_timeout(UNTIL_THE_LAST_LETTER, move |_| {
                if ui.0.voice.turn.get() == turn {
                    ui.end_the_voice(reason);
                }
            });
            return;
        }
        voice.is_thrown_away.set(false);
        voice.outcome.set(Some(reason));
        self.show_the_voice();
        voice.outcome.set(None);
        let words = voice.without_a_place.take();
        if words.trim().is_empty() {
            return;
        }
        if self.is_typing() {
            *self.0.left_line.borrow_mut() = words;
            self.0.is_left_line_told.set(false);
            self.say(KEPT);
        } else {
            self.open_capture(Typing::New, &words);
        }
    }

    fn show_the_voice(&self) {
        if self.0.typing.borrow().is_a_line() {
            let text = self.capture_text();
            self.show_preview(&text);
            self.suggest(&text);
        }
    }

    pub(super) fn told_by_the_voice(&self, text: &str) -> Option<&'static str> {
        let voice = &self.0.voice;
        match voice.phase.get() {
            Phase::Listening => Some(LISTENING),
            Phase::Writing => Some(WRITING),
            _ if text.trim().is_empty() => voice.outcome.get(),
            _ => None,
        }
    }

    pub(super) fn speaks_with(&self, key: &KeyEvent) -> bool {
        let voice = &self.0.voice;
        let is_new = *self.0.typing.borrow() == Typing::New;
        let Some(orders) = voice.orders.as_ref().filter(|_| is_new && key.matches("space")) else {
            return false;
        };
        let is_ours = voice.file.borrow().is_some();
        match voice.phase.get() {
            Phase::Listening if is_ours => orders.stop(),
            Phase::Silent if !self.is_voice_arriving() && self.capture_text().is_empty() => {
                let (ui, pressed) = (self.clone(), voice.last_key.get());
                self.0.app.set_timeout(FASTER_THAN_A_HAND, move |_| {
                    if ui.0.voice.last_key.get() == pressed {
                        ui.start_to_speak();
                    }
                });
            }
            _ => return is_ours,
        }
        true
    }

    fn start_to_speak(&self) {
        let voice = &self.0.voice;
        let (Some(voxtype), Some(orders)) = (&voice.voxtype, &voice.orders) else { return };
        if self.is_voice_arriving() {
            return;
        }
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

    fn write_from_the_file(&self) {
        let voice = &self.0.voice;
        let Some(file) = voice.file.take() else { return };
        let words = take_words(&file).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() || voice.is_thrown_away.get() {
            return;
        }
        if self.0.typing.borrow().is_a_line() {
            self.0.capture.input.insert(words);
        } else {
            voice.without_a_place.borrow_mut().push_str(&words);
        }
    }
}
