use super::super::Ui;
use crate::ui::Typing;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::ui) enum SpokenLine {
    Window,
    Add,
}

impl Ui {
    pub(super) fn line_for_words(&self) -> Option<SpokenLine> {
        if self.0.talk.is_open.get() {
            return Some(SpokenLine::Window);
        }
        self.0.typing.borrow().is_a_line().then_some(SpokenLine::Add)
    }

    pub(super) fn line_to_speak_into(&self) -> Option<SpokenLine> {
        let is_new = *self.0.typing.borrow() == Typing::New;
        self.line_for_words().filter(|line| *line == SpokenLine::Window || is_new)
    }

    pub(super) fn text_of(&self, line: SpokenLine) -> String {
        match line {
            SpokenLine::Window => self.0.talk.window.input.text(),
            SpokenLine::Add => self.capture_text(),
        }
    }

    fn cursor_of(&self, line: SpokenLine, text: &str) -> usize {
        let at = match line {
            SpokenLine::Window => return self.cursor_in_bytes(),
            SpokenLine::Add => &self.0.capture.input,
        };
        at.buffer().cell_offset_to_byte_index(at.cursor_offset()).unwrap_or(text.len())
    }

    pub(super) fn insert_into(&self, line: SpokenLine, words: &str) {
        match line {
            SpokenLine::Window => {
                if !words.trim().is_empty() {
                    self.is_not_typed_by_hand();
                }
                self.0.talk.window.input.insert(words);
            }
            SpokenLine::Add => {
                self.0.capture.input.insert(words);
            }
        }
    }

    pub(super) fn add_spoken(&self, line: SpokenLine, words: &str) {
        let text = self.text_of(line);
        let (before, after) = text.split_at(self.cursor_of(line, &text));
        let gap = |is_needed: bool| if is_needed { " " } else { "" };
        let follows = gap(before.chars().next_back().is_some_and(|last| !last.is_whitespace()));
        let goes_on = gap(after.chars().next().is_some_and(char::is_alphanumeric));
        self.insert_into(line, &format!("{follows}{words}{goes_on}"));
    }

    pub(super) fn part_from_the_word_before(&self, first: char) {
        let voice = &self.0.voice;
        let is_hand_possible = voice.phase.get() == crate::voxtype::Phase::Listening;
        if is_hand_possible || !voice.needs_a_gap.take() || !first.is_alphanumeric() {
            return;
        }
        let Some(line) = self.line_for_words() else { return };
        let text = self.text_of(line);
        let before = &text[..self.cursor_of(line, &text)];
        if before.chars().next_back().is_some_and(char::is_alphanumeric) {
            self.insert_into(line, " ");
        }
    }

    pub(in crate::ui) fn is_refused_as_pasted(&self, pasted: &str) -> bool {
        self.look_before_a_key_acts();
        if !self.is_voice_arriving() {
            return false;
        }
        let is_thrown_away = self.0.voice.thrown_away.get().is_some();
        if let Some(first) = pasted.chars().next().filter(|_| !is_thrown_away) {
            self.part_from_the_word_before(first);
        }
        is_thrown_away
    }
}
