mod filters;
mod views;

use jiff::civil::{Date, DateTime, date};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use life_agent::agent::Standing;
use life_agent::keys::Keys;
use life_core::event::Value;
use life_core::filter::Filter;
use life_core::find::Index;
use life_core::remind::Told;
use life_core::timer::Keeper;
use life_core::views::Views;
use life_core::{Author, Change, Fields, Snapshot, Store, demo, fields};
use life_tui::details::Detail;
use life_tui::keys::Act;
use life_tui::outside::Outside;
use life_tui::page::Page;
use life_tui::pixels::Squares;
use life_tui::screen::{Hit, RowId};
use life_tui::tasks::{Column, ListRow, TaskRow};
use life_tui::theme::Palette;
use life_tui::ui::{Assistant, Options, Ui};
use opentui::input::Modifiers;
use opentui::prelude::{Event, MouseButton, MouseEvent, MouseEventKind};
use opentui::testing::TestApp;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);
const USUAL: (u16, u16) = (140, 44);
const SMALL: (u16, u16) = (80, 24);

fn long_ago() -> Timestamp {
    "2026-12-01T08:00:00Z".parse().unwrap()
}

fn list(reference: &str) -> Filter {
    Filter::List(reference.to_owned())
}

struct Stage {
    app: TestApp,
    ui: Ui,
    folder: TempDir,
    clock: Rc<Cell<DateTime>>,
}

impl Stage {
    fn open(folder: TempDir, size: (u16, u16), page: Page, is_demo: bool) -> Self {
        let store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        let app = TestApp::new(size.0, size.1);
        let clock = Rc::new(Cell::new(TODAY.at(12, 40, 0, 0)));
        let (shown, state) = (clock.clone(), folder.path().join("state"));
        let options = Options {
            clock: Box::new(move || shown.get().to_zoned(TimeZone::UTC).unwrap()),
            palette: Box::new(Palette::default),
            open_link: Box::new(|_| Ok(())),
            notify: Box::new(|_, _| {}),
            told: Told::in_folder(state.clone()),
            views: Views::in_folder(state.clone()),
            keeper: Keeper::in_folder(state.clone()),
            squares: Squares::default(),
            outside: Outside::untouched(folder.path().join("home")),
            page,
            is_demo,
            watch: None,
            voxtype: None,
            assistant: Assistant {
                connect: Box::new(|_, _| Err("no agent in this test".to_owned())),
                standing: Arc::new(|_| Standing::Ready("installed".to_owned())),
                keys: Arc::new(Keys::in_memory()),
                program: PathBuf::new(),
                folder: state,
            },
        };
        let ui = Ui::new(&app, store, options);
        let stage = Self { app, ui, folder, clock };
        stage.settle();
        stage
    }

    fn demo() -> Self {
        Self::demo_at(USUAL, Page::Tasks)
    }

    fn demo_at(size: (u16, u16), page: Page) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        demo::fill(&mut store, TODAY).unwrap();
        Self::open(folder, size, page, true)
    }

    fn with(changes: Vec<Change>) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        store.commit(Author::Me, changes).unwrap();
        Self::open(folder, USUAL, Page::Tasks, false)
    }

    fn opened_again(self) -> Self {
        let Self { app, ui, folder, .. } = self;
        drop((app, ui));
        Self::open(folder, USUAL, Page::Tasks, false)
    }

    fn settle(&self) {
        self.app.idle(Duration::from_millis(400));
    }

    fn press(&self, keys: &[&str]) {
        for key in keys {
            self.app.press(key);
        }
        self.settle();
    }

    fn enter(&self, text: &str) {
        self.app.type_text(text);
        self.press(&["enter"]);
    }

    fn add(&self, text: &str) {
        self.press(&["a"]);
        self.enter(text);
    }

    fn show(&self, filter: Filter) {
        self.ui.screen().update(|screen| screen.select(RowId::List(filter)));
        self.settle();
    }

    fn choose(&self, text: &str) {
        let id = RowId::Entry(self.reference(text));
        self.ui.screen().update(|screen| screen.select(id.clone()));
        self.settle();
        assert_eq!(self.selected(), id, "{text} is not shown in {:#?}", self.rows());
    }

    fn store(&self) -> Store {
        Store::open(self.folder.path(), "desktop").unwrap()
    }

    fn reference(&self, text: &str) -> String {
        let store = self.store();
        let mut found = store.records("entry").filter(|record| record.fields["text"] == text);
        found.next().unwrap_or_else(|| panic!("no task {text}")).reference.clone()
    }

    fn field(&self, text: &str, name: &str) -> Value {
        let store = self.store();
        let record = store.record("entry", &self.reference(text)).unwrap();
        record.fields.get(name).cloned().unwrap_or(Value::Null)
    }

    fn list_field(&self, list: &str, name: &str) -> Value {
        let store = self.store();
        store.record("list", list).and_then(|list| list.fields.get(name).cloned()).unwrap_or(Value::Null)
    }

    fn selected(&self) -> RowId {
        self.ui.screen().with(|screen| screen.selected().cloned().unwrap())
    }

    fn selected_title(&self) -> String {
        self.ui.screen().with(|screen| screen.title_of(screen.selected().unwrap()))
    }

    fn column(&self) -> Column {
        self.ui.screen().with(|screen| screen.tasks.column)
    }

    fn rows(&self) -> Vec<String> {
        self.ui.screen().with(|screen| {
            let told = |row: &TaskRow| match row {
                TaskRow::Gap | TaskRow::Days => None,
                TaskRow::Group { title, count, is_folded, .. } => {
                    Some(format!("{} {title} {count}", if *is_folded { ">" } else { "v" }))
                }
                TaskRow::Task { reference, is_subtask, .. } => {
                    let text = &screen.entry(reference).unwrap().text;
                    Some(if *is_subtask { format!("  {text}") } else { text.clone() })
                }
            };
            screen.tasks.rows.iter().filter_map(told).collect()
        })
    }

    fn lists(&self) -> Vec<String> {
        self.ui.screen().with(|screen| {
            let told = |row: &ListRow| match row {
                ListRow::Gap | ListRow::New => None,
                ListRow::Heading(title) => Some(format!("[{title}]")),
                ListRow::Folder { name, is_folded, count } => {
                    Some(format!("{} {name} {count}", if *is_folded { ">" } else { "v" }))
                }
                ListRow::Choice { title, count, is_inside, .. } => {
                    Some(format!("{}{title} {count}", if *is_inside { "  " } else { "" }))
                }
            };
            screen.tasks.lists.iter().filter_map(told).collect()
        })
    }

    fn shows(&self, text: &str) -> bool {
        self.app.text().contains(text)
    }

    fn must_show(&self, text: &str) {
        assert!(self.shows(text), "no {text:?} in\n{}", self.app.text());
    }

    fn places_of(&self, wanted: &Hit) -> Vec<(u16, u16)> {
        let (width, height) = self.app.size();
        let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let is_wanted = |(x, y): &(u16, u16)| {
            let hit = self.ui.screen().with(|screen| screen.hit(i32::from(*x), i32::from(*y)));
            hit.as_ref() == Some(wanted)
        };
        places.filter(is_wanted).collect()
    }

    fn place_of(&self, wanted: &Hit) -> (u16, u16) {
        let places = self.places_of(wanted);
        *places.last().unwrap_or_else(|| panic!("no {wanted:?} in\n{}", self.app.text()))
    }

    fn task(&self, text: &str) -> Hit {
        Hit::Row(RowId::Entry(self.reference(text)))
    }

    fn click(&self, wanted: &Hit) {
        let (x, y) = self.place_of(wanted);
        self.app.click(x, y);
        self.settle();
    }

    fn click_with(&self, wanted: &Hit, button: MouseButton, modifiers: Modifiers) {
        let (x, y) = self.place_of(wanted);
        for kind in [MouseEventKind::Down(button), MouseEventKind::Up(button)] {
            self.app.event(Event::Mouse(MouseEvent { kind, x, y, modifiers }));
        }
        self.settle();
    }

    fn drag(&self, from: &Hit, to: &Hit) {
        self.app.drag(self.place_of(from), self.place_of(to));
        self.settle();
    }

    fn write_elsewhere(&self, changes: Vec<Change>) {
        let mut store = Store::open(self.folder.path(), "phone").unwrap().with_clock(long_ago);
        store.commit(Author::Me, changes).unwrap();
        self.app.idle(Duration::from_millis(1500));
    }
}

fn task(text: &str, more: Fields) -> Change {
    let mut fields = fields! { "type": "task", "text": text, "state": "open" };
    fields.extend(more);
    Change::set("entry", text.to_lowercase().replace(' ', "-"), fields)
}

fn work(sections: &[&str]) -> Change {
    Change::set("list", "work", fields! { "title": "Work", "state": "active", "sections": sections })
}

#[test]
fn a_subtask_shown_alone_names_its_task_and_the_picker_keeps_its_hint_on_one_line() {
    let stage = Stage::demo();
    stage.show(Filter::List("work".to_owned()));
    stage.choose("Compare the three plans");
    stage.press(&["#"]);
    stage.enter("prices");
    stage.show(Filter::Tag("prices".to_owned()));
    let row = stage.app.text().lines().find(|line| line.contains("‹ Finish the")).map(str::to_owned);
    assert!(row.unwrap_or_else(|| panic!("{}", stage.app.text())).contains("Compare the three plans"));
    stage.choose("Compare the three plans");
    stage.press(&["M"]);
    stage.must_show("Enter picks, or type a new name");
}

#[test]
fn three_columns_show_lists_tasks_and_details_at_once() {
    let stage = Stage::demo();
    let lists = [
        "Today 5",
        "Tomorrow 1",
        "Next 7 days 7",
        "Inbox 6",
        "All 18",
        "Done 0",
        "[Filters]",
        "Work this week 4",
        "House, no date 3",
        "[Lists]",
        "Work 6",
        "v House 5",
        "  Home 3",
        "  Groceries 2",
        "Shop sign 0",
        "Videos 1",
        "Berth map 0",
        "Name and logo 0",
        "[Tags]",
        "#calls 2",
        "#writing 1",
    ];
    assert_eq!(stage.lists(), lists);
    let tasks = [
        "v Left from earlier 2",
        "Back up the photos",
        "Cancel the old phone plan",
        "v Today 3",
        "Finish the pricing page",
        "  Write the headline",
        "  Compare the three plans",
        "  Look at it on a phone",
        "Send the invoice to Acme",
        "Book the dentist",
        "> Done 1",
    ];
    assert_eq!(stage.rows(), tasks);
    assert_eq!(stage.selected_title(), "Back up the photos");
    stage.must_show("Thu 24 Dec, 3 days late");
    stage.press(&["j", "j"]);
    for text in ["1 h 30 min", "Work / Website", "Launch the product", "Subtasks  1/3", "Ask Olga"] {
        stage.must_show(text);
    }
}

#[test]
fn an_empty_page_stays_calm_and_says_what_to_press() {
    let stage = Stage::with(vec![
        task("Milk", fields! {}),
        Change::set("entry", "milk", fields! { "state": "dropped" }),
    ]);
    assert_eq!(stage.lists(), ["Today 0", "Tomorrow 0", "Next 7 days 0", "Inbox 0", "All 0", "Done 0"]);
    for text in ["Nothing left for today.", "Press a to add a task.", "+ New list"] {
        stage.must_show(text);
    }
    assert!(!stage.shows("Tags") && !stage.shows("Archived"));
    stage.press(&["h", "j", "j", "j"]);
    stage.must_show("Your Inbox is empty.");
}

#[test]
fn moving_through_the_lists_shows_their_tasks_at_once() {
    let stage = Stage::demo();
    stage.press(&["h"]);
    assert_eq!((stage.column(), stage.selected()), (Column::Lists, RowId::List(Filter::Today)));
    stage.press(&["j"]);
    assert_eq!(stage.rows(), ["Order the test prints"]);
    stage.press(&["j"]);
    let days = stage.rows();
    assert_eq!(days[0], "v Today, 27 December 3");
    assert!(days.contains(&"v Tomorrow, 28 December 1".to_owned()), "{days:?}");
    stage.press(&["j"]);
    let inbox = ["v Left from earlier 2", "v Next 7 days 1", "v Later 2", "v Without a date 1", "> Done 8"];
    let groups = |rows: Vec<String>| -> Vec<String> {
        rows.into_iter().filter(|row| row.starts_with(['v', '>'])).collect()
    };
    assert_eq!(groups(stage.rows()), inbox);
    stage.press(&["j", "j", "j"]);
    assert_eq!(groups(stage.rows()), ["v Today 2", "v Tomorrow 1", "v Next 7 days 1"]);
    stage.press(&["j", "j"]);
    assert_eq!(groups(stage.rows()), ["v Website 3", "v Clients 3", "> Done 11"]);
    stage.press(&["l"]);
    assert_eq!(stage.selected_title(), "Finish the pricing page");
    stage.press(&["enter"]);
    assert_eq!((stage.column(), stage.selected()), (Column::Details, RowId::Detail(Detail::Title)));
    stage.press(&["escape"]);
    assert_eq!(stage.column(), Column::Tasks);
    stage.press(&["tab", "tab"]);
    assert_eq!(stage.column(), Column::Lists);
    stage.press(&["shift+tab"]);
    assert_eq!(stage.column(), Column::Details);
}

#[test]
fn a_list_remembers_its_line_its_folds_and_how_it_is_arranged() {
    let stage = Stage::demo();
    stage.show(list("work"));
    stage.choose("Ask two clients for a quote");
    stage.show(Filter::Today);
    stage.show(list("work"));
    stage.press(&["l"]);
    assert_eq!(stage.selected_title(), "Ask two clients for a quote");
    stage.press(&["shift+s"]);
    let offered = ["Group by section", "Group by date", "Group by priority", "Group by tag", "Do not group"];
    assert_eq!(stage.ui.offered()[..5], offered);
    stage.press(&["3"]);
    let by_priority = [
        "v High priority 2",
        "Send the invoice to Acme",
        "Prepare the client workshop",
        "v Medium priority 2",
    ];
    assert_eq!(stage.rows()[..4], by_priority);
    assert_eq!(stage.selected_title(), "Ask two clients for a quote");
    stage.must_show("by priority");
    stage.press(&["shift+s"]);
    stage.app.type_text("title");
    stage.press(&["enter"]);
    stage.must_show("by priority, then title");
    stage.press(&["z"]);
    assert_eq!(stage.rows()[3..5], ["> Medium priority 2", "v Without a priority 2"]);
    let stage = stage.opened_again();
    stage.show(list("work"));
    assert_eq!(stage.rows()[3..5], ["> Medium priority 2", "v Without a priority 2"]);
    stage.show(Filter::Today);
    stage.must_show("by date");
}

#[test]
fn groups_folders_and_subtasks_fold_with_keys_and_clicks() {
    let stage = Stage::demo();
    stage.choose("Look at it on a phone");
    stage.press(&["z"]);
    assert_eq!(stage.selected_title(), "Finish the pricing page");
    assert!(!stage.rows().contains(&"  Write the headline".to_owned()));
    stage.press(&["z"]);
    assert!(stage.rows().contains(&"  Write the headline".to_owned()));
    stage.press(&["{"]);
    assert_eq!(stage.selected_title(), "Today");
    stage.press(&["{", "z"]);
    assert_eq!(stage.rows()[..2], ["> Left from earlier 2", "v Today 3"]);
    stage.press(&["shift+z"]);
    assert_eq!(stage.rows(), ["> Left from earlier 2", "> Today 3", "> Done 1"]);
    stage.press(&["shift+z", "}", "}"]);
    assert_eq!(stage.selected_title(), "Done");
    stage.press(&["z"]);
    assert_eq!(stage.rows().last().unwrap(), "Water the plants");
    let header = Hit::Row(stage.selected());
    stage.click(&header);
    assert_eq!(stage.rows().last().unwrap(), "> Done 1");
    stage.click(&Hit::Row(RowId::Folder("House".to_owned())));
    assert!(stage.lists().contains(&"> House 5".to_owned()) && !stage.shows("Groceries"));
    stage.press(&["z"]);
    stage.must_show("Groceries");
    let arrow = Hit::Fold(stage.reference("Finish the pricing page"));
    stage.click(&arrow);
    assert!(!stage.rows().contains(&"  Write the headline".to_owned()));
}

#[test]
fn the_selection_goes_on_after_finishing_and_stays_when_things_change() {
    let stage = Stage::demo();
    stage.press(&["space"]);
    assert_eq!(stage.field("Back up the photos", "state"), "done");
    assert_eq!(stage.selected_title(), "Cancel the old phone plan");
    stage.must_show("Done: Back up the photos, u to undo");
    stage.press(&["u"]);
    assert_eq!(stage.selected_title(), "Back up the photos", "what came back is chosen");
    assert_eq!(stage.rows()[0], "v Left from earlier 2");
    stage.choose("Book the dentist");
    stage.write_elsewhere(vec![task("Aaa", fields! { "day": TODAY, "top": true })]);
    assert_eq!(stage.selected_title(), "Book the dentist");
    assert_eq!(stage.rows()[3], "v Today 4");
    stage.press(&["space"]);
    assert_eq!(stage.selected_title(), "Send the invoice to Acme", "nothing is below, so the one above");
    stage.press(&["t", ">"]);
    assert_eq!(stage.field("Send the invoice to Acme", "day"), "2026-12-28");
    assert_eq!(stage.rows().iter().filter(|row| row.contains("invoice")).count(), 0);
}

#[test]
fn keys_known_from_other_pages_work_on_a_task_here() {
    let stage = Stage::demo();
    stage.press(&["!"]);
    assert_eq!(stage.field("Back up the photos", "top"), true);
    stage.choose("Cancel the old phone plan");
    stage.press(&["m", "t", "enter"]);
    assert_eq!(stage.field("Cancel the old phone plan", "day"), "2026-12-27");
    stage.press(&["shift+a"]);
    stage.enter("Find the contract");
    stage.press(&["escape"]);
    assert_eq!(
        stage.field("Find the contract", "parent"),
        stage.reference("Cancel the old phone plan").as_str()
    );
    stage.choose("Cancel the old phone plan");
    stage.press(&["i", "ctrl+u"]);
    stage.enter("Cancel the plan");
    assert_eq!(stage.selected_title(), "Cancel the plan");
    stage.press(&["e"]);
    assert!(stage.ui.form_hint().is_some());
    stage.press(&["escape", "d", "d"]);
    assert_eq!(
        (stage.field("Cancel the plan", "state"), stage.field("Find the contract", "state")),
        ("dropped".into(), "dropped".into())
    );
    stage.press(&["u"]);
    assert_eq!(
        (stage.field("Cancel the plan", "state"), stage.field("Find the contract", "state")),
        ("open".into(), "open".into())
    );
    stage.show(Filter::NextDays);
    stage.choose("Water the plants");
    stage.press(&["n"]);
    stage.must_show("Skipped: Water the plants. Next on");
}

#[test]
fn a_new_task_goes_to_what_is_chosen_and_the_preview_says_so() {
    let stage = Stage::demo();
    let preview = |filter: Filter, chosen: Option<&str>| {
        stage.show(filter);
        if let Some(chosen) = chosen {
            stage.choose(chosen);
        }
        stage.press(&["a"]);
        stage.app.type_text("Fix it");
        let told = stage.ui.capture_preview();
        stage.press(&["escape"]);
        told
    };
    assert_eq!(preview(Filter::Today, None), "task: Fix it, today");
    assert_eq!(preview(Filter::Tomorrow, None), "task: Fix it, tomorrow");
    assert_eq!(preview(Filter::NextDays, Some("Water the plants")), "task: Fix it, Thursday 31 December");
    assert_eq!(preview(Filter::Inbox, None), "task: Fix it, without a date");
    assert_eq!(preview(list("home"), None), "task: Fix it, in Home, without a date");
    let in_section = "task: Fix it, in Work / Clients, without a date";
    assert_eq!(preview(list("work"), Some("Send the invoice to Acme")), in_section);
    assert_eq!(preview(Filter::Tag("calls".to_owned()), None), "task: Fix it, #calls, without a date");
    stage.show(list("work"));
    stage.choose("Send the invoice to Acme");
    stage.add("Call the bank tomorrow");
    assert_eq!(stage.selected_title(), "Call the bank");
    assert_eq!(
        (stage.field("Call the bank", "section"), stage.field("Call the bank", "day")),
        ("Clients".into(), "2026-12-28".into())
    );
    assert_eq!(stage.rows().iter().rposition(|row| row == "Call the bank"), Some(11), "{:?}", stage.rows());
}

#[test]
fn pasting_several_lines_adds_them_as_one_change() {
    let stage = Stage::demo();
    stage.show(list("groceries"));
    stage.press(&["l"]);
    stage.app.paste("- Bread\n- [ ] Butter\n\n- Six eggs\n");
    assert!(stage.ui.is_typing());
    assert_eq!(stage.ui.capture_preview(), "3 tasks: Bread, Butter, Six eggs, in Groceries");
    stage.press(&["enter"]);
    assert_eq!(stage.rows(), ["Oat milk", "Coffee beans", "Bread", "Butter", "Six eggs", "> Done 1"]);
    assert_eq!(stage.selected_title(), "Bread");
    stage.press(&["u"]);
    assert_eq!(stage.rows(), ["Oat milk", "Coffee beans", "> Done 1"]);
    stage.press(&["a"]);
    stage.app.paste("Tea\nSugar");
    stage.press(&["enter"]);
    assert_eq!(stage.rows().len(), 5);
    stage.choose("Tea");
    stage.press(&["shift+a"]);
    stage.app.paste("green\nblack");
    stage.press(&["enter", "escape"]);
    assert_eq!(stage.rows()[3..5], ["  green", "  black"]);
    stage.app.paste("One line only");
    assert_eq!(stage.ui.capture_text(), "One line only");
}

#[test]
fn details_are_changed_in_place() {
    let stage = Stage::demo();
    stage.choose("Send the invoice to Acme");
    stage.press(&["enter", "enter"]);
    assert!(stage.ui.is_typing());
    stage.enter(" and Olga");
    let name = "Send the invoice to Acme and Olga";
    assert_eq!(stage.selected_title(), name);
    let write = |detail: Detail, text: &str| {
        stage.click(&Hit::Chip(detail));
        stage.enter(text);
    };
    write(Detail::Time, "15:00-16:30");
    assert_eq!((stage.field(name, "time"), stage.field(name, "minutes")), ("15:00".into(), 90.into()));
    stage.must_show("15:00 to 16:30");
    write(Detail::Remind, "10m, 1h");
    assert_eq!(stage.field(name, "remind").as_array().map(Vec::len), Some(2));
    write(Detail::Repeat, "every week");
    assert_eq!(stage.field(name, "repeat").as_str(), Some("every week"));
    stage.click(&Hit::Row(RowId::Detail(Detail::Repeat)));
    stage.press(&["ctrl+u"]);
    stage.enter("whenever I want");
    stage.must_show("That is not clear.");
    stage.press(&["ctrl+u", "enter"]);
    assert_eq!(stage.field(name, "repeat"), Value::Null);
    stage.click(&Hit::Row(RowId::Detail(Detail::Time)));
    stage.press(&["ctrl+u", "escape"]);
    assert_eq!(stage.field(name, "time"), "15:00", "Esc leaves it as it was");
    stage.click(&Hit::Row(RowId::Detail(Detail::When)));
    stage.press(&["l", "enter"]);
    assert_eq!(stage.field(name, "day"), "2026-12-28");
}

#[test]
fn a_detail_is_taken_away_without_dropping_the_task() {
    let stage = Stage::demo();
    let name = "Finish the pricing page";
    stage.choose(name);
    let take_away = |detail: Detail| {
        stage.ui.screen().update(|screen| screen.select(RowId::Detail(detail)));
        stage.press(&["d", "d"]);
    };
    take_away(Detail::Length);
    take_away(Detail::Goal);
    take_away(Detail::When);
    take_away(Detail::List);
    for field in ["minutes", "goal", "day", "list", "section"] {
        assert_eq!(stage.field(name, field), Value::Null, "{field}");
    }
    assert_eq!(stage.field(name, "state"), "open");
    assert!(!stage.rows().contains(&name.to_owned()));
    assert_eq!(stage.selected_title(), name, "the open task stays although it left the list");
    stage.press(&["u", "u"]);
    assert_eq!(
        (stage.field(name, "section"), stage.field(name, "day")),
        ("Website".into(), "2026-12-27".into())
    );
}

#[test]
fn a_task_added_to_a_folded_section_is_shown() {
    let stage = Stage::demo();
    stage.show(list("work"));
    stage.choose("Send the invoice to Acme");
    stage.press(&["{", "z"]);
    assert_eq!(stage.rows()[7], "> Clients 3");
    stage.add("Call the bank");
    assert_eq!((stage.selected_title().as_str(), stage.rows()[7].as_str()), ("Call the bank", "v Clients 4"));
}

#[test]
fn a_long_paste_is_not_cut() {
    let stage = Stage::demo();
    let lines: Vec<String> = (0..200).map(|number| format!("Task number {number} of many")).collect();
    stage.app.paste(&lines.join("\n"));
    stage.must_show("200 tasks   today   Task number 0 of many");
    stage.press(&["enter"]);
    let tasks = stage
        .store()
        .records("entry")
        .filter(|record| record.fields["text"].as_str().unwrap().ends_with("of many"))
        .count();
    assert_eq!(tasks, 200);
}

#[test]
fn priority_tags_goal_and_list_are_picked_from_short_lists() {
    let stage = Stage::demo();
    stage.press(&["enter"]);
    stage.click(&Hit::Chip(Detail::Priority));
    assert_eq!(stage.ui.offered(), ["High", "Medium", "Low", "None"]);
    stage.press(&["2"]);
    let name = "Back up the photos";
    assert_eq!(stage.field(name, "priority"), "medium");
    stage.press(&["#"]);
    stage.app.type_text("Computer");
    assert_eq!(stage.ui.offered(), ["New tag #computer"]);
    stage.press(&["enter", "#"]);
    stage.app.type_text("cal");
    stage.press(&["enter"]);
    assert_eq!(stage.field(name, "tags"), Value::from(vec!["computer", "calls"]));
    stage.press(&["#"]);
    stage.app.type_text("cal");
    stage.press(&["enter"]);
    assert_eq!(stage.field(name, "tags"), Value::from(vec!["computer"]));
    stage.click(&Hit::Chip(Detail::Goal));
    stage.press(&["1"]);
    stage.must_show("Goal      → Launch the product");
    stage.press(&["shift+m"]);
    stage.app.type_text("web");
    stage.press(&["enter"]);
    assert_eq!((stage.field(name, "list"), stage.field(name, "section")), ("work".into(), "Website".into()));
    stage.press(&["p"]);
    stage.app.type_text("тщт");
    assert_eq!(stage.ui.offered(), ["None"], "typed on the Russian layout");
    stage.press(&["enter"]);
    assert_eq!(stage.field(name, "priority"), Value::Null);
}

#[test]
fn several_lines_of_details_are_written_and_saved_by_leaving_them() {
    let stage = Stage::demo();
    let name = "Book the dentist";
    stage.choose(name);
    stage.press(&["enter", "shift+g", "enter"]);
    stage.app.type_text("Ask about the price.");
    stage.press(&["enter"]);
    stage.app.type_text("Morning is best");
    stage.press(&["escape"]);
    assert_eq!(stage.field(name, "details"), "Ask about the price.\nMorning is best");
    assert!(!stage.ui.is_typing());
    stage.must_show("Morning is best");
    stage.press(&["enter"]);
    stage.app.type_text("!");
    stage.click(&stage.task("Back up the photos"));
    assert_eq!(stage.field(name, "details"), "Ask about the price.\nMorning is best!");
    assert_eq!((stage.ui.is_typing(), stage.selected_title().as_str()), (false, "Back up the photos"));
    stage.choose(name);
    stage.press(&["enter", "shift+g", "enter"]);
    stage.app.type_text(" Bring the card.");
    stage.ui.keep_what_is_typed();
    assert_eq!(stage.field(name, "details"), "Ask about the price.\nMorning is best! Bring the card.");
    stage.press(&["u"]);
    assert_eq!(stage.field(name, "details"), "Ask about the price.\nMorning is best!");
}

#[test]
fn nothing_typed_is_lost_when_another_device_or_a_reminder_comes_in() {
    let stage = Stage::demo();
    let name = "Finish the pricing page";
    stage.choose(name);
    stage.press(&["enter", "shift+g", "enter", "enter"]);
    stage.app.type_text("From the desktop");
    let changed = fields! { "details": "Three plans, one price each.\nAsk Olga for the photo.\nFrom the phone", "remind": ["on time"], "time": "12:41" };
    stage.write_elsewhere(vec![Change::set("entry", "pricing-page", changed)]);
    stage.clock.set(TODAY.at(12, 41, 0, 0));
    stage.app.idle(Duration::from_secs(3));
    assert!(stage.ui.is_typing(), "the editor stays open");
    stage.app.type_text(" too");
    stage.press(&["escape"]);
    let details = stage.field(name, "details");
    for text in ["Three plans", "From the phone", "From the desktop too"] {
        assert!(details.as_str().unwrap().contains(text), "{details}");
    }
    stage.app.idle(Duration::from_secs(3));
    stage.must_show("♪ Reminder");
    stage.press(&["escape"]);
    stage.choose("Book the dentist");
    stage.press(&["enter", "shift+g", "enter"]);
    stage.app.type_text("Upper left");
    stage.write_elsewhere(vec![Change::drop("entry", stage.reference("Book the dentist"))]);
    stage.press(&["escape"]);
    assert_eq!(stage.field("Book the dentist", "details"), "Upper left");
    assert_eq!(stage.field("Book the dentist", "state"), "open");
}

#[test]
fn subtasks_are_ticked_added_renamed_and_ordered_in_the_details() {
    let stage = Stage::demo();
    stage.choose("Finish the pricing page");
    let subtask = |text: &str| Hit::Row(RowId::Detail(Detail::Subtask(stage.reference(text))));
    let subtasks = || {
        let rows = stage.rows();
        rows.into_iter().filter_map(|row| row.strip_prefix("  ").map(str::to_owned)).collect::<Vec<_>>()
    };
    let boxes = Hit::Box(stage.reference("Compare the three plans"));
    stage.click(&boxes);
    assert_eq!(stage.field("Compare the three plans", "state"), "done");
    assert_eq!(stage.selected_title(), "Finish the pricing page");
    stage.click(&subtask("Look at it on a phone"));
    stage.enter(" and a tablet");
    assert_eq!(subtasks()[2], "Look at it on a phone and a tablet");
    stage.press(&["shift+k", "shift+k"]);
    assert_eq!(subtasks()[0], "Look at it on a phone and a tablet");
    assert_eq!(stage.field("Write the headline", "order"), Value::Null, "one move changes one record");
    stage.press(&["shift+j"]);
    assert_eq!(subtasks()[1], "Look at it on a phone and a tablet");
    stage.press(&["shift+a"]);
    stage.enter("Publish it");
    stage.enter("Tell Marta");
    stage.press(&["escape"]);
    assert_eq!(subtasks()[3..], ["Publish it", "Tell Marta"]);
    stage.drag(&subtask("Tell Marta"), &subtask("Write the headline"));
    assert_eq!(subtasks()[0], "Tell Marta");
    stage.press(&["d", "d"]);
    assert_eq!(subtasks().len(), 4);
    assert_eq!(stage.column(), Column::Details);
}

#[test]
fn a_task_is_moved_to_a_list_or_a_new_one_with_a_few_letters() {
    let stage = Stage::demo();
    stage.press(&["shift+m"]);
    let offered = [
        "Inbox",
        "Work",
        "Website",
        "Clients",
        "Home",
        "Groceries",
        "Shop sign",
        "Videos",
        "Berth map",
        "Name and logo",
    ];
    assert_eq!(stage.ui.offered(), offered);
    stage.app.type_text("gro");
    stage.press(&["enter"]);
    assert_eq!(stage.field("Back up the photos", "list"), "groceries");
    stage.must_show("Moved to Groceries: Back up the photos. Press u to undo");
    stage.press(&["shift+m"]);
    stage.app.type_text("Computer");
    assert_eq!(stage.ui.offered(), ["New list \"Computer\"", "New section \"Computer\" in Groceries"]);
    stage.press(&["enter"]);
    assert_eq!(stage.field("Back up the photos", "list"), "computer");
    assert!(stage.lists().contains(&"Computer 1".to_owned()));
    stage.press(&["shift+m"]);
    stage.app.type_text("work/Waiting");
    assert_eq!(stage.ui.offered(), ["New section \"Waiting\" in Work"]);
    stage.press(&["enter"]);
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["Website", "Clients", "Waiting"]));
    assert_eq!(
        (stage.field("Back up the photos", "list"), stage.field("Back up the photos", "section")),
        ("work".into(), "Waiting".into())
    );
    stage.press(&["u"]);
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["Website", "Clients"]));
    stage.choose("Compare the three plans");
    stage.press(&["shift+m"]);
    stage.app.type_text("inb");
    stage.press(&["enter"]);
    assert_eq!(
        (stage.field("Compare the three plans", "parent"), stage.field("Compare the three plans", "list")),
        (Value::Null, Value::Null)
    );
}

#[test]
fn hands_order_tasks_across_sections_and_one_move_changes_one_record() {
    let stage = Stage::with(vec![
        work(&["First", "Second"]),
        task("One", fields! { "list": "work", "section": "First" }),
        task("Two", fields! { "list": "work", "section": "First" }),
        task("Three", fields! { "list": "work", "section": "First" }),
        task("Four", fields! { "list": "work", "section": "Second" }),
    ]);
    stage.show(list("work"));
    stage.choose("One");
    let events = || stage.store().event_count();
    let before = events();
    stage.press(&["shift+j"]);
    assert_eq!(events(), before + 1);
    assert_eq!(stage.rows(), ["v First 3", "Two", "One", "Three", "v Second 1", "Four"]);
    stage.press(&["shift+j", "shift+j"]);
    assert_eq!(stage.rows(), ["v First 2", "Two", "Three", "v Second 2", "One", "Four"]);
    assert_eq!((stage.field("One", "section"), stage.selected_title().as_str()), ("Second".into(), "One"));
    stage.press(&["shift+k", "shift+k"]);
    assert_eq!(stage.rows(), ["v First 3", "Two", "One", "Three", "v Second 1", "Four"]);
    stage.press(&["u"]);
    assert_eq!(stage.rows()[1..4], ["Two", "Three", "One"]);
    stage.press(&["shift+s"]);
    stage.app.type_text("sort by title");
    stage.press(&["enter", "shift+j"]);
    stage.must_show("It is sorted here. Press S to order by hand");
}

#[test]
fn marked_tasks_move_by_hand_as_one_block() {
    let stage = Stage::with(["One", "Two", "Three", "Four"].map(|text| task(text, fields! {})).to_vec());
    stage.show(Filter::Inbox);
    stage.choose("One");
    stage.press(&["shift+v", "j", "shift+j"]);
    assert_eq!(stage.rows(), ["v Without a date 4", "Three", "One", "Two", "Four"]);
    stage.press(&["shift+j", "shift+j"]);
    assert_eq!(stage.rows()[1..], ["Three", "Four", "One", "Two"]);
    stage.must_show("It is the last one here");
    stage.press(&["shift+k", "shift+k"]);
    assert_eq!(stage.rows()[1..], ["One", "Two", "Three", "Four"]);
}

#[test]
fn tasks_are_dragged_between_lines_and_onto_lists_days_and_sections() {
    let stage = Stage::demo();
    stage.show(list("work"));
    stage.drag(&stage.task("Send the invoice to Acme"), &stage.task("Finish the pricing page"));
    assert_eq!(stage.rows()[..3], ["v Website 4", "Send the invoice to Acme", "Finish the pricing page"]);
    assert_eq!(stage.field("Send the invoice to Acme", "section"), "Website");
    let clients = Hit::Row(RowId::Group(life_core::arrange::GroupKey::Section(Some("Clients".to_owned()))));
    stage.drag(&stage.task("Send the invoice to Acme"), &clients);
    assert_eq!(stage.field("Send the invoice to Acme", "section"), "Clients");
    stage.drag(&stage.task("Send the invoice to Acme"), &Hit::Row(RowId::List(list("home"))));
    assert_eq!(
        (stage.field("Send the invoice to Acme", "list"), stage.field("Send the invoice to Acme", "section")),
        ("home".into(), Value::Null)
    );
    stage.drag(&stage.task("Ask two clients for a quote"), &Hit::Row(RowId::List(Filter::Tomorrow)));
    assert_eq!(stage.field("Ask two clients for a quote", "day"), "2026-12-28");
    stage.press(&["u"]);
    assert_eq!(stage.field("Ask two clients for a quote", "day"), Value::Null);
    let calls = Hit::Row(RowId::List(Filter::Tag("calls".to_owned())));
    stage.drag(&stage.task("Finish the pricing page"), &calls);
    assert_eq!(stage.field("Finish the pricing page", "tags"), Value::from(vec!["calls"]));
    let before = stage.store().event_count();
    stage.drag(&stage.task("Finish the pricing page"), &Hit::Row(RowId::List(Filter::All)));
    assert_eq!(stage.store().event_count(), before);
    stage.must_show("Nothing moved");
}

#[test]
fn tasks_are_dragged_to_another_place_among_later_ones() {
    let later = |text: &str, day: &str| task(text, fields! { "day": day });
    let stage = Stage::with(vec![
        later("One", "2027-02-01"),
        later("Two", "2027-02-01"),
        later("Three", "2027-02-01"),
        later("Four", "2027-02-09"),
    ]);
    stage.show(Filter::Inbox);
    assert_eq!(stage.rows(), ["v Later 4", "One", "Two", "Three", "Four"]);
    stage.press(&["shift+s"]);
    stage.app.type_text("sort by date");
    stage.press(&["enter"]);
    stage.drag(&stage.task("Three"), &stage.task("One"));
    assert_eq!(stage.rows()[1..], ["Three", "One", "Two", "Four"]);
    assert_eq!(stage.field("Three", "day"), "2027-02-01");
    let before = stage.store().event_count();
    stage.drag(&stage.task("Four"), &stage.task("One"));
    stage.must_show("It is sorted here. Press S to order by hand");
    assert_eq!(stage.store().event_count(), before);
}

#[test]
fn a_subtask_dragged_out_of_its_task_becomes_a_task_of_the_list() {
    let stage = Stage::demo();
    stage.show(list("work"));
    let name = "Compare the three plans";
    stage.drag(&stage.task("Look at it on a phone"), &stage.task(name));
    let subtasks = ["  Write the headline", "  Look at it on a phone", "  Compare the three plans"];
    assert_eq!(stage.rows()[2..5], subtasks, "a sibling only changes its place");
    stage.drag(&stage.task(name), &stage.task("Ask two clients for a quote"));
    let of_it = |field: &str| stage.field(name, field);
    assert_eq!(
        (of_it("parent"), of_it("list"), of_it("section")),
        (Value::Null, "work".into(), "Clients".into())
    );
    stage.press(&["u"]);
    assert_eq!(stage.rows()[2..5], subtasks);
}

#[test]
fn dragging_shows_where_the_task_lands_before_the_button_is_released() {
    let stage = Stage::demo();
    stage.show(list("work"));
    let from = stage.place_of(&stage.task("Finish the pricing page"));
    let to = stage.place_of(&stage.task("Ask two clients for a quote"));
    stage.app.mouse(MouseEventKind::Down(MouseButton::Left), from.0, from.1);
    for _ in 0..3 {
        stage.app.mouse(MouseEventKind::Drag(MouseButton::Left), to.0, to.1);
        stage.app.render();
        stage.must_show("Move here: Finish the pricing page");
        stage.must_show("──────");
    }
    stage.press(&["escape"]);
    stage.app.mouse(MouseEventKind::Up(MouseButton::Left), to.0, to.1);
    stage.settle();
    assert!(!stage.shows("──────"));
    assert_eq!(stage.field("Finish the pricing page", "order"), Value::Null);
}

#[test]
fn several_marked_tasks_are_changed_together_and_undone_together() {
    let stage = Stage::demo();
    stage.press(&["shift+v", "j", "j"]);
    stage.must_show("3 marked");
    stage.press(&["p", "1"]);
    let names = ["Back up the photos", "Cancel the old phone plan", "Finish the pricing page"];
    let fields = |name: &str| names.map(|text| stage.field(text, name));
    assert!(fields("priority").iter().all(|priority| priority == "high"));
    stage.must_show("3 marked");
    stage.press(&["#"]);
    stage.app.type_text("calls");
    stage.press(&["enter"]);
    assert!(fields("tags").iter().all(|tags| *tags == Value::from(vec!["calls"])));
    stage.press(&["m", "l", "l", "enter"]);
    assert!(fields("day").iter().all(|day| day == "2026-12-29"));
    assert!(!stage.shows("marked"));
    stage.press(&["u"]);
    assert_eq!(fields("day"), ["2026-12-24", "2026-12-26", "2026-12-27"].map(Value::from));
    stage.choose("Back up the photos");
    stage.press(&["shift+v", "j", "shift+m"]);
    stage.app.type_text("home");
    stage.press(&["enter"]);
    assert_eq!(fields("list"), ["home", "home", "work"].map(Value::from));
    stage.choose("Back up the photos");
    stage.press(&["shift+v", "j", "space"]);
    assert_eq!(fields("state"), ["done", "done", "open"].map(Value::from));
    stage.must_show("Done: 2 tasks, u to undo");
    assert_eq!(stage.selected_title(), "Finish the pricing page");
    stage.press(&["u"]);
    assert_eq!(fields("state"), ["open", "open", "open"].map(Value::from));
    stage.choose("Back up the photos");
    stage.press(&["shift+v", "j", "d", "d", "u"]);
    assert_eq!(fields("state"), ["open", "open", "open"].map(Value::from));
}

#[test]
fn clicks_with_ctrl_and_shift_mark_tasks_and_dragging_one_moves_them_all() {
    let stage = Stage::demo();
    let left = |text: &str, modifiers| stage.click_with(&stage.task(text), MouseButton::Left, modifiers);
    left("Cancel the old phone plan", Modifiers::CTRL);
    stage.must_show("2 marked");
    left("Back up the photos", Modifiers::CTRL);
    stage.must_show("1 marked");
    left("Book the dentist", Modifiers::SHIFT);
    stage.must_show("8 marked");
    stage.press(&["escape"]);
    assert!(!stage.shows("marked"));
    assert_eq!(stage.selected_title(), "Book the dentist");
    left("Send the invoice to Acme", Modifiers::CTRL);
    stage.drag(&stage.task("Book the dentist"), &Hit::Row(RowId::List(list("groceries"))));
    for text in ["Book the dentist", "Send the invoice to Acme"] {
        assert_eq!(stage.field(text, "list"), "groceries");
    }
    left("Back up the photos", Modifiers::CTRL);
    stage.click(&stage.task("Cancel the old phone plan"));
    assert!(!stage.shows("marked"), "a plain click starts over");
}

#[test]
fn lists_are_made_renamed_colored_and_put_in_folders() {
    let stage = Stage::demo();
    stage.click(&Hit::Act(Act::AddList));
    stage.enter("Garden");
    assert_eq!(stage.selected(), RowId::List(list("garden")));
    stage.press(&["i", "ctrl+u"]);
    stage.enter("Garden and yard");
    assert_eq!(stage.list_field("garden", "title"), "Garden and yard");
    stage.press(&["p"]);
    stage.app.type_text("green");
    stage.press(&["enter"]);
    assert_eq!(stage.list_field("garden", "color"), "green");
    stage.press(&["shift+m"]);
    assert_eq!(stage.ui.offered(), ["No folder", "House"]);
    stage.app.type_text("house");
    stage.press(&["enter"]);
    assert_eq!(stage.selected(), RowId::List(list("garden")));
    assert_eq!(stage.lists()[11..15], ["v House 5", "  Home 3", "  Groceries 2", "  Garden and yard 0"]);
    stage.press(&["shift+k", "shift+k"]);
    assert_eq!(stage.lists()[12], "  Garden and yard 0");
    stage.drag(&Hit::Row(RowId::List(list("garden"))), &Hit::Row(RowId::List(list("groceries"))));
    assert_eq!(stage.lists()[14], "  Garden and yard 0");
    stage.ui.screen().update(|screen| screen.select(RowId::Folder("House".to_owned())));
    stage.press(&["i", "ctrl+u"]);
    stage.enter("At home");
    assert_eq!(stage.lists()[11], "v At home 5");
    stage.press(&["d", "d"]);
    assert_eq!(stage.lists()[10..14], ["Work 6", "Home 3", "Groceries 2", "Garden and yard 0"]);
}

#[test]
fn sections_are_added_renamed_ordered_and_removed_with_their_tasks_kept() {
    let stage = Stage::demo();
    stage.show(list("work"));
    stage.press(&["shift+a"]);
    stage.enter("Waiting");
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["Website", "Clients", "Waiting"]));
    let section = |name: &str| RowId::Group(life_core::arrange::GroupKey::Section(Some(name.to_owned())));
    let select = |id: RowId| stage.ui.screen().update(|screen| screen.select(id));
    select(section("Clients"));
    let before = stage.store().event_count();
    stage.press(&["i", "ctrl+u"]);
    stage.enter("Customers");
    assert!(stage.store().event_count() > before);
    assert_eq!(stage.selected(), section("Customers"));
    assert_eq!(stage.field("Send the invoice to Acme", "section"), "Customers");
    stage.press(&["shift+k"]);
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["Customers", "Website", "Waiting"]));
    stage.press(&["d", "d"]);
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["Website", "Waiting"]));
    assert_eq!(
        (stage.field("Send the invoice to Acme", "section"), stage.field("Send the invoice to Acme", "list")),
        (Value::Null, "work".into())
    );
    stage.press(&["u", "u", "u"]);
    assert_eq!(stage.field("Send the invoice to Acme", "section"), "Clients");
}

#[test]
fn a_list_is_archived_brought_back_or_deleted_and_its_tasks_are_never_lost() {
    let stage = Stage::demo();
    stage.show(list("home"));
    stage.press(&["d", "d"]);
    assert_eq!(stage.ui.offered(), ["Archive it", "Delete it"]);
    stage.press(&["1"]);
    assert!(stage.lists().contains(&"> Archived 3".to_owned()), "{:?}", stage.lists());
    assert!(!stage.shows("Home 3"));
    stage.show(Filter::All);
    assert!(stage.rows().contains(&"Fix the kitchen tap".to_owned()));
    stage.ui.screen().update(|screen| screen.select(RowId::Folder("Archived".to_owned())));
    stage.press(&["enter", "j", "d", "d"]);
    assert_eq!(stage.ui.offered(), ["Bring it back", "Delete it"]);
    stage.press(&["1"]);
    assert_eq!(stage.list_field("home", "state"), "active");
    stage.show(list("groceries"));
    stage.press(&["d", "d", "2"]);
    stage.must_show("Deleted the list Groceries. Its tasks are in the Inbox. Press u to undo");
    assert_eq!(stage.field("Oat milk", "list"), Value::Null);
    stage.show(Filter::Inbox);
    assert!(stage.rows().contains(&"Oat milk".to_owned()));
    stage.press(&["u"]);
    assert_eq!(stage.field("Oat milk", "list"), "groceries");
}

#[test]
fn a_right_click_opens_a_menu_with_the_same_keys() {
    let stage = Stage::demo();
    stage.click_with(&stage.task("Book the dentist"), MouseButton::Right, Modifiers::NONE);
    assert_eq!(stage.selected_title(), "Book the dentist");
    assert_eq!(stage.ui.offered()[..3], ["Done", "Today", "Tomorrow"]);
    stage.press(&["3"]);
    assert_eq!(stage.field("Book the dentist", "day"), "2026-12-28");
    stage.click_with(&Hit::Row(RowId::List(list("work"))), MouseButton::Right, Modifiers::NONE);
    stage.must_show("Archive or delete");
    stage.press(&["1", "ctrl+u"]);
    stage.enter("Office");
    assert_eq!(stage.list_field("work", "title"), "Office");
}

#[test]
fn a_small_window_shows_one_column_with_an_easy_way_in_and_out() {
    let stage = Stage::demo_at(SMALL, Page::Tasks);
    stage.must_show("‹ Today");
    assert!(!stage.shows("Next 7 days") && !stage.shows("Details"));
    stage.press(&["h"]);
    stage.must_show("Next 7 days");
    assert!(!stage.shows("Back up the photos"));
    stage.press(&["enter", "enter"]);
    stage.must_show("Thu 24 Dec, 3 days late");
    stage.must_show("‹ Today");
    stage.press(&["escape", "h"]);
    stage.click(&Hit::Row(RowId::List(list("work"))));
    stage.must_show("‹ ● Work");
    stage.click(&stage.task("Send the invoice to Acme"));
    stage.click(&stage.task("Send the invoice to Acme"));
    assert_eq!(stage.column(), Column::Details);
    stage.click(&Hit::Column(Column::Tasks));
    assert_eq!(stage.column(), Column::Tasks);
    stage.app.resize(100, 30);
    stage.settle();
    assert!(stage.shows("Details") && !stage.shows("Next 7 days"));
    stage.press(&["h"]);
    assert!(stage.shows("Next 7 days") && stage.shows("Send the invoice") && !stage.shows("Details"));
    stage.press(&["escape"]);
    assert!(stage.shows("Details") && !stage.shows("Next 7 days"));
}

#[test]
fn the_width_decides_how_many_columns_are_shown() {
    let shown = |width: u16| {
        let stage = Stage::demo_at((width, 30), Page::Tasks);
        let has_lists = stage.shows("Next 7 days");
        let has_details = stage.shows("Write anything worth keeping");
        (has_lists, has_details)
    };
    assert_eq!([117, 118].map(shown), [(false, true), (true, true)]);
    assert_eq!([85, 86].map(shown), [(false, false), (false, true)]);
}

#[test]
fn a_task_is_dragged_onto_a_list_when_only_two_columns_fit() {
    let stage = Stage::demo_at((100, 30), Page::Tasks);
    stage.press(&["h"]);
    stage.drag(&stage.task("Back up the photos"), &Hit::Row(RowId::List(list("home"))));
    assert_eq!(stage.field("Back up the photos", "list"), "home");
    assert_eq!(stage.column(), Column::Lists);
    stage.click(&stage.task("Book the dentist"));
    assert_eq!((stage.column(), stage.selected_title().as_str()), (Column::Tasks, "Book the dentist"));
}

#[test]
fn the_wheel_scrolls_the_column_under_the_pointer() {
    let many = (0..80).map(|number| task(&format!("Task {number:02}"), fields! {})).collect();
    let stage = Stage::with(many);
    stage.show(Filter::Inbox);
    let (x, y) = stage.place_of(&stage.task("Task 05"));
    for _ in 0..4 {
        stage.app.scroll(x, y, true);
    }
    stage.settle();
    assert!(!stage.shows("Task 05") && stage.shows("Task 40"));
    assert_eq!(stage.selected(), RowId::List(Filter::Inbox));
    stage.press(&["l", "j"]);
    stage.must_show("Task 01");
    stage.press(&["shift+g"]);
    stage.must_show("Task 79");
}

#[test]
fn a_task_opens_in_its_list_from_the_other_pages() {
    let stage = Stage::demo_at(USUAL, Page::Cockpit);
    stage.press(&["g", "l"]);
    let page = stage.ui.screen().with(|screen| screen.page);
    assert_eq!((page, stage.column()), (Page::Tasks, Column::Tasks));
    let shown = stage.ui.screen().with(|screen| screen.tasks.which.clone());
    assert_eq!(shown, list("work"));
    let stage = Stage::demo_at(USUAL, Page::Cockpit);
    let title = stage.selected_title();
    stage.press(&["p", "3", "shift+m"]);
    stage.app.type_text("home");
    stage.press(&["enter"]);
    assert_eq!((stage.field(&title, "priority"), stage.field(&title, "list")), ("low".into(), "home".into()));
}

#[test]
fn names_with_wide_and_long_letters_never_break_the_columns() {
    let text = "Очень длинное название задачи 買い物に行く 👩‍👩‍👧 которое никуда не помещается целиком";
    let long =
        task(text, fields! { "day": TODAY, "tags": ["один", "два"], "details": format!("{text}\n\n{text}") });
    let stage = Stage::with(vec![long, work(&[text])]);
    for size in [(200, 50), (118, 30), (117, 30), (86, 30), (85, 24), (80, 24), (50, 16), (24, 8)] {
        stage.app.resize(size.0, size.1);
        for keys in [["escape", "h"], ["l", "l"], ["shift+g", "enter"], ["enter", "escape"]] {
            stage.press(&keys);
        }
        assert_eq!(stage.app.text().lines().count(), usize::from(size.1));
    }
    assert!(stage.field(text, "details").as_str().unwrap().starts_with(text));
}

#[test]
fn nothing_is_painted_while_nothing_happens() {
    let stage = Stage::demo();
    for keys in [&["h"][..], &["l", "enter"], &["shift+g", "enter"], &["escape", "shift+m"], &["escape"]] {
        stage.press(keys);
        stage.app.idle(Duration::from_secs(5));
        assert_eq!(stage.app.idle(Duration::from_secs(20)).frames, 0, "{keys:?}");
    }
}

fn five_thousand_tasks() -> Stage {
    let lists = (0..20).map(|number| {
        let title = format!("List {number}");
        Change::set(
            "list",
            format!("list-{number}"),
            fields! { "title": title, "state": "active", "sections": ["One", "Two"] },
        )
    });
    let tasks = (0..5000_i64).map(|number| {
        let day = TODAY.saturating_add((number % 60 - 10).days());
        let more = fields! {
            "list": format!("list-{}", number % 20), "section": if number % 2 == 0 { "One" } else { "Two" },
            "day": if number % 3 == 0 { Value::Null } else { Value::from(day.to_string()) },
            "tags": [format!("tag-{}", number % 7)],
        };
        task(&format!("Task {number}"), more)
    });
    let stage = Stage::with(lists.chain(tasks).collect());
    stage.show(Filter::All);
    stage.press(&["l"]);
    stage
}

fn timed(name: &str, act: &dyn Fn()) {
    let start = std::time::Instant::now();
    for _ in 0..20 {
        act();
    }
    println!("{name}: {:?}", start.elapsed() / 20);
}

#[test]
#[ignore = "measures speed on this computer"]
fn five_thousand_tasks_stay_smooth() {
    let stage = five_thousand_tasks();
    timed("one step down, painted", &|| {
        stage.app.press("j");
        stage.app.render();
    });
    timed("one wheel step, painted", &|| {
        stage.app.scroll(60, 20, true);
        stage.app.render();
    });
    timed("another list and back, painted", &|| {
        for key in ["h", "k", "j", "l"] {
            stage.app.press(key);
        }
        stage.app.render();
    });
    let mut store = stage.store();
    timed("reading every task", &|| drop(life_core::today::every_entry(&store, TODAY)));
    timed("reading everything", &|| drop(Snapshot::of(&store, TODAY, TODAY)));
    timed("opening the store", &|| drop(stage.store()));
    let start = std::time::Instant::now();
    store.commit(Author::Me, vec![task("Task 1", fields! { "top": true })]).unwrap();
    println!("saving: {:?}", start.elapsed());
    timed("a changed task, painted", &|| {
        stage.app.press("!");
        stage.app.render();
    });
}

fn several_years_of_records() -> Vec<Change> {
    let words = ["coffee", "bread and milk", "taxi home", "new shoes", "lunch with Olga", "pharmacy"];
    let day = |back: usize| TODAY.saturating_sub((back as i64).days());
    let spent = (0..3000).map(|number| {
        let fields = fields! {
            "type": "expense", "text": words[number % words.len()], "amount": "4.50", "currency": "USD",
            "account": "bank", "category": "food", "day": day(number / 3),
        };
        Change::set("transaction", format!("spent-{number}"), fields)
    });
    let notes = (0..1500).map(|number| {
        let text = format!("Thought {number} about {}", words[number % words.len()]);
        Change::set(
            "entry",
            format!("note-{number}"),
            fields! { "type": "note", "text": text, "state": "open", "day": day(number) },
        )
    });
    let account = Change::set(
        "account",
        "bank",
        fields! { "name": "bank", "type": "bank", "currency": "USD", "state": "open" },
    );
    std::iter::once(account).chain(spent).chain(notes).collect()
}

#[test]
#[ignore = "measures speed on this computer"]
fn searching_five_thousand_tasks_and_years_of_records_is_instant() {
    let stage = five_thousand_tasks();
    stage.store().commit(Author::Me, several_years_of_records()).unwrap();
    stage.app.idle(Duration::from_secs(3));
    let (store, data) = (stage.store(), Snapshot::of(&stage.store(), TODAY, TODAY));
    println!("things: {}", Index::of(&store, &data).len());
    timed("making the index", &|| drop(Index::of(&store, &data)));
    timed("opening the window and closing it, painted", &|| {
        stage.app.press("/");
        stage.app.render();
        stage.app.press("escape");
    });
    stage.app.press("/");
    stage.app.idle(Duration::from_millis(1));
    for typed in ["t", "ta", "task 12", "coffee", "milk 14", "цщкл", "tsak 77", "zzzzzz", "thuoght abuot"]
    {
        let letters: Vec<String> = typed.chars().map(String::from).collect();
        let mut slowest = std::time::Duration::ZERO;
        for letter in &letters {
            let start = std::time::Instant::now();
            stage.app.type_text(letter);
            stage.app.render();
            slowest = slowest.max(start.elapsed());
        }
        println!("typing {typed:?}, the slowest key, painted: {slowest:?}, found {}", stage.ui.found().len());
        stage.app.press("ctrl+u");
    }
}

#[test]
fn a_task_points_at_its_goal_and_the_goal_in_the_details_opens_it() {
    for size in [USUAL, SMALL] {
        let stage = Stage::demo_at(size, Page::Tasks);
        stage.show(Filter::Today);
        stage.choose("Finish the pricing page");
        let is_marked = |line: &str| line.contains("Finish the pricing page") && line.contains('→');
        assert!(stage.app.text().lines().any(is_marked), "{}", stage.app.text());
        stage.press(&["enter"]);
        stage.must_show("→ Launch the product");
        stage.must_show("change");
        let goal = stage.field("Finish the pricing page", "goal");
        let goal = RowId::Goal(goal.as_str().unwrap().to_owned());
        stage.click(&Hit::ShowOnGoals(goal.clone()));
        assert_eq!(
            (stage.ui.screen().with(|screen| screen.page), stage.selected()),
            (Page::Goals, goal.clone())
        );
        stage.press(&["escape"]);
        assert_eq!(stage.ui.screen().with(|screen| screen.page), Page::Tasks);
        stage.choose("Finish the pricing page");
        stage.press(&["enter"]);
        stage.click(&Hit::Chip(Detail::Goal));
        stage.must_show("No goal");
        stage.press(&["escape"]);
        assert_eq!(stage.selected(), RowId::Detail(Detail::Goal));
        stage.press(&["g", "l"]);
        assert_eq!(stage.selected(), goal);
    }
}

#[test]
fn a_goal_never_takes_the_place_of_the_list_and_is_whole_in_the_details() {
    let stage = Stage::demo();
    let goal = "Speak Spanish well enough for the exam in June";
    stage.press(&["a"]);
    stage.enter(&format!("goal {goal} 0..100 % @06-01"));
    let store = Store::open(stage.folder.path(), "desktop").unwrap();
    let spanish = store.records("goal").find(|record| record.fields["title"] == goal).unwrap();
    let link = fields! { "goal": spanish.reference };
    let mut phone = Store::open(stage.folder.path(), "phone").unwrap();
    phone
        .commit(Author::Me, vec![Change::set("entry", stage.reference("Send the invoice to Acme"), link)])
        .unwrap();
    stage.app.idle(Duration::from_millis(1500));
    stage.choose("Send the invoice to Acme");
    let frame = stage.app.text();
    let line = frame.lines().find(|line| line.contains("Send the invoice") && line.contains("Work")).unwrap();
    let (arrow, list) = (line.find('→').expect(&frame), line.rfind("Work").unwrap());
    assert!(arrow < list && line.contains("→ Speak"), "{line}");
    stage.press(&["enter"]);
    let words: Vec<&str> = goal.split(' ').collect();
    let whole = words.iter().all(|word| stage.shows(word));
    assert!(whole && stage.shows("change"), "{}", stage.app.text());
}

#[test]
fn days_in_plain_words_are_understood_in_tasks() {
    let stage = Stage::demo();
    for (line, text, day, time) in [
        ("Pay tax 15 jan", "Pay tax", "2027-01-15", Value::Null),
        ("Meet Ann fri 15:00", "Meet Ann", "2027-01-01", "15:00".into()),
        ("Plan next monday", "Plan", "2026-12-28", Value::Null),
        ("Buy milk in 3 days", "Buy milk", "2026-12-30", Value::Null),
        ("купить гвозди завтра", "купить гвозди", "2026-12-28", Value::Null),
        ("Позвонить маме завтра в 18:00", "Позвонить маме", "2026-12-28", "18:00".into()),
    ] {
        stage.press(&["a"]);
        stage.enter(line);
        assert_eq!((stage.field(text, "day"), stage.field(text, "time")), (day.into(), time), "{line}");
    }
}
