use crate::phone::{DEVICE, Phone, TODAY, open, texts};
use jiff::civil::{Date, date};
use life_core::capture::RECIPES;
use life_mobile::{Care, LifeError, Measured, Said, Shelf, StepBack, first_lines};
use std::fs;

#[test]
fn an_empty_phone_tells_how_to_begin_and_has_no_reminder() {
    let phone = Phone::new();
    let panel = phone.panel();
    assert!(panel.is_empty && !panel.can_remind && panel.marks.is_empty());
    assert_eq!(first_lines(), ["Call Anna tomorrow at 10", "coffee 4 usd #food", "weight 82.4"]);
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
    for recipe in RECIPES {
        let line = recipe.example.replace("mono", "bank").replace("uah", "usd");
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
    assert_eq!(phone.life.mark_entry(reference.clone(), true, TODAY).unwrap().text, "Finished: Buy bread");
    assert!(phone.entry("Buy bread").is_done);
    let undone = phone.undo();
    assert_eq!(undone.text, "Undone: Buy bread");
    assert!(!phone.entry("Buy bread").is_done);
    let StepBack::Redo { change } = undone.back else { panic!("{undone:?}") };
    let redone = phone.life.redo(change).unwrap();
    assert_eq!(redone.text, "Redone: Buy bread");
    assert_eq!(phone.life.mark_entry(reference, false, TODAY).unwrap().text, "Open again: Buy bread");
}

#[test]
fn an_action_says_the_state_it_wants_and_never_turns_back_what_another_device_did() {
    let phone = Phone::new();
    phone.add("Buy bread");
    let reference = phone.entry("Buy bread").reference;
    phone.life.mark_entry(reference.clone(), true, TODAY).unwrap();
    let again = phone.life.mark_entry(reference, true, TODAY).unwrap();
    assert_eq!((again.text.as_str(), again.back), ("Already done: Buy bread", StepBack::Nothing));
    assert!(phone.entry("Buy bread").is_done);
}

#[test]
fn a_task_moves_to_another_day_and_the_calendar_marks_it() {
    let phone = Phone::new();
    phone.add("Buy bread");
    let friday = date(2027, 1, 1);
    let reference = phone.entry("Buy bread").reference;
    let said = phone.life.move_entry(reference, friday, TODAY).unwrap();
    assert_eq!(said.text, "Moved to Friday 1 January 2027: Buy bread");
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
    let leftover = phone.entry("Old task");
    assert_eq!(leftover.late.as_deref(), Some("from 7 days ago"));
    phone.life.mark_entry(leftover.reference, true, TODAY).unwrap();
    assert_eq!(texts(&phone.day(TODAY)), ["Old task"]);
}

#[test]
fn an_entry_is_renamed_and_dropped() {
    let phone = Phone::new();
    phone.add("Buy bred");
    let reference = phone.entry("Buy bred").reference;
    phone.life.rename_entry(reference.clone(), " Buy  bread ".to_owned()).unwrap();
    assert!(phone.life.rename_entry(reference.clone(), " ".to_owned()).is_err());
    assert_eq!(phone.life.drop_entry(reference.clone()).unwrap().text, "Dropped: Buy bread");
    assert!(phone.day(TODAY).entries.is_empty());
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
    assert_eq!(said.text, "Added bill: Rent, 800 USD every month, Tuesday 29 December");
}

#[test]
fn paying_a_bill_adds_the_expense_and_moves_the_bill_as_one_change() {
    let phone = Phone::with_samples();
    let before = phone.panel().money;
    let bill = before.bills[0].clone();
    let said = phone.life.pay(bill.reference.clone(), bill.next, TODAY).unwrap();
    assert_eq!(said.text, "Paid Hosting, next on 29 January 2027");
    assert!(phone.life.pay(bill.reference.clone(), bill.next, TODAY).is_err());
    let after = phone.panel().money;
    assert_eq!(
        after.bills.iter().find(|next| next.reference == bill.reference).unwrap().next,
        date(2027, 1, 29)
    );
    assert_ne!(after.net_worth, before.net_worth);
    phone.undo();
    assert_eq!(phone.panel().money, before);
}

#[test]
fn a_habit_is_checked_and_undone_by_its_name() {
    let phone = Phone::with_samples();
    let habit = phone.panel().home.habits[0].clone();
    assert_eq!(phone.life.press_habit(habit.reference, false, TODAY).unwrap().text, "Done: Train");
    assert!(phone.panel().home.habits[0].done_today);
    assert_eq!(phone.undo().text, "Undone: Train");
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
        assert_eq!(phone.life.put_item(item().reference, shelf, TODAY).unwrap().text, said);
        assert_eq!(item().shelf, shelf);
        assert_eq!(phone.panel().library.finished_this_year, i32::from(shelf == Shelf::Done));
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
    assert_eq!(phone.life.measure(values, TODAY).unwrap().text, "Added Weight 82.4 kg, Waist 90 cm");
    let titles: Vec<String> =
        phone.panel().health.measures.into_iter().map(|measure| measure.title).collect();
    assert_eq!(titles, ["Weight", "Waist"]);
    phone.undo();
    assert!(phone.panel().health.measures.is_empty());
}

#[test]
fn every_need_says_what_a_tap_does() {
    let phone = Phone::with_samples();
    let needs = phone.panel().home.needs;
    let care = |part: &str| needs.iter().find(|need| need.text.contains(part)).map(|need| need.care.clone());
    assert!(matches!(care("Hosting"), Some(Care::Pay { .. })));
    assert_eq!(care("Measure"), Some(Care::Measure { name: "waist".to_owned() }));
    assert_eq!(care("Look back"), Some(Care::Review));
}

#[test]
fn the_weekly_review_goes_away_once_it_is_written() {
    let phone = Phone::with_samples();
    let review = phone.panel().review;
    let is_asked = || phone.panel().home.needs.iter().any(|need| need.care == Care::Review);
    assert!(is_asked());
    let empty = phone.life.write_review(review.week, " ".into(), String::new(), String::new());
    assert!(empty.is_err());
    phone.life.write_review(review.week, "Slept well".into(), String::new(), "Rest".into()).unwrap();
    let written = phone.panel().review;
    assert!(!is_asked());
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
    let on = |day: Date| phone.day(day).dues.first().map(|due| (due.bill.is_some(), due.is_expected));
    assert_eq!(on(date(2026, 12, 29)), Some((true, false)));
    assert_eq!(on(date(2027, 1, 29)), Some((false, true)));
}

#[test]
fn samples_never_mix_with_real_data() {
    let phone = Phone::new();
    phone.add("Buy bread");
    assert!(phone.life.fill_with_samples(TODAY).is_err());
    assert_eq!(texts(&phone.day(TODAY)), ["Buy bread"]);
}

#[test]
fn a_new_phone_reads_what_the_old_one_wrote_and_writes_to_its_own_folder() {
    let phone = Phone::new();
    phone.add("Buy bread");
    let newer = open(&phone.folder, "phone-next");
    newer.add("Buy milk".into(), TODAY, TODAY).unwrap();
    assert_eq!(newer.panel(TODAY).unwrap().home.offers.len(), 2);
    assert_eq!(phone.panel().home.offers.len(), 2);
    assert!(phone.folder.path().join("events/phone-next").exists());
}

fn change_of(said: &Said) -> String {
    let StepBack::Undo { change } = &said.back else { panic!("{said:?}") };
    change.clone()
}

#[test]
fn an_action_that_saves_nothing_offers_no_undo() {
    let phone = Phone::with_samples();
    phone.keep_state();
    assert_eq!(phone.life.choose_place("Sydney".to_owned()).unwrap().back, StepBack::Nothing);
    phone.add("habit Stretch 10 min");
    let habit = || phone.panel().home.habits.into_iter().find(|habit| habit.title == "Stretch").unwrap();
    phone.add("focus 10m Stretch");
    let focused = phone.life.press_habit(habit().reference, false, TODAY).unwrap();
    assert_eq!(focused.back, StepBack::Nothing, "{focused:?} {:?}", habit());
}

#[test]
fn undo_takes_back_only_the_change_it_was_offered_for() {
    let phone = Phone::new();
    let bread = phone.life.add("Buy bread".into(), TODAY, TODAY).unwrap();
    let milk = phone.life.add("Buy milk".into(), TODAY, TODAY).unwrap();
    assert!(phone.life.undo(Some(change_of(&bread))).is_err());
    assert_eq!(phone.panel().home.offers.len(), 2);
    let undone = phone.life.undo(Some(change_of(&milk))).unwrap();
    assert_eq!(undone.text, "Undone: Buy milk");
    assert!(phone.life.undo(Some(change_of(&milk))).is_err());
    assert_eq!(phone.panel().home.offers.len(), 1);
    phone.undo();
    let StepBack::Redo { change } = undone.back else { panic!("{undone:?}") };
    assert!(phone.life.redo(change).is_err());
    assert!(phone.life.undo(None).is_err());
}
