use crate::event::Change;
use crate::fields;
use crate::rank;
use crate::store::{Record, Store};
use crate::text::one_line;
use serde_json::Value;

pub const ABOUT: &str = "about";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub reference: String,
    pub text: String,
    order: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct About {
    pub lines: Vec<Line>,
}

impl Line {
    fn read(record: &Record) -> Option<Self> {
        let text = |name: &str| record.fields.get(name).and_then(Value::as_str).map(str::to_owned);
        Some(Self {
            reference: record.reference.clone(),
            text: text("text")?,
            order: text("order").unwrap_or_else(|| rank::of_creation(&record.created)),
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comes {
    AsItWas(usize),
    Moved(usize),
    Rewritten(usize),
    New,
}

impl About {
    pub fn of(store: &Store) -> Self {
        let mut lines: Vec<Line> = store.records(ABOUT).filter_map(Line::read).collect();
        lines.sort_by(|one, other| (&one.order, &one.reference).cmp(&(&other.order, &other.reference)));
        Self { lines }
    }

    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    pub fn text(&self) -> String {
        self.lines.iter().map(|line| line.text.as_str()).collect::<Vec<_>>().join("\n")
    }

    pub fn changes_to(&self, text: &str) -> Vec<Change> {
        if text == self.text() {
            return Vec::new();
        }
        let as_it_is = |line: &str| self.lines.iter().any(|one| one.text == line);
        let written = |line: &str| if as_it_is(line) { line.to_owned() } else { one_line(line) };
        let wanted: Vec<String> = text.lines().map(written).filter(|line| !line.is_empty()).collect();
        let comes = self.where_from(&wanted);
        let stays = |at: usize| {
            comes.iter().any(|one| {
                matches!(one, Comes::AsItWas(from) | Comes::Moved(from) | Comes::Rewritten(from) if *from == at)
            })
        };
        let gone = self.lines.iter().enumerate().filter(|(at, _)| !stays(*at));
        let mut changes: Vec<Change> =
            gone.map(|(_, line)| Change::drop(ABOUT, line.reference.as_str())).collect();
        let places = self.places(&comes, &wanted);
        for ((text, comes), place) in wanted.iter().zip(comes).zip(places) {
            match comes {
                Comes::AsItWas(_) => {}
                Comes::Moved(from) => {
                    changes.push(Change::set(ABOUT, &self.lines[from].reference, fields! { "order": place }));
                }
                Comes::Rewritten(from) => {
                    changes.push(Change::set(ABOUT, &self.lines[from].reference, fields! { "text": text }));
                }
                Comes::New => {
                    changes.push(Change::create(ABOUT, fields! { "text": text, "order": place }));
                }
            }
        }
        changes
    }

    fn where_from(&self, wanted: &[String]) -> Vec<Comes> {
        let before: Vec<&str> = self.lines.iter().map(|line| line.text.as_str()).collect();
        let mut comes = vec![Comes::New; wanted.len()];
        let mut free: Vec<usize> = (0..before.len()).collect();
        let kept = in_the_same_order(&before, wanted);
        for (from, to) in &kept {
            comes[*to] = Comes::AsItWas(*from);
        }
        free.retain(|at| !kept.iter().any(|(from, _)| from == at));
        for (to, text) in wanted.iter().enumerate() {
            if comes[to] == Comes::New
                && let Some(at) = free.iter().position(|at| before[*at] == text)
            {
                comes[to] = Comes::Moved(free.remove(at));
            }
        }
        let mut first = 0;
        for end in kept.iter().copied().chain([(before.len(), wanted.len())]) {
            let mut between = free.iter().copied().filter(|at| (first..end.0).contains(at));
            let start = kept.iter().rfind(|(from, _)| *from < end.0).map_or(0, |(_, to)| to + 1);
            for one in comes[start..end.1].iter_mut().filter(|one| **one == Comes::New) {
                let Some(from) = between.next() else { break };
                *one = Comes::Rewritten(from);
            }
            first = end.0 + 1;
        }
        comes
    }

    fn places(&self, comes: &[Comes], wanted: &[String]) -> Vec<String> {
        let own = |one: &Comes| match one {
            Comes::AsItWas(from) | Comes::Rewritten(from) => Some(self.lines[*from].order.clone()),
            Comes::Moved(_) | Comes::New => None,
        };
        let mut places: Vec<String> = Vec::new();
        while places.len() < comes.len() {
            let at = places.len();
            if let Some(own) = own(&comes[at]) {
                places.push(own);
                continue;
            }
            let end = comes[at..].iter().position(|one| own(one).is_some()).map(|more| at + more);
            let below = end.and_then(|end| own(&comes[end]));
            let new = wanted[at..end.unwrap_or(comes.len())].iter().map(String::as_str);
            places.extend(rank::several(places.last().map(String::as_str), below.as_deref(), new));
        }
        places
    }
}

fn in_the_same_order(before: &[&str], wanted: &[String]) -> Vec<(usize, usize)> {
    let mut longest = vec![vec![0_u32; wanted.len() + 1]; before.len() + 1];
    for (from, one) in before.iter().enumerate().rev() {
        for (to, other) in wanted.iter().enumerate().rev() {
            longest[from][to] = if one == other {
                longest[from + 1][to + 1] + 1
            } else {
                longest[from + 1][to].max(longest[from][to + 1])
            };
        }
    }
    let (mut from, mut to) = (0, 0);
    let mut kept = Vec::new();
    while from < before.len() && to < wanted.len() {
        if before[from] == wanted[to] {
            kept.push((from, to));
            (from, to) = (from + 1, to + 1);
        } else if longest[from + 1][to] >= longest[from][to + 1] {
            from += 1;
        } else {
            to += 1;
        }
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Author;
    use tempfile::TempDir;

    struct Home {
        _folder: TempDir,
        store: Store,
    }

    impl Home {
        fn new() -> Self {
            let folder = TempDir::new().unwrap();
            let store = Store::open(folder.path(), "desktop").unwrap();
            Self { _folder: folder, store }
        }

        fn write(&mut self, text: &str) -> usize {
            let changes = About::of(&self.store).changes_to(text);
            let count = changes.len();
            self.store.commit(Author::Me, changes).unwrap();
            count
        }

        fn text(&self) -> String {
            About::of(&self.store).text()
        }

        fn reference(&self, text: &str) -> String {
            let about = About::of(&self.store);
            about.lines.iter().find(|line| line.text == text).unwrap().reference.clone()
        }
    }

    #[test]
    fn one_line_of_the_text_is_one_record_and_only_what_changed_is_written() {
        let mut home = Home::new();
        assert_eq!(home.write("I work from home\n\n  Two   children \nNo meat\n"), 3);
        assert_eq!(home.text(), "I work from home\nTwo children\nNo meat");
        assert_eq!(home.write("I work from home\nTwo children\nNo meat"), 0);
        let children = home.reference("Two children");
        assert_eq!(home.write("I work from home\nThree children\nNo meat"), 1);
        assert_eq!(home.reference("Three children"), children);
        assert_eq!(home.write("I work from home\nI sleep badly\nThree children\nNo meat"), 1);
        assert_eq!(home.text(), "I work from home\nI sleep badly\nThree children\nNo meat");
        let meat = home.reference("No meat");
        assert_eq!(home.write("No meat\nI work from home\nI sleep badly\nThree children"), 1);
        assert_eq!(home.reference("No meat"), meat);
        assert_eq!(home.write(""), 4);
        assert!(About::of(&home.store).is_empty());
    }

    #[test]
    fn a_line_written_elsewhere_while_the_note_was_open_stays() {
        let mut home = Home::new();
        home.write("One\nTwo");
        let opened = About::of(&home.store);
        home.write("One\nTwo\nFrom the phone");
        home.store.commit(Author::Me, opened.changes_to("One more\nTwo")).unwrap();
        assert_eq!(home.text(), "One more\nTwo\nFrom the phone");
    }

    #[test]
    fn a_line_i_rewrote_is_kept_when_another_device_deleted_it_meanwhile() {
        let mut home = Home::new();
        home.write("One\nTwo");
        let opened = About::of(&home.store);
        home.write("Two");
        home.store.commit(Author::Me, opened.changes_to("One, rewritten\nTwo")).unwrap();
        assert_eq!(home.text(), "One, rewritten\nTwo");
    }

    #[test]
    fn a_line_with_odd_spaces_changes_only_when_it_is_edited() {
        let mut home = Home::new();
        let odd = ["Two  spaces  kept", "   padded   "];
        let create = |text| Change::create(ABOUT, fields! { "text": text, "order": "a" });
        home.store.commit(Author::Me, odd.map(create).to_vec()).unwrap();
        let text = home.text();
        assert_eq!(home.write(&text), 0);
        home.store.undo(Author::Me).unwrap();
        home.store.commit(Author::Me, vec![create(odd[0])]).unwrap();
        assert_eq!(home.write(&format!("{}\nNew", odd[0])), 1);
        assert_eq!(home.text(), format!("{}\nNew", odd[0]));
    }

    #[test]
    fn a_line_without_a_place_stands_where_it_was_written() {
        let mut home = Home::new();
        home.write("One\nTwo");
        let proposed = Change::create(ABOUT, fields! { "text": "Three" });
        home.store.commit(Author::Llm, vec![proposed]).unwrap();
        home.write("One\nTwo\nThree\nFour");
        assert_eq!(home.text(), "One\nTwo\nThree\nFour");
    }

    #[test]
    fn any_row_of_edits_gives_the_text_as_written_and_undo_gives_it_back() {
        let mut seed: u64 = 5;
        let mut pick = |most: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % most
        };
        for _ in 0..12 {
            let mut home = Home::new();
            let mut lines: Vec<String> = Vec::new();
            for _ in 0..25 {
                let before = lines.clone();
                for _ in 0..=pick(3) {
                    let at = pick(lines.len() + 1);
                    match pick(4) {
                        0 | 1 => lines.insert(at, format!("line {}", pick(9))),
                        2 if at < lines.len() => lines[at] = format!("word {}", pick(9)),
                        3 if at < lines.len() => {
                            let line = lines.remove(at);
                            let to = pick(lines.len() + 1);
                            lines.insert(to, line);
                        }
                        _ => drop((at < lines.len()).then(|| lines.remove(at))),
                    }
                }
                let changed = home.write(&lines.join("\n"));
                assert_eq!(home.text(), lines.join("\n"), "from {before:?}");
                assert!(changed <= 2 * 3 + 2, "{changed} changes from {before:?} to {lines:?}");
                if changed > 0 && pick(3) == 0 {
                    home.store.undo(Author::Me).unwrap();
                    assert_eq!(home.text(), before.join("\n"));
                    lines = before;
                }
            }
        }
    }
}
