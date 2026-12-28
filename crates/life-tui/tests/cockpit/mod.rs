use super::*;
use life_core::today::{Entry, EntryState};
use life_tui::cockpit::OnCockpit;
use life_tui::theme::Rgb;

const PRICING: &str = "Finish the pricing page";
const INVOICE: &str = "Send the invoice to Acme";
const DINNER: &str = "Dinner with parents";
const TOMORROW: Date = date(2026, 12, 28);
const WINDOWS: [(u16, u16); 4] = [(80, 24), (100, 30), (130, 40), (200, 55)];
const ODD_WINDOWS: [(u16, u16); 8] =
    [(24, 8), (40, 12), (60, 16), (100, 9), (118, 30), (91, 18), (130, 23), (300, 80)];

impl Stage {
    fn at_time(&self, hour: i8, minute: i8) {
        self.clock.set(TODAY.at(hour, minute, 0, 0));
        self.app.advance(Duration::from_secs(2));
        self.settle();
    }

    fn with_tasks(size: (u16, u16), lines: &[&str]) -> Self {
        let folder = TempDir::new().unwrap();
        let store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        let first = Self::with(folder, store, size, Page::Cockpit, false);
        for line in lines {
            first.add(line);
        }
        let store = Store::open(first.folder.path(), "desktop").unwrap().with_clock(long_ago);
        Self::with(first.folder, store, size, Page::Cockpit, false)
    }

    fn found(&self, text: &str) -> Entry {
        let tasks = self.saved().tasks;
        tasks.open.into_iter().chain(tasks.done).find(|entry| entry.text == text).unwrap()
    }

    fn mains_on(&self, day: Date) -> Vec<String> {
        let tasks = self.saved().tasks.open.into_iter();
        tasks.filter(|entry| entry.top && entry.day == Some(day)).map(|entry| entry.text).collect()
    }

    fn on_cockpit(&self, what: OnCockpit) {
        self.click(&Hit::OnCockpit(what));
    }
}

#[test]
fn the_dial_tells_what_is_left_what_is_free_and_the_next_event() {
    let stage = Stage::new(130, 40, Page::Cockpit, true);
    for text in ["left of today", "9h20m of it free", "Dinner with parents in 5h20m"] {
        assert!(stage.shows(text), "{text}\n{}", stage.app.text());
    }
    stage.at_time(19, 0);
    assert!(stage.shows("4h of it free") && stage.shows("Dinner with parents until 20:00"));
    stage.at_time(23, 10);
    assert!(stage.shows("the rest can wait"));
    stage.at_time(3, 0);
    assert!(stage.shows("ahead, from 6 in the morning"), "{}", stage.app.text());
}

#[test]
fn an_event_is_chosen_on_the_dial_and_the_rest_of_the_dial_opens_the_calendar() {
    for size in WINDOWS {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        let dinner = stage.entry(DINNER);
        let place = stage.place_of(&Hit::Row(dinner.clone()));
        assert!(place.1 < 14 && place.0 < 70, "{size:?} {place:?}");
        stage.click(&Hit::Row(dinner.clone()));
        assert_eq!((stage.page(), stage.selected()), (Page::Cockpit, dinner));
        stage.on_cockpit(OnCockpit::Calendar);
        assert_eq!(stage.page(), Page::Calendar);
    }
}

#[test]
fn the_one_thing_is_chosen_in_the_morning_with_one_press_or_one_click() {
    for size in WINDOWS.into_iter().chain([(40, 12), (60, 16)]) {
        let stage = Stage::with_tasks(size, &["Call Olga", "Write the letter !high"]);
        assert!(stage.shows("What is the one thing"), "{size:?}\n{}", stage.app.text());
        let letter = stage.found("Write the letter").reference;
        assert_eq!(stage.selected(), RowId::Candidate(letter));
        stage.press(&["!"]);
        assert_eq!(stage.mains_on(TODAY), ["Write the letter"]);
        assert!(!stage.shows("What is the one thing"));
        assert_eq!(stage.selected_title(), "Write the letter");
        stage.press(&["u"]);
        assert!(stage.mains_on(TODAY).is_empty());
        let call = stage.found("Call Olga").reference;
        stage.press(&["home"]);
        stage.on_cockpit(OnCockpit::Choose(call));
        assert_eq!(stage.mains_on(TODAY), ["Call Olga"], "{size:?}");
    }
}

#[test]
fn a_step_of_a_goal_can_become_the_one_thing_and_gets_todays_date() {
    let stage = Stage::with_tasks((130, 40), &["goal Spanish 0..500 words @06-01"]);
    let goal = stage.saved().today.goals[0].reference.clone();
    let step = fields! { "type": "task", "text": "Learn ten words", "state": "open", "goal": goal.clone() };
    Store::open(stage.folder.path(), "phone")
        .unwrap()
        .commit(Author::Me, vec![Change::create("entry", step)])
        .unwrap();
    stage.app.advance(Duration::from_secs(2));
    assert!(stage.shows("→ Spanish"), "{}", stage.app.text());
    stage.press(&["home", "space"]);
    assert_eq!(stage.mains_on(TODAY), ["Learn ten words"]);
    stage.on_cockpit(OnCockpit::Goal(goal.clone()));
    assert_eq!((stage.page(), stage.selected()), (Page::Goals, RowId::Goal(goal)));
    stage.press(&["escape", "escape"]);
    assert_eq!(stage.page(), Page::Cockpit);
}

#[test]
fn the_buttons_of_the_one_thing_act_on_it_when_another_row_is_chosen() {
    let stage = Stage::new(130, 40, Page::Cockpit, true);
    assert!(stage.shows("Space done") && stage.shows("! another one"));
    stage.select(stage.entry(INVOICE));
    assert!(!stage.line_with("another one").contains("Space"), "{}", stage.app.text());
    stage.on_cockpit(OnCockpit::Done);
    assert_eq!(stage.found(PRICING).state, EntryState::Done);
    assert_eq!(stage.found(INVOICE).state, EntryState::Open);
    assert!(stage.shows("The one thing is done"));
    stage.press(&["u"]);
    stage.select(stage.entry(INVOICE));
    stage.on_cockpit(OnCockpit::Focus);
    assert!(stage.ui.screen().with(|screen| screen.is_focused));
    assert_eq!(stage.selected_title(), PRICING);
}

#[test]
fn another_one_offers_the_others_and_one_undo_keeps_the_old_one() {
    let stage = Stage::new(130, 40, Page::Cockpit, true);
    stage.press(&["!"]);
    assert!(stage.shows("What is the one thing today?") && stage.mains_on(TODAY).is_empty());
    assert!(matches!(stage.selected(), RowId::Candidate(_)));
    assert_ne!(stage.selected_title(), PRICING);
    stage.press(&["u"]);
    assert_eq!(stage.mains_on(TODAY), [PRICING]);
    stage.on_cockpit(OnCockpit::Another);
    stage.press(&["j", "!"]);
    let chosen = stage.mains_on(TODAY);
    assert!(chosen.len() == 1 && chosen[0] != PRICING, "{chosen:?}");
}

#[test]
fn every_dial_opens_its_page() {
    for size in WINDOWS {
        for page in [Page::Tasks, Page::Health, Page::Money, Page::Goals] {
            let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
            let hits = (3..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y)));
            let place = hits
                .into_iter()
                .find(|(x, y)| {
                    let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(*x), i32::from(*y)));
                    hit == Some(Hit::Page(page))
                })
                .unwrap_or_else(|| panic!("{size:?} {page:?}\n{}", stage.app.text()));
            stage.app.click(place.0, place.1);
            stage.settle();
            assert_eq!(stage.page(), page);
        }
    }
}

#[test]
fn tasks_name_their_goal_and_the_money_dial_tells_the_budgets_that_are_left() {
    let stage = Stage::new(130, 40, Page::Cockpit, true);
    assert!(stage.line_with("Send the invoice").contains("→ Save 12"), "{}", stage.app.text());
    assert!(stage.shows("left") && stage.line_with("2/3").contains('%'));
    let plain = Stage::with_tasks((130, 40), &["balance bank 900 usd"]);
    assert!(plain.shows("900"), "{}", plain.app.text());
}

#[test]
fn the_day_is_closed_thing_by_thing_and_tomorrow_gets_its_one_thing() {
    for size in WINDOWS.into_iter().chain([(40, 12)]) {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        assert!(!stage.shows("Close the day"), "too early in the day");
        stage.at_time(18, 30);
        assert!(stage.shows("lose the day") || size.0 < 80, "{size:?}\n{}", stage.app.text());
        stage.press(&["shift+e"]);
        assert!(stage.shows("Close the day") && stage.shows("5"), "{size:?}\n{}", stage.app.text());
        let count = || stage.ui.screen().with(|screen| screen.things_left().len());
        assert_eq!(count(), 5);
        assert_eq!(stage.selected_title(), PRICING);
        stage.press(&[">"]);
        assert_eq!((count(), stage.planned(PRICING)), (4, Some(TOMORROW)));
        stage.press(&["u"]);
        assert_eq!((count(), stage.planned(PRICING)), (5, Some(TODAY)));
        stage.press(&["home", ">", "space", "d", "d"]);
        assert_eq!(count(), 2);
        stage.press(&["m", "l", "enter"]);
        assert_eq!(count(), 1, "{}", stage.app.text());
        stage.press(&[">"]);
        assert_eq!(count(), 0);
        assert!(stage.shows("The day is closed"), "the main task went on to tomorrow\n{}", stage.app.text());
        stage.press(&["escape"]);
        assert!(!stage.shows("The day is closed") && stage.page() == Page::Cockpit);
    }
}

#[test]
fn when_nothing_is_left_tomorrow_is_asked_for_and_the_choice_is_undone_with_u() {
    let stage = Stage::with_tasks((130, 40), &["Call Olga", "Paint the door @tomorrow"]);
    assert!(!stage.shows("Close the day"));
    stage.select(stage.entry("Call Olga"));
    stage.press(&["space"]);
    assert!(stage.shows("Close the day"), "nothing is left\n{}", stage.app.text());
    stage.press(&["shift+e"]);
    assert!(stage.shows("What is tomorrow's one thing?") && stage.shows("Paint the door"));
    stage.press(&["!"]);
    assert_eq!(stage.mains_on(TOMORROW), ["Paint the door"]);
    assert!(stage.shows("The day is closed") && stage.shows("Main task tomorrow: Paint the door"));
    stage.press(&["u"]);
    assert!(stage.mains_on(TOMORROW).is_empty() && stage.shows("What is tomorrow's one thing?"));
}

#[test]
fn closing_the_day_ends_when_something_else_is_chosen() {
    let stage = Stage::new(130, 40, Page::Cockpit, true);
    stage.press(&["shift+e"]);
    let habit = RowId::Habit(stage.saved().today.habits[0].reference.clone());
    stage.click(&Hit::Row(habit.clone()));
    assert!(!stage.shows("Close the day") && stage.selected() == habit);
    stage.press(&["3", "shift+e"]);
    assert!(stage.page() == Page::Cockpit && stage.shows("Close the day"));
}

#[test]
fn an_empty_cockpit_looks_finished_and_says_how_to_start() {
    for size in WINDOWS {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, false);
        for text in ["What is the one thing today?", "a type it", "left of today", "Press a to add"] {
            assert!(stage.shows(text), "{size:?} {text}\n{}", stage.app.text());
        }
        assert!(!stage.shows("Close the day"));
    }
}

#[test]
fn nothing_is_painted_or_clickable_outside_the_cockpit_at_odd_sizes() {
    for hour in [12, 19] {
        let stage = Stage::new(130, 40, Page::Cockpit, true);
        stage.at_time(hour, 0);
        for (width, height) in ODD_WINDOWS.into_iter().chain(WINDOWS) {
            stage.app.resize(width, height);
            for keys in
                [&["home"][..], &["tab"], &["tab"], &["end"], &["shift+e"], &["escape"], &["!"], &["u"]]
            {
                stage.press(keys);
                let text = stage.app.text();
                let told = format!("{width}x{height} {keys:?}\n{text}");
                let lines: Vec<&str> = text.lines().collect();
                assert!(lines[usize::from(height) - 2].trim().is_empty(), "{told}");
                for y in [0, height - 2] {
                    for x in 0..width {
                        let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(x), i32::from(y)));
                        assert_eq!(hit, None, "{x} {y} {told}");
                    }
                }
            }
        }
    }
}

#[test]
fn every_text_on_the_cockpit_is_readable_on_what_is_painted_behind_it_in_both_themes() {
    let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
    let rgb = |color: opentui::prelude::Color| Rgb(color.r, color.g, color.b);
    for palette in [Palette::default(), Palette::from_colors(light).unwrap()] {
        PALETTE.set(palette);
        for size in WINDOWS {
            let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
            stage.at_time(18, 30);
            for keys in [
                &["home"][..],
                &["tab"],
                &["tab"],
                &["end"],
                &["shift+e"],
                &["escape", "home", "j", "j", "!"],
            ] {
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
fn an_idle_cockpit_repaints_only_with_the_minute() {
    let stage = Stage::new(130, 40, Page::Cockpit, true);
    assert_eq!(stage.app.idle(Duration::from_secs(20)).frames, 0);
}

#[test]
fn every_offered_thing_is_seen_and_the_chosen_one_is_marked_in_every_window() {
    for (width, height) in WINDOWS.into_iter().chain([(80, 25), (91, 18), (100, 23), (118, 30)]) {
        for hour in [9, 19] {
            let stage = Stage::new(width, height, Page::Cockpit, true);
            stage.at_time(hour, 0);
            stage.press(&["!"]);
            let offered = stage.ui.screen().with(|screen| screen.candidates().len());
            assert_eq!(offered, 3);
            for _ in 0..offered {
                let title = stage.selected_title();
                let told = format!("{width}x{height} {hour} {title}\n{}", stage.app.text());
                let text = stage.app.text();
                assert!(text.lines().any(|line| line.contains('☆') && line.contains(&title)), "{told}");
                stage.press(&["j"]);
            }
        }
    }
}
