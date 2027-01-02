use super::*;
use life_core::filter::Filter;
use life_core::focus::Period;
use life_tui::focus::{FocusView, Sorting};

fn this_morning() -> Timestamp {
    TODAY.at(10, 0, 0, 0).to_zoned(TimeZone::UTC).unwrap().timestamp()
}

impl Stage {
    fn working(page: Page, size: (u16, u16)) -> Self {
        let folder = TempDir::new().unwrap();
        let store = Store::open(folder.path(), "desktop").unwrap().with_clock(this_morning);
        Self::with(folder, store, size, page, false)
    }

    fn demo_of_today(page: Page, size: (u16, u16)) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(this_morning);
        demo::fill(&mut store, TODAY).unwrap();
        Self::with(folder, store, size, page, true)
    }

    fn look(&self) -> (FocusView, Period, Date) {
        self.ui.screen().with(|screen| (screen.focus.view, screen.focus.period, screen.focus.day))
    }

    fn open_statistics(&self) {
        self.press(&["/"]);
        self.app.type_text("statistics");
        self.press(&["enter"]);
    }

    pub fn must_show(&self, texts: &[&str]) {
        for text in texts {
            assert!(self.shows(text), "no {text:?} in\n{}", self.app.text());
        }
    }
}

#[test]
fn one_look_answers_what_was_finished_kept_and_focused() {
    let stage = Stage::demo_of_today(Page::Tasks, (130, 44));
    stage.open_statistics();
    assert_eq!(stage.look(), (FocusView::Everything, Period::Week, TODAY));
    stage.must_show(&[
        "21 to 27 December",
        "tasks finished",
        "5 more than last week by this",
        "habit days",
        "in Monk mode",
        "Finished per day",
        "on time",
        "late",
        "By list",
        "Habits, days kept",
        "Monk mode",
    ]);
    stage.press(&["v"]);
    stage.must_show(&["December 2026", "without a date"]);
    stage.press(&["v"]);
    stage.must_show(&["Finished per month", "Nov", "2026"]);
    stage.press(&["escape"]);
    assert_eq!(stage.page(), Page::Tasks);
    assert!(stage.shows("Pricing") || stage.shows("Work"), "one Escape goes back to where it was opened");
    assert!(!stage.shows("Finished per month"));
}

#[test]
fn a_task_finished_now_counts_today_and_opening_it_again_takes_it_away() {
    let stage = Stage::working(Page::Cockpit, (130, 44));
    stage.add("Call Olga");
    stage.select(stage.entry("Call Olga"));
    stage.press(&["space"]);
    stage.open_statistics();
    stage.click(&Hit::Statistics(Period::Day, TODAY));
    stage.must_show(&[
        "Sunday, 27 December",
        "×  Call Olga",
        "■ 1 on time",
        "task finished",
        "None yesterday by this time",
    ]);
    stage.press(&["u"]);
    assert!(!stage.shows("×  Call Olga"), "{}", stage.app.text());
    stage.must_show(&["Nothing to count yet"]);
}

#[test]
fn the_period_and_the_sorting_change_with_keys_and_with_the_mouse() {
    let stage = Stage::demo_of_today(Page::Cockpit, (130, 44));
    stage.open_statistics();
    let sorting = || stage.ui.screen().with(|screen| screen.focus.sorting);
    stage.press(&["v", "shift+s"]);
    assert_eq!(sorting(), Sorting::Tags);
    stage.must_show(&["By tag", "#writing"]);
    stage.click(&Hit::Act(Act::Arrange));
    assert_eq!(sorting(), Sorting::Priorities);
    stage.must_show(&["By priority", "No priority"]);
    stage.press(&["h"]);
    stage.must_show(&["November 2026", "the month before"]);
    stage.press(&["t"]);
    stage.must_show(&["December 2026", "more than last month by"]);
    stage.press(&["l"]);
    stage.must_show(&["There is nothing later yet"]);
    stage.click(&Hit::Statistics(Period::Year, TODAY));
    stage.click(&Hit::Statistics(Period::Month, date(2026, 11, 1)));
    assert_eq!(stage.look(), (FocusView::Everything, Period::Month, date(2026, 11, 1)));
    stage.press(&["d", "d", "i", "space"]);
    assert!(stage.ui.form_hint().is_none());
    stage.must_show(&["Nothing to change here"]);
}

#[test]
fn tab_goes_from_the_timer_to_everything_and_to_the_focus_time() {
    let stage = Stage::demo_of_today(Page::Cockpit, (130, 44));
    stage.press(&["f", "tab"]);
    assert_eq!(stage.look().0, FocusView::Everything);
    stage.click(&Hit::FocusTime);
    assert_eq!(stage.look().0, FocusView::FocusTime);
    stage.must_show(&["Records", "By task"]);
    stage.press(&["shift+tab"]);
    assert_eq!(stage.look().0, FocusView::Everything);
    stage.press(&["enter"]);
    assert_eq!(stage.look().0, FocusView::FocusTime);
    stage.press(&["tab"]);
    assert_eq!(stage.look().0, FocusView::Timer);
    stage.press(&["tab", "escape"]);
    assert_eq!(stage.look().0, FocusView::Timer);
    stage.press(&["escape"]);
    assert!(stage.shows("Needs you"));
}

#[test]
fn an_old_message_does_not_hold_the_statistics_open() {
    let stage = Stage::working(Page::Review, (130, 44));
    stage.add("Call Olga");
    assert!(stage.ui.screen().with(|screen| screen.message.is_some()));
    stage.press(&["v"]);
    assert!(stage.ui.screen().with(|screen| screen.is_focused));
    stage.press(&["escape"]);
    assert!(!stage.ui.screen().with(|screen| screen.is_focused));
}

#[test]
fn a_habit_there_leads_to_its_own_page() {
    let stage = Stage::demo_of_today(Page::Cockpit, (130, 44));
    stage.open_statistics();
    let water = stage.saved().today.habits.into_iter().find(|habit| habit.title == "Water").unwrap();
    stage.click(&Hit::ShowOnGoals(RowId::Habit(water.reference)));
    assert_eq!((stage.page(), stage.selected_title().as_str()), (Page::Goals, "Water"));
}

#[test]
fn the_review_opens_the_statistics_of_its_week() {
    let stage = Stage::demo_of_today(Page::Review, (130, 44));
    let week = stage.saved().review.week;
    stage.press(&["v"]);
    assert_eq!(stage.look(), (FocusView::Everything, Period::Week, week));
    stage.press(&["escape"]);
    assert_eq!(stage.page(), Page::Review);
    stage.click(&Hit::Statistics(Period::Week, week));
    assert_eq!(stage.look(), (FocusView::Everything, Period::Week, week));
}

#[test]
fn without_any_data_it_says_so_in_one_calm_line() {
    for size in [(130, 44), (80, 24)] {
        let stage = Stage::working(Page::Cockpit, size);
        stage.open_statistics();
        stage.must_show(&["Nothing to count yet. Finished tasks, habits and Monk mode will be here"]);
        for _ in Period::ALL {
            stage.press(&["v"]);
            stage.must_show(&["Nothing to count yet"]);
        }
        assert!(!stage.shows("0/") && !stage.shows("0 tasks"), "{}", stage.app.text());
    }
}

#[test]
fn a_person_with_tasks_only_sees_no_empty_panels() {
    let stage = Stage::working(Page::Cockpit, (80, 24));
    stage.add("Call Olga");
    stage.press(&["space"]);
    stage.open_statistics();
    stage.must_show(&["1 task finished   None last week by this time", "Finished per day", "By list"]);
    assert!(
        !stage.shows("Habits") && stage.app.text().matches("Monk mode").count() == 1,
        "{}",
        stage.app.text()
    );
}

#[test]
fn a_small_window_still_answers_everything() {
    let stage = Stage::demo_of_today(Page::Cockpit, (80, 24));
    stage.open_statistics();
    stage.must_show(&[
        "finished",
        "Finished per day",
        "on time",
        "By list",
        "Habits, days kept",
        "Monk mode",
    ]);
    stage.must_show(&["Water", "Train"]);
    stage.press(&["v"]);
    stage.must_show(&["on time", "late", "1 no date"]);
    let below_the_top = |(at, line): &(usize, &str)| *at > 1 && line.contains("Monk mode");
    let focus = stage.app.text().lines().enumerate().find(below_the_top).unwrap().0;
    let text = stage.app.text();
    let days = text.lines().skip(focus).find(|line| line.trim_end().ends_with("28")).unwrap();
    assert!(days.contains("1   7   14  21  28"), "{days}");
    let is_inside = |line: &str| line.chars().skip(77).all(|letter| letter == ' ');
    assert!(text.lines().skip(focus).all(is_inside), "{text}");
    stage.click(&Hit::Statistics(Period::Week, date(2026, 12, 14)));
    assert_eq!(stage.look(), (FocusView::Everything, Period::Week, date(2026, 12, 14)));
}

#[test]
fn lists_tags_and_tasks_in_the_statistics_open_with_a_click() {
    let stage = Stage::demo_of_today(Page::Tasks, (130, 44));
    let work = Filter::List("work".to_owned());
    stage.open_statistics();
    stage.click(&Hit::ShowTasks(work.clone()));
    assert_eq!(stage.page(), Page::Tasks);
    assert_eq!(stage.ui.screen().with(|screen| screen.tasks.which.clone()), work);
    stage.open_statistics();
    stage.press(&["tab"]);
    let task = stage.hits().into_iter().find_map(|(_, hit)| match hit {
        Hit::ShowTask(task) => Some(task),
        _ => None,
    });
    let task = task.expect("a task to open");
    stage.click(&Hit::ShowTask(task.clone()));
    assert_eq!((stage.page(), stage.selected()), (Page::Tasks, RowId::Entry(task)));
    stage.open_statistics();
    stage.press(&["tab"]);
    let habit = stage.hits().into_iter().find(|(_, hit)| matches!(hit, Hit::ShowOnGoals(RowId::Habit(_))));
    stage.click(&habit.expect("a habit to open").1);
    assert_eq!(stage.page(), Page::Goals);
}

#[test]
fn the_range_and_the_words_over_the_records_are_buttons() {
    let stage = Stage::demo_of_today(Page::Tasks, (130, 44));
    stage.open_statistics();
    stage.press(&["tab"]);
    stage.click_text("a add");
    assert_eq!(stage.ui.capture_text(), "focus ");
    stage.press(&["escape", "escape"]);
    stage.open_statistics();
    stage.click_text("21 to 27 December");
    stage.app.type_text("2026-12-10");
    stage.press(&["enter"]);
    assert_eq!(stage.look().2, date(2026, 12, 10));
}

#[test]
fn a_list_in_the_statistics_opens_itself_and_not_another_with_the_same_name() {
    let list = |reference: &str, title: &str| {
        Change::set("list", reference, fields! { "title": title, "state": "active" })
    };
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(this_morning);
    let lists = vec![list("one", "Work"), list("two", "Work"), list("three", "Inbox")];
    store.commit(Author::Me, lists).unwrap();
    let task = |text: &str, list: &str| {
        let fields = fields! { "type": "task", "text": text, "list": list, "state": "open", "day": TODAY };
        Change::create("entry", fields)
    };
    store.commit(Author::Me, vec![task("Send it", "two"), task("Sort it", "three")]).unwrap();
    let stage = Stage::with(folder, store, (130, 44), Page::Tasks, false);
    for text in ["Send it", "Sort it"] {
        stage.select(stage.entry(text));
        stage.press(&["space"]);
    }
    stage.open_statistics();
    let opened: Vec<Filter> = stage
        .hits()
        .into_iter()
        .filter_map(|(_, hit)| if let Hit::ShowTasks(filter) = hit { Some(filter) } else { None })
        .collect();
    let list = |reference: &str| Filter::List(reference.to_owned());
    assert!(
        opened.contains(&list("two")) && opened.contains(&list("three")),
        "{opened:?}\n{}",
        stage.app.text()
    );
    assert!(!opened.contains(&list("one")) && !opened.contains(&Filter::Inbox), "{opened:?}");
}
