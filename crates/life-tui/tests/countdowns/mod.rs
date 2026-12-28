use super::*;
use life_core::countdown::Countdown;
use life_tui::habits::Shelf;

fn ahead(days: i64) -> Date {
    TODAY.saturating_add(days.days())
}

impl Stage {
    fn with_countdowns(page: Page, lines: &[&str]) -> Self {
        let stage = Self::empty(Page::Goals);
        for line in lines {
            stage.add(line);
        }
        stage.ui.perform(Act::Go(page));
        stage.app.idle(Duration::from_secs(6));
        stage
    }

    fn countdown(&self, title: &str) -> Countdown {
        let countdowns = self.saved().countdowns;
        let mut all = countdowns.active.iter().chain(&countdowns.archived);
        all.find(|one| one.title == title).unwrap_or_else(|| panic!("no countdown {title}")).clone()
    }

    fn row(&self, title: &str) -> RowId {
        RowId::Countdown(self.countdown(title).reference)
    }
}

#[test]
fn a_countdown_is_added_by_typing_and_stands_on_the_goals_page() {
    let stage = Stage::with_countdowns(
        Page::Goals,
        &[
            "countdown Trip to Lisbon @2027-01-10",
            "birthday Anna 1996-12-28",
            "anniversary Together 2021-10-20",
            "since Quit smoking 2026-02-20",
        ],
    );
    for (title, when) in [
        ("Anna turns 30", "tomorrow"),
        ("Trip to Lisbon", "in 14 days"),
        ("Together, 6 years", "in 297 days"),
        ("Quit smoking", "310 days"),
    ] {
        let line = stage.line_with(&format!("◆  {title}"));
        assert!(line.contains(when), "{line}\n{}", stage.app.text());
    }
    stage.select(stage.row("Quit smoking"));
    assert!(stage.shows("10 months, since 20 February 2026"));
}

#[test]
fn a_person_without_countdowns_sees_nothing_of_them() {
    let stage = Stage::empty(Page::Cockpit);
    stage.add("habit Read");
    for page in [Page::Cockpit, Page::Goals, Page::Journal, Page::Calendar] {
        stage.ui.perform(Act::Go(page));
        stage.app.idle(Duration::from_secs(6));
        assert!(!stage.shows("ountdown") && !stage.shows("◆ day"), "{page:?}\n{}", stage.app.text());
    }
    stage.press(&["shift+s"]);
    assert!(!stage.ui.offered().contains(&"Countdowns".to_owned()));
}

#[test]
fn the_cockpit_shows_each_one_only_when_it_wants_to_be_seen() {
    let stage = Stage::with_countdowns(
        Page::Cockpit,
        &["countdown Trip to Lisbon @2027-02-10", "birthday Anna 1996-01-02", "birthday Boris 1990-05-01"],
    );
    let line = stage.line_with("Trip to Lisbon");
    assert!(line.contains("◆ Anna turns 31 in 6 days") && line.contains("◆ Trip to Lisbon in 45 days"));
    assert!(!stage.shows("Boris"));
    stage.select(stage.row("Trip to Lisbon"));
    stage.press(&["enter"]);
    assert_eq!((stage.page(), stage.selected_title().as_str()), (Page::Goals, "Trip to Lisbon"));
    stage.press(&["e", "tab", "tab", "tab", "tab"]);
    stage.app.type_text("7");
    stage.press(&["enter"]);
    assert_eq!(stage.countdown("Trip to Lisbon").show.to_string(), "7 days before");
    stage.press(&["1"]);
    assert!(!stage.shows("Trip to Lisbon"));
}

#[test]
fn a_pinned_one_is_first_and_only_one_is_pinned() {
    let stage = Stage::with_countdowns(
        Page::Goals,
        &["countdown Trip to Lisbon @2027-02-10", "birthday Boris 1990-05-01"],
    );
    stage.select(stage.row("Boris"));
    stage.press(&["!"]);
    assert!(stage.countdown("Boris").pinned);
    stage.press(&["1"]);
    assert!(stage.line_with("Trip to Lisbon").contains("★ Boris turns 37 in 125 days   ◆ Trip to Lisbon"));
    stage.select(stage.row("Trip to Lisbon"));
    stage.press(&["!"]);
    assert!(stage.countdown("Trip to Lisbon").pinned && !stage.countdown("Boris").pinned);
    stage.press(&["u"]);
    assert!(!stage.countdown("Trip to Lisbon").pinned && stage.countdown("Boris").pinned);
    stage.press(&["enter"]);
    assert_eq!(stage.selected(), stage.row("Trip to Lisbon"));
    stage.click(&Hit::Row(stage.row("Boris")));
    stage.click(&Hit::Act(Act::Star));
    assert!(!stage.countdown("Boris").pinned);
}

#[test]
fn a_countdown_is_archived_brought_back_and_removed() {
    let stage =
        Stage::with_countdowns(Page::Goals, &["countdown Exam @2027-02-10", "birthday Anna 1996-01-02"]);
    stage.select(stage.row("Exam"));
    stage.app.type_text("dd");
    stage.settle();
    assert_eq!(stage.ui.offered(), ["Archive it", "Remove it"]);
    stage.press(&["enter"]);
    assert_eq!(stage.saved().countdowns.archived.len(), 1);
    assert!(stage.shows("1 archived"));
    stage.click(&Hit::Row(RowId::Shelf(Shelf::Countdowns)));
    stage.click(&Hit::Row(stage.row("Exam")));
    stage.click(&Hit::Act(Act::Drop));
    assert_eq!(stage.ui.offered(), ["Bring it back", "Remove it"]);
    stage.press(&["enter"]);
    assert!(stage.saved().countdowns.archived.is_empty());
    stage.app.type_text("dd");
    stage.settle();
    stage.press(&["down", "enter"]);
    assert_eq!(stage.saved().countdowns.active.len(), 1);
    stage.press(&["u"]);
    assert_eq!(stage.saved().countdowns.active.len(), 2);
}

#[test]
fn it_stands_on_its_day_in_the_calendar_and_in_the_journal() {
    let stage = Stage::with_countdowns(
        Page::Calendar,
        &["birthday Anna 1996-12-28", "since Quit smoking 2025-12-28"],
    );
    assert!(stage.shows("Anna turns 30"), "{}", stage.app.text());
    let id = stage.row("Anna");
    stage.click(&Hit::Thing(id.clone(), ahead(1)));
    assert_eq!(stage.selected(), id);
    stage.press(&["enter"]);
    assert!(stage.ui.form_hint().is_some());
    stage.press(&["escape", "shift+s"]);
    assert!(stage.ui.offered().contains(&"Countdowns".to_owned()), "{:?}", stage.ui.offered());
    stage.app.type_text("countd");
    stage.press(&["enter", "escape"]);
    assert!(!stage.shows("Anna turns 30"), "{}", stage.app.text());
    stage.press(&["4", "l"]);
    assert_eq!(stage.shown_day(), ahead(1));
    assert!(
        stage.shows("◆  Anna turns 30") && stage.shows("◆  Quit smoking, 1 year"),
        "{}",
        stage.app.text()
    );
    stage.press(&["enter"]);
    assert_eq!(stage.page(), Page::Goals);
}

#[test]
fn a_birthday_on_the_last_day_of_february_works_in_every_year() {
    let stage = Stage::with_countdowns(Page::Goals, &["birthday Lea 02-29", "birthday Max 2000-02-29"]);
    assert!(stage.line_with("◆  Lea's birthday").contains("in 63 days"), "{}", stage.app.text());
    assert!(stage.line_with("◆  Max turns 27").contains("in 63 days"));
    stage.select(stage.row("Lea"));
    assert!(stage.shows("Sunday, 28 February 2027"), "{}", stage.app.text());
}

#[test]
fn today_tomorrow_and_a_day_that_has_passed_are_told_in_words() {
    let stage = Stage::with_countdowns(
        Page::Goals,
        &["countdown Move @today", "countdown Exam @tomorrow", "countdown Party @2026-12-20"],
    );
    assert!(stage.line_with("◆  Exam").contains("tomorrow"));
    assert!(stage.line_with("◇  Party").contains("7 days ago"), "{}", stage.app.text());
    stage.press(&["1"]);
    let line = stage.line_with("◆ Move today");
    assert!(line.contains("◆ Exam tomorrow") && !line.contains("Party"), "{line}");
}

#[test]
fn a_reminder_of_a_countdown_opens_and_can_be_moved() {
    let stage = Stage::with_countdowns(Page::Goals, &["countdown Exam @tomorrow remind 1d 13:00"]);
    at(&stage, 13, 0);
    assert!(stage.shows("♪ Reminder") && stage.shows("tomorrow"), "{}", stage.app.text());
    assert!(!stage.shows("Space  done"), "{}", stage.app.text());
    stage.press(&["2"]);
    assert!(stage.shows("Reminds you again at 13:15: Exam"), "{}", stage.app.text());
    at(&stage, 13, 15);
    assert!(stage.shows("♪ Reminder"));
}
