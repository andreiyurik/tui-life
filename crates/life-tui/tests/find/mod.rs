use super::*;
use life_core::arrange::GroupKey;
use life_core::filter::Filter;
use life_core::views::TasksView;
use life_tui::commands::{Doing, History, commands};
use life_tui::screen::Screen;

impl Stage {
    fn find(&self, text: &str) -> Vec<String> {
        self.press(&["/"]);
        self.app.type_text(text);
        self.settle();
        self.ui.found()
    }

    fn open(&self, text: &str) {
        let found = self.find(text);
        assert!(!found.is_empty(), "the window is not open");
        self.press(&["enter"]);
        assert!(self.ui.found().is_empty(), "the window stays open after {text}");
    }

    fn which(&self) -> Filter {
        self.ui.screen().with(|screen| screen.tasks.which.clone())
    }

    fn view(&self) -> TasksView {
        self.ui.screen().with(|screen| screen.tasks.view())
    }
}

#[test]
fn slash_and_ctrl_k_open_the_same_window_and_esc_gives_back_the_same_screen() {
    for page in Page::ALL {
        let stage = Stage::demo(page);
        let before = stage.app.text();
        stage.press(&["/"]);
        let with_slash = stage.ui.found();
        assert!(
            with_slash.len() > 5 && stage.shows("Find a task, a file, a page, a command, a day"),
            "{page:?}"
        );
        stage.app.type_text("call");
        stage.press(&["down", "escape"]);
        assert_eq!(stage.app.text(), before, "{page:?}");
        stage.press(&["ctrl+k"]);
        assert_eq!(stage.ui.found(), with_slash, "{page:?}");
        stage.press(&["ctrl+k"]);
        assert_eq!(stage.app.text(), before, "{page:?}");
    }
}

#[test]
fn a_click_on_the_hint_opens_the_window_and_a_click_beside_it_closes_it() {
    let stage = Stage::demo(Page::Cockpit);
    let before = stage.app.text();
    stage.click(&Hit::Key(Act::Find));
    assert!(!stage.ui.found().is_empty());
    stage.app.click(1, 40);
    stage.settle();
    assert_eq!(stage.app.text(), before);
    for width in [130, 110, 100, 80, 60] {
        let stage = Stage::new(width, 24, Page::Tasks, true);
        stage.click(&Hit::Key(Act::Find));
        assert!(!stage.ui.found().is_empty(), "{width}");
    }
}

#[test]
fn a_found_task_is_selected_wherever_it_hides() {
    let stage = Stage::demo(Page::Money);
    for view in TasksView::ALL {
        for (text, title) in [
            ("back up the photos", "Back up the photos"),
            ("write the pricing outline", "Write the pricing outline"),
            ("prepare the client", "Prepare the client workshop"),
        ] {
            stage.press(&["7"]);
            stage.open(text);
            assert_eq!((stage.page(), stage.selected_title().as_str()), (Page::Tasks, title), "{view:?}");
            let start = &title[..18];
            assert!(stage.shows(start), "{view:?} {title}\n{}", stage.app.text());
            if stage.which() != Filter::Done {
                stage.ui.screen().update(|screen| screen.tasks.turn_to(view, true, &screen.data));
            }
        }
    }
}

fn with_hidden_things(page: Page) -> Stage {
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
    demo::fill(&mut store, TODAY).unwrap();
    let task = |reference: &str, text: &str, more: life_core::Fields| {
        let mut fields = fields! { "type": "task", "text": text, "state": "open" };
        fields.extend(more);
        Change::set("entry", reference, fields)
    };
    let mut changes = vec![
        Change::set(
            "list",
            "attic",
            fields! { "title": "Attic", "state": "archived", "sections": ["Boxes"] },
        ),
        task("lamp", "Repair the lamp", fields! { "list": "attic", "section": "Boxes" }),
        task("trip", "Plan the trip", fields! { "list": "home" }),
        task(
            "visa",
            "Ask about the visa",
            fields! { "parent": "trip", "details": "Room 14, take the passport" },
        ),
        task("tickets", "Buy the tickets", fields! { "parent": "trip", "state": "done" }),
        task("past", "Paint the fence", fields! { "state": "done", "day": "2026-05-02" }),
        task("brush", "Choose a brush", fields! { "parent": "past", "state": "done" }),
        Change::set(
            "goal",
            "marathon",
            fields! { "title": "Run a marathon", "state": "dropped", "measure": "km",
            "start": 0, "target": 42, "begin": "2026-01-01", "due": "2026-10-01" },
        ),
        Change::set(
            "habit",
            "flute",
            fields! { "title": "Play the flute", "state": "paused", "per_week": 3,
            "since": "2026-10-01" },
        ),
    ];
    changes.extend((0..70).map(|number| {
        let day = TODAY.saturating_sub((number + 1).days());
        let fields = fields! { "type": "expense", "text": format!("Shop {number}"), "amount": "3", "currency": "USD",
            "account": "bank", "day": day };
        Change::set("transaction", format!("shop-{number}"), fields)
    }));
    store.commit(Author::Me, changes).unwrap();
    Stage::with(folder, store, (130, 44), page, true)
}

#[test]
fn subtasks_archived_lists_and_finished_steps_are_found_in_every_view() {
    let stage = with_hidden_things(Page::Tasks);
    for view in TasksView::ALL {
        stage.ui.screen().update(|screen| {
            for list in ["home", "attic"] {
                screen.tasks.views.show(&Filter::List(list.to_owned()), view);
            }
            screen.tasks.views.fold_task("trip", true);
            screen.tasks.views.fold_folder("House", true);
            screen.tasks.views.fold_folder("Archived", false);
        });
        for (text, title, list) in [
            ("visa", "Ask about the visa", "home"),
            ("buy the tickets", "Buy the tickets", "home"),
            ("room 14", "Ask about the visa", "home"),
            ("repair the lamp", "Repair the lamp", "attic"),
        ] {
            stage.press(&["1"]);
            stage.open(text);
            assert_eq!(stage.selected_title(), title, "{view:?}\n{}", stage.app.text());
            assert!(stage.shows(title), "{view:?}\n{}", stage.app.text());
            assert_eq!(stage.which(), Filter::List(list.to_owned()), "{view:?}");
        }
    }
    stage.open("choose a brush");
    assert_eq!(stage.selected_title(), "Choose a brush");
}

#[test]
fn lists_sections_folders_and_tags_are_opened_in_tasks() {
    let stage = with_hidden_things(Page::Health);
    stage.open("groceries");
    assert_eq!((stage.page(), stage.which()), (Page::Tasks, Filter::List("groceries".to_owned())));
    stage.press(&["1"]);
    stage.open("#calls");
    assert_eq!(stage.which(), Filter::Tag("calls".to_owned()));
    for view in TasksView::ALL {
        let work = Filter::List("work".to_owned());
        stage.ui.screen().update(|screen| screen.tasks.views.show(&work, view));
        stage.press(&["1"]);
        stage.open("clients");
        let section = RowId::Group(GroupKey::Section(Some("Clients".to_owned())));
        assert_eq!((stage.which(), stage.selected()), (work, section), "{view:?}");
    }
    stage.open("house");
    assert_eq!(stage.selected(), RowId::Folder("House".to_owned()));
    stage.open("attic");
    assert_eq!(stage.which(), Filter::List("attic".to_owned()));
    assert!(stage.shows("Repair the lamp"));
}

#[test]
fn every_other_kind_opens_on_its_own_page() {
    let stage = with_hidden_things(Page::Tasks);
    for (text, page, title) in [
        ("call with marta", Page::Calendar, "Call with Marta"),
        ("dinner with parents", Page::Calendar, "Dinner with parents"),
        ("onboarding text", Page::Journal, "The onboarding text is too long, cut it in half"),
        ("train", Page::Goals, "Train"),
        ("play the flute", Page::Goals, "Play the flute"),
        ("lisbon", Page::Goals, "Trip to Lisbon"),
        ("weigh 78", Page::Goals, "Weigh 78 kg"),
        ("waist", Page::Health, "Waist"),
        ("hosting", Page::Money, "Hosting"),
        ("shop 3", Page::Money, "Shop 3"),
        ("shop 69", Page::Money, "Shop 69"),
        ("week of 7 december", Page::Review, "Week of 7 December"),
    ] {
        stage.press(&["2"]);
        stage.open(text);
        assert_eq!((stage.page(), stage.selected_title().as_str()), (page, title), "{text}");
    }
    stage.press(&["2"]);
    stage.open("run a marathon");
    assert_eq!(stage.page(), Page::Goals);
    assert!(stage.ui.form_hint().is_some() && stage.shows("Run a marathon"), "{}", stage.app.text());
}

#[test]
fn a_typed_day_opens_in_the_calendar_or_in_the_journal() {
    let stage = Stage::demo(Page::Money);
    let found = stage.find("12 jan");
    assert_eq!(&found[..3], ["[Day]", "Tuesday, 12 January 2027", "Tuesday, 12 January 2027"]);
    stage.press(&["down", "enter"]);
    assert_eq!((stage.page(), stage.shown_day()), (Page::Journal, date(2027, 1, 12)));
    stage.open("next friday");
    assert_eq!(stage.page(), Page::Calendar);
    assert_eq!(stage.ui.screen().with(|screen| screen.calendar.day), date(2027, 1, 1));
    let found = stage.find("tomorrow");
    assert_eq!(&found[..3], ["[Found]", "Tomorrow", "[Day]"], "{found:?}");
}

#[test]
fn commands_are_done_from_the_window_and_only_offered_where_they_work() {
    let stage = Stage::demo(Page::Tasks);
    stage.press(&["l"]);
    let title = stage.selected_title();
    stage.open("to tomorrow");
    assert_eq!(stage.planned(&title), Some(date(2026, 12, 28)));
    stage.open("matrix");
    assert_eq!(stage.view(), TasksView::Matrix);
    stage.open("week");
    assert_eq!(stage.page(), Page::Calendar);
    stage.open("new goal");
    assert!(stage.ui.form_hint().is_some());
    stage.press(&["escape"]);
    stage.open("new film");
    assert_eq!(stage.ui.capture_text(), "film ");
    stage.press(&["escape"]);
    stage.open("new list");
    stage.enter("Garden");
    assert_eq!(stage.which(), Filter::List("garden".to_owned()));
    stage.press(&["1"]);
    let offered = stage.find("rate");
    assert!(!offered.contains(&"Rate a book or film".to_owned()), "{offered:?}");
    stage.press(&["escape", "8"]);
    assert!(stage.find("rate").contains(&"Rate a book or film".to_owned()));
    stage.press(&["escape"]);
    stage.open("settings");
    assert!(stage.shows("Settings"));
}

#[test]
fn every_offered_command_really_works_here() {
    let refusals =
        ["That key works", "That works", "Choose a", "Only ", "There is no", "Nothing ", "Too early"];
    for page in Page::ALL {
        let stage = Stage::demo(page);
        let mut done: Vec<Act> = vec![Act::Quit, Act::Settings];
        loop {
            let offered = stage.ui.screen().with(|screen| commands(screen, History::default()));
            let next = offered.into_iter().find_map(|command| match command.doing {
                Doing::Act(act) if !done.contains(&act) => Some((act, command.text)),
                _ => None,
            });
            let Some((act, text)) = next else { break };
            done.push(act);
            let before = stage.selected_title();
            stage.ui.screen().update(|screen| screen.message = None);
            stage.ui.perform(act);
            stage.app.idle(Duration::from_millis(300));
            let told = stage.ui.screen().with(|screen| screen.message.clone());
            let told = told.map(|message| message.text).unwrap_or_default();
            assert!(!refusals.iter().any(|no| told.starts_with(no)), "{page:?} {text} {before}: {told}");
            for _ in 0..3 {
                let is_held = |screen: &Screen| screen.tasks.carrying.is_some() || screen.draft.is_some();
                let is_busy = |screen: &Screen| screen.help || screen.is_focused || is_held(screen);
                if stage.ui.is_typing() || stage.ui.screen().with(is_busy) {
                    stage.app.press("escape");
                }
            }
            if stage.page() != page {
                stage.ui.perform(Act::Go(page));
            }
        }
        assert!(done.len() > 8, "{page:?}");
    }
}

#[test]
fn second_actions_work_without_leaving() {
    let stage = Stage::demo(Page::Money);
    let before = stage.planned("Back up the photos");
    stage.find("back up the photos");
    stage.press(&["ctrl+t"]);
    assert_eq!(stage.planned("Back up the photos"), Some(TODAY));
    assert_eq!(stage.ui.found()[1], "Back up the photos");
    stage.press(&["tab"]);
    let deeds = stage.ui.found();
    assert_eq!(&deeds[..4], ["[Back up the photos]", "Open it", "Done", "To today"]);
    stage.app.type_text("tomo");
    stage.press(&["enter"]);
    assert_eq!(stage.planned("Back up the photos"), Some(date(2026, 12, 28)));
    assert_eq!(stage.ui.found()[1], "Back up the photos", "the results come back");
    stage.press(&["ctrl+d"]);
    assert!(stage.shows("Done: Back up the photos"));
    stage.press(&["tab"]);
    assert!(stage.ui.found().contains(&"Reopen".to_owned()));
    stage.press(&["escape", "escape"]);
    assert_eq!(stage.page(), Page::Money);
    stage.press(&["u", "u", "u"]);
    assert_eq!(stage.planned("Back up the photos"), before);
}

#[test]
fn the_wrong_layout_and_small_mistakes_find_it_too() {
    let stage = Stage::demo(Page::Cockpit);
    assert_eq!(stage.find("цщкл")[1], "Work");
    stage.press(&["escape"]);
    assert_eq!(stage.find("back photoes")[1], "Back up the photos");
    stage.press(&["escape"]);
    assert_eq!(stage.find("pricng page")[1], "Finish the pricing page");
    stage.press(&["escape"]);
    stage.add("Купить ёлку");
    assert_eq!(stage.find("rgbnm tkre")[1], "Купить ёлку");
    stage.press(&["escape"]);
    assert_eq!(stage.find("ЕЛКУ")[1], "Купить ёлку");
    stage.press(&["escape"]);
    assert_eq!(stage.find("xyzzy"), ["[Nothing found]", "Write down \"xyzzy\""]);
    stage.press(&["enter"]);
    assert_eq!(stage.ui.capture_text(), "xyzzy");
}

#[test]
fn what_was_opened_lately_comes_first_in_the_empty_window() {
    let stage = Stage::demo(Page::Money);
    stage.open("groceries");
    stage.press(&["7"]);
    stage.open("back up the photos");
    let found = stage.find("");
    assert_eq!(
        &found[..3],
        ["[Opened lately]", "Groceries", "[Commands]"],
        "not where the person is already"
    );
    stage.press(&["escape", "7"]);
    assert_eq!(&stage.find("")[..3], ["[Opened lately]", "Back up the photos", "Groceries"]);
    stage.press(&["enter"]);
    assert_eq!(stage.selected_title(), "Back up the photos");
    let kept = std::fs::read_to_string(stage.folder.path().join("state/views.json")).unwrap();
    assert!(kept.contains("list groceries"), "{kept}");
}

#[test]
fn the_window_opens_over_a_chooser_and_gives_it_back() {
    let stage = Stage::demo(Page::Tasks);
    stage.press(&["l", "shift+m"]);
    let before = stage.app.text();
    assert!(!stage.ui.offered().is_empty());
    stage.press(&["ctrl+k"]);
    assert!(!stage.ui.found().is_empty());
    stage.press(&["escape"]);
    assert_eq!(stage.app.text(), before);
    stage.press(&["ctrl+k"]);
    stage.app.type_text("money");
    stage.press(&["enter"]);
    assert!(stage.ui.offered().is_empty() && stage.page() == Page::Money && !stage.ui.is_typing());
}

#[test]
fn many_matches_are_folded_behind_a_line_that_shows_them_all() {
    let stage = with_hidden_things(Page::Money);
    let found = stage.find("shop");
    let at = |end: &str| found.iter().position(|row| row.ends_with(end));
    assert_eq!((at(" more"), at("as a filter")), (Some(12), Some(14)), "both are in sight: {found:?}");
    stage.press(&["escape"]);
    let found = stage.find("s");
    let more = found.iter().position(|row| row.ends_with(" more")).unwrap_or_else(|| panic!("{found:?}"));
    stage.press(&vec!["down"; more - 1]);
    stage.press(&["enter"]);
    let all = stage.ui.found();
    assert!(all.len() > 60 && !all.iter().any(|row| row.ends_with(" more")), "{all:?}");
}

#[test]
fn the_words_under_the_window_are_buttons() {
    let stage = Stage::demo(Page::Cockpit);
    stage.find("landlord");
    stage.click_text("Tab more");
    assert!(stage.shows("Esc goes back"), "{}", stage.app.text());
    stage.click_text("Esc goes back");
    assert!(stage.shows("Tab more"));
    stage.click_text("Enter opens");
    assert_eq!((stage.page(), stage.ui.found().len()), (Page::Tasks, 0));
    stage.press(&["/"]);
    stage.click_text("Esc closes");
    assert!(stage.ui.found().is_empty());
}
