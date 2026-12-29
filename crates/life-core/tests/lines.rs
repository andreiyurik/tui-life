use jiff::civil::{Date, date, time};
use life_core::capture::{Known, Target, parse_into, refusal};
use serde::Deserialize;

const TODAY: Date = date(2026, 12, 29);

#[derive(Deserialize)]
struct Line {
    line: String,
    before: String,
    now: String,
}

fn lines() -> Vec<Line> {
    serde_json::from_str(include_str!("lines.json")).unwrap()
}

fn told(line: &str) -> String {
    let known = Known::default();
    let target = Target { day: Some(TODAY), now: Some(time(12, 0, 0, 0)), ..Target::default() };
    match parse_into(line, &target, TODAY, &known) {
        _ if refusal(line, TODAY, &known).is_some() => "refused".to_owned(),
        Some(capture) => capture.told(TODAY),
        None => "nothing".to_owned(),
    }
}

#[test]
fn every_line_reads_as_the_table_says() {
    let wrong: Vec<String> = lines()
        .iter()
        .filter(|one| told(&one.line) != one.now)
        .map(|one| format!("{:?}\n  wanted {}\n  got    {}", one.line, one.now, told(&one.line)))
        .collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn a_line_changed_only_when_it_became_a_value_a_task_or_a_reason() {
    for one in lines().iter().filter(|one| one.before != one.now) {
        let became = one.now.as_str();
        let is_a_value = became.contains("measurement") || became.starts_with("target: ");
        let was_a_shelf = ["film: ", "book: ", "article: "].iter().any(|shelf| one.before.starts_with(shelf));
        let is_a_marked_task = was_a_shelf && became.starts_with("task: ");
        assert!(is_a_value || is_a_marked_task || became == "refused", "{:?} became {became}", one.line);
    }
}
