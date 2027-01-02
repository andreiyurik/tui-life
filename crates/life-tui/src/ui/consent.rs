use super::pointer::Press;
use super::{Typing, Ui};
use crate::card::had_time_to_read;
use crate::consent::{Asking, Consent, Seen, Waits};
use crate::history::Turn;
use crate::keys::on_us_layout;
use crate::screen::Hit;
use jiff::Timestamp;
use life_core::Error;
use life_core::text::one_line;
use life_core::waiting::{Answer, Answered, Question, Waiting};
use life_tools::describe::sum_of;
use life_tools::outside::{as_it_would_be_saved, told_exactly, told_now};
use opentui::input::{KeyCode, KeyEvent, KeyEventKind, MouseButton, MouseEvent, MouseEventKind};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

const ROWS_OF_A_PAGE: isize = 10;
const ROWS_OF_A_WHEEL: isize = 3;
const PAUSE_BEFORE_ENTER: Duration = Duration::from_millis(800);
const ANSWERED_ALREADY: &str = "That question was answered, taken back or has expired";
pub(super) const HOW_TO_SAY_WHY: &str = "Enter refuses, with or without a reason. Esc goes back";

#[derive(Default)]
pub(super) struct Questions {
    open: RefCell<Vec<Question>>,
    looked_at: RefCell<Vec<(PathBuf, u64, SystemTime)>>,
    shown_at: Cell<Option<Instant>>,
    entered_at: Cell<Option<Instant>>,
    is_enter_held: Cell<bool>,
    refused: RefCell<Option<String>>,
}

impl Ui {
    fn moment(&self) -> Timestamp {
        self.now().timestamp()
    }

    pub(super) fn is_asking(&self) -> bool {
        self.0.screen.with(|screen| screen.asking.is_some())
    }

    pub(super) fn look_for_questions(&self, is_a_new_minute: bool) {
        let seen = Waiting::seen(&self.0.store.borrow());
        let has_changed = seen != self.0.questions.looked_at.replace(seen.clone());
        if has_changed || is_a_new_minute {
            self.read_questions();
        }
    }

    pub(super) fn feel_enter(&self, key: &KeyEvent) {
        if key.code == KeyCode::Enter && key.kind != KeyEventKind::Release {
            let now = self.0.app.now();
            let before = self.0.questions.entered_at.replace(Some(now));
            let is_soon = before.is_some_and(|before| now.duration_since(before) < PAUSE_BEFORE_ENTER);
            self.0.questions.is_enter_held.set(is_soon || key.kind == KeyEventKind::Repeat);
        }
    }

    pub(super) fn is_enter_held(&self) -> bool {
        let questions = &self.0.questions;
        let since = questions.entered_at.get().map(|entered| self.0.app.now().duration_since(entered));
        questions.is_enter_held.get() && since.is_some_and(|since| since < PAUSE_BEFORE_ENTER)
    }

    fn read_questions(&self) -> bool {
        let open = Waiting::beside(&self.0.store.borrow()).open(self.moment());
        let waits = open.first().map(|first| Waits {
            changes: open.iter().map(|question| question.changes.len()).sum(),
            first: first.in_short(),
        });
        *self.0.questions.open.borrow_mut() = open;
        if self.0.screen.with(|screen| screen.waits != waits) {
            self.0.screen.update(|screen| screen.tell_of_waiting(waits));
        }
        self.renew_question()
    }

    fn asking_about(&self, reference: &str) -> Option<Asking> {
        let open = self.0.questions.open.borrow();
        let at = open.iter().position(|question| question.reference == reference)?;
        let question = &open[at];
        let (store, today) = (self.0.store.borrow(), self.today());
        let lines = told_now(question, &store, today);
        let asked = question.asked.to_zoned(self.now().time_zone().clone());
        let when = match asked.date() {
            day if day == today => asked.strftime("today %H:%M"),
            _ => asked.strftime("%a %-d %b %H:%M"),
        };
        Some(Asking {
            question: question.clone(),
            asker: question.quoted_asker(),
            when: when.to_string(),
            changes: lines.len(),
            sum: sum_of(&as_it_would_be_saved(question, &store, today), &store),
            has_changed: false,
            lines,
            place: at + 1,
            count: open.len(),
            from: Cell::new(0),
            is_readable: Cell::new(false),
            seen: Cell::new(Seen::default()),
        })
    }

    pub(super) fn renew_question(&self) -> bool {
        let Some(shown) = self.0.screen.with(|screen| screen.asking.clone()) else { return false };
        let Some(now) = self.asking_about(&shown.question.reference) else {
            self.leave_the_words();
            self.show_question(None);
            self.say(ANSWERED_ALREADY);
            return true;
        };
        if now.says_the_same_as(&shown) {
            now.from.set(shown.from.get());
            now.is_readable.set(shown.is_readable.get());
            now.seen.set(shown.seen.get());
            let now = Asking { has_changed: shown.has_changed, ..now };
            if now != shown {
                self.0.screen.update(|screen| screen.asking = Some(now));
            }
            return false;
        }
        let has_changed = now.question.changes != shown.question.changes;
        self.leave_the_words();
        self.show_question(Some(Asking { has_changed, ..now }));
        true
    }

    fn leave_the_words(&self) {
        if matches!(*self.0.typing.borrow(), Typing::Refusing) {
            self.close_capture();
        }
    }

    fn show_question(&self, asking: Option<Asking>) {
        self.0.press.take();
        self.0.questions.shown_at.set(asking.as_ref().map(|_| self.0.app.now()));
        self.0.screen.update(|screen| screen.asking = asking);
        self.follow_files();
    }

    pub(super) fn begin_to_read_again(&self) {
        if self.is_asking() {
            self.0.questions.shown_at.set(Some(self.0.app.now()));
        }
    }

    fn show_the_question_at(&self, at: usize) -> bool {
        let reference = {
            let open = self.0.questions.open.borrow();
            open.get(at).or_else(|| open.first()).map(|question| question.reference.clone())
        };
        let asking = reference.and_then(|reference| self.asking_about(&reference));
        let is_there = asking.is_some();
        self.show_question(asking);
        is_there
    }

    pub(super) fn open_questions(&self) {
        self.forget_half_a_command();
        self.read_questions();
        if !self.show_the_question_at(0) {
            self.say("No change waits for you");
        }
    }

    pub(super) fn answer_question_with(&self, key: &KeyEvent) {
        let key = on_us_layout(key);
        match key.code {
            _ if key.matches("escape") => self.consent(Consent::Later),
            _ if key.matches("ctrl+c") => self.consent(Consent::Later),
            _ if key.matches("ctrl+o") || key.matches("alt+left") => self.turn(Turn::Back),
            _ if key.matches("return") && self.is_enter_held() && self.is_the_question_read() => {
                self.begin_to_read_again();
            }
            _ if key.matches("return") => self.consent(Consent::Save),
            _ if key.matches("u") => {
                self.take_back_a_refusal();
            }
            _ if key.matches("shift+g") || key.matches("end") => self.scroll_question(isize::MAX),
            _ if key.matches("g") || key.matches("home") => self.scroll_question(isize::MIN),
            _ if key.matches("pagedown") || key.matches("ctrl+d") => self.scroll_question(ROWS_OF_A_PAGE),
            _ if key.matches("pageup") || key.matches("ctrl+u") => self.scroll_question(-ROWS_OF_A_PAGE),
            _ if key.matches("j") || key.matches("down") => self.scroll_question(1),
            _ if key.matches("k") || key.matches("up") => self.scroll_question(-1),
            KeyCode::Char(typed) if key.matches(&typed.to_string()) => {
                if let Some(answer) = Consent::to(typed) {
                    self.consent(answer);
                }
            }
            _ => {}
        }
    }

    fn is_the_question_read(&self) -> bool {
        self.0.screen.with(|screen| screen.asking.as_ref().is_some_and(|asking| asking.seen.get().is_all()))
    }

    fn go_on_reading(&self) {
        self.begin_to_read_again();
        self.0.screen.update(|screen| {
            if let Some(asking) = &screen.asking {
                asking.from.set(asking.seen.get().goes_on_from());
            }
        });
    }

    fn scroll_question(&self, by: isize) {
        if !self.is_the_question_read() {
            self.begin_to_read_again();
        }
        self.0.screen.update(|screen| {
            if let Some(asking) = &screen.asking {
                asking.from.set(asking.from.get().saturating_add_signed(by));
            }
        });
    }

    pub(super) fn point_at_question(&self, event: &MouseEvent, hit: Option<Hit>) {
        match event.kind {
            MouseEventKind::ScrollUp => self.scroll_question(-ROWS_OF_A_WHEEL),
            MouseEventKind::ScrollDown => self.scroll_question(ROWS_OF_A_WHEEL),
            MouseEventKind::Down(MouseButton::Left) => match hit {
                Some(hit) => {
                    let (x, y) = (i32::from(event.x), i32::from(event.y));
                    *self.0.press.borrow_mut() = Some(Press { x, y, hit, place: None, was_chosen: false });
                }
                None => self.consent(Consent::Later),
            },
            MouseEventKind::Up(MouseButton::Left) => {
                let press =
                    self.0.press.take().map(|press| press.hit).filter(|press| hit.as_ref() == Some(press));
                if let Some(Hit::Consent(answer)) = press {
                    self.consent(answer);
                }
            }
            _ => {}
        }
    }

    pub(super) fn consent(&self, answer: Consent) {
        let place = self.0.screen.with(|screen| screen.asking.as_ref().map(|asking| asking.place));
        let Some(place) = place else { return };
        match answer {
            Consent::Save => self.save_question(),
            Consent::Refuse => self.open_capture(Typing::Refusing, ""),
            Consent::Next if self.0.questions.open.borrow().len() < 2 => self.say("No other change waits"),
            Consent::Next => {
                self.show_the_question_at(place);
            }
            Consent::Later => self.show_question(None),
        }
    }

    pub(super) fn forget_the_refusal(&self) {
        self.0.questions.refused.take();
    }

    pub(super) fn take_back_a_refusal(&self) -> bool {
        let Some(reference) = self.0.questions.refused.take() else { return false };
        let asked = Waiting::beside(&self.0.store.borrow()).ask_again(&reference, self.moment());
        self.read_questions();
        match asked {
            Ok(true) => {
                let asking = self.asking_about(&reference);
                self.show_question(asking);
                self.say("Not refused any more, it waits for your answer again");
            }
            Ok(false) => self.say("That refusal cannot be taken back any more"),
            Err(error) => self.complain(&error.not_saved()),
        }
        true
    }

    fn may_be_saved(&self) -> bool {
        had_time_to_read(self.0.questions.shown_at.get(), self.0.app.now())
            && self
                .0
                .screen
                .with(|screen| screen.asking.as_ref().is_some_and(|asking| asking.is_readable.get()))
    }

    fn save_question(&self) {
        let is_read = self.is_the_question_read();
        if !self.may_be_saved() {
            if is_read {
                self.begin_to_read_again();
            }
            return;
        }
        if !is_read {
            self.go_on_reading();
            return;
        }
        if let Err(error) = self.0.store.borrow_mut().refresh() {
            self.complain(&format!("Not saved: {error}"));
            return;
        }
        if self.read_questions() {
            return;
        }
        let Some(shown) = self.0.screen.with(|screen| screen.asking.clone()) else { return };
        let (now, today) = (self.moment(), self.today());
        self.settle_question(|ui, question| {
            let mut says_the_same = true;
            let prepared = |store: &life_core::Store, _| {
                let changes = told_exactly(question, &shown.lines, store, today);
                says_the_same = changes.is_some();
                changes.ok_or_else(|| Error::invalid("it says something else now"))
            };
            let answer = question.save(&mut ui.0.store.borrow_mut(), now, prepared);
            says_the_same.then_some(answer)
        });
    }

    pub(super) fn refuse_question(&self, said: &str) {
        let answer = Answer::Refused { at: self.moment(), said: one_line(said) };
        self.settle_question(|_, _| Some(answer));
    }

    fn settle_question(&self, decide: impl FnOnce(&Self, &Question) -> Option<Answer>) {
        let Some(shown) = self.0.screen.with(|screen| screen.asking.clone()) else { return };
        let waiting = Waiting::beside(&self.0.store.borrow());
        let answered = waiting.answer(&shown.question, self.moment(), |question| decide(self, question));
        if matches!(answered, Ok(Answered::Changed)) {
            self.reload();
            self.read_questions();
            return;
        }
        self.show_question(None);
        self.reload();
        self.read_questions();
        self.show_the_question_at(shown.place.saturating_sub(1));
        self.forget_the_refusal();
        match answered {
            Ok(Answered::Done(Answer::Saved { .. })) => {
                let changes = match shown.changes {
                    1 => "the change".to_owned(),
                    count => format!("{count} changes"),
                };
                self.say(&format!("Saved {changes}. Press u to undo"));
            }
            Ok(Answered::Done(Answer::Refused { .. })) => {
                self.0.questions.refused.replace(Some(shown.question.reference.clone()));
                self.say("Refused, the assistant is told. u takes it back");
            }
            Ok(Answered::Done(Answer::Failed { why, .. })) => self.complain(&format!("Not saved: {why}")),
            Ok(_) => self.say(ANSWERED_ALREADY),
            Err(error) => self.complain(&format!("The answer could not be written: {error}")),
        }
    }
}
