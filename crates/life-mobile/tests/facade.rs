use jiff::civil::{Date, date};
use life_mobile::{Care, DayPage, EntryLine, Life, LifeError, LineKind, Measured, Panel, Shelf, examples};
use std::fs;
use std::sync::Arc;

const TODAY: Date = date(2026, 12, 27);
const DEVICE: &str = "phone-test";

struct Phone {
    folder: tempfile::TempDir,
    life: Arc<Life>,
}

impl Phone {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let life = open(&folder, DEVICE);
        Self { folder, life }
    }

    fn with_samples() -> Self {
        let phone = Self::new();
        phone.life.fill_with_samples(TODAY).unwrap();
        phone
    }

    fn add(&self, text: &str) -> String {
        self.add_on(text, TODAY)
    }

    fn add_on(&self, text: &str, day: Date) -> String {
        self.life.add(text.to_owned(), day, TODAY).unwrap()
    }

    fn panel(&self) -> Panel {
        self.life.panel(TODAY).unwrap()
    }

    fn day(&self, day: Date) -> DayPage {
        self.life.day(day, TODAY).unwrap()
    }

    fn entry(&self, text: &str) -> EntryLine {
        let home = self.panel().home;
        let mut lines = home.entries.into_iter().chain(home.leftovers);
        lines.find(|entry| entry.text == text).unwrap_or_else(|| panic!("{text} is not shown"))
    }
}

fn open(folder: &tempfile::TempDir, device: &str) -> Arc<Life> {
    Life::open(folder.path().to_str().unwrap().to_owned(), device.to_owned()).unwrap()
}

fn texts(page: &DayPage) -> Vec<&str> {
    page.entries.iter().map(|entry| entry.text.as_str()).collect()
}

#[test]
fn an_empty_phone_tells_how_to_begin_and_has_no_reminder() {
    let phone = Phone::new();
    let panel = phone.panel();
    assert!(panel.is_empty && !panel.can_remind && panel.marks.is_empty());
    assert_eq!(panel.first_steps[0], "weight 82.4");
    assert_eq!(phone.life.reminder(TODAY), Ok(None));
    assert!(!phone.folder.path().join("events").exists());
}

#[test]
fn a_line_is_understood_before_it_is_saved_and_saved_in_the_shared_layout() {
    let phone = Phone::new();
    let understood = phone.life.understand("Позвонить маме tomorrow".to_owned(), TODAY, TODAY).unwrap();
    let preview = understood.preview.unwrap();
    assert_eq!((preview.kind.as_str(), preview.summary.as_str()), ("task", "Позвонить маме"));
    assert_eq!(preview.day, Some(date(2026, 12, 28)));
    assert!(phone.panel().is_empty);
    assert_eq!(phone.add("Позвонить маме tomorrow"), "Added task: Позвонить маме, tomorrow");
    let files: Vec<_> =
        fs::read_dir(phone.folder.path().join("events").join(DEVICE)).unwrap().flatten().collect();
    let log = files.iter().find(|file| file.path().extension().is_some_and(|end| end == "jsonl")).unwrap();
    let line: serde_json::Value =
        serde_json::from_str(fs::read_to_string(log.path()).unwrap().lines().next().unwrap()).unwrap();
    assert_eq!((&line["by"], &line["fields"]["text"]), (&"me".into(), &"Позвонить маме".into()));
    assert!(line["id"].as_str().unwrap().ends_with(DEVICE));
}

#[test]
fn a_command_without_its_values_shows_an_example_and_is_not_saved() {
    let phone = Phone::new();
    let understood = phone.life.understand("weight".to_owned(), TODAY, TODAY).unwrap();
    assert_eq!((understood.preview, understood.hint.as_deref()), (None, Some("Try: weight 82.4")));
    assert!(matches!(phone.life.add("weight".into(), TODAY, TODAY), Err(LifeError::Refused { .. })));
    assert!(matches!(phone.life.add("  ".into(), TODAY, TODAY), Err(LifeError::Refused { .. })));
}

#[test]
fn every_example_is_understood() {
    let phone = Phone::with_samples();
    for example in examples() {
        let line = example.line.replace("mono", "bank").replace("uah", "usd");
        let understood = phone.life.understand(line.clone(), TODAY, TODAY).unwrap();
        assert!(understood.preview.is_some(), "{line}");
    }
}

#[test]
fn a_suggestion_gives_the_whole_new_line() {
    let phone = Phone::with_samples();
    let understood = phone.life.understand("coffee 4 usd #ea".to_owned(), TODAY, TODAY).unwrap();
    assert_eq!(understood.suggestions[0].line, "coffee 4 usd #eating-out ");
}

#[test]
fn a_task_is_finished_reopened_undone_and_redone() {
    let phone = Phone::new();
    phone.add("Buy bread");
    let reference = phone.entry("Buy bread").reference;
    assert_eq!(phone.life.finish_or_reopen(reference.clone(), TODAY).unwrap(), "Finished: Buy bread");
    assert!(phone.entry("Buy bread").is_done);
    assert_eq!(phone.life.undo().unwrap().as_deref(), Some("Undone: Buy bread"));
    assert!(!phone.entry("Buy bread").is_done);
    assert_eq!(phone.life.redo().unwrap().as_deref(), Some("Redone: Buy bread"));
    assert_eq!(phone.life.finish_or_reopen(reference, TODAY).unwrap(), "Open again: Buy bread");
}

#[test]
fn a_task_moves_to_another_day_and_the_calendar_marks_it() {
    let phone = Phone::new();
    phone.add("Buy bread");
    let friday = date(2027, 1, 1);
    let reference = phone.entry("Buy bread").reference;
    let said = phone.life.move_entry(reference, friday, TODAY).unwrap();
    assert_eq!(said, "Moved to Friday 1 January 2027: Buy bread");
    assert_eq!(texts(&phone.day(friday)), ["Buy bread"]);
    assert!(phone.day(TODAY).entries.is_empty());
    let marks = phone.panel().marks;
    assert_eq!((marks.len(), marks[0].day, marks[0].tasks), (1, friday, 1));
}

#[test]
fn a_leftover_finished_today_belongs_to_today() {
    let phone = Phone::new();
    let before = date(2026, 12, 20);
    phone.add_on("Old task", before);
    let leftover = phone.panel().home.leftovers[0].clone();
    phone.life.finish_leftover(leftover.reference, TODAY).unwrap();
    assert!(phone.panel().home.leftovers.is_empty());
    assert_eq!(texts(&phone.day(TODAY)), ["Old task"]);
}

#[test]
fn an_entry_is_renamed_and_dropped() {
    let phone = Phone::new();
    phone.add("Buy bred");
    let reference = phone.entry("Buy bred").reference;
    phone.life.rename_entry(reference.clone(), " Buy  bread ".to_owned()).unwrap();
    assert!(phone.life.rename_entry(reference.clone(), " ".to_owned()).is_err());
    assert_eq!(phone.life.drop_entry(reference.clone()).unwrap(), "Dropped: Buy bread");
    assert!(phone.panel().home.entries.is_empty());
    assert!(phone.life.drop_entry("nothing".to_owned()).is_err());
}

#[test]
fn a_bill_is_told_without_loose_words() {
    let phone = Phone::new();
    let line = "bill Rent 800 usd monthly @12-29";
    let preview = phone.life.understand(line.to_owned(), TODAY, TODAY).unwrap().preview.unwrap();
    assert_eq!(preview.summary, "Rent, 800 USD every month");
    assert_eq!(preview.day, Some(date(2026, 12, 29)));
    let said = phone.life.add(line.to_owned(), TODAY, TODAY).unwrap();
    assert_eq!(said, "Added bill: Rent, 800 USD every month, Tuesday 29 December");
}

#[test]
fn paying_a_bill_adds_the_expense_and_moves_the_bill_as_one_change() {
    let phone = Phone::with_samples();
    let before = phone.panel().money;
    let bill = before.bills[0].clone();
    let said = phone.life.pay(bill.reference.clone(), bill.next, TODAY).unwrap();
    assert_eq!(said, "Paid Hosting, next on 29 January 2027");
    assert!(phone.life.pay(bill.reference.clone(), bill.next, TODAY).is_err());
    let after = phone.panel().money;
    assert_eq!((after.recent[0].text.as_str(), after.recent[0].amount.as_str()), ("Hosting", "24 USD"));
    phone.life.undo().unwrap();
    assert_eq!(phone.panel().money, before);
}

#[test]
fn a_habit_is_checked_and_undone_by_its_name() {
    let phone = Phone::with_samples();
    let habit = phone.panel().home.habits[0].clone();
    assert_eq!(phone.life.check_or_uncheck(habit.reference, TODAY).unwrap(), "Done today: Train");
    assert!(phone.panel().home.habits[0].done_today);
    assert_eq!(phone.life.undo().unwrap().as_deref(), Some("Undone: Train"));
}

#[test]
fn a_habit_with_an_amount_is_checked_as_a_whole_day_and_keeps_its_portions() {
    let phone = Phone::with_samples();
    let water = || phone.panel().home.habits.iter().find(|habit| habit.title == "Water").unwrap().clone();
    assert_eq!((water().often.as_str(), water().done_today), ("3/8 glasses, every day", false));
    let press = || phone.life.check_or_uncheck(water().reference, TODAY).unwrap();
    assert_eq!(press(), "Done today: Water");
    assert_eq!((water().often.as_str(), water().done_today), ("8/8 glasses, every day", true));
    assert_eq!(press(), "Not done today: Water");
    assert_eq!((water().often.as_str(), water().done_today), ("3/8 glasses, every day", false));
}

#[test]
fn a_book_changes_its_shelf_there_and_back() {
    let phone = Phone::new();
    phone.add("book Dune by Frank Herbert");
    let item = || phone.panel().library.items[0].clone();
    for (shelf, said) in [
        (Shelf::Now, "Started: Dune"),
        (Shelf::Done, "Finished: Dune"),
        (Shelf::Want, "Back on the list: Dune"),
    ] {
        assert_eq!(phone.life.put_item(item().reference, shelf, TODAY).unwrap(), said);
        assert_eq!((item().shelf, item().finished.is_some()), (shelf, shelf == Shelf::Done));
        assert!(phone.life.put_item(item().reference, shelf, TODAY).is_err());
    }
}

#[test]
fn several_measurements_are_saved_together_and_a_wrong_one_saves_nothing() {
    let phone = Phone::new();
    let measured = |name: &str, value: &str| Measured { name: name.to_owned(), value: value.to_owned() };
    let wrong = phone.life.measure(vec![measured("weight", "82"), measured("waist", "wide")], TODAY);
    assert!(wrong.is_err() && phone.panel().is_empty);
    assert!(phone.life.measure(vec![measured("weight", " ")], TODAY).is_err());
    let values = vec![measured("weight", "82,4"), measured("neck", ""), measured("waist", "90")];
    assert_eq!(phone.life.measure(values, TODAY).unwrap(), "Added Weight 82.4 kg, Waist 90 cm");
    let titles: Vec<String> =
        phone.panel().health.measures.into_iter().map(|measure| measure.title).collect();
    assert_eq!(titles, ["Weight", "Waist"]);
    phone.life.undo().unwrap();
    assert!(phone.panel().health.measures.is_empty());
}

#[test]
fn every_need_says_what_a_tap_does() {
    let phone = Phone::with_samples();
    let needs = phone.panel().home.needs;
    let care = |part: &str| needs.iter().find(|need| need.text.contains(part)).map(|need| need.care.clone());
    assert!(matches!(care("Hosting"), Some(Care::Pay { .. })));
    assert_eq!(care("Measure"), Some(Care::Measure));
    assert_eq!(care("Look back"), Some(Care::Review));
}

#[test]
fn the_weekly_review_goes_away_once_it_is_written() {
    let phone = Phone::with_samples();
    let review = phone.panel().review;
    assert!(review.is_due);
    let empty = phone.life.write_review(review.week, " ".into(), String::new(), String::new());
    assert!(empty.is_err());
    phone.life.write_review(review.week, "Slept well".into(), String::new(), "Rest".into()).unwrap();
    let written = phone.panel().review;
    assert!(!written.is_due);
    assert_eq!((written.went_well.as_str(), written.focus.as_str()), ("Slept well", "Rest"));
}

#[test]
fn a_reminder_exists_only_when_something_deserves_it() {
    let phone = Phone::new();
    phone.add("Buy bread");
    assert_eq!(phone.life.reminder(TODAY), Ok(None));
    phone.add("bill Rent 800 usd monthly @12-29");
    let lines = phone.life.reminder(TODAY).unwrap().unwrap().lines;
    assert_eq!(lines, ["Rent is due in 2 days, 800 USD"]);
    assert_eq!(phone.life.reminder(date(2026, 12, 20)), Ok(None));
}

#[test]
fn a_day_shows_its_bill_and_a_later_repeat_is_only_expected() {
    let phone = Phone::new();
    phone.add("bill Rent 800 usd monthly @12-29");
    let on = |day: Date| phone.day(day).dues.first().map(|due| (due.kind, due.is_expected));
    assert_eq!(on(date(2026, 12, 29)), Some((LineKind::Bill, false)));
    assert_eq!(on(date(2027, 1, 29)), Some((LineKind::Bill, true)));
}

#[test]
fn samples_never_mix_with_real_data() {
    let phone = Phone::new();
    phone.add("Buy bread");
    assert!(phone.life.fill_with_samples(TODAY).is_err());
    assert_eq!(phone.panel().home.entries.len(), 1);
}

#[test]
fn a_new_phone_reads_what_the_old_one_wrote_and_writes_to_its_own_folder() {
    let phone = Phone::new();
    phone.add("Buy bread");
    let newer = open(&phone.folder, "phone-next");
    newer.add("Buy milk".into(), TODAY, TODAY).unwrap();
    assert_eq!(newer.panel(TODAY).unwrap().home.entries.len(), 2);
    assert_eq!(phone.panel().home.entries.len(), 2);
    assert!(phone.folder.path().join("events/phone-next").exists());
}
