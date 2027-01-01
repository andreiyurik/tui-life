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

    pub fn back(&self) {
        self.side_button(SIDE);
    }

    pub fn forward(&self) {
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

const DECEMBER: (i16, i8) = (2026, 12);

impl Stage {
    pub fn wheel(&self, down: bool, (x, y): (u16, u16)) {
        let code = if down { 65 } else { 64 };
        self.app.feed(format!("\x1b[<{code};{};{}M", x + 1, y + 1).as_bytes());
        self.app.idle(std::time::Duration::from_millis(400));
        self.settle();
    }

    fn calendar_month(&self) -> (i16, i8) {
        self.ui.screen().with(|screen| (screen.calendar.day.year(), screen.calendar.day.month()))
    }

    fn in_month_view() -> Self {
        let stage = Self::demo(Page::Goals);
        stage.press(&["3"]);
        while stage.calendar_view() != CalendarView::Month {
            stage.press(&["v"]);
        }
        stage.press(&["5", "3"]);
        assert_eq!(stage.calendar_month(), DECEMBER);
        stage
    }

    fn turn_four_months(&self, means: &str) {
        for _ in 0..4 {
            match means {
                "keys" => self.press(&["]"]),
                "arrows" => self.click(&Hit::Period(1)),
                _ => self.wheel(true, (60, 20)),
            }
        }
        assert_eq!(self.calendar_month(), (2027, 4), "{means}\n{}", self.app.text());
    }

    fn first_thing(&self) -> Hit {
        let (width, height) = self.app.size();
        let mut places = (0..height).flat_map(|y| (0..width).map(move |x| (i32::from(x), i32::from(y))));
        let is_thing = |hit: &Hit| matches!(hit, Hit::Thing(RowId::Entry(_), _));
        let at = |(x, y)| self.ui.screen().with(|screen| screen.hit(x, y)).filter(is_thing);
        places.find_map(at).unwrap()
    }

    fn pending(&self) -> String {
        self.ui.screen().with(|screen| screen.pending_keys.clone())
    }
}

#[test]
fn today_is_a_jump_and_turning_by_keys_arrows_or_wheel_is_one_step() {
    for means in ["keys", "arrows", "wheel"] {
        let stage = Stage::in_month_view();
        stage.turn_four_months(means);
        stage.press(&["t"]);
        assert_eq!(stage.calendar_month(), DECEMBER, "{means}");
        stage.back();
        assert_eq!(stage.calendar_month(), (2027, 4), "{means}");
        stage.back();
        assert_eq!((stage.page(), stage.calendar_month()), (Page::Calendar, DECEMBER), "{means}");
        stage.back();
        assert_eq!(stage.page(), Page::Goals, "{means}");
        stage.forward();
        stage.forward();
        assert_eq!(stage.calendar_month(), (2027, 4), "{means}");

        let stage = Stage::in_month_view();
        stage.turn_four_months(means);
        stage.click(&Hit::Today);
        stage.back();
        assert_eq!(stage.calendar_month(), (2027, 4), "{means}");
    }
}

#[test]
fn today_is_a_jump_on_every_page_that_turns() {
    let ways: &[(Page, &[&str])] = &[
        (Page::Journal, &["h", "h", "h"]),
        (Page::Money, &["[", "["]),
        (Page::Review, &["h", "h"]),
        (Page::Tasks, &["v", "v", "v", "]", "]"]),
    ];
    for (page, keys) in ways {
        let stage = Stage::demo(*page);
        stage.press(keys);
        if matches!(page, Page::Journal | Page::Tasks) {
            stage.select(RowId::Calendar);
            stage.press(&keys[keys.len() - 1..]);
        }
        let left = stage.app.text();
        stage.press(&["t"]);
        assert!(stage.app.text() != left, "{page:?}");
        stage.back();
        assert!(stage.app.text() == left, "{page:?}\n{left}\n{}", stage.app.text());
    }
}

#[test]
fn a_task_planned_for_today_is_no_step() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["2", "j", "t"]);
    stage.back();
    assert_eq!(stage.page(), Page::Cockpit);
}

#[test]
fn many_small_turns_of_the_timeline_are_one_step() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["2", "v", "v", "v"]);
    let first = |stage: &Stage| stage.ui.screen().with(|screen| screen.tasks.timeline.window().first);
    let before = first(&stage);
    for _ in 0..40 {
        stage.app.feed(b"\x1b[<67;80;20M");
        stage.app.idle(std::time::Duration::from_millis(400));
        stage.settle();
    }
    assert!(first(&stage) > before + 20.days());
    stage.back();
    assert_eq!((stage.page(), first(&stage)), (Page::Tasks, before));
}

#[test]
fn the_arrows_of_the_calendar_stand_still() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Calendar, true);
        for _ in 0..CalendarView::ALL.len() {
            let place = |by: i32| stage.place_of(&Hit::Period(by));
            let before = (place(-1), place(1));
            for _ in 0..14 {
                stage.click(&Hit::Period(1));
                assert_eq!((place(-1), place(1)), before);
            }
            stage.press(&["t", "v"]);
        }
    }
}

#[test]
fn back_never_throws_away_what_is_typed() {
    let ways: &[(Page, &[&str], &str)] = &[
        (Page::Review, &["space"], "It went well"),
        (Page::Tasks, &["e"], "More"),
        (Page::Tasks, &["i"], "More"),
        (Page::Tasks, &["shift+a"], "Call Anna"),
        (Page::Calendar, &["g", "d"], "20 jan"),
        (Page::Health, &["space"], "81"),
        (Page::Tasks, &["enter", "enter"], "More"),
        (Page::Money, &["/"], "dentist"),
        (Page::Tasks, &["shift+m"], "Home"),
    ];
    for (page, keys, words) in ways {
        for way in ["side", "ctrl+o"] {
            let back = |stage: &Stage| match way {
                "side" => stage.back(),
                key => stage.press(&[key]),
            };
            let stage = Stage::demo(*page);
            stage.press(keys);
            assert!(stage.ui.is_typing(), "{keys:?}");
            back(&stage);
            assert!(!stage.ui.is_typing(), "{way} {keys:?}\n{}", stage.app.text());
            assert_eq!(stage.page(), *page);

            let stage = Stage::demo(*page);
            stage.press(keys);
            stage.app.type_text(words);
            stage.settle();
            for _ in 0..2 {
                back(&stage);
                assert!(stage.ui.is_typing(), "{way} {keys:?}\n{}", stage.app.text());
                assert!(stage.shows(words) && stage.shows("Esc closes"), "{keys:?}\n{}", stage.app.text());
            }
            stage.press(&["escape"]);
            assert!(!stage.ui.is_typing(), "{way} {keys:?}\n{}", stage.app.text());
            assert_eq!(stage.page(), *page);
        }
    }
}

#[test]
fn a_refused_line_is_still_what_the_person_typed() {
    let stage = Stage::demo(Page::Calendar);
    stage.press(&["g", "d"]);
    stage.enter("nonsense");
    assert!(stage.ui.is_typing());
    stage.back();
    assert_eq!((stage.ui.is_typing(), stage.ui.capture_text().as_str()), (true, "nonsense"));
}

#[test]
fn a_new_line_closes_and_comes_back_as_before() {
    let stage = Stage::demo(Page::Tasks);
    stage.press(&["a"]);
    stage.app.type_text("Call Anna");
    stage.back();
    assert!(!stage.ui.is_typing());
    stage.press(&["a", "up"]);
    assert_eq!(stage.ui.capture_text(), "Call Anna");
}

#[test]
fn half_a_command_ends_with_the_page_and_with_a_window() {
    let ways: [&dyn Fn(&Stage); 3] = [&|stage| stage.back(), &|stage| stage.press(&["ctrl+o"]), &|stage| {
        stage.click(&Hit::Page(Page::Goals))
    }];
    for leave in ways {
        let stage = Stage::demo(Page::Goals);
        stage.press(&["2", "j", "d"]);
        assert_eq!(stage.pending(), "d");
        leave(&stage);
        assert_eq!((stage.page(), stage.pending().as_str()), (Page::Goals, ""));
        stage.press(&["d"]);
        assert_eq!(stage.pending(), "d");
        assert!(!stage.shows("Dropped"), "{}", stage.app.text());
    }
    for (first, open) in [("d", "?"), ("g", "/"), ("d", "a")] {
        let stage = Stage::demo(Page::Tasks);
        stage.press(&[first, open]);
        assert_eq!(stage.pending(), "", "{first} {open}");
    }
}

#[test]
fn a_project_taken_off_the_kanban_leaves_its_page_open() {
    for key in ["shift+d", "<"] {
        let stage = Stage::demo(Page::Projects);
        while stage.ui.screen().with(|screen| screen.tasks.views.projects()) != ProjectsView::Board {
            stage.press(&["v"]);
        }
        stage.press(&["space"]);
        assert!(stage.ui.screen().with(|screen| screen.board.is_reading), "{key}\n{}", stage.app.text());
        stage.press(&["escape", key, "7"]);
        for _ in 0..3 {
            stage.back();
            assert_eq!(stage.page(), Page::Projects, "{key}\n{}", stage.app.text());
            assert!(matches!(stage.selected(), RowId::Project(_)), "{:?}", stage.selected());
        }
    }
}

#[test]
fn a_closed_program_is_let_go_of() {
    let stage = Stage::demo(Page::Tasks);
    let opened = stage.opened.clone();
    stage.press(&["ctrl+l", "x", "down", "/", "ctrl+c"]);
    stage.app.type_text("coffee 4.50 #food");
    stage.press(&["enter", "ctrl+z", "@", "l"]);
    drop(stage);
    assert_eq!(std::rc::Rc::strong_count(&opened), 1);
}

#[test]
fn a_step_back_always_shows() {
    for size in [(80, 24), (130, 40)] {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        stage.press(&["2", "enter", "v", "v"]);
        for _ in 0..4 {
            let before = stage.app.text();
            stage.back();
            assert!(stage.app.text() != before, "{size:?}\n{before}");
            if stage.page() == Page::Cockpit {
                break;
            }
        }
        assert_eq!(stage.page(), Page::Cockpit, "{size:?}");
    }
}

#[test]
fn the_list_of_later_stands_where_it_stood() {
    let stage = Stage::demo(Page::Journal);
    for key in ["shift+g", "(", "]"] {
        stage.press(&[key]);
    }
    let before = stage.app.text();
    stage.back();
    stage.forward();
    assert!(stage.app.text() == before, "{before}\n{}", stage.app.text());
}

#[test]
fn back_in_a_drag_lets_go_quietly() {
    let ways: &[(Page, &[&str])] = &[
        (Page::Tasks, &[]),
        (Page::Tasks, &["v"]),
        (Page::Tasks, &["v", "v", "v"]),
        (Page::Journal, &[]),
        (Page::Calendar, &[]),
        (Page::Projects, &["v"]),
    ];
    for (page, keys) in ways {
        for button in [SIDE, EXTRA] {
            let stage = Stage::demo(Page::Health);
            stage.click(&Hit::Page(*page));
            stage.press(keys);
            let thing = match page {
                Page::Calendar => stage.first_thing(),
                _ => Hit::Row(stage.selected()),
            };
            let (x, y) = stage.place_of(&thing);
            let to = |code: u8, by: u16, end: char| {
                stage.app.feed(format!("\x1b[<{code};{};{}{end}", x + 3, y + 1 + by).as_bytes());
                stage.settle();
            };
            to(0, 0, 'M');
            for by in 1..5 {
                to(32, by, 'M');
            }
            let events = stage.saved_events();
            stage.side_button(button);
            assert_eq!(stage.page(), *page, "{keys:?}");
            to(32, 5, 'M');
            to(32, 6, 'M');
            to(0, 6, 'm');
            assert_eq!(stage.saved_events(), events, "{page:?} {keys:?}");
            assert!(!stage.shows("Nothing moved"), "{page:?} {keys:?}\n{}", stage.app.text());
            assert!(!stage.shows("Drop it"), "{page:?} {keys:?}\n{}", stage.app.text());
            while stage.page() == *page {
                stage.back();
            }
            assert_eq!(stage.page(), Page::Health);
        }
    }
}

#[test]
fn a_day_typed_in_the_small_month_stays() {
    let stage = Stage::demo(Page::Tasks);
    stage.press(&["m"]);
    stage.app.type_text("12 jan");
    let is_picking = |stage: &Stage| stage.ui.screen().with(|screen| screen.picker.is_some());
    for back in ["side", "ctrl+o", "alt+left"] {
        match back {
            "side" => stage.back(),
            key => stage.press(&[key]),
        }
        assert!(is_picking(&stage) && stage.shows("12 jan"), "{back}\n{}", stage.app.text());
    }
    stage.press(&["escape"]);
    stage.back();
    assert!(!is_picking(&stage));
}

#[test]
fn a_form_of_a_repeating_thing_keeps_its_text_and_its_own_key() {
    let stage = Stage::demo(Page::Journal);
    stage.add("19:00 Yoga every day");
    stage.select(stage.entry("Yoga"));
    stage.press(&["e"]);
    assert!(stage.shows("Ctrl+o saves only this one"), "{}", stage.app.text());
    stage.press(&["tab"]);
    stage.app.type_text(" calm");
    stage.back();
    assert_eq!(stage.ui.form_hint().as_deref(), Some("Enter saves, Esc closes"));
    stage.press(&["ctrl+o"]);
    assert!(stage.shows("Saved only this one"), "{}", stage.app.text());
}

#[test]
fn a_place_with_a_dropped_goal_still_opens() {
    let stage = Stage::demo(Page::Goals);
    stage.press(&["j", "enter"]);
    stage.press(&["escape", "d", "d", "7"]);
    for _ in 0..2 {
        stage.back();
        assert_eq!(stage.page(), Page::Goals, "{}", stage.app.text());
        stage.forward();
        assert_eq!(stage.page(), Page::Money);
    }
}

#[test]
fn forward_survives_after_turning_on_every_page_and_size() {
    let turns: &[&[&str]] = &[&["]"], &["]", "]"], &["[", "["]];
    let pages = [
        (Page::Tasks, "2", 3..4),
        (Page::Calendar, "3", 0..CalendarView::ALL.len()),
        (Page::Journal, "4", 0..1),
        (Page::Money, "7", 0..1),
        (Page::Review, "9", 0..1),
    ];
    for size in [(130, 40), (200, 55), (80, 24)] {
        for (page, key, views) in pages.clone() {
            for view in views {
                for turn in turns {
                    let stage = Stage::new(size.0, size.1, Page::Goals, true);
                    stage.press(&[key]);
                    stage.press(&vec!["v"; view]);
                    stage.press(&["5", key]);
                    let start = stage.app.text();
                    let turn: &[&str] = match page {
                        Page::Review => &["k"],
                        Page::Money => &["[", "["],
                        _ => turn,
                    };
                    stage.press(turn);
                    let turned = stage.app.text();
                    if turned == start {
                        continue;
                    }
                    let name = format!("{page:?} {view} {turn:?} {size:?}");
                    for _ in 0..2 {
                        stage.back();
                        assert_eq!(stage.page(), page, "{name}");
                        assert!(stage.app.text() == start, "{name}\n{start}\n{}", stage.app.text());
                        stage.forward();
                        assert!(stage.app.text() == turned, "{name}\n{turned}\n{}", stage.app.text());
                    }
                }
            }
        }
    }
}

#[test]
fn forward_survives_another_size_of_the_window() {
    for (key, views) in [("2", 4), ("3", CalendarView::ALL.len())] {
        for view in 0..views {
            let stage = Stage::demo(Page::Goals);
            stage.press(&[key]);
            stage.press(&vec!["v"; view]);
            stage.press(&["7"]);
            stage.back();
            for size in [(80, 24), (200, 55), (60, 20), (130, 44)] {
                stage.app.resize(size.0, size.1);
                stage.settle();
                stage.press(&["shift+z"]);
            }
            stage.forward();
            assert_eq!(stage.page(), Page::Money, "{key} {view}");
        }
    }
}

#[test]
fn back_and_a_turn_in_one_burst_turn_from_the_place_returned_to() {
    let stage = Stage::demo(Page::Goals);
    stage.press(&["2", "v", "v", "v", "5", "2"]);
    let first = |stage: &Stage| stage.ui.screen().with(|screen| screen.tasks.timeline.window().first);
    let start = first(&stage);
    stage.press(&["]"]);
    let once = first(&stage);
    stage.press(&["]", "]"]);
    stage.app.feed(b"\x1b[<128;30;12M\x1b[<128;30;12m]");
    stage.settle();
    assert_ne!(start, once);
    assert_eq!(first(&stage), once);
}

fn waiting_for_a_reminder() -> Stage {
    let stage = super::alone(&["One at 15:00 remind on time", "Two at 15:00 remind on time"]);
    stage.press(&["2", "7", "9"]);
    super::after_a_pause(&stage);
    stage
}

#[test]
fn a_reminder_never_opens_under_the_mouse() {
    let touches: [&[u8]; 4] =
        [b"\x1b[<65;60;20M", b"\x1b[<32;60;20M", b"\x1b[<128;60;20M", b"\x1b[<0;60;20m"];
    for touch in touches {
        let stage = waiting_for_a_reminder();
        stage.clock.set(TODAY.at(15, 0, 0, 0));
        for _ in 0..6 {
            stage.app.feed(touch);
            stage.app.idle(std::time::Duration::from_millis(1000));
            assert!(!stage.shows("♪ Reminder"), "{touch:?}\n{}", stage.app.text());
        }
        stage.app.feed(b"\x1b[<0;60;20m");
        super::after_a_pause(&stage);
        assert!(stage.shows("♪ Reminder"), "{touch:?}\n{}", stage.app.text());
    }
    let stage = waiting_for_a_reminder();
    stage.app.feed(b"\x1b[<0;60;20M");
    stage.clock.set(TODAY.at(15, 0, 0, 0));
    stage.app.idle(std::time::Duration::from_secs(6));
    assert!(!stage.shows("♪ Reminder"), "a button is held");
    stage.app.feed(b"\x1b[<35;60;20M");
    super::after_a_pause(&stage);
    assert!(stage.shows("♪ Reminder"));
}

#[test]
fn a_side_button_leaves_a_reminder_that_has_just_opened() {
    let stage = waiting_for_a_reminder();
    stage.clock.set(TODAY.at(15, 0, 0, 0));
    for _ in 0..200 {
        stage.app.idle(std::time::Duration::from_millis(50));
        if stage.shows("♪ Reminder") {
            break;
        }
    }
    let press = || {
        stage.app.feed(b"\x1b[<128;30;12M\x1b[<128;30;12m");
        stage.app.idle(std::time::Duration::from_millis(50));
    };
    press();
    assert!(stage.shows("1 more"), "{}", stage.app.text());
    stage.app.idle(std::time::Duration::from_millis(1100));
    press();
    assert!(stage.shows("♪ Reminder") && !stage.shows("1 more"), "{}", stage.app.text());
    press();
    assert!(stage.shows("♪ Reminder"), "the next one has just opened");
    stage.app.idle(std::time::Duration::from_millis(1100));
    press();
    assert!(!stage.shows("♪ Reminder"));
    assert_eq!(stage.page(), Page::Review);
}

#[test]
fn a_kept_day_says_that_enter_opens_it() {
    let stage = Stage::demo(Page::Calendar);
    stage.press(&["g", "d"]);
    stage.app.type_text("20 jan");
    stage.back();
    assert!(stage.shows("Enter opens, Esc closes") && !stage.shows("Enter saves"), "{}", stage.app.text());
}

#[test]
fn the_words_of_the_small_month_go_with_it() {
    let words = "Enter takes this day, Esc clears it";
    for size in [(130, 40), (80, 24), (60, 20)] {
        let stage = Stage::new(size.0, size.1, Page::Tasks, true);
        stage.press(&["m"]);
        stage.app.type_text("12 jan");
        stage.back();
        assert!(stage.shows(words) && stage.shows("12 jan"), "{size:?}\n{}", stage.app.text());
        stage.press(&["escape"]);
        assert!(!stage.shows(words), "{size:?}");
        stage.app.type_text("12 jan");
        stage.back();
        stage.press(&["enter"]);
        assert!(!stage.shows(words) && stage.shows("Moved"), "{size:?}\n{}", stage.app.text());
    }
}
