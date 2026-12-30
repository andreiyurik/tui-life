use super::*;
use life_core::goal::GoalNow;
use life_core::today::{Entry, EntryState};
use life_tui::goals::OnGoal;
use life_tui::habits::Shelf;
use life_tui::theme::Rgb;

const LAUNCH: &str = "Launch the product";
const SAVE: &str = "Save 12 000 USD";
const PRICING: &str = "Finish the pricing page";
const PRINTS: &str = "Order the test prints";
const LETTER: &str = "Write the launch letter";
const WINDOWS: [(u16, u16); 4] = [(80, 24), (100, 23), (130, 40), (200, 55)];
const ODD_WINDOWS: [(u16, u16); 7] = [(24, 8), (40, 12), (60, 16), (100, 9), (118, 30), (91, 18), (300, 80)];

fn goal_with(title: &str, more: life_core::Fields) -> Change {
    let mut fields = fields! {
        "title": title, "measure": title.to_lowercase().replace(' ', "-"), "start": 0.0, "target": 100.0,
        "unit": "%", "begin": "2026-12-01", "due": "2027-03-01", "state": "active",
    };
    fields.extend(more);
    Change::create("goal", fields)
}

impl Stage {
    fn on_goals(size: (u16, u16), changes: Vec<Change>) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        let mut all = vec![Change::create("list", fields! { "title": "Old", "state": "archived" })];
        all.extend(changes);
        store.commit(Author::Me, all).unwrap();
        Self::with(folder, store, size, Page::Goals, false)
    }

    fn demo_goals(size: (u16, u16)) -> Self {
        let stage = Self::new(size.0, size.1, Page::Goals, true);
        stage.press(&["v"]);
        stage
    }

    fn goal(&self, title: &str) -> GoalNow {
        let today = self.saved().today;
        let reached = today.reached.into_iter().map(|reached| reached.goal);
        today.goals.into_iter().chain(reached).find(|goal| goal.title == title).unwrap()
    }

    fn goal_row(&self, title: &str) -> RowId {
        RowId::Goal(self.goal(title).reference)
    }

    fn on_goal(&self, what: OnGoal, title: &str) -> Hit {
        Hit::OnGoal(what, self.goal(title).reference)
    }

    fn step(&self, text: &str) -> Entry {
        let tasks = self.saved().tasks;
        tasks.open.into_iter().chain(tasks.done).find(|entry| entry.text == text).unwrap()
    }

    fn shown_goal(&self) -> String {
        self.ui.screen().with(|screen| screen.shown_goal().unwrap().title.clone())
    }
}

#[test]
fn the_path_shows_you_today_the_time_left_and_the_forecast_in_every_window() {
    for size in WINDOWS {
        let stage = Stage::demo_goals(size);
        for (title, left) in [(LAUNCH, "weeks left"), ("Weigh 78 kg", "weeks left"), (SAVE, "weeks left")] {
            stage.select(stage.goal_row(title));
            let goal = stage.goal(title);
            for text in [
                format!("you, {:.0}%", goal.progress * 100.0),
                format!("today, {:.0}%", goal.expected * 100.0),
                "At this pace:".to_owned(),
                left.to_owned(),
            ] {
                assert!(stage.shows(&text), "{size:?} {title} {text}\n{}", stage.app.text());
            }
        }
    }
}

#[test]
fn l_goes_from_a_goal_into_its_steps_and_h_comes_back_to_the_same_goal() {
    for size in WINDOWS {
        let stage = Stage::demo_goals(size);
        stage.press(&["l"]);
        assert_eq!(stage.selected_title(), PRICING, "{size:?}");
        stage.press(&["j"]);
        assert_eq!(stage.selected_title(), PRINTS);
        assert!(stage.shows(PRINTS), "{}", stage.app.text());
        stage.press(&["h"]);
        assert_eq!(stage.selected_title(), LAUNCH);
        stage.select(stage.goal_row(SAVE));
        stage.press(&["l", "h"]);
        assert_eq!(stage.selected_title(), SAVE);
    }
}

#[test]
fn in_a_wide_window_j_stays_among_the_lists_and_in_a_small_one_it_visits_the_steps() {
    let wide = Stage::demo_goals((130, 40));
    wide.press(&["j", "j", "j"]);
    assert!(matches!(wide.selected(), RowId::Habit(_)));
    let small = Stage::demo_goals((80, 24));
    small.press(&["j", "j", "j"]);
    assert_eq!(small.selected_title(), "Send the invoice to Acme");
    small.press(&["j"]);
    assert!(matches!(small.selected(), RowId::Habit(_)));
    assert_eq!(small.shown_goal(), SAVE);
}

#[test]
fn a_step_is_finished_planned_dropped_and_brought_back_where_it_stands() {
    let stage = Stage::demo_goals((130, 40));
    stage.press(&["l", "j", "t"]);
    assert_eq!(stage.step(PRINTS).day, Some(TODAY));
    assert_eq!(stage.selected_title(), PRINTS);
    stage.press(&["space"]);
    assert_eq!(stage.step(PRINTS).state, EntryState::Done);
    assert!(stage.shows("Done: Order the test prints, u to undo") && stage.shows(PRINTS));
    stage.press(&["u"]);
    assert_eq!(stage.step(PRINTS).state, EntryState::Open);
    let step = stage.row_of_step(LETTER);
    stage.select(step.clone());
    stage.press(&["d", "d"]);
    assert_ne!(stage.selected(), step);
    stage.press(&["u"]);
    assert_eq!(stage.selected(), step);
}

impl Stage {
    fn row_of_step(&self, text: &str) -> RowId {
        RowId::Entry(self.step(text).reference)
    }
}

#[test]
fn a_step_becomes_the_main_thing_today_in_one_key_and_one_undo() {
    let stage = Stage::demo_goals((130, 40));
    let before = stage.step(LETTER);
    stage.select(stage.row_of_step(LETTER));
    stage.press(&["!"]);
    let step = stage.step(LETTER);
    assert_eq!((step.day, step.top), (Some(TODAY), true));
    assert!(!stage.step(PRICING).top);
    assert!(stage.shows("Moved to today as the main task: Write the launch letter"));
    stage.press(&["u"]);
    assert_eq!((stage.step(LETTER).day, stage.step(LETTER).top), (before.day, before.top));
    assert!(stage.step(PRICING).top);
}

#[test]
fn a_next_step_is_linked_to_the_goal_goes_to_its_project_and_has_no_day() {
    for add in ["A", "o"] {
        let stage = Stage::demo_goals((130, 40));
        stage.press(&[add]);
        assert!(stage.ui.capture_preview().contains(LAUNCH), "{}", stage.ui.capture_preview());
        stage.enter("Call the printer");
        let step = stage.step("Call the printer");
        assert_eq!(step.goal, Some(stage.goal(LAUNCH).reference));
        assert_eq!((step.list.as_deref(), step.day), (Some("work"), None));
        assert_eq!(stage.selected_title(), "Call the printer");
        assert!(stage.line_with("Call the printer").contains("no day"));
    }
    let stage = Stage::demo_goals((130, 40));
    stage.click(&stage.on_goal(OnGoal::Step, LAUNCH));
    stage.enter("Call the printer tomorrow");
    assert_eq!(stage.step("Call the printer").day, TODAY.tomorrow().ok());
    stage.press(&["shift+a"]);
    stage.enter("Find the number");
    let parent = stage.step("Call the printer");
    assert_eq!(parent.subtasks.iter().map(|one| one.text.as_str()).collect::<Vec<_>>(), ["Find the number"]);
}

#[test]
fn gl_and_a_click_on_the_project_lead_from_the_goal_and_from_a_step_to_the_list() {
    for keys in [&["g", "l"][..], &["l", "g", "l"]] {
        let stage = Stage::demo_goals((130, 40));
        stage.press(keys);
        assert_eq!((stage.page(), stage.selected_title().as_str()), (Page::Tasks, PRICING));
        assert_eq!(stage.ui.screen().with(|screen| screen.tasks.which.title(&screen.data.tasks)), "Work");
    }
    let stage = Stage::demo_goals((130, 40));
    stage.click(&stage.on_goal(OnGoal::Show("work".to_owned()), LAUNCH));
    assert_eq!((stage.page(), stage.selected_title().as_str()), (Page::Tasks, PRICING));
    stage.press(&["escape"]);
    assert_eq!(stage.page(), Page::Goals);
}

#[test]
fn a_click_selects_a_goal_and_the_mark_of_you_asks_for_a_value() {
    for size in WINDOWS {
        let stage = Stage::demo_goals(size);
        stage.click(&Hit::Row(stage.goal_row("Weigh 78 kg")));
        assert_eq!(stage.shown_goal(), "Weigh 78 kg");
        stage.click(&stage.on_goal(OnGoal::Value, "Weigh 78 kg"));
        assert!(stage.ui.is_typing() && stage.ui.capture_text().starts_with("weight"), "{size:?}");
        stage.enter("80.5");
        assert_eq!(stage.goal("Weigh 78 kg").current, 80.5);
    }
}

#[test]
fn a_reached_goal_stays_on_a_quiet_line_with_its_date_and_opens_again() {
    for size in WINDOWS {
        let stage =
            Stage::on_goals(size, vec![goal_with("Write a book", fields! {}), goal_with("Run", fields! {})]);
        stage.select(stage.goal_row("Write a book"));
        stage.press(&["space"]);
        stage.enter("100");
        stage.press(&["space"]);
        assert!(stage.shows("Reached: Write a book. Well done"), "{}", stage.app.text());
        assert!(stage.shows("▸  1 reached"), "{size:?}\n{}", stage.app.text());
        assert!(stage.saved().today.goals.iter().all(|goal| goal.title != "Write a book"));
        stage.click(&Hit::Row(RowId::Shelf(Shelf::Goals)));
        assert!(stage.line_with("■  Write a book").contains("27 Dec 2026"));
        stage.press(&["j"]);
        assert_eq!(stage.selected_title(), "Write a book");
        assert!(stage.shows("eached on 27 Dec 2026"), "{size:?}\n{}", stage.app.text());
        stage.press(&["z"]);
        assert!(!stage.shows("■  Write a book"));
        stage.press(&["space", "j", "space"]);
        assert_eq!(stage.goal("Write a book").title, "Write a book");
        assert!(stage.saved().today.reached.is_empty());
        stage.press(&["u"]);
        assert_eq!(stage.saved().today.reached.len(), 1);
    }
}

#[test]
fn goals_without_values_or_with_a_day_that_passed_say_what_to_do() {
    let over = goal_with("Old one", fields! { "begin": "2026-06-01", "due": "2026-12-20" });
    let near = goal_with("Near", fields! { "due": "2026-12-31" });
    let last = goal_with("Last day", fields! { "due": "2026-12-27" });
    let far = goal_with("Far", fields! { "begin": "2026-12-27", "due": "2029-12-31" });
    for size in WINDOWS {
        let stage = Stage::on_goals(size, vec![over.clone(), near.clone(), last.clone(), far.clone()]);
        for (title, told) in [
            ("Old one", &["Its day has passed", "ended 7 days ago"][..]),
            ("Near", &["Press Space to type the first value", "days left", "you, 0%"]),
            ("Last day", &["ends today"]),
            ("Far", &["weeks left", "today, 0%"]),
        ] {
            stage.select(stage.goal_row(title));
            for text in told {
                assert!(stage.shows(text), "{size:?} {title} {text}\n{}", stage.app.text());
            }
        }
    }
}

#[test]
fn an_empty_page_shows_the_path_with_its_flag_and_how_to_begin() {
    for size in WINDOWS {
        let stage = Stage::new(size.0, size.1, Page::Goals, false);
        stage.press(&["v"]);
        for text in ["Your first goal", "you", "goal Learn Spanish 0..500 words", "habit Learn words"] {
            assert!(stage.shows(text), "{size:?} {text}\n{}", stage.app.text());
        }
    }
}

#[test]
fn nothing_is_painted_or_clickable_outside_the_goals_page_at_odd_sizes() {
    let stage = Stage::demo_goals((130, 40));
    for (width, height) in ODD_WINDOWS.into_iter().chain(WINDOWS) {
        stage.app.resize(width, height);
        for keys in [&["home"][..], &["j"], &["j"], &["l"], &["tab"], &["l"], &["tab"]] {
            stage.press(keys);
            let text = stage.app.text();
            let told = format!("{width}x{height} {keys:?}\n{text}");
            let lines: Vec<&str> = text.lines().collect();
            assert_eq!(lines.len(), usize::from(height), "{told}");
            assert!(lines[usize::from(height) - 2].trim().is_empty(), "{told}");
            for y in [0, height - 2, height - 1] {
                for x in 0..width {
                    let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(x), i32::from(y)));
                    assert!(!matches!(hit, Some(Hit::Row(_) | Hit::OnGoal(..))), "{told}");
                }
            }
        }
    }
}

#[test]
fn every_text_on_goals_is_readable_on_what_is_painted_behind_it_in_both_themes() {
    let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
    let rgb = |color: opentui::prelude::Color| Rgb(color.r, color.g, color.b);
    for palette in [Palette::default(), Palette::from_colors(light).unwrap()] {
        PALETTE.set(palette);
        for size in WINDOWS {
            let stage = Stage::demo_goals(size);
            for keys in [&["home"][..], &["l"], &["h", "j"], &["j"], &["l"], &["tab"]] {
                stage.press(keys);
                let frame = stage.app.render();
                for y in 3..u32::from(size.1) - 1 {
                    for x in 0..u32::from(size.0) {
                        let cell = frame.cell(x, y).unwrap();
                        if cell.symbol.chars().any(char::is_alphanumeric) {
                            let contrast = rgb(cell.fg).contrast(rgb(cell.bg));
                            let told = format!("{size:?} {keys:?} {x} {y} {} {contrast}", cell.symbol);
                            assert!(contrast >= 4.5, "{told}\n{}", stage.app.text());
                        }
                    }
                }
            }
        }
    }
    PALETTE.set(Palette::default());
}

#[test]
fn an_idle_path_does_not_repaint() {
    let stage = Stage::demo_goals((130, 40));
    assert_eq!(stage.app.idle(Duration::from_secs(20)).frames, 0);
}

#[test]
fn a_goal_typed_after_the_ready_word_is_not_doubled_and_without_a_day_the_form_opens_with_what_is_known() {
    let stage = Stage::on_goals((80, 24), Vec::new());
    stage.press(&["a"]);
    stage.enter("goal Learn Spanish 0..500 words @2027-06-01");
    assert_eq!(stage.goal("Learn Spanish").target, 500.0);
    for page in ["5", "1", "2"] {
        let stage = Stage::on_goals((80, 24), Vec::new());
        stage.press(&["v", page]);
        let text = if page == "5" { "Run 0..10 km" } else { "goal Run 0..10 km" };
        stage.press(&["a"]);
        stage.app.type_text(text);
        assert!(stage.ui.capture_preview().starts_with("By when?"), "{}", stage.ui.capture_preview());
        stage.press(&["enter"]);
        assert!(
            stage.shows("New goal") && stage.shows("Run") && stage.shows("needed"),
            "{}",
            stage.app.text()
        );
        stage.enter("2027-06-01");
        let goal = stage.goal("Run");
        assert_eq!((goal.target, goal.unit.as_str(), goal.due), (10.0, "km", date(2027, 6, 1)));
        assert!(stage.saved().tasks.open.is_empty());
    }
}

#[test]
fn a_new_goal_form_marks_what_it_needs() {
    let stage = Stage::on_goals((80, 24), Vec::new());
    stage.press(&["v", "a", "enter"]);
    assert_eq!(stage.app.text().matches("needed").count(), 3, "{}", stage.app.text());
}

#[test]
fn a_value_that_cannot_be_true_is_refused_here_too() {
    let stage = Stage::demo_goals((130, 40));
    let before = stage.goal("Weigh 78 kg").current;
    stage.select(stage.goal_row("Weigh 78 kg"));
    stage.press(&["space"]);
    stage.enter("802");
    assert!(stage.ui.is_typing());
    assert_eq!(stage.goal("Weigh 78 kg").current, before);
}

#[test]
fn late_is_never_green() {
    let stage = Stage::demo_goals((130, 40));
    let palette = Palette::default();
    let days = |text: &str| {
        let frame = stage.app.text();
        let (y, line) = frame.lines().enumerate().find(|(_, line)| line.contains(text)).unwrap();
        let x = line[..line.find(text).unwrap()].chars().count();
        let color = stage.app.render().cell(x as u32, y as u32).unwrap().fg;
        Rgb(color.r, color.g, color.b)
    };
    assert_ne!(days("2 days later"), days("8 days early"));
    assert_eq!(days("116 days later"), palette.warn);
}

#[test]
fn in_a_small_window_every_goal_tells_how_it_goes_and_the_dots_are_explained_once() {
    let stage = Stage::demo_goals((80, 24));
    for text in ["2 days later", "8 days early", "116 days later"] {
        assert!(stage.shows(text), "{text}\n{}", stage.app.text());
    }
    assert_eq!(stage.app.text().matches("dot").count(), 1);
    stage.select(stage.goal_row(SAVE));
    assert!(stage.shows("Jan") && stage.shows("Mar") && !stage.shows("dot"), "{}", stage.app.text());
}

#[test]
fn a_reached_goal_keeps_its_day_when_its_words_change_later() {
    let stage = Stage::on_goals((130, 40), vec![goal_with("Paint", fields! { "state": "reached" })]);
    let day = stage.saved().today.reached[0].on;
    let goal = stage.goal("Paint").reference;
    let mut store = Store::open(stage.folder.path(), "desktop").unwrap();
    store.commit(Author::Me, vec![Change::set("goal", goal, fields! { "why": "For the wall" })]).unwrap();
    assert_eq!(stage.saved().today.reached[0].on, day);
}

#[test]
fn undo_never_takes_the_sample_data_away() {
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path(), "demo").unwrap();
    life_core::demo::fill(&mut store, TODAY).unwrap();
    assert!(!store.can_undo() && store.undo(Author::Me).unwrap().is_none());
    store
        .commit(Author::Me, vec![Change::create("list", fields! { "title": "Mine", "state": "active" })])
        .unwrap();
    assert!(store.undo(Author::Me).unwrap().is_some() && store.undo(Author::Me).unwrap().is_none());
    assert!(store.records("goal").count() == 3);
}
