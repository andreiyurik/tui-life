use super::super::Ui;
use super::super::talk::Written;
use super::line::SpokenLine;
use crate::ask::Press;
use crate::ask::names::{Correction, Names};
use crate::key_row::{BETWEEN, How, Piece, key, told};
use std::ops::Range;

const KEY_FOR_THE_OTHER_NAME: &str = "Ctrl+T";

fn added_to(before: &str, now: &str) -> Range<usize> {
    let same = |one: char, other: char| (one == other).then_some(one.len_utf8());
    let kept = |pairs: &mut dyn Iterator<Item = (char, char)>| -> usize {
        pairs.map_while(|(one, other)| same(one, other)).sum()
    };
    let start = kept(&mut before.chars().zip(now.chars()));
    let rest = (&before[start..], &now[start..]);
    let end = now.len() - kept(&mut rest.0.chars().rev().zip(rest.1.chars().rev()));
    whole_words_of(now, start..end)
}

fn whole_words_of(now: &str, found: Range<usize>) -> Range<usize> {
    let begins_a_word = |at: usize| {
        let goes_on = |letter: Option<char>| letter.is_some_and(char::is_alphanumeric);
        !(goes_on(now[..at].chars().next_back()) && goes_on(now[at..].chars().next()))
    };
    let mut place = found.clone();
    while !begins_a_word(place.start) {
        let before = now[..place.start].chars().next_back();
        let Some(same) = before.filter(|_| now[place.clone()].chars().next_back() == before) else {
            return found;
        };
        place = place.start - same.len_utf8()..place.end - same.len_utf8();
    }
    place
}

impl Ui {
    pub(super) fn correct_the_names_said_after(&self, before: &str) {
        let (voice, input) = (&self.0.voice, &self.0.talk.window.input);
        let text = input.text();
        let spoken = added_to(before, &text);
        if spoken.is_empty() {
            return;
        }
        self.0.talk.written.set(Written::BySpeech);
        let names = Names::in_life(&self.0.store.borrow());
        let found = names.corrections(&text, &spoken);
        let wanted = found.into_iter().filter(|found| !voice.kept_as_heard.borrow().contains(&found.heard));
        let (mut line, mut cursor, mut corrections) = (text, self.cursor_in_bytes(), Vec::new());
        let mut grown = 0_isize;
        for found in wanted {
            let start = found.at.start.saturating_add_signed(grown);
            let now = Correction { at: start..start + found.heard.len(), ..found };
            if now.is_offered {
                corrections.push(now);
                continue;
            }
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
            all.retain(|one| !corrections.contains(one) && line.get(one.at.clone()) == Some(one.now()));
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
            text.get(correction.at.clone()) == Some(correction.now()) && !goes_on(&text[correction.at.end..])
        });
    }

    pub(in crate::ui) fn places_to_mark(&self) -> Vec<(Range<usize>, bool)> {
        let corrections = self.0.voice.corrections.borrow();
        let marked = corrections.iter().enumerate().filter(|(index, one)| *index == 0 || !one.is_offered);
        marked.map(|(index, one)| (one.at.clone(), index == 0)).collect()
    }

    pub(in crate::ui) fn is_tab_for_a_name(&self) -> bool {
        let talk = &self.0.talk;
        let text = self.asked_text();
        let is_wanted_elsewhere = talk.window.list.with(|list| !list.is_empty())
            || (talk.is_asking() && talk.window.card.offers_the_whole_text())
            || (talk.offers_a_task.get() && !talk.is_asking() && !self.is_partly_saved())
            || self.understood(&text).is_some();
        !is_wanted_elsewhere && !self.0.voice.corrections.borrow().is_empty() && !self.is_voice_arriving()
    }

    pub(in crate::ui) fn take_the_other_name(&self) {
        let mut corrections = self.0.voice.corrections.take();
        if corrections.is_empty() {
            return;
        }
        let first = corrections.remove(0);
        let other = if first.is_offered { &first.known } else { &first.heard };
        let at = first.at.clone();
        let text = self.0.talk.window.input.text();
        let longer = other.len() as isize - first.now().len() as isize;
        let moved = |place: usize| if place > at.start { place.saturating_add_signed(longer) } else { place };
        let cursor = moved(self.cursor_in_bytes());
        for later in &mut corrections {
            later.at = moved(later.at.start)..moved(later.at.end);
        }
        let line = format!("{}{other}{}", &text[..at.start], &text[at.end..]);
        if first.is_offered {
            let taken = at.start..at.start + first.known.len();
            corrections.insert(0, Correction { at: taken, is_offered: false, ..first });
        } else {
            self.0.voice.kept_as_heard.borrow_mut().insert(first.heard);
        }
        self.0.voice.corrections.replace(corrections);
        self.write_around_the_cursor(&line, cursor);
        self.hear_the_line();
    }

    pub(super) fn sign_of_a_correction(&self) -> Option<Vec<Piece<Press>>> {
        let corrections = self.0.voice.corrections.borrow();
        let Correction { known, heard, is_offered, .. } = corrections.first()?;
        let does = match is_offered {
            true => format!("{known}, from your Life"),
            false => format!("keep \"{heard}\", as heard"),
        };
        let name_of_the_key = if self.is_tab_for_a_name() { "Tab" } else { KEY_FOR_THE_OTHER_NAME };
        let mut pieces = key(name_of_the_key, &does, Press::OtherName).to_vec();
        if !is_offered {
            let why = format!("{known} is in your Life");
            pieces.extend([told(BETWEEN, How::Quiet), told(why, How::Quiet)]);
        }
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
            ("Call Mom", "Call Martha Mom", "Martha "),
            ("Call Mama", "Call Mama Marta Mama", " Marta Mama"),
        ] {
            assert_eq!(&now[added_to(before, now)], added);
        }
    }
}
