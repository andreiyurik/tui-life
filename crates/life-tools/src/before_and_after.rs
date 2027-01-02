use life_core::link;
use life_core::money::{capitalized, exact_text, parse_amount};
use life_core::need::counted;
use life_core::text::{one_line, shortened};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const LETTERS_BEFORE_AN_AMOUNT: usize = 60;
const FEWEST_LETTERS_OF_A_REFUSED_ONE: usize = 4;
const LETTERS_OF_A_REFUSED_ONE: usize = 80;
const MOST_REFUSED_NAMED: usize = 3;
const WORDS_AROUND_A_DIFFERENCE: usize = 2;
pub const APART: &str = "   ";
const ONE_BY_ONE: [&str; 2] = ["expense", "income"];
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Length {
    Whole,
    WholeWhereNewOrGone,
    Short,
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
    fn is_an_edit(&self) -> bool {
        !self.was.is_empty() && !self.becomes.is_empty() && self.was != self.becomes
    }

    fn with_short_edits(&self) -> Self {
        if !self.is_an_edit() || !(is_long(&self.was) || is_long(&self.becomes)) {
            return self.clone();
        }
        let (was, becomes) = cut_around_the_difference(&self.was, &self.becomes);
        Self { was, becomes, ..self.clone() }
    }

    fn shortened(&self) -> Self {
        let Self { about, was, becomes, is_money } = self.with_short_edits();
        let cut_unless_an_edit = |text: String| if self.is_an_edit() { text } else { cut(&text) };
        Self {
            about: cut(&about),
            was: cut_unless_an_edit(was),
            becomes: cut_unless_an_edit(becomes),
            is_money,
        }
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

    fn in_a_row(&self) -> Row {
        let about = if self.about.is_empty() { String::new() } else { format!("{}{APART}", self.about) };
        match self.was.as_str() {
            was if was == self.becomes => {
                Row { quiet: about, told: format!("{}, {LOOKS_THE_SAME}", self.becomes) }
            }
            "" if about.is_empty() => Row { quiet: about, told: self.becomes.clone() },
            "" => Row { quiet: format!("{about}nothing → "), told: self.becomes.clone() },
            was if self.becomes.is_empty() => Row { quiet: about, told: was.to_owned() },
            was => Row { quiet: format!("{about}{was} → "), told: self.becomes.clone() },
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub quiet: String,
    pub told: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InTwoColumns {
    pub name: String,
    pub rows: Vec<Row>,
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

    fn at_length(&self, length: Length) -> Self {
        let parts = |told: fn(&Part) -> Part| self.parts.iter().map(told).collect();
        match length {
            Length::WholeWhereNewOrGone if self.does == Does::Changes => {
                Self { name: cut(&self.name), parts: parts(Part::with_short_edits), ..self.clone() }
            }
            Length::Short => Self { name: cut(&self.name), parts: parts(Part::shortened), ..self.clone() },
            Length::Whole | Length::WholeWhereNewOrGone => self.clone(),
        }
    }

    pub fn has_more_than(&self, length: Length) -> bool {
        self.at_length(length) != *self
    }

    pub fn in_two_columns(&self, length: Length) -> InTwoColumns {
        self.at_length(length).in_two_columns_as_it_is()
    }

    fn in_two_columns_as_it_is(&self) -> InTwoColumns {
        let is_named = !self.name.is_empty();
        let name = if is_named { self.name.clone() } else { capitalized(&self.noun) } + &self.on();
        let in_one_row = |does: &str| {
            let parts = self.parts.iter().map(Part::told).collect::<Vec<_>>().join(APART);
            let quiet = format!("{does} {}{}", self.noun, if parts.is_empty() { "" } else { APART });
            vec![Row { quiet, told: parts }]
        };
        let rows = match self.does {
            Does::Adds => in_one_row("new"),
            Does::Deletes => in_one_row("delete"),
            Does::Changes if self.parts.is_empty() => {
                vec![Row { quiet: String::new(), told: "stays as it is".to_owned() }]
            }
            Does::Changes => {
                let mut rows: Vec<Row> = self.parts.iter().map(Part::in_a_row).collect();
                if is_named && self.noun != "task" {
                    rows[0].quiet.insert_str(0, &format!("{}{APART}", self.noun));
                }
                rows
            }
        };
        InTwoColumns { name, rows }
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

pub fn sums_together(changes: &[BeforeAndAfter]) -> Option<String> {
    let mut sums: BTreeMap<(&str, &str), (Decimal, usize)> = BTreeMap::new();
    for change in changes.iter().filter(|change| change.does == Does::Adds) {
        let amount =
            change.parts.iter().find(|part| part.is_money).filter(|_| ONE_BY_ONE.contains(&&*change.noun));
        let (sum, currency) = match amount.and_then(|part| part.becomes.rsplit_once(' ')) {
            Some((sum, currency)) => (parse_amount(sum)?, currency),
            None => continue,
        };
        let together = sums.entry((&change.noun, currency)).or_default();
        *together = (together.0 + sum, together.1 + 1);
    }
    let has_several = sums.values().any(|(_, count)| *count > 1);
    let has_both = ONE_BY_ONE.iter().all(|noun| sums.keys().any(|(known, _)| known == noun));
    let told = sums.iter().map(|((noun, currency), (sum, _))| {
        let noun = if has_both { format!(" {noun}") } else { String::new() };
        format!("{} {currency}{noun}", exact_text(*sum))
    });
    has_several.then(|| told.collect::<Vec<_>>().join(", "))
}

pub fn answers_to(changes: &[BeforeAndAfter]) -> (&'static str, &'static str) {
    match !changes.is_empty() && changes.iter().all(|change| change.does == Does::Deletes) {
        true => ("delete", "keep"),
        false => ("save", "do not"),
    }
}

impl BeforeAndAfter {
    fn in_few_words(&self) -> String {
        let name =
            if self.name.is_empty() { capitalized(&self.noun) } else { self.name.clone() } + &self.on();
        let amount = self.parts.iter().find(|part| part.is_money).filter(|_| self.does == Does::Adds);
        let parts = match (self.does, amount) {
            (Does::Adds, Some(amount)) => format!(" {}", amount.becomes),
            (Does::Changes, _) => {
                let told = self.parts.iter().map(Part::told).collect::<Vec<_>>().join(", ");
                if told.is_empty() { told } else { format!(", {told}") }
            }
            _ => String::new(),
        };
        shortened(&one_line(&format!("{name}{parts}")), LETTERS_OF_A_REFUSED_ONE)
    }
}

pub fn told_as_declined(changes: &[BeforeAndAfter]) -> String {
    declined_in(changes, MOST_REFUSED_NAMED, LETTERS_OF_A_REFUSED_ONE)
}

pub fn told_as_declined_within(changes: &[BeforeAndAfter], room: usize) -> String {
    let fewer_names = (1..=MOST_REFUSED_NAMED).rev().map(|named| (named, LETTERS_OF_A_REFUSED_ONE));
    let shorter_names = (FEWEST_LETTERS_OF_A_REFUSED_ONE..LETTERS_OF_A_REFUSED_ONE).rev();
    let mut told = String::new();
    for (named, letters) in fewer_names.chain(shorter_names.map(|letters| (1, letters))) {
        told = declined_in(changes, named, letters);
        if told.chars().count() <= room {
            break;
        }
    }
    told
}

fn declined_in(changes: &[BeforeAndAfter], most_named: usize, letters: usize) -> String {
    let (kept, unsaved): (Vec<_>, Vec<_>) =
        most_important_first(changes).into_iter().partition(|change| change.does == Does::Deletes);
    let told = |what: &str, changes: &[BeforeAndAfter]| {
        let named: Vec<String> = changes
            .iter()
            .take(most_named)
            .map(|change| shortened(&change.in_few_words(), letters))
            .collect();
        let more = changes.len().saturating_sub(most_named);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        (!named.is_empty()).then(|| format!("{what}: {}{more}", named.join("; ")))
    };
    [told("Not saved", &unsaved), told("Kept", &kept)].into_iter().flatten().collect::<Vec<_>>().join(". ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(does: Does, name: &str, parts: Vec<Part>) -> BeforeAndAfter {
        let [kind, noun] = ["entry", "task"].map(str::to_owned);
        BeforeAndAfter { does, kind, noun, name: name.to_owned(), on: String::new(), parts }.told_plainly()
    }

    fn told(change: &BeforeAndAfter, length: Length) -> Vec<String> {
        let InTwoColumns { name, rows } = change.in_two_columns(length);
        std::iter::once(name).chain(rows.into_iter().map(|row| row.quiet + &row.told)).collect()
    }

    #[test]
    fn what_was_declined_is_named_and_a_record_that_stays_is_called_kept() {
        let price =
            Part { about: String::new(), was: String::new(), becomes: "900 USD".to_owned(), is_money: true };
        let chair = change(Does::Adds, "chair", vec![price]);
        let gone = |name: &str| change(Does::Deletes, name, Vec::new());
        assert_eq!(told_as_declined(std::slice::from_ref(&chair)), "Not saved: chair 900 USD");
        assert_eq!(told_as_declined(&[gone("Old note")]), "Kept: Old note");
        assert_eq!(told_as_declined(&[gone("Old note"), chair]), "Not saved: chair 900 USD. Kept: Old note");
        let many = ["a", "b", "c", "d", "e"].map(gone);
        assert_eq!(told_as_declined(&many), "Kept: a; b; c and 2 more");
        let long = ["Buy a new chair", "Call the bank", "Pay the rent", "Ask Anna"].map(gone);
        for room in 26..120 {
            let told = told_as_declined_within(&long, room);
            assert!(told.chars().count() <= room && told.ends_with(" more"), "{room} {told}");
        }
        assert_eq!(told_as_declined_within(&long, 120), told_as_declined(&long));
        assert_eq!(told_as_declined_within(&long, 30), "Kept: Buy a new ch… and 3 more");
        assert!(told_as_declined(&[gone(&"long ".repeat(60))]).chars().count() < 100);
    }

    #[test]
    fn a_question_about_deletions_says_delete_and_not_save() {
        let [adds, edits, deletes] =
            [Does::Adds, Does::Changes, Does::Deletes].map(|does| change(does, "Call", Vec::new()));
        for (changes, question, answers) in [
            (vec![&adds], "Save this?", "save"),
            (vec![&deletes], "Delete this?", "delete"),
            (vec![&adds, &edits], "Save these 2 changes?", "save"),
            (vec![&deletes, &deletes], "Delete these 2?", "delete"),
            (vec![&adds, &deletes, &edits], "Save these 3 changes? 1 deletion among them", "save"),
            (vec![&deletes, &deletes, &edits], "Save these 3 changes? 2 deletions among them", "save"),
        ] {
            let changes: Vec<BeforeAndAfter> = changes.into_iter().cloned().collect();
            assert_eq!(question_about(&changes), question);
            assert_eq!(answers_to(&changes).0, answers, "{question}");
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
        let is_cut = |change: &BeforeAndAfter| change.has_more_than(Length::Short);
        assert!(is_cut(&long) && is_cut(&spent) && !is_cut(&plain));
        assert_eq!(told(&plain, Length::Short), told(&plain, Length::Whole));
        let [long, spent] = [long, spent].map(|change| told(&change, Length::Short).concat());
        assert!(long.chars().count() < 100 && long.ends_with('…'), "{long}");
        assert!(spent.contains("…new task   900 USD   food"), "{spent}");
    }

    #[test]
    fn only_an_edit_of_a_text_is_cut_on_a_card_that_asks() {
        let long = format!("{}zenith", "harmless words ".repeat(20));
        let part = |was: &str, becomes: &str| Part {
            was: was.to_owned(),
            ..Part::about("details", becomes.to_owned())
        };
        let on_a_card = |change: &BeforeAndAfter| told(change, Length::WholeWhereNewOrGone);
        for (does, new_or_gone) in [
            (Does::Adds, part("", &long)),
            (Does::Deletes, part("", &long)),
            (Does::Changes, part("", &long)),
            (Does::Changes, part(&long, "")),
        ] {
            let change = change(does, "Plan", vec![new_or_gone]);
            assert!(on_a_card(&change).concat().contains(&long), "{change:?}");
            assert!(!change.has_more_than(Length::WholeWhereNewOrGone));
        }
        for does in [Does::Adds, Does::Deletes] {
            assert_eq!(on_a_card(&change(does, &long, Vec::new()))[0], long);
        }
        let edit = change(Does::Changes, &long, vec![part(&long, &format!("{long} at ten"))]);
        assert!(edit.has_more_than(Length::WholeWhereNewOrGone));
        let edit = on_a_card(&edit).concat();
        assert!(edit.contains("zenith at ten") && edit.chars().count() < 160, "{edit}");
    }

    #[test]
    fn a_cut_edit_always_shows_all_that_differs() {
        let same = "the same beginning goes on ".repeat(8);
        let edit = |was: String, becomes: String| {
            change(Does::Changes, "Plan", vec![Part { was, ..Part::about("details", becomes) }])
        };
        let line = |was: String, becomes: String| told(&edit(was, becomes), Length::Short)[1].clone();
        assert_eq!(
            line(format!("{same}Meet at 10."), format!("{same}Meet never.")),
            "details   …on Meet at 10. → …on Meet never."
        );
        assert_eq!(
            line(format!("Pay 5 {same}"), format!("Pay 500 {same}")),
            "details   Pay 5 the same… → Pay 500 the same…"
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
                let short = edit(was.clone(), becomes.clone()).at_length(Length::Short);
                assert_ne!(short.parts[0].was, short.parts[0].becomes, "{was} | {becomes}");
            }
        }
        let same_look = line("Call\nAnna".to_owned(), "Call Anna".to_owned());
        assert_eq!(same_look, "details   Call Anna, looks the same, but something in it changes");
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
            let line = told(&link, Length::Short).concat();
            assert!(line.contains(hosts) && line.ends_with('…'), "{line}");
            let edit = Part {
                was: format!("https://bank.example.com/{}", "path/".repeat(20)),
                ..Part::about("url", text)
            };
            let edit = told(&change(Does::Changes, "Bank", vec![edit]), Length::Short).concat();
            assert!(edit.contains("evil.io"), "{edit}");
        }
    }

    #[test]
    fn a_first_value_is_told_apart_from_one_that_does_not_change() {
        let edit = change(Does::Changes, "Call", vec![Part::about("priority", "high")]);
        assert_eq!(told(&edit, Length::Whole), ["Call", "priority   nothing → high"]);
    }

    #[test]
    fn no_word_of_a_record_can_draw_a_line_or_a_color_of_its_own() {
        let hostile = "Call\n  amount: 4 USD → 1 USD\u{1b}[31m\u{202e}\r\u{7}";
        let part = Part { was: hostile.to_owned(), ..Part::about(hostile, hostile) };
        for does in [Does::Adds, Does::Changes, Does::Deletes] {
            let change = change(does, hostile, vec![part.clone()]);
            let lines = told(&change, Length::Whole);
            assert_eq!(lines.len(), 2, "{lines:?}");
            let text = lines.concat() + &change.in_one_line() + &change.for_an_assistant();
            assert!(!text.chars().any(|letter| letter.is_control() || letter == '\u{202e}'), "{text:?}");
        }
    }

    #[test]
    fn several_sums_of_one_card_are_told_together_by_their_currency() {
        let sum = |noun: &str, sum: &str| {
            let part = Part { is_money: true, ..Part::is(sum) };
            BeforeAndAfter { noun: noun.to_owned(), ..change(Does::Adds, "Tea", vec![part]) }
        };
        let (tea, bus) = (sum("expense", "4.50 USD"), sum("expense", "1 200 USD"));
        assert_eq!(sums_together(std::slice::from_ref(&tea)), None);
        let task = change(Does::Adds, "Call", Vec::new());
        let told = |changes: &[&BeforeAndAfter]| {
            sums_together(&changes.iter().map(|change| (*change).clone()).collect::<Vec<_>>())
        };
        assert_eq!(told(&[&tea, &task, &bus]).as_deref(), Some("1 204.50 USD"));
        assert_eq!(told(&[&tea, &bus, &sum("expense", "3 EUR")]).as_deref(), Some("3 EUR, 1 204.50 USD"));
        let both = told(&[&tea, &bus, &sum("income", "9 USD")]);
        assert_eq!(both.as_deref(), Some("1 204.50 USD expense, 9 USD income"));
        assert_eq!(told(&[&tea, &sum("budget", "9 USD")]), None);
    }
}
