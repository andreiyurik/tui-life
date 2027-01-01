use life_agent::talk::queue::Mentioned;
use life_core::complete::{Completion, Suggestion};
use life_core::exchange::Found;
use life_core::text::{one_line, shortened};
use std::ops::Range;

pub const MARK: char = '@';
const MOST_LETTERS: usize = 60;
const MOST_WORDS_LOOKED_FOR: usize = 5;

#[derive(Debug, Default)]
pub struct Mentions {
    known: Vec<Mentioned>,
    offered: Vec<Mentioned>,
}

pub fn typed_after_the_mark(text: &str, cursor: usize) -> Option<(usize, &str)> {
    let before = text.get(..cursor)?;
    let at = before.rfind(MARK)?;
    let begins = before[..at].chars().next_back().is_none_or(char::is_whitespace);
    let words = &before[at + MARK.len_utf8()..];
    let is_short = words.split_whitespace().count() <= MOST_WORDS_LOOKED_FOR && !words.contains('\n');
    (begins && is_short && !words.starts_with(' ')).then_some((at, words))
}

impl Mentions {
    pub fn offer(&mut self, start: usize, found: &[Found]) -> Completion {
        self.offered = found
            .iter()
            .map(|found| Mentioned {
                shown: format!("{MARK}{}", shortened(&one_line(&found.title), MOST_LETTERS)),
                kind: found.kind.to_owned(),
                reference: found.reference.clone(),
            })
            .collect();
        let suggestions = self.offered.iter().zip(found).map(|(mention, found)| {
            let state = found.state.map(|state| format!(", {state}")).unwrap_or_default();
            let place = if found.place.is_empty() { String::new() } else { format!("   {}", found.place) };
            Suggestion { text: mention.shown.clone(), about: format!("{}{state}{place}", found.sort) }
        });
        Completion { start, suggestions: suggestions.collect() }
    }

    pub fn choose(&mut self, at: usize) -> Option<String> {
        let chosen = self.offered.get(at)?.clone();
        self.remember(vec![chosen.clone()]);
        Some(chosen.shown)
    }

    pub fn remember(&mut self, mentioned: Vec<Mentioned>) {
        self.known.retain(|known| mentioned.iter().all(|new| new.shown != known.shown));
        self.known.extend(mentioned);
        self.known.sort_by_key(|known| std::cmp::Reverse(known.shown.len()));
    }

    pub fn in_text(&self, text: &str) -> Vec<Mentioned> {
        self.places(text).into_iter().map(|(_, mention)| mention.clone()).collect()
    }

    fn places(&self, text: &str) -> Vec<(Range<usize>, &Mentioned)> {
        let mut places = Vec::new();
        let mut from = 0;
        while let Some(at) = text[from..].find(MARK).map(|at| from + at) {
            let begins = text[..at].chars().next_back().is_none_or(char::is_whitespace);
            let ends = |rest: &str| !rest.chars().next().is_some_and(char::is_alphanumeric);
            let here = self
                .known
                .iter()
                .find(|known| begins && text[at..].strip_prefix(known.shown.as_str()).is_some_and(ends));
            from = at + here.map_or(MARK.len_utf8(), |known| known.shown.len());
            places.extend(here.map(|known| (at..from, known)));
        }
        places
    }

    pub fn ranges(&self, text: &str) -> Vec<Range<usize>> {
        self.places(text).into_iter().map(|(range, _)| range).collect()
    }

    pub fn told(&self, text: &str) -> String {
        let (mut told, mut from) = (String::new(), 0);
        for (range, mention) in self.places(text) {
            told.push_str(&text[from..range.end]);
            told.push_str(&format!(" ({}, ref {})", mention.kind, mention.reference));
            from = range.end;
        }
        told + &text[from..]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(names: &[(&str, &'static str, &str)]) -> Mentions {
        let mut mentions = Mentions::default();
        for (shown, kind, reference) in names {
            mentions.offered = vec![Mentioned {
                shown: (*shown).to_owned(),
                kind: kind.to_string(),
                reference: (*reference).to_owned(),
            }];
            mentions.choose(0);
        }
        mentions
    }

    #[test]
    fn a_mention_is_told_with_its_kind_and_ref_and_breaks_when_it_is_edited() {
        let mentions = with(&[("@Japan", "goal", "japan"), ("@Japan trip", "entry", "trip")]);
        for (text, told) in [
            ("Plan @Japan.", "Plan @Japan (goal, ref japan)."),
            ("@Japan trip or @Japan", "@Japan trip (entry, ref trip) or @Japan (goal, ref japan)"),
            ("Plan @Japn", "Plan @Japn"),
            ("Plan @Japanese food", "Plan @Japanese food"),
            ("me@Japan", "me@Japan"),
            ("Поездка @Japan и @", "Поездка @Japan (goal, ref japan) и @"),
        ] {
            assert_eq!(mentions.told(text), told);
        }
    }

    #[test]
    fn words_are_looked_for_only_right_after_a_mark_that_begins_a_word() {
        let typed = |text: &'static str| typed_after_the_mark(text, text.len());
        assert_eq!(typed("Plan @jap"), Some((5, "jap")));
        assert_eq!(typed("План @яп"), Some((9, "яп")));
        assert_eq!(typed("@"), Some((0, "")));
        for text in ["", "Plan", "me@jap", "@ jap", "@jap\nnext", "@one two three four five six"] {
            assert_eq!(typed(text), None, "{text}");
        }
        assert_eq!(typed_after_the_mark("Plan @jap now", 9), Some((5, "jap")));
    }
}
