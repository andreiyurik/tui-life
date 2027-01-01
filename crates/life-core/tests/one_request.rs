use jiff::civil::{Date, date};
use life_core::event::{Fields, Value, json};
use life_core::store::{TakenBack, WhyItStays};
use life_core::{Author, Change, Origin, Store, fields};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);

fn open(root: &Path, device: &str) -> Store {
    Store::open(root, device).unwrap()
}

fn task(text: &str) -> Change {
    Change::set("entry", text, fields! { "type": "task", "text": text, "state": "open", "day": TODAY })
}

fn set(own: &str, fields: Fields) -> Change {
    Change::set("entry", own, fields)
}

fn save(store: &mut Store, said: &str, changes: Vec<Change>) {
    let origin = Origin::of("the assistant in Life").said_in(Some(said));
    store.commit_from(Author::Llm, Some(origin), |_| Ok(changes)).unwrap();
}

fn value(store: &Store, own: &str, name: &str) -> Option<Value> {
    store.record("entry", own)?.fields.get(name).cloned()
}

fn all_of(store: &Store) -> BTreeMap<String, Fields> {
    store.records("entry").map(|record| (record.reference.clone(), record.fields.clone())).collect()
}

fn names(told: &TakenBack) -> (Vec<&str>, Vec<(&str, WhyItStays)>) {
    let changed = told.changed.iter().map(|change| change.text.as_str()).collect();
    let stays = told.stays.iter().map(|staying| (staying.change.text.as_str(), staying.why)).collect();
    (changed, stays)
}

struct Home {
    folder: TempDir,
    store: Store,
}

fn home() -> Home {
    let folder = TempDir::new().unwrap();
    let mut store = open(folder.path(), "desktop");
    store.commit(Author::Me, vec![task("dentist"), task("phone"), task("walk")]).unwrap();
    Home { folder, store }
}

#[test]
fn everything_saved_for_one_request_goes_back_at_once_and_comes_again() {
    let Home { folder, mut store } = home();
    let before = all_of(&store);
    save(&mut store, "one", vec![set("dentist", fields! { "day": "2027-01-01" })]);
    save(&mut store, "one", vec![set("phone", fields! { "state": "done" }), task("lunch")]);
    save(&mut store, "two", vec![set("walk", fields! { "minutes": 30 })]);
    let after = all_of(&store);
    let told = store.undo_said("one").unwrap();
    assert_eq!(told.told(), "Taken back: all 3");
    let mut expected = before;
    expected.get_mut("walk").unwrap().extend(fields! { "minutes": 30 });
    assert_eq!(all_of(&store), expected);
    assert!(store.undo_said("one").unwrap().is_nothing());
    assert_eq!(store.redo_said("one").unwrap().told(), "Done again: all 3");
    assert_eq!(all_of(&store), after);
    assert_eq!(all_of(&open(folder.path(), "desktop")), after);
    assert!(store.redo_said("one").unwrap().is_nothing());
    assert_eq!(store.undo_said("one").unwrap().changed.len(), 2);
}

#[test]
fn what_the_person_changed_after_the_request_stays_and_is_named() {
    let Home { folder: _folder, mut store } = home();
    save(&mut store, "one", vec![set("dentist", fields! { "day": "2027-01-01" })]);
    save(&mut store, "one", vec![set("phone", fields! { "state": "done" })]);
    save(&mut store, "one", vec![set("walk", fields! { "minutes": 30 })]);
    store.commit(Author::Me, vec![set("dentist", fields! { "day": "2027-01-04" })]).unwrap();
    store.commit(Author::Me, vec![set("phone", fields! { "priority": "high" })]).unwrap();
    let told = store.undo_said("one").unwrap();
    assert_eq!(told.told(), "Taken back: 2 of 3. dentist stays, you changed it after");
    assert_eq!(value(&store, "dentist", "day"), Some(json!("2027-01-04")));
    assert_eq!(value(&store, "phone", "state"), Some(json!("open")));
    assert_eq!(value(&store, "phone", "priority"), Some(json!("high")));
    assert_eq!(value(&store, "walk", "minutes"), None);
    let again = store.undo_said("one").unwrap();
    assert_eq!(again.told(), "Nothing was taken back. dentist stays, you changed it after");
}

#[test]
fn a_record_made_by_the_request_stays_once_anything_of_it_was_changed() {
    let Home { folder: _folder, mut store } = home();
    save(&mut store, "one", vec![task("lunch")]);
    store.commit(Author::Me, vec![set("lunch", fields! { "minutes": 45 })]).unwrap();
    let told = store.undo_said("one").unwrap();
    assert_eq!(names(&told), (vec![], vec![("lunch", WhyItStays::ChangedByThePerson)]));
    store.undo(Author::Me).unwrap();
    assert_eq!(store.undo_said("one").unwrap().told(), "Taken back: lunch");
    assert!(store.record("entry", "lunch").is_none());
}

#[test]
fn a_change_of_another_device_or_of_another_request_counts_as_newer() {
    let Home { folder, mut store } = home();
    save(&mut store, "one", vec![set("dentist", fields! { "day": "2027-01-01" })]);
    save(&mut store, "one", vec![set("walk", fields! { "day": "2027-01-01" })]);
    let mut phone = open(folder.path(), "phone");
    phone.commit(Author::Me, vec![set("dentist", fields! { "day": "2027-01-02" })]).unwrap();
    save(&mut store, "two", vec![set("walk", fields! { "day": "2027-01-03" })]);
    let told = store.undo_said("one").unwrap();
    let expected =
        vec![("walk", WhyItStays::ChangedByAnAssistant), ("dentist", WhyItStays::ChangedByThePerson)];
    assert_eq!(names(&told), (vec![], expected));
    assert_eq!(store.undo_said("two").unwrap().changed.len(), 1);
    assert_eq!(value(&store, "walk", "day"), Some(json!("2027-01-01")));
}

#[test]
fn a_list_stays_while_a_newer_task_is_in_it() {
    let Home { folder: _folder, mut store } = home();
    let garden = fields! { "title": "Garden", "state": "active" };
    save(&mut store, "one", vec![Change::set("list", "garden", garden)]);
    store.commit(Author::Me, vec![set("walk", fields! { "list": "garden" })]).unwrap();
    let told = store.undo_said("one").unwrap();
    assert_eq!(told.told(), "Nothing was taken back. Garden stays, something newer needs it");
    store.undo(Author::Me).unwrap();
    assert_eq!(store.undo_said("one").unwrap().told(), "Taken back: Garden");
}

#[test]
fn a_task_does_not_go_back_into_a_list_that_is_gone() {
    let Home { folder: _folder, mut store } = home();
    for name in ["garden", "house"] {
        let list = fields! { "title": name, "state": "active" };
        store.commit(Author::Me, vec![Change::set("list", name, list)]).unwrap();
    }
    store.commit(Author::Me, vec![set("walk", fields! { "list": "garden" })]).unwrap();
    save(&mut store, "one", vec![set("walk", fields! { "list": "house" })]);
    store.commit(Author::Me, vec![Change::drop("list", "garden")]).unwrap();
    let told = store.undo_said("one").unwrap();
    assert_eq!(names(&told).1, [("walk", WhyItStays::NeededByAnother)]);
    assert_eq!(value(&store, "walk", "list"), Some(json!("house")));
}

#[test]
fn a_repeat_stays_once_one_of_its_dates_was_finished() {
    let Home { folder: _folder, mut store } = home();
    save(&mut store, "one", vec![set("walk", fields! { "repeat": "every day" })]);
    save(&mut store, "two", vec![set("walk", fields! { "priority": "high" })]);
    store.commit(Author::Me, vec![set("walk/2026-12-27", fields! { "state": "done" })]).unwrap();
    assert_eq!(store.undo_said("two").unwrap().told(), "Taken back: walk");
    assert_eq!(names(&store.undo_said("one").unwrap()).1, [("walk", WhyItStays::ChangedByThePerson)]);
}

#[test]
fn doing_a_request_again_never_revives_what_the_person_deleted() {
    let Home { folder: _folder, mut store } = home();
    store.commit(Author::Me, vec![Change::drop("entry", "walk")]).unwrap();
    store.commit(Author::Me, vec![task("walk")]).unwrap();
    save(&mut store, "one", vec![set("walk", fields! { "minutes": 30 })]);
    store.undo_said("one").unwrap();
    store.undo(Author::Me).unwrap();
    assert!(store.record("entry", "walk").is_none());
    assert_eq!(names(&store.redo_said("one").unwrap()).1, [("walk", WhyItStays::NeededByAnother)]);
    assert!(store.record("entry", "walk").is_none());
}

#[test]
fn what_an_assistant_took_back_for_a_request_is_brought_back_with_it() {
    let Home { folder: _folder, mut store } = home();
    save(&mut store, "one", vec![set("dentist", fields! { "day": "2027-01-01" })]);
    let origin = Some(Origin::of("the assistant in Life").said_in(Some("two")));
    store.undo_from(Author::Llm, origin, |_| Ok(())).unwrap();
    assert_eq!(value(&store, "dentist", "day"), Some(json!(TODAY)));
    assert_eq!(store.undo_said("two").unwrap().told(), "Taken back: dentist");
    assert_eq!(value(&store, "dentist", "day"), Some(json!("2027-01-01")));
    assert_eq!(store.redo_said("two").unwrap().told(), "Done again: dentist");
    assert_eq!(value(&store, "dentist", "day"), Some(json!(TODAY)));
}

fn undo_by_the_assistant(store: &mut Store, said: &str) {
    let origin = Some(Origin::of("the assistant in Life").said_in(Some(said)));
    store.undo_from(Author::Llm, origin, |_| Ok(())).unwrap();
}

#[test]
fn what_a_request_saved_and_took_back_itself_does_not_come_back_with_its_undo() {
    let Home { folder: _folder, mut store } = home();
    let before = all_of(&store);
    save(&mut store, "one", vec![task("wrong")]);
    undo_by_the_assistant(&mut store, "one");
    save(&mut store, "one", vec![task("right")]);
    let after = all_of(&store);
    assert_eq!(store.undo_said("one").unwrap().told(), "Taken back: right");
    assert_eq!(all_of(&store), before);
    assert_eq!(store.redo_said("one").unwrap().told(), "Done again: right");
    assert_eq!(all_of(&store), after);
    save(&mut store, "two", vec![set("walk", fields! { "minutes": 30 })]);
    undo_by_the_assistant(&mut store, "two");
    store.redo(Author::Llm).unwrap();
    assert_eq!(value(&store, "walk", "minutes"), Some(json!(30)));
    assert_eq!(store.undo_said("two").unwrap().told(), "Taken back: walk");
    assert_eq!(all_of(&store), after);
}

#[test]
fn a_request_taken_back_on_two_devices_comes_again_once() {
    let Home { folder, mut store } = home();
    save(&mut store, "one", vec![task("lunch")]);
    let other = TempDir::new().unwrap();
    for name in ["desktop", "laptop"] {
        let (from, to) = (folder.path().join("events").join(name), other.path().join("events").join(name));
        fs::create_dir_all(&to).unwrap();
        for file in fs::read_dir(&from).into_iter().flatten().map(Result::unwrap) {
            fs::copy(file.path(), to.join(file.file_name())).unwrap();
        }
    }
    open(other.path(), "laptop").undo_said("one").unwrap();
    store.undo_said("one").unwrap();
    let to = folder.path().join("events/laptop");
    fs::create_dir_all(&to).unwrap();
    for file in fs::read_dir(other.path().join("events/laptop")).unwrap().map(Result::unwrap) {
        fs::copy(file.path(), to.join(file.file_name())).unwrap();
    }
    assert_eq!(store.redo_said("one").unwrap().told(), "Done again: lunch");
    assert!(store.record("entry", "lunch").is_some());
}

#[test]
fn one_undo_on_a_page_still_takes_back_one_save() {
    let Home { folder: _folder, mut store } = home();
    save(&mut store, "one", vec![set("dentist", fields! { "day": "2027-01-01" })]);
    save(&mut store, "one", vec![set("walk", fields! { "day": "2027-01-01" })]);
    store.undo(Author::Me).unwrap();
    assert_eq!(value(&store, "walk", "day"), Some(json!(TODAY)));
    assert_eq!(value(&store, "dentist", "day"), Some(json!("2027-01-01")));
    assert_eq!(store.undo_said("one").unwrap().told(), "Taken back: dentist");
}

#[derive(Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
struct OriginOfAnOlderLife {
    from: String,
    approved: bool,
    request: Option<String>,
}

#[test]
fn a_life_that_knows_no_requests_still_reads_every_line() {
    let Home { folder, mut store } = home();
    let origin = Origin::of("an app").approved().answering("question").said_in(Some("one"));
    store.commit_from(Author::Llm, Some(origin), |_| Ok(vec![task("lunch")])).unwrap();
    store.undo_said("one").unwrap();
    let log = fs::read_dir(folder.path().join("events/desktop")).unwrap();
    let log = log.map(|entry| entry.unwrap().path()).find(|path| path.extension().is_some()).unwrap();
    let text = fs::read_to_string(&log).unwrap();
    let origins: Vec<OriginOfAnOlderLife> = text
        .lines()
        .filter_map(|line| serde_json::from_str::<Value>(line).unwrap().get("origin").cloned())
        .map(|origin| serde_json::from_value(origin).unwrap())
        .collect();
    let approved = OriginOfAnOlderLife {
        from: "an app".to_owned(),
        approved: true,
        request: Some("question".to_owned()),
    };
    assert_eq!(origins, [approved, OriginOfAnOlderLife::default()]);
    let with_a_word_of_tomorrow = text.replace("\"said\":", "\"word_of_tomorrow\":1,\"said\":");
    assert_ne!(with_a_word_of_tomorrow, text);
    fs::write(&log, with_a_word_of_tomorrow).unwrap();
    let store = open(folder.path(), "desktop");
    assert!(store.issues().is_empty(), "{:?}", store.issues());
    assert!(store.record("entry", "lunch").is_none());
}

const NAMES: [&str; 3] = ["a", "b", "c"];
const FIELDS: [&str; 2] = ["minutes", "details"];

type Write = (usize, Option<usize>, Option<i64>);

struct Save {
    said: Option<usize>,
    is_mine: bool,
    is_from_the_page: bool,
    writes: Vec<Write>,
    is_alive: bool,
    undoes: Option<usize>,
}

#[derive(Default)]
struct Model {
    saves: Vec<Save>,
    taken_back: Vec<(usize, usize)>,
}

impl Model {
    fn lives(&self, at: usize) -> bool {
        let is_undone = self.saves.iter().any(|undo| undo.undoes == Some(at) && undo.is_alive);
        self.saves[at].is_alive && !is_undone
    }

    fn living(&self, from: usize) -> impl DoubleEndedIterator<Item = &Save> {
        (from..self.saves.len()).filter(|at| self.lives(*at)).map(|at| &self.saves[at])
    }

    fn writes_of(&self, at: usize) -> Vec<Write> {
        let own = self.saves[at].undoes.unwrap_or(at);
        let is_an_edit = |name: usize| {
            let before = (0..own).rev().filter(|at| self.lives(*at));
            let mut before = before.flat_map(|at| &self.saves[at].writes);
            before.find(|(known, ..)| *known == name).is_some_and(|write| !matches!(write, (_, None, None)))
        };
        let whole_unless_an_edit =
            |(name, field, value): &Write| (*name, field.filter(|_| is_an_edit(*name)), *value);
        self.saves[own].writes.iter().map(whole_unless_an_edit).collect()
    }

    fn records(&self) -> BTreeMap<usize, BTreeMap<usize, i64>> {
        self.records_if_whole().expect("every change has its record")
    }

    fn records_if_whole(&self) -> Option<BTreeMap<usize, BTreeMap<usize, i64>>> {
        let mut records: BTreeMap<usize, BTreeMap<usize, i64>> = BTreeMap::new();
        for save in self.living(0) {
            for (name, field, value) in &save.writes {
                match (field, value) {
                    (None, None) => {
                        records.remove(name);
                    }
                    (None, Some(_)) => {
                        records.insert(*name, BTreeMap::new());
                    }
                    (Some(field), Some(value)) => {
                        records.get_mut(name)?.insert(*field, *value);
                    }
                    (Some(field), None) => {
                        records.get_mut(name)?.remove(field);
                    }
                }
            }
        }
        Some(records)
    }

    fn last_on_the_page(&self) -> Option<usize> {
        let last = (0..self.saves.len()).rfind(|at| self.saves[*at].is_from_the_page && self.lives(*at))?;
        self.is_in_the_way(last).is_none().then_some(last)
    }

    fn is_in_the_way(&self, at: usize) -> Option<WhyItStays> {
        let own = self.writes_of(at);
        let overlaps = |save: &&Save| {
            save.writes.iter().any(|(name, field, _)| {
                own.iter().any(|(own_name, own_field, _)| {
                    name == own_name && (field.is_none() || own_field.is_none() || field == own_field)
                })
            })
        };
        let later = self.living(at + 1).rev().find(overlaps)?;
        Some(if later.is_mine { WhyItStays::ChangedByThePerson } else { WhyItStays::ChangedByAnAssistant })
    }

    fn take_back(&mut self, said: usize) -> (usize, Vec<WhyItStays>) {
        let (mut changed, mut stays) = (0, Vec::new());
        for at in (0..self.saves.len()).rev() {
            if self.saves[at].said != Some(said) || !self.lives(at) {
                continue;
            }
            match self.is_in_the_way(at) {
                Some(why) => stays.push(why),
                None => {
                    self.saves[at].is_alive = false;
                    if self.records_if_whole().is_none() {
                        self.saves[at].is_alive = true;
                        stays.push(WhyItStays::NeededByAnother);
                        continue;
                    }
                    self.taken_back.push((at, self.saves.len()));
                    changed += 1;
                }
            }
        }
        (changed, stays)
    }

    fn do_again(&mut self, said: usize) -> (usize, usize) {
        let (mut changed, mut stays) = (0, 0);
        for (at, when) in std::mem::take(&mut self.taken_back).into_iter().rev() {
            if self.saves[at].said != Some(said) {
                self.taken_back.push((at, when));
                continue;
            }
            let own = self.writes_of(at);
            let is_changed_since = self.living(when).any(|save| {
                save.writes.iter().any(|(name, field, _)| {
                    own.iter().any(|(own_name, own_field, _)| {
                        name == own_name && (field.is_none() || own_field.is_none() || field == own_field)
                    })
                })
            });
            self.saves[at].is_alive = !is_changed_since;
            if is_changed_since || self.records_if_whole().is_none() {
                self.saves[at].is_alive = false;
                self.taken_back.push((at, when));
                stays += 1;
            } else {
                changed += 1;
            }
        }
        self.taken_back.sort_by_key(|(_, when)| *when);
        (changed, stays)
    }
}

fn change_of((name, field, value): &Write) -> Change {
    let value_of = |field: usize, value: Option<i64>| match (field, value) {
        (_, None) => Value::Null,
        (0, Some(value)) => json!(value),
        (_, Some(value)) => json!(value.to_string()),
    };
    match (field, value) {
        (None, None) => Change::drop("entry", NAMES[*name]),
        (None, Some(_)) => {
            let mut fields = fields! { "type": "task", "text": NAMES[*name], "state": "open" };
            fields.extend(FIELDS.map(|name| (name.to_owned(), Value::Null)));
            set(NAMES[*name], fields)
        }
        (Some(field), value) => {
            let mut fields = Fields::new();
            fields.insert(FIELDS[*field].to_owned(), value_of(*field, *value));
            set(NAMES[*name], fields)
        }
    }
}

#[test]
fn taking_back_and_doing_again_follow_a_simple_model_in_any_order() {
    for start in 0..200_u64 {
        let mut seed = start;
        let mut random = |most: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % most
        };
        let folder = TempDir::new().unwrap();
        let (mut desktop, mut phone) = (open(folder.path(), "desktop"), open(folder.path(), "phone"));
        let mut model = Model::default();
        for step in 0..40 {
            let place = format!("start {start}, step {step}");
            match random(12) {
                0 | 1 => {
                    let said = random(3);
                    let (changed, stays) = model.take_back(said);
                    let told = desktop.undo_said(&said.to_string()).unwrap();
                    assert_eq!(told.changed.len(), changed, "{place}");
                    assert_eq!(names(&told).1.iter().map(|(_, why)| *why).collect::<Vec<_>>(), stays);
                }
                2 => {
                    let said = random(3);
                    let told = desktop.redo_said(&said.to_string()).unwrap();
                    let expected = model.do_again(said);
                    assert_eq!((told.changed.len(), told.stays.len()), expected, "{place}");
                }
                3 => {
                    if let Some(at) = model.last_on_the_page() {
                        desktop.undo(Author::Me).unwrap();
                        model.saves[at].is_alive = false;
                    }
                }
                4 | 5 => {
                    let Some(at) = model.last_on_the_page() else { continue };
                    let said = random(3);
                    undo_by_the_assistant(&mut desktop, &said.to_string());
                    if random(3) == 0 {
                        desktop.redo(Author::Llm).unwrap();
                    } else if model.saves[at].said == Some(said) {
                        model.saves[at].is_alive = false;
                    } else {
                        model.saves.push(Save {
                            said: Some(said),
                            is_mine: false,
                            is_from_the_page: false,
                            writes: Vec::new(),
                            is_alive: true,
                            undoes: Some(at),
                        });
                    }
                }
                _ => {
                    let who = random(5);
                    let mut writes: Vec<Write> = Vec::new();
                    let records = model.records();
                    for name in 0..NAMES.len() {
                        if random(2) == 0 {
                            continue;
                        }
                        let value = random(90) as i64 + 1;
                        writes.push(match (records.contains_key(&name), random(6)) {
                            (false, _) => (name, None, Some(value)),
                            (true, 0) => (name, None, None),
                            (true, 1) => (name, Some(random(2)), None),
                            (true, _) => (name, Some(random(2)), Some(value)),
                        });
                    }
                    if writes.is_empty() {
                        continue;
                    }
                    let changes: Vec<Change> = writes.iter().map(change_of).collect();
                    desktop.refresh().unwrap();
                    phone.refresh().unwrap();
                    match who {
                        3 => drop(desktop.commit(Author::Me, changes).unwrap()),
                        4 => drop(phone.commit(Author::Me, changes).unwrap()),
                        said => save(&mut desktop, &said.to_string(), changes),
                    }
                    let said = (who < 3).then_some(who);
                    let is_from_the_page = who != 4;
                    model.saves.push(Save {
                        said,
                        is_mine: who >= 3,
                        is_from_the_page,
                        writes,
                        is_alive: true,
                        undoes: None,
                    });
                }
            }
            desktop.refresh().unwrap();
            let shown: BTreeMap<String, Fields> = all_of(&desktop);
            let expected: BTreeMap<String, Fields> = model
                .records()
                .into_iter()
                .map(|(name, values)| {
                    let mut fields = fields! { "type": "task", "text": NAMES[name], "state": "open" };
                    for (field, value) in values {
                        let value = if field == 0 { json!(value) } else { json!(value.to_string()) };
                        fields.insert(FIELDS[field].to_owned(), value);
                    }
                    (NAMES[name].to_owned(), fields)
                })
                .collect();
            assert_eq!(shown, expected, "{place}");
            assert!(desktop.issues().is_empty(), "{place}: {:?}", desktop.issues());
        }
    }
}
