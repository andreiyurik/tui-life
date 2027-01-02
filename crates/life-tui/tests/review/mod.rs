use super::*;
use life_core::lifetime::Plan;
use life_core::review::CountedIn;
use life_tui::theme::Rgb;
use life_tui::weeks::{OnReview, Steps};

const BORN: Date = date(1994, 5, 27);
const DUE: Date = date(2026, 12, 21);

impl Stage {
    fn review(size: (u16, u16), born: Option<Date>) -> Self {
        let stage = Self::new(size.0, size.1, Page::Review, true);
        match born {
            Some(born) => {
                stage.add(&format!("born {born}"));
                stage.press(&["escape"]);
            }
            None => stage.commit(vec![Change::drop("setting", "born")]),
        }
        stage
    }

    fn week(&self) -> Date {
        self.ui.screen().with(|screen| screen.shown_week())
    }

    fn is_answering(&self) -> bool {
        self.ui.is_typing() && self.ui.screen().with(|screen| screen.review.answering.is_some())
    }

    fn born(&self) -> Option<Date> {
        Plan::of(&Store::open(self.folder.path(), "desktop").unwrap()).born
    }

    pub fn commit(&self, changes: Vec<Change>) {
        let mut store = Store::open(self.folder.path(), "phone").unwrap();
        store.commit(Author::Me, changes).unwrap();
        self.app.idle(Duration::from_secs(2));
    }
}

#[test]
fn without_a_birth_date_the_year_is_shown_and_b_asks_for_the_date() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::review(size, None);
        assert!(stage.shows("The weeks of 2026") && stage.shows("birth date"), "{}", stage.app.text());
        assert!(!stage.shows("Your life in weeks") && !stage.shows("lived"));
        stage.click(&Hit::OnReview(OnReview::BirthDate));
        stage.enter("31.05.1990");
        assert_eq!(stage.born(), Some(date(1990, 5, 31)));
        assert!(stage.footer().contains("Saved: your birth date is 31 May 1990"), "{}", stage.footer());
        assert!(!stage.ui.is_typing() && stage.shows("Your life in weeks"));
        assert!(stage.shows("easure of 80 years") && !stage.shows("ahead"));
        stage.press(&["u"]);
        assert!(stage.born().is_none() && stage.shows("The weeks of 2026"));
    }
}

#[test]
fn keys_walk_over_the_grid_of_a_life_by_weeks_and_years() {
    let stage = Stage::review((130, 40), Some(BORN));
    assert_eq!(stage.week(), DUE);
    stage.press(&["k", "k", "j"]);
    assert_eq!(stage.week(), date(2026, 12, 14));
    stage.press(&["j", "j", "l"]);
    assert_eq!(stage.week(), DUE);
    assert!(stage.shows("That week is still ahead"));
    stage.press(&["h"]);
    assert_eq!(stage.week().year(), 2025);
    assert!(stage.shows("Nothing was written that week"));
    assert!(!stage.shows("What went well?"));
    stage.press(&["l"]);
    assert!((stage.week() - DUE).get_days().abs() <= 7);
    stage.press(&["t"]);
    assert_eq!(stage.week(), DUE);
    for _ in 0..40 {
        stage.ui.perform(Act::Left);
    }
    assert_eq!(stage.week(), date(1994, 5, 23));
    stage.settle();
    assert!(stage.shows("week 1") && stage.shows("The weeks here begin on 23 May 1994"));
}

#[test]
fn without_a_birth_date_keys_follow_the_rows_of_the_year() {
    let stage = Stage::review((130, 40), None);
    stage.press(&["h", "h"]);
    assert_eq!(stage.week(), date(2026, 12, 7));
    stage.press(&["k"]);
    assert_eq!(stage.week(), date(2026, 9, 7));
    stage.press(&["l", "j", "l"]);
    assert_eq!(stage.week(), DUE);
    stage.app.type_text("gd");
    stage.enter("16 oct");
    assert_eq!(stage.week(), date(2026, 10, 12));
    assert_eq!(stage.ui.screen().with(|screen| screen.review.steps.get()), Steps::AlongTheYear);
}

#[test]
fn a_click_on_a_square_shows_its_week_and_a_second_one_opens_the_questions() {
    for (size, born) in [((130, 40), None), ((80, 24), None), ((130, 40), Some(BORN)), ((80, 24), Some(BORN))]
    {
        let stage = Stage::review(size, born);
        let is_other = |hit: &Hit| matches!(hit, Hit::Row(RowId::Review(week)) if *week < DUE);
        let hits: Vec<Hit> = stage.hits().into_iter().map(|(_, hit)| hit).filter(is_other).collect();
        let row = hits.last().unwrap().clone();
        stage.click(&row);
        assert_eq!(Hit::Row(RowId::Review(stage.week())), row);
        stage.click(&row);
        assert!(stage.is_answering(), "{size:?}");
    }
}

#[test]
fn the_time_on_goals_comes_from_focus_through_tasks_subtasks_and_habits() {
    let stage = Stage::demo(Page::Review);
    let effort = stage.saved().review.effort;
    assert_eq!(effort.counted_in, CountedIn::Minutes);
    assert_eq!(effort.goals_without, ["Weigh 78 kg", "Save 12 000 USD"]);
    assert!(stage.shows("on goals") && stage.shows("Waiting for time: Weigh"));
}

#[test]
fn without_focus_the_finished_tasks_are_counted_and_the_page_says_so() {
    let stage = Stage::empty(Page::Review);
    assert!(stage.shows("Time in Monk mode will be"));
    stage.commit(vec![
        Change::set(
            "goal",
            "run",
            fields! { "title": "Run 10 km", "measure": "run", "start": 0, "target": 10, "begin": DUE,
            "due": date(2027, 6, 1), "state": "active" },
        ),
        Change::create(
            "entry",
            fields! { "type": "task", "text": "Buy shoes", "state": "done", "day": DUE, "goal": "run" },
        ),
        Change::create("entry", fields! { "type": "task", "text": "Clean", "state": "done", "day": DUE }),
    ]);
    for text in ["1 task for goals", "Tasks done, no Monk mode", "Every goal had a task"] {
        assert!(stage.shows(text), "{text}\n{}", stage.app.text());
    }
}

#[test]
fn tab_and_clicks_choose_a_question_and_space_opens_it_there() {
    let stage = Stage::demo(Page::Review);
    stage.press(&["tab", "tab", "tab", "enter"]);
    assert!(stage.footer().contains("save, next question"), "{}", stage.footer());
    stage.enter("Sleep");
    assert_eq!(stage.saved().review.note.unwrap().focus.as_deref(), Some("Sleep"));
    stage.click(&Hit::OnReview(OnReview::Question(1)));
    assert!(!stage.ui.is_typing());
    stage.click(&Hit::OnReview(OnReview::Question(1)));
    stage.app.type_text("Fewer calls");
    stage.press(&["enter", "escape", "escape"]);
    assert_eq!(stage.saved().review.note.unwrap().change.as_deref(), Some("Fewer calls"));
    stage.click(&Hit::OnReview(OnReview::MakeTask));
    assert_eq!(stage.ui.capture_text(), "Sleep @mon");
    stage.press(&["enter"]);
    assert_eq!(stage.planned("Sleep"), Some(date(2026, 12, 28)));
}

#[test]
fn the_whole_review_takes_enter_and_answers_only() {
    let stage = Stage::review((80, 24), None);
    stage.press(&["enter"]);
    for answer in ["Trained", "Less news", "The launch"] {
        stage.enter(answer);
    }
    let note = stage.saved().review.note.unwrap();
    assert_eq!((note.week, note.change.as_deref()), (DUE, Some("Less news")));
    assert_eq!(stage.selected(), RowId::Review(DUE));
    assert!(stage.shows("Trained") && stage.footer().contains("Saved the review"));
    stage.app.type_text("dd");
    stage.settle();
    assert!(stage.saved().review.note.is_none() && stage.week() == DUE);
    stage.press(&["u"]);
    assert!(stage.saved().review.note.is_some() && stage.week() == DUE);
}

#[test]
fn everything_is_reached_at_80x24_by_keys_the_arrow_and_the_wheel() {
    let last = "The Martian";
    let stage = Stage::review((80, 24), None);
    assert!(!stage.shows(last));
    stage.press(&["shift+j", "shift+j", "shift+j", "shift+j", "shift+j", "shift+j"]);
    assert!(stage.shows(last), "{}", stage.app.text());
    for _ in 0..6 {
        stage.app.type_text("Л");
    }
    stage.settle();
    assert!(stage.shows("What went well?") && !stage.shows(last));
    let down = |hit: &Hit| matches!(hit, Hit::Turn(_, by) if *by > 0);
    while let Some((place, _)) = stage.hits().into_iter().find(|(_, hit)| down(hit)) {
        stage.app.click(place.0, place.1);
        stage.settle();
    }
    assert!(stage.shows(last));
}

#[test]
fn from_monday_the_running_week_is_now_and_the_page_opens_on_the_week_before() {
    for (size, born) in [((130, 40), None), ((80, 24), None), ((130, 40), Some(BORN)), ((80, 24), Some(BORN))]
    {
        let stage = Stage::review(size, born);
        stage.clock.set(date(2026, 12, 29).at(9, 0, 0, 0));
        stage.app.idle(Duration::from_secs(2));
        let running = date(2026, 12, 28);
        assert_eq!(stage.week(), DUE);
        assert!(stage.shows("21 to 27 December"));
        stage.click(&Hit::Row(RowId::Review(running)));
        assert_eq!(stage.week(), running, "{size:?}");
        assert!(stage.shows("28 December to 3 January") && !stage.shows("ahead"));
        stage.press(&["k", "h", "t"]);
        assert_eq!(stage.week(), running);
        stage.press(&["enter"]);
        stage.enter("A calm start");
        stage.press(&["escape"]);
        let note = stage.ui.screen().with(|screen| screen.data.review_of(running).note).unwrap();
        assert_eq!(note.went_well.as_deref(), Some("A calm start"));
        stage.press(&["escape", "l", "j"]);
        assert!(stage.shows("That week is still ahead"));
    }
}

#[test]
fn an_answer_is_typed_under_its_question_and_enter_keeps_it() {
    for size in [(130, 40), (80, 24), (60, 20), (200, 55), (40, 12)] {
        let stage = Stage::review(size, None);
        stage.press(&["enter"]);
        let long = "We finished the pricing page and the whole team was calm about the launch";
        stage.app.type_text(long);
        stage.settle();
        let text = stage.app.text();
        let row = |wanted: &str| text.lines().position(|line| line.contains(wanted));
        let question = row("What went well?").unwrap_or_else(|| panic!("{size:?}\n{text}"));
        assert_eq!(row("We finished the"), Some(question + 1), "{size:?}\n{text}");
        assert!(text.contains("21 to 27 December"), "{size:?}\n{text}");
        stage.press(&["enter"]);
        stage.app.type_text("Half of a thou");
        stage.press(&["escape"]);
        let note = stage.saved().review.note.unwrap();
        assert_eq!((note.went_well.as_deref(), note.change), (Some(long), None));
        stage.press(&["enter"]);
        assert!(stage.is_answering());
        stage.press(&["shift+tab", "ctrl+a"]);
        stage.press(&["escape", "u"]);
        assert!(stage.saved().review.note.is_none());
        let told = if size.0 < 60 { "Undone: the review" } else { "Undone: the review of 21 to 27" };
        assert!(stage.footer().contains(told), "{}", stage.footer());
    }
}

#[test]
fn a_click_elsewhere_keeps_the_answer_being_typed() {
    let stage = Stage::review((130, 40), None);
    stage.press(&["enter"]);
    stage.app.type_text("Slept well");
    stage.click(&Hit::OnReview(OnReview::Question(2)));
    assert!(!stage.ui.is_typing());
    assert_eq!(stage.saved().review.note.unwrap().went_well.as_deref(), Some("Slept well"));
}

#[test]
fn in_the_panel_j_and_k_step_over_the_questions_and_the_date_stays() {
    let stage = Stage::review((80, 24), Some(BORN));
    let question = || stage.ui.screen().with(|screen| screen.review.question);
    stage.press(&["tab", "j", "j"]);
    assert_eq!((question(), stage.week()), (Some(2), DUE));
    stage.press(&["k"]);
    assert_eq!(question(), Some(1));
    stage.press(&["escape"]);
    assert_eq!((question(), stage.page()), (None, Page::Review));
    stage.press(&["shift+j", "shift+j", "shift+j"]);
    assert!(stage.shows("21 to 27 December") && !stage.shows("What went well?"), "{}", stage.app.text());
    assert!(stage.footer().contains("J K scroll"), "{}", stage.footer());
    stage.press(&["k"]);
    assert!(stage.shows("14 to 20 December") && stage.shows("What went well?"), "{}", stage.app.text());
}

#[test]
fn all_three_questions_are_seen_at_once_in_usual_windows() {
    for size in [(130, 40), (80, 24), (200, 55), (300, 80)] {
        for born in [None, Some(BORN)] {
            let stage = Stage::review(size, born);
            for question in ["What went well?", "What will you change?", "What matters next week?"] {
                assert!(stage.shows(question), "{size:?} {question}\n{}", stage.app.text());
            }
            for words in ["time on goals", "other", "now"] {
                assert!(stage.shows(words), "{size:?} {words}\n{}", stage.app.text());
            }
        }
    }
}

#[test]
fn old_weeks_speak_of_the_past() {
    let stage = Stage::demo(Page::Review);
    stage.app.type_text("gd");
    stage.enter("2026-02-04");
    stage.commit(vec![Change::create(
        "entry",
        fields! { "type": "task", "text": "Old", "state": "dropped", "day": date(2026, 2, 4) },
    )]);
    stage.commit(vec![Change::create(
        "focus",
        fields! { "day": date(2026, 2, 4), "minutes": 5, "round": false },
    )]);
    for text in ["What did you want to change?", "No goals yet that week", "none"] {
        assert!(stage.shows(text), "{text}\n{}", stage.app.text());
    }
    assert!(!stage.shows("will be here"));
}

#[test]
fn a_goal_a_habit_and_a_page_open_and_esc_comes_back_to_the_week() {
    let stage = Stage::review((130, 40), None);
    stage.press(&["h"]);
    let week = stage.week();
    let is_link = |hit: &Hit| matches!(hit, Hit::OnReview(OnReview::Visit(..)));
    let mut links: Vec<Hit> = stage.hits().into_iter().map(|(_, hit)| hit).filter(is_link).collect();
    links.dedup();
    assert!(links.len() >= 9);
    for link in links {
        let Hit::OnReview(OnReview::Visit(page, id)) = &link else { unreachable!() };
        stage.click(&link);
        assert_eq!(stage.page(), *page);
        if let Some(id) = id {
            assert_eq!(stage.selected(), *id);
        }
        stage.press(&["escape"]);
        assert_eq!((stage.page(), stage.week()), (Page::Review, week), "{link:?}");
    }
}

#[test]
fn nothing_is_marked_or_painted_outside_at_odd_sizes() {
    for born in [None, Some(BORN), Some(date(1890, 1, 1)), Some(TODAY)] {
        let stage = Stage::review((130, 40), born.filter(|born| born.year() > 1900));
        if let Some(born) = born.filter(|born| born.year() <= 1900) {
            let old = date(1910, born.month(), born.day());
            stage.commit(vec![Change::create(
                "setting",
                fields! { "name": "born", "value": old.to_string() },
            )]);
        }
        for (width, height) in
            [(300, 80), (200, 55), (126, 41), (118, 30), (100, 9), (80, 24), (60, 20), (40, 12)]
        {
            stage.app.resize(width, height);
            stage.settle();
            let frame = stage.app.text();
            assert!(frame.contains("21 to 27"), "{width}x{height}\n{frame}");
            let marks_the_footer = stage.hits().into_iter().any(|((_, y), hit)| {
                y >= height - 2 && matches!(hit, Hit::Row(_) | Hit::OnReview(_) | Hit::Statistics(..))
            });
            assert!(!marks_the_footer, "{width}x{height}\n{frame}");
        }
    }
}

#[test]
fn every_text_is_readable_on_what_is_painted_behind_it_in_both_themes() {
    let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
    let rgb = |color: opentui::prelude::Color| Rgb(color.r, color.g, color.b);
    for palette in [Palette::default(), Palette::from_colors(light).unwrap()] {
        PALETTE.set(palette);
        for size in [(130, 40), (80, 24), (118, 30)] {
            for born in [None, Some(BORN)] {
                let stage = Stage::review(size, born);
                for keys in [&[][..], &["tab"], &["k"], &["h"]] {
                    stage.press(keys);
                    let frame = stage.app.render();
                    let cells =
                        (3..u32::from(size.1) - 1).flat_map(|y| (0..u32::from(size.0)).map(move |x| (x, y)));
                    for (x, y) in cells {
                        let cell = frame.cell(x, y).unwrap();
                        if cell.symbol.chars().any(char::is_alphanumeric) {
                            let contrast = rgb(cell.fg).contrast(rgb(cell.bg));
                            assert!(
                                contrast >= 4.5,
                                "{size:?} {keys:?} {x} {y} {contrast}\n{}",
                                stage.app.text()
                            );
                        }
                    }
                }
            }
        }
    }
    PALETTE.set(Palette::default());
}

#[test]
fn a_new_week_is_followed_when_the_review_stands_on_this_week() {
    let stage = Stage::demo(Page::Review);
    stage.clock.set(date(2027, 1, 1).at(9, 0, 0, 0));
    stage.app.idle(Duration::from_secs(2));
    assert_eq!(stage.week(), date(2026, 12, 28));
}
