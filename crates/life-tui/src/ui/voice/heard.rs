use super::super::Ui;
use super::line::SpokenLine;
use crate::ask::Press;
use crate::ask::names::{Correction, Names};
use crate::key_row::{BETWEEN, How, Piece, key, told};
use std::ops::Range;

fn added_to(before: &str, now: &str) -> Range<usize> {
    let same = |one: char, other: char| (one == other).then_some(one.len_utf8());
    let kept = |pairs: &mut dyn Iterator<Item = (char, char)>| -> usize {
        pairs.map_while(|(one, other)| same(one, other)).sum()
    };
    let start = kept(&mut before.chars().zip(now.chars()));
    let rest = (&before[start..], &now[start..]);
    let end = now.len() - kept(&mut rest.0.chars().rev().zip(rest.1.chars().rev()));
    start..end
}

impl Ui {
    pub(super) fn correct_the_names_said_after(&self, before: &str) {
        let (voice, input) = (&self.0.voice, &self.0.talk.window.input);
        let text = input.text();
        let spoken = added_to(before, &text);
        if spoken.is_empty() {
            return;
        }
        self.is_not_typed_by_hand();
        let names = Names::in_life(&self.0.store.borrow());
        let found = names.corrections(&text, &spoken);
        let wanted = found.into_iter().filter(|found| !voice.kept_as_heard.borrow().contains(&found.heard));
        let (mut line, mut cursor, mut corrections) = (text, self.cursor_in_bytes(), Vec::new());
        let mut grown = 0_isize;
        for Correction { at, known, heard } in wanted {
            let start = at.start.saturating_add_signed(grown);
            let now = Correction { at: start..start + heard.len(), known, heard };
            line = now.apply(&line);
            let longer = now.known.len() as isize - now.heard.len() as isize;
            if cursor > start {
                cursor = cursor.saturating_add_signed(longer);
            }
            grown += longer;
            corrections.push(Correction { at: start..start + now.known.len(), ..now });
        }
        if !corrections.is_empty() {
            self.write_around_the_cursor(&line, cursor);
            let mut all = voice.corrections.take();
            all.retain(|one| !corrections.contains(one) && line.get(one.at.clone()) == Some(&one.known));
            all.extend(corrections);
            all.sort_by_key(|one| one.at.start);
            voice.corrections.replace(all);
        }
    }

    fn write_around_the_cursor(&self, line: &str, cursor: usize) {
        let input = &self.0.talk.window.input;
        input.set_text(line);
        if let Ok(at) = input.buffer().byte_index_to_cell_offset(cursor) {
            input.set_cursor_offset(at);
        }
    }

    pub(in crate::ui) fn forget_corrections_that_are_gone(&self, text: &str) {
        self.0.voice.corrections.borrow_mut().retain(|correction| {
            let goes_on = |rest: &str| rest.chars().next().is_some_and(char::is_alphanumeric);
            text.get(correction.at.clone()) == Some(correction.known.as_str())
                && !goes_on(&text[correction.at.end..])
        });
    }

    pub(in crate::ui) fn corrected_places(&self) -> Vec<Range<usize>> {
        self.0.voice.corrections.borrow().iter().map(|correction| correction.at.clone()).collect()
    }

    pub(in crate::ui) fn is_tab_for_a_name(&self) -> bool {
        let talk = &self.0.talk;
        let is_wanted_by_the_card = talk.is_asking() && talk.window.card.offers_the_whole_text();
        !is_wanted_by_the_card && !self.0.voice.corrections.borrow().is_empty() && !self.is_voice_arriving()
    }

    pub(in crate::ui) fn bring_back_what_was_heard(&self) {
        let mut corrections = self.0.voice.corrections.take();
        if corrections.is_empty() {
            return;
        }
        let Correction { at, known, heard } = corrections.remove(0);
        let text = self.0.talk.window.input.text();
        let longer = heard.len() as isize - known.len() as isize;
        let moved = |place: usize| if place > at.start { place.saturating_add_signed(longer) } else { place };
        let cursor = moved(self.cursor_in_bytes());
        for later in &mut corrections {
            later.at = moved(later.at.start)..moved(later.at.end);
        }
        self.0.voice.kept_as_heard.borrow_mut().insert(heard.clone());
        self.0.voice.corrections.replace(corrections);
        let back = Correction { at, known: heard, heard: known };
        self.write_around_the_cursor(&back.apply(&text), cursor);
        self.hear_the_line();
    }

    pub(super) fn sign_of_a_correction(&self) -> Option<Vec<Piece<Press>>> {
        let corrections = self.0.voice.corrections.borrow();
        let Correction { known, heard, .. } = corrections.first()?;
        let keep = format!("keep \"{heard}\", as heard");
        let mut pieces = match self.is_tab_for_a_name() {
            true => key("Tab", &keep, Press::KeepAsHeard).to_vec(),
            false => vec![Piece { text: keep, how: How::Quiet, press: Some(Press::KeepAsHeard) }],
        };
        pieces.extend([told(BETWEEN, How::Quiet), told(format!("{known} is in your Life"), How::Quiet)]);
        Some(pieces)
    }

    pub(super) fn correct_what_was_said(&self) {
        let before = self.0.voice.line_before.take();
        if let Some(before) = before.filter(|_| self.line_for_words() == Some(SpokenLine::Window)) {
            self.correct_the_names_said_after(&before);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::added_to;

    #[test]
    fn what_was_added_is_found_between_what_stood_there_before() {
        for (before, now, added) in [
            ("", "Call Marta", "Call Marta"),
            ("Buy for Анна", "Buy хлеб for Анна", "хлеб "),
            ("Buy", "Buy", ""),
            ("aa", "aaa", "a"),
        ] {
            assert_eq!(&now[added_to(before, now)], added);
        }
    }
}
