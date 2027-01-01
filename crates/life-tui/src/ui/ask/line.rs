use super::Ui;
use crate::ask::Tone;
use crate::ask::mention::typed_after_the_mark;
use crate::orders;
use life_agent::talk::typed::Draft;
use life_core::complete::Completion;
use life_core::exchange;
use opentui::prelude::*;
use std::time::Duration;

const MOST_THINGS_OFFERED: usize = 8;
const REST_BEFORE_THE_DRAFT_IS_KEPT: Duration = Duration::from_millis(500);

impl Ui {
    pub(in crate::ui) fn hear_the_line(&self) {
        let talk = &self.0.talk;
        let text = talk.window.input.text();
        talk.tip.set(None);
        talk.wants_an_answer.set(false);
        talk.typed.borrow_mut().follow(&text);
        if text.is_empty() {
            talk.is_typed_by_hand.set(true);
        }
        if text.trim().is_empty() {
            self.let_the_returned_line_go();
        }
        self.forget_corrections_that_are_gone(&text);
        self.mark_mentions();
        self.suggest_in_the_window();
        self.show_hints();
        self.tell_what_is_saved_now();
        let turn = talk.turn_of_the_draft.get() + 1;
        talk.turn_of_the_draft.set(turn);
        let ui = self.clone();
        self.0.app.set_timeout(REST_BEFORE_THE_DRAFT_IS_KEPT, move |_| {
            if ui.0.talk.turn_of_the_draft.get() == turn {
                ui.keep_the_line();
            }
        });
    }

    fn line_as_a_draft(&self) -> Draft {
        let talk = &self.0.talk;
        Draft { text: talk.window.input.text(), returned: talk.returned.borrow().clone() }
    }

    pub(in crate::ui) fn keep_the_line(&self) {
        let talk = &self.0.talk;
        talk.turn_of_the_draft.update(|turn| turn + 1);
        let kept = talk.typed.borrow_mut().keep_draft(self.line_as_a_draft());
        if let Err(error) = kept {
            talk.window.tell(&format!("Could not keep what you typed: {error}"), Tone::Problem);
        }
    }

    pub(in crate::ui) fn keep_as_said(&self, text: &str) {
        let kept = self.0.talk.typed.borrow_mut().add(text);
        if let Err(error) = kept {
            self.complain(&format!("Could not keep this line for later: {error}"));
        }
    }

    pub(in crate::ui) fn write_in_the_line(&self, text: &str) {
        self.is_not_typed_by_hand();
        self.0.talk.window.input.set_text(text).perform(EditorAction::BufferEnd);
        self.hear_the_line();
    }

    pub(in crate::ui) fn walk_through_lines(&self, by: isize) -> bool {
        let talk = &self.0.talk;
        let input = &talk.window.input;
        let text = input.text();
        let row = input.cursor().0 as usize;
        let is_at_the_edge = if by < 0 { row == 0 } else { row == text.matches('\n').count() };
        if !is_at_the_edge {
            return false;
        }
        let now = self.line_as_a_draft();
        let line = {
            let mut typed = talk.typed.borrow_mut();
            if by < 0 { typed.earlier(now) } else { typed.later() }
        };
        let is_there = line.is_some();
        if let Some(Draft { text, returned }) = line {
            self.let_the_returned_line_go();
            talk.returned.replace(returned);
            self.write_in_the_line(&text);
        }
        is_there || by < 0
    }

    fn mark_mentions(&self) {
        let talk = &self.0.talk;
        let input = &talk.window.input;
        input.clear_extmarks();
        for range in talk.mentions.borrow().ranges(&input.text()) {
            let cells = [range.start, range.end].map(|at| input.buffer().byte_index_to_cell_offset(at));
            if let [Ok(start), Ok(end)] = cells {
                let style = Style::new().fg(talk.window.color_of_a_mention()).bold();
                input.add_extmark(start..end, ExtmarkOptions::default().atomic().style(style));
            }
        }
        for place in self.corrected_places() {
            let cells = [place.start, place.end].map(|at| input.buffer().byte_index_to_cell_offset(at));
            if let [Ok(start), Ok(end)] = cells {
                let style = Style::new().fg(talk.window.color_of_a_mention()).bold().underline();
                input.add_extmark(start..end, ExtmarkOptions::default().style(style));
            }
        }
    }

    pub(in crate::ui) fn cursor_in_bytes(&self) -> usize {
        let input = &self.0.talk.window.input;
        let at = input.buffer().cell_offset_to_byte_index(input.cursor_offset());
        at.unwrap_or_else(|_| input.text().len())
    }

    fn things_to_mention(&self, text: &str) -> Completion {
        let talk = &self.0.talk;
        let cursor = self.cursor_in_bytes();
        let is_chosen = |at: usize| talk.mentions.borrow().ranges(text).iter().any(|range| range.start == at);
        let typed =
            typed_after_the_mark(text, cursor).filter(|(at, words)| !words.is_empty() && !is_chosen(*at));
        let Some((start, words)) = typed else { return Completion::default() };
        let found = self
            .0
            .screen
            .with(|screen| exchange::find(&self.0.store.borrow(), &screen.data, words, MOST_THINGS_OFFERED));
        talk.mentions.borrow_mut().offer(start, &found.things)
    }

    pub(in crate::ui) fn suggest_in_the_window(&self) {
        let talk = &self.0.talk;
        let text = talk.window.input.text();
        let orders = orders::suggest(&text, talk.models.borrow().as_ref());
        let is_an_order = !orders.is_empty() || text.starts_with('/');
        talk.window.offer(if is_an_order { orders } else { self.things_to_mention(&text) });
        self.place_the_window();
    }

    pub(in crate::ui) fn accept_in_the_window(&self) {
        let talk = &self.0.talk;
        let window = &talk.window;
        let text = window.input.text();
        if text.starts_with('/') {
            if let Some(completed) = window.list.with(|list| list.accepted(&text)) {
                self.write_in_the_line(&completed);
            }
            return;
        }
        let cursor = self.cursor_in_bytes();
        let Some((start, _)) = typed_after_the_mark(&text, cursor) else { return };
        self.is_not_typed_by_hand();
        let Some(chosen) = talk.mentions.borrow_mut().choose(window.list.with(|list| list.at())) else {
            return;
        };
        let rest = &text[cursor..];
        let gap = if rest.starts_with(char::is_whitespace) { "" } else { " " };
        let before = format!("{}{chosen}{gap}", &text[..start]);
        window.input.set_text(format!("{before}{rest}"));
        if let Ok(at) = window.input.buffer().byte_index_to_cell_offset(before.len()) {
            window.input.set_cursor_offset(at);
        }
        self.hear_the_line();
    }

    pub(in crate::ui) fn with_refs(&self, text: &str) -> String {
        self.0.talk.mentions.borrow().told(text)
    }
}
