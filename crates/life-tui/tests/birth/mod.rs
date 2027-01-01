use super::mountains::{ODD_WINDOWS, WINDOWS, big};
use super::*;
use life_core::big_goal::{BigGoal, Question, SIGNS, State};
use life_core::views::GoalsView;
use life_tui::birth::OnBirth;
use life_tui::mountains::OnBigGoal;

const BOAT: &str = "Buy a boat";
const THE_WALK: Duration = Duration::from_secs(3);
const DRAFT: &str = "state/new-big-goal.json";

impl Stage {
    fn answer(&self, words: &[&str]) {
        for text in words {
            self.app.type_text(text);
            self.press(&["enter"]);
        }
    }

    fn at_the_birth(&self, what: OnBirth) {
        self.click(&Hit::OnBirth(what));
    }

    fn question(&self) -> Option<Question> {
        self.ui.screen().with(|screen| {
            let birth = screen.birth.as_ref().filter(|birth| birth.born.is_none())?;
            Some(birth.draft.at)
        })
    }

    fn is_at_the_end(&self) -> bool {
        self.ui.screen().with(|screen| screen.birth.as_ref().is_some_and(|birth| birth.born.is_some()))
    }

    fn sign_tried(&self) -> Option<&'static str> {
        self.ui.screen().with(|screen| screen.sign_picker.as_ref().map(|picker| picker.sign()))
    }

    fn only_goal(&self) -> BigGoal {
        let mut goals = self.saved().big_goals.all;
        assert_eq!(goals.len(), 1, "{}", self.app.text());
        goals.remove(0)
    }

    fn draft(&self) -> life_core::big_goal::Draft {
        life_core::big_goal::Draft::kept_in(&self.folder.path().join("state"))
    }

    fn has_a_draft(&self) -> bool {
        self.folder.path().join(DRAFT).exists()
    }

    fn opened_again(self) -> Self {
        let store = Store::open(self.folder.path(), "desktop").unwrap().with_clock(long_ago);
        let size = self.app.size();
        let Self { folder, .. } = self;
        Self::with(folder, store, size, Page::Goals, false)
    }
}

fn sail(size: (u16, u16)) -> Stage {
    Stage::with_big_goals(size, vec![big("sail", "Sail", fields! {})])
}

#[test]
fn req_birth_010_six_answers_make_a_goal_its_words_and_its_first_task() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.answer(&[
        BOAT,
        "summer 2029",
        "60000 usd",
        "Wind and silence",
        "Lost evenings",
        "Visit the harbour",
    ]);
    let goal = stage.only_goal();
    assert_eq!((goal.title.as_str(), goal.state), (BOAT, State::Active));
    assert_eq!((goal.target, goal.unit.as_str()), (Some(60000.0), "USD"));
    assert_eq!(goal.by.map(|day| day.year()), Some(2029));
    assert_eq!(goal.why.as_deref(), Some("Wind and silence"));
    assert_eq!(goal.obstacle.as_deref(), Some("Lost evenings"));
    let saved = stage.saved();
    let step = saved.tasks.open.iter().find(|task| task.text == "Visit the harbour").unwrap();
    assert_eq!(saved.big_goals.of_task(step).unwrap().title, BOAT);
    assert!(stage.is_at_the_end() && !stage.has_a_draft());
}

#[test]
fn req_birth_011_the_goal_its_tie_and_its_first_step_are_one_undo() {
    let stage = Stage::demo(Page::Projects);
    stage.wait_for_files();
    let before = stage.saved();
    stage.press(&["b"]);
    let offered = stage.ui.offered();
    let new = offered.iter().position(|name| name.contains("new")).expect("a new goal is offered");
    stage.press(&vec!["down"; new]);
    stage.press(&["enter"]);
    assert_eq!(stage.question(), Some(Question::What), "{offered:?}\n{}", stage.app.text());
    stage.answer(&[BOAT, "", "", "", "", "Visit the harbour"]);
    let list = |saved: &Snapshot| {
        let goal = saved.big_goals.all.iter().find(|goal| goal.title == BOAT)?;
        Some(goal.reference.clone())
    };
    assert!(list(&stage.saved()).is_some(), "{}", stage.app.text());
    stage.app.idle(THE_WALK);
    stage.press(&["u"]);
    let after = stage.saved();
    assert_eq!((after.big_goals.all, after.tasks.open), (before.big_goals.all, before.tasks.open));
}

#[test]
fn req_birth_012_what_the_name_says_is_not_asked_again() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.answer(&["Save 60000 usd by 2030"]);
    assert_eq!(stage.question(), Some(Question::Why), "{}", stage.app.text());
    stage.press(&["ctrl+s"]);
    let goal = stage.only_goal();
    assert_eq!((goal.target, goal.by.map(|day| day.year())), (Some(60000.0), Some(2030)));
}

#[test]
fn req_birth_013_no_day_is_preselected_and_a_choice_is_the_last_day_of_its_month() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.answer(&[BOAT, ""]);
    stage.press(&["ctrl+s"]);
    assert_eq!(stage.only_goal().by, None);
    stage.app.idle(THE_WALK);
    stage.press(&["u", "O"]);
    stage.answer(&[BOAT]);
    stage.press(&["right", "right", "left", "enter", "ctrl+s"]);
    let by = stage.only_goal().by.expect("a day");
    assert_eq!((by.year(), by.month(), by), (TODAY.year() + 1, TODAY.month(), by.last_of_month()));
}

#[test]
fn req_birth_014_no_letter_is_a_command_while_typing() {
    for words in ["quit u O jj dd ? z v 1234", "йцу Щ г о вв я м"] {
        let stage = Stage::empty(Page::Goals);
        stage.press(&["O"]);
        stage.app.type_text(words);
        stage.settle();
        let kept = stage.ui.screen().with(|screen| {
            screen.birth.as_ref().map(|birth| birth.draft.answer_to(Question::What).to_owned())
        });
        assert_eq!(kept.as_deref(), Some(words));
        assert!(stage.saved().big_goals.all.is_empty());
    }
}

#[test]
fn req_birth_015_words_stay_after_escape_and_after_a_restart() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.answer(&[BOAT, "2029", ""]);
    stage.app.type_text("Wind and sil");
    stage.press(&["escape"]);
    assert!(!stage.ui.is_typing() && stage.has_a_draft());
    assert!(stage.saved().big_goals.all.is_empty());
    let stage = stage.opened_again();
    stage.press(&["O"]);
    assert_eq!(stage.question(), Some(Question::Why));
    assert!(stage.shows("Wind and sil"), "{}", stage.app.text());
    stage.app.type_text("ence");
    stage.press(&["ctrl+s"]);
    let goal = stage.only_goal();
    assert_eq!((goal.title.as_str(), goal.why.as_deref()), (BOAT, Some("Wind and silence")));
    assert!(!stage.has_a_draft());
}

#[test]
fn req_birth_016_a_name_that_is_cleared_forgets_the_draft() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.app.type_text(BOAT);
    stage.press(&["escape"]);
    assert!(stage.has_a_draft());
    stage.press(&["O", "ctrl+u", "escape"]);
    assert!(!stage.has_a_draft() && !stage.ui.is_typing());
}

#[test]
fn req_birth_017_a_whole_goal_is_made_by_mouse_after_its_name() {
    for size in WINDOWS {
        let stage = sail(size);
        stage.press(&["O"]);
        stage.app.type_text(BOAT);
        stage.settle();
        stage.at_the_birth(OnBirth::GoOn);
        stage.at_the_birth(OnBirth::Choice(1));
        stage.at_the_birth(OnBirth::GoOn);
        assert_eq!(stage.question(), Some(Question::DoneWhen), "{size:?}\n{}", stage.app.text());
        stage.at_the_birth(OnBirth::Back);
        stage.at_the_birth(OnBirth::Question(Question::What));
        stage.app.type_text("!");
        stage.settle();
        stage.at_the_birth(OnBirth::SaveNow);
        assert!(stage.big("Buy a boat!").by.is_some(), "{size:?}\n{}", stage.app.text());
        stage.app.idle(THE_WALK);
        stage.at_the_birth(OnBirth::ToTheMountains);
        assert_eq!((stage.is_at_the_end(), stage.goals_view()), (false, GoalsView::Mountains));
        assert_eq!(stage.selected_title(), "Buy a boat!");
    }
}

#[test]
fn req_birth_018_later_and_another_page_keep_the_words() {
    let leave: [fn(&Stage); 2] =
        [|stage| stage.at_the_birth(OnBirth::Later), |stage| stage.click(&Hit::Page(Page::Tasks))];
    for leave in leave {
        let stage = sail((130, 40));
        stage.press(&["O"]);
        stage.app.type_text(BOAT);
        stage.settle();
        leave(&stage);
        assert!(stage.has_a_draft() && !stage.ui.is_typing(), "{}", stage.app.text());
    }
}

#[test]
fn req_birth_019_an_unclear_day_is_told_at_its_question_also_when_saving_now() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.answer(&[BOAT, "someday maybe"]);
    assert_eq!(stage.question(), Some(Question::ByWhen));
    stage.press(&["ctrl+s"]);
    assert_eq!(stage.question(), Some(Question::ByWhen));
    assert!(stage.shows("someday maybe") && stage.saved().big_goals.all.is_empty(), "{}", stage.app.text());
}

#[test]
fn req_birth_020_a_name_is_needed_and_said_in_words() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O", "enter"]);
    assert_eq!(stage.question(), Some(Question::What));
    assert!(stage.shows("A name with a letter"), "{}", stage.app.text());
}

#[test]
fn req_birth_021_saving_and_choosing_work_on_a_russian_layout() {
    let stage = Stage::empty(Page::Goals);
    stage.app.feed("Щ".as_bytes());
    stage.settle();
    stage.app.type_text("Купить дом");
    stage.press(&["down"]);
    let before = stage.sign_tried();
    stage.app.feed("д".as_bytes());
    stage.settle();
    assert!(before.is_some() && stage.sign_tried() != before);
    stage.press(&["enter", "ctrl+ы"]);
    assert_eq!(stage.only_goal().title, "Купить дом", "{}", stage.app.text());
}

#[test]
fn req_birth_022_each_answer_changes_the_picture_while_it_is_typed() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    for (question, text) in [
        (Question::What, BOAT),
        (Question::ByWhen, "2029"),
        (Question::DoneWhen, "60000 usd"),
        (Question::Why, "Silence"),
        (Question::InTheWay, "Evenings"),
        (Question::FirstStep, "Harbour"),
    ] {
        assert_eq!(stage.question(), Some(question));
        let picture = |stage: &Stage| {
            let drawn = stage.app.render();
            let places = (3..28).flat_map(|row| (0..130).map(move |column| (column, row)));
            places.map(|(column, row)| format!("{:?}", drawn.cell(column, row))).collect::<Vec<_>>()
        };
        let before = picture(&stage);
        stage.app.type_text(text);
        stage.app.idle(Duration::from_secs(1));
        assert!(picture(&stage) != before, "{question:?} changes nothing");
        if question != Question::FirstStep {
            stage.press(&["enter"]);
        }
    }
}

#[test]
fn req_birth_023_nothing_is_drawn_while_nothing_moves() {
    let stage = Stage::empty(Page::Goals);
    stage.app.idle(Duration::from_secs(12));
    let is_still = |stage: &Stage| stage.app.idle(Duration::from_secs(5)).frames;
    assert_eq!(is_still(&stage), 0, "the empty page");
    stage.press(&["O"]);
    stage.answer(&[BOAT, "", "", "", ""]);
    stage.app.type_text("Harbour");
    stage.app.idle(THE_WALK);
    assert_eq!(is_still(&stage), 0, "a question");
    stage.press(&["enter"]);
    stage.app.idle(Duration::from_secs(12));
    assert!(stage.is_at_the_end());
    assert_eq!(is_still(&stage), 0, "the end");
}

#[test]
fn req_birth_024_calm_motion_shows_the_last_picture_at_once() {
    let stage = Stage::empty(Page::Goals);
    stage.ui.screen().update(|screen| screen.tasks.views.move_calmly(true));
    stage.press(&["O"]);
    stage.answer(&[BOAT, "", "", "", ""]);
    stage.app.type_text("Harbour");
    stage.app.press("enter");
    let is_moving =
        stage.ui.screen().with(|screen| screen.birth.as_ref().is_some_and(|birth| birth.is_moving()));
    assert!(stage.is_at_the_end() && !is_moving);
}

#[test]
fn req_birth_025_a_key_during_the_walk_only_ends_it() {
    for key in ["u", "enter", "o", "d"] {
        let stage = Stage::empty(Page::Goals);
        stage.press(&["O"]);
        stage.answer(&[BOAT, "", "", "", "", "Harbour"]);
        stage.app.press(key);
        assert!(stage.is_at_the_end() && stage.saved().big_goals.all.len() == 1, "{key}");
        stage.press(&["enter"]);
        assert!(!stage.is_at_the_end(), "{key}");
    }
}

#[test]
fn req_birth_026_why_does_not_stay_in_the_sky_after_the_end() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.answer(&[BOAT, "", "", "Wind and silence"]);
    assert!(stage.shows("“Wind and silence”"), "{}", stage.app.text());
    stage.press(&["ctrl+s"]);
    stage.app.idle(THE_WALK);
    stage.press(&["enter"]);
    assert!(!stage.is_at_the_end() && !stage.shows("“Wind and silence”"), "{}", stage.app.text());
}

#[test]
fn req_birth_027_every_window_shows_its_question_or_stays_whole() {
    for size in WINDOWS.into_iter().chain(ODD_WINDOWS) {
        let stage = sail(size);
        stage.press(&["O"]);
        stage.answer(&[BOAT, "2029", "60000 usd", "Silence", "Evenings"]);
        if WINDOWS.contains(&size) {
            assert!(
                stage.shows("smallest first step") && stage.shows("Later"),
                "{size:?}\n{}",
                stage.app.text()
            );
        }
        stage.app.type_text("Harbour");
        stage.press(&["enter"]);
        stage.app.idle(THE_WALK);
        if WINDOWS.contains(&size) {
            assert!(stage.shows("Now in Tasks: Harbour"), "{size:?}\n{}", stage.app.text());
        }
        stage.press(&["enter"]);
        assert_eq!(stage.selected_title(), BOAT, "{size:?}");
    }
}

#[test]
fn req_birth_028_an_empty_page_asks_and_leads_to_small_goals_too() {
    for size in WINDOWS {
        let stage = Stage::new(size.0, size.1, Page::Goals, false);
        assert!(stage.shows("What do you want in the years ahead?"), "{size:?}\n{}", stage.app.text());
        stage.click(&Hit::Key(Act::NextView));
        assert_eq!(stage.goals_view(), GoalsView::Goals, "{size:?}");
    }
}

#[test]
fn req_sign_010_every_sign_can_be_seen_and_clicked_in_every_window() {
    for size in WINDOWS {
        let stage = sail(size);
        for (at, sign) in SIGNS.iter().enumerate() {
            stage.click(&Hit::OnBigGoal(OnBigGoal::OnSign, "sail".to_owned()));
            for _ in 0..SIGNS.len() {
                stage.app.press("left");
            }
            for _ in 0..at {
                stage.app.press("right");
            }
            stage.settle();
            assert_eq!(stage.sign_tried(), Some(*sign), "{size:?}\n{}", stage.app.text());
            stage.click(&Hit::Sign(at));
            assert_eq!((stage.sign_tried(), stage.only_goal().sign.as_str()), (None, *sign), "{size:?}");
        }
    }
}

#[test]
fn req_sign_011_a_sign_is_undone_and_escape_changes_nothing() {
    let stage = sail((130, 40));
    let before = stage.only_goal().sign;
    let on_the_sign = Hit::OnBigGoal(OnBigGoal::OnSign, "sail".to_owned());
    stage.click(&on_the_sign);
    stage.press(&["right", "escape"]);
    assert_eq!(stage.only_goal().sign, before);
    stage.click(&on_the_sign);
    stage.press(&["right", "enter"]);
    assert_ne!(stage.only_goal().sign, before);
    stage.press(&["u"]);
    assert_eq!(stage.only_goal().sign, before);
}

#[test]
fn req_sign_012_enter_in_the_form_shows_the_signs_and_saves_with_the_form() {
    let stage = sail((130, 40));
    let before = stage.only_goal().sign;
    stage.press(&["i"]);
    for _ in 0..20 {
        if stage.ui.form_hint().is_some_and(|hint| hint.contains("Enter shows")) {
            break;
        }
        stage.press(&["down"]);
    }
    stage.press(&["enter"]);
    assert!(stage.sign_tried().is_some(), "{}", stage.app.text());
    stage.press(&["right", "enter"]);
    assert!(stage.sign_tried().is_none() && stage.ui.is_typing());
    assert_eq!(stage.only_goal().sign, before);
    stage.press(&["enter"]);
    assert_ne!(stage.only_goal().sign, before, "{}", stage.app.text());
}

#[test]
fn req_sign_013_the_sign_picked_while_creating_is_the_sign_of_the_goal() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.app.type_text(BOAT);
    stage.press(&["down", "right"]);
    let sign = stage.sign_tried().unwrap();
    stage.press(&["enter", "ctrl+s"]);
    assert_eq!(stage.only_goal().sign, sign);
}

fn first_step(typed: &str) -> Stage {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.answer(&[BOAT, "", "", "", "", typed]);
    stage
}

#[test]
fn req_birth_034_a_first_step_is_saved_as_typed_and_the_end_tells_what_was_saved() {
    for (typed, told) in [
        ("#errands", "#errands"),
        ("Buy glue ~errands", "Buy glue ~errands"),
        ("Buy glue #errands", "Buy glue"),
        ("Call  Anna @2027-02-01", "Call Anna"),
    ] {
        let stage = first_step(typed);
        stage.app.idle(THE_WALK);
        let saved = stage.saved();
        let goal = stage.only_goal();
        let step = saved.tasks.open.iter().find(|task| task.text == told).expect(typed);
        assert_eq!(saved.big_goals.leads.of_task(step), Some(goal.reference.as_str()), "{typed}");
        let line = stage.line_with("Now in Tasks: ");
        assert_eq!(line.trim().trim_start_matches("Now in Tasks: "), told, "{typed}");
    }
}

#[test]
fn req_birth_035_a_step_that_is_only_a_day_is_refused_and_the_words_stay() {
    let stage = first_step("@fri");
    assert_eq!(stage.question(), Some(Question::FirstStep), "{}", stage.app.text());
    assert!(stage.shows("Say what you will do first") && stage.shows("@fri"));
    assert!(stage.saved().big_goals.all.is_empty() && stage.has_a_draft());
    stage.press(&["shift+tab", "ctrl+s"]);
    assert_eq!(stage.question(), Some(Question::FirstStep));
}

#[test]
fn req_birth_036_not_sure_removes_the_day_that_the_name_gave() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.answer(&["Ride Japan by 2030"]);
    stage.press(&["shift+tab", "right", "right", "right", "right", "ctrl+s"]);
    assert_eq!(stage.only_goal().by, None, "{}", stage.app.text());
}

#[test]
fn req_birth_037_a_project_of_another_goal_stays_with_it() {
    let tied = life_core::big_goal::Tied::List("boat");
    let project = Change::set("list", "boat", fields! { "title": "Boat", "state": "active" });
    let changes =
        vec![big("sea", "Sail the world", fields! {}), project, life_core::big_goal::tie(tied, "sea")];
    let stage = Stage::with_big_goals((130, 40), changes);
    stage.press(&["O"]);
    stage.answer(&["Boat", "", "", "", "", "Paint it"]);
    assert_eq!(stage.big("Sail the world").lists, ["boat"]);
    assert_eq!(stage.big("Boat").lists, ["boat-2"]);
}

#[test]
fn req_birth_038_the_draft_keeps_its_project_and_an_older_one_names_the_new_project() {
    let stage = Stage::demo(Page::Projects);
    stage.wait_for_files();
    let project = || stage.ui.screen().with(|screen| screen.project().unwrap().clone());
    let start = || {
        stage.press(&["b"]);
        let new = stage.ui.offered().iter().position(|name| name.contains("new")).unwrap();
        stage.press(&vec!["down"; new]);
        stage.press(&["enter"]);
    };
    let first = project();
    start();
    assert!(stage.shows(&format!("{} leads there", first.title)), "{}", stage.app.text());
    stage.app.type_text("Harvest");
    stage.press(&["escape", "5", "O"]);
    assert_eq!(stage.draft().tied, Some(format!("list/{}", first.list)));
    assert!(stage.shows(&format!("{} leads there", first.title)), "{}", stage.app.text());
    stage.press(&["escape", "0"]);
    let other = stage.ui.screen().with(|screen| {
        let mut all = screen.data.projects.all.iter().map(|project| project.list.clone());
        all.find(|list| *list != first.list).unwrap()
    });
    stage.select(RowId::Project(other));
    let second = project();
    assert_ne!(first.list, second.list);
    start();
    assert!(stage.shows("Harvest") && stage.shows(&format!("{} leads there", second.title)));
    stage.press(&["ctrl+s"]);
    assert_eq!(stage.big("Harvest").lists, [second.list]);
}

#[test]
fn req_birth_039_a_kept_draft_is_named_on_every_page_of_goals_and_can_be_cleared() {
    for size in WINDOWS {
        for has_goals in [true, false] {
            let stage = if has_goals { sail(size) } else { Stage::new(size.0, size.1, Page::Goals, false) };
            let empty = "Your first big goal";
            stage.press(&["O"]);
            stage.answer(&[BOAT]);
            stage.press(&["escape"]);
            stage.app.idle(Duration::from_secs(12));
            assert!(
                stage.shows("Go on with Buy a boat") && !stage.shows(empty),
                "{size:?}\n{}",
                stage.app.text()
            );
            let stage = stage.opened_again();
            assert!(stage.shows("Go on with Buy a boat"), "{size:?}\n{}", stage.app.text());
            stage.click(&Hit::Key(Act::Fill));
            assert!(!stage.has_a_draft() && !stage.shows("Go on with"), "{size:?}\n{}", stage.app.text());
            stage.press(&["X"]);
            assert_eq!(stage.draft().at, Question::ByWhen, "X brings it back");
            stage.app.feed("Ч".as_bytes());
            stage.settle();
            assert!(!stage.has_a_draft());
            assert_eq!(stage.saved().big_goals.all.len(), usize::from(has_goals));
        }
    }
}

#[test]
fn req_birth_040_tab_never_saves() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.app.type_text(BOAT);
    stage.press(&["tab"; 12]);
    assert_eq!(stage.question(), Some(Question::FirstStep));
    assert!(stage.saved().big_goals.all.is_empty());
    stage.press(&["enter"]);
    assert_eq!(stage.only_goal().title, BOAT);
}

#[test]
fn req_birth_041_at_the_end_only_the_named_keys_work() {
    let end = || {
        let stage = first_step("Harbour");
        stage.app.idle(Duration::from_secs(12));
        stage
    };
    let stage = end();
    let (saved, shown) = (stage.saved(), stage.app.text());
    let keys = [
        "i",
        "l",
        "m",
        "a",
        "O",
        "d",
        "d",
        "space",
        "tab",
        "1",
        "0",
        "?",
        "/",
        "q",
        "s",
        "z",
        "v",
        "w",
        "down",
        "c",
        "D",
        "X",
        "b",
        "backspace",
        "ctrl+r",
    ];
    stage.press(&keys);
    stage.app.paste("Film the area");
    stage.settle();
    assert_eq!(stage.app.text(), shown);
    assert_eq!(stage.saved(), saved);
    for (key, is_done) in [
        ("enter", (|stage| !stage.ui.is_typing()) as fn(&Stage) -> bool),
        ("escape", |stage| !stage.ui.is_typing()),
        ("u", |stage| stage.saved().big_goals.all.is_empty()),
        ("г", |stage| stage.saved().big_goals.all.is_empty()),
        ("o", |stage| stage.ui.is_typing()),
        ("A", |stage| stage.ui.is_typing()),
        ("Ф", |stage| stage.ui.is_typing()),
    ] {
        let stage = end();
        if key.is_ascii() {
            stage.press(&[key]);
        } else {
            stage.app.feed(key.as_bytes());
            stage.settle();
        }
        assert!(!stage.is_at_the_end() && is_done(&stage), "{key}\n{}", stage.app.text());
    }
}

#[test]
fn req_birth_042_keys_stay_beside_their_buttons_in_a_small_window() {
    let stage = sail((60, 20));
    stage.press(&["O"]);
    stage.answer(&[BOAT]);
    for question in [Question::ByWhen, Question::DoneWhen, Question::Why, Question::InTheWay] {
        assert_eq!(stage.question(), Some(question));
        for typed in ["", "2029"] {
            stage.app.type_text(typed);
            stage.settle();
            let buttons = stage.line_with("Back");
            for key in ["Enter", "Tab", "Ctrl+S", "Esc"] {
                assert!(buttons.contains(key), "{key} in {buttons}");
            }
        }
        stage.press(&["enter"]);
    }
}

#[test]
fn req_birth_043_a_skipped_question_has_a_quiet_mark_and_can_be_visited() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.answer(&[BOAT, "", "", "Silence"]);
    let trail = stage.line_with("By when");
    for mark in ["✓ What", "· By when", "· Done when", "✓ Why", "● In the way", "○ First step"] {
        assert!(trail.contains(mark), "{mark} in {trail}");
    }
    stage.at_the_birth(OnBirth::Question(Question::ByWhen));
    assert_eq!(stage.question(), Some(Question::ByWhen));
}

#[test]
fn req_sign_014_a_small_window_tells_how_many_signs_are_hidden() {
    let stage = sail((60, 20));
    stage.click(&Hit::OnBigGoal(OnBigGoal::OnSign, "sail".to_owned()));
    assert!(stage.shows("↓ ") && stage.shows("Esc"), "{}", stage.app.text());
    stage.press(&["down"; 12]);
    stage.press(&["right"; 6]);
    assert!(stage.shows("↑ ") && !stage.shows("↓ "), "{}", stage.app.text());
    let stage = sail((130, 40));
    stage.click(&Hit::OnBigGoal(OnBigGoal::OnSign, "sail".to_owned()));
    assert!(!stage.shows(" more"), "{}", stage.app.text());
}

#[test]
fn no_key_of_the_window_of_the_assistant_reaches_the_signs_under_it() {
    let stage = sail((130, 40));
    stage.click(&Hit::OnBigGoal(OnBigGoal::OnSign, "sail".to_owned()));
    let before = stage.sign_tried();
    assert!(before.is_some());
    stage.press(&["ctrl+l"]);
    for letter in (' '..='~').chain(['я']) {
        stage.app.type_text(&letter.to_string());
        assert_eq!(stage.ui.asked_text(), letter.to_string());
        stage.app.press("backspace");
    }
    for key in ["enter", "left", "right", "shift+tab"] {
        stage.app.press(key);
    }
    assert_eq!(stage.ui.asked_text(), "");
    assert_eq!(stage.sign_tried(), before);
    stage.press(&["ctrl+l", "right"]);
    assert_ne!(stage.sign_tried(), before);
}
