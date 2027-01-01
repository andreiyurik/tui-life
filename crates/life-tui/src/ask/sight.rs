use super::{AFTER_LAYOUT, Frame};
use opentui::prelude::*;
use std::cell::Cell;
use std::rc::Rc;

const HALF_A_ROW: f64 = 0.5;
pub(super) const ROWS_OF_ONE_STEP: f64 = 1.0;

#[derive(Clone)]
pub(super) struct Sight {
    frame: Custom<Frame>,
    talk: ScrollBox,
    stack: View,
    has_folded: Rc<Cell<bool>>,
    is_asking: Rc<Cell<bool>>,
}

impl Sight {
    pub fn new(frame: &Custom<Frame>, talk: &ScrollBox, stack: &View) -> Self {
        let sight = Self {
            frame: frame.clone(),
            talk: talk.clone(),
            stack: stack.clone(),
            has_folded: Rc::default(),
            is_asking: Rc::default(),
        };
        let told = sight.clone();
        talk.on_scroll(move |_, _| told.tell());
        let told = sight.clone();
        talk.on_resize(move |_, _| told.tell());
        sight
    }

    fn rows(&self) -> f64 {
        f64::from(self.talk.rect().height)
    }

    fn rows_below(&self) -> f64 {
        let all = f64::from(self.stack.rect().height);
        (all - self.rows() - self.talk.scroll_position().1).max(0.0)
    }

    pub fn has_folded(&self) -> bool {
        self.has_folded.get()
    }

    pub fn is_now(&self, has_folded: bool, is_asking: bool) {
        self.has_folded.set(has_folded);
        self.is_asking.set(is_asking);
        self.tell();
    }

    pub fn tell(&self) {
        let is_talk_alone = self.talk.is_visible() && !self.is_asking.get();
        let has_earlier =
            is_talk_alone && (self.has_folded.get() || self.talk.scroll_position().1 > HALF_A_ROW);
        let has_newer = is_talk_alone && self.rows_below() > HALF_A_ROW;
        if self.frame.with(|frame| (frame.has_earlier, frame.has_newer)) != (has_earlier, has_newer) {
            self.frame.update(|frame| (frame.has_earlier, frame.has_newer) = (has_earlier, has_newer));
        }
    }

    pub fn step_above_what_opens(&self, app: &App, rows: Option<f64>) -> impl FnOnce() + use<> {
        let up = self.rows_below() + rows.unwrap_or((self.rows() / 2.0).max(ROWS_OF_ONE_STEP));
        let (app, sight) = (app.clone(), self.clone());
        move || {
            sight.talk.scroll_to_bottom();
            app.set_timeout(AFTER_LAYOUT, move |_| {
                if !sight.has_folded() {
                    sight.talk.scroll_by(0.0, -up);
                }
            });
        }
    }
}
