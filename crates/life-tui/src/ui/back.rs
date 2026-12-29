use super::Ui;
use crate::focus::FocusView;
use crate::history::{Means, Place, Spot, Turn};
use crate::screen::Screen;
use life_core::views::Views;
use opentui::prelude::*;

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

impl Ui {
    fn place_now(&self) -> Place {
        let opened_from = self.0.opened_from.borrow().clone();
        self.0.screen.with(|screen| screen.place_now(self.0.journal_day.get(), opened_from))
    }

    pub(super) fn note_place(&self, next: Option<Means>) {
        let now = self.place_now();
        self.0.history.borrow_mut().note(now, next);
    }

    pub(super) fn is_in_a_series(&self) -> bool {
        self.0.form.borrow().as_ref().is_some_and(|form| form.is_series())
    }

    fn has_a_window(&self) -> bool {
        let holds_something = |screen: &Screen| {
            screen.help
                || screen.picker.is_some()
                || screen.board.carried.is_some()
                || screen.tasks.carrying.is_some()
                || screen.draft.as_ref().is_some_and(|draft| !draft.is_nudged())
        };
        self.is_typing() || self.is_reminding() || self.0.screen.with(holds_something)
    }

    pub(super) fn turn(&self, turn: Turn) {
        if self.has_a_window() {
            if turn == Turn::Back {
                let app = self.0.app.clone();
                let escape = KeyEvent::new(KeyCode::Escape, Modifiers::NONE);
                self.0.app.defer(move |_| app.dispatch(Event::Key(escape)));
            }
            return;
        }
        self.settle_nudges();
        self.note_place(None);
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
