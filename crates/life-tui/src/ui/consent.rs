use super::pointer::Press;
use super::talk::TIME_TO_READ;
use super::{Typing, Ui};
use crate::consent::{Asking, Consent, MOST_LINES_WITHOUT_A_SUM, Waits};
use crate::history::Turn;
use crate::keys::on_us_layout;
use crate::screen::Hit;
use jiff::Timestamp;
use life_agent::describe::sum_of;
use life_agent::outside::told_now;
use life_core::action::one_star_a_day;
use life_core::text::one_line;
use life_core::waiting::{Answer, Question, Waiting};
use opentui::input::{KeyCode, KeyEvent, MouseButton, MouseEvent, MouseEventKind};
use std::cell::{Cell, RefCell};
use std::time::{Instant, SystemTime};

const ROWS_OF_A_WHEEL: isize = 3;
pub(super) const HOW_TO_SAY_WHY: &str = "Enter refuses with these words, Esc goes back";

#[derive(Default)]
pub(super) struct Questions {
    open: RefCell<Vec<Question>>,
    looked_at: Cell<Option<SystemTime>>,
    shown_at: Cell<Option<Instant>>,
}

impl Ui {
    fn moment(&self) -> Timestamp {
        self.now().timestamp()
    }

    pub(super) fn is_asking(&self) -> bool {
        self.0.screen.with(|screen| screen.asking.is_some())
    }

    pub(super) fn look_for_questions(&self, is_a_new_minute: bool) {
        let waiting = Waiting::beside(&self.0.store.borrow());
        let changed_at = waiting.changed_at();
        if changed_at != self.0.questions.looked_at.replace(changed_at) || is_a_new_minute {
            self.read_questions();
        }
    }

    fn read_questions(&self) {
        let open = Waiting::beside(&self.0.store.borrow()).open(self.moment());
        let waits = open.first().map(|first| Waits {
            changes: open.iter().map(|question| question.changes.len()).sum(),
            first: first.in_short(),
        });
        *self.0.questions.open.borrow_mut() = open;
        if self.0.screen.with(|screen| screen.waits != waits) {
            self.0.screen.update(|screen| screen.tell_of_waiting(waits));
        }
        self.renew_question();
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
        let is_long = lines.len() > MOST_LINES_WITHOUT_A_SUM;
        Some(Asking {
            reference: reference.to_owned(),
            asker: question.quoted_asker(),
            when: when.to_string(),
            changes: lines.len(),
            sum: is_long.then(|| sum_of(&one_star_a_day(&store, question.changes.clone(), today), &store)),
            lines,
            place: at + 1,
            count: open.len(),
            from: Cell::new(0),
            is_readable: Cell::new(false),
        })
    }

    pub(super) fn renew_question(&self) -> bool {
        let Some(shown) = self.0.screen.with(|screen| screen.asking.clone()) else { return false };
        let Some(now) = self.asking_about(&shown.reference) else {
            self.leave_the_words();
            self.show_question(None);
            self.say("That question was answered or has expired");
            return true;
        };
        if now.says_the_same_as(&shown) {
            now.from.set(shown.from.get());
            now.is_readable.set(shown.is_readable.get());
            if now != shown {
                self.0.screen.update(|screen| screen.asking = Some(now));
            }
            return false;
        }
        self.show_question(Some(now));
        true
    }

    fn leave_the_words(&self) {
        if matches!(*self.0.typing.borrow(), Typing::Refusing(_)) {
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

    fn show_the_first_question(&self) -> bool {
        let first = self.0.questions.open.borrow().first().map(|question| question.reference.clone());
        let asking = first.and_then(|reference| self.asking_about(&reference));
        let is_there = asking.is_some();
        self.show_question(asking);
        is_there
    }

    pub(super) fn open_questions(&self) {
        self.forget_half_a_command();
        self.read_questions();
        if !self.show_the_first_question() {
            self.say("No change waits for you");
        }
    }

    pub(super) fn answer_question_with(&self, key: &KeyEvent) {
        let key = on_us_layout(key);
        match key.code {
            _ if key.matches("escape") => self.consent(Consent::Refuse),
            _ if key.matches("ctrl+c") => self.consent(Consent::Later),
            _ if key.matches("ctrl+o") || key.matches("alt+left") => self.turn(Turn::Back),
            _ if key.matches("return") => self.consent(Consent::Save),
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

    fn scroll_question(&self, by: isize) {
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
        let Some(reference) = self.0.screen.with(|screen| Some(screen.asking.as_ref()?.reference.clone()))
        else {
            return;
        };
        match answer {
            Consent::Save => self.save_question(&reference),
            Consent::Refuse => self.refuse_question(&reference, ""),
            Consent::SayWhy => self.open_capture(Typing::Refusing(reference), ""),
            Consent::Later => self.show_question(None),
        }
    }

    fn may_be_saved(&self) -> bool {
        let shown_at = self.0.questions.shown_at.get();
        shown_at.is_some_and(|shown| self.0.app.now().duration_since(shown) >= TIME_TO_READ)
            && self
                .0
                .screen
                .with(|screen| screen.asking.as_ref().is_some_and(|asking| asking.is_readable.get()))
    }

    fn save_question(&self, reference: &str) {
        if !self.may_be_saved() {
            return;
        }
        if let Err(error) = self.0.store.borrow_mut().refresh() {
            self.complain(&format!("Not saved: {error}"));
            return;
        }
        if self.renew_question() {
            return;
        }
        let (now, today) = (self.moment(), self.today());
        self.settle_question(reference, |ui, question| {
            let prepared = |store: &life_core::Store, changes| one_star_a_day(store, changes, today);
            question.save(&mut ui.0.store.borrow_mut(), now, prepared)
        });
    }

    pub(super) fn refuse_question(&self, reference: &str, said: &str) {
        let answer = Answer::Refused { at: self.moment(), said: one_line(said) };
        self.settle_question(reference, |_, _| answer);
    }

    fn settle_question(&self, reference: &str, decide: impl FnOnce(&Self, &Question) -> Answer) {
        let waiting = Waiting::beside(&self.0.store.borrow());
        let asker = self.0.screen.with(|screen| screen.asking.as_ref().map(|asking| asking.asker.clone()));
        let count = self.0.screen.with(|screen| screen.asking.as_ref().map_or(0, |asking| asking.changes));
        let answered = waiting.answer(reference, self.moment(), |question| decide(self, question));
        self.show_question(None);
        self.reload();
        self.read_questions();
        self.show_the_first_question();
        match answered {
            Ok(Some(Answer::Saved { .. })) => {
                let changes = if count == 1 { "the change".to_owned() } else { format!("{count} changes") };
                self.say(&format!("Saved {changes}. Press u to undo"));
            }
            Ok(Some(Answer::Refused { .. })) => {
                self.say(&format!("Refused, and {} will be told", asker.unwrap_or_default()));
            }
            Ok(Some(Answer::Failed { why, .. })) => self.complain(&format!("Not saved: {why}")),
            Ok(None) => self.say("That question was answered or has expired"),
            Err(error) => self.complain(&format!("The answer could not be written: {error}")),
        }
    }
}
