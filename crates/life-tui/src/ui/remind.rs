use super::Ui;
use crate::habits::OnHabit;
use crate::keys::on_us_layout;
use crate::reminder::{Answer, Reminding};
use crate::screen::RowId;
use jiff::Zoned;
use life_core::remind::{About, Snooze, alerts, moment_text, notices};
use life_core::{Change, fields};
use opentui::input::{KeyCode, KeyEvent, MouseEvent, MouseEventKind};
use std::time::Duration;

const QUIET_AFTER_A_TOUCH: Duration = Duration::from_secs(2);
const TIME_TO_NOTICE: Duration = Duration::from_secs(1);

impl Ui {
    pub(super) fn now(&self) -> Zoned {
        (self.0.options.clock)()
    }

    pub(super) fn notice_reminders(&self) {
        let now = self.now();
        let news = self.0.options.told.claim(alerts(&self.0.store.borrow(), &now), &now);
        match news {
            Ok(news) => {
                if self.0.is_away.get() {
                    for notice in notices(news.clone(), &now) {
                        (self.0.options.notify)(&notice.title, &notice.text);
                    }
                }
                self.0.reminders.borrow_mut().extend(news);
            }
            Err(error) => self.complain(&error.to_string()),
        }
    }

    pub(super) fn forget_answered_reminders(&self) {
        if self.0.reminders.borrow().is_empty() {
            return;
        }
        let (now, store) = (self.now(), self.0.store.borrow());
        self.0.reminders.borrow_mut().retain(|alert| alert.still_stands(&store, &now));
    }

    pub(super) fn show_reminder(&self) {
        let shown = self.0.screen.with(|screen| screen.reminding.clone());
        let was_open = shown.as_ref().is_some_and(|reminding| reminding.is_open);
        let is_open = was_open || self.is_calm();
        let next = {
            let waiting = self.0.reminders.borrow();
            let others = waiting.len().saturating_sub(1);
            waiting.front().map(|alert| Reminding::of(alert, others, is_open, &self.now()))
        };
        if is_open && !was_open && next.is_some() {
            self.0.reminded_at.set(Some(self.0.app.now()));
        }
        if next != shown {
            self.0.screen.update(|screen| screen.reminding = next);
        }
    }

    pub(super) fn is_calm(&self) -> bool {
        let is_in_the_middle = self.0.screen.with(|screen| {
            screen.help
                || screen.asking.is_some()
                || screen.alarm.is_some()
                || screen.picker.is_some()
                || screen.drag.is_some()
                || !screen.pending_keys.is_empty()
        });
        let now = self.0.app.now();
        let is_recent = |last| now.duration_since(last) < QUIET_AFTER_A_TOUCH;
        !is_in_the_middle
            && !self.0.is_pressed.get()
            && !self.is_typing()
            && !self.0.touched_at.get().is_some_and(is_recent)
    }

    pub(super) fn feel(&self, event: &MouseEvent) {
        match event.kind {
            MouseEventKind::Moved => {
                self.0.is_pressed.set(false);
                return;
            }
            MouseEventKind::Down(_) | MouseEventKind::Drag(_) => self.0.is_pressed.set(true),
            MouseEventKind::Up(_) => self.0.is_pressed.set(false),
            _ => {}
        }
        self.0.touched_at.set(Some(self.0.app.now()));
    }

    pub(super) fn is_a_new_reminder_open(&self) -> bool {
        let now = self.0.app.now();
        let is_new = |opened| now.duration_since(opened) < TIME_TO_NOTICE;
        self.is_reminding() && self.0.reminded_at.get().is_some_and(is_new)
    }

    pub(super) fn is_reminding(&self) -> bool {
        self.0.screen.with(|screen| screen.reminding.as_ref().is_some_and(|reminding| reminding.is_open))
    }

    pub(super) fn answer_with(&self, key: &KeyEvent) {
        let answer = match on_us_layout(key).code {
            _ if key.matches("escape") || key.matches("ctrl+c") => Some(Answer::Dismiss),
            _ if key.matches("return") => Some(Answer::Done),
            KeyCode::Char(typed) => Answer::to(typed),
            _ => None,
        };
        if let Some(answer) = answer {
            self.answer(answer);
        }
    }

    pub(super) fn answer(&self, answer: Answer) {
        let Some(alert) = self.0.reminders.borrow_mut().pop_front() else { return };
        match answer {
            Answer::Done => match &alert.about {
                About::Entry(entry) if alert.what_finishes_it().is_some() => {
                    self.finish_named(&entry.reference)
                }
                About::Habit(habit) => {
                    self.do_on_habit(&RowId::Habit(habit.reference.clone()), OnHabit::Press);
                }
                About::Entry(_) | About::Countdown(_) => {}
            },
            Answer::Snooze(snooze) => {
                let until = snooze.until(&self.now());
                let snoozed = fields! { "snooze": moment_text(until) };
                if self.commit(vec![Change::set(alert.kind(), alert.reference(), snoozed)]).is_none() {
                    self.0.reminders.borrow_mut().push_front(alert);
                } else {
                    let day = if snooze == Snooze::Tomorrow { "tomorrow at " } else { "at " };
                    let time = until.strftime("%H:%M");
                    self.say(&format!("Reminds you again {day}{time}: {}", alert.title()));
                }
            }
            Answer::Dismiss => {}
            Answer::DismissAll => self.0.reminders.borrow_mut().clear(),
        }
        self.0.reminded_at.set(Some(self.0.app.now()));
        self.show_reminder();
    }
}
