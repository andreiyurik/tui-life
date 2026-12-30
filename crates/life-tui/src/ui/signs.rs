use super::Ui;
use crate::keys::on_us_layout;
use crate::screen::{Hit, Screen};
use crate::sign_picker::{SignFor, SignPicker, Step};
use life_core::big_goal::{BIG_GOAL, name_of_sign};
use life_core::{Change, fields};
use opentui::prelude::*;

impl Ui {
    pub(super) fn is_picking_a_sign(&self) -> bool {
        self.0.screen.with(|screen| screen.sign_picker.is_some())
    }

    fn open_the_signs(&self, picker: SignPicker) {
        self.forget_half_a_command();
        self.0.app.blur();
        self.0.screen.update(|screen| screen.sign_picker = Some(picker));
    }

    pub(super) fn pick_a_sign_at_birth(&self) {
        let picker = self.0.screen.with(|screen| {
            let birth = screen.birth.as_ref().filter(|birth| birth.draft.has_a_name())?;
            let looks = (birth.sign(), birth.plan.sign_from_the_name());
            Some(SignPicker::new(SignFor::NewGoal, &birth.plan.title, birth.hue(), looks))
        });
        if let Some(picker) = picker {
            self.hide_the_line_of_the_birth();
            self.open_the_signs(picker);
        }
    }

    pub(super) fn pick_a_sign_for(&self, goal: &str) {
        let picker = self.0.screen.with(|screen| {
            let goal = screen.big_goal(goal)?;
            let target = SignFor::Goal(goal.reference.clone());
            Some(SignPicker::new(target, &goal.title, goal.hue, (&goal.sign, goal.sign_from_the_name())))
        });
        picker.into_iter().for_each(|picker| self.open_the_signs(picker));
    }

    pub(super) fn pick_a_sign_in_the_form(&self) -> bool {
        let Some(form) = self.0.form.borrow().clone() else { return false };
        let Some((goal, now)) = form.sign_line() else { return false };
        let picker = self.0.screen.with(|screen| {
            let goal = screen.big_goal(goal)?;
            let target = SignFor::Form(goal.reference.clone());
            Some(SignPicker::new(target, &goal.title, goal.hue, (&now, goal.sign_from_the_name())))
        });
        let Some(picker) = picker else { return false };
        form.panel().visible(false);
        self.open_the_signs(picker);
        self.cover_the_page();
        true
    }

    pub(super) fn steer_the_signs(&self, key: &KeyEvent) -> bool {
        if !self.is_picking_a_sign() {
            return false;
        }
        let us = on_us_layout(key);
        let is = |names: &[&str]| names.iter().any(|name| us.matches(*name));
        let step = match () {
            () if is(&["h", "left"]) => Some(Step::Left),
            () if is(&["l", "right"]) => Some(Step::Right),
            () if is(&["k", "up"]) => Some(Step::Up),
            () if is(&["j", "down"]) => Some(Step::Down),
            () => None,
        };
        if let Some(step) = step {
            self.step_among_the_signs(step);
        } else if is(&["return", "space"]) {
            self.take_the_sign();
        } else if is(&["escape", "q", "ctrl+c"]) {
            self.leave_the_signs();
        }
        true
    }

    fn step_among_the_signs(&self, step: Step) {
        self.0.screen.update(|screen| {
            if let Some(picker) = &mut screen.sign_picker {
                picker.step(step);
            }
        });
    }

    pub(super) fn point_at_the_signs(&self, event: &MouseEvent) {
        match event.kind {
            MouseEventKind::ScrollUp => self.step_among_the_signs(Step::Up),
            MouseEventKind::ScrollDown => self.step_among_the_signs(Step::Down),
            MouseEventKind::Down(MouseButton::Left) => {
                let at = (i32::from(event.x), i32::from(event.y));
                match self.0.screen.with(|screen| screen.hit(at.0, at.1)) {
                    Some(Hit::Sign(at)) => {
                        self.0.screen.update(|screen| {
                            screen.sign_picker.iter_mut().for_each(|picker| picker.at = at);
                        });
                        self.take_the_sign();
                    }
                    Some(Hit::Key(crate::keys::Act::Close)) => self.leave_the_signs(),
                    _ => {}
                }
            }
            _ => {}
        }
    }

    fn close_the_signs(&self) -> Option<SignPicker> {
        let picker = self.0.screen.update(|screen: &mut Screen| screen.sign_picker.take());
        if matches!(picker.as_ref().map(|picker| &picker.target), Some(SignFor::Form(_)))
            && let Some(form) = self.0.form.borrow().clone()
        {
            form.panel().visible(true);
            self.cover_the_page();
        }
        picker
    }

    fn leave_the_signs(&self) {
        match self.close_the_signs().map(|picker| picker.target) {
            Some(SignFor::NewGoal) => self.go_back_to_the_name(),
            Some(SignFor::Form(_)) => self.step_in_the_form(0),
            Some(SignFor::Goal(_)) | None => {}
        }
    }

    fn take_the_sign(&self) {
        let Some(picker) = self.close_the_signs() else { return };
        let sign = picker.sign();
        match &picker.target {
            SignFor::NewGoal => self.take_the_sign_at_birth((!picker.is_proposed()).then_some(sign)),
            SignFor::Form(_) => {
                if let Some(form) = self.0.form.borrow().clone() {
                    form.take_a_sign(sign);
                }
                self.step_in_the_form(1);
            }
            SignFor::Goal(goal) => {
                let is_new = self
                    .0
                    .screen
                    .with(|screen| screen.data.big_goals.get(goal).is_some_and(|goal| goal.sign != sign));
                let change = Change::set(BIG_GOAL, goal, fields! { "sign": sign });
                if is_new && self.commit(vec![change]).is_some() {
                    self.say(&format!("{} on the top now. Press u to undo", name_of_sign(sign)));
                }
            }
        }
    }

    fn step_in_the_form(&self, by: isize) {
        if let Some(form) = self.0.form.borrow().clone() {
            form.step(by);
        }
    }
}
