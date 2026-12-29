use super::*;
use life_core::project::{Project, Stage as InStage, put_in_stage, put_to_wait};
use life_core::views::ProjectsView;
use life_tui::board::OnBoard;
use opentui::input::Modifiers;
use opentui::prelude::{Event, MouseButton, MouseEvent, MouseEventKind};

const SIZES: [(u16, u16); 3] = [(130, 40), (80, 24), (200, 55)];

fn card(list: &str) -> RowId {
    RowId::Project(list.to_owned())
}

fn named(list: &str) -> Vec<Change> {
    let title = life_core::text::with_capital(list);
    vec![Change::set("list", list, fields! { "title": title, "state": "active" })]
}

fn in_stage(list: &str, stage: InStage) -> Vec<Change> {
    let mut changes = named(list);
    changes.push(put_in_stage(list, stage));
    changes
}

fn seven_projects() -> Vec<Change> {
    let mut changes: Vec<Change> = [
        ("podcast", InStage::Idea),
        ("website", InStage::Active),
        ("shop", InStage::Active),
        ("office", InStage::Active),
        ("course", InStage::Active),
        ("workshop", InStage::Done),
    ]
    .into_iter()
    .flat_map(|(list, stage)| in_stage(list, stage))
    .collect();
    changes.extend(named("loan"));
    changes.push(put_to_wait("loan", "their answer", TODAY + 2.days()));
    changes.extend(named("groceries"));
    let step = |text: &str, list: &str| {
        Change::set(
            "entry",
            text.replace(' ', "-"),
            fields! {
                "type": "task", "text": text, "state": "open", "list": list, "day": TODAY,
            },
        )
    };
    changes.extend([step("Write the first page", "website"), step("Send the papers", "loan")]);
    changes
}

impl Stage {
    fn on_board_with(changes: Vec<Change>, size: (u16, u16)) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        store.commit(Author::Me, changes).unwrap();
        let stage = Self::with(folder, store, size, Page::Projects, false);
        stage.wait_for_files();
        stage.press(&["v"]);
        assert!(stage.is_on_board(), "{}", stage.app.text());
        stage
    }

    fn on_board(size: (u16, u16)) -> Self {
        Self::on_board_with(seven_projects(), size)
    }

    fn is_on_board(&self) -> bool {
        self.ui.screen().with(|screen| screen.is_on_board())
    }

    fn project(&self, list: &str) -> Project {
        self.saved().projects.get(list).unwrap().clone()
    }

    fn stage_of(&self, list: &str) -> Option<InStage> {
        self.project(list).state
    }

    fn right_click(&self, wanted: &Hit) {
        let (x, y) = self.place_of(wanted);
        for kind in [MouseEventKind::Down(MouseButton::Right), MouseEventKind::Up(MouseButton::Right)] {
            self.app.event(Event::Mouse(MouseEvent { kind, x, y, modifiers: Modifiers::NONE }));
        }
        self.settle();
    }
}

#[test]
fn v_turns_between_the_desk_and_the_board_and_keeps_the_project() {
    let stage = Stage::on_projects(130, 40);
    stage.select(card("home"));
    stage.press(&["v"]);
    assert!(stage.is_on_board());
    assert_eq!(stage.selected(), card("home"));
    stage.must_show(&["Desk", "Kanban", "Idea", "Active", "Waiting", "Done", "Book the dentist"]);
    stage.click(&Hit::OnBoard(OnBoard::Turn(ProjectsView::Desk)));
    assert!(!stage.is_on_board());
    assert_eq!(stage.selected(), card("home"));
    stage.click(&Hit::OnBoard(OnBoard::Turn(ProjectsView::Board)));
    assert!(stage.is_on_board());
    let views = Views::in_folder(stage.folder.path().join("state"));
    assert_eq!(views.projects(), ProjectsView::Board);
}

#[test]
fn without_a_list_v_tells_how_to_make_a_project() {
    let stage = Stage::empty(Page::Projects);
    stage.press(&["v"]);
    assert!(!stage.is_on_board());
    stage.must_show(&["Make a project first"]);
}

#[test]
fn greater_and_less_move_a_card_and_u_brings_it_back() {
    let stage = Stage::on_board(SIZES[0]);
    stage.select(card("podcast"));
    stage.press(&["<"]);
    stage.must_show(&["This is the first column"]);
    stage.press(&[">"]);
    assert_eq!(stage.stage_of("podcast"), Some(InStage::Active));
    assert_eq!(stage.selected(), card("podcast"));
    stage.must_show(&["Moved to Active: Podcast. Press u to undo"]);
    stage.press(&["u"]);
    assert_eq!(stage.stage_of("podcast"), Some(InStage::Idea));
    assert_eq!(stage.selected(), card("podcast"));
    stage.select(card("workshop"));
    stage.press(&[">"]);
    stage.must_show(&["This is the last column"]);
    stage.select(card("loan"));
    stage.press(&["<"]);
    let loan = stage.project("loan");
    assert_eq!((loan.state, loan.waiting_for, loan.ask_on), (Some(InStage::Active), None, None));
}

#[test]
fn shift_h_and_l_still_turn_pages_on_the_board() {
    let stage = Stage::on_board(SIZES[0]);
    stage.press(&["shift+h"]);
    assert_eq!(stage.page(), Page::Review);
    stage.press(&["shift+l"]);
    assert_eq!(stage.page(), Page::Projects);
    assert!(stage.is_on_board());
}

#[test]
fn every_key_of_the_board_works_on_a_russian_layout() {
    let shown = |before: &str, keys: &str| {
        let stage = Stage::on_board(SIZES[0]);
        stage.select(card("website"));
        for part in [before, keys] {
            stage.app.feed(part.as_bytes());
            stage.settle();
        }
        stage.app.text()
    };
    for (before, english, russian) in [
        ("", ">", "Ю"),
        ("", "<", "Б"),
        ("", "w", "ц"),
        ("w", "l", "д"),
        ("", "h", "р"),
        ("", "j", "о"),
        ("j", "k", "л"),
        ("", "G", "П"),
        ("G", "gg", "пп"),
        ("", "e", "у"),
        ("", "f", "а"),
        ("", "v", "м"),
        ("", "a", "ф"),
        ("", "i", "ш"),
        ("", "gl", "пд"),
        ("l", "m", "ь"),
        ("", "z", "я"),
    ] {
        let expected = shown(before, english);
        assert!(expected != shown(before, ""), "{english} does nothing\n{expected}");
        assert_eq!(shown(before, russian), expected, "{russian} is not {english}");
    }
}

#[test]
fn waiting_asks_for_what_and_when_and_escape_changes_nothing() {
    let stage = Stage::on_board(SIZES[0]);
    stage.select(card("website"));
    stage.press(&[">"]);
    stage.must_show(&["What or whom do you wait for?", "ask again on Sun 3 Jan"]);
    stage.press(&["enter"]);
    stage.must_show(&["What or whom do you wait for?"]);
    stage.press(&["escape"]);
    assert_eq!(stage.stage_of("website"), Some(InStage::Active));
    stage.press(&[">"]);
    stage.app.type_text("photos from Olga 8 jan");
    stage.settle();
    stage.must_show(&["waits for photos from Olga", "ask again on Fri 8 Jan"]);
    stage.press(&["enter"]);
    let website = stage.project("website");
    assert_eq!(website.state, Some(InStage::Waiting));
    assert_eq!(website.waiting_for.as_deref(), Some("photos from Olga"));
    assert_eq!(website.ask_on, Some(date(2027, 1, 8)));
    stage.press(&["u"]);
    assert_eq!(stage.stage_of("website"), Some(InStage::Active));
}

#[test]
fn a_new_project_is_made_in_the_column_of_its_plus() {
    let stage = Stage::on_board(SIZES[0]);
    stage.click(&Hit::OnBoard(OnBoard::New(InStage::Idea)));
    stage.enter("Garden");
    assert_eq!(stage.stage_of("garden"), Some(InStage::Idea));
    assert_eq!(stage.selected(), card("garden"));
    stage.click(&Hit::OnBoard(OnBoard::New(InStage::Waiting)));
    stage.enter("Visa");
    stage.must_show(&["What or whom do you wait for?"]);
    stage.press(&["escape"]);
    assert!(stage.saved().projects.get("visa").is_none());
    stage.click(&Hit::OnBoard(OnBoard::New(InStage::Waiting)));
    stage.enter("Visa");
    stage.enter("the embassy fri");
    let visa = stage.project("visa");
    assert_eq!((visa.state, visa.waiting_for.as_deref()), (Some(InStage::Waiting), Some("the embassy")));
    stage.press(&["u"]);
    assert!(stage.saved().projects.get("visa").is_none());
}

#[test]
fn a_card_is_dragged_to_another_column() {
    let stage = Stage::on_board(SIZES[0]);
    stage.drag(&Hit::Row(card("podcast")), &Hit::OnBoard(OnBoard::Column(InStage::Done)));
    assert_eq!(stage.stage_of("podcast"), Some(InStage::Done));
    stage.drag(&Hit::Row(card("podcast")), &Hit::Row(card("website")));
    assert_eq!(stage.stage_of("podcast"), Some(InStage::Active));
    stage.drag(&Hit::Row(card("podcast")), &Hit::OnBoard(OnBoard::Column(InStage::Waiting)));
    stage.must_show(&["What or whom do you wait for?"]);
    stage.press(&["escape"]);
    assert_eq!(stage.stage_of("podcast"), Some(InStage::Active));
}

#[test]
fn a_card_dropped_outside_stays() {
    let stage = Stage::on_board(SIZES[0]);
    let before = stage.saved().projects;
    let from = stage.place_of(&Hit::Row(card("website")));
    stage.app.drag(from, (60, 0));
    stage.settle();
    stage.must_show(&["Nothing moved"]);
    stage.drag(&Hit::Row(card("website")), &Hit::Row(card("shop")));
    stage.must_show(&["Nothing moved"]);
    assert_eq!(stage.saved().projects.all, before.all);
}

#[test]
fn w_carries_a_card_by_keys() {
    let stage = Stage::on_board(SIZES[0]);
    stage.select(card("podcast"));
    stage.press(&["w", "l", "l", "l"]);
    stage.must_show(&["Move to Done: Podcast"]);
    assert_eq!(stage.stage_of("podcast"), Some(InStage::Idea));
    stage.press(&["enter"]);
    assert_eq!(stage.stage_of("podcast"), Some(InStage::Done));
    stage.press(&["w", "h", "escape"]);
    stage.must_show(&["Nothing moved"]);
    assert_eq!(stage.stage_of("podcast"), Some(InStage::Done));
    stage.press(&["w", "h", "1", "0"]);
    assert_eq!(stage.stage_of("podcast"), Some(InStage::Done));
}

#[test]
fn a_list_below_the_board_becomes_a_project() {
    let stage = Stage::on_board(SIZES[0]);
    stage.must_show(&["Other lists", "Groceries"]);
    stage.press(&["tab"]);
    assert_eq!(stage.selected(), card("groceries"));
    stage.press(&[">"]);
    assert_eq!(stage.stage_of("groceries"), Some(InStage::Idea));
    stage.press(&["u"]);
    assert_eq!(stage.stage_of("groceries"), None);
    stage.drag(&Hit::Row(card("groceries")), &Hit::OnBoard(OnBoard::Column(InStage::Done)));
    assert_eq!(stage.stage_of("groceries"), Some(InStage::Done));
}

#[test]
fn more_than_three_active_say_one_calm_line() {
    for size in SIZES {
        let stage = Stage::on_board(size);
        stage.must_show(&["4 active. Could one of them wait?"]);
        stage.select(card("shop"));
        stage.press(&["<"]);
        assert!(!stage.shows("Could one of them wait"));
        stage.press(&["u", "v"]);
        assert!(!stage.shows("Could one of them wait"));
    }
}

#[test]
fn a_small_window_shows_one_column_and_the_others_with_counts() {
    let stage = Stage::on_board((80, 24));
    stage.select(card("website"));
    stage.must_show(&["Idea 1", "Active 4", "Waiting 1", "Done 1", "Website"]);
    assert!(!stage.shows("Podcast"));
    stage.press(&["h"]);
    stage.must_show(&["Podcast"]);
    assert!(!stage.shows("Website"));
    stage.click(&Hit::OnBoard(OnBoard::Name(InStage::Waiting)));
    assert_eq!(stage.selected(), card("loan"));
    stage.must_show(&["their answer"]);
    let stage = Stage::on_board_with(in_stage("shop", InStage::Active), (80, 24));
    stage.click(&Hit::OnBoard(OnBoard::Name(InStage::Done)));
    stage.must_show(&["Nothing is in Done yet"]);
    assert_eq!(stage.selected(), card("shop"));
}

#[test]
fn enter_opens_the_tasks_and_space_the_brief() {
    let stage = Stage::on_board((80, 24));
    stage.select(card("website"));
    stage.press(&["space"]);
    stage.must_show(&["Open tasks, 1", "Write the first page"]);
    assert!(!stage.shows("Podcast"));
    stage.press(&["escape"]);
    stage.must_show(&["Active 4"]);
    stage.press(&["enter"]);
    assert_eq!(stage.page(), Page::Tasks);
    stage.must_show(&["Write the first page"]);
    stage.press(&["0"]);
    assert!(stage.is_on_board());
    assert_eq!(stage.selected(), card("website"));
}

#[test]
fn the_brief_scrolls_and_goes_to_the_next_card() {
    let stage = Stage::on_projects(130, 24);
    stage.press(&["v"]);
    stage.select(card("work"));
    stage.press(&["space"]);
    stage.must_show(&["Next step"]);
    stage.press(&["shift+j"]);
    assert!(!stage.shows("Next step"));
    stage.press(&["shift+k"]);
    stage.must_show(&["Next step"]);
    let (x, y) = stage.place_of(&Hit::OnBoard(OnBoard::Brief));
    for _ in 0..4 {
        stage.app.scroll(x, y, true);
    }
    stage.settle();
    assert!(!stage.shows("Next step"));
    stage.press(&["j"]);
    assert_eq!(stage.selected(), card("home"));
    stage.must_show(&["Home", "Next step"]);
}

#[test]
fn a_waiting_card_gets_another_day_to_ask() {
    let stage = Stage::on_board(SIZES[0]);
    stage.click(&Hit::OnBoard(OnBoard::AskOn("loan".to_owned())));
    stage.must_show(&["Ask again: Loan", "Enter choose"]);
    stage.press(&["l", "enter"]);
    let loan = stage.project("loan");
    assert_eq!((loan.ask_on, loan.waiting_for.as_deref()), (Some(TODAY + 3.days()), Some("their answer")));
    stage.press(&["u"]);
    assert_eq!(stage.project("loan").ask_on, Some(TODAY + 2.days()));
    stage.select(card("website"));
    stage.press(&["m"]);
    stage.must_show(&["Only a waiting project has a day to ask again"]);
}

#[test]
fn the_form_of_a_project_writes_its_purpose_and_keeps_its_stage() {
    let stage = Stage::on_projects(130, 40);
    stage.press(&["v"]);
    stage.select(card("home"));
    stage.press(&["e"]);
    stage.must_show(&["Stage", "What it is for", "Waits for", "Ask again on"]);
    assert!(!stage.shows("list  "));
    stage.press(&["tab"]);
    stage.app.type_text("A home that needs little care");
    stage.press(&["enter"]);
    let home = stage.project("home");
    assert_eq!(home.purpose.as_deref(), Some("A home that needs little care"));
    assert_eq!((home.state, home.state_is_assumed), (Some(InStage::Active), false));
}

#[test]
fn the_menu_of_a_card_names_the_same_keys() {
    let stage = Stage::on_board(SIZES[0]);
    stage.right_click(&Hit::Row(card("shop")));
    assert_eq!(stage.ui.offered()[..3], ["Next stage", "Stage before", "Its tasks"]);
    stage.press(&["2"]);
    assert_eq!(stage.stage_of("shop"), Some(InStage::Idea));
}

#[test]
fn f_starts_the_next_step_of_a_card_or_says_there_is_none() {
    let stage = Stage::on_board(SIZES[0]);
    stage.select(card("shop"));
    stage.press(&["f"]);
    stage.must_show(&["Shop has no next step"]);
    stage.select(card("website"));
    stage.press(&["f"]);
    stage.must_show(&["Write the first page"]);
}

#[test]
fn older_finished_projects_come_with_z_and_a_long_column_scrolls() {
    let changes = (0..30).flat_map(|at| in_stage(&format!("made{at:02}"), InStage::Done)).collect();
    let stage = Stage::on_board_with(changes, SIZES[0]);
    let shown = || stage.ui.screen().with(|screen| screen.cards_in(InStage::Done).0.len());
    let at_first = shown();
    assert!(at_first < 30);
    stage.press(&["z"]);
    assert_eq!(shown(), 30);
    let first = stage.selected();
    let (x, y) = stage.place_of(&Hit::Row(first.clone()));
    for _ in 0..5 {
        stage.app.scroll(x, y, true);
    }
    stage.settle();
    assert!(!stage.app.text().contains(&stage.selected_title()));
    stage.press(&["shift+g"]);
    assert_ne!(stage.selected(), first);
    assert!(stage.app.text().contains(&stage.selected_title()));
    stage.press(&["g", "g", "z"]);
    assert_eq!(shown(), at_first);
}

#[test]
fn the_cockpit_opens_the_board_on_the_project_to_ask_about() {
    let mut changes = in_stage("shop", InStage::Active);
    changes.extend(named("loan"));
    changes.push(put_to_wait("loan", "their answer", TODAY));
    let stage = Stage::on_board_with(changes, SIZES[0]);
    stage.press(&["v", "1"]);
    stage.click_text("Loan");
    stage.press(&["enter"]);
    assert_eq!(stage.page(), Page::Projects);
    assert!(stage.is_on_board());
    assert_eq!(stage.selected(), card("loan"));
}

#[test]
fn the_board_is_found_by_its_names_from_any_page() {
    for words in ["kanban of projects", "projects board"] {
        let stage = Stage::demo(Page::Cockpit);
        stage.press(&["/"]);
        stage.app.type_text(words);
        stage.settle();
        stage.press(&["enter"]);
        assert!(stage.is_on_board(), "{words}\n{}", stage.app.text());
    }
}

#[test]
fn every_text_of_the_board_is_readable_in_both_themes_at_every_size() {
    let light = "accent = \"#1e66f5\"\nbackground = \"#eff1f5\"\nforeground = \"#4c4f69\"\nred = \"#d20f39\"\n\
        yellow = \"#df8e1d\"\ngreen = \"#40a02b\"\nblue = \"#04a5e5\"\nmuted = \"#8c8fa1\"";
    let rgb = |color: opentui::prelude::Color| life_tui::theme::Rgb(color.r, color.g, color.b);
    for palette in [Palette::default(), Palette::from_colors(light).unwrap()] {
        PALETTE.set(palette);
        for size in SIZES {
            for keys in [&[][..], &["l"], &["w", "l"], &["w", "l", "l"], &["tab"], &["space"]] {
                let stage = Stage::on_board(size);
                stage.press(keys);
                let frame = stage.app.render();
                let places =
                    (2..u32::from(size.1) - 1).flat_map(|y| (0..u32::from(size.0)).map(move |x| (x, y)));
                for (x, y) in places {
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
    PALETTE.set(Palette::default());
}

#[test]
fn the_board_fits_windows_of_every_size() {
    for (width, height) in [(1, 1), (24, 8), (40, 14), (59, 20), (80, 24), (104, 30), (180, 50)] {
        let stage = Stage::on_board((130, 40));
        stage.app.resize(width, height);
        stage.settle();
        for keys in ["space", "escape", "w", "l", "escape", "tab"] {
            stage.press(&[keys]);
        }
        if width >= 40 {
            stage.must_show(&["Groceries"]);
        }
    }
}
