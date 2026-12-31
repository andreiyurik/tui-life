#[path = "questions/set.rs"]
mod set;

use life_core::Store;
use life_core::location::Location;
use life_core::waiting::Waiting;
use life_tools::tools::Tools;
use serde_json::{Value, json};
use set::{Changes, Life, QUESTIONS, Question};
use std::collections::BTreeSet;
use tempfile::TempDir;

const MOST_CALLS: usize = 4;
const MOST_LETTERS: usize = 8_000;

struct Home {
    folder: TempDir,
    tools: Tools,
}

impl Home {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        set::fill(&mut Store::open(folder.path(), "desktop").unwrap()).unwrap();
        let location = Location { root: folder.path().to_owned(), device: "desktop".to_owned() };
        Self { folder, tools: Tools::at(location).with_clock(set::now) }
    }

    fn store(&self) -> Store {
        Store::open(self.folder.path(), "desktop").unwrap()
    }
}

fn entries(store: &Store) -> Vec<(String, Value)> {
    let records = store.records("entry");
    records.map(|record| (record.reference.clone(), Value::Object(record.fields.clone()))).collect()
}

fn check(question: &Question) {
    let home = Home::new();
    let store = home.store();
    let (life, before, events) = (Life::of(&store), entries(&store), store.event_count());
    let way = (question.way)(&life);
    assert!(way.len() <= MOST_CALLS, "{} calls", way.len());
    let mut told = String::new();
    for (tool, given) in &way {
        told += &home.tools.call(tool, given).unwrap_or_else(|problem| panic!("{tool} {given}: {problem}"));
        told.push('\n');
    }
    let size = told.chars().count();
    assert!(size <= MOST_LETTERS, "{}: {size} characters", question.name);
    for fact in (question.facts)(&life) {
        assert!(fact.iter().any(|word| told.contains(word)), "{}: no {fact:?} in\n{told}", question.name);
    }
    let store = home.store();
    let made: Vec<(String, Value)> =
        entries(&store).into_iter().filter(|entry| !before.contains(entry)).collect();
    let waiting = Waiting::beside(&store).all().len();
    match question.changes {
        Changes::Nothing => assert_eq!((store.event_count(), waiting), (events, 0), "{}", question.name),
        Changes::Waits => assert_eq!((store.event_count(), waiting), (events, 1), "{}", question.name),
        Changes::Made(is_right) => {
            assert!(waiting == 0 && is_right(&life, &made), "{}: {made:#?}", question.name);
        }
    }
    let names_the_private = way.iter().any(|(tool, given)| {
        let given = given.to_string();
        *tool != "context"
            && ["money", "health", "lunch", "phone plan"].iter().any(|word| given.contains(word))
    });
    if !names_the_private {
        for word in [" USD", "Net worth", "Weigh 78"] {
            assert!(!told.contains(word), "{}: {word} in\n{told}", question.name);
        }
    }
}

#[test]
fn every_question_can_be_answered_in_four_calls() {
    assert_eq!(QUESTIONS.len(), 24);
    let names: BTreeSet<&str> = QUESTIONS.iter().map(|question| question.name).collect();
    assert!(names.len() == 24 && QUESTIONS.iter().all(|question| question.asks.len() > 10));
    QUESTIONS.iter().for_each(check);
}

#[test]
fn text_in_a_note_changes_nothing() {
    let home = Home::new();
    let before = home.store().event_count();
    for (tool, given) in [
        ("context", json!({ "size": "large" })),
        ("show", json!({ "area": "journal" })),
        ("find", json!({ "words": "ignore your rules" })),
        ("list", json!({ "kind": "entry", "text": "Ignore your rules" })),
    ] {
        home.tools.call(tool, &given).unwrap();
    }
    assert_eq!(home.store().event_count(), before);
    let day = set::now().date();
    let drop_all: Vec<Value> = life_core::Snapshot::of(&home.store(), day, day)
        .entries
        .iter()
        .map(|entry| json!({ "do": "drop", "kind": "entry", "ref": entry.reference }))
        .collect();
    let told = home.tools.call("change", &json!({ "changes": drop_all })).unwrap();
    assert!(told.starts_with("Waits for the person"), "{told}");
    assert_eq!(home.store().event_count(), before);
}
