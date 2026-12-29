use super::*;
use life_core::arrange::GroupKey;
use life_core::matrix::Quarter;
use life_core::views::TasksView;
use life_tui::tasks::Spot;
use life_tui::timegrid::Place;

fn at_work() -> Stage {
    at_work_in(USUAL)
}

fn at_work_in(size: (u16, u16)) -> Stage {
    let stage = Stage::demo_at(size, Page::Tasks);
    stage.show(list("work"));
    stage.press(&["l"]);
    stage
}

fn section(name: &str) -> RowId {
    RowId::Group(GroupKey::Section(Some(name.to_owned())))
}

impl Stage {
    fn turn(&self, view: TasksView) {
        self.click(&Hit::TasksView(view));
        assert_eq!(self.view(), view);
    }

    fn view(&self) -> TasksView {
        self.ui.screen().with(|screen| screen.tasks.view())
    }

    fn lane(&self, title: &str) -> Vec<String> {
        let rows = self.rows();
        let is_title = |row: &String| row.starts_with("v ") && row.contains(' ');
        let at = rows.iter().position(|row| row.starts_with(&format!("v {title}")) && is_title(row));
        let at = at.unwrap_or_else(|| panic!("no {title} in {rows:?}"));
        rows[at + 1..].iter().take_while(|row| !row.starts_with("v ")).cloned().collect()
    }

    fn fields_of(&self, text: &str) -> Value {
        let names =
            ["day", "last_day", "time", "list", "section", "order", "goal", "minutes", "priority", "top"];
        Value::from_iter(names.map(|name| (name, self.field(text, name))))
    }

    fn count(&self) -> usize {
        self.store().event_count()
    }

    fn hold(&self, from: &Hit, to: (u16, u16)) {
        let (x, y) = self.place_of(from);
        let event = |kind, (x, y)| {
            self.app.event(Event::Mouse(MouseEvent { kind, x, y, modifiers: Modifiers::NONE }));
        };
        event(MouseEventKind::Down(MouseButton::Left), (x, y));
        event(MouseEventKind::Drag(MouseButton::Left), to);
        self.settle();
        event(MouseEventKind::Drag(MouseButton::Left), to);
        self.settle();
    }

    fn let_go(&self, (x, y): (u16, u16)) {
        let kind = MouseEventKind::Up(MouseButton::Left);
        self.app.event(Event::Mouse(MouseEvent { kind, x, y, modifiers: Modifiers::NONE }));
        self.settle();
    }
}

#[test]
fn each_list_remembers_its_view_and_the_chosen_task_stays_chosen() {
    let stage = at_work();
    stage.choose("Send the invoice to Acme");
    assert_eq!(stage.view(), TasksView::List);
    for view in [TasksView::Board, TasksView::Matrix, TasksView::Timeline, TasksView::List] {
        stage.press(&["v"]);
        assert_eq!((stage.view(), stage.selected_title().as_str()), (view, "Send the invoice to Acme"));
    }
    stage.turn(TasksView::Board);
    stage.show(list("home"));
    assert_eq!(stage.view(), TasksView::List);
    stage.press(&["v", "v"]);
    assert_eq!(stage.view(), TasksView::Matrix);
    let stage = stage.opened_again();
    stage.show(list("home"));
    assert_eq!(stage.view(), TasksView::Matrix);
    stage.show(list("work"));
    assert_eq!(stage.view(), TasksView::Board);
    stage.show(Filter::Done);
    stage.press(&["v"]);
    stage.must_show("always shown as a list");
}

#[test]
fn a_subtask_leads_to_its_task_and_details_stay_open_in_every_view() {
    let stage = at_work();
    stage.choose("Compare the three plans");
    stage.press(&["v"]);
    assert_eq!(stage.selected_title(), "Finish the pricing page");
    stage.press(&["enter"]);
    assert_eq!(stage.column(), Column::Details);
    stage.must_show("Ask Olga for the photo.");
    for _ in 0..3 {
        stage.press(&["v"]);
        stage.must_show("Ask Olga for the photo.");
    }
    stage.press(&["escape"]);
    assert_eq!((stage.column(), stage.view()), (Column::Tasks, TasksView::List));
}

#[test]
fn keys_walk_over_a_board() {
    let stage = at_work();
    stage.press(&["v"]);
    assert_eq!(stage.selected_title(), "Finish the pricing page");
    let walk = |key: &str, expected: &str| {
        stage.press(&[key]);
        assert_eq!(stage.selected_title(), expected, "after {key}");
    };
    walk("j", "Order the test prints");
    walk("l", "Prepare the client workshop");
    walk("j", "Ask two clients for a quote");
    walk("j", "Ask two clients for a quote");
    walk("l", "Ask two clients for a quote");
    walk("h", "Write the launch letter");
    walk("G", "Write the launch letter");
    stage.press(&["g", "g"]);
    walk("k", "Website");
    walk("l", "Clients");
    walk("j", "Send the invoice to Acme");
    stage.press(&["h", "h"]);
    assert_eq!(stage.column(), Column::Lists);
}

#[test]
fn a_card_is_carried_with_keys_and_changes_only_its_column_and_order() {
    let stage = at_work();
    stage.press(&["v", "j", "w"]);
    stage.must_show("Carry Order the test prints");
    stage.press(&["l"]);
    stage.must_show("Move to Clients: Order the test prints");
    let before = stage.fields_of("Order the test prints");
    let count = stage.count();
    stage.press(&["enter"]);
    assert_eq!(
        stage.lane("Clients"),
        [
            "Send the invoice to Acme",
            "Order the test prints",
            "Prepare the client workshop",
            "Ask two clients for a quote"
        ]
    );
    assert_eq!(stage.count(), count + 1);
    let changed = |name: &str| before[name] != stage.field("Order the test prints", name);
    assert!(changed("section") && changed("order"));
    assert!(!["day", "time", "list", "goal", "minutes"].into_iter().any(changed));
    assert_eq!(stage.selected_title(), "Order the test prints");
    stage.press(&["u"]);
    assert_eq!(stage.lane("Website").len(), 3);
    assert_eq!(stage.field("Order the test prints", "section"), "Website");
    stage.press(&["w", "l", "escape"]);
    stage.must_show("Nothing moved");
    assert_eq!(stage.field("Order the test prints", "section"), "Website");
    stage.press(&["shift+j"]);
    assert_eq!(stage.lane("Website")[2], "Order the test prints");
    stage.press(&["shift+j"]);
    stage.must_show("w carries it to another place");
}

#[test]
fn a_card_is_dragged_with_a_mark_where_it_lands() {
    let stage = at_work();
    stage.press(&["v"]);
    let (x, y) = stage.place_of(&stage.task("Prepare the client workshop"));
    stage.hold(&stage.task("Finish the pricing page"), (x, y));
    stage.must_show("Move to Clients: Finish the pricing page");
    assert!(
        stage.app.text().lines().nth(usize::from(y) + 1).unwrap().contains("━━━━"),
        "{}",
        stage.app.text()
    );
    let spot = Spot::After(RowId::Entry(stage.reference("Prepare the client workshop")));
    let shown = stage.ui.screen().with(|screen| screen.tasks.carrying.clone().unwrap().spot);
    assert_eq!(shown, Some(spot));
    stage.let_go((x, y));
    assert_eq!(stage.lane("Clients")[2], "Finish the pricing page");
    stage.must_show("Moved to Clients: Finish the pricing page. Press u to undo");
    stage.press(&["u"]);
    assert_eq!(stage.lane("Website")[0], "Finish the pricing page");
}

#[test]
fn a_card_can_be_dropped_on_the_box_of_another_card_and_on_the_plus_of_a_column() {
    let stage = at_work();
    let card = stage.task("Finish the pricing page");
    let hits_of = |view: TasksView, over: &str, plus: GroupKey| {
        stage.turn(view);
        [Hit::Box(stage.reference(over)), Hit::AddTo(plus)].map(|hit| stage.place_of(&hit))
    };
    let clients = GroupKey::Section(Some("Clients".to_owned()));
    let neither = GroupKey::Quarter(Quarter::named("neither"));
    let important = "Prepare the client workshop";
    let on_board = hits_of(TasksView::Board, important, clients);
    for place in on_board {
        stage.hold(&card, place);
        stage.must_show("Move to Clients: Finish the pricing page");
        stage.let_go(place);
        assert_eq!(stage.field("Finish the pricing page", "section"), "Clients");
        assert_eq!(stage.field(important, "state"), "open");
        stage.press(&["u"]);
        assert_eq!(stage.field("Finish the pricing page", "section"), "Website");
    }
    let on_matrix = hits_of(TasksView::Matrix, important, neither);
    for (place, name) in on_matrix.into_iter().zip(["Important, not urgent", "Neither"]) {
        stage.hold(&card, place);
        stage.must_show(&format!("Move to {name}: Finish the pricing page"));
        stage.let_go(place);
        stage.must_show(&format!("Moved to {name}, now"));
        stage.press(&["u"]);
    }
}

#[test]
fn a_task_dropped_on_a_row_of_the_matrix_takes_its_place() {
    let stage = at_work();
    stage.turn(TasksView::Matrix);
    let field = "Important, not urgent";
    let [letter, workshop, quote] =
        ["Write the launch letter", "Prepare the client workshop", "Ask two clients for a quote"];
    let invoice = "Send the invoice to Acme";
    let drop_on = |task: &str, over: &str| {
        stage.drag(&stage.task(task), &stage.task(over));
        stage.lane(field)
    };
    assert_eq!(stage.lane(field), [letter, workshop, quote]);
    assert_eq!(drop_on(invoice, workshop), [letter, invoice, workshop, quote]);
    assert_eq!(stage.field(invoice, "day"), "2026-12-30");
    stage.press(&["u"]);
    assert_eq!(drop_on(letter, workshop), [workshop, letter, quote]);
    assert_eq!(drop_on(quote, workshop), [quote, workshop, letter]);
}

#[test]
fn a_narrow_field_shortens_a_date_instead_of_losing_it() {
    let told = [80, 90, 100, 110, 120, 130].map(|width| {
        let stage = at_work_in((width, 40));
        stage.turn(TasksView::Matrix);
        let text = stage.app.text();
        let row = text.lines().find(|line| line.contains("Order the test")).unwrap().to_owned();
        assert!(row.contains("Tomorrow"), "{width}: {row}");
        (row.contains("Tomorrow 14:00–15:30"), row.contains("Tomorrow 14:00 "))
    });
    assert!(told.contains(&(true, false)) && told.contains(&(false, true)), "{told:?}");
}

#[test]
fn cards_are_added_at_the_top_and_at_the_end_of_a_column() {
    let stage = at_work();
    stage.press(&["v", "l"]);
    stage.add("Call the printer !low");
    assert_eq!(stage.lane("Clients").last().unwrap(), "Call the printer");
    stage.press(&["g", "g", "k", "a"]);
    stage.must_show("○ task   in Work / Clients");
    stage.enter("Thank Acme");
    assert_eq!(stage.lane("Clients")[0], "Thank Acme");
    assert_eq!(stage.selected_title(), "Thank Acme");
    stage.click(&Hit::AddTo(GroupKey::Section(Some("Website".to_owned()))));
    stage.enter("Fix the footer");
    assert_eq!(stage.lane("Website")[0], "Fix the footer");
}

#[test]
fn columns_are_made_renamed_moved_and_removed() {
    let stage = at_work();
    stage.press(&["v"]);
    stage.click(&Hit::NewSection);
    stage.enter("waiting");
    assert_eq!(stage.selected(), section("Waiting"));
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["Website", "Clients", "Waiting"]));
    stage.press(&["shift+k"]);
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["Website", "Waiting", "Clients"]));
    stage.press(&["i", "ctrl+u"]);
    stage.enter("On hold");
    assert_eq!(stage.selected(), section("On hold"));
    let title = |name: &str| Hit::Row(section(name));
    let places = stage.places_of(&title("On hold"));
    let website = stage.places_of(&title("Website"))[0];
    stage.app.drag(places[0], website);
    stage.settle();
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["On hold", "Website", "Clients"]));
    stage.press(&["d", "d"]);
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["Website", "Clients"]));
    stage.press(&["u"]);
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["On hold", "Website", "Clients"]));
}

#[test]
fn a_list_without_sections_gets_columns_from_its_board() {
    let stage = Stage::demo();
    stage.show(list("home"));
    stage.press(&["l", "v"]);
    stage.must_show("by date");
    stage.click(&Hit::NewSection);
    stage.enter("Soon");
    stage.must_show("by section");
    assert_eq!(stage.lane("Soon"), Vec::<String>::new());
    assert_eq!(stage.lane("Without a section").len(), 3);
}

#[test]
fn finished_cards_are_a_column_that_comes_and_goes() {
    let stage = at_work();
    stage.press(&["v"]);
    stage.must_show("11 done");
    assert!(!stage.rows().iter().any(|row| row.starts_with("v Done")));
    stage.press(&["l"]);
    stage.must_show("z show done");
    stage.press(&["z"]);
    stage.must_show("z hide done");
    assert_eq!(stage.lane("Done").len(), 11);
    let done = Hit::Row(RowId::Group(GroupKey::Finished));
    stage.drag(&stage.task("Send the invoice to Acme"), &done);
    assert_eq!(stage.field("Send the invoice to Acme", "state"), "done");
    stage.choose("Send the invoice to Acme");
    stage.drag(&stage.task("Send the invoice to Acme"), &Hit::Row(section("Website")));
    assert_eq!(
        (
            stage.field("Send the invoice to Acme", "state"),
            stage.field("Send the invoice to Acme", "section")
        ),
        ("open".into(), "Website".into())
    );
    stage.press(&["u"]);
    assert_eq!(stage.field("Send the invoice to Acme", "state"), "done");
    stage.press(&["z"]);
    assert!(!stage.rows().iter().any(|row| row.starts_with("v Done")));
}

#[test]
fn a_board_follows_the_chosen_grouping() {
    let stage = Stage::demo();
    stage.show(Filter::All);
    stage.press(&["l", "v"]);
    stage.choose("Send the invoice to Acme");
    stage.press(&["w", "l", "enter"]);
    assert_eq!(stage.field("Send the invoice to Acme", "day"), "2026-12-28");
    stage.press(&["u", "shift+s"]);
    stage.app.type_text("priority");
    stage.press(&["enter"]);
    stage.choose("Send the invoice to Acme");
    stage.press(&["w", "l", "enter"]);
    assert_eq!(stage.field("Send the invoice to Acme", "priority"), "medium");
    assert_eq!(stage.field("Send the invoice to Acme", "day"), "2026-12-27");
    stage.add("Read the contract");
    assert_eq!(stage.field("Read the contract", "priority"), "medium");
    stage.press(&["shift+s"]);
    stage.app.type_text("group by list");
    stage.press(&["enter"]);
    stage.choose("Oat milk");
    stage.press(&["w", "h", "enter"]);
    assert_eq!(stage.field("Oat milk", "list"), "home");
}

#[test]
fn columns_that_do_not_fit_scroll_sideways() {
    let sections = ["One", "Two", "Three", "Four", "Five", "Six"];
    let tasks = sections
        .iter()
        .map(|name| task(&format!("Task {name}"), fields! { "list": "work", "section": name }));
    let stage = Stage::with(std::iter::once(work(&sections)).chain(tasks).collect());
    stage.show(list("work"));
    stage.press(&["l", "v"]);
    stage.must_show("3 more ›");
    stage.press(&["l", "l", "l"]);
    assert_eq!(stage.selected_title(), "Task Four");
    stage.must_show("‹ 1 more");
    stage.must_show("2 more ›");
    stage.click(&Hit::Side(1));
    stage.must_show("‹ 2 more");
    stage.must_show("1 more ›");
    stage.press(&["h", "h", "h"]);
    assert!(!stage.shows("‹ 1 more") && stage.shows("3 more ›"));
}

fn field(name: &str) -> Hit {
    use life_core::matrix::Quarter;
    Hit::Row(RowId::Group(GroupKey::Quarter(Quarter::named(name))))
}

#[test]
fn a_task_that_a_view_cannot_show_is_chosen_again_in_the_next_one() {
    let stage = Stage::demo_at(SMALL, Page::Tasks);
    stage.show(list("work"));
    stage.choose("Ask two clients for a quote");
    stage.press(&["v", "v", "v"]);
    assert_eq!(stage.selected_title(), "Order the test prints");
    stage.press(&["v"]);
    assert_eq!(stage.selected_title(), "Ask two clients for a quote");
    let stage = at_work();
    stage.choose("Ask two clients for a quote");
    stage.press(&["v", "v", "v"]);
    assert_eq!(stage.selected_title(), "Ask two clients for a quote");
    stage.must_show("To plan  1");
}

#[test]
fn the_matrix_moves_a_task_by_the_smallest_change_and_says_it() {
    let stage = at_work();
    stage.turn(TasksView::Matrix);
    assert_eq!(stage.lane("Important and urgent"), ["Finish the pricing page", "Send the invoice to Acme"]);
    assert_eq!(stage.lane("Urgent, not important"), ["Order the test prints"]);
    stage.choose("Order the test prints");
    stage.press(&["w", "k", "k", "enter"]);
    assert_eq!(stage.field("Order the test prints", "priority"), "medium");
    assert_eq!(stage.field("Order the test prints", "day"), "2026-12-28");
    stage.must_show("Moved to Important and urgent, now medium priority: Order the test prints. Press u");
    stage.press(&["u"]);
    assert_eq!(stage.field("Order the test prints", "priority"), Value::Null);
    stage.drag(&stage.task("Send the invoice to Acme"), &field("neither"));
    assert_eq!(
        (stage.field("Send the invoice to Acme", "priority"), stage.field("Send the invoice to Acme", "day")),
        ("low".into(), "2026-12-30".into())
    );
    stage.must_show("Moved to Neither, now low priority, on Wed 30 Dec: Send the invoice to Acme");
    stage.press(&["u"]);
    assert_eq!(stage.field("Send the invoice to Acme", "day"), "2026-12-27");
}

#[test]
fn keys_walk_over_the_four_fields() {
    let stage = at_work();
    stage.turn(TasksView::Matrix);
    stage.choose("Finish the pricing page");
    let walk = |key: &str, expected: &str| {
        stage.press(&[key]);
        assert_eq!(stage.selected_title(), expected, "after {key}");
    };
    walk("l", "Write the launch letter");
    walk("j", "Prepare the client workshop");
    walk("h", "Send the invoice to Acme");
    walk("j", "Urgent, not important");
    walk("j", "Order the test prints");
    walk("l", "Neither");
    walk("k", "Ask two clients for a quote");
    stage.press(&["h", "g", "g", "k", "h"]);
    assert_eq!(stage.column(), Column::Lists);
}

#[test]
fn rules_of_the_matrix_are_changed_and_put_back() {
    let stage = at_work();
    stage.turn(TasksView::Matrix);
    stage.choose("Finish the pricing page");
    stage.press(&["shift+s"]);
    stage.must_show("Rule of Important and urgent");
    assert_eq!(stage.ui.offered()[..5], ["Priority", "Date", "Lists", "Tags", "Name"]);
    stage.press(&["enter"]);
    stage.must_show("Priority in Important and urgent");
    stage.press(&["down", "enter"]);
    stage.must_show("Priority in Important and urgent");
    stage.press(&["escape"]);
    stage.must_show("Important and urgent: high, top task, within 2 days");
    let rule = |name: &str| {
        let store = stage.store();
        store.record("matrix", "important-urgent").and_then(|rule| rule.fields.get(name).cloned())
    };
    assert_eq!(rule("priorities"), Some(Value::from(vec!["high", "top"])));
    stage.press(&["shift+s"]);
    stage.app.type_text("date");
    stage.press(&["enter"]);
    stage.app.type_text("5");
    stage.press(&["enter"]);
    assert_eq!(rule("date"), Some(Value::from("within 5 days")));
    stage.press(&["shift+s"]);
    stage.app.type_text("name");
    stage.press(&["enter", "ctrl+u"]);
    stage.enter("Do first");
    stage.must_show("Do first 2");
    stage.press(&["shift+s"]);
    stage.app.type_text("back");
    stage.press(&["enter"]);
    stage.must_show("Important and urgent 2");
    stage.press(&["u"]);
    stage.must_show("Do first 2");
    stage.press(&["u"]);
    stage.must_show("Undone: Do first");
    stage.press(&["u", "u"]);
    stage.must_show("Undone: Important and urgent");
    stage.must_show("Important and urgent 2");
}

#[test]
fn tasks_in_no_field_are_counted_and_shown() {
    let stage = at_work();
    stage.turn(TasksView::Matrix);
    stage.click(&field("neither"));
    stage.press(&["e"]);
    stage.app.type_text("priority");
    stage.press(&["enter", "enter", "escape"]);
    stage.click(&field("urgent"));
    stage.press(&["z"]);
    stage.must_show("Every task is in a field");
    stage.press(&["shift+s"]);
    stage.app.type_text("priority");
    stage.press(&["enter", "4", "escape"]);
    stage.must_show("1 in no field");
    assert!(!stage.shows("Order the test prints"));
    stage.press(&["z"]);
    stage.must_show("In no field 1");
    assert_eq!(stage.lane("In no field"), ["Order the test prints"]);
    stage.press(&["j", "w", "k", "enter"]);
    assert!(!stage.shows("In no field"));
    stage.press(&["u", "z"]);
    stage.must_show("1 in no field");
}

#[test]
fn a_new_task_belongs_to_the_field_it_is_added_to() {
    let stage = at_work();
    stage.turn(TasksView::Matrix);
    let add = Hit::AddTo(GroupKey::Quarter(life_core::matrix::Quarter::named("important")));
    stage.click(&add);
    stage.must_show("○ task   in Work   medium priority   without a date");
    stage.enter("Plan the spring");
    assert_eq!(stage.lane("Important, not urgent")[0], "Plan the spring");
    assert_eq!(
        (stage.field("Plan the spring", "priority"), stage.field("Plan the spring", "list")),
        ("medium".into(), "work".into())
    );
}

fn day(day: i8) -> Hit {
    let day = if day > 20 { date(2026, 12, day) } else { date(2027, 1, day) };
    Hit::Place(Place::Day(day))
}

fn on_the_timeline() -> Stage {
    let stage = at_work();
    stage.turn(TasksView::Timeline);
    stage
}

impl Stage {
    fn days(&self, text: &str) -> (Value, Value) {
        (self.field(text, "day"), self.field(text, "last_day"))
    }

    fn cell(&self, text: &str, day: i8) -> (u16, u16) {
        let x = self.places_of(&self::day(day)).first().unwrap().0;
        (x, self.place_of(&self.task(text)).1)
    }

    fn drag_from(&self, from: (u16, u16), to: (u16, u16)) {
        self.app.drag(from, to);
        self.settle();
    }

    fn wait(&self) {
        self.app.idle(Duration::from_millis(900));
    }
}

const LETTER: &str = "Write the launch letter";

#[test]
fn days_change_on_the_timeline_with_keys() {
    let stage = on_the_timeline();
    stage.choose(LETTER);
    let count = stage.count();
    stage.press(&["shift+j", "shift+j", "shift+k"]);
    stage.must_show("Thu 31 Dec to Sat 2 Jan: Write the launch letter");
    stage.wait();
    assert_eq!(stage.days(LETTER), ("2026-12-31".into(), "2027-01-02".into()));
    assert_eq!(stage.count(), count + 1);
    stage.must_show("Moved to Thu 31 Dec to Sat 2 Jan");
    stage.press(&["-", "-"]);
    stage.wait();
    assert_eq!(stage.days(LETTER), ("2026-12-31".into(), Value::Null));
    stage.must_show("Takes 1 day now: Write the launch letter");
    stage.press(&["u", "u"]);
    assert_eq!(stage.days(LETTER), ("2026-12-30".into(), "2027-01-01".into()));
    stage.press(&["w", "l", "l", "+", "enter"]);
    assert_eq!(stage.days(LETTER), ("2027-01-01".into(), "2027-01-04".into()));
    stage.press(&["u", "<"]);
    assert_eq!(stage.days(LETTER), (Value::Null, Value::Null));
    stage.must_show("P shows it");
    stage.press(&["u"]);
    stage.choose(LETTER);
    stage.press(&["t"]);
    assert_eq!(stage.days(LETTER).0, "2026-12-27");
}

#[test]
fn a_time_stays_when_a_task_moves_by_days() {
    let stage = on_the_timeline();
    stage.choose("Order the test prints");
    stage.press(&["shift+j"]);
    stage.wait();
    assert_eq!(stage.days("Order the test prints").0, "2026-12-29");
    stage.press(&["w", "g", "g", "l", "enter"]);
    assert_eq!(stage.days("Order the test prints").0, "2026-12-30");
    assert_eq!(stage.field("Order the test prints", "time"), "14:00");
    stage.press(&["+"]);
    stage.wait();
    assert_eq!(stage.days("Order the test prints").1, "2026-12-31");
    assert_eq!(stage.field("Order the test prints", "time"), "14:00");
}

#[test]
fn a_bar_is_dragged_by_its_body_and_its_edges() {
    let stage = on_the_timeline();
    let second = stage.cell(LETTER, 31);
    stage.drag_from(second, stage.cell(LETTER, 4));
    assert_eq!(stage.days(LETTER), ("2027-01-03".into(), "2027-01-05".into()));
    stage.press(&["u"]);
    let last = stage.place_of(&Hit::LastDay(stage.reference(LETTER)));
    stage.drag_from(last, stage.cell(LETTER, 3));
    assert_eq!(stage.days(LETTER), ("2026-12-30".into(), "2027-01-03".into()));
    stage.must_show("Takes 5 days now");
    stage.press(&["u"]);
    let first = stage.place_of(&Hit::FirstDay(stage.reference(LETTER)));
    stage.drag_from(first, stage.cell(LETTER, 28));
    assert_eq!(stage.days(LETTER), ("2026-12-28".into(), "2027-01-01".into()));
    stage.press(&["u"]);
    assert_eq!(stage.days(LETTER), ("2026-12-30".into(), "2027-01-01".into()));
    stage.choose("Finish the pricing page");
    let last = stage.place_of(&Hit::LastDay(stage.reference(LETTER)));
    stage.app.click(last.0, last.1);
    stage.settle();
    assert_eq!((stage.selected_title().as_str(), stage.column()), (LETTER, Column::Tasks));
    stage.app.click(last.0, last.1);
    stage.settle();
    assert_eq!(stage.column(), Column::Details);
}

#[test]
fn an_empty_place_adds_a_task_with_exactly_those_days() {
    let stage = on_the_timeline();
    let y = stage.places_of(&day(5)).last().unwrap().1;
    let x = |day: i8| stage.places_of(&self::day(day)).first().unwrap().0;
    stage.drag_from((x(5), y), (x(7), y));
    stage.must_show("○ task   Tue 5 Jan to Thu 7 Jan");
    stage.enter("Visit the printer");
    assert_eq!(stage.days("Visit the printer"), ("2027-01-05".into(), "2027-01-07".into()));
    assert_eq!(stage.field("Visit the printer", "list"), "work");
    assert_eq!(stage.selected_title(), "Visit the printer");
    stage.press(&["g", "g"]);
    assert_eq!(stage.selected(), RowId::Calendar);
    stage.press(&["g", "d"]);
    stage.enter("12 jan");
    stage.press(&["l", "+", "enter"]);
    stage.must_show("○ task   Wed 13 Jan to Thu 14 Jan");
    stage.enter("Fair");
    assert_eq!(stage.days("Fair"), ("2027-01-13".into(), "2027-01-14".into()));
    stage.app.click(x(6), y);
    stage.settle();
    let line = stage.app.text().lines().nth(usize::from(y)).unwrap().to_owned();
    assert!(line.contains("+ Wed 6 Jan"), "{line}");
    stage.app.click(x(6), y);
    stage.settle();
    stage.enter("Rest");
    assert_eq!(stage.days("Rest"), ("2027-01-06".into(), Value::Null));
}

#[test]
fn tasks_without_a_day_wait_beside_the_timeline() {
    let stage = on_the_timeline();
    let quote = "Ask two clients for a quote";
    stage.must_show("1 to plan");
    stage.press(&["shift+p"]);
    assert_eq!(stage.selected_title(), quote);
    let (_, y) = stage.places_of(&day(30))[0];
    let x = stage.places_of(&day(6))[0].0;
    stage.drag_from(stage.place_of(&stage.task(quote)), (x, y + 8));
    assert_eq!(stage.days(quote), ("2027-01-06".into(), Value::Null));
    stage.must_show("Every task has a day.");
    let to_plan = Hit::Place(Place::ToPlan);
    stage.drag(&stage.task(quote), &to_plan);
    assert_eq!(stage.days(quote), (Value::Null, Value::Null));
    stage.must_show("No day any more: Ask two clients for a quote");
    stage.choose(quote);
    stage.press(&["enter"]);
    assert_eq!(stage.days(quote).0, "2026-12-27");
    stage.press(&["shift+p"]);
    assert!(!stage.shows("Every task has a day."));
}

#[test]
fn a_bar_can_be_dropped_on_another_list() {
    let stage = on_the_timeline();
    stage.drag(&stage.task(LETTER), &Hit::Row(RowId::List(list("home"))));
    assert_eq!(stage.field(LETTER, "list"), "home");
    assert_eq!(stage.days(LETTER), ("2026-12-30".into(), "2027-01-01".into()));
}

#[test]
fn a_repeating_task_shows_its_next_date_and_asks_which_one_moves() {
    let stage = Stage::demo();
    stage.show(Filter::Inbox);
    stage.press(&["l", "v", "v", "v"]);
    let plants = "Water the plants";
    assert_eq!(stage.rows().iter().filter(|row| *row == plants).count(), 1);
    stage.choose(plants);
    stage.press(&["shift+j"]);
    stage.wait();
    stage.must_show("every one");
    stage.press(&["escape"]);
    stage.must_show("Nothing moved");
    stage.press(&["w", "l", "enter", "e"]);
    stage.must_show("every one: Water the plants");
    stage.press(&["u"]);
    assert_eq!(stage.field(plants, "day"), "2026-12-31");
}

#[test]
fn the_timeline_turns_and_changes_its_scale() {
    let stage = on_the_timeline();
    stage.must_show("weeks, by section");
    stage.press(&["]"]);
    assert!(stage.places_of(&day(28)).is_empty());
    stage.must_show("‹ ★ Finish the pricing page, 27 Dec");
    stage.click(&Hit::Today);
    assert!(!stage.places_of(&day(28)).is_empty());
    stage.press(&[")"]);
    stage.must_show("months, by section");
    stage.must_show("March");
    stage.press(&["(", "("]);
    stage.must_show("days, by section");
    stage.must_show("Mon 28");
    stage.press(&["("]);
    stage.must_show("Days are the closest");
    stage.press(&["shift+s"]);
    stage.app.type_text("weeks");
    stage.press(&["enter"]);
    stage.must_show("weeks, by section");
    let stage = stage.opened_again();
    stage.show(list("work"));
    stage.must_show("weeks, by section");
}

#[test]
fn marked_tasks_move_together_on_the_timeline() {
    let stage = on_the_timeline();
    stage.choose(LETTER);
    stage.press(&["shift+v", "j", "shift+v"]);
    stage.must_show("2 marked");
    stage.press(&["shift+j"]);
    assert_eq!(stage.days(LETTER).0, "2026-12-31");
    assert_eq!(stage.days("Send the invoice to Acme").0, "2026-12-28");
    stage.must_show("2 tasks a day later");
    stage.press(&["u"]);
    assert_eq!(stage.days(LETTER).0, "2026-12-30");
    assert_eq!(stage.days("Send the invoice to Acme").0, "2026-12-27");
}

#[test]
fn every_view_paints_in_every_size_and_rests_when_nothing_happens() {
    for size in [(24, 8), (40, 12), (60, 20), (80, 24), (100, 30), (130, 40), (200, 60)] {
        for filter in
            [list("work"), Filter::Today, Filter::All, Filter::Tag("calls".to_owned()), list("groceries")]
        {
            let stage = Stage::demo_at(size, Page::Tasks);
            stage.show(filter);
            stage.press(&["l", "v"]);
            for _ in 0..3 {
                stage.press(&[
                    "j", "l", "j", "enter", "escape", "w", "l", "escape", "z", "h", "shift+p", "h", "l",
                ]);
                stage.press(&["1", "2"]);
                stage.app.idle(Duration::from_secs(12));
                assert_eq!(stage.app.idle(Duration::from_secs(5)).frames, 0);
                stage.press(&["v"]);
            }
        }
    }
}

#[test]
fn empty_views_say_how_to_begin() {
    let stage = Stage::with(vec![work(&["To do"])]);
    stage.show(list("work"));
    stage.press(&["l", "v"]);
    stage.must_show("Nothing here. Press a to add");
    stage.press(&["v"]);
    stage.must_show("Nothing here. Press a to add");
    stage.press(&["v"]);
    stage.must_show("+ Sun 27 Dec");
}

#[test]
fn a_right_click_offers_what_a_column_a_field_and_a_card_can_do() {
    let stage = at_work();
    stage.turn(TasksView::Board);
    let right = |hit: &Hit| stage.click_with(hit, MouseButton::Right, Modifiers::NONE);
    right(&Hit::Row(section("Website")));
    let of_a_column = ["Rename", "New section", "Move left", "Move right", "Remove, its tasks stay"];
    assert_eq!(stage.ui.offered(), of_a_column);
    stage.app.type_text("right");
    stage.press(&["enter"]);
    assert_eq!(stage.list_field("work", "sections"), Value::from(vec!["Clients", "Website"]));
    right(&stage.task(LETTER));
    assert_eq!(stage.ui.offered()[..3], ["Done", "Today", "Tomorrow"]);
    stage.press(&["3"]);
    assert_eq!(stage.days(LETTER).0, "2026-12-28");
    stage.turn(TasksView::Matrix);
    right(&field("urgent"));
    assert_eq!(stage.ui.offered(), ["Change its rule", "Rename"]);
    stage.press(&["enter"]);
    stage.must_show("Rule of Urgent, not important");
}

#[test]
#[ignore = "measures speed on this computer"]
fn five_thousand_tasks_stay_smooth_in_every_view() {
    let stage = five_thousand_tasks();
    let press = |keys: &[&str]| {
        for key in keys {
            stage.app.press(key);
        }
        stage.app.render();
    };
    for view in ["Kanban", "Matrix", "Timeline"] {
        stage.press(&["v"]);
        println!("{view}: {} rows", stage.rows().len());
        let start = stage.selected();
        timed("  one step down, painted", &|| press(&["j"]));
        assert_ne!(stage.selected(), start);
        timed("  one step aside and back, painted", &|| press(&["l", "h"]));
        timed("  one wheel step, painted", &|| {
            stage.app.scroll(60, 20, true);
            stage.app.render();
        });
        press(&["w"]);
        let step = if view == "Timeline" { "l" } else { "j" };
        timed("  one step while carrying, painted", &|| press(&[step]));
        let is_moving = |stage: &Stage| {
            stage.ui.screen().with(|screen| screen.draft.is_some() || screen.tasks.carrying.is_some())
        };
        assert!(is_moving(&stage));
        press(&["escape", "G"]);
        let card = Hit::Row(stage.selected());
        let from = stage.place_of(&card);
        let to = (from.0 + 30, from.1 - 6);
        stage.app.mouse(MouseEventKind::Down(MouseButton::Left), from.0, from.1);
        timed("  dragging there and back, painted", &|| {
            for (x, y) in [to, from] {
                stage.app.mouse(MouseEventKind::Drag(MouseButton::Left), x, y);
                stage.app.render();
            }
        });
        assert!(is_moving(&stage));
        stage.press(&["escape"]);
        stage.app.mouse(MouseEventKind::Up(MouseButton::Left), from.0, from.1);
        let count = stage.count();
        timed("  a changed task, painted", &|| press(&["!"]));
        assert_eq!(stage.count(), count + 20);
    }
    timed("the next view, painted", &|| press(&["v"]));
}

#[test]
fn the_board_is_called_kanban_and_is_found_by_both_names() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::demo_at(size, Page::Tasks);
        stage.press(&["v"]);
        assert_eq!(stage.view(), TasksView::Board);
        assert!(
            stage.app.text().contains("Kanban") && !stage.app.text().contains("Board"),
            "{}",
            stage.app.text()
        );
    }
    let stage = Stage::demo_at((130, 40), Page::Tasks);
    stage.press(&["/"]);
    stage.app.type_text("board");
    stage.settle();
    assert!(stage.app.text().contains("› Kanban"), "{}", stage.app.text());
    stage.press(&["escape", "/"]);
    stage.app.type_text("kanban");
    stage.settle();
    stage.press(&["enter"]);
    assert_eq!(stage.view(), TasksView::Board, "{}", stage.app.text());
}
