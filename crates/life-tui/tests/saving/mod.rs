use super::*;
use std::fs;
use std::path::Path;

impl Stage {
    fn small() -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path().join("life"), "desktop").unwrap().with_clock(long_ago);
        let old = fields! { "type": "task", "text": "Old task", "state": "open", "day": TODAY };
        store.commit(Author::Me, vec![Change::create("entry", old)]).unwrap();
        Self::with(folder, store, (80, 24), Page::Cockpit, false)
    }

    fn events(&self) -> PathBuf {
        self.folder.path().join("life/events/desktop")
    }

    fn block_saving(&self) {
        fs::rename(self.events().join(".lock"), self.events().join(".aside")).unwrap();
        fs::create_dir(self.events().join(".lock")).unwrap();
    }

    fn allow_saving(&self) {
        fs::remove_dir(self.events().join(".lock")).unwrap();
        fs::rename(self.events().join(".aside"), self.events().join(".lock")).unwrap();
    }

    pub fn footer(&self) -> String {
        let text = self.app.text();
        let mut lines = text.lines().rev().map(str::trim);
        let last = lines.next().unwrap_or_default();
        lines.next().filter(|told| !told.is_empty()).unwrap_or(last).to_owned()
    }

    fn texts(&self) -> Vec<String> {
        let store = Store::open(self.folder.path().join("life"), "desktop").unwrap();
        store.records("entry").map(|record| record.fields["text"].as_str().unwrap().to_owned()).collect()
    }
}

fn wait_a_few_seconds(stage: &Stage) {
    stage.app.idle(Duration::from_secs(6));
    stage.settle();
}

#[test]
fn a_line_that_could_not_be_saved_stays_until_it_is() {
    let stage = Stage::small();
    stage.block_saving();
    stage.press(&["a"]);
    stage.enter("A long  thought");
    assert_eq!(stage.ui.capture_text(), "A long  thought");
    assert!(stage.ui.is_typing() && stage.footer().starts_with("Not saved: "), "{}", stage.footer());
    stage.allow_saving();
    stage.press(&["enter"]);
    assert!(!stage.ui.is_typing() && stage.shows("Main task: A long thought, today"));
    assert_eq!(stage.texts().len(), 2);
}

#[test]
fn a_new_title_and_a_form_keep_what_was_typed_too() {
    let stage = Stage::small();
    let old = stage.ui.screen().with(|screen| screen.data.today.entries[0].reference.clone());
    stage.select(RowId::Entry(old));
    stage.block_saving();
    stage.press(&["i"]);
    stage.enter(" with more words");
    assert_eq!(stage.ui.capture_text(), "Old task with more words");
    stage.press(&["escape", "e", "tab"]);
    stage.enter(" from a form");
    assert!(stage.shows("Old task from a form"), "{}", stage.app.text());
    assert!(stage.ui.form_hint().unwrap().starts_with("Not saved: "));
    stage.allow_saving();
    stage.press(&["enter"]);
    assert_eq!(stage.texts(), ["Old task from a form"]);
}

#[test]
fn a_value_typed_in_a_window_of_choices_stays_too() {
    let stage = Stage::small();
    stage.press(&["s", "k", "k", "k", "enter", "enter"]);
    stage.app.type_text("01.01.1990");
    stage.block_saving();
    stage.press(&["enter"]);
    assert!(stage.shows("01.01.1990") && stage.footer().starts_with("Not saved: "), "{}", stage.app.text());
    stage.allow_saving();
    stage.press(&["enter"]);
    assert!(stage.shows("Days of your life") && stage.shows("1 January 1990"), "{}", stage.app.text());
}

#[test]
fn a_problem_stays_until_the_next_key() {
    let stage = Stage::small();
    stage.block_saving();
    stage.press(&["a"]);
    stage.enter("Thought");
    wait_a_few_seconds(&stage);
    assert!(stage.footer().starts_with("Not saved: "), "{}", stage.footer());
    stage.press(&["x"]);
    assert!(!stage.footer().starts_with("Not saved: "), "{}", stage.footer());
    assert_eq!(stage.ui.capture_text(), "Thoughtx");
}

#[test]
fn a_damaged_line_leaves_the_key_hints_and_a_small_sign() {
    let stage = Stage::small();
    let hints = stage.footer();
    fs::write(stage.events().join("2020-01.jsonl"), "not json\n").unwrap();
    wait_a_few_seconds(&stage);
    let footer = stage.footer();
    assert!(footer.ends_with("1 problem: life check"), "{footer}");
    assert_eq!(footer.split("   ").next(), hints.split("   ").next());
}

fn move_folder(stage: &Stage, from: &str, to: &str) {
    let place = |name: &str| Path::join(stage.folder.path(), name);
    fs::rename(place(from), place(to)).unwrap();
}

#[test]
fn a_folder_that_disappears_is_told_and_what_was_shown_stays() {
    let stage = Stage::small();
    move_folder(&stage, "life", "moved");
    wait_a_few_seconds(&stage);
    assert!(stage.footer().starts_with("Cannot read your data: the folder is gone"), "{}", stage.footer());
    assert!(stage.shows("Old task"));
    stage.press(&["a"]);
    stage.enter("Thought");
    assert_eq!(stage.ui.capture_text(), "Thought");
    wait_a_few_seconds(&stage);
    assert!(stage.footer().starts_with("Not saved: the folder is gone"), "{}", stage.footer());
    assert!(!stage.folder.path().join("life").exists());
    move_folder(&stage, "moved", "life");
    wait_a_few_seconds(&stage);
    assert!(!stage.footer().contains("Cannot read"), "{}", stage.footer());
    stage.press(&["enter"]);
    assert_eq!(stage.texts().len(), 2);
}

#[test]
fn a_birth_date_without_its_day_shows_the_form_it_wants() {
    let stage = Stage::small();
    stage.press(&["a"]);
    stage.enter("born 1990");
    assert_eq!((stage.ui.capture_text().as_str(), stage.texts().len()), ("born 1990", 1));
    assert!(stage.ui.capture_preview().contains("like born 1990-05-31"));
    assert!(stage.footer().starts_with("Not saved. Write your birth date"), "{}", stage.footer());
    stage.enter("-05-31");
    assert!(stage.shows("your birth date is 31 May 1990") && !stage.ui.is_typing(), "{}", stage.app.text());
}
