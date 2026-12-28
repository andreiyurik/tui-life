use super::*;
use life_core::habit::{HabitState, HabitToday, PartOfDay};
use life_tui::habits::{OnHabit, Shelf};

fn ago(days: i64) -> Date {
    TODAY.saturating_sub(days.days())
}

impl Stage {
    fn with_habits(lines: &[&str]) -> Self {
        let stage = Self::empty(Page::Goals);
        for line in lines {
            stage.add(line);
        }
        stage
    }

    fn habit(&self, title: &str) -> HabitToday {
        let today = self.saved().today;
        let mut habits = today.habits.iter().chain(&today.resting);
        habits.find(|habit| habit.title == title).unwrap_or_else(|| panic!("no habit {title}")).clone()
    }

    fn progress(&self, title: &str, day: Date) -> String {
        self.habit(title).progress_on(day).unwrap()
    }

    fn row_of(&self, title: &str) -> RowId {
        RowId::Habit(self.habit(title).reference)
    }

    fn day_of(&self, title: &str, day: Date) -> RowId {
        RowId::HabitDay(self.habit(title).reference, day)
    }

    fn on(&self, what: OnHabit, id: RowId) -> Hit {
        Hit::OnHabit(what, id)
    }

    fn titles(&self) -> Vec<String> {
        self.saved().today.habits.into_iter().map(|habit| habit.title).collect()
    }

    fn message(&self) -> String {
        self.ui.screen().with(|screen| screen.message.clone().map(|message| message.text)).unwrap_or_default()
    }
}

#[test]
fn space_adds_one_portion_and_each_undo_takes_back_one_press() {
    let stage = Stage::with_habits(&["habit Water 8 glasses, after waking up"]);
    assert!(stage.line_with("□  Water").contains("0/8 glasses"));
    stage.press(&["space", "x", "space"]);
    assert!(stage.line_with("▣  Water").contains("3/8 glasses"));
    stage.press(&["u"]);
    assert_eq!(stage.progress("Water", TODAY), "2/8 glasses");
    stage.press(&["u", "u"]);
    assert_eq!(stage.progress("Water", TODAY), "0/8 glasses");
    stage.press(&["ctrl+r"]);
    assert_eq!(stage.progress("Water", TODAY), "1/8 glasses");
}

#[test]
fn plus_minus_and_x_change_the_day_and_one_too_many_is_taken_back() {
    let stage = Stage::with_habits(&["habit Water 8 glasses"]);
    stage.press(&["+", "=", "-"]);
    assert_eq!(stage.progress("Water", TODAY), "1/8 glasses");
    stage.press(&["shift+x"]);
    assert!(stage.habit("Water").done_today && stage.line_with("■  Water").contains("8/8 glasses"));
    stage.press(&["shift+x"]);
    assert_eq!(stage.message(), "This day is full already");
    stage.press(&["space"]);
    assert_eq!(stage.progress("Water", TODAY), "9/8 glasses");
    stage.press(&["-"]);
    assert_eq!(stage.progress("Water", TODAY), "8/8 glasses");
    stage.press(&["-"]);
    assert_eq!(stage.progress("Water", TODAY), "1/8 glasses");
    stage.press(&["-", "-"]);
    assert_eq!(stage.progress("Water", TODAY), "0/8 glasses");
    assert_eq!(stage.message(), "There is nothing to take back on this day");
}

#[test]
fn enter_types_an_exact_amount_and_tells_what_comes_out() {
    let stage = Stage::with_habits(&["habit Read 20 pages"]);
    stage.press(&["enter"]);
    assert!(stage.ui.capture_preview().starts_with("Read, today: 0/20 pages. 3 adds"));
    stage.app.type_text("12");
    assert_eq!(stage.ui.capture_preview(), "Read, today: 0/20 pages, then 12/20 pages");
    stage.press(&["enter"]);
    assert_eq!(stage.progress("Read", TODAY), "12/20 pages");
    for (typed, after) in [("+5 pages", "17/20 pages"), ("-2", "15/20 pages"), ("=9", "9/20 pages")] {
        stage.press(&["enter"]);
        stage.enter(typed);
        assert_eq!(stage.progress("Read", TODAY), after, "{typed}");
    }
    stage.press(&["enter"]);
    stage.enter("all");
    assert!(stage.habit("Read").done_today);
    stage.press(&["u"]);
    assert_eq!(stage.progress("Read", TODAY), "9/20 pages");
    stage.press(&["enter"]);
    stage.enter("many");
    assert!(stage.message().starts_with("many is not an amount"), "{}", stage.message());
}

#[test]
fn add_starts_with_the_word_for_the_panel_it_is_pressed_in() {
    let stage = Stage::with_habits(&[
        "goal Spanish 0..500 words @2027-06-01",
        "habit Water",
        "countdown Exam @2027-01-10",
    ]);
    let exam = RowId::Countdown(stage.saved().countdowns.active[0].reference.clone());
    let goal = RowId::Goal(stage.saved().today.goals[0].reference.clone());
    for (row, words) in [(goal, "› goal"), (stage.row_of("Water"), "› habit"), (exam, "› countdown")] {
        stage.select(row);
        stage.press(&["a"]);
        assert!(stage.shows(words), "{words} in\n{}", stage.app.text());
        stage.press(&["escape"]);
    }
    stage.select(stage.row_of("Water"));
    stage.press(&["a"]);
    stage.enter("Read 20 pages");
    assert_eq!(stage.titles(), ["Water", "Read"]);
}

#[test]
fn a_habit_without_an_amount_works_with_one_key_as_before() {
    let stage = Stage::with_habits(&["habit Train"]);
    for key in ["space", "shift+x", "+"] {
        stage.press(&[key]);
        assert!(stage.habit("Train").done_today, "{key}");
        stage.press(&["-"]);
        assert!(!stage.habit("Train").done_today, "{key}");
    }
    stage.press(&["space", "space"]);
    assert!(!stage.habit("Train").done_today);
    stage.press(&["enter"]);
    assert_eq!((stage.page(), stage.habit("Train").done_today), (Page::Goals, false));
    stage.press(&["1"]);
    assert!(!stage.line_with("□  Train").contains("0/1"));
}

#[test]
fn a_click_on_the_box_adds_a_portion_and_a_click_on_the_amount_asks_for_it() {
    let stage = Stage::demo(Page::Cockpit);
    let water = stage.row_of("Water");
    stage.click(&stage.on(OnHabit::Press, water.clone()));
    assert_eq!(stage.progress("Water", TODAY), "4/8 glasses");
    assert_eq!(stage.selected(), water);
    stage.click(&stage.on(OnHabit::Type, water.clone()));
    stage.enter("2");
    assert_eq!(stage.progress("Water", TODAY), "6/8 glasses");
    let row = Hit::Row(water);
    stage.click(&row);
    stage.click(&row);
    assert_eq!(stage.progress("Water", TODAY), "6/8 glasses", "a click on a title changes nothing");
    assert!(stage.ui.is_typing());
}

#[test]
fn a_past_day_is_chosen_with_keys_and_filled_in() {
    let stage = Stage::with_habits(&["habit Water 8 glasses", "habit Train"]);
    stage.select(stage.row_of("Water"));
    stage.press(&["l"]);
    assert_eq!(stage.selected(), stage.day_of("Water", TODAY));
    stage.press(&["h", "h", "space", "space"]);
    assert_eq!(stage.progress("Water", ago(2)), "2/8 glasses");
    assert_eq!(stage.progress("Water", TODAY), "0/8 glasses");
    assert!(stage.shows("Friday, 25 December") && stage.shows("2/8 glasses, partly done"));
    stage.press(&["k", "shift+x"]);
    assert!(stage.habit("Water").on(ago(9)).is_done());
    stage.press(&["enter"]);
    stage.enter("=3");
    assert_eq!(stage.progress("Water", ago(9)), "3/8 glasses");
    stage.press(&["t"]);
    assert_eq!(stage.selected(), stage.day_of("Water", TODAY));
    stage.press(&["l"]);
    assert_eq!(stage.selected(), stage.day_of("Water", TODAY));
    assert!(stage.message().starts_with("That day is still ahead"));
    stage.press(&["["]);
    assert_eq!(
        (stage.selected(), stage.message()),
        (stage.day_of("Water", date(2026, 11, 27)), String::new())
    );
    stage.press(&["t", "g", "g"]);
    assert_eq!(stage.selected(), stage.day_of("Water", date(2026, 12, 1)));
    stage.press(&["["]);
    assert_eq!(stage.selected(), stage.day_of("Water", date(2026, 11, 1)));
    assert_eq!(stage.message(), "");
    stage.press(&["]", "]"]);
    assert_eq!(stage.selected(), stage.day_of("Water", TODAY).clone());
    stage.press(&["g", "d"]);
    stage.enter("24 dec");
    assert_eq!(stage.selected(), stage.day_of("Water", ago(3)));
    stage.press(&["g", "d"]);
    stage.enter("mon");
    assert_eq!(stage.selected(), stage.day_of("Water", ago(6)));
    stage.press(&["escape"]);
    assert_eq!((stage.selected(), stage.page()), (stage.row_of("Water"), Page::Goals));
    stage.press(&["j"]);
    assert_eq!(stage.selected_title(), "Train");
}

#[test]
fn a_past_day_is_filled_in_with_the_mouse_and_the_future_is_not() {
    let stage = Stage::with_habits(&["habit Water 8 glasses", "habit Train"]);
    let train = stage.row_of("Train");
    stage.click(&Hit::Row(train));
    let day = stage.day_of("Train", ago(4));
    stage.click(&Hit::Row(day.clone()));
    assert_eq!(stage.selected(), day);
    assert!(!stage.habit("Train").on(ago(4)).is_done());
    stage.click(&Hit::Row(day.clone()));
    assert!(stage.habit("Train").on(ago(4)).is_done());
    stage.click(&stage.on(OnHabit::Press, day));
    assert!(!stage.habit("Train").on(ago(4)).is_done());
    stage.click(&Hit::Row(stage.row_of("Water")));
    stage.click(&Hit::HabitMonth(-1));
    assert!(stage.shows("November 2026"));
    let day = stage.day_of("Water", date(2026, 11, 20));
    stage.click(&Hit::Row(day.clone()));
    for what in [OnHabit::Fill, OnHabit::More, OnHabit::Less] {
        stage.click(&stage.on(what, day.clone()));
    }
    assert_eq!(stage.progress("Water", date(2026, 11, 20)), "8/8 glasses");
    stage.click(&stage.on(OnHabit::Type, day.clone()));
    stage.enter("=5");
    assert_eq!(stage.progress("Water", date(2026, 11, 20)), "5/8 glasses");
    let is_marked = |day: RowId| {
        let screen = stage.ui.screen();
        (0..130)
            .any(|x| (0..44).any(|y| screen.with(|screen| screen.hit(x, y)) == Some(Hit::Row(day.clone()))))
    };
    stage.click(&Hit::Row(stage.day_of("Water", TODAY)));
    assert!(is_marked(stage.day_of("Water", ago(1))));
    assert!(!is_marked(stage.day_of("Water", TODAY.tomorrow().unwrap())));
}

#[test]
fn a_small_window_shows_the_month_instead_of_the_lists() {
    let stage = Stage::new(80, 24, Page::Goals, true);
    let water = stage.row_of("Water");
    stage.select(water.clone());
    stage.press(&["tab"]);
    assert!(stage.shows("December 2026") && !stage.shows("Weigh 78 kg"), "{}", stage.app.text());
    assert!(stage.shows("Today  3/8 glasses, partly done"), "{}", stage.app.text());
    stage.click(&Hit::Row(stage.day_of("Water", ago(1))));
    let before = stage.habit("Water").on(ago(1)).amount;
    stage.click(&stage.on(OnHabit::More, stage.day_of("Water", ago(1))));
    assert_eq!(stage.habit("Water").on(ago(1)).amount, before + 1.0);
    stage.click(&Hit::Act(Act::Close));
    assert_eq!(stage.selected(), water);
    assert!(!stage.shows("December 2026"));
    let row = stage.line_with("Water");
    assert!(row.contains("3/8 glasses"), "{row}");
}

#[test]
fn habits_are_ordered_by_hand_with_keys_and_by_dragging() {
    let stage = Stage::with_habits(&["habit One", "habit Two", "habit Three"]);
    assert_eq!(stage.titles(), ["One", "Two", "Three"]);
    stage.select(stage.row_of("One"));
    stage.press(&["shift+j"]);
    assert_eq!(stage.titles(), ["Two", "One", "Three"]);
    assert_eq!(stage.selected_title(), "One");
    stage.press(&["shift+k", "shift+k"]);
    assert_eq!(stage.titles(), ["One", "Two", "Three"]);
    assert_eq!(stage.message(), "It is at the end already");
    let [one, two, three] = ["One", "Two", "Three"].map(|title| stage.row_of(title));
    stage.drag(&Hit::Row(three.clone()), &Hit::Row(one.clone()));
    assert_eq!(stage.titles(), ["Three", "One", "Two"]);
    stage.drag(&Hit::Row(three.clone()), &stage.on(OnHabit::Press, two.clone()));
    assert_eq!(stage.titles(), ["One", "Two", "Three"]);
    stage.drag(&stage.on(OnHabit::Press, three), &stage.on(OnHabit::Press, one.clone()));
    assert_eq!(stage.titles(), ["Three", "One", "Two"]);
    assert!(!stage.habit("Three").done_today, "dragging by its box does not check it");
    let (x, y) = stage.place_of(&Hit::Row(two));
    stage.app.drag(stage.place_of(&Hit::Row(one)), (x + 6, y + 1));
    stage.settle();
    assert_eq!(stage.titles(), ["Three", "Two", "One"], "below the last one");
    stage.press(&["u", "u"]);
    assert_eq!(stage.titles(), ["One", "Two", "Three"]);
}

#[test]
fn a_habit_dropped_somewhere_else_stays_where_it_was() {
    let stage = Stage::demo(Page::Cockpit);
    let before = stage.titles();
    let habit = Hit::Row(stage.row_of("Water"));
    let task = Hit::Row(stage.entry("Finish the pricing page"));
    stage.drag(&habit, &task);
    stage.app.drag(stage.place_of(&habit), (0, 0));
    stage.settle();
    assert_eq!(stage.titles(), before);
    stage.press(&["j"]);
    assert!(!stage.shows("Drop it above"));
}

#[test]
fn parts_of_the_day_show_up_only_when_a_habit_uses_them() {
    let stage = Stage::with_habits(&["habit Water 8 glasses", "habit Train"]);
    assert!(!stage.shows("Any time"));
    stage.add("habit Stretch 10 min, in the morning");
    stage.add("habit Asleep by 23:00, in the evening");
    assert_eq!(stage.habit("Stretch").part_of_day, Some(PartOfDay::Morning));
    assert_eq!(stage.titles(), ["Stretch", "Asleep by 23:00", "Water", "Train"]);
    for heading in ["Morning", "Evening", "Any time"] {
        assert!(stage.shows(heading), "{heading}\n{}", stage.app.text());
    }
    stage.select(stage.row_of("Water"));
    stage.press(&["shift+k"]);
    assert_eq!(stage.habit("Water").part_of_day, Some(PartOfDay::Evening));
    assert!(stage.message().starts_with("Water is under evening now"), "{}", stage.message());
    stage.press(&["u"]);
    assert_eq!(stage.habit("Water").part_of_day, None);
    stage.drag(&Hit::Row(stage.row_of("Train")), &Hit::Row(stage.row_of("Stretch")));
    assert_eq!(stage.habit("Train").part_of_day, Some(PartOfDay::Morning));
    assert_eq!(stage.titles(), ["Train", "Stretch", "Asleep by 23:00", "Water"]);
}

#[test]
fn a_habit_is_paused_archived_brought_back_and_removed() {
    let stage = Stage::with_habits(&["habit Water 8 glasses", "habit Train"]);
    stage.select(stage.row_of("Water"));
    stage.press(&["space"]);
    stage.app.type_text("dd");
    stage.settle();
    assert_eq!(stage.ui.offered(), ["Pause it", "Archive it", "Remove it"]);
    stage.press(&["down", "enter"]);
    assert_eq!(stage.habit("Water").state, HabitState::Archived);
    assert_eq!(stage.titles(), ["Train"]);
    assert!(stage.shows("1 at rest") && !stage.line_with("Water").contains("glasses"));
    stage.select(RowId::Shelf(Shelf::Habits));
    stage.press(&["enter"]);
    assert!(stage.line_with("Water").contains("archived"));
    stage.press(&["j"]);
    assert_eq!(stage.selected(), stage.row_of("Water"));
    assert!(stage.shows("1/8 glasses"), "its history stays\n{}", stage.app.text());
    stage.press(&["space"]);
    assert_eq!(stage.habit("Water").state, HabitState::Active);
    assert_eq!(stage.progress("Water", TODAY), "1/8 glasses");
    stage.app.type_text("dd");
    stage.settle();
    stage.press(&["down", "down", "enter"]);
    assert_eq!(stage.titles(), ["Train"]);
    assert!(stage.saved().today.resting.is_empty());
    stage.press(&["u"]);
    assert_eq!(stage.progress("Water", TODAY), "1/8 glasses");
}

#[test]
fn the_shelf_opens_and_closes_with_the_mouse() {
    let stage = Stage::with_habits(&["habit Water 8 glasses", "habit Train"]);
    stage.select(stage.row_of("Train"));
    stage.app.type_text("dd");
    stage.settle();
    stage.press(&["enter"]);
    stage.press(&["escape"]);
    stage.click(&Hit::Row(RowId::Shelf(Shelf::Habits)));
    assert!(stage.line_with("Train").contains("paused"));
    stage.click(&Hit::Row(stage.row_of("Train")));
    stage.click(&stage.on(OnHabit::Press, stage.row_of("Train")));
    assert!(stage.habit("Train").is_active() && !stage.habit("Train").done_today);
}

#[test]
fn did_adds_an_amount_by_typing_and_shows_the_habit() {
    let stage = Stage::with_habits(&["habit Water 8 glasses", "habit Train"]);
    stage.add("did Water 3");
    assert_eq!(stage.progress("Water", TODAY), "3/8 glasses");
    assert_eq!(stage.selected_title(), "Water");
    stage.add("did train yesterday");
    assert!(stage.habit("Train").on(ago(1)).is_done() && !stage.habit("Train").done_today);
}

#[test]
fn the_form_takes_an_amount_with_its_unit() {
    let stage = Stage::with_habits(&["habit Stretch"]);
    stage.press(&["e", "tab", "tab"]);
    stage.app.type_text("30 min");
    stage.press(&["enter"]);
    assert_eq!(stage.progress("Stretch", TODAY), "0/30 min");
    stage.press(&["e", "tab", "tab", "tab", "tab"]);
    stage.app.type_text("10");
    stage.press(&["enter", "space"]);
    assert_eq!(stage.progress("Stretch", TODAY), "10/30 min");
    stage.press(&["e", "tab", "tab", "ctrl+u"]);
    stage.app.type_text("some");
    stage.press(&["enter"]);
    assert!(
        stage.ui.form_hint().unwrap().contains("Amount a day is not clear"),
        "{:?}",
        stage.ui.form_hint()
    );
}

#[test]
fn the_window_of_commands_does_the_same_as_the_keys() {
    let stage = Stage::with_habits(&["habit Water 8 glasses"]);
    let run = |text: &str| {
        stage.press(&["/"]);
        stage.app.type_text(text);
        stage.press(&["enter"]);
    };
    run("fill the whole day");
    assert_eq!(stage.progress("Water", TODAY), "8/8 glasses");
    run("take one back");
    assert_eq!(stage.progress("Water", TODAY), "0/8 glasses");
    run("type an amount");
    stage.enter("5");
    assert_eq!(stage.progress("Water", TODAY), "5/8 glasses");
    stage.press(&["1", "/"]);
    stage.app.type_text("water");
    stage.press(&["ctrl+d"]);
    assert_eq!(stage.progress("Water", TODAY), "6/8 glasses");
    stage.press(&["enter"]);
    assert_eq!((stage.page(), stage.selected_title().as_str()), (Page::Goals, "Water"));
    run("pause, archive or remove");
    assert_eq!(stage.ui.offered(), ["Pause it", "Archive it", "Remove it"]);
}

#[test]
fn time_in_focus_counts_for_a_habit_measured_in_time_and_is_not_added_twice() {
    let stage = Stage::with_habits(&["habit Stretch 20 min"]);
    stage.press(&["f", "enter"]);
    stage.clock.set(TODAY.at(12, 52, 0, 0));
    stage.app.idle(Duration::from_secs(2));
    stage.press(&["space"]);
    assert_eq!(stage.progress("Stretch", TODAY), "20/20 min");
    assert_eq!(stage.saved().focus.sessions[0].minutes, 12);
    stage.press(&["u"]);
    assert_eq!(stage.progress("Stretch", TODAY), "0/20 min");
}

#[test]
fn a_habit_reminds_only_when_asked_and_only_while_its_day_is_not_done() {
    let stage =
        Stage::with_habits(&["habit Water 3 glasses remind 13:00 and 14:00 and 15:00", "habit Train"]);
    at(&stage, 13, 0);
    assert!(stage.shows("♪ Reminder") && stage.shows("+1 glass"), "{}", stage.app.text());
    stage.press(&["space"]);
    assert_eq!(stage.progress("Water", TODAY), "1/3 glasses");
    at(&stage, 14, 0);
    assert!(stage.shows("♪ Reminder"));
    stage.press(&["escape", "shift+x"]);
    assert_eq!(stage.progress("Water", TODAY), "3/3 glasses");
    at(&stage, 15, 0);
    assert!(!stage.shows("♪ Reminder"), "{}", stage.app.text());
}
