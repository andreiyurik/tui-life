use super::*;
use life_core::own_filter::Part;
use life_core::views::TasksView;

fn own(reference: &str) -> Filter {
    Filter::Own(reference.to_owned())
}

fn new_list(reference: &str, title: &str, folder: Option<&str>) -> Change {
    Change::set("list", reference, fields! { "title": title, "state": "active", "folder": folder })
}

fn filter(title: &str, more: Fields) -> Change {
    let mut fields = fields! { "title": title };
    fields.extend(more);
    Change::set("filter", life_core::schema::slug(title), fields)
}

fn home_with(filters: Vec<Change>) -> Stage {
    let mut changes = vec![
        new_list("work", "Work", None),
        new_list("home", "Home", Some("House")),
        new_list("garden", "Garden", Some("House")),
        task("Send the invoice", fields! { "list": "work", "day": TODAY, "priority": "high" }),
        task("Call the bank", fields! { "list": "work", "tags": ["calls"] }),
        task("Buy paint", fields! { "list": "home", "day": "2026-12-20" }),
        task("Plant tulips", fields! { "list": "garden", "tags": ["calls"] }),
        task("Think", fields! {}),
    ];
    changes.extend(filters);
    Stage::with(changes)
}

impl Stage {
    fn filter_field(&self, filter: &str, name: &str) -> Value {
        let store = self.store();
        let record = store.record("filter", filter);
        record.and_then(|record| record.fields.get(name).cloned()).unwrap_or(Value::Null)
    }

    fn footer(&self) -> String {
        let text = self.app.text();
        let mut lines = text.lines().rev().map(str::trim);
        let last = lines.next().unwrap_or_default();
        lines.next().filter(|told| !told.is_empty()).unwrap_or(last).to_owned()
    }

    fn pick(&self, label: &str) {
        let offered = self.ui.offered();
        assert!(offered.iter().any(|offered| offered == label), "no {label} in {offered:?}");
        while self.ui.offered_now().as_deref() != Some(label) {
            self.press(&["down"]);
        }
        self.press(&["enter"]);
    }

    fn tasks_shown(&self) -> Vec<String> {
        self.rows().into_iter().filter(|row| !row.starts_with(['v', '>'])).collect()
    }
}

#[test]
fn a_filter_is_made_step_by_step_with_a_live_count_and_used_at_once() {
    let stage = home_with(Vec::new());
    assert!(!stage.lists().contains(&"[Filters]".to_owned()));
    stage.click(&Hit::Act(Act::AddFilter));
    stage.must_show("New filter");
    stage.pick("Lists");
    stage.pick("Work");
    stage.must_show("New filter, lists: 2 tasks");
    stage.pick("House");
    stage.must_show("New filter, lists: 4 tasks");
    stage.press(&["escape"]);
    stage.must_show("in Work or the folder House");
    stage.pick("Tags");
    stage.pick("#calls");
    stage.must_show("New filter, tags: 2 tasks");
    stage.press(&["escape"]);
    stage.pick("Save the filter");
    stage.must_show("press Enter for \"Work or the folder House,");
    stage.enter("Calls to make");
    assert_eq!(stage.selected(), RowId::List(own("calls-to-make")));
    stage.must_show("Your filter Calls to make is ready");
    assert_eq!(stage.tasks_shown(), ["Call the bank", "Plant tulips"]);
    assert_eq!(stage.filter_field("calls-to-make", "lists"), Value::from(vec!["work"]));
    assert_eq!(stage.filter_field("calls-to-make", "folders"), Value::from(vec!["House"]));
    let lists = stage.lists();
    let at = lists.iter().position(|row| row == "[Filters]").unwrap();
    assert_eq!(lists[at + 1..at + 3], ["Calls to make 2", "[Lists]"]);
    stage.press(&["u"]);
    assert!(!stage.lists().contains(&"[Filters]".to_owned()), "one undo takes the whole filter back");
}

#[test]
fn an_unfinished_filter_waits_and_enter_alone_takes_the_offered_name() {
    let stage = home_with(Vec::new());
    stage.press(&["h", "shift+o"]);
    stage.pick("Priority");
    stage.pick("High priority");
    stage.press(&["escape", "escape"]);
    stage.must_show("Not saved yet. O goes on with it");
    stage.press(&["shift+o"]);
    stage.pick("Date");
    stage.app.type_text("5");
    stage.settle();
    assert_eq!(stage.ui.offered(), ["In the next 5 days", "After the next 5 days"]);
    stage.press(&["enter"]);
    stage.pick("Late");
    stage.press(&["escape"]);
    stage.pick("Save the filter");
    stage.press(&["enter"]);
    assert_eq!(stage.selected_title(), "High priority, late or in the next 5 days");
    assert_eq!(stage.tasks_shown(), ["Send the invoice"]);
    let name = "high-priority-late-or-in-the-next-5-days";
    assert_eq!(stage.filter_field(name, "dates"), Value::from(vec!["late", "next 5 days"]));
}

#[test]
fn a_filter_is_changed_renamed_colored_moved_and_removed_like_a_list() {
    let stage = home_with(vec![
        filter("Calls", fields! { "tags": ["calls"] }),
        filter("Late things", fields! { "dates": ["late"] }),
    ]);
    stage.show(own("calls"));
    stage.press(&["h", "e"]);
    stage.pick("Words in the title");
    stage.app.type_text("bank");
    stage.settle();
    stage.press(&["enter"]);
    stage.must_show("\"bank\" in the title");
    stage.must_show("Calls: 1 task");
    let before = stage.store().event_count();
    stage.pick("Save the changes");
    assert_eq!(stage.store().event_count(), before + 1);
    assert_eq!(stage.tasks_shown(), ["Call the bank"]);
    stage.press(&["h", "i", "ctrl+u"]);
    stage.enter("Phone");
    assert_eq!(
        (stage.selected_title(), stage.filter_field("calls", "title")),
        ("Phone".into(), "Phone".into())
    );
    stage.press(&["p"]);
    stage.pick("Red");
    assert_eq!(stage.filter_field("calls", "color"), "red");
    let order =
        |stage: &Stage| stage.lists().into_iter().skip_while(|row| row != "[Filters]").skip(1).take(2);
    stage.press(&["shift+j"]);
    assert_eq!(order(&stage).collect::<Vec<_>>(), ["Late things 1", "Phone 1"]);
    stage.drag(&Hit::Row(RowId::List(own("calls"))), &Hit::Row(RowId::List(own("late-things"))));
    assert_eq!(order(&stage).collect::<Vec<_>>(), ["Phone 1", "Late things 1"]);
    stage.click_with(&Hit::Row(RowId::List(own("calls"))), MouseButton::Right, Modifiers::NONE);
    assert_eq!(
        stage.ui.offered(),
        ["Change what it asks for", "Rename", "Color", "Move up", "Move down", "Remove, its tasks stay"]
    );
    stage.pick("Remove, its tasks stay");
    stage.must_show("Removed the filter Phone. Its tasks stay");
    assert_eq!(stage.lists().iter().filter(|row| row.starts_with("Phone")).count(), 0);
    stage.press(&["u"]);
    assert_eq!(order(&stage).next().unwrap(), "Phone 1");
}

#[test]
fn a_filter_whose_list_is_gone_says_so_and_never_shows_everything() {
    let stage = home_with(vec![
        filter("Garden soon", fields! { "lists": ["garden"] }),
        filter("House", fields! { "folders": ["House"] }),
    ]);
    stage.show(own("garden-soon"));
    assert_eq!(stage.tasks_shown(), ["Plant tulips"]);
    stage.show(list("garden"));
    stage.press(&["h", "d", "d"]);
    stage.pick("Delete it");
    stage.show(own("garden-soon"));
    assert_eq!(stage.tasks_shown(), Vec::<String>::new());
    stage.must_show("The list garden is gone.");
    stage.must_show("Press e to change it.");
    stage.press(&["e"]);
    stage.must_show("in garden (gone)");
    stage.pick("Lists");
    stage.pick("garden");
    stage.pick("Work");
    stage.press(&["escape"]);
    stage.pick("Save the changes");
    assert_eq!(stage.tasks_shown(), ["Send the invoice", "Call the bank"]);
    stage.ui.screen().update(|screen| screen.select(RowId::Folder("House".to_owned())));
    stage.press(&["i", "ctrl+u"]);
    stage.enter("Our place");
    stage.show(own("house"));
    assert_eq!(stage.tasks_shown(), ["Buy paint"], "the filter follows the new name of the folder");
}

#[test]
fn a_new_task_gets_what_the_filter_asks_for_and_one_that_does_not_fit_is_told() {
    let stage = home_with(vec![
        filter(
            "Urgent",
            fields! { "lists": ["work"], "priorities": ["high"], "dates": ["late", "today"], "tags": ["calls"] },
        ),
        filter("House", fields! { "folders": ["House"] }),
    ]);
    stage.show(own("urgent"));
    stage.add("Ring the printer");
    let fields = ["list", "priority", "day", "tags"].map(|name| stage.field("Ring the printer", name));
    assert_eq!(fields, ["work".into(), "high".into(), "2026-12-27".into(), Value::from(vec!["calls"])]);
    assert_eq!(stage.tasks_shown(), ["Ring the printer"]);
    stage.add("Another day tomorrow");
    let footer = stage.footer();
    assert!(footer.contains("Not shown here, only tasks that are late or today"), "{footer}");
    assert_eq!(stage.tasks_shown(), ["Ring the printer"]);
    stage.choose("Ring the printer");
    stage.press(&[">"]);
    let footer = stage.footer();
    assert!(footer.contains("late or today. Moved to tomorrow: Ring the printer"), "{footer}");
    assert_eq!(stage.tasks_shown(), Vec::<String>::new());
    stage.show(own("house"));
    stage.add("Sweep");
    let footer = stage.footer();
    assert!(footer.contains("only tasks in the folder House"), "{footer}");
}

#[test]
fn a_task_dropped_on_a_filter_is_made_to_fit_or_the_reason_is_told() {
    let stage = home_with(vec![
        filter(
            "Today at work",
            fields! { "lists": ["work"], "dates": ["today"], "priorities": ["high", "medium"] },
        ),
        filter("House", fields! { "folders": ["House"] }),
    ]);
    stage.show(Filter::All);
    let before = stage.store().event_count();
    stage.drag(&stage.task("Think"), &Hit::Row(RowId::List(own("today-at-work"))));
    let fields = ["list", "priority", "day"].map(|name| stage.field("Think", name));
    assert_eq!(fields, ["work", "medium", "2026-12-27"]);
    let footer = stage.footer();
    assert!(footer.starts_with("In Today at work now, ") && footer.contains(": Think"), "{footer}");
    stage.press(&["u"]);
    assert_eq!((stage.field("Think", "list"), stage.field("Think", "day")), (Value::Null, Value::Null));
    let after = stage.store().event_count();
    stage.drag(&stage.task("Think"), &Hit::Row(RowId::List(own("house"))));
    let footer = stage.footer();
    assert_eq!(footer, "House takes only tasks in the folder House. Nothing changed");
    stage.drag(&stage.task("Send the invoice"), &Hit::Row(RowId::List(own("today-at-work"))));
    assert_eq!(stage.footer(), "Already in Today at work");
    assert_eq!(stage.store().event_count(), after);
    assert!(before < after);
}

#[test]
fn every_view_works_on_a_filter_and_is_remembered() {
    let stage = home_with(vec![filter("Mine", fields! { "lists": ["work", "home", "inbox"] })]);
    stage.show(own("mine"));
    let all = |stage: &Stage| {
        let mut shown = stage.tasks_shown();
        shown.sort();
        shown
    };
    let expected = ["Buy paint", "Call the bank", "Send the invoice", "Think"];
    assert_eq!(all(&stage), expected);
    for view in [TasksView::Board, TasksView::Matrix] {
        stage.click(&Hit::TasksView(view));
        assert_eq!(all(&stage), expected, "{view:?}");
    }
    let group = |name: &str| {
        let key = stage.ui.screen().with(|screen| {
            let mut keys = screen.tasks.rows.iter().filter_map(|row| match row {
                TaskRow::Group { key, title, .. } if title == name => Some(key.clone()),
                _ => None,
            });
            keys.next()
        });
        RowId::Group(key.unwrap_or_else(|| panic!("no {name} in {:?}", stage.rows())))
    };
    stage.drag(&stage.task("Think"), &Hit::Row(group("Important and urgent")));
    assert_eq!((stage.field("Think", "priority"), all(&stage).len()), ("medium".into(), 4));
    stage.click(&Hit::TasksView(TasksView::Timeline));
    assert_eq!(all(&stage), ["Buy paint", "Send the invoice", "Think"]);
    stage.show(Filter::All);
    stage.show(own("mine"));
    assert_eq!(stage.ui.screen().with(|screen| screen.tasks.view()), TasksView::Timeline);
    stage.press(&["v"]);
    stage.press(&["shift+s"]);
    stage.pick("Group by list");
    assert_eq!(stage.rows()[0], "v Inbox 1");
    stage.press(&["shift+s"]);
    stage.pick("Order by hand");
    let stage = stage.opened_again();
    stage.show(own("mine"));
    assert_eq!(stage.rows()[..3], ["v Inbox 1", "Think", "v Work 2"]);
}

#[test]
fn smart_lists_and_tags_are_hidden_or_shown_only_when_not_empty() {
    let stage = home_with(Vec::new());
    assert_eq!(stage.lists()[..6], ["Today 2", "Tomorrow 0", "Next 7 days 1", "Inbox 1", "All 5", "Done 0"]);
    stage.show(Filter::Tomorrow);
    stage.press(&["h", "d", "d"]);
    stage.pick("Only when it is not empty");
    assert!(stage.lists().contains(&"Tomorrow 0".to_owned()), "what is open is always shown");
    stage.press(&["k"]);
    assert_eq!(stage.lists()[..2], ["Today 2", "Next 7 days 1"]);
    stage.click_with(&Hit::Row(RowId::List(Filter::Done)), MouseButton::Right, Modifiers::NONE);
    stage.pick("Show or hide it");
    stage.pick("Hide it");
    stage.show(Filter::Tag("calls".to_owned()));
    stage.press(&["h", "d", "d"]);
    stage.pick("Hide it");
    stage.show(Filter::Today);
    let lists = stage.lists();
    assert!(!lists.iter().any(|row| row.starts_with("Done") || row == "[Tags]"), "{lists:?}");
    stage.add("Water tomorrow");
    assert_eq!(stage.lists()[1], "Tomorrow 1");
    let stage = stage.opened_again();
    assert!(!stage.lists().iter().any(|row| row.starts_with("Done")));
    stage.press(&["/"]);
    stage.app.type_text("done");
    stage.press(&["enter"]);
    assert_eq!(stage.ui.screen().with(|screen| screen.tasks.which.clone()), Filter::Done);
    stage.press(&["/"]);
    stage.app.type_text("show or hide");
    stage.press(&["enter"]);
    stage.pick("Done");
    stage.pick("Always show it");
    stage.show(Filter::Today);
    assert!(stage.lists().iter().any(|row| row.starts_with("Done")));
}

#[test]
fn a_search_about_tasks_becomes_a_filter() {
    let stage = home_with(Vec::new());
    stage.press(&["/"]);
    stage.app.type_text("#calls the");
    stage.settle();
    assert_eq!(stage.ui.found()[..2], ["[Found]", "Call the bank"], "the marks choose tasks");
    assert!(stage.ui.found().contains(&"Save this search as a filter".to_owned()), "{:?}", stage.ui.found());
    while !stage.shows("Enter makes a filter of it") {
        stage.press(&["down"]);
    }
    stage.press(&["enter"]);
    stage.must_show("New filter: 1 task");
    stage.press(&["enter", "enter"]);
    assert_eq!(stage.selected_title(), "#calls, the");
    assert_eq!(stage.tasks_shown(), ["Call the bank"]);
    stage.press(&["/"]);
    stage.app.type_text("#calls, the");
    stage.settle();
    assert_eq!(stage.ui.found()[1], "#calls, the", "a filter is found by its name");
    stage.press(&["escape", "/"]);
    stage.app.type_text("change the filter");
    stage.press(&["enter"]);
    stage.must_show("#calls, the: 1 task");
    assert_eq!(stage.ui.offered()[..2], [Part::Lists.title(), Part::Tags.title()]);
}

#[test]
fn dropping_a_filter_on_other_places_changes_nothing() {
    let stage = home_with(vec![filter("Calls", fields! { "tags": ["calls"] })]);
    stage.show(Filter::All);
    let before = stage.store().event_count();
    let from = Hit::Row(RowId::List(own("calls")));
    for to in [
        Hit::Row(RowId::List(list("work"))),
        Hit::Row(RowId::Folder("House".to_owned())),
        stage.task("Plant tulips"),
        Hit::Row(RowId::List(Filter::Today)),
    ] {
        stage.drag(&from, &to);
        assert_eq!(stage.store().event_count(), before, "{to:?}");
    }
    stage.drag(&Hit::Row(RowId::List(list("work"))), &from);
    assert_eq!(stage.store().event_count(), before);
    assert!(stage.ui.screen().with(|screen| screen.tasks.carrying.is_none()));
}
