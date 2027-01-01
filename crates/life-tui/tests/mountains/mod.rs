use super::*;
use life_core::big_goal::{BigGoal, State};
use life_core::project::Stage as ProjectStage;
use life_core::views::GoalsView;
use life_tui::mountains::OnBigGoal;

const HOUSE: &str = "Buy a house";
const PRODUCT: &str = "Live from my own product";
const TUBE: &str = "100 000 on YouTube";
const JAPAN: &str = "Ride across all Japan";
pub const WINDOWS: [(u16, u16); 5] = [(60, 20), (80, 24), (100, 30), (130, 40), (200, 55)];
pub const ODD_WINDOWS: [(u16, u16); 7] =
    [(24, 8), (40, 12), (60, 16), (100, 9), (118, 30), (91, 18), (300, 80)];
const FRAMES_WITH_A_NEW_SKY: usize = 12;
const THE_SHOW: Duration = Duration::from_secs(8);

pub fn big(reference: &str, title: &str, more: life_core::Fields) -> Change {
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

    pub fn with_big_goals(size: (u16, u16), changes: Vec<Change>) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        store.commit(Author::Me, changes).unwrap();
        Self::with(folder, store, size, Page::Goals, false)
    }

    pub fn big(&self, title: &str) -> BigGoal {
        self.saved().big_goals.all.into_iter().find(|goal| goal.title == title).unwrap()
    }

    fn is_celebrating(&self) -> bool {
        self.ui.screen().with(|screen| screen.mountains.victory.is_some())
    }

    fn choose_mountain(&self, title: &str) {
        self.select(RowId::BigGoal(self.big(title).reference));
    }

    pub fn goals_view(&self) -> GoalsView {
        self.ui.screen().with(|screen| screen.goals_view())
    }
}

#[test]
fn goals_without_a_big_goal_offer_both_kinds() {
    let stage = Stage::with_big_goals(
        (130, 40),
        vec![Change::create("list", fields! { "title": "Old", "state": "active" })],
    );
    assert_eq!(stage.goals_view(), GoalsView::Mountains);
    assert!(stage.shows("Your first big goal") && stage.shows("A small goal or a habit"));
    stage.press(&["v"]);
    assert!(stage.shows("Your first goal") && stage.shows("Your first big goal"), "{}", stage.app.text());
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
fn a_goal_is_made_with_a_name_and_only_empty_enters() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.app.type_text("Buy a boat");
    stage.press(&["enter", "enter", "enter", "enter", "enter", "enter"]);
    let goal = stage.big("Buy a boat");
    assert_eq!((goal.state, goal.by, goal.why), (State::Active, None, None));
    assert_eq!(stage.goals_view(), GoalsView::Mountains);
    assert!(stage.shows("It is in front of you"), "{}", stage.app.text());
    stage.app.idle(THE_SHOW);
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
    let ride = stage.big(JAPAN).reference;
    stage.click(&Hit::OnBigGoal(OnBigGoal::Do(Act::AddList), ride));
    assert!(stage.ui.is_typing());
    stage.enter("Choose the route");
    let saved = stage.saved();
    let entry = saved.tasks.open.iter().find(|entry| entry.text == "Choose the route").unwrap();
    assert_eq!(saved.big_goals.of_task(entry).unwrap().title, JAPAN);
    stage.press(&["u"]);
    assert!(stage.big(JAPAN).lists.is_empty(), "the list, the tie and the task are one step");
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
fn a_key_that_only_looks_ends_the_victory_and_does_its_work() {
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
fn few_frames_of_the_victory_change_more_than_a_third_of_the_letters_and_colours() {
    let stage = Stage::mountains((130, 40));
    stage.app.press("D");
    let mut before = cells_of(&stage);
    let mut large = 0;
    for frame in 0..130 {
        stage.app.advance(Duration::from_millis(50));
        let now = cells_of(&stage);
        let changed = before.iter().zip(&now).filter(|(one, other)| one != other).count();
        if frame > 0 {
            large += usize::from(changed * 3 > now.len());
        }
        before = now;
    }
    assert!(large <= FRAMES_WITH_A_NEW_SKY, "{large}");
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
    let is_readable = width >= 60 && height >= 16;
    stage.press(&["l"]);
    let text = stage.app.text();
    if is_readable {
        let state = stage.big(HOUSE).told_state();
        assert!(text.contains(HOUSE) && text.contains(&state), "{text}");
        assert!(text.contains("Big goals") && text.contains("Small goals and habits"), "{text}");
    }
    assert!(!text.contains('\u{fffd}'), "{text}");
    stage.press(&["j", "k", "z", "D"]);
    stage.app.idle(THE_SHOW);
    stage.press(&["enter", "l", "escape", "escape"]);
    assert_eq!(stage.app.size(), (width, height));
    assert!(!stage.is_celebrating() && !stage.ui.is_typing(), "{}", stage.app.text());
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

fn cells_of(stage: &Stage) -> Vec<String> {
    let (columns, rows) = stage.app.size();
    let drawn = stage.app.render();
    let places = (0..rows).flat_map(|row| (0..columns).map(move |column| (column, row)));
    places.map(|(column, row)| format!("{:?}", drawn.cell(column.into(), row.into()))).collect()
}

fn typed_goal(stage: &Stage, name: &str, done_when: &str) {
    stage.press(&["O"]);
    stage.app.type_text(name);
    stage.press(&["enter", "enter"]);
    stage.app.type_text(done_when);
    stage.press(&["enter"]);
}

#[test]
fn must_2_space_gives_a_number_to_the_goal_on_the_page_and_a_typed_line_asks_which() {
    let far = |reference: &str, title: &str, measure: &str| {
        big(reference, title, fields! { "target": 5000, "unit": "km", "measure": measure })
    };
    let stage =
        Stage::with_big_goals((130, 40), vec![far("ride", "Ride", "km"), far("run", "Run", "run-km")]);
    stage.choose_mountain("Run");
    stage.press(&["space"]);
    stage.app.type_text("700");
    stage.press(&["enter"]);
    assert_eq!((stage.big("Run").current, stage.big("Ride").current), (Some(700.0), Some(0.0)));
    stage.press(&["a"]);
    stage.app.type_text("km 900");
    stage.press(&["enter"]);
    assert!(stage.shows("Which goal is this number for?"), "{}", stage.app.text());
    assert_eq!(stage.ui.offered(), ["Ride", "Run"]);
    stage.press(&["1"]);
    assert_eq!((stage.big("Run").current, stage.big("Ride").current), (Some(700.0), Some(900.0)));
}

#[test]
fn must_2_two_new_goals_with_one_unit_never_share_a_number() {
    let stage = Stage::empty(Page::Goals);
    for name in ["Ride the coast", "Walk to Santiago"] {
        typed_goal(&stage, name, "5000 km");
        stage.press(&["enter", "enter", "enter"]);
        stage.app.idle(THE_SHOW);
        stage.press(&["enter"]);
        assert!(!stage.ui.is_typing(), "{}", stage.app.text());
    }
    let measures = ["Ride the coast", "Walk to Santiago"].map(|title| stage.big(title).measure);
    assert!(measures[0].is_some() && measures[0] != measures[1], "{measures:?}");
}

#[test]
fn must_3_a_number_is_added_changed_and_removed_in_the_form() {
    let stage = Stage::with_big_goals((130, 40), vec![big("ride", "Ride", fields! {})]);
    let change = |text: &str| {
        stage.press(&["i"]);
        for _ in 0..20 {
            if stage.ui.form_hint().is_some_and(|hint| hint.contains("Empty: no number")) {
                break;
            }
            stage.press(&["down"]);
        }
        stage.press(&["ctrl+u"]);
        stage.app.type_text(text);
        stage.press(&["enter"]);
        let goal = stage.big("Ride");
        (goal.target, goal.unit, goal.measure.is_some())
    };
    assert_eq!(change("5000 km"), (Some(5000.0), "km".to_owned(), true), "{}", stage.app.text());
    assert_eq!(change("6000"), (Some(6000.0), "km".to_owned(), true));
    let (target, _, has_a_measure) = change("");
    assert_eq!((target, has_a_measure), (None, false));
}

#[test]
fn a_money_goal_is_tied_to_an_account_by_its_title_and_tells_what_is_not_counted() {
    let account = |name: &str, title: &str, currency: &str| {
        let fields = fields! { "name": name, "title": title, "type": "savings", "currency": currency, "state": "open" };
        Change::set("account", name, fields)
    };
    let goal = big("house", "House", fields! { "target": 60000, "unit": "USD", "measure": "house-usd" });
    let changes = vec![goal, account("nest", "The nest", "USD"), account("coins", "Old coins", "CHF")];
    let stage = Stage::with_big_goals((130, 40), changes);
    let form = |accounts: &str| {
        stage.press(&["i"]);
        for _ in 0..20 {
            if stage.ui.form_hint().is_some_and(|hint| hint.contains("Names with commas")) {
                break;
            }
            stage.press(&["down"]);
        }
        stage.press(&["ctrl+u"]);
        stage.app.type_text(accounts);
        stage.press(&["enter"]);
        let goal = stage.big("House");
        (goal.accounts, goal.measure)
    };
    assert_eq!(form("The nest"), (vec!["nest".to_owned()], None), "{}", stage.app.text());
    assert_eq!(form("The nest, Old coins").0, ["nest", "coins"], "{}", stage.app.text());
    assert!(stage.shows("Old coins is not counted"), "{}", stage.app.text());
}

#[test]
fn must_3_a_number_inside_a_title_is_no_target() {
    let stage = Stage::empty(Page::Goals);
    typed_goal(&stage, "Buy a 3 room flat", "");
    stage.press(&["enter", "enter", "enter"]);
    assert_eq!(stage.big("Buy a 3 room flat").target, None);
}

#[test]
fn an_unclear_day_is_told_at_its_field_and_the_words_stay() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["O"]);
    stage.app.type_text("Buy a boat");
    stage.press(&["enter"]);
    stage.app.type_text("someday maybe");
    stage.press(&["enter"]);
    assert!(stage.ui.is_typing() && stage.shows("someday maybe"), "{}", stage.app.text());
    assert!(stage.saved().big_goals.all.is_empty());
    stage.press(&["ctrl+u"]);
    stage.app.type_text("summer 2029");
    stage.press(&["enter", "enter", "enter", "enter", "enter"]);
    assert!(stage.big("Buy a boat").by.is_some(), "{}", stage.app.text());
}

#[test]
fn u_must_1_a_next_step_is_a_task_whatever_its_first_word() {
    for text in ["goal", "habit", "goal of the trip", "event Dentist", "weight 80", "km 700", "project Boat"]
    {
        for page in [Page::Goals, Page::Review] {
            let changes = vec![big("sail", "Sail", fields! { "begin": "2026-10-01" })];
            let folder = TempDir::new().unwrap();
            let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
            store.commit(Author::Me, changes).unwrap();
            let stage = Stage::with(folder, store, (130, 60), page, false);
            stage.press(if page == Page::Review { &["O", "o"] } else { &["o"] });
            stage.app.type_text(text);
            stage.press(&["enter"]);
            let saved = stage.saved();
            let step = saved.tasks.open.iter().find(|entry| entry.text.eq_ignore_ascii_case(text));
            assert!(step.is_some(), "{text}\n{}", stage.app.text());
            assert_eq!(saved.big_goals.of_task(step.unwrap()).unwrap().title, "Sail");
            assert_eq!((stage.page(), saved.big_goals.all.len()), (page, 1));
        }
    }
}

#[test]
fn u_must_3_every_size_has_a_switch_in_words_that_can_be_clicked() {
    for size in WINDOWS {
        for has_goals in [true, false] {
            let stage = if has_goals {
                Stage::mountains(size)
            } else {
                Stage::with_big_goals(
                    size,
                    vec![Change::create("list", fields! { "title": "Old", "state": "active" })],
                )
            };
            let now = stage.goals_view();
            for (view, title) in
                [(GoalsView::Mountains, "Big goals"), (GoalsView::Goals, "Small goals and habits")]
            {
                assert!(stage.shows(title), "{size:?}\n{}", stage.app.text());
                stage.click(&Hit::GoalsView(view));
                assert_eq!(stage.goals_view(), view, "{size:?} {now:?}");
            }
            assert!(stage.shows("Your first big goal") != has_goals, "{size:?}\n{}", stage.app.text());
            stage.press(&["O"]);
            assert!(stage.ui.is_typing());
        }
    }
}

#[test]
fn the_first_big_goal_is_offered_by_click_on_both_empty_sides() {
    for keys in [&[][..], &["v"][..]] {
        let stage = Stage::empty(Page::Goals);
        stage.press(keys);
        stage.click(&Hit::Key(Act::AddFilter));
        assert!(stage.ui.is_typing(), "{}", stage.app.text());
    }
}

#[test]
fn a_big_goal_typed_after_the_ready_word_is_a_big_goal() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["a"]);
    stage.app.type_text("big goal Buy a boat by 2030");
    stage.press(&["enter"]);
    assert_eq!(stage.big("Buy a boat").by.map(|day| day.year()), Some(2030), "{}", stage.app.text());
}

#[test]
fn during_the_victory_keys_that_change_data_only_end_the_show() {
    for key in ["D", "space", "w", "d", "!", "J", "o", "a", "x"] {
        let stage = Stage::mountains((130, 40));
        stage.press(&["D"]);
        let before = stage.saved();
        stage.press(&[key]);
        assert!(!stage.is_celebrating() && !stage.ui.is_typing(), "{key}");
        assert_eq!(stage.saved(), before, "{key}");
    }
    let stage = Stage::mountains((130, 40));
    stage.press(&["D", "0"]);
    assert_eq!(stage.page(), Page::Projects);
}

#[test]
fn enter_after_another_message_opens_no_show() {
    let stage = Stage::mountains((130, 40));
    let japan = stage.big(JAPAN);
    stage.commit(vec![life_core::big_goal::put_in_state(&japan, State::Reached, TODAY)]);
    stage.press(&["4", "5", "w", "enter"]);
    assert!(!stage.is_celebrating(), "{}", stage.app.text());
}

#[test]
fn a_goal_let_go_can_be_taken_up_again() {
    let stage = Stage::with_big_goals((130, 40), vec![big("sail", "Sail", fields! {})]);
    stage.press(&["d", "d"]);
    assert!(stage.saved().big_goals.all.is_empty());
    stage.press(&["z"]);
    assert_eq!(stage.ui.offered(), ["Sail"], "{}", stage.app.text());
    stage.press(&["enter"]);
    assert_eq!(stage.big("Sail").state, State::Active);
    assert_eq!(stage.selected_title(), "Sail");
}

#[test]
fn a_goal_with_every_peak_reached_opens_the_panorama_and_offers_a_new_one() {
    let stage = Stage::with_big_goals((130, 40), vec![big("sail", "Sail", fields! { "state": "reached" })]);
    assert!(stage.shows("1 peak") && stage.shows("O a new big goal"), "{}", stage.app.text());
    stage.press(&["O"]);
    assert!(stage.ui.is_typing());
}

#[test]
fn twelve_peaks_tell_how_many_stand_to_the_left() {
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
    let peaks = names.map(|name| big(name, name, fields! { "state": "reached" }));
    let stage = Stage::with_big_goals((130, 40), peaks.into());
    stage.press(&["G"]);
    assert!(stage.shows("← 7 more"), "{}", stage.app.text());
}

#[test]
fn at_its_number_the_goal_offers_the_flag_and_no_pace() {
    let far = fields! { "target": 100, "unit": "km", "measure": "ride-km" };
    let stage = Stage::with_big_goals((130, 40), vec![big("ride", "Ride", far)]);
    for (day, value) in [("2026-12-05", 40), ("2026-12-26", 100)] {
        stage.commit(vec![Change::create(
            "measure",
            fields! { "name": "ride-km", "value": value, "day": day },
        )]);
    }
    assert!(stage.shows("The top is reached. Space plants the flag"), "{}", stage.app.text());
    assert!(!stage.shows("Pace"));
    stage.press(&["space"]);
    assert_eq!(stage.big("Ride").state, State::Reached);
}

#[test]
fn a_new_name_in_what_leads_there_makes_a_project() {
    let stage = Stage::with_big_goals((130, 40), vec![big("sail", "Sail", fields! {})]);
    stage.press(&["b"]);
    stage.app.type_text("boat school");
    assert_eq!(stage.ui.offered(), ["Make the project Boat school"], "{}", stage.app.text());
    stage.press(&["enter"]);
    assert_eq!(stage.big("Sail").lists.len(), 1, "{}", stage.app.text());
    stage.press(&["u"]);
    assert!(stage.big("Sail").lists.is_empty() && stage.saved().projects.all.is_empty());
}

#[test]
fn milestones_are_told_by_name_before_they_are_saved() {
    let stage = Stage::mountains((130, 40));
    stage.press(&["A"]);
    stage.app.type_text("Buy 10,000 bricks, Lay the floor");
    assert!(stage.shows("2 milestones: Buy 10 000 bricks · Lay the floor"), "{}", stage.app.text());
}

#[test]
fn reached_on_a_row_inside_asks_first() {
    let stage = Stage::mountains((130, 40));
    stage.press(&["enter", "D"]);
    assert!(!stage.is_celebrating() && stage.shows("is this the top?"), "{}", stage.app.text());
    stage.press(&["2"]);
    assert!(stage.is_celebrating());
}

fn review_with_a_still_goal() -> Stage {
    let folder = TempDir::new().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
    store.commit(Author::Me, vec![big("sail", "Sail", fields! { "begin": "2026-10-01" })]).unwrap();
    Stage::with(folder, store, (130, 60), Page::Review, false)
}

#[test]
fn the_review_is_answered_about_a_still_goal_by_keyboard_and_stays() {
    let reach: [&[&str]; 3] = [&["O"], &["shift+tab"], &["tab", "tab", "tab", "tab"]];
    for keys in reach {
        for (answer, is_done) in [
            (&["w"][..], (|stage: &Stage| stage.big("Sail").state == State::Waiting) as fn(&Stage) -> bool),
            (&["d", "d"][..], |stage| stage.saved().big_goals.all.is_empty()),
            (&["o"][..], |stage| stage.ui.is_typing()),
        ] {
            let stage = review_with_a_still_goal();
            stage.press(keys);
            stage.press(answer);
            assert!(is_done(&stage), "{keys:?} {answer:?}\n{}", stage.app.text());
            assert_eq!(stage.page(), Page::Review);
        }
    }
}

#[test]
fn a_still_goal_in_the_review_has_the_sign_of_a_tent() {
    let stage = review_with_a_still_goal();
    assert!(stage.shows("■ Sail") && !stage.shows("▲ Sail"), "{}", stage.app.text());
}

#[test]
fn u_must_2_the_last_milestone_asks_whether_this_is_the_top() {
    let changes = vec![big("sail", "Sail", fields! {}), milestone("one", "sail", "Cross the lake")];
    let stage = Stage::with_big_goals((80, 24), changes);
    stage.press(&["enter", "space"]);
    let state = |stage: &Stage| (stage.big("Sail").state, stage.big("Sail").milestones_done());
    assert_eq!(state(&stage), (State::Active, 1));
    assert!(stage.shows("Sail: is this the top?") && !stage.is_celebrating(), "{}", stage.app.text());
    assert!(stage.ui.offered_now().unwrap().contains("add another milestone"));
    stage.press(&["enter"]);
    stage.app.type_text("Cross the sea");
    stage.press(&["enter"]);
    assert_eq!((state(&stage), stage.big("Sail").milestones.len()), ((State::Active, 1), 2));
    stage.press(&["u", "escape", "space"]);
    assert!(stage.shows("Sail: is this the top?"), "{}", stage.app.text());
    stage.press(&["2"]);
    assert!(stage.is_celebrating());
    assert_eq!(state(&stage), (State::Reached, 1));
    stage.press(&["u"]);
    assert_eq!(state(&stage), (State::Active, 1));
}

#[test]
fn the_review_names_a_still_goal_once_and_in_full() {
    let stage = Stage::new(130, 60, Page::Review, true);
    let pane = stage.app.text();
    assert_eq!(pane.matches("Ride across all Japan").count(), 1, "{pane}");
    assert!(stage.shows("still since 22 Nov"), "{pane}");
}

#[test]
fn no_key_of_the_window_of_the_assistant_ends_the_victory_under_it() {
    let stage = Stage::mountains((130, 40));
    stage.press(&["ctrl+l"]);
    stage.ui.perform(Act::Finish);
    let was_celebrating = stage.is_celebrating();
    for letter in (' '..='~').chain(['я']) {
        stage.app.type_text(&letter.to_string());
        assert_eq!(stage.ui.asked_text(), letter.to_string());
        stage.app.press("backspace");
    }
    for key in ["enter", "left", "right", "shift+tab"] {
        stage.app.press(key);
    }
    assert_eq!(stage.ui.asked_text(), "");
    assert!(was_celebrating && stage.is_celebrating());
}
