use life_core::Store;
use life_core::event::Value;
use life_core::schema::KINDS;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::LazyLock;

static COMMON: LazyLock<BTreeSet<&'static str>> =
    LazyLock::new(|| include_str!("common_words.txt").split_whitespace().collect());
const FIELDS_WITH_WORDS: [&str; 6] = ["text", "title", "name", "note", "details", "section"];
const NAMED_BY_ONE_WORD: [&str; 4] = ["account", "goal", "big_goal", "countdown"];
const NOT_WORDS_OF_LIFE: [&str; 2] = ["setting", "measure"];
const ENGLISH_ENDINGS: [&str; 9] = ["s", "es", "d", "ed", "r", "er", "ing", "ly", "y"];
const ENDINGS_OF_VERBS: [&str; 5] = ["ть", "ться", "ти", "чь", "йте"];
const LEAST_LETTERS: usize = 4;
const LETTERS_OF_A_SHORT_WORD: usize = 5;
const LONGEST_REST_OF_A_SHORT_WORD: usize = 1;
const LETTERS_FOR_TWO_MISTAKES: usize = 7;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Correction {
    pub at: Range<usize>,
    pub known: String,
    pub heard: String,
    pub is_offered: bool,
}

impl Correction {
    pub fn now(&self) -> &str {
        if self.is_offered { &self.heard } else { &self.known }
    }

    pub fn apply(&self, text: &str) -> String {
        format!("{}{}{}", &text[..self.at.start], self.known, &text[self.at.end..])
    }
}

#[derive(Debug, Default)]
pub struct Names {
    known: BTreeMap<String, String>,
    used: BTreeSet<String>,
}

struct Word<'a> {
    at: Range<usize>,
    text: &'a str,
    begins_a_sentence: bool,
    is_part_of_something: bool,
}

fn words_in(text: &str) -> Vec<Word<'_>> {
    let mut words = Vec::new();
    let mut from = 0;
    let mut begins_a_sentence = true;
    while let Some(start) = text[from..].find(char::is_alphabetic).map(|at| from + at) {
        let rest = &text[start..];
        let end = start + rest.find(|letter: char| !letter.is_alphabetic()).unwrap_or(rest.len());
        let between = &text[from..start];
        begins_a_sentence |= between.contains(['.', '!', '?', ':', ';', '\n', '"', '«', '“', '(', '•']);
        let before = text[..start].chars().next_back();
        let mut after = text[end..].chars();
        let (next, then) = (after.next(), after.next());
        let is_tied_before = before.is_some_and(|sign| sign.is_numeric() || "@#~/'’-_.&+\\".contains(sign));
        let is_tied_after = next.is_some_and(|sign| {
            sign.is_numeric()
                || "@/-_&+\\".contains(sign)
                || (sign == '.' || sign == ':') && then.is_some_and(char::is_alphanumeric)
        });
        words.push(Word {
            at: start..end,
            text: &text[start..end],
            begins_a_sentence,
            is_part_of_something: is_tied_before || is_tied_after,
        });
        begins_a_sentence = false;
        from = end;
    }
    words
}

fn plain(word: &str) -> String {
    word.to_lowercase().replace('ё', "е")
}

fn looks_like_a_name(word: &str) -> bool {
    let mut letters = word.chars();
    letters.next().is_some_and(char::is_uppercase)
        && word.chars().count() >= LEAST_LETTERS
        && letters.all(char::is_lowercase)
}

fn is_cyrillic(word: &str) -> bool {
    word.chars().all(|letter| ('а'..='я').contains(&letter))
}

fn shared_beginning(one: &str, other: &str) -> usize {
    one.chars().zip(other.chars()).take_while(|(one, other)| one == other).count()
}

fn is_common(word: &str) -> bool {
    if COMMON.contains(word) {
        return true;
    }
    if !is_cyrillic(word) {
        return ENGLISH_ENDINGS
            .iter()
            .filter_map(|ending| word.strip_suffix(ending))
            .any(|stem| COMMON.contains(stem) || COMMON.contains(format!("{stem}e").as_str()));
    }
    let length = word.chars().count();
    let is_short = length <= LETTERS_OF_A_SHORT_WORD;
    let needed = if is_short { length - 1 } else { length - 2 };
    let is_a_verb = |word: &str| ENDINGS_OF_VERBS.iter().any(|ending| word.ends_with(ending));
    is_a_verb(word)
        || COMMON.iter().any(|common| {
            let (same, whole) = (shared_beginning(word, common), common.chars().count());
            let is_near = !is_short || is_a_verb(common) || whole - same <= LONGEST_REST_OF_A_SHORT_WORD;
            same >= needed.max(3) && whole <= length + 2 && is_near
        })
}

fn is_another_form(heard: &str, known: &str) -> bool {
    let same = shared_beginning(heard, known);
    let longest_ending = if is_cyrillic(known) { 2 } else { 1 };
    [heard, known].iter().all(|word| word.chars().count() - same <= longest_ending)
}

fn sound_of(word: &str) -> String {
    let letters: Vec<char> = word.chars().collect();
    let mut sound = String::new();
    for (at, letter) in letters.iter().enumerate() {
        let before = at.checked_sub(1).map(|at| letters[at]);
        let next = letters.get(at + 1).copied();
        let heard = match (letter, before, next) {
            ('p', _, Some('h')) => 'f',
            ('h', Some('p' | 't' | 'r' | 'g'), _) => continue,
            ('h', Some(before), next) => {
                let is_silent = !matches!(before, 's' | 'c') && !next.is_some_and(is_a_vowel);
                if is_silent {
                    continue;
                }
                'h'
            }
            ('c', _, Some('h' | 'e' | 'i' | 'y')) => 'c',
            ('c', ..) => 'k',
            ('y', ..) => 'i',
            (letter, ..) => *letter,
        };
        if !sound.ends_with(heard) {
            sound.push(heard);
        }
    }
    sound
}

fn is_a_vowel(letter: char) -> bool {
    "aeiouy".contains(letter)
}

fn mistakes_between(one: &str, other: &str) -> usize {
    let other: Vec<char> = other.chars().collect();
    let mut row: Vec<usize> = (0..=other.len()).collect();
    for (down, letter) in one.chars().enumerate() {
        let mut corner = row[0];
        row[0] = down + 1;
        for (across, against) in other.iter().enumerate() {
            let changed = corner + usize::from(letter != *against);
            corner = row[across + 1];
            row[across + 1] = changed.min(row[across] + 1).min(corner + 1);
        }
    }
    row[other.len()]
}

impl Names {
    pub fn in_life(store: &Store) -> Self {
        let mut names = Self::default();
        for kind in KINDS.iter().map(|kind| kind.name).filter(|kind| !NOT_WORDS_OF_LIFE.contains(kind)) {
            for record in store.records(kind) {
                for field in FIELDS_WITH_WORDS {
                    if let Some(text) = record.fields.get(field).and_then(Value::as_str) {
                        names.learn(text, NAMED_BY_ONE_WORD.contains(&kind));
                    }
                }
            }
        }
        names
    }

    fn learn(&mut self, text: &str, is_named_by_one_word: bool) {
        let words = words_in(text);
        let is_alone = is_named_by_one_word && words.len() == 1;
        for word in &words {
            let name = plain(word.text);
            let is_a_name = looks_like_a_name(word.text)
                && (is_alone || !word.begins_a_sentence)
                && !word.is_part_of_something
                && !is_common(&name);
            if is_a_name {
                self.known.entry(name.clone()).or_insert_with(|| word.text.to_owned());
            }
            self.used.insert(name);
        }
    }

    fn meant_by(&self, word: &Word<'_>) -> Option<(&str, bool)> {
        if !looks_like_a_name(word.text) || word.is_part_of_something {
            return None;
        }
        let heard = plain(word.text);
        if self.used.contains(&heard) || is_common(&heard) {
            return None;
        }
        let sound = sound_of(&heard);
        let mut same = self.known.iter().filter(|(known, _)| sound_of(known) == sound);
        match (same.next(), same.next()) {
            (Some((_, shown)), None) => return Some((shown, false)),
            (Some(_), Some(_)) => return None,
            _ => {}
        }
        let letters = |word: &str| word.chars().count();
        let mut close = self.known.iter().filter(|(known, _)| {
            let is_long = letters(&heard).min(letters(known)) >= LETTERS_FOR_TWO_MISTAKES;
            mistakes_between(&heard, known) <= if is_long { 2 } else { 1 }
        });
        let (name, shown) = close.next().filter(|_| close.next().is_none())?;
        (!is_another_form(&heard, name)).then_some((shown.as_str(), true))
    }

    pub fn corrections(&self, text: &str, spoken: &Range<usize>) -> Vec<Correction> {
        let is_spoken = |word: &Word<'_>| spoken.start <= word.at.start && word.at.end <= spoken.end;
        let words = words_in(text).into_iter().filter(is_spoken);
        let corrections = words.filter_map(|word| {
            let (known, is_offered) = self.meant_by(&word)?;
            Some(Correction { at: word.at, known: known.to_owned(), heard: word.text.to_owned(), is_offered })
        });
        corrections.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(texts: &[&str]) -> Names {
        let mut names = Names::default();
        for text in texts {
            names.learn(text, false);
        }
        names
    }

    fn corrected(names: &Names, text: &str) -> String {
        let corrections = names.corrections(text, &(0..text.len()));
        corrections
            .iter()
            .rev()
            .filter(|one| !one.is_offered)
            .fold(text.to_owned(), |text, correction| correction.apply(&text))
    }

    #[test]
    fn only_another_spelling_of_the_same_sound_is_replaced_and_another_name_is_offered() {
        for (known, heard) in [
            ("Marta", "Martha"),
            ("Filip", "Philip"),
            ("Filip", "Phillip"),
            ("Erika", "Erica"),
            ("Konstantin", "Constantin"),
            ("Dominik", "Dominick"),
            ("Mary", "Mari"),
            ("Hanna", "Hannah"),
            ("Sara", "Sarah"),
            ("Ronda", "Rhonda"),
            ("Mathew", "Matthew"),
            ("Кирилл", "Кирил"),
            ("Фёдор", "Федорр"),
            ("Филипп", "Филип"),
        ] {
            let names = names(&[&format!("call {known}")]);
            assert_eq!(corrected(&names, &format!("call {heard}")), format!("call {known}"));
        }
        for (known, heard) in [
            ("Маша", "Миша"),
            ("Миша", "Маша"),
            ("Marta", "Maria"),
            ("Толя", "Коля"),
            ("Галя", "Валя"),
            ("Joan", "Johan"),
            ("Misha", "Misa"),
            ("Anna", "Hanna"),
            ("Alexander", "Aleksander"),
            ("Joanna", "Johanna"),
            ("Марина", "Мбрина"),
        ] {
            let names = names(&[&format!("call {known}")]);
            let text = format!("call {heard}");
            assert_eq!(corrected(&names, &text), text);
            let offered = names.corrections(&text, &(0..text.len()));
            assert!(offered.len() == 1 && offered[0].is_offered && offered[0].known == known, "{heard}");
        }
    }

    #[test]
    fn a_word_that_sounds_like_one_known_name_becomes_that_name() {
        let names =
            names(&["Lunch with Marta", "Write to Alexander", "Позвонить Ольге и Марине", "Ask Joanna"]);
        for (heard, known) in [
            ("Call Martha tomorrow", "Call Marta tomorrow"),
            ("Martha's birthday", "Marta's birthday"),
            ("Write to Allexander.", "Write to Alexander."),
            ("Обед: Маррине позвонить", "Обед: Марине позвонить"),
        ] {
            assert_eq!(corrected(&names, heard), known);
        }
    }

    #[test]
    fn a_common_word_another_form_a_known_word_and_anything_with_a_sign_stay_as_heard() {
        let names = names(&[
            "Lunch with Marta",
            "Ride to Lena",
            "Обед у Лены, потом Лена и Ольга",
            "Ticket to Milan",
            "marti",
        ]);
        for heard in [
            "Цена 450",
            "Цены растут",
            "Позвонить Ольге",
            "Позвонить Ольгу",
            "March 15",
            "Martin came",
            "martha came",
            "MARTHA came",
            "Marti came",
            "@Martha",
            "#Martha",
            "Martha2 and 2Martha",
            "Martha.com",
            "Mart",
            "Martha-Lee",
            "4.50 usd 2027-01-03 10:30",
            "Line 5",
            "Milk",
            "Купить",
        ] {
            assert_eq!(corrected(&names, heard), heard);
        }
    }

    #[test]
    fn two_names_that_are_equally_possible_change_nothing() {
        let names = names(&["Call Dorina", "Call Darena"]);
        assert_eq!(corrected(&names, "Call Dorena"), "Call Dorena");
    }

    #[test]
    fn two_mistakes_are_forgiven_only_in_long_names() {
        let names = names(&["Call Marta", "Call Konstantin"]);
        assert_eq!(corrected(&names, "Call Marthe and Constantinos"), "Call Marthe and Constantinos");
        assert_eq!(corrected(&names, "Call Constantin"), "Call Konstantin");
        let text = "Call Conztantin";
        assert_eq!(names.corrections(text, &(0..text.len()))[0].known, "Konstantin");
    }

    #[test]
    fn the_first_word_of_a_record_is_not_taken_for_a_name() {
        let names = names(&["Mortar for the wall", "Stanley"]);
        assert_eq!(corrected(&names, "Call Morta and Stanly"), "Call Morta and Stanly");
    }

    #[test]
    fn only_what_was_spoken_is_looked_at() {
        let names = names(&["Lunch with Marta"]);
        let text = "Martha and Martha";
        let corrections = names.corrections(text, &(7..text.len()));
        assert!(corrections.len() == 1 && corrections[0].at == (11..17));
    }

    #[test]
    fn mistakes_are_counted_by_letters() {
        for (one, other, count) in [
            ("marta", "marta", 0),
            ("martha", "marta", 1),
            ("ольга", "олья", 2),
            ("", "abc", 3),
            ("abc", "", 3),
        ] {
            assert_eq!(mistakes_between(one, other), count, "{one} {other}");
        }
    }
}
