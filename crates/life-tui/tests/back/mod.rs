use super::{Stage, TODAY};
use jiff::ToSpan;
use life_core::filter::Filter;
use life_core::views::{CalendarView, ProjectsView, TasksView};
use life_tui::focus::FocusView;
use life_tui::keys::Act;
use life_tui::page::Page;
use life_tui::screen::{Hit, RowId};

const SIDE: u8 = 128;
const EXTRA: u8 = 129;
const FORWARD: u8 = 130;
const BACK: u8 = 131;

impl Stage {
    fn side_button(&self, code: u8) {
        self.app.feed(format!("\x1b[<{code};30;12M\x1b[<{code};30;12m").as_bytes());
        self.settle();
    }

    fn back(&self) {
        self.side_button(SIDE);
    }

    fn forward(&self) {
        self.side_button(EXTRA);
    }

    fn is_focused(&self) -> bool {
        self.ui.screen().with(|screen| screen.is_focused)
    }

    fn tasks_view(&self) -> (Filter, TasksView) {
        self.ui.screen().with(|screen| (screen.tasks.which.clone(), screen.tasks.view()))
    }

    fn calendar_view(&self) -> CalendarView {
        self.ui.screen().with(|screen| screen.calendar.view())
    }
}

#[test]
fn side_buttons_go_back_and_forward_through_the_pages() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["2"]);
    stage.press(&["7"]);
    stage.click(&Hit::Page(Page::Library));
    stage.press(&["shift+l"]);
    let visited = [Page::Cockpit, Page::Tasks, Page::Money, Page::Library, Page::Review];
    for page in visited.iter().rev().skip(1) {
        stage.back();
        assert_eq!(stage.page(), *page);
    }
    for page in &visited[1..] {
        stage.forward();
        assert_eq!(stage.page(), *page);
    }
}

#[test]
fn both_pairs_of_side_buttons_work_and_only_the_press_of_them() {
    for (back, forward) in [(SIDE, EXTRA), (BACK, FORWARD)] {
        let stage = Stage::demo(Page::Cockpit);
        stage.press(&["2"]);
        stage.press(&["7"]);
        stage.side_button(back);
        assert_eq!(stage.page(), Page::Tasks, "{back}");
        stage.app.feed(format!("\x1b[<{};31;12M\x1b[<{back};31;12m", back + 32).as_bytes());
        stage.settle();
        assert_eq!(stage.page(), Page::Tasks, "{back}");
        stage.side_button(forward);
        assert_eq!(stage.page(), Page::Money, "{forward}");
    }
}

#[test]
fn a_page_comes_back_as_it_was_left() {
    let ways: &[(Page, &[&str])] = &[
        (Page::Cockpit, &["j", "j"]),
        (Page::Tasks, &["j", "j", "j"]),
        (Page::Tasks, &["h", "j", "j", "l", "j"]),
        (Page::Tasks, &["v", "j"]),
        (Page::Tasks, &["v", "v", "v", "]", "j"]),
        (Page::Calendar, &["v", "]", "]", "j"]),
        (Page::Calendar, &["v", "v", "]"]),
        (Page::Journal, &["h", "h", "j"]),
        (Page::Goals, &["j", "j"]),
        (Page::Health, &["j", "j"]),
        (Page::Money, &["[", "j"]),
        (Page::Money, &["w"]),
        (Page::Library, &["j", "l", "l"]),
        (Page::Review, &["h", "h"]),
        (Page::Projects, &["j", "l"]),
        (Page::Projects, &["v", "l"]),
        (Page::Projects, &["v", "space"]),
    ];
    for size in [(130, 40), (80, 24)] {
        for (page, keys) in ways {
            let stage = Stage::new(size.0, size.1, *page, true);
            stage.wait_for_files();
            stage.press(keys);
            stage.wait_for_files();
            let left = stage.app.text();
            let away = if *page == Page::Library { "7" } else { "8" };
            stage.press(&[away, "j"]);
            stage.back();
            stage.wait_for_files();
            assert!(stage.app.text() == left, "{size:?} {keys:?}\n{left}\n{}", stage.app.text());
            assert_eq!(stage.page(), *page);
        }
    }
}

#[test]
fn views_open_lists_and_an_open_project_are_steps() {
    let stage = Stage::demo(Page::Tasks);
    let first = stage.tasks_view();
    stage.press(&["v"]);
    let second = stage.tasks_view();
    assert_ne!(first, second);
    stage.back();
    assert_eq!(stage.tasks_view(), first);
    stage.forward();
    assert_eq!(stage.tasks_view(), second);

    stage.press(&["0", "v"]);
    stage.press(&["space"]);
    let is_reading = |stage: &Stage| stage.ui.screen().with(|screen| screen.board.is_reading);
    let view = |stage: &Stage| stage.ui.screen().with(|screen| screen.tasks.views.projects());
    assert!(is_reading(&stage));
    stage.back();
    assert!(!is_reading(&stage) && view(&stage) == ProjectsView::Board);
    stage.back();
    assert_eq!((stage.page(), view(&stage)), (Page::Projects, ProjectsView::Desk));
    stage.back();
    assert_eq!((stage.page(), stage.tasks_view()), (Page::Tasks, second));
    for _ in 0..3 {
        stage.forward();
    }
    assert!(is_reading(&stage));
}

#[test]
fn a_new_move_drops_the_way_forward() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["2", "7"]);
    stage.back();
    stage.press(&["5"]);
    stage.forward();
    assert_eq!(stage.page(), Page::Goals);
    stage.back();
    assert_eq!(stage.page(), Page::Tasks);
    stage.back();
    assert_eq!(stage.page(), Page::Cockpit);
}

#[test]
fn choosing_lines_and_the_same_page_twice_are_no_steps() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["2", "j", "j", "2", "2", "k", "7", "7"]);
    stage.back();
    assert_eq!(stage.page(), Page::Tasks);
    stage.back();
    assert_eq!(stage.page(), Page::Cockpit);
}

#[test]
fn turning_many_days_or_months_in_a_row_is_one_step() {
    let stage = Stage::demo(Page::Journal);
    stage.press(&["h", "h", "h", "h"]);
    assert_eq!(stage.shown_day(), TODAY - 4.days());
    stage.back();
    assert_eq!((stage.page(), stage.shown_day()), (Page::Journal, TODAY));
    stage.forward();
    assert_eq!(stage.shown_day(), TODAY - 4.days());

    let stage = Stage::demo(Page::Calendar);
    let day = |stage: &Stage| stage.ui.screen().with(|screen| screen.calendar.day);
    stage.press(&["v", "v"]);
    let view = stage.calendar_view();
    stage.press(&["g", "d"]);
    stage.enter("20 jan");
    let there = day(&stage);
    stage.press(&["]", "]", "]"]);
    stage.back();
    assert_eq!((day(&stage), stage.calendar_view()), (there, view));
    stage.back();
    assert_eq!((day(&stage), stage.calendar_view()), (TODAY, view));
}

#[test]
fn back_closes_a_window_and_forward_does_nothing_there() {
    let stage = Stage::demo(Page::Tasks);
    stage.press(&["7"]);
    for keys in [["a"], ["/"], ["e"], ["?"], ["s"]] {
        let before = stage.app.text();
        stage.press(&keys);
        let open = stage.app.text();
        if open == before {
            panic!("{keys:?} opens nothing");
        }
        stage.forward();
        assert!(stage.app.text() == open, "{keys:?}\n{}", stage.app.text());
        stage.back();
        assert_eq!(stage.page(), Page::Money, "{keys:?}");
        assert!(!stage.ui.is_typing(), "{keys:?}\n{}", stage.app.text());
        assert!(!stage.ui.screen().with(|screen| screen.help));
    }
    stage.back();
    assert_eq!(stage.page(), Page::Tasks);
}

#[test]
fn ctrl_o_closes_a_window_and_the_text_keeps_alt_with_an_arrow() {
    let stage = Stage::demo(Page::Money);
    stage.press(&["a"]);
    stage.app.type_text("Call Anna");
    stage.press(&["alt+left"]);
    assert_eq!((stage.ui.is_typing(), stage.ui.capture_text().as_str()), (true, "Call Anna"));
    stage.press(&["ctrl+o"]);
    assert!(!stage.ui.is_typing());
    assert_eq!(stage.page(), Page::Money);
}

#[test]
fn a_task_that_is_gone_leaves_its_page_open() {
    let stage = Stage::demo(Page::Tasks);
    stage.add("Call Anna today");
    let task = stage.entry("Call Anna");
    stage.select(task.clone());
    stage.press(&["enter"]);
    stage.press(&["7"]);
    let RowId::Entry(reference) = &task else { panic!() };
    let folder = stage.folder.path();
    let mut store = life_core::Store::open(folder, "phone").unwrap();
    let gone = life_core::fields! { "state": "dropped" };
    store.commit(life_core::Author::Me, vec![life_core::Change::set("entry", reference, gone)]).unwrap();
    stage.app.idle(std::time::Duration::from_secs(3));
    stage.back();
    assert_eq!(stage.page(), Page::Tasks);
    assert_ne!(stage.ui.screen().with(|screen| screen.selected().cloned()), Some(task));
    assert!(!stage.shows("Call Anna"), "{}", stage.app.text());
}

#[test]
fn focus_is_a_page_and_its_timer_goes_on() {
    let stage = Stage::demo(Page::Tasks);
    stage.press(&["f"]);
    stage.press(&["enter"]);
    let is_running = |stage: &Stage| stage.ui.screen().with(|screen| screen.focus.timer.running.is_some());
    assert!(stage.is_focused() && is_running(&stage));
    stage.back();
    assert!(!stage.is_focused() && is_running(&stage));
    assert_eq!(stage.page(), Page::Tasks);
    stage.forward();
    assert!(stage.is_focused() && is_running(&stage));
    stage.press(&["tab"]);
    let look = |stage: &Stage| stage.ui.screen().with(|screen| screen.focus.view);
    assert_eq!(look(&stage), FocusView::Everything);
    stage.press(&["7"]);
    stage.back();
    assert_eq!((stage.is_focused(), look(&stage)), (true, FocusView::Everything));
    stage.back();
    assert_eq!((stage.is_focused(), look(&stage)), (true, FocusView::Timer));
}

#[test]
fn escape_that_returns_is_a_step_back() {
    let stage = Stage::demo(Page::Tasks);
    stage.press(&["f"]);
    stage.press(&["escape"]);
    assert!(!stage.is_focused());
    stage.forward();
    assert!(stage.is_focused());
    stage.back();
    assert_eq!((stage.is_focused(), stage.page()), (false, Page::Tasks));

    let stage = Stage::demo(Page::Money);
    stage.press(&["escape"]);
    assert_eq!(stage.page(), Page::Cockpit);
    stage.back();
    assert_eq!(stage.page(), Page::Money);
}

#[test]
fn something_found_is_a_step_even_on_the_same_page() {
    let stage = Stage::demo(Page::Tasks);
    stage.press(&["j"]);
    let before = stage.selected();
    stage.press(&["/"]);
    stage.enter("dentist");
    assert_ne!((stage.page(), stage.selected()), (Page::Tasks, before.clone()));
    stage.back();
    assert_eq!((stage.page(), stage.selected()), (Page::Tasks, before));
}

#[test]
fn keys_go_back_and_forward_in_both_layouts() {
    let ways: &[(&[u8], &[u8])] = &[
        (b"\x0f", b"\x1b[1;3C"),
        (b"\x1b[1;3D", b"\x1b[1;3C"),
        (b"\x1b[111;5u", b"\x1b[105;5u"),
        (b"\x1b[1097::111;5u", b"\x1b[1096::105;5u"),
    ];
    for (back, forward) in ways {
        let stage = Stage::demo(Page::Cockpit);
        stage.press(&["2"]);
        stage.app.feed(back);
        stage.settle();
        assert_eq!(stage.page(), Page::Cockpit, "{back:?}");
        stage.app.feed(forward);
        stage.settle();
        assert_eq!(stage.page(), Page::Tasks, "{forward:?}");
    }
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["2"]);
    stage.press(&["ctrl+o"]);
    let before = stage.page();
    stage.app.feed(b"\t");
    stage.settle();
    assert_eq!(stage.page(), before);
}

#[test]
fn nothing_happens_at_the_ends_of_the_history() {
    let stage = Stage::demo(Page::Cockpit);
    let before = stage.app.text();
    stage.back();
    stage.forward();
    assert!(stage.app.text() == before);
}

#[test]
fn sixty_steps_are_remembered() {
    let stage = Stage::demo(Page::Cockpit);
    for _ in 0..30 {
        stage.press(&["2", "7"]);
    }
    for _ in 0..59 {
        stage.back();
    }
    assert_eq!(stage.page(), Page::Tasks);
    stage.back();
    assert_eq!(stage.page(), Page::Cockpit);
}

#[test]
fn a_click_in_help_tells_the_keys_of_the_history() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["?"]);
    assert!(stage.line_with("Alt+← →").contains("go back and forward"));
    assert!(life_tui::keys::SHORTCUTS.iter().any(|shortcut| shortcut.act == Act::Forward));
}
