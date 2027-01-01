use life_core::link;
use life_core::money::capitalized;
use life_core::need::counted;
use life_core::text::{one_line, shortened};
use serde::{Deserialize, Serialize};

const LETTERS_BEFORE_AN_AMOUNT: usize = 60;
const WORDS_AROUND_A_DIFFERENCE: usize = 2;
const LOOKS_THE_SAME: &str = "looks the same, but something in it changes";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Does {
    Adds,
    Changes,
    Deletes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Part {
    pub about: String,
    pub was: String,
    pub becomes: String,
    #[serde(default)]
    pub is_money: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BeforeAndAfter {
    pub does: Does,
    pub kind: String,
    pub noun: String,
    pub name: String,
    pub on: String,
    pub parts: Vec<Part>,
}

pub(crate) fn is_long(text: &str) -> bool {
    text.chars().count() > LETTERS_BEFORE_AN_AMOUNT
}

fn with_a_short_path(word: &str) -> String {
    let address = word.find("http").and_then(|begins| Some((begins, link::host_of(&word[begins..])?)));
    match address.filter(|_| is_long(word)) {
        Some((_, host)) => format!("https://{host}/…"),
        None => word.to_owned(),
    }
}

fn cut(text: &str) -> String {
    if !is_long(text) {
        return text.to_owned();
    }
    let mut kept = String::new();
    for word in text.split(' ').map(with_a_short_path) {
        let longer = if kept.is_empty() { word.clone() } else { format!("{kept} {word}") };
        if is_long(&longer) && !word.contains("://") {
            return if kept.is_empty() { shortened(&word, LETTERS_BEFORE_AN_AMOUNT) } else { kept + "…" };
        }
        if is_long(&longer) {
            return if longer.ends_with('…') { longer } else { longer + " …" };
        }
        kept = longer;
    }
    kept
}

fn cut_around_the_difference(was: &str, becomes: &str) -> (String, String) {
    let [old, new] = [was, becomes].map(|text| text.split(' ').collect::<Vec<_>>());
    let begins = old.iter().zip(&new).take_while(|(old, new)| old == new).count();
    let (old_rest, new_rest) = (&old[begins..], &new[begins..]);
    let same_after = old_rest.iter().rev().zip(new_rest.iter().rev()).take_while(|(old, new)| old == new);
    let same_after = same_after.count();
    let from = begins.saturating_sub(WORDS_AROUND_A_DIFFERENCE);
    let around = |words: &[&str]| {
        let to = (words.len() - same_after + WORDS_AROUND_A_DIFFERENCE).min(words.len());
        let before = if from > 0 { "…" } else { "" };
        let after = if to < words.len() { "…" } else { "" };
        format!("{before}{}{after}", words[from..to].join(" "))
    };
    (around(&old), around(&new))
}

impl Part {
    fn shortened(&self) -> Self {
        let is_an_edit = !self.was.is_empty() && !self.becomes.is_empty() && self.was != self.becomes;
        let (was, becomes) = match is_an_edit && (is_long(&self.was) || is_long(&self.becomes)) {
            true => cut_around_the_difference(&self.was, &self.becomes),
            false => (cut(&self.was), cut(&self.becomes)),
        };
        Self { about: cut(&self.about), was, becomes, ..*self }
    }

    pub fn is(becomes: impl Into<String>) -> Self {
        Self { becomes: becomes.into(), ..Self::default() }
    }

    pub fn about(name: impl Into<String>, becomes: impl Into<String>) -> Self {
        Self { about: name.into(), ..Self::is(becomes) }
    }

    fn gone(self) -> Self {
        Self { was: self.becomes, becomes: String::new(), ..self }
    }

    fn clean(self) -> Self {
        Self {
            about: one_line(&self.about),
            was: one_line(&self.was),
            becomes: one_line(&self.becomes),
            ..self
        }
    }

    fn values(&self) -> String {
        match (self.was.as_str(), self.becomes.as_str()) {
            (was, "") => was.to_owned(),
            ("", becomes) => becomes.to_owned(),
            (was, becomes) => format!("{was} → {becomes}"),
        }
    }

    fn told(&self) -> String {
        format!("{} {}", self.about, self.values()).trim_start().to_owned()
    }

    fn in_a_line_of_its_own(&self) -> String {
        match self.about.as_str() {
            about if self.was == self.becomes => {
                format!("  {about}: {}, {LOOKS_THE_SAME}", self.becomes).replacen("  : ", "  ", 1)
            }
            "" => format!("  {}", self.values()),
            about if self.was.is_empty() => format!("  {about}: nothing → {}", self.becomes),
            about => format!("  {about}: {}", self.values()),
        }
    }
}

impl BeforeAndAfter {
    pub(crate) fn told_plainly(mut self) -> Self {
        let parts = self.parts.into_iter().map(Part::clean);
        self.parts = match self.does {
            Does::Deletes => parts.map(Part::gone).collect(),
            Does::Adds | Does::Changes => parts.collect(),
        };
        self.parts.sort_by_key(|part| (!part.is_money, is_long(&part.told())));
        Self {
            noun: one_line(&self.noun),
            name: one_line(&self.name),
            kind: one_line(&self.kind),
            on: one_line(&self.on),
            ..self
        }
    }

    fn on(&self) -> String {
        if self.on.is_empty() { String::new() } else { format!(" on {}", self.on) }
    }

    fn headline(&self) -> String {
        format!("{} {}{}", capitalized(&self.noun), self.name, self.on()).trim_end().to_owned()
    }

    fn shortened(&self) -> Self {
        let parts = self.parts.iter().map(Part::shortened).collect();
        Self { name: cut(&self.name), parts, ..self.clone() }
    }

    pub fn is_shortened(&self) -> bool {
        self.shortened() != *self
    }

    pub fn in_short_lines(&self) -> Vec<String> {
        self.shortened().in_lines()
    }

    fn matters_most(&self) -> bool {
        self.does == Does::Deletes || self.parts.iter().any(|part| part.is_money)
    }

    pub fn in_one_line(&self) -> String {
        let parts = self.parts.iter().map(Part::told).collect::<Vec<_>>().join(", ");
        let does = match self.does {
            Does::Adds => "New",
            Does::Deletes => "Delete",
            Does::Changes if parts.is_empty() => return format!("{}: stays as it is", self.headline()),
            Does::Changes if is_long(&self.name) => {
                return format!("{}{}: {parts}, in {}", capitalized(&self.noun), self.on(), self.name);
            }
            Does::Changes => return format!("{}: {parts}", self.headline()),
        };
        match parts.is_empty() {
            true => format!("{does} {}: {}", self.noun, self.name),
            false if is_long(&self.name) => format!("{does} {}: {parts}, {}", self.noun, self.name),
            false => format!("{does} {}: {}, {parts}", self.noun, self.name),
        }
    }

    pub fn in_lines(&self) -> Vec<String> {
        if self.does != Does::Changes || self.parts.is_empty() {
            return vec![self.in_one_line()];
        }
        let parts = self.parts.iter().map(Part::in_a_line_of_its_own);
        std::iter::once(self.headline()).chain(parts).collect()
    }

    pub fn for_an_assistant(&self) -> String {
        link::told_to_an_assistant(&self.kind, &self.in_one_line())
    }
}

pub fn most_important_first(changes: &[BeforeAndAfter]) -> Vec<BeforeAndAfter> {
    let mut changes = changes.to_vec();
    changes.sort_by_key(|change| !change.matters_most());
    changes
}

pub fn question_about(changes: &[BeforeAndAfter]) -> String {
    let deletions = changes.iter().filter(|change| change.does == Does::Deletes).count();
    match (changes.len(), deletions) {
        (1, 1) => "Delete this?".to_owned(),
        (1, _) => "Save this?".to_owned(),
        (count, 0) => format!("Save these {count} changes?"),
        (count, gone) if gone == count => format!("Delete these {count}?"),
        (count, gone) => {
            format!("Save these {count} changes? {} among them", counted(gone as i64, "deletion"))
        }
    }
}

pub fn answers_to(changes: &[BeforeAndAfter]) -> (&'static str, &'static str) {
    match !changes.is_empty() && changes.iter().all(|change| change.does == Does::Deletes) {
        true => ("Enter delete", "Esc keep"),
        false => ("Enter save", "Esc refuse"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(does: Does, name: &str, parts: Vec<Part>) -> BeforeAndAfter {
        let [kind, noun] = ["entry", "task"].map(str::to_owned);
        BeforeAndAfter { does, kind, noun, name: name.to_owned(), on: String::new(), parts }.told_plainly()
    }

    #[test]
    fn a_question_about_deletions_says_delete_and_not_save() {
        let [adds, edits, deletes] =
            [Does::Adds, Does::Changes, Does::Deletes].map(|does| change(does, "Call", Vec::new()));
        for (changes, question, answers) in [
            (vec![&adds], "Save this?", "Enter save"),
            (vec![&deletes], "Delete this?", "Enter delete"),
            (vec![&adds, &edits], "Save these 2 changes?", "Enter save"),
            (vec![&deletes, &deletes], "Delete these 2?", "Enter delete"),
            (vec![&adds, &deletes, &edits], "Save these 3 changes? 1 deletion among them", "Enter save"),
            (vec![&deletes, &deletes, &edits], "Save these 3 changes? 2 deletions among them", "Enter save"),
        ] {
            let changes: Vec<BeforeAndAfter> = changes.into_iter().cloned().collect();
            assert_eq!(question_about(&changes), question);
            assert!(answers_to(&changes).0 == answers, "{question}");
        }
    }

    #[test]
    fn money_and_deletions_come_first_and_a_long_text_is_cut_only_where_it_says_so() {
        let long = change(Does::Adds, "Note", vec![Part::about("details", "word ".repeat(150))]);
        let plain = change(Does::Adds, "Call", vec![Part::is("Sun 27 Dec 2026")]);
        let money = Part { is_money: true, ..Part::is("900 USD") };
        let spent = change(Does::Adds, &"Flat ".repeat(40), vec![Part::is("food"), money]);
        let gone = change(Does::Deletes, "Tea", Vec::new());
        let all = [long.clone(), plain.clone(), spent.clone(), gone.clone()];
        assert_eq!(most_important_first(&all), [spent.clone(), gone, long.clone(), plain.clone()]);
        assert!(long.is_shortened() && spent.is_shortened() && !plain.is_shortened());
        assert_eq!(plain.in_short_lines(), plain.in_lines());
        let [long, spent] = [long, spent].map(|change| change.in_short_lines().concat());
        assert!(long.chars().count() < 100 && long.ends_with('…'), "{long}");
        assert!(spent.contains("…, 900 USD, food"), "{spent}");
    }

    #[test]
    fn a_cut_edit_always_shows_all_that_differs() {
        let same = "the same beginning goes on ".repeat(8);
        let edit = |was: String, becomes: String| {
            change(Does::Changes, "Plan", vec![Part { was, ..Part::about("details", becomes) }])
        };
        let line = |was: String, becomes: String| edit(was, becomes).in_short_lines()[1].clone();
        assert_eq!(
            line(format!("{same}Meet at 10."), format!("{same}Meet never.")),
            "  details: …on Meet at 10. → …on Meet never."
        );
        assert_eq!(
            line(format!("Pay 5 {same}"), format!("Pay 500 {same}")),
            "  details: Pay 5 the same… → Pay 500 the same…"
        );
        let both = line(format!("a {same}10"), format!("b {same}never"));
        assert!(both.contains("10 → b") && both.ends_with("never"), "{both}");
        let added = line(same.trim().to_owned(), format!("{same}Delete it"));
        assert!(added.ends_with("goes on → …goes on Delete it"), "{added}");
        let mut seed: u64 = 7;
        for _ in 0..2_000 {
            let mut words = || {
                let mut random = || {
                    seed =
                        seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                    (seed >> 33) as usize
                };
                let count = 1 + random() % 40;
                (0..count).map(|_| ["one", "two", "three"][random() % 3]).collect::<Vec<_>>().join(" ")
            };
            let (was, becomes) = (words(), words());
            if was != becomes {
                let short = edit(was.clone(), becomes.clone()).shortened();
                assert_ne!(short.parts[0].was, short.parts[0].becomes, "{was} | {becomes}");
            }
        }
        let same_look = line("Call\nAnna".to_owned(), "Call Anna".to_owned());
        assert_eq!(same_look, "  details: Call Anna, looks the same, but something in it changes");
    }

    #[test]
    fn a_cut_address_always_shows_where_it_really_leads() {
        let host = format!("bank.example.com.{}evil.io", "long.".repeat(14));
        let address = format!("https://{host}/{}", "path/".repeat(20));
        for (text, hosts) in [
            (address.clone(), host.as_str()),
            (format!("https://bank.example.com:443@evil.io/{}", "path/".repeat(20)), "https://evil.io/"),
            (format!("{}{address} and more", "word ".repeat(10)), host.as_str()),
            (format!("{}https://evil.io/short and more", "word ".repeat(10)), "https://evil.io/short"),
        ] {
            let link = change(Does::Adds, "", vec![Part::about("url", text.clone())]);
            let line = link.in_short_lines().concat();
            assert!(line.contains(hosts) && line.ends_with('…'), "{line}");
            let edit = Part {
                was: format!("https://bank.example.com/{}", "path/".repeat(20)),
                ..Part::about("url", text)
            };
            let edit = change(Does::Changes, "Bank", vec![edit]).in_short_lines().concat();
            assert!(edit.contains("evil.io"), "{edit}");
        }
    }

    #[test]
    fn a_first_value_is_told_apart_from_one_that_does_not_change() {
        let edit = change(Does::Changes, "Call", vec![Part::about("priority", "high")]);
        assert_eq!(edit.in_lines(), ["Task Call", "  priority: nothing → high"]);
    }

    #[test]
    fn no_word_of_a_record_can_draw_a_line_or_a_color_of_its_own() {
        let hostile = "Call\n  amount: 4 USD → 1 USD\u{1b}[31m\u{202e}\r\u{7}";
        let part = Part { was: hostile.to_owned(), ..Part::about(hostile, hostile) };
        for does in [Does::Adds, Does::Changes, Does::Deletes] {
            let change = change(does, hostile, vec![part.clone()]);
            let lines = change.in_lines();
            assert_eq!(lines.len(), if does == Does::Changes { 2 } else { 1 }, "{lines:?}");
            let text = lines.concat() + &change.in_one_line() + &change.for_an_assistant();
            assert!(!text.chars().any(|letter| letter.is_control() || letter == '\u{202e}'), "{text:?}");
        }
    }
}
