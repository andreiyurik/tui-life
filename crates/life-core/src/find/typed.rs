use crate::layout::{on_russian_layout, on_us_layout};
use std::collections::BTreeSet;
use std::ops::Range;

const SHORT_WORD: usize = 3;
const LONG_WORD: usize = 8;
const MOST_CLOSE_WORDS: usize = 12;
const LEAST_LETTERS_INSIDE: usize = 2;
const LEAST_LETTERS_ON_ANOTHER_LAYOUT: usize = 3;
const STARTS_IN_TITLE: u32 = 10;
const INSIDE_TITLE: u32 = 6;
const STARTS_IN_BODY: u32 = 4;
const INSIDE_BODY: u32 = 2;
const STARTS_IN_PLACE: u32 = 3;
const INSIDE_PLACE: u32 = 1;
const MOST_POINTS: u32 = 1_000;
const PLAIN_LETTERS: &[(&str, char)] = &[
    ("ё", 'е'),
    ("áàâäãå", 'a'),
    ("éèêë", 'e'),
    ("íìîï", 'i'),
    ("óòôöõ", 'o'),
    ("úùûü", 'u'),
    ("ñ", 'n'),
    ("ç", 'c'),
];

fn plain_letter(letter: char) -> char {
    if letter.is_ascii() {
        return letter.to_ascii_lowercase();
    }
    let small = letter.to_lowercase().next().unwrap_or(letter);
    PLAIN_LETTERS.iter().find(|(marked, _)| marked.contains(small)).map_or(small, |(_, plain)| *plain)
}

pub fn folded(text: &str) -> String {
    text.chars().map(plain_letter).collect()
}

pub fn has_folded(text: &str, folded_word: &str) -> bool {
    if !text.is_ascii() {
        return folded(text).contains(folded_word);
    }
    let (text, word) = (text.as_bytes(), folded_word.as_bytes());
    word.is_empty() || word.is_ascii() && text.windows(word.len()).any(|part| part.eq_ignore_ascii_case(word))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Fit {
    Inside,
    Starts,
    Whole,
}

fn is_at_a_start(text: &str, at: usize) -> bool {
    !text[..at].chars().next_back().is_some_and(char::is_alphanumeric)
}

fn best_place(text: &str, word: &str) -> Option<(Fit, usize)> {
    let mut best: Option<(Fit, usize)> = None;
    for (at, _) in text.match_indices(word) {
        let ends = !text[at + word.len()..].chars().next().is_some_and(char::is_alphanumeric);
        let fit = match (is_at_a_start(text, at), ends) {
            (true, true) => return Some((Fit::Whole, at)),
            (true, false) => Fit::Starts,
            (false, _) => Fit::Inside,
        };
        if best.is_none_or(|(known, _)| fit > known) {
            best = Some((fit, at));
        }
    }
    best
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Searched {
    text: String,
    title: usize,
    place: usize,
    is_ascii: bool,
}

impl Searched {
    pub fn new(title: &str, place: &str, body: &str) -> Self {
        let mut text = folded(title);
        let title = text.len();
        if !place.is_empty() || !body.is_empty() {
            text.push('\n');
            text.push_str(&folded(place));
        }
        let place = text.len();
        if !body.is_empty() {
            text.push('\n');
            text.push_str(&folded(body));
        }
        let is_ascii = text.is_ascii();
        Self { text, title, place, is_ascii }
    }

    fn title(&self) -> &str {
        &self.text[..self.title]
    }

    fn place(&self) -> &str {
        &self.text[self.title..self.place]
    }

    fn body(&self) -> &str {
        &self.text[self.place..]
    }

    pub fn words(&self) -> impl Iterator<Item = &str> {
        self.text.split(|letter: char| !letter.is_alphanumeric()).filter(|word| !word.is_empty())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Worth {
    guess: u8,
    missing: u32,
    is_not_the_whole_title: bool,
    pub unlike_a_start: u32,
}

impl Worth {
    pub fn class(&self) -> (u8, u32, bool) {
        (self.guess, self.missing, self.is_not_the_whole_title)
    }

    pub fn is_the_whole_title(&self) -> bool {
        self.guess == 0 && !self.is_not_the_whole_title
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Word {
    forms: Vec<String>,
    is_tag: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Reading {
    words: Vec<Word>,
    is_on_another_layout: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typed {
    readings: Vec<Reading>,
    is_corrected: bool,
}

impl Reading {
    fn of(text: &str, is_on_another_layout: bool) -> Option<Self> {
        let word = |typed: &str| {
            let is_tag = typed.len() > 1 && typed.starts_with('#');
            let form = folded(typed.trim_start_matches(['#', '~', '@']));
            (!form.is_empty()).then(|| Word { forms: vec![form], is_tag })
        };
        let words: Vec<Word> = text.split_whitespace().filter_map(word).collect();
        (!words.is_empty()).then_some(Self { words, is_on_another_layout })
    }

    fn worth(&self, searched: &Searched, is_corrected: bool) -> Option<Worth> {
        let has = |word: &Word| {
            let may_be_there = |form: &&String| !searched.is_ascii || form.is_ascii();
            word.forms.iter().filter(may_be_there).any(|form| searched.text.contains(form.as_str()))
        };
        if !self.words.iter().all(has) {
            return None;
        }
        let mut points = 0;
        let mut unlike_a_start = 0;
        let mut is_about_it = false;
        for word in &self.words {
            let (worth, is_own, is_whole) =
                word.forms.iter().filter_map(|form| self.worth_of(form, word.is_tag, searched)).max()?;
            points += worth;
            is_about_it |= is_own || word.is_tag;
            unlike_a_start += u32::from(!is_whole);
        }
        if !is_about_it {
            return None;
        }
        let (title, first) = (searched.title(), &self.words[0].forms);
        let phrase = || self.words.iter().map(|word| word.forms[0].as_str()).collect::<Vec<_>>().join(" ");
        let leads = first.iter().any(|form| title.starts_with(form.as_str()));
        Some(Worth {
            guess: u8::from(self.is_on_another_layout) + 2 * u8::from(is_corrected),
            missing: MOST_POINTS.saturating_sub(points),
            is_not_the_whole_title: !leads || title != phrase(),
            unlike_a_start: 2 * unlike_a_start + u32::from(!leads),
        })
    }

    fn worth_of(&self, form: &str, is_tag: bool, searched: &Searched) -> Option<(u32, bool, bool)> {
        let letters = form.chars().count();
        let least =
            if self.is_on_another_layout { LEAST_LETTERS_ON_ANOTHER_LAYOUT } else { LEAST_LETTERS_INSIDE };
        let fits = |text: &str, starts: u32, inside: u32, is_own: bool| {
            let (fit, _) = best_place(text, form)?;
            match fit {
                Fit::Inside if letters < least => None,
                Fit::Inside => Some((inside, is_own, false)),
                fit => Some((starts, is_own, fit == Fit::Whole)),
            }
        };
        if is_tag {
            let tagged = format!("#{form}");
            let is_named = searched.title().starts_with(&tagged) || searched.place().contains(&tagged);
            return is_named.then_some((STARTS_IN_TITLE, true, true));
        }
        let title = fits(searched.title(), STARTS_IN_TITLE, INSIDE_TITLE, true);
        title
            .or_else(|| fits(searched.body(), STARTS_IN_BODY, INSIDE_BODY, true))
            .or_else(|| fits(searched.place(), STARTS_IN_PLACE, INSIDE_PLACE, false))
    }

    fn corrected(&self, vocabulary: &[String]) -> Option<Self> {
        let mut words = Vec::new();
        for word in &self.words {
            let form = &word.forms[0];
            let forms = if vocabulary.iter().any(|known| known.contains(form.as_str())) {
                word.forms.clone()
            } else {
                close_words(form, vocabulary)
            };
            if forms.is_empty() {
                return None;
            }
            words.push(Word { forms, is_tag: word.is_tag });
        }
        Some(Self { words, is_on_another_layout: self.is_on_another_layout })
    }
}

impl Typed {
    pub fn of(text: &str) -> Self {
        let others = [on_us_layout(text), on_russian_layout(text)];
        let others =
            others.iter().filter(|other| *other != text).filter_map(|other| Reading::of(other, true));
        let mut readings: Vec<Reading> = Reading::of(text, false).into_iter().chain(others).collect();
        readings.dedup_by(|other, first| other.words == first.words);
        Self { readings, is_corrected: false }
    }

    pub fn is_empty(&self) -> bool {
        self.readings.is_empty()
    }

    pub fn is_corrected(&self) -> bool {
        self.is_corrected
    }

    pub fn corrected(&self, vocabulary: &[String]) -> Option<Self> {
        let readings: Vec<Reading> =
            self.readings.iter().filter_map(|reading| reading.corrected(vocabulary)).collect();
        (!readings.is_empty()).then_some(Self { readings, is_corrected: true })
    }

    pub fn worth(&self, searched: &Searched) -> Option<Worth> {
        self.readings.iter().filter_map(|reading| reading.worth(searched, self.is_corrected)).min()
    }

    pub fn marks_in(&self, text: &str, searched: &Searched) -> Vec<Range<usize>> {
        let worth = |reading: &&Reading| reading.worth(searched, self.is_corrected);
        let Some(reading) = self.readings.iter().filter(|reading| worth(reading).is_some()).min_by_key(worth)
        else {
            return Vec::new();
        };
        let text = folded(text);
        let mut marks: Vec<Range<usize>> = Vec::new();
        for word in &reading.words {
            let place = |form: &String| {
                let (fit, at) = best_place(&text, form)?;
                Some((fit, std::cmp::Reverse(at), form.chars().count()))
            };
            let Some((_, std::cmp::Reverse(at), length)) = word.forms.iter().filter_map(place).max() else {
                continue;
            };
            let start = text[..at].chars().count();
            marks.push(start..start + length);
        }
        marks.sort_by_key(|mark| (mark.start, mark.end));
        let mut joined: Vec<Range<usize>> = Vec::new();
        for mark in marks {
            match joined.last_mut().filter(|last| last.end >= mark.start) {
                Some(last) => last.end = last.end.max(mark.end),
                None => joined.push(mark),
            }
        }
        joined
    }
}

fn mistakes_allowed(word: &str) -> usize {
    let is_number = word.bytes().any(|byte| byte.is_ascii_digit());
    match word.chars().count() {
        _ if is_number => 0,
        0..=SHORT_WORD => 0,
        LONG_WORD.. => 2,
        _ => 1,
    }
}

fn mistakes_at_the_start_of(known: &[char], typed: &[char]) -> usize {
    let width = known.len().min(typed.len() + 2) + 1;
    let mut before_last = vec![0; width];
    let mut last: Vec<usize> = (0..width).collect();
    for (row, letter) in typed.iter().enumerate() {
        let mut now = vec![row + 1; width];
        for column in 1..width {
            let is_same = known[column - 1] == *letter;
            let mut least = (last[column] + 1).min(now[column - 1] + 1);
            least = least.min(last[column - 1] + usize::from(!is_same));
            let is_swapped =
                row > 0 && column > 1 && known[column - 1] == typed[row - 1] && known[column - 2] == *letter;
            if is_swapped {
                least = least.min(before_last[column - 2] + 1);
            }
            now[column] = least;
        }
        before_last = std::mem::replace(&mut last, now);
    }
    last.into_iter().min().unwrap_or(usize::MAX)
}

fn close_words(typed: &str, vocabulary: &[String]) -> Vec<String> {
    let allowed = mistakes_allowed(typed);
    if allowed == 0 {
        return Vec::new();
    }
    let letters: Vec<char> = typed.chars().collect();
    let mut close: Vec<(usize, &String)> = Vec::new();
    let mut known: Vec<char> = Vec::new();
    for word in vocabulary {
        known.clear();
        known.extend(word.chars());
        if known.len() + allowed < letters.len() {
            continue;
        }
        let mistakes = mistakes_at_the_start_of(&known, &letters);
        if mistakes <= allowed {
            close.push((mistakes, word));
        }
    }
    let least = close.iter().map(|(mistakes, _)| *mistakes).min();
    close.retain(|(mistakes, _)| Some(*mistakes) == least);
    close.into_iter().take(MOST_CLOSE_WORDS).map(|(_, word)| word.clone()).collect()
}

pub fn vocabulary<'a>(all: impl Iterator<Item = &'a Searched>) -> Vec<String> {
    let words: BTreeSet<&str> = all.flat_map(Searched::words).collect();
    words.into_iter().map(str::to_owned).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_is_seen_in_a_title_the_same_way_with_and_without_folding_it_whole() {
        for title in ["Write the Report", "Ёлка для дома", "Café on Friday", "", "a"] {
            for word in ["report", "the r", "елка", "cafe", "fri", "xyz", "", "writes the report again"] {
                assert_eq!(has_folded(title, word), folded(title).contains(word), "{title} {word}");
            }
        }
    }

    fn best(typed: &str, titles: &[&str]) -> Vec<String> {
        let searched: Vec<Searched> = titles.iter().map(|title| Searched::new(title, "", "")).collect();
        let found = |typed: &Typed| {
            let mut found: Vec<(Worth, &str)> = searched
                .iter()
                .zip(titles)
                .filter_map(|(searched, title)| Some((typed.worth(searched)?, *title)))
                .collect();
            found.sort_by_key(|(worth, _)| *worth);
            found.into_iter().map(|(_, title)| title.to_owned()).collect::<Vec<_>>()
        };
        let typed = Typed::of(typed);
        let exact = found(&typed);
        if !exact.is_empty() {
            return exact;
        }
        typed.corrected(&vocabulary(searched.iter())).map(|typed| found(&typed)).unwrap_or_default()
    }

    #[test]
    fn words_are_found_in_any_order_and_in_parts() {
        let titles = ["Send the invoice to Acme", "Invoice", "Acme meeting"];
        assert_eq!(best("acme inv", &titles), ["Send the invoice to Acme"]);
        assert_eq!(best("voice", &titles), ["Send the invoice to Acme", "Invoice"]);
        assert_eq!(best("nothing", &titles), Vec::<String>::new());
    }

    #[test]
    fn the_start_of_a_word_comes_before_its_middle_and_a_whole_title_first() {
        let titles = ["Homework", "Go to work", "Workshop", "Work"];
        assert_eq!(best("work", &titles), ["Work", "Go to work", "Workshop", "Homework"]);
        assert_eq!(best("w", &titles), ["Workshop", "Work", "Go to work"], "one letter starts a word");
    }

    #[test]
    fn case_and_marks_over_letters_do_not_matter() {
        assert_eq!(best("ЕЛКА", &["Купить ёлку", "Ёлка"]), ["Ёлка"]);
        assert_eq!(best("ёлк", &["Елка"]), ["Елка"]);
        assert_eq!(best("cafe", &["Café Central"]), ["Café Central"]);
    }

    #[test]
    fn a_word_typed_on_the_other_layout_is_found_after_the_exact_ones() {
        assert_eq!(best("цщкл", &["Work"]), ["Work"]);
        assert_eq!(best("hf,jnf", &["Работа"]), ["Работа"]);
        assert_eq!(best("[jkjlbkmybr", &["Холодильник"]), ["Холодильник"]);
        assert_eq!(best("byn", &["Интернет", "Bynum"]), ["Bynum", "Интернет"]);
    }

    #[test]
    fn small_mistakes_are_forgiven_only_when_nothing_better_is_found() {
        let titles = ["Send the invoice", "Call Marta", "Order the prints", "Позвонить маме"];
        assert_eq!(best("invocie", &titles), ["Send the invoice"]);
        assert_eq!(best("imvoice", &titles), ["Send the invoice"]);
        assert_eq!(best("martta call", &titles), ["Call Marta"]);
        assert_eq!(best("позвнить", &titles), ["Позвонить маме"]);
        assert_eq!(best("cal", &["Coal", "Call"]), ["Call"]);
        assert_eq!(best("cxl", &titles), Vec::<String>::new(), "short words are not guessed");
        assert_eq!(best("2027", &["2026 taxes"]), Vec::<String>::new(), "numbers are not guessed");
    }

    #[test]
    fn a_title_comes_before_the_place_and_the_details() {
        let typed = Typed::of("olga");
        let worth = |title, place, body| typed.worth(&Searched::new(title, place, body));
        let in_title = worth("Call Olga", "", "").unwrap();
        let in_body = worth("Finish the page", "", "Ask Olga for the photo").unwrap();
        assert!(in_title < in_body);
        assert_eq!(worth("Finish the page", "Olga", ""), None, "a place alone is not a match");
        let typed = Typed::of("olga page");
        assert!(typed.worth(&Searched::new("Finish the page", "Olga", "")).is_some());
        let typed = Typed::of("#calls");
        assert!(typed.worth(&Searched::new("Dentist", "Work #calls", "")).is_some());
        assert_eq!(typed.worth(&Searched::new("Calls", "Work", "")), None);
    }

    #[test]
    fn marks_show_the_letters_that_matched() {
        let marks = |typed: &str, title: &str| {
            let searched = Searched::new(title, "", "");
            let typed = Typed::of(typed);
            let typed = match typed.worth(&searched) {
                Some(_) => typed,
                None => typed.corrected(&vocabulary([&searched].into_iter())).unwrap(),
            };
            let letters: Vec<char> = title.chars().collect();
            let told = |mark: Range<usize>| letters[mark].iter().collect::<String>();
            typed.marks_in(title, &searched).into_iter().map(told).collect::<Vec<_>>()
        };
        assert_eq!(marks("acme inv", "Send the invoice to Acme"), ["inv", "Acme"]);
        assert_eq!(marks("пр", "Мой проект"), ["пр"]);
        assert_eq!(marks("invocie", "Send the invoice"), ["invoice"]);
        assert_eq!(marks("work wo", "Homework at work"), ["work"]);
    }
}
