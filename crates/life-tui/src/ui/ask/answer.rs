use super::Ui;

const YES: [&str; 6] = ["yes", "y", "ok", "okay", "да", "ок"];
const NO: [&str; 2] = ["no", "нет"];
const ONLY_TYPED: &str = "Spoken or pasted words do not answer. Enter on the empty line does";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answered {
    Yes,
    No,
    WithoutAHand,
}

fn answer_in(text: &str) -> Option<Answered> {
    let text = text.trim();
    let word = text.strip_suffix('.').unwrap_or(text).to_lowercase();
    match word.as_str() {
        word if YES.contains(&word) => Some(Answered::Yes),
        word if NO.contains(&word) => Some(Answered::No),
        _ => None,
    }
}

impl Ui {
    pub(super) fn answered_in_the_line(&self, text: &str) -> Option<Answered> {
        let talk = &self.0.talk;
        let answer = answer_in(text).filter(|_| talk.is_asking())?;
        Some(if talk.is_typed_by_hand.get() { answer } else { Answered::WithoutAHand })
    }

    pub(in crate::ui) fn is_not_typed_by_hand(&self) {
        self.0.talk.is_typed_by_hand.set(false);
    }

    pub(super) fn forget_what_was_told_of_an_older_line(&self) {
        let is_just_emptied = self.asked_text().is_empty() && self.is_told_beside_the_line(ONLY_TYPED);
        if !is_just_emptied {
            self.forget_what_the_voice_told();
        }
    }

    pub(super) fn answer_with_the_line(&self, answer: Answered) {
        let talk = &self.0.talk;
        match answer {
            Answered::Yes => {
                let waited = talk.cards();
                self.agree();
                if talk.cards() < waited {
                    self.write_in_the_line("");
                } else {
                    self.show_hints();
                }
            }
            Answered::No => {
                self.write_in_the_line("");
                self.refuse("");
            }
            Answered::WithoutAHand => {
                self.write_in_the_line("");
                talk.window.card.begin_to_read_again();
                self.tell_beside_the_line(ONLY_TYPED);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bare_yes_or_no_is_an_answer() {
        for yes in ["yes", "Y", " ok. ", "Да", "ОК.", "да."] {
            assert_eq!(answer_in(yes), Some(Answered::Yes), "{yes}");
        }
        for no in ["no", "No.", "НЕТ"] {
            assert_eq!(answer_in(no), Some(Answered::No), "{no}");
        }
        for other in ["", ".", "yes, but 13.50", "да нет", "yes?", "yes..", "not", "n"] {
            assert_eq!(answer_in(other), None, "{other}");
        }
    }
}
