mod cursor;

use super::{Typing, Ui};
use crate::voxtype::{Orders, Phase, Voxtype, Watch, take_words};
use cursor::{LastMove, moves_the_cursor};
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
const LONGEST_FAREWELL: Duration = Duration::from_secs(2);
const LONGEST_LISTENING: Duration = Duration::from_secs(600);
const LONGEST_WRITING: Duration = Duration::from_secs(120);
const LISTENING: &str = "● Listening. End it with your dictation key, or Esc throws it away";
const LISTENING_AFTER_SPACE: &str =
    "● Listening. Space ends it and the words come here, Esc throws them away";
const WRITING: &str = "Writing it down";
const NOTHING_CAME: &str = "Nothing was heard. Say it once more or type it";
const VOXTYPE_IS_GONE: &str = "voxtype has stopped, so nothing was written. Type it here";
const NOT_STARTED: &str = "voxtype did not start to listen. Type it here";
const THROWN_AWAY: &str = "Thrown away. Keys act again when voxtype has ended, after 2 seconds at most";
const NO_ANSWER: &str = "voxtype does not answer, so the keys act again";
const KEPT: &str = "What you said is kept. Close any open window. Press a, then Up";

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
    last_move: Cell<Option<LastMove>>,
    thrown_away: Cell<Option<Instant>>,
    is_given_up: Cell<bool>,
    held: Cell<Option<KeyEvent>>,
    is_let_through: Cell<bool>,
    has_a_space_before: Cell<bool>,
    unwanted: RefCell<Option<(Instant, PathBuf)>>,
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
            last_move: Cell::new(None),
            thrown_away: Cell::new(None),
            is_given_up: Cell::new(false),
            held: Cell::new(None),
            is_let_through: Cell::new(false),
            has_a_space_before: Cell::new(false),
            unwanted: RefCell::default(),
            without_a_place: RefCell::default(),
            file: RefCell::default(),
            outcome: Cell::new(None),
            turn: Cell::new(0),
        }
    }
}

fn letter_of(key: &KeyEvent) -> Option<char> {
    match key.code {
        _ if key.modifiers.contains(Modifiers::CTRL) => None,
        KeyCode::Char(letter) => Some(letter),
        KeyCode::Enter | KeyCode::LineFeed | KeyCode::Tab => Some(' '),
        _ => None,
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
        (is_called && !voice.is_given_up.get()) || voice.last_sign.get().is_some_and(is_fresh)
    }

    fn hear_the_voice(&self) {
        while let Ok(news) = self.0.voice.heard.try_recv() {
            match news {
                News::Phase(phase) => self.follow_the_voice(phase),
                News::NotStarted => {
                    self.0.voice.unwanted.take();
                    if self.0.voice.file.take().is_some() {
                        self.end_the_voice(NOT_STARTED);
                    }
                }
            }
        }
    }

    fn follow_the_voice(&self, phase: Phase) {
        let voice = &self.0.voice;
        let before = voice.phase.replace(phase);
        let is_there = phase != Phase::Absent;
        if is_there != self.0.screen.with(|screen| screen.hears_voxtype) {
            self.0.screen.update(|screen| screen.hears_voxtype = is_there);
        }
        if phase.is_busy() || before.is_busy() {
            voice.turn.set(voice.turn.get() + 1);
        }
        if phase.is_busy() {
            if !before.is_busy() {
                self.begin_the_voice();
            }
            if voice.thrown_away.get().is_none() {
                voice.is_given_up.set(false);
                self.wait_no_longer_than(if phase == Phase::Listening {
                    LONGEST_LISTENING
                } else {
                    LONGEST_WRITING
                });
            }
            self.make_room_for_the_voice();
            self.show_the_voice();
        } else if before.is_busy() {
            voice.is_given_up.set(false);
            voice.last_sign.set(Some(self.0.app.now()));
            self.write_from_the_file();
            self.end_the_voice(if phase == Phase::Absent { VOXTYPE_IS_GONE } else { NOTHING_CAME });
        }
    }

    fn begin_the_voice(&self) {
        let voice = &self.0.voice;
        voice.thrown_away.set(None);
        voice.is_given_up.set(false);
        self.put_the_cursor_back();
        let unwanted = voice.unwanted.take().filter(|(until, _)| self.0.app.now() < *until);
        if let Some((_, file)) = unwanted {
            voice.file.replace(Some(file));
            self.refuse_the_voice();
        }
    }

    fn wait_no_longer_than(&self, longest: Duration) {
        let (ui, turn) = (self.clone(), self.0.voice.turn.get());
        self.0.app.set_timeout(longest, move |_| {
            let voice = &ui.0.voice;
            if voice.turn.get() == turn && voice.thrown_away.get().is_none() {
                ui.give_up_the_voice();
                ui.say(NO_ANSWER);
            }
        });
    }

    fn refuse_the_voice(&self) {
        let voice = &self.0.voice;
        let now = self.0.app.now();
        voice.thrown_away.set(Some(now));
        if let Some(orders) = &voice.orders {
            orders.cancel();
        }
        let ui = self.clone();
        self.0.app.set_timeout(LONGEST_FAREWELL, move |_| {
            let voice = &ui.0.voice;
            if voice.thrown_away.get() == Some(now) && voice.phase.get().is_busy() {
                if let Some(file) = voice.file.take() {
                    let _ = take_words(&file);
                }
                ui.give_up_the_voice();
            }
        });
    }

    fn give_up_the_voice(&self) {
        self.0.voice.is_given_up.set(true);
        self.show_the_voice();
        self.place_the_kept_words();
    }

    pub(super) fn make_room_for_the_voice(&self) {
        let voice = &self.0.voice;
        let is_ours = voice.phase.get().is_busy()
            && !self.0.is_away.get()
            && !voice.is_given_up.get()
            && voice.thrown_away.get().is_none();
        if is_ours && !self.is_typing() {
            self.end_the_walk();
            self.end_victory();
            self.open_capture(Typing::New, "");
        }
    }

    pub(super) fn is_taken_by_the_voice(&self, key: &KeyEvent) -> bool {
        if key.kind == KeyEventKind::Release || self.0.voice.is_let_through.take() {
            return false;
        }
        if self.0.voice.has_a_space_before.take() {
            self.0.capture.input.insert(" ");
        }
        self.look_before_a_key_acts();
        let is_in_a_burst = self.feel_the_burst();
        if self.0.voice.phase.get().is_busy() && self.0.voice.is_given_up.get() {
            if key.kind == KeyEventKind::Repeat {
                return false;
            }
            return self.is_a_stray(key, is_in_a_burst);
        }
        if !self.is_voice_arriving() {
            self.note_the_cursor_before(key);
            return false;
        }
        let quits = key.matches("ctrl+c");
        if quits || key.matches("escape") {
            return self.throw_the_voice_away() && !quits;
        }
        let Some(typed) = letter_of(key) else {
            return self.0.app.focused().is_none() || moves_the_cursor(key);
        };
        if self.0.app.focused().is_none() {
            self.keep_without_a_place(typed);
            return true;
        }
        let is_plain = key.code == KeyCode::Char(typed) && !key.modifiers.contains(Modifiers::ALT);
        if !is_plain {
            self.type_soon(typed);
        }
        !is_plain
    }

    pub(super) fn is_kept_for_later(&self, pasted: &str) -> bool {
        self.look_before_a_key_acts();
        let is_ours = self.is_voice_arriving() && self.0.app.focused().is_none();
        if is_ours {
            self.0.voice.last_sign.set(Some(self.0.app.now()));
            for typed in pasted.chars().map(|typed| if typed.is_control() { ' ' } else { typed }) {
                self.keep_without_a_place(typed);
            }
        }
        is_ours
    }

    fn look_before_a_key_acts(&self) {
        let voice = &self.0.voice;
        if let Some(watch) = voice.watch.get() {
            watch.look();
        }
        self.hear_the_voice();
    }

    fn feel_the_burst(&self) -> bool {
        let (voice, now) = (&self.0.voice, self.0.app.now());
        let before = voice.last_key.replace(Some(now));
        let is_a_burst = before.is_some_and(|before| now.duration_since(before) < FASTER_THAN_A_HAND);
        if is_a_burst && self.is_voice_arriving() {
            voice.last_sign.set(Some(now));
        }
        is_a_burst
    }

    fn is_a_stray(&self, key: &KeyEvent, is_in_a_burst: bool) -> bool {
        let voice = &self.0.voice;
        let Some(typed) = letter_of(key) else { return false };
        if self.0.app.focused().is_some() {
            let is_kept = is_in_a_burst && key.code != KeyCode::Char(typed);
            if is_kept {
                self.type_soon(typed);
            }
            return is_kept;
        }
        let held = voice.held.take();
        if is_in_a_burst {
            for typed in held.as_ref().and_then(letter_of).into_iter().chain([typed]) {
                self.keep_without_a_place(typed);
            }
            return true;
        }
        voice.held.set(Some(*key));
        let ui = self.clone();
        self.0.app.set_timeout(FASTER_THAN_A_HAND, move |cx| {
            if let Some(key) = ui.0.voice.held.take() {
                ui.0.voice.is_let_through.set(true);
                cx.app().dispatch(Event::Key(key));
            }
        });
        true
    }

    fn type_soon(&self, typed: char) {
        self.0.app.defer(move |cx| cx.app().dispatch(Event::Key(KeyCode::Char(typed).into())));
    }

    fn keep_without_a_place(&self, typed: char) {
        if self.0.voice.thrown_away.get().is_some() {
            self.say(THROWN_AWAY);
        } else {
            self.0.voice.without_a_place.borrow_mut().push(typed);
        }
    }

    fn throw_the_voice_away(&self) -> bool {
        let voice = &self.0.voice;
        if voice.thrown_away.get().is_some() {
            return false;
        }
        voice.without_a_place.take();
        if voice.phase.get().is_busy() {
            self.refuse_the_voice();
            self.say(THROWN_AWAY);
        } else if let Some(file) = voice.file.take() {
            voice.unwanted.replace(Some((self.0.app.now() + LONGEST_START, file)));
        } else {
            voice.thrown_away.set(Some(self.0.app.now()));
        }
        self.0.app.focused().is_none()
    }

    pub(super) fn end_an_own_recording(&self) {
        let voice = &self.0.voice;
        let unwanted = voice.unwanted.take().filter(|(until, _)| self.0.app.now() < *until);
        let file = voice.file.take().or(unwanted.map(|(_, file)| file));
        if let Some((orders, file)) = voice.orders.as_ref().zip(file) {
            orders.cancel_for_good(&file);
        }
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
        voice.thrown_away.set(None);
        voice.outcome.set(Some(reason));
        self.show_the_voice();
        voice.outcome.set(None);
        self.place_the_kept_words();
    }

    fn place_the_kept_words(&self) {
        let words = self.0.voice.without_a_place.take();
        if words.trim().is_empty() {
            return;
        }
        if self.is_typing() {
            self.keep_beside_the_left_one(&words);
            self.say(KEPT);
        } else {
            self.open_capture(Typing::New, &words);
            self.0.typed_for_you.take();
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
            phase if phase.is_busy() && voice.is_given_up.get() => None,
            Phase::Listening if voice.file.borrow().is_some() => Some(LISTENING_AFTER_SPACE),
            Phase::Listening => Some(LISTENING),
            Phase::Writing => Some(WRITING),
            _ if text.trim().is_empty() => voice.outcome.get(),
            _ => None,
        }
    }

    pub(super) fn what_space_does(&self, text: &str) -> Option<&'static str> {
        let voice = &self.0.voice;
        let is_new = *self.0.typing.borrow() == Typing::New;
        match voice.phase.get() {
            _ if !is_new || voice.is_given_up.get() => None,
            Phase::Listening if voice.file.borrow().is_some() => Some("stop"),
            Phase::Silent if text.is_empty() && !self.is_voice_arriving() => Some("speak"),
            _ => None,
        }
    }

    pub(super) fn speak_or_stop(&self) {
        let voice = &self.0.voice;
        self.look_before_a_key_acts();
        match (voice.phase.get(), &voice.orders) {
            _ if voice.is_given_up.get() => {}
            (Phase::Listening, Some(orders)) => orders.stop(),
            (Phase::Silent, _) => self.start_to_speak(),
            _ => {}
        }
    }

    pub(super) fn close_the_ear(&self) {
        self.look_before_a_key_acts();
        if self.is_voice_arriving() {
            self.throw_the_voice_away();
        }
    }

    pub(super) fn speaks_with(&self, key: &KeyEvent) -> bool {
        let voice = &self.0.voice;
        let is_new = *self.0.typing.borrow() == Typing::New;
        let Some(orders) = voice.orders.as_ref().filter(|_| is_new && key.matches("space")) else {
            return false;
        };
        if voice.is_given_up.get() {
            return false;
        }
        let is_ours = voice.file.borrow().is_some();
        match voice.phase.get() {
            Phase::Listening if is_ours => orders.stop(),
            Phase::Silent if !self.is_voice_arriving() && self.capture_text().is_empty() => {
                voice.has_a_space_before.set(true);
                let ui = self.clone();
                self.0.app.set_timeout(FASTER_THAN_A_HAND, move |_| {
                    if ui.0.voice.has_a_space_before.take() {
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
        if words.is_empty() || voice.thrown_away.get().is_some() {
            return;
        }
        if self.0.typing.borrow().is_a_line() {
            self.0.capture.input.insert(words);
        } else {
            voice.without_a_place.borrow_mut().push_str(&words);
        }
    }
}
