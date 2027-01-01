mod cursor;
mod heard;
mod level;
mod line;
mod sign;
mod space;

use super::Ui;
use super::talk::Written;
use crate::ask::names::Correction;
use crate::voxtype::level::Ear;
use crate::voxtype::{Orders, Phase, Voxtype, Watch, take_words};
use cursor::{LastMove, moves_the_cursor};
use line::SpokenLine;
use opentui::input::KeyEventKind;
use opentui::prelude::*;
use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeSet, VecDeque};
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
const NOTHING_CAME: &str = "Nothing was heard. Say it once more or type it";
const VOXTYPE_IS_GONE: &str = "voxtype has stopped, so nothing was written. Type it here";
const NOT_STARTED: &str = "voxtype did not start to listen. Type it here";
const TOO_SHORT: &str = "Nothing was heard. Hold the key as long as you speak, or type it";
const THROWN_AWAY: &str = "Thrown away. Keys act again when voxtype has ended, after 2 seconds at most";
const NO_ANSWER: &str = "voxtype does not answer, so the keys act again";
const CLICK_TO_ANSWER: &str = "voxtype goes on, so Enter does not answer. A click does";
const KEPT: &str = "What you said is kept. Press Ctrl+L to look";

struct Wake;

enum News {
    Phase(Phase),
    NotStarted,
    Level(Option<u8>),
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
    key_down: Cell<Option<(KeyCode, Instant)>>,
    reports_release: Cell<bool>,
    is_let_go: Cell<bool>,
    was_too_short: Cell<bool>,
    end_asked: Cell<u64>,
    began: Cell<Option<Instant>>,
    opened_the_window: Cell<bool>,
    needs_a_gap: Cell<bool>,
    ear: RefCell<Option<Ear>>,
    line_before: RefCell<Option<String>>,
    corrections: RefCell<Vec<Correction>>,
    kept_as_heard: RefCell<BTreeSet<String>>,
    is_told_what_speaking_needs: Cell<bool>,
    is_speaking_missed: Cell<bool>,
    levels: RefCell<VecDeque<u8>>,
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
            key_down: Cell::new(None),
            reports_release: Cell::new(false),
            is_let_go: Cell::new(false),
            was_too_short: Cell::new(false),
            end_asked: Cell::new(0),
            began: Cell::new(None),
            opened_the_window: Cell::new(false),
            needs_a_gap: Cell::new(false),
            ear: RefCell::default(),
            line_before: RefCell::default(),
            corrections: RefCell::default(),
            kept_as_heard: RefCell::default(),
            is_told_what_speaking_needs: Cell::new(false),
            is_speaking_missed: Cell::new(false),
            levels: RefCell::default(),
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

    pub(super) fn is_voice_under_way(&self) -> bool {
        self.is_voice_arriving() || self.0.voice.phase.get().is_busy()
    }

    fn hear_the_voice(&self) {
        while let Ok(news) = self.0.voice.heard.try_recv() {
            match news {
                News::Phase(phase) => self.follow_the_voice(phase),
                News::Level(level) => self.hear_the_level(level),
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
            if self.0.talk.is_open.get() {
                self.show_hints();
            }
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
            self.open_or_close_the_ear_for_the_level();
            self.show_the_voice();
            if phase == Phase::Listening {
                self.count_the_seconds();
                self.end_what_was_let_go_already();
            }
        } else if before.is_busy() {
            self.forget_the_level();
            voice.is_given_up.set(false);
            voice.last_sign.set(Some(self.0.app.now()));
            self.write_from_the_file();
            self.end_the_voice(match phase {
                Phase::Absent => VOXTYPE_IS_GONE,
                _ if voice.was_too_short.get() => TOO_SHORT,
                _ => NOTHING_CAME,
            });
        }
    }

    fn begin_the_voice(&self) {
        let voice = &self.0.voice;
        if voice.thrown_away.take().is_none() {
            self.correct_what_was_said();
        }
        voice.is_given_up.set(false);
        voice.outcome.set(None);
        voice.began.set(Some(self.0.app.now()));
        voice.opened_the_window.set(false);
        voice.needs_a_gap.set(true);
        voice.line_before.replace(Some(self.0.talk.window.input.text()));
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
        self.forget_the_level();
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
            voice.opened_the_window.set(true);
            self.open_the_window();
        }
    }

    pub(super) fn is_taken_by_the_voice(&self, key: &KeyEvent) -> bool {
        if key.kind == KeyEventKind::Release || self.0.voice.is_let_through.take() {
            return false;
        }
        self.type_the_space_before();
        self.look_before_a_key_acts();
        let quits = key.matches("ctrl+c");
        let leaves = quits || key.matches("escape");
        if leaves && self.0.talk.is_open.get() && self.does_a_thrown_away_one_still_arrive() {
            return true;
        }
        let is_in_a_burst = self.feel_the_burst();
        if self.0.voice.phase.get().is_busy() && self.0.voice.is_given_up.get() {
            if key.kind == KeyEventKind::Repeat {
                return false;
            }
            if self.would_answer_a_card(key) {
                self.tell_beside_the_line(CLICK_TO_ANSWER);
                return true;
            }
            return self.is_a_stray(key, is_in_a_burst);
        }
        if !self.is_voice_arriving() {
            self.note_the_cursor_before(key);
            return false;
        }
        if leaves {
            return self.leave_the_dictation(quits);
        }
        let Some(typed) = letter_of(key) else {
            return self.0.app.focused().is_none() || moves_the_cursor(key);
        };
        if self.0.app.focused().is_none() || self.0.voice.thrown_away.get().is_some() {
            self.keep_without_a_place(typed);
            return true;
        }
        let is_plain = key.code == KeyCode::Char(typed) && !key.modifiers.contains(Modifiers::ALT);
        if self.0.talk.is_open.get() && self.0.voice.phase.get() != Phase::Listening {
            self.is_not_typed_by_hand();
        }
        if is_plain {
            self.part_from_the_word_before(typed);
        } else if self.0.voice.file.borrow().is_none() {
            self.type_soon(typed);
        }
        !is_plain
    }

    fn would_answer_a_card(&self, key: &KeyEvent) -> bool {
        let talk = &self.0.talk;
        matches!(key.code, KeyCode::Enter | KeyCode::LineFeed)
            && talk.is_open.get()
            && talk.is_asking()
            && self.asked_text().trim().is_empty()
    }

    fn does_a_thrown_away_one_still_arrive(&self) -> bool {
        let (voice, now) = (&self.0.voice, self.0.app.now());
        let arriving = voice.thrown_away.get().filter(|_| self.is_voice_arriving());
        let not_begun =
            voice.unwanted.borrow().as_ref().and_then(|(until, _)| until.checked_sub(LONGEST_START));
        arriving.or(not_begun).is_some_and(|thrown| now.duration_since(thrown) < LONGEST_FAREWELL)
    }

    pub(super) fn leave_the_dictation(&self, quits: bool) -> bool {
        let voice = &self.0.voice;
        let was_coming = voice.phase.get().is_busy() || voice.file.borrow().is_some();
        let is_new = voice.thrown_away.get().is_none();
        let has_no_place = self.throw_the_voice_away();
        if !is_new || !self.0.talk.is_open.get() {
            return has_no_place && !quits;
        }
        if was_coming && voice.opened_the_window.get() {
            self.close_the_window();
        }
        was_coming || self.0.talk.is_asking()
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
            self.is_not_typed_by_hand();
        } else if is_a_burst && voice.phase.get() != Phase::Absent {
            let written = &self.0.talk.written;
            written.set(written.get().max(Written::TooFastForAHand));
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
            self.forget_the_level();
            self.say(THROWN_AWAY);
            self.show_the_voice();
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
        if voice.thrown_away.take().is_some() {
            let before = voice.line_before.take();
            if before.is_some_and(|before| before != self.asked_text()) {
                self.is_not_typed_by_hand();
            }
        }
        voice.outcome.set(self.asked_text().trim().is_empty().then_some(reason));
        self.correct_what_was_said();
        self.0.talk.window.card.begin_to_read_again();
        self.show_the_voice();
        if self.line_for_words() != Some(SpokenLine::Window) {
            voice.outcome.set(None);
        }
        self.place_the_kept_words();
    }

    pub(super) fn tell_beside_the_line(&self, told: &'static str) {
        self.0.voice.outcome.set(Some(told));
        self.show_hints();
    }

    pub(super) fn is_told_beside_the_line(&self, told: &str) -> bool {
        self.0.voice.outcome.get() == Some(told)
    }

    pub(super) fn forget_what_the_voice_told(&self) {
        self.0.voice.outcome.set(None);
    }

    fn place_the_kept_words(&self) {
        let words = self.0.voice.without_a_place.take();
        if words.trim().is_empty() {
            return;
        }
        let is_typing = self.is_typing();
        let before = self.0.talk.window.input.text();
        self.0.talk.window.input.perform(EditorAction::BufferEnd);
        self.add_spoken(SpokenLine::Window, &words);
        self.correct_the_names_said_after(&before);
        self.hear_the_line();
        if !is_typing {
            self.open_the_window();
        } else if !self.0.talk.is_open.get() {
            self.say(KEPT);
        }
    }

    pub(super) fn close_the_ear(&self) {
        self.look_before_a_key_acts();
        if self.is_voice_arriving() {
            self.throw_the_voice_away();
        }
    }

    fn write_from_the_file(&self) {
        let voice = &self.0.voice;
        let Some(file) = voice.file.take() else { return };
        let words = take_words(&file).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ");
        if words.is_empty() || voice.thrown_away.get().is_some() {
            return;
        }
        match self.line_for_words() {
            Some(line) => self.add_spoken(line, &words),
            None => voice.without_a_place.borrow_mut().push_str(&words),
        }
    }
}
