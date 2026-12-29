use super::{CAPTURE_PROMPT, CapturePanel, Typing, Ui};
use crate::suggestions::SuggestionList;
use crate::typing_window::PADDING;
use life_core::complete::{Completion, complete, complete_day, every_command};
use life_core::layout::on_us_layout;
use opentui::prelude::*;

impl Ui {
    pub(super) fn steer_capture(&self, key: &KeyEvent) -> bool {
        let list = &self.0.capture.list;
        let has_choice = list.with(|list| !list.is_empty());
        match () {
            () if key.matches("escape") || key.matches("ctrl+c") => self.leave_capture(),
            () if key.matches("ctrl+k") && self.capture_text().is_empty() => self.open_finder(),
            () if key.matches("tab") && has_choice => self.accept(),
            () if key.matches("tab") => self.offer_every_command(),
            () if key.matches("right") && has_choice => self.accept(),
            () if key.matches("return") && list.with(SuggestionList::is_chosen) => self.accept(),
            () if has_choice && (key.matches("down") || key.matches("ctrl+n")) => self.step_suggestion(1),
            () if has_choice && (key.matches("up") || key.matches("ctrl+p") || key.matches("shift+tab")) => {
                self.step_suggestion(-1);
            }
            () => return false,
        }
        true
    }

    fn has_more_to_show(&self) -> bool {
        self.is_completing("") && self.capture_text().trim().is_empty()
    }

    pub(super) fn offer_every_command(&self) {
        if self.has_more_to_show() {
            self.offer(every_command());
        }
    }

    fn is_completing(&self, text: &str) -> bool {
        match &*self.0.typing.borrow() {
            Typing::New | Typing::Value(_) | Typing::ProjectIn(_) => true,
            Typing::Subtask(_) => {
                let last = text.rsplit(' ').next().filter(|last| last.len() < text.len()).unwrap_or_default();
                on_us_layout(last).starts_with(['@', '#', '!'])
            }
            _ => false,
        }
    }

    fn is_cursor_at_end(&self, text: &str) -> bool {
        let input = &self.0.capture.input;
        input.buffer().byte_index_to_cell_offset(text.len()).is_ok_and(|end| end == input.cursor_offset())
    }

    pub(super) fn suggest(&self, text: &str) {
        let is_day = *self.0.typing.borrow() == Typing::GoToDay;
        let completion = if is_day && !text.is_empty() {
            complete_day(text, self.today())
        } else if self.is_completing(text) && self.is_cursor_at_end(text) {
            self.0.screen.with(|screen| complete(text, screen.data.today.day, &screen.data.known))
        } else {
            Completion::default()
        };
        self.offer(completion);
    }

    fn offer(&self, completion: Completion) {
        let is_showing_more = completion.is_empty() && self.has_more_to_show();
        self.0.capture.list.update(|list| list.show(completion));
        self.0.capture.window.update(|window| window.is_showing_more = is_showing_more);
        self.place_windows();
        self.show_ghost();
    }

    fn step_suggestion(&self, by: isize) {
        self.0.capture.list.update(|list| list.step(by));
        self.show_ghost();
    }

    pub(super) fn accept(&self) {
        let text = self.capture_text();
        let Some(completed) = self.0.capture.list.with(|list| list.accepted(&text)) else { return };
        self.0.capture.input.set_value(&completed);
        self.show_preview(&completed);
        self.suggest(&completed);
    }

    fn show_ghost(&self) {
        let CapturePanel { input, ghost, list, .. } = &self.0.capture;
        let rest = list.with(|list| list.rest_of(&input.value()));
        let typed = input.cursor_offset() as i32;
        let fits = typed + rest.chars().count() as i32 <= self.width_of_line();
        ghost.set_text(if fits { rest } else { String::new() });
        ghost.position(Edge::Left, (PADDING + CAPTURE_PROMPT.chars().count() as i32 + typed).max(0) as u32);
    }
}
