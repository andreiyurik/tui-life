use super::super::Ui;
use opentui::prelude::*;
use std::time::{Duration, Instant};

const FROM_THE_KEY_TO_THE_SIGNAL: Duration = Duration::from_millis(500);

#[derive(Clone, Copy)]
pub(super) struct LastMove {
    key: KeyCode,
    at: Instant,
    from: u32,
}

enum Field {
    Line(Input),
    Text(Textarea),
}

impl Field {
    fn has_focus(&self) -> bool {
        match self {
            Self::Line(line) => line.is_focused(),
            Self::Text(text) => text.is_focused(),
        }
    }

    fn cursor(&self) -> u32 {
        match self {
            Self::Line(line) => line.cursor_offset(),
            Self::Text(text) => text.cursor_offset(),
        }
    }

    fn put_cursor(&self, at: u32) {
        match self {
            Self::Line(line) => {
                line.set_cursor_offset(at);
            }
            Self::Text(text) => {
                text.set_cursor_offset(at);
            }
        }
    }
}

pub(super) fn moves_the_cursor(key: &KeyEvent) -> bool {
    match key.code {
        KeyCode::Left
        | KeyCode::Right
        | KeyCode::Up
        | KeyCode::Down
        | KeyCode::Home
        | KeyCode::End
        | KeyCode::PageUp
        | KeyCode::PageDown => true,
        KeyCode::Char(letter) => key.modifiers.contains(Modifiers::CTRL) && "abef".contains(letter),
        _ => false,
    }
}

impl Ui {
    fn field_in_use(&self) -> Option<Field> {
        let inner = &self.0;
        let lines = [
            &inner.capture.input,
            &inner.writer.line,
            &inner.measurer.line,
            &inner.midwife.line,
            &inner.finder.input,
            &inner.chooser.input,
            &inner.overlay.input,
        ];
        let texts = [&inner.chat.panel.input, &inner.writer.text, &inner.answerer.text];
        let lines = lines.into_iter().map(|line| Field::Line(line.clone()));
        lines.chain(texts.into_iter().map(|text| Field::Text(text.clone()))).find(Field::has_focus)
    }

    pub(super) fn note_the_cursor_before(&self, key: &KeyEvent) {
        let (last, now) = (&self.0.voice.last_move, self.0.app.now());
        let before = last.take();
        if !moves_the_cursor(key) || self.0.voice.voxtype.is_none() {
            return;
        }
        let is_held = |before: &LastMove| before.key == key.code && before.is_recent(now);
        let from = before.filter(is_held).map(|before| before.from);
        let from = from.or_else(|| self.field_in_use().map(|field| field.cursor()));
        last.set(from.map(|from| LastMove { key: key.code, at: now, from }));
    }

    pub(super) fn put_the_cursor_back(&self) {
        let moved = self.0.voice.last_move.take().filter(|moved| moved.is_recent(self.0.app.now()));
        if let Some((moved, field)) = moved.zip(self.field_in_use()) {
            field.put_cursor(moved.from);
        }
    }
}

impl LastMove {
    fn is_recent(&self, now: Instant) -> bool {
        now.duration_since(self.at) < FROM_THE_KEY_TO_THE_SIGNAL
    }
}
