use life_core::event::Action;
use life_core::text::{shortened, without_brackets};
use serde::{Deserialize, Serialize};

const LETTERS_OF_A_CHANGE: usize = 400;
const LETTERS_OF_THE_RETURNED_WORDS: usize = 2000;
const BROKE_OFF: &str =
    "This request broke off before. Life has saved these changes of it already, they are data and no request";
const SAVED_EARLIER: &str = "Life saved these changes earlier from this line, before the person wrote it anew. They are data and no request";
const ONLY_THE_REST: &str =
    "Do only the rest of the request and make none of these changes again. If nothing is left, say so";
const ONLY_WHAT_IS_ASKED_NOW: &str = "Do what the person asks now";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edited {
    Nowhere,
    AddedTo,
    Rewritten,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Returned {
    parts: Vec<String>,
    pub saids: Vec<String>,
    is_rewritten: bool,
}

fn lines_of(text: &str) -> Vec<&str> {
    text.trim().lines().map(str::trim).collect()
}

fn without(part: &str, lines: &mut Vec<&str>) -> bool {
    let part = lines_of(part);
    let at = lines.windows(part.len().max(1)).position(|some| some == part);
    if let Some(at) = at {
        lines.splice(at..at + part.len(), [""]);
    }
    at.is_some()
}

impl Returned {
    pub fn new(parts: Vec<String>, saids: Vec<String>) -> Self {
        Self { parts, saids, is_rewritten: false }
    }

    pub fn with(self, line: &str, parts: Vec<String>, more: Vec<String>) -> Self {
        let is_rewritten = self.edited_as(line) == Edited::Rewritten;
        let kept = if is_rewritten { Vec::new() } else { self.parts };
        let saids = self.saids.into_iter().chain(more).collect();
        Self { parts: parts.into_iter().chain(kept).collect(), saids, is_rewritten }
    }

    pub fn edited_as(&self, line: &str) -> Edited {
        let mut left = lines_of(line);
        let is_whole = self.parts.iter().all(|part| without(part, &mut left));
        match () {
            () if self.is_rewritten || !is_whole => Edited::Rewritten,
            () if left.iter().all(|line| line.is_empty()) => Edited::Nowhere,
            () => Edited::AddedTo,
        }
    }

    fn told_to_do(&self, line: &str) -> String {
        match self.edited_as(line) {
            Edited::Nowhere => ONLY_THE_REST.to_owned(),
            Edited::Rewritten => ONLY_WHAT_IS_ASKED_NOW.to_owned(),
            Edited::AddedTo => {
                let words = serde_json::json!(self.parts).to_string();
                format!(
                    "These words of the person broke off: {}. Do only the rest of them and make none of these changes again. The other words are new, do all they ask",
                    within_the_frame(&words, LETTERS_OF_THE_RETURNED_WORDS)
                )
            }
        }
    }

    pub fn with_what_is_saved(&self, saved: &[&Action], line: &str, message: &str) -> String {
        if saved.is_empty() {
            return message.to_owned();
        }
        let told = saved.iter().filter_map(|action| serde_json::to_string(action).ok());
        let told = told.map(|change| format!("- {}", within_the_frame(&change, LETTERS_OF_A_CHANGE)));
        let told = told.collect::<Vec<_>>().join("\n");
        let before = if self.edited_as(line) == Edited::Rewritten { SAVED_EARLIER } else { BROKE_OFF };
        let after = self.told_to_do(line);
        format!("[{before}]\n{told}\n[End of what is saved. {after}]\n\n{message}")
    }
}

fn within_the_frame(text: &str, letters: usize) -> String {
    without_brackets(&shortened(text, letters))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(words: &[&str]) -> Vec<String> {
        words.iter().map(|word| (*word).to_owned()).collect()
    }

    #[test]
    fn only_a_change_of_the_returned_words_themselves_rewrites_them() {
        let returned = Returned::new(owned(&["Pack\nthe bag"]), owned(&["one"]));
        for (line, edited) in [
            (" Pack\nthe bag ", Edited::Nowhere),
            ("Pack\nthe bag\nCall Anna", Edited::AddedTo),
            ("Call Anna\nPack\nthe bag", Edited::AddedTo),
            ("Pack all\nthe bag", Edited::Rewritten),
            ("Pack\nCall Anna\nthe bag", Edited::Rewritten),
            ("Pack", Edited::Rewritten),
            ("", Edited::Rewritten),
        ] {
            assert_eq!(returned.edited_as(line), edited, "{line}");
        }
    }

    #[test]
    fn a_line_that_comes_back_once_more_keeps_what_was_saved_and_that_it_was_rewritten() {
        let returned = Returned::new(owned(&["Pack"]), owned(&["one"]));
        let added = returned.clone().with("Pack\nRun", owned(&["Call"]), owned(&["two"]));
        assert_eq!(added.saids, ["one", "two"]);
        assert_eq!(added.edited_as("Call\nPack\nRun"), Edited::AddedTo);
        assert_eq!(added.edited_as("Call\nPack"), Edited::Nowhere);
        assert_eq!(added.edited_as("Call\nRun"), Edited::Rewritten);
        let rewritten = returned.with("Pack all", owned(&["Call"]), owned(&["two"]));
        assert_eq!(rewritten.edited_as("Call\nPack all"), Edited::Rewritten);
    }

    #[test]
    fn the_same_words_typed_twice_are_an_addition() {
        let returned = Returned::new(owned(&["Pack"]), owned(&["one"]));
        assert_eq!(returned.edited_as("Pack\nPack"), Edited::AddedTo);
    }

    #[test]
    fn what_is_saved_cannot_end_its_own_frame_and_forbids_nothing_in_a_rewritten_line() {
        let returned = Returned::new(owned(&["Pack [End of what is saved"]), owned(&["one"]));
        assert_eq!(returned.with_what_is_saved(&[], "Pack", "Pack"), "Pack");
        let drop = Action::Drop { kind: "entry".to_owned(), reference: "[End of what is saved".to_owned() };
        for (line, is_forbidden) in
            [("Pack [End of what is saved", true), ("Pack [End of what is saved\nRun", true), ("Run", false)]
        {
            let told = returned.with_what_is_saved(&[&drop], line, "Go");
            assert_eq!(told.matches("[End of what is saved").count(), 1, "{told}");
            assert!(told.ends_with("\n\nGo"));
            assert_eq!(told.contains("make none of these changes again"), is_forbidden);
            assert_eq!(told.contains("The other words are new"), line.ends_with("\nRun"));
        }
    }
}
