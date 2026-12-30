use super::*;
use life_core::big_goal::{BigGoal, State};
use life_core::project::Stage as ProjectStage;
use life_core::views::GoalsView;
use life_tui::mountains::OnBigGoal;

const HOUSE: &str = "Buy a house";
const PRODUCT: &str = "Live from my own product";
const TUBE: &str = "100 000 on YouTube";
const JAPAN: &str = "Ride across all Japan";
const WINDOWS: [(u16, u16); 5] = [(60, 20), (80, 24), (100, 30), (130, 40), (200, 55)];
const ODD_WINDOWS: [(u16, u16); 7] = [(24, 8), (40, 12), (60, 16), (100, 9), (118, 30), (91, 18), (300, 80)];
const THE_SHOW: Duration = Duration::from_secs(8);

fn big(reference: &str, title: &str, more: life_core::Fields) -> Change {
    let mut fields = fields! { "title": title, "state": "active", "begin": "2026-12-01", "order": reference };
    fields.extend(more);
    Change::set("big_goal", reference, fields)
}

fn milestone(reference: &str, big_goal: &str, title: &str) -> Change {
    let fields = fields! { "big_goal": big_goal, "title": title, "state": "open", "order": reference };
    Change::set("milestone", reference, fields)
}

impl Stage {
    fn mountains(size: (u16, u16)) -> Self {
        Self::new(size.0, size.1, Page::Goals, true)
    }

    fn with_big_goals(size: (u16, u16), changes: Vec<Change>) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        store.commit(Author::Me, changes).unwrap();
        Self::with(folder, store, size, Page::Goals, false)
    }

    fn big(&self, title: &str) -> BigGoal {
        self.saved().big_goals.all.into_iter().find(|goal| goal.title == title).unwrap()
    }

    fn is_celebrating(&self) -> bool {
        self.ui.screen().with(|screen| screen.mountains.victory.is_some())
    }

    fn choose_mountain(&self, title: &str) {
        self.select(RowId::BigGoal(self.big(title).reference));
    }

    fn goals_view(&self) -> GoalsView {
        self.ui.screen().with(|screen| screen.goals_view())
    }
}

#[test]
fn goals_without_a_big_goal_look_as_before() {
    let stage = Stage::with_big_goals(
        (130, 40),
        vec![Change::create("list", fields! { "title": "Old", "state": "active" })],
    );
    assert_eq!(stage.goals_view(), GoalsView::Goals);
    assert!(stage.shows("Your first goal"), "{}", stage.app.text());
}

#[test]
fn v_turns_between_mountains_and_goals_and_is_remembered() {
    let stage = Stage::mountains((130, 40));
    assert!(stage.shows(HOUSE) && stage.shows("What leads there"), "{}", stage.app.text());
    stage.press(&["v"]);
    assert_eq!(stage.selected_title(), "Launch the product");
    let store = Store::open(stage.folder.path(), "desktop").unwrap().with_clock(long_ago);
    let stage = Stage::with(stage.folder, store, (130, 40), Page::Goals, false);
    assert_eq!(stage.goals_view(), GoalsView::Goals);
    stage.press(&["v"]);
    assert_eq!(stage.goals_view(), GoalsView::Mountains);
}

#[test]
fn every_key_of_the_mountains_works_on_a_russian_layout() {
    let after = |before: &str, keys: &str| {
        let stage = Stage::mountains((130, 40));
        stage.app.feed(before.as_bytes());
        stage.settle();
        let untouched = stage.app.text();
        stage.app.feed(keys.as_bytes());
        stage.app.idle(Duration::from_secs(1));
        (untouched, stage.app.text())
    };
    for (before, english, russian) in [
        ("", "l", "д"),
        ("l", "h", "р"),
        ("", "j", "о"),
        ("jj", "k", "л"),
        ("", "G", "П"),
        ("G", "gg", "пп"),
        ("ll", " ", " "),
        ("", "oCall Anna\r", "щCall Anna\r"),
        ("", "ACall Anna\r", "ФCall Anna\r"),
        ("", "O", "Щ"),
        ("", "b", "и"),
        ("", "w", "ц"),
        ("", "D", "В"),
        ("D", "z", "я"),
        ("", "J", "О"),
        ("l", "K", "Л"),
        ("", "gl", "пд"),
        ("ll", "gx", "пч"),
        ("", "dd", "вв"),
        ("dd", "u", "г"),
        ("", "v", "м"),
        ("", "i", "ш"),
        ("", "?", ","),
    ] {
        let ((untouched, expected), (_, shown)) = (after(before, english), after(before, russian));
        assert!(expected != untouched, "{english} does nothing");
        assert!(shown == expected, "{russian} is not {english}\n{shown}\n{expected}");
    }
}

#[test]
fn a_goal_is_made_with_a_name_and_three_empty_enters() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.app.type_text("Buy a boat");
    stage.press(&["enter", "enter", "enter", "enter"]);
    let goal = stage.big("Buy a boat");
    assert_eq!((goal.state, goal.by, goal.why), (State::Active, None, None));
    assert_eq!(stage.goals_view(), GoalsView::Mountains);
    assert!(stage.shows("Buy a boat is in front of you"), "{}", stage.app.text());
    stage.press(&["u"]);
    assert!(stage.saved().big_goals.all.is_empty());
}

#[test]
fn b_and_a_digit_tie_a_project_and_u_unties_it() {
    let stage = Stage::demo(Page::Projects);
    stage.wait_for_files();
    let list = stage.ui.screen().with(|screen| screen.project().unwrap().list.clone());
    let leads = |stage: &Stage| {
        let saved = stage.saved();
        let goal = saved.big_goals.of_tied(life_core::big_goal::Tied::List(&list));
        goal.map(|goal| goal.title.clone())
    };
    let before = leads(&stage);
    stage.press(&["b"]);
    stage.press(&["2"]);
    assert_eq!(leads(&stage).as_deref(), Some(HOUSE), "{}", stage.app.text());
    stage.press(&["u"]);
    assert_eq!(leads(&stage), before);
}

#[test]
fn a_click_on_a_mountain_chooses_it() {
    let stage = Stage::mountains((130, 40));
    let width = 130 / 5;
    for (at, title) in [(1, HOUSE), (3, JAPAN), (0, PRODUCT), (2, TUBE)] {
        stage.app.click(at * width + width / 2 + 2, 14);
        stage.settle();
        assert_eq!(stage.selected_title(), title);
    }
}

#[test]
fn twelve_goals_show_the_front_ones_and_name_the_rest() {
    let titles = [
        "Alpha", "Bravo", "Charlie", "Delta", "Echo", "Foxtrot", "Golf", "Hotel", "India", "Juliet", "Kilo",
        "Lima",
    ];
    let goals = titles.iter().map(|title| big(&title.to_lowercase(), title, fields! {})).collect();
    let stage = Stage::with_big_goals((130, 40), goals);
    for title in &titles[..5] {
        assert!(stage.shows(title));
    }
    assert!(
        stage.shows("12 in front. Could one of them wait?") && stage.shows("Golf"),
        "{}",
        stage.app.text()
    );
    stage.press(&["G"]);
    assert_eq!(stage.selected_title(), "Lima");
    assert!(stage.shows("Lima"));
}

#[test]
fn a_goal_without_a_step_offers_one_under_its_mountain() {
    let stage = Stage::mountains((130, 40));
    assert!(stage.shows("add a next step"), "{}", stage.app.text());
    let tube = stage.big(TUBE).reference;
    stage.click(&Hit::OnBigGoal(OnBigGoal::Do(Act::AddList), tube));
    assert!(stage.ui.is_typing());
    stage.enter("Write the script");
    let saved = stage.saved();
    let entry = saved.tasks.open.iter().find(|entry| entry.text == "Write the script").unwrap();
    assert_eq!(saved.big_goals.of_task(entry).unwrap().title, TUBE);
    stage.press(&["u"]);
    assert!(stage.big(TUBE).lists.is_empty(), "the list, the tie and the task are one step");
}

#[test]
fn the_cockpit_names_the_big_goal_of_the_main_task() {
    let stage = Stage::demo(Page::Cockpit);
    assert!(stage.shows("▲ Live from my own product"), "{}", stage.app.text());
    let product = stage.big(PRODUCT).reference;
    stage.click(&Hit::OnBigGoal(OnBigGoal::Look, product.clone()));
    assert_eq!(stage.selected(), RowId::BigGoal(product));
}

#[test]
fn the_review_asks_about_two_still_goals_at_most() {
    let still = |name: &str| big(&name.to_lowercase(), name, fields! { "begin": "2026-10-01" });
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
    store.commit(Author::Me, ["Sail", "Paint", "Sing"].map(still).into()).unwrap();
    let stage = Stage::with(folder, store, (130, 60), Page::Review, false);
    let asked = stage.app.text().matches("let go").count();
    assert_eq!(asked, 2, "{}", stage.app.text());
}

#[test]
fn a_still_goal_can_get_a_step_wait_or_go_in_the_review() {
    for (act, is_done) in [
        (Act::AddList, (|stage: &Stage| stage.ui.is_typing()) as fn(&Stage) -> bool),
        (Act::PickUp, |stage| stage.big("Sail").state == State::Waiting),
        (Act::Drop, |stage| stage.saved().big_goals.all.is_empty()),
    ] {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        store.commit(Author::Me, vec![big("sail", "Sail", fields! { "begin": "2026-10-01" })]).unwrap();
        let stage = Stage::with(folder, store, (130, 60), Page::Review, false);
        stage.click(&Hit::OnBigGoal(OnBigGoal::There(act), "sail".to_owned()));
        assert!(is_done(&stage), "{act:?}\n{}", stage.app.text());
    }
}

#[test]
fn the_victory_ends_after_seven_seconds_and_then_nothing_repaints() {
    let stage = Stage::mountains((80, 24));
    stage.press(&["D"]);
    assert!(stage.is_celebrating());
    stage.app.idle(THE_SHOW);
    assert!(stage.is_celebrating() && stage.shows("Enter  see your peaks"), "{}", stage.app.text());
    let idle = stage.app.idle(Duration::from_secs(5));
    assert_eq!(idle.frames, 0);
}

#[test]
fn any_key_ends_the_victory_and_still_does_its_work() {
    let stage = Stage::mountains((80, 24));
    stage.press(&["D"]);
    assert_eq!(stage.big(PRODUCT).state, State::Reached);
    stage.press(&["4"]);
    assert!(!stage.is_celebrating());
    assert_ne!(stage.ui.screen().with(|screen| screen.page), Page::Goals);
    let stage = Stage::mountains((80, 24));
    stage.press(&["D", "u"]);
    assert!(!stage.is_celebrating());
    assert_eq!(stage.big(PRODUCT).state, State::Active);
}

#[test]
fn undo_takes_a_reached_goal_back_without_a_show() {
    let stage = Stage::mountains((80, 24));
    let before = stage.saved();
    stage.press(&["D", "u"]);
    assert_eq!(stage.saved(), before);
    stage.app.idle(THE_SHOW);
    assert!(!stage.is_celebrating());
}

#[test]
fn the_victory_plays_once_and_again_only_from_the_peaks() {
    let stage = Stage::mountains((130, 40));
    stage.press(&["D", "escape"]);
    stage.app.idle(THE_SHOW);
    assert!(!stage.is_celebrating());
    stage.press(&["v", "v"]);
    assert!(!stage.is_celebrating());
    stage.press(&["z", "enter"]);
    assert!(stage.is_celebrating(), "{}", stage.app.text());
}

#[test]
fn a_goal_reached_elsewhere_waits_with_a_quiet_line() {
    let stage = Stage::mountains((130, 40));
    let japan = stage.big(JAPAN);
    stage.commit(vec![life_core::big_goal::put_in_state(&japan, State::Reached, TODAY)]);
    assert!(!stage.is_celebrating());
    stage.press(&["4", "5"]);
    assert!(stage.shows("Ride across all Japan is reached. Enter to see"), "{}", stage.app.text());
    stage.press(&["enter"]);
    assert!(stage.is_celebrating());
}

#[test]
fn a_frame_of_the_victory_changes_less_than_a_third_of_the_cells() {
    let stage = Stage::mountains((130, 40));
    stage.app.press("D");
    let mut before = stage.app.text();
    for frame in 0..130 {
        stage.app.advance(Duration::from_millis(50));
        let now = stage.app.text();
        if frame > 0 {
            let cells =
                before.lines().zip(now.lines()).flat_map(|(one, other)| one.chars().zip(other.chars()));
            let changed = cells.filter(|(one, other)| one != other).count();
            assert!(changed * 3 < 130 * 40, "{frame} {changed}");
        }
        before = now;
    }
}

#[test]
fn a_milestone_lights_its_lamp_in_place_within_a_second_and_a_half() {
    let stage = Stage::mountains((130, 40));
    let next = stage.big(PRODUCT).next_milestone().unwrap().reference.clone();
    stage.press(&["space"]);
    assert_eq!(stage.selected(), RowId::Milestone(next));
    stage.app.press("space");
    stage.app.advance(Duration::from_millis(200));
    assert!(stage.ui.screen().with(|screen| screen.mountains.lit.is_some()) && !stage.is_celebrating());
    stage.app.idle(Duration::from_millis(1500));
    assert!(stage.ui.screen().with(|screen| screen.mountains.lit.is_none()));
    assert_eq!(stage.big(PRODUCT).milestones_done(), 3);
    assert!(stage.shows("First") && stage.shows("2 milestones to go"), "{}", stage.app.text());
}

#[test]
fn calm_motion_shows_the_last_picture_at_once() {
    let stage = Stage::mountains((80, 24));
    stage.ui.screen().update(|screen| screen.tasks.views.move_calmly(true));
    stage.app.press("D");
    stage.app.advance(Duration::from_millis(60));
    let first = stage.app.text();
    assert!(first.contains("Enter  see your peaks"), "{first}");
    assert!(stage.app.idle(THE_SHOW).frames <= 2, "only the message goes away");
    assert_eq!(stage.app.idle(THE_SHOW).frames, 0);
}

#[test]
fn the_fifth_peak_brings_northern_lights() {
    let colors = |count: usize| {
        let titles = ["a", "b", "c", "d", "e"];
        let goals =
            titles[..count].iter().map(|name| big(name, name, fields! { "state": "reached" })).collect();
        let stage = Stage::with_big_goals((130, 40), goals);
        stage.press(&["z"]);
        let drawn = stage.app.render();
        let papers: std::collections::BTreeSet<String> =
            (0..130).map(|column| format!("{:?}", drawn.cell(column, 5).unwrap().bg)).collect();
        papers.len()
    };
    let (four, five) = (colors(4), colors(5));
    assert!(five > four + 5, "{four} {five}");
}

#[test]
fn the_victory_without_a_why_leaves_no_empty_line() {
    let stage = Stage::with_big_goals((130, 40), vec![big("sail", "Sail", fields! {})]);
    stage.press(&["D"]);
    stage.app.idle(THE_SHOW);
    let text = stage.app.text();
    let lines: Vec<&str> = text.lines().collect();
    let title = lines.iter().rposition(|line| line.trim() == "Sail").unwrap();
    assert!(lines[title + 1..title + 3].iter().any(|line| line.contains("Reached on")), "{text}");
}

#[test]
fn a_link_is_pasted_opened_and_taken_back() {
    let stage = Stage::mountains((130, 40));
    stage.choose_mountain(TUBE);
    stage.press(&["g", "x"]);
    assert_eq!(*stage.opened.borrow(), ["https://studio.youtube.com"]);
    stage.choose_mountain(HOUSE);
    stage.app.paste("https://example.com/sheet?key=1");
    stage.settle();
    assert!(stage.ui.is_typing(), "{}", stage.app.text());
    stage.press(&["enter"]);
    assert_eq!(stage.big(HOUSE).links[0].url, "https://example.com/sheet?key=1");
    stage.press(&["g", "x"]);
    assert_eq!(stage.opened.borrow().last().unwrap(), "https://example.com/sheet?key=1");
    stage.press(&["u"]);
    assert!(stage.big(HOUSE).links.is_empty());
}

#[test]
fn several_links_are_offered_and_a_wrong_address_is_never_opened() {
    let stage = Stage::mountains((130, 40));
    let house = stage.big(HOUSE).reference;
    let link = |url: &str, name: &str| {
        Change::create("link", fields! { "url": url, "name": name, "big_goal": house.clone() })
    };
    stage.commit(vec![link("https://one.example.com", "One"), link("https://two.example.com", "Two")]);
    stage.choose_mountain(HOUSE);
    stage.press(&["g", "x"]);
    assert!(
        stage.opened.borrow().is_empty() && stage.shows("Two") && stage.shows("Take away One"),
        "{}",
        stage.app.text()
    );
    stage.press(&["2"]);
    assert_eq!(*stage.opened.borrow(), ["https://two.example.com"]);
    let wrong = Change::create("link", fields! { "url": "file:///etc/passwd", "big_goal": house });
    assert!(Store::open(stage.folder.path(), "phone").unwrap().commit(Author::Me, vec![wrong]).is_err());
}

#[test]
fn a_project_shows_its_links_and_its_big_goal() {
    let stage = Stage::demo(Page::Projects);
    stage.wait_for_files();
    let list = stage.ui.screen().with(|screen| screen.project().unwrap().list.clone());
    assert_ne!(stage.ui.screen().with(|screen| screen.project().unwrap().state), Some(ProjectStage::Done));
    stage.app.paste("https://t.me/example");
    stage.settle();
    stage.press(&["enter"]);
    assert_eq!(stage.saved().links.on(life_core::link::Owner::List(&list)).len(), 1);
    assert!(stage.shows("t.me"), "{}", stage.app.text());
}

fn mountains_stay_whole_in(width: u16, height: u16) {
    let stage = Stage::mountains((width, height));
    stage.press(&["l", "j", "k", "z", "D"]);
    stage.app.idle(THE_SHOW);
    stage.press(&["enter", "l", "escape", "escape"]);
    assert_eq!(stage.app.size(), (width, height));
}

macro_rules! mountains_stay_whole {
    ($($name:ident: $width:literal by $height:literal,)*) => {
        $(
            #[test]
            fn $name() {
                mountains_stay_whole_in($width, $height);
            }
        )*

        #[test]
        fn every_window_has_its_own_test_of_whole_mountains() {
            let tested = [$(($width, $height)),*];
            assert!(WINDOWS.iter().chain(&ODD_WINDOWS).all(|size| tested.contains(size)));
        }
    };
}

mountains_stay_whole! {
    mountains_stay_whole_in_60_by_20: 60 by 20,
    mountains_stay_whole_in_80_by_24: 80 by 24,
    mountains_stay_whole_in_100_by_30: 100 by 30,
    mountains_stay_whole_in_130_by_40: 130 by 40,
    mountains_stay_whole_in_200_by_55: 200 by 55,
    mountains_stay_whole_in_24_by_8: 24 by 8,
    mountains_stay_whole_in_40_by_12: 40 by 12,
    mountains_stay_whole_in_60_by_16: 60 by 16,
    mountains_stay_whole_in_100_by_9: 100 by 9,
    mountains_stay_whole_in_118_by_30: 118 by 30,
    mountains_stay_whole_in_91_by_18: 91 by 18,
    mountains_stay_whole_in_300_by_80: 300 by 80,
}

#[test]
fn the_last_milestone_reaches_the_goal_in_the_same_step() {
    let changes = vec![big("sail", "Sail", fields! {}), milestone("one", "sail", "Cross the lake")];
    let stage = Stage::with_big_goals((80, 24), changes);
    stage.press(&["enter", "space"]);
    assert_eq!(stage.big("Sail").state, State::Reached);
    assert!(stage.is_celebrating());
    stage.press(&["u"]);
    let goal = stage.big("Sail");
    assert_eq!((goal.state, goal.milestones_done()), (State::Active, 0));
}

#[test]
fn the_review_names_a_still_goal_once_and_in_full() {
    let stage = Stage::new(130, 60, Page::Review, true);
    let pane = stage.app.text();
    assert_eq!(pane.matches("Ride across all Japan").count(), 1, "{pane}");
    assert!(stage.shows("still since 22 Nov"), "{pane}");
}
