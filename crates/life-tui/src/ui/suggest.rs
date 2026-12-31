use super::{CAPTURE_PROMPT, CapturePanel, Typing, Ui};
use crate::suggestions::SuggestionList;
use crate::typing_window::PADDING;
use life_core::capture::{meant_for_the_body, starts_a_kept_note};
use life_core::complete::{Completion, complete, complete_day, every_command};
use life_core::layout::on_us_layout;
use opentui::prelude::*;

impl Ui {
    pub(super) fn steer_capture(&self, key: &KeyEvent) -> bool {
        let list = &self.0.capture.list;
        let has_choice = list.with(|list| !list.is_empty());
        match () {
            () if key.matches("escape") || key.matches("ctrl+c") => self.leave_capture(),
            () if self.speaks_with(key) => {}
            () if key.matches("ctrl+k") && self.capture_text().is_empty() => self.open_finder(),
            () if key.matches("up") && !has_choice && self.bring_back_the_left_one() => {}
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
            let mut commands = every_command();
            if self.0.screen.with(|screen| screen.is_on_projects() && screen.project().is_some()) {
                commands.suggestions.sort_by_key(|command| !starts_a_kept_note(&command.text));
            }
            self.offer(commands);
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
            self.0.screen.with(|screen| {
                let (today, known) = (screen.data.today.day, &screen.data.known);
                let is_read_here = screen.is_on_health() && !screen.is_focused;
                match is_read_here && meant_for_the_body(text.trim_end(), today, known).is_some() {
                    true => Completion::default(),
                    false => complete(text, today, known),
                }
            })
        } else {
            Completion::default()
        };
        self.offer(completion);
    }

    fn offer(&self, completion: Completion) {
        let is_showing_more = completion.is_empty() && self.has_more_to_show();
        self.0.capture.list.update(|list| list.show(completion));
        self.0.capture.window.update(|window| {
            window.is_showing_more = is_showing_more;
            window.is_taking = false;
        });
        self.place_windows();
        self.show_ghost();
    }

    fn step_suggestion(&self, by: isize) {
        self.0.capture.list.update(|list| list.step(by));
        let is_taking = self.0.capture.list.with(SuggestionList::is_chosen);
        self.0.capture.window.update(|window| window.is_taking = is_taking);
        self.show_ghost();
    }

    pub(super) fn turn_suggestions(&self, by: isize, height: usize) {
        self.0.capture.list.update(|list| list.turn(by, height));
        self.show_ghost();
    }

    pub(super) fn keep_the_left_one(&self) {
        let text = self.capture_text();
        let is_own = text.trim() != self.0.typed_for_you.borrow().trim();
        if is_own && !text.trim().is_empty() && *self.0.typing.borrow() == Typing::New {
            if self.0.is_left_line_spoken.get() {
                self.keep_beside_the_left_one(&text);
            } else {
                *self.0.left_line.borrow_mut() = text;
                self.0.is_left_line_told.set(false);
            }
        }
    }

    pub(super) fn keep_beside_the_left_one(&self, words: &str) {
        let mut left = self.0.left_line.borrow_mut();
        if !left.is_empty() && !left.ends_with(' ') {
            left.push(' ');
        }
        left.push_str(words);
        self.0.is_left_line_spoken.set(true);
        self.0.is_left_line_told.set(false);
    }

    pub(super) fn hint_about_the_left_one(&self, text: &str) -> Option<String> {
        let left = self.0.left_line.borrow();
        let is_asked = text.is_empty() && *self.0.typing.borrow() == Typing::New && !left.is_empty();
        (is_asked && self.0.is_telling_left_line.get()).then(|| format!("Up brings back: {left}"))
    }

    fn bring_back_the_left_one(&self) -> bool {
        let is_asked = self.capture_text().is_empty() && *self.0.typing.borrow() == Typing::New;
        let left = if is_asked { self.0.left_line.take() } else { String::new() };
        if !left.is_empty() {
            self.0.is_left_line_spoken.set(false);
            self.0.capture.input.set_value(&left);
            self.show_preview(&left);
            self.suggest(&left);
        }
        !left.is_empty()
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
