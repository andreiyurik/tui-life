use super::{Typing, Ui};
use crate::calendar::Draft;
use crate::consent::Consent;
use crate::focus::FocusView;
use crate::history::{Place, Spot, Turn};
use crate::screen::{Message, Screen};
use crate::tasks::Column;
use life_core::views::Views;
use opentui::prelude::*;

pub(super) const HOW_TO_LEAVE: &str = "Enter saves, Esc closes";
pub(super) const HOW_TO_OPEN: &str = "Enter opens, Esc closes";
const SIDE: u8 = 8;
const EXTRA: u8 = 9;
const FORWARD: u8 = 10;
const BACK: u8 = 11;

pub(super) fn turn_by(event: &MouseEvent) -> Option<Turn> {
    match event.kind {
        MouseEventKind::Down(MouseButton::Other(SIDE | BACK)) => Some(Turn::Back),
        MouseEventKind::Down(MouseButton::Other(EXTRA | FORWARD)) => Some(Turn::Forward),
        _ => None,
    }
}

pub(super) fn turns_the_wheel(event: &MouseEvent) -> bool {
    matches!(
        event.kind,
        MouseEventKind::ScrollUp
            | MouseEventKind::ScrollDown
            | MouseEventKind::ScrollLeft
            | MouseEventKind::ScrollRight
    )
}

impl Ui {
    fn place_now(&self) -> Place {
        let opened_from = self.0.opened_from.borrow().clone();
        let is_in_details = self.is_on_tasks() && self.column() == Column::Details;
        let shows_only_details = is_in_details && self.columns_beside(Column::Details).tasks.is_none();
        let day = self.0.journal_day.get();
        self.0.screen.with(|screen| screen.place_now(day, opened_from, shows_only_details))
    }

    pub(super) fn note_place(&self) {
        let now = self.place_now();
        self.0.history.borrow_mut().note(now);
    }

    pub(super) fn turn_period(&self) {
        self.0.history.borrow_mut().turns();
    }

    pub(super) fn jump(&self) {
        self.0.history.borrow_mut().jumps();
    }

    pub(super) fn forget_half_a_command(&self) {
        self.0.keymap.clear_pending_sequence();
    }

    pub(super) fn is_in_a_series(&self) -> bool {
        self.0.form.borrow().as_ref().is_some_and(|form| form.is_series())
    }

    fn has_a_window(&self) -> bool {
        let holds_something = |screen: &Screen| {
            screen.help
                || screen.picker.is_some()
                || screen.sign_picker.is_some()
                || screen.board.carried.is_some()
                || screen.tasks.carrying.is_some()
                || screen.draft.as_ref().is_some_and(|draft| !draft.is_nudged())
        };
        self.is_typing() || self.is_reminding() || self.is_alarming() || self.0.screen.with(holds_something)
    }

    fn keeps_what_is_typed(&self) -> bool {
        if self.0.overlay.is_open() {
            return self.keep_the_sheet_open();
        }
        if let Some(form) = self.0.form.borrow().as_ref() {
            let is_changed = form.is_changed();
            if is_changed {
                form.explain(HOW_TO_LEAVE);
            }
            return is_changed;
        }
        let typing = self.0.typing.borrow().clone();
        let is_kept = match typing {
            Typing::New | Typing::BigGoal => false,
            Typing::Nothing => return self.is_picking() && self.keep_the_picker_open(),
            Typing::Choosing => return self.keep_the_chooser_open(),
            Typing::Finding => return self.keep_the_finder_open(),
            Typing::Writing => self.is_a_line_of_details_changed(),
            Typing::Measuring => self.is_a_new_measure_typed(),
            Typing::Answering => self.is_the_answer_changed(),
            _ => return self.keep_the_line_open(),
        };
        if is_kept {
            let hint = Message { text: HOW_TO_LEAVE.to_owned(), is_problem: false };
            self.0.screen.update(|screen| screen.writing_hint = Some(hint));
        }
        is_kept
    }

    fn lets_go_of_a_drag(&self) -> bool {
        let has_pressed = self.0.press.take().is_some();
        let is_dragging = self.0.screen.with(|screen| {
            let is_held = screen.draft.as_ref().is_some_and(Draft::is_held);
            let is_carrying = screen.tasks.carrying.is_some() || screen.board.carried.is_some() || is_held;
            screen.drag.is_some() || screen.habits.moving.is_some() || has_pressed && is_carrying
        });
        if !is_dragging {
            return false;
        }
        if self.0.screen.with(|screen| screen.drag.is_some()) {
            self.close_picker();
        }
        if self.0.screen.with(|screen| screen.draft.as_ref().is_some_and(Draft::is_held)) {
            self.forget_draft();
        }
        self.0.screen.update(|screen| {
            screen.drag = None;
            screen.hovered_day = None;
            screen.habits.moving = None;
            screen.tasks.carrying = None;
            screen.board.carried = None;
        });
        true
    }

    pub(super) fn turn(&self, turn: Turn) {
        self.forget_half_a_command();
        if self.lets_go_of_a_drag() {
            return;
        }
        if self.is_a_new_reminder_open() {
            return;
        }
        if self.is_asking() && !self.is_typing() && !self.is_reminding() {
            if turn == Turn::Back {
                self.consent(Consent::Later);
            }
            return;
        }
        if self.0.talk.is_open.get() {
            if turn == Turn::Back {
                self.close_the_window();
            }
            return;
        }
        if self.has_a_window() {
            if turn == Turn::Back && !self.keeps_what_is_typed() {
                let app = self.0.app.clone();
                let escape = KeyEvent::new(KeyCode::Escape, Modifiers::NONE);
                self.0.app.defer(move |_| app.dispatch(Event::Key(escape)));
            }
            return;
        }
        self.settle_nudges();
        self.note_place();
        loop {
            let next = self.0.history.borrow_mut().next(turn);
            let Some(place) = next else { return };
            self.stand_again(&place);
            let now = self.place_now();
            if self.0.history.borrow_mut().arrive(turn, now) {
                return;
            }
        }
    }

    fn stand_again(&self, place: &Place) {
        let views = self.0.screen.with(|screen| screen.tasks.views.clone());
        self.go(place.page);
        match &place.spot {
            Spot::Focus(spot) if spot.view == FocusView::Timer => self.show_timer(),
            Spot::Focus(spot) => self.show_look(spot.view),
            Spot::Journal(day) => {
                self.0.journal_day.set(day.filter(|day| *day != self.today()));
                self.reload();
            }
            Spot::Projects(spot) => self.0.screen.update(|screen| {
                if screen.tasks.views.projects() != spot.view {
                    screen.turn_projects(spot.view);
                }
            }),
            Spot::Calendar(spot) => self.0.screen.update(|screen| screen.turn_calendar(spot)),
            _ => {}
        }
        self.0.screen.update(|screen| {
            screen.browsed_month = None;
            screen.stand_again(place);
        });
        self.0.opened_from.borrow_mut().clone_from(&place.opened_from);
        self.remember_changed(&views);
        self.follow_files();
    }

    fn remember_changed(&self, before: &Views) {
        if self.0.screen.with(|screen| screen.tasks.views != *before) {
            self.remember_views();
        }
    }
}
