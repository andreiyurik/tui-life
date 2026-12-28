use crate::files::{FileNow, FileType, name_of};
use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::Path;

const MARKS: &[&str] = &[
    "copy",
    "final",
    "draft",
    "old",
    "new",
    "backup",
    "bak",
    "edited",
    "version",
    "ver",
    "rev",
    "v",
    "копия",
    "финал",
    "финальный",
    "финальная",
    "итог",
    "итоговый",
    "итоговая",
    "черновик",
    "старый",
    "старая",
    "новый",
    "новая",
    "бэкап",
    "версия",
    "правки",
];
const BEFORE_A_CHANGE: &[&str] = &["before", "до", "перед"];
const LONGEST_REASON: usize = 4;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Family {
    pub newest: usize,
    pub older: Vec<usize>,
}

fn is_number(word: &str, lengths: std::ops::RangeInclusive<usize>) -> bool {
    lengths.contains(&word.len()) && word.bytes().all(|byte| byte.is_ascii_digit())
}

fn is_date(words: &[String]) -> bool {
    match words {
        [year, month, day] if is_number(year, 4..=4) => is_number(month, 1..=2) && is_number(day, 1..=2),
        [day, month, year] => is_number(day, 1..=2) && is_number(month, 1..=2) && is_number(year, 4..=4),
        [whole] => is_number(whole, 8..=8) && (whole.starts_with("20") || whole.starts_with("19")),
        _ => false,
    }
}

fn ends_with_a_date(words: &[String]) -> Option<usize> {
    [3, 1].into_iter().find(|length| words.len() >= *length && is_date(&words[words.len() - length..]))
}

fn is_a_mark(word: &str) -> bool {
    let numbered = ["v", "ver", "rev"].iter().filter_map(|start| word.strip_prefix(start));
    MARKS.contains(&word) || numbered.into_iter().any(|rest| is_number(rest, 1..=3))
}

fn without_marks(words: &[String]) -> &[String] {
    let mut left = words;
    while let Some((last, before)) = left.split_last() {
        let is_counted = is_number(last, 1..=2)
            && (ends_with_a_date(before).is_some() || before.last().is_some_and(|word| is_a_mark(word)));
        left = match ends_with_a_date(left) {
            Some(length) => &left[..left.len() - length],
            None if is_counted || is_a_mark(last) => before,
            None => break,
        };
    }
    let reason = left.iter().skip(1).position(|word| BEFORE_A_CHANGE.contains(&word.as_str()));
    match reason.map(|at| at + 1) {
        Some(at) if left.len() < words.len() && left.len() - at <= LONGEST_REASON => &left[..at],
        _ => left,
    }
}

fn without_a_count(stem: &str) -> &str {
    let inside = stem.strip_suffix(')').and_then(|rest| rest.rsplit_once('('));
    inside.filter(|(_, count)| is_number(count, 1..=3)).map_or(stem, |(rest, _)| rest)
}

pub fn without_version(name: &str) -> String {
    let (stem, ending) = name.rsplit_once('.').unwrap_or((name, ""));
    let stem = stem.to_lowercase();
    let ending = ending.to_lowercase();
    let plain = without_a_count(stem.trim());
    let words: Vec<String> = plain
        .split(|letter: char| !letter.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    match without_marks(&words) {
        [] => format!("{stem}.{ending}"),
        left => format!("{}.{ending}", left.join(" ")),
    }
}

pub fn has_versions(file_type: FileType) -> bool {
    matches!(file_type, FileType::Table | FileType::Document)
}

pub fn families(files: &[FileNow]) -> Vec<Family> {
    let mut families: Vec<Family> = Vec::new();
    let mut known: HashMap<(Option<&Path>, String), usize> = HashMap::new();
    for (at, file) in files.iter().enumerate() {
        if !has_versions(file.file_type) {
            families.push(Family { newest: at, older: Vec::new() });
            continue;
        }
        match known.entry((file.path.parent(), without_version(&name_of(&file.path)))) {
            Entry::Occupied(family) => families[*family.get()].older.push(at),
            Entry::Vacant(place) => {
                place.insert(families.len());
                families.push(Family { newest: at, older: Vec::new() });
            }
        }
    }
    families
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::Timestamp;
    use std::path::PathBuf;

    fn same(one: &str, other: &str) -> bool {
        without_version(one) == without_version(other)
    }

    #[test]
    fn dates_counts_and_words_of_a_copy_do_not_make_another_file() {
        for (one, other) in [
            ("Plan.xlsx", "Plan v2.xlsx"),
            ("Plan.xlsx", "plan_2026-12-10_6.xlsx"),
            ("План.xlsx", "План_до_правок_2026-12-10_3.xlsx"),
            ("План.xlsx", "План_до_аудита_2026-12-09.xlsx"),
            ("Report.docx", "Report (3).docx"),
            ("Report.docx", "Report - copy.docx"),
            ("Report.docx", "Report final 2.docx"),
            ("Договор.docx", "Договор финальный.docx"),
            ("Budget v1.2.ods", "Budget rev3.ods"),
            ("Letter 10.12.2026.pdf", "Letter 20261211.pdf"),
        ] {
            assert!(same(one, other), "{one} and {other}");
        }
    }

    #[test]
    fn different_files_stay_apart() {
        for (one, other) in [
            ("Prices 2026.csv", "Prices 2027.csv"),
            ("Chapter 1.md", "Chapter 2.md"),
            ("Plan.xlsx", "Plan.docx"),
            ("2026-12-10.md", "2026-12-11.md"),
            ("Invoice 2026-11.pdf", "Invoice 2026-12.pdf"),
            ("Final.md", "Copy.md"),
            ("Путь до моря.md", "Путь до гор.md"),
        ] {
            assert!(!same(one, other), "{one} and {other}");
        }
    }

    #[test]
    fn the_newest_file_stands_for_its_older_ones_in_the_same_folder() {
        let file = |path: &str, second| FileNow {
            path: PathBuf::from(path),
            file_type: FileType::of(Path::new(path)),
            size: 1,
            changed: Timestamp::from_second(second).unwrap(),
        };
        let files = [
            file("/a/Plan.xlsx", 9),
            file("/b/Plan.xlsx", 8),
            file("/a/Plan v2.xlsx", 7),
            file("/a/Notes.xlsx", 6),
            file("/a/Plan v1.xlsx", 5),
        ];
        let families = families(&files);
        let told: Vec<_> = families.iter().map(|one| (files[one.newest].name(), one.older.len())).collect();
        let expected = [("Plan.xlsx", 2), ("Plan.xlsx", 0), ("Notes.xlsx", 0)];
        assert_eq!(told, expected.map(|(name, older)| (name.to_owned(), older)));
        let photos = [file("/a/sea v2.jpg", 2), file("/a/sea v1.jpg", 1)];
        assert_eq!(super::families(&photos).len(), 2, "every photo counts");
    }
}
