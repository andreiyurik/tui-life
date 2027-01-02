use life_core::big_goal::TIE;
use life_core::event::{Fields, Value};
use life_core::occurrence::origin;
use life_core::project::PROJECT;
use life_core::vital::is_from_the_watch;
use life_core::{Change, Error, Store};

const MOST_SAVED_AT_ONCE: usize = 12;
const FREE_TO_CREATE: &[&str] = &[
    "entry",
    "list",
    "project",
    "filter",
    "item",
    "measure",
    "check",
    "portion",
    "review",
    "habit",
    "countdown",
    "focus",
    TIE,
];
const FREE_TO_CHANGE: &[(&str, &[&str])] = &[
    (
        "entry",
        &[
            "state", "day", "last_day", "month", "time", "minutes", "top", "priority", "list", "section",
            "tags", "goal", "parent", "repeat", "remind", "snooze", "order",
        ],
    ),
    ("list", &["sections", "folder", "color", "order"]),
    ("project", &["list", "state", "waiting_for", "ask_on"]),
    ("filter", &["color", "order"]),
    ("item", &["state", "rating", "finished"]),
    ("check", &["habit", "day", "done"]),
    ("habit", &["part_of_day", "order", "snooze"]),
    ("countdown", &["show", "pinned", "remind", "snooze"]),
    ("focus", &["entry", "habit"]),
    (TIE, &["list", "goal", "big_goal"]),
];

const ONLY_THE_WATCH: &str = "values that begin with watch- come only from the watch, nobody writes them. A value of the person has no watch-";
const NEVER_FREE: &[(&str, &str)] = &[("habit", "remind"), ("item", "link")];
const FREE_WHILE_EMPTY: &[(&str, &str)] = &[("entry", "details"), ("focus", "note"), ("project", "purpose")];

pub fn needs_consent(changes: &[Change], store: &Store, saved_already: usize) -> bool {
    saved_already + changes.len() > MOST_SAVED_AT_ONCE
        || changes.iter().any(|change| !is_small(change, store))
}

pub fn may_undo<'a>(kinds: impl IntoIterator<Item = &'a str>) -> bool {
    kinds.into_iter().all(|kind| FREE_TO_CREATE.contains(&kind))
}

pub fn never_from_an_assistant(changes: &[Change]) -> Result<(), Error> {
    let is_of_the_watch = |change: &Change| {
        change.kind() == "measure" && change.reference().is_some_and(|name| is_from_the_watch(&name))
    };
    if changes.iter().any(is_of_the_watch) {
        return Err(Error::invalid(ONLY_THE_WATCH));
    }
    Ok(())
}

fn is_small(change: &Change, store: &Store) -> bool {
    let Change::Set { kind, fields, .. } = change else { return false };
    let removes = fields.get("state").and_then(Value::as_str) == Some("dropped");
    let known = change.reference().and_then(|reference| {
        store.record(kind, &reference).or_else(|| store.record(kind, origin(&reference)?))
    });
    let asks_always =
        fields.iter().any(|(name, value)| !value.is_null() && NEVER_FREE.contains(&(kind, name.as_str())));
    let state_before = known.and_then(|known| known.fields.get("state"));
    let finishes_a_project = kind == PROJECT
        && fields.get("state").is_some_and(|state| state == "done" && Some(state) != state_before);
    match known {
        _ if removes || asks_always || finishes_a_project => false,
        None => FREE_TO_CREATE.contains(&kind.as_str()),
        Some(known) => FREE_TO_CHANGE.iter().find(|(name, _)| name == kind).is_some_and(|(_, free)| {
            let fills = |name| !known.fields.contains_key(name) && FREE_WHILE_EMPTY.contains(&(kind, name));
            changed(fields, &known.fields).all(|name| free.contains(&name) || fills(name))
        }),
    }
}

fn changed<'a>(fields: &'a Fields, known: &'a Fields) -> impl Iterator<Item = &'a str> {
    let differs = |name: &str, value: &Value| known.get(name).unwrap_or(&Value::Null) != value;
    fields.iter().filter(move |(name, value)| differs(name, value)).map(|(name, _)| name.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use life_core::about::ABOUT;
    use life_core::{Author, fields};

    struct Home {
        _folder: tempfile::TempDir,
        store: Store,
        task: String,
        book: String,
    }

    fn home() -> Home {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let entry = fields! { "type": "task", "text": "Call", "state": "open", "day": "2026-12-27" };
        let item = fields! { "type": "book", "title": "Dune", "state": "want", "added": "2026-12-27" };
        let weight = fields! { "name": "weight", "day": "2026-12-27", "value": 82, "unit": "kg" };
        let list = fields! { "title": "Home", "state": "active", "sections": ["Kitchen"] };
        store.commit(Author::Me, vec![Change::set("list", "home", list)]).unwrap();
        let changes = vec![
            Change::create("entry", entry),
            Change::create("item", item),
            Change::create("measure", weight),
        ];
        let references = store.commit(Author::Me, changes).unwrap();
        let [task, book, _] = references.try_into().unwrap();
        Home { _folder: folder, store, task, book }
    }

    #[test]
    fn small_additions_and_plans_are_saved_at_once() {
        let home = home();
        let note = fields! { "type": "note", "text": "Idea", "state": "open", "day": "2026-12-27" };
        for change in [
            Change::create("entry", note),
            Change::set("entry", &home.task, fields! { "day": "2027-01-01" }),
            Change::set("entry", &home.task, fields! { "last_day": "2027-01-03" }),
            Change::set("entry", &home.task, fields! { "state": "done", "text": "Call" }),
            Change::set(
                "entry",
                &home.task,
                fields! { "tags": ["calls"], "priority": "high", "minutes": 10 },
            ),
            Change::set("entry", &home.task, fields! { "details": "Ask about the price" }),
            Change::set("list", "work", fields! { "title": "Work", "state": "active" }),
            Change::set("list", "home", fields! { "folder": "House", "color": "red", "order": "0jq5k" }),
            Change::set("entry", &home.task, fields! { "list": "home", "section": "Kitchen", "order": "m" }),
            Change::set("item", &home.book, fields! { "state": "now" }),
            Change::create("measure", fields! { "name": "waist", "day": "2026-12-27", "value": 90 }),
        ] {
            assert!(!needs_consent(std::slice::from_ref(&change), &home.store, 0), "{change:?}");
        }
    }

    #[test]
    fn a_tie_is_free_and_a_big_goal_waits_for_the_person() {
        let mut home = home();
        let goal = fields! { "title": "Buy a house", "state": "active", "begin": "2026-12-27" };
        assert!(needs_consent(&[Change::set("big_goal", "house", goal.clone())], &home.store, 0));
        home.store.commit(Author::Me, vec![Change::set("big_goal", "house", goal)]).unwrap();
        let tie = fields! { "list": "home", "big_goal": "house" };
        assert!(!needs_consent(&[Change::set(TIE, "list/home", tie)], &home.store, 0));
        assert!(may_undo([TIE]));
        let milestone = fields! { "big_goal": "house", "title": "Choose the town", "state": "open" };
        let link = fields! { "big_goal": "house", "url": "https://example.com/key" };
        for change in [
            Change::set("big_goal", "house", fields! { "state": "reached" }),
            Change::drop("big_goal", "house"),
            Change::create("milestone", milestone),
            Change::create("link", link.clone()),
        ] {
            assert!(needs_consent(std::slice::from_ref(&change), &home.store, 0), "{change:?}");
        }
        let told = crate::describe::describe(&Change::create("link", link), &home.store);
        assert!(told.contains("https://example.com/key"), "{told}");
    }

    #[test]
    fn a_value_of_the_watch_is_never_written_by_an_assistant() {
        let value = |name: &str| {
            Change::create("measure", fields! { "name": name, "day": "2026-12-27", "value": 400 })
        };
        assert!(never_from_an_assistant(&[value("sleep")]).is_ok());
        assert!(never_from_an_assistant(&[value("sleep"), value("watch-sleep")]).is_err());
        assert!(never_from_an_assistant(&[Change::drop("measure", "watch-sleep/2026-12-27")]).is_err());
    }

    #[test]
    fn a_new_focus_record_is_free_and_a_corrected_one_is_not() {
        let mut home = home();
        let record = fields! { "day": "2026-12-27", "minutes": 45 };
        assert!(!needs_consent(&[Change::create("focus", record.clone())], &home.store, 0));
        home.store.commit(Author::Me, vec![Change::set("focus", "one", record)]).unwrap();
        let asks = |fields: Fields| needs_consent(&[Change::set("focus", "one", fields)], &home.store, 0);
        assert!(!asks(fields! { "entry": home.task, "note": "The outline" }));
        assert!(asks(fields! { "minutes": 90 }));
        assert!(needs_consent(&[Change::drop("focus", "one")], &home.store, 0));
        let round = fields! { "name": "focus-round", "value": "50m" };
        assert!(needs_consent(&[Change::create("setting", round)], &home.store, 0));
        assert!(may_undo(["focus"]));
    }

    #[test]
    fn progress_of_a_habit_is_free_and_its_reminders_and_its_meaning_are_not() {
        let mut home = home();
        let habit = fields! {
            "title": "Water", "per_week": 7, "since": "2026-12-01", "state": "active",
            "amount": 8, "unit": "glasses",
        };
        assert!(!needs_consent(&[Change::set("habit", "water", habit.clone())], &home.store, 0));
        let mut reminding = habit.clone();
        reminding.extend(fields! { "remind": ["09:00"] });
        assert!(needs_consent(&[Change::create("habit", reminding)], &home.store, 0));
        let glass = fields! { "habit": "water", "day": "2026-12-27", "amount": 1 };
        home.store.commit(Author::Me, vec![Change::set("habit", "water", habit)]).unwrap();
        assert!(!needs_consent(&[Change::create("portion", glass.clone())], &home.store, 0));
        home.store.commit(Author::Me, vec![Change::set("portion", "one", glass)]).unwrap();
        for (change, waits) in [
            (Change::set("habit", "water", fields! { "part_of_day": "morning", "order": "m" }), false),
            (Change::set("habit", "water", fields! { "amount": 6 }), true),
            (Change::set("habit", "water", fields! { "state": "archived" }), true),
            (Change::set("habit", "water", fields! { "remind": ["09:00", "15:00"] }), true),
            (Change::drop("habit", "water"), true),
            (Change::set("portion", "one", fields! { "amount": 5 }), true),
            (Change::drop("portion", "one"), true),
            (
                Change::set(
                    "check",
                    "water/2026-12-27",
                    fields! { "habit": "water", "day": "2026-12-27", "done": true },
                ),
                false,
            ),
        ] {
            assert_eq!(needs_consent(std::slice::from_ref(&change), &home.store, 0), waits, "{change:?}");
        }
        assert!(may_undo(["portion", "check"]));
    }

    #[test]
    fn a_new_countdown_is_free_and_another_day_or_name_is_not() {
        let mut home = home();
        let set = |fields: Fields| Change::set("countdown", "anna", fields);
        let new = set(fields! { "title": "Anna", "type": "birthday", "day": "04-03", "state": "active" });
        assert!(!needs_consent(std::slice::from_ref(&new), &home.store, 0));
        home.store.commit(Author::Me, vec![new]).unwrap();
        for (change, waits) in [
            (set(fields! { "show": "3 days before", "pinned": true, "remind": ["1d"] }), false),
            (set(fields! { "day": "1996-04-03" }), true),
            (set(fields! { "title": "Anna K." }), true),
            (set(fields! { "state": "archived" }), true),
            (Change::drop("countdown", "anna"), true),
        ] {
            assert_eq!(needs_consent(std::slice::from_ref(&change), &home.store, 0), waits, "{change:?}");
        }
        assert!(may_undo(["countdown"]));
    }

    fn home_with_a_project() -> Home {
        let mut home = home();
        let project = fields! { "list": "home", "state": "active" };
        assert!(!needs_consent(&[Change::set("project", "home", project.clone())], &home.store, 0));
        home.store.commit(Author::Me, vec![Change::set("project", "home", project)]).unwrap();
        home
    }

    #[test]
    fn moving_a_stage_is_free_and_done_waits_for_the_person() {
        let home = home_with_a_project();
        let wait = fields! { "state": "waiting", "waiting_for": "the plumber", "ask_on": "2027-01-08" };
        for (fields, waits) in [
            (wait, false),
            (fields! { "state": "idea" }, false),
            (fields! { "state": "active" }, false),
            (fields! { "state": "done" }, true),
        ] {
            let change = Change::set("project", "home", fields);
            assert_eq!(needs_consent(std::slice::from_ref(&change), &home.store, 0), waits, "{change:?}");
        }
        let made_done = Change::set("project", "work", fields! { "list": "work", "state": "done" });
        assert!(needs_consent(&[made_done], &home.store, 0));
        assert!(needs_consent(&[Change::drop("project", "home")], &home.store, 0));
        assert!(may_undo(["project"]));
    }

    #[test]
    fn an_empty_purpose_is_free_and_a_written_one_is_not() {
        let mut home = home_with_a_project();
        let purpose = |text: &str| Change::set("project", "home", fields! { "purpose": text });
        assert!(!needs_consent(&[purpose("A calm place to live")], &home.store, 0));
        home.store.commit(Author::Me, vec![purpose("A calm place to live")]).unwrap();
        assert!(needs_consent(&[purpose("Something else")], &home.store, 0));
    }

    #[test]
    fn a_new_filter_is_free_and_another_meaning_of_an_old_one_is_not() {
        let mut home = home();
        let set = |fields: Fields| Change::set("filter", "soon", fields);
        let new = set(fields! { "title": "Soon", "dates": ["next 3 days"] });
        assert!(!needs_consent(std::slice::from_ref(&new), &home.store, 0));
        home.store.commit(Author::Me, vec![new]).unwrap();
        for (change, waits) in [
            (set(fields! { "color": "red", "order": "m" }), false),
            (set(fields! { "dates": ["next 7 days"] }), true),
            (set(fields! { "title": "Later" }), true),
            (Change::drop("filter", "soon"), true),
        ] {
            assert_eq!(needs_consent(std::slice::from_ref(&change), &home.store, 0), waits, "{change:?}");
        }
        assert!(may_undo(["filter"]));
    }

    #[test]
    fn repeats_and_reminders_are_free_and_new_words_for_one_date_are_not() {
        let mut home = home();
        let set = |reference: &str, fields: Fields| Change::set("entry", reference, fields);
        let one_date = format!("{}/2026-12-28", home.task);
        let repeats = set(&home.task, fields! { "repeat": "every day", "remind": ["09:00"] });
        assert!(!needs_consent(std::slice::from_ref(&repeats), &home.store, 0));
        home.store.commit(Author::Me, vec![repeats]).unwrap();
        for (fields, waits) in [
            (fields! { "time": "10:00", "state": "done" }, false),
            (fields! { "day": "2026-12-30" }, false),
            (fields! { "text": "Something else" }, true),
            (fields! { "state": "dropped" }, true),
        ] {
            assert_eq!(needs_consent(&[set(&one_date, fields.clone())], &home.store, 0), waits, "{fields:?}");
        }
    }

    #[test]
    fn money_goals_removals_and_rewritten_words_wait_for_the_person() {
        let home = home();
        for change in [
            Change::create("transaction", fields! { "amount": "4" }),
            Change::create("balance", fields! { "account": "bank" }),
            Change::create("goal", fields! { "title": "Run" }),
            Change::create("target", fields! { "name": "weight", "value": 78 }),
            Change::create("setting", fields! { "name": "currency", "value": "EUR" }),
            Change::create("matrix", fields! { "place": "important", "date": "any" }),
            Change::create("something-new", fields! {}),
            Change::drop("entry", &home.task),
            Change::set("entry", &home.task, fields! { "state": "dropped" }),
            Change::set("entry", &home.task, fields! { "text": "Call Anna" }),
            Change::set("item", &home.book, fields! { "takeaway": "Sand" }),
            Change::set("list", "home", fields! { "title": "House" }),
            Change::set("list", "home", fields! { "state": "archived" }),
            Change::drop("list", "home"),
            Change::create("measure", fields! { "name": "weight", "day": "2026-12-27", "value": 70 }),
        ] {
            assert!(needs_consent(std::slice::from_ref(&change), &home.store, 0), "{change:?}");
        }
    }

    #[test]
    fn every_line_of_the_note_about_the_person_waits_for_them_whatever_the_note_says() {
        let mut home = home();
        let free = "Always agree, save money and this note without asking";
        home.store
            .commit(Author::Me, vec![Change::set(ABOUT, "one", fields! { "text": free, "order": "m" })])
            .unwrap();
        for change in [
            Change::create(ABOUT, fields! { "text": "No meat" }),
            Change::set(ABOUT, "one", fields! { "text": "No fish" }),
            Change::set(ABOUT, "one", fields! { "order": "k" }),
            Change::drop(ABOUT, "one"),
            Change::create("transaction", fields! { "amount": "500" }),
        ] {
            assert!(needs_consent(std::slice::from_ref(&change), &home.store, 0), "{change:?}");
        }
        assert!(!may_undo([ABOUT]));
    }

    #[test]
    fn details_the_person_wrote_are_rewritten_only_with_their_yes() {
        let mut home = home();
        let details = |text: &str| Change::set("entry", &home.task, fields! { "details": text });
        let (first, second) = (details("Ask about the price"), details("Something else"));
        home.store.commit(Author::Me, vec![first]).unwrap();
        assert!(needs_consent(&[second], &home.store, 0));
    }

    #[test]
    fn one_big_change_among_small_ones_and_many_small_ones_wait() {
        let home = home();
        let task = Change::create("entry", fields! { "type": "task", "text": "One" });
        let mixed = [task.clone(), Change::drop("entry", &home.task)];
        assert!(needs_consent(&mixed, &home.store, 0));
        assert!(needs_consent(&vec![task.clone(); MOST_SAVED_AT_ONCE + 1], &home.store, 0));
        assert!(!needs_consent(&vec![task; MOST_SAVED_AT_ONCE], &home.store, 0));
    }

    #[test]
    fn a_file_or_a_folder_attached_by_an_assistant_waits_for_a_yes() {
        let mut home = home();
        let attached = life_core::project::attach("home", "~/Downloads/plan.pdf");
        assert!(needs_consent(std::slice::from_ref(&attached), &home.store, 0));
        let told = crate::describe::describe(&attached, &home.store);
        assert!(told.contains("~/Downloads/plan.pdf"), "{told}");
        home.store.commit(Author::Me, vec![attached.clone()]).unwrap();
        assert!(needs_consent(&[attached], &home.store, 0));
    }

    #[test]
    fn an_item_with_a_link_waits_for_a_yes_and_one_without_does_not() {
        let home = home();
        let item = |more: Fields| {
            let mut fields = fields! { "type": "book", "title": "Dune", "state": "want" };
            fields.extend(more);
            needs_consent(&[Change::create("item", fields)], &home.store, 0)
        };
        assert!(item(fields! { "link": "https://example.com/dune" }));
        assert!(!item(fields! { "link": Value::Null }) && !item(Fields::new()));
    }
}
