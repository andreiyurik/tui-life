use super::Typing;
use super::Ui;
use crate::pages::review::{answer_field, show_question};
use crate::screen::Screen;
use crate::theme::Palette;
use crate::weeks::Answering;
use life_core::event::Value;
use life_core::{Change, fields};
use opentui::prelude::*;

const NAMES: [&str; 3] = ["went_well", "change", "focus"];

pub(super) struct Answerer {
    pub(super) text: Textarea,
}

impl Answerer {
    pub fn new(app: &App) -> Self {
        let text = Textarea::new(app).wrap(WrapMode::Word).absolute().visible(false);
        app.root().add(&text);
        Self { text }
    }

    pub fn apply_palette(&self, palette: Palette) {
        let paper = palette.selection;
        self.text
            .focused_colors(palette.bright.legible_on(paper, 4.5).color(), paper.color())
            .cursor_color(palette.accent.color())
            .placeholder_color(palette.muted.legible_on(paper, 4.5).color());
    }
}

impl Ui {
    pub(super) fn listen_to_answerer(&self) {
        let text = &self.0.answerer.text;
        let ui = self.clone();
        text.on_key(move |cx, key| {
            match () {
                () if key.matches("escape") || key.matches("ctrl+c") => ui.close_answerer(),
                () if key.matches("return") || key.matches("tab") => ui.enter_answer(true),
                () if key.matches("shift+tab") => ui.enter_answer(false),
                () => return,
            }
            cx.stop_propagation();
            cx.prevent_default();
        });
        let ui = self.clone();
        text.on_change(move |_, text| {
            ui.0.screen.update(|screen| {
                screen.writing_hint = None;
                if let Some(answering) = &mut screen.review.answering {
                    text.clone_into(&mut answering.text);
                }
            });
            ui.place_answerer();
        });
        let ui = self.clone();
        text.on_focus(move |_, has_focus| {
            if !has_focus && !ui.0.answerer.text.is_focused() {
                ui.finish_answer();
            }
        });
    }

    fn answering(&self) -> Option<Answering> {
        self.0.screen.with(|screen| screen.review.answering.clone())
    }

    pub(super) fn write_answer(&self, question: usize) {
        self.forget_half_a_command();
        let text = self.0.screen.update(|screen| {
            let review = screen.shown_review();
            let text = Screen::answers_of(&review)[question].unwrap_or_default().to_owned();
            screen.message = None;
            screen.review.question = Some(question);
            screen.review.answering = Some(Answering { week: review.week, question, text: text.clone() });
            text
        });
        *self.0.typing.borrow_mut() = Typing::Answering;
        let field = &self.0.answerer.text;
        field.set_text(&text);
        field.perform(EditorAction::BufferEnd).visible(true).focus();
        self.place_answerer();
    }

    pub(super) fn close_answerer(&self) {
        if self.answering().is_none() {
            return;
        }
        self.0.screen.update(|screen| {
            screen.review.answering = None;
            screen.writing_hint = None;
        });
        *self.0.typing.borrow_mut() = Typing::Nothing;
        self.0.app.blur();
        self.0.answerer.text.visible(false);
    }

    fn answer_changed(&self) -> Option<String> {
        let Answering { week, question, text } = self.answering()?;
        let typed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let is_the_same = self.0.screen.with(|screen| {
            let review = screen.data.review_of(week);
            Screen::answers_of(&review)[question].unwrap_or_default() == typed
        });
        (!is_the_same).then_some(typed)
    }

    pub(super) fn is_the_answer_changed(&self) -> bool {
        self.answer_changed().is_some()
    }

    fn save_answer(&self) -> Option<bool> {
        let Answering { week, question, .. } = self.answering()?;
        let Some(typed) = self.answer_changed() else { return Some(false) };
        let value = if typed.is_empty() { Value::Null } else { Value::from(typed) };
        let mut answer = fields! { "week": week };
        answer.insert(NAMES[question].to_owned(), value);
        self.commit(vec![Change::set("review", week.to_string(), answer)])?;
        Some(true)
    }

    pub(super) fn finish_answer(&self) {
        if self.save_answer() == Some(true) {
            self.say("Saved the answer. Press u to undo");
        }
        self.close_answerer();
    }

    fn enter_answer(&self, is_forward: bool) {
        let Some(Answering { question, .. }) = self.answering() else { return };
        let Some(is_saved) = self.save_answer() else { return };
        let next = if is_forward { question + 1 } else { question.wrapping_sub(1) };
        if next < NAMES.len() {
            self.write_answer(next);
            return;
        }
        self.close_answerer();
        let is_written = self.0.screen.with(|screen| screen.shown_review().note.is_some());
        if is_forward && (is_saved || is_written) {
            self.say("Saved the review. Press u to undo the last answer");
        }
    }

    pub(super) fn place_answerer(&self) {
        let body = self.body();
        let field = self.0.screen.with(|screen| answer_field(screen, body, &|text| self.width_of(text)));
        if let Some(field) = field {
            let at = |value: i32| value.max(0) as u32;
            let text = &self.0.answerer.text;
            text.width(at(field.width)).height(at(field.height.max(1)));
            text.position(Edge::Left, at(field.x)).position(Edge::Top, at(field.y));
        }
    }

    pub(super) fn bring_question(&self, question: usize) {
        let body = self.body();
        self.0.screen.update(|screen| show_question(screen, body, &|text| self.width_of(text), question));
    }
}
