use jiff::civil::{Date, DateTime, date};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use life_agent::agent::Standing;
use life_agent::keys::Keys;
use life_core::capture::RECIPES;
use life_core::library::ItemState;
use life_core::place::Cities;
use life_core::remind::{Snooze, Told};
use life_core::timer::Keeper;
use life_core::views::Views;
use life_core::{Author, Change, Snapshot, Store, demo, fields};
use life_tui::cockpit::OnCockpit;
use life_tui::keys::{Act, SHORTCUTS};
use life_tui::managers::{KNOWN, Managers};
use life_tui::obsidian::Vault;
use life_tui::outside::Outside;
use life_tui::page::Page;
use life_tui::pixels::Squares;
use life_tui::reminder::Answer;
use life_tui::screen::{Hit, RowId};
use life_tui::theme::Palette;
use life_tui::ui::{Assistant, Options, Ui};
use life_tui::voxtype::Voxtype;
use opentui::testing::TestApp;
use std::cell::{Cell, RefCell};
use std::num::NonZero;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::thread;
use std::time::Duration;
use tempfile::TempDir;

mod back;
mod birth;
mod cockpit;
mod countdowns;
mod daemon;
mod daylight;
mod find;
mod goals;
mod habits;
mod health;
mod journal;
mod library;
mod money;
mod mountains;
mod obvious;
mod projects;
mod review;
mod saving;
mod statistics;
mod typed;
mod voice;
mod waiting;
mod window;

use obvious::{DENTIST, PRICING};
const SOME_CITIES: &str = "GB\t+513030-0000731\tEurope/London\n\
    AU\t-3352+15113\tAustralia/Sydney\n\
    UA\t+5026+03031\tEurope/Kyiv\n\
    AQ\t-6640+14001\tAntarctica/DumontDUrville\n\
    AR\t-3436-05827\tAmerica/Argentina/Buenos_Aires";
const TODAY: Date = date(2026, 12, 27);

thread_local! {
    static PALETTE: Cell<Palette> = Cell::new(Palette::default());
    static VOXTYPE: RefCell<Option<Voxtype>> = const { RefCell::new(None) };
    static ZONE: RefCell<TimeZone> = const { RefCell::new(TimeZone::UTC) };
}

fn long_ago() -> Timestamp {
    "2026-12-01T08:00:00Z".parse().unwrap()
}

struct Stage {
    app: TestApp,
    ui: Ui,
    folder: TempDir,
    clock: Rc<Cell<DateTime>>,
    opened: Rc<RefCell<Vec<String>>>,
    shown: Rc<RefCell<Vec<String>>>,
    notified: Rc<RefCell<Vec<String>>>,
}

fn outside(home: PathBuf, shown: Rc<RefCell<Vec<String>>>) -> Outside {
    let vault = home.join("Notes");
    let is_installed = |program: &str| ["tfm", "yazi", "dolphin"].contains(&program);
    let installed: Vec<_> = KNOWN.iter().filter(|one| is_installed(one.program)).copied().collect();
    Outside {
        managers: Arc::new(move || Managers::of(installed.clone(), "tfm.desktop")),
        vaults: Box::new(move || vec![Vault::new("main", &vault)]),
        show: Box::new(move |manager, place| {
            let words = manager.arguments(place).into_iter().map(|word| word.into_string().unwrap());
            shown.borrow_mut().push(format!("{} {}", manager.program, words.collect::<Vec<_>>().join(" ")));
            Ok(())
        }),
        cities: Cities::read(SOME_CITIES, "L Europe/Kyiv Europe/Kiev"),
        ..Outside::untouched(home)
    }
}

impl Stage {
    fn new(width: u16, height: u16, page: Page, fill: bool) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        if fill {
            demo::fill(&mut store, TODAY).unwrap();
            demo::fill_home(&demo::home(folder.path()), TODAY).unwrap();
        }
        Self::with(folder, store, (width, height), page, fill)
    }

    fn with(folder: TempDir, store: Store, (width, height): (u16, u16), page: Page, fill: bool) -> Self {
        let is_new = store.event_count() == 0;
        let app = TestApp::new(width, height);
        let clock = Rc::new(Cell::new(TODAY.at(12, 40, 0, 0)));
        let opened = Rc::new(RefCell::new(Vec::new()));
        let notified = Rc::new(RefCell::new(Vec::new()));
        let home = demo::home(folder.path());
        let shown_folders = Rc::new(RefCell::new(Vec::new()));
        let outside = outside(home, shown_folders.clone());
        let (shown, links, sent) = (clock.clone(), opened.clone(), notified.clone());
        let options = Options {
            clock: Box::new(move || shown.get().to_zoned(ZONE.with_borrow(Clone::clone)).unwrap()),
            palette: Box::new(|| PALETTE.get()),
            open_link: Box::new(move |link| {
                links.borrow_mut().push(link.to_owned());
                Ok(())
            }),
            notify: Box::new(move |title, text| sent.borrow_mut().push(format!("{title}, {text}"))),
            told: Told::in_folder(folder.path().join("state")),
            views: Views::in_folder(folder.path().join("state")),
            keeper: Keeper::in_folder(folder.path().join("state")),
            squares: Squares::default(),
            outside,
            page,
            is_demo: fill,
            watch: None,
            voxtype: VOXTYPE.with_borrow(Clone::clone),
            assistant: Assistant {
                connect: Box::new(|_, _| Err("no agent in this test".to_owned())),
                standing: Arc::new(|_| Standing::Ready("installed".to_owned())),
                keys: Arc::new(Keys::in_memory()),
                program: PathBuf::new(),
                folder: folder.path().join("state"),
            },
        };
        let ui = Ui::new(&app, store, options);
        let stage = Self { app, ui, folder, clock, opened, shown: shown_folders, notified };
        stage.settle();
        if is_new {
            stage.press(&["escape"]);
        }
        stage
    }

    fn demo(page: Page) -> Self {
        Self::new(130, 44, page, true)
    }

    fn empty(page: Page) -> Self {
        Self::new(130, 44, page, false)
    }

    fn settle(&self) {
        self.app.idle(Duration::from_millis(400));
    }

    fn press(&self, keys: &[&str]) {
        for key in keys {
            self.app.press(key);
        }
        self.settle();
    }

    fn enter(&self, text: &str) {
        self.app.type_text(text);
        self.press(&["enter"]);
    }

    fn add(&self, text: &str) {
        self.press(&["a", "ctrl+u"]);
        self.enter(text);
    }

    fn line_with(&self, text: &str) -> String {
        let frame = self.app.text();
        frame
            .lines()
            .find(|line| line.contains(text))
            .unwrap_or_else(|| panic!("no {text:?} in\n{frame}"))
            .to_owned()
    }

    fn shows(&self, text: &str) -> bool {
        self.app.text().contains(text)
    }

    fn saved(&self) -> Snapshot {
        Snapshot::of(&Store::open(self.folder.path(), "desktop").unwrap(), TODAY, TODAY)
    }

    fn saved_events(&self) -> usize {
        life_core::Store::open(self.folder.path(), "reader").unwrap().event_count()
    }

    fn tasks(&self) -> (usize, usize) {
        self.saved().today.tasks_done_and_total()
    }

    fn selected(&self) -> RowId {
        self.ui.screen().with(|screen| screen.selected().cloned().unwrap())
    }

    fn selected_title(&self) -> String {
        self.ui.screen().with(|screen| screen.title_of(screen.selected().unwrap()))
    }

    fn select(&self, id: RowId) {
        self.ui.screen().update(|screen| screen.select(id));
        self.settle();
    }

    fn page(&self) -> Page {
        self.ui.screen().with(|screen| screen.page)
    }

    fn place_of(&self, wanted: &Hit) -> (u16, u16) {
        let (width, height) = self.app.size();
        (0..height)
            .flat_map(|y| (0..width).map(move |x| (x, y)))
            .find(|(x, y)| {
                let hit = self.ui.screen().with(|screen| screen.hit(i32::from(*x), i32::from(*y)));
                hit.as_ref() == Some(wanted)
            })
            .unwrap_or_else(|| panic!("no {wanted:?} in\n{}", self.app.text()))
    }

    fn click(&self, wanted: &Hit) {
        let (x, y) = self.place_of(wanted);
        self.app.click(x, y);
        self.settle();
    }

    fn drag(&self, from: &Hit, to: &Hit) {
        self.app.drag(self.place_of(from), self.place_of(to));
        self.settle();
    }

    fn shown_day(&self) -> Date {
        self.ui.screen().with(|screen| screen.data.journal.day)
    }

    fn shown_month(&self) -> Date {
        self.ui.screen().with(|screen| screen.shown_month())
    }

    fn planned(&self, text: &str) -> Option<Date> {
        let store = Store::open(self.folder.path(), "desktop").unwrap();
        let record = store.records("entry").find(|record| record.fields["text"] == text).unwrap();
        record.fields.get("day").and_then(|day| day.as_str()?.parse().ok())
    }

    fn entry(&self, text: &str) -> RowId {
        let store = Store::open(self.folder.path(), "desktop").unwrap();
        let record = store.records("entry").find(|record| record.fields["text"] == text).unwrap();
        RowId::Entry(record.reference.clone())
    }
}

#[test]
fn every_page_paints_at_every_size_with_and_without_data() {
    for fill in [true, false] {
        let stage = Stage::new(200, 60, Page::Cockpit, fill);
        for (width, height) in [
            (200, 60),
            (160, 45),
            (120, 40),
            (90, 24),
            (89, 24),
            (80, 24),
            (60, 20),
            (40, 12),
            (24, 8),
            (10, 3),
            (1, 1),
        ] {
            stage.app.resize(width, height);
            for page in Page::ALL {
                stage.ui.perform(Act::Go(page));
                for _ in 0..4 {
                    stage.ui.perform(Act::NextPane);
                    stage.app.render();
                }
            }
            stage.ui.perform(Act::Focus);
            stage.app.render();
            stage.ui.perform(Act::Help);
            stage.app.render();
            stage.ui.perform(Act::Close);
            stage.ui.perform(Act::Close);
        }
    }
}

#[test]
fn numbers_letters_and_clicks_change_the_page() {
    let stage = Stage::demo(Page::Cockpit);
    for (number, page) in ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"].into_iter().zip(Page::ALL) {
        stage.press(&[number]);
        assert_eq!(stage.page(), page);
    }
    stage.press(&["shift+l"]);
    assert_eq!(stage.page(), Page::Cockpit);
    stage.press(&["shift+h"]);
    assert_eq!(stage.page(), Page::Projects);
    stage.press(&["escape"]);
    assert_eq!(stage.page(), Page::Cockpit);
    let column = stage.line_with("1 Cockpit").find("Money").unwrap() as u16;
    stage.app.click(column, 1);
    assert_eq!(stage.page(), Page::Money);
}

#[test]
fn the_cockpit_shows_every_area_at_once() {
    let stage = Stage::demo(Page::Cockpit);
    for text in [
        "left of today",
        "Weight",
        "Money",
        "Goals",
        "Habits",
        "Needs you",
        "Look back at the week",
        "Weigh 78 kg",
    ] {
        assert!(stage.shows(text), "{text}\n{}", stage.app.text());
    }
    assert!(stage.line_with("Finish the pricing page").contains("★"));
}

#[test]
fn typing_every_first_step_sets_up_the_control_panel() {
    let stage = Stage::empty(Page::Cockpit);
    for step in
        ["weight 82.4", "balance bank 900 usd", "goal Spanish 0..500 words", "habit Read 20 pages, in bed"]
    {
        let is_offered =
            |stage: &Stage| stage.app.text().lines().any(|line| line.contains(&format!("›  {step}")));
        assert!(is_offered(&stage), "{step}\n{}", stage.app.text());
        stage.add(&if step.starts_with("goal") { format!("{step} @06-01") } else { step.to_owned() });
        assert!(!is_offered(&stage), "{step}\n{}", stage.app.text());
    }
    stage.click(&Hit::OnCockpit(OnCockpit::StepTo(stage.saved().today.goals[0].reference.clone())));
    stage.enter("Find a teacher");
    assert!(!stage.shows("Start here") && stage.shows("Everything is under control"));
}

#[test]
fn start_here_has_a_first_question_for_the_assistant_and_a_click_writes_it() {
    for size in [(80, 24), (130, 40), (130, 44)] {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, false);
        assert!(
            stage.shows("or press c and ask: What first today?") || stage.shows("or c and ask"),
            "{size:?}\n{}",
            stage.app.text()
        );
        stage.click(&Hit::OnCockpit(OnCockpit::Ask("What first today?")));
        assert!(stage.ui.is_window_open());
        assert_eq!(stage.ui.asked_text(), "What first today?");
        stage.press(&["ctrl+c"]);
        stage.app.type_text("half a line");
        stage.press(&["ctrl+l"]);
        stage.click(&Hit::OnCockpit(OnCockpit::Ask("What first today?")));
        assert_eq!(stage.ui.asked_text(), "half a line");
    }
}

#[test]
fn an_empty_app_says_how_to_start_on_every_page() {
    let stage = Stage::empty(Page::Cockpit);
    assert!(stage.shows("Press a to add the first thing") && stage.shows("Start here"));
    for (page, hint) in [
        (Page::Goals, "What do you want in the years ahead?"),
        (Page::Health, "Start with this one. A tape and one minute"),
        (Page::Money, "balance bank 1200 usd"),
        (Page::Library, "book Dune"),
        (Page::Review, "What went well?"),
    ] {
        stage.ui.perform(Act::Go(page));
        stage.settle();
        assert!(stage.shows(hint), "{page:?}\n{}", stage.app.text());
    }
}

#[test]
fn empty_goals_say_the_next_step_in_a_small_window() {
    let stage = Stage::new(80, 24, Page::Goals, false);
    stage.press(&["v"]);
    assert!(stage.shows("Your first goal") && stage.shows("goal Learn Spanish 0..500 words"));
    assert!(stage.shows("habit Learn words, after"), "{}", stage.app.text());
    stage.add("habit Read, in bed");
    assert!(stage.shows("Goals and habits") && !stage.shows("Your first goal"));
}

#[test]
fn space_finishes_a_task_and_u_brings_it_back() {
    let stage = Stage::demo(Page::Cockpit);
    let before = stage.tasks();
    stage.press(&["space"]);
    assert!(stage.line_with("Finish the pricing page").contains("×"));
    assert_eq!(stage.tasks(), (before.0 + 1, before.1));
    stage.press(&["u"]);
    assert!(stage.line_with("Finish the pricing page").contains("★"));
    assert_eq!(stage.tasks(), before);
    stage.press(&["ctrl+r"]);
    assert_eq!(stage.tasks(), (before.0 + 1, before.1));
}

#[test]
fn focus_moves_on_to_the_next_task_and_ends_with_all_done() {
    let stage = Stage::empty(Page::Cockpit);
    stage.add("First");
    stage.add("Second");
    stage.press(&["f"]);
    assert_eq!(stage.selected_title(), "Second");
    stage.press(&["home", "space"]);
    assert_eq!(stage.selected_title(), "Second");
    stage.press(&["space"]);
    assert!(stage.shows("Enter starts it") && !stage.is_done("Second"));
    stage.press(&["enter", "space"]);
    assert!(stage.is_done("Second") && stage.shows("All done"), "{}", stage.app.text());
    stage.press(&["escape", "escape"]);
    assert!(stage.shows("1 Cockpit"));
}

#[test]
fn vim_sequences_move_and_drop() {
    let stage = Stage::demo(Page::Cockpit);
    stage.app.type_text("gg");
    assert_eq!(stage.selected_title(), "Call with Marta");
    stage.app.type_text("G");
    assert_eq!(stage.selected_title(), "Marta");
    stage.app.type_text("k");
    assert!(matches!(stage.selected(), RowId::Goal(_)));
    stage.app.type_text("ggjjj");
    assert_eq!(stage.selected_title(), "Send the invoice to Acme");
    stage.app.type_text("d");
    assert!(stage.line_with("Send the invoice to Acme").contains("!"));
    stage.app.type_text("d");
    stage.settle();
    assert!(!stage.saved().today.entries.iter().any(|entry| entry.text == "Send the invoice to Acme"));
    assert!(stage.shows("Dropped: Send the invoice to Acme"));
}

#[test]
fn tab_and_h_l_walk_through_the_panels() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["tab"]);
    assert!(matches!(stage.selected(), RowId::Need(..)));
    stage.press(&["l"]);
    assert!(matches!(stage.selected(), RowId::Habit(_)));
    stage.press(&["tab"]);
    assert!(matches!(stage.selected(), RowId::Goal(_)));
    stage.press(&["tab"]);
    assert!(matches!(stage.selected(), RowId::Countdown(_)));
    stage.press(&["tab"]);
    assert_eq!(stage.selected_title(), "Finish the pricing page");
    stage.press(&["h"]);
    assert!(matches!(stage.selected(), RowId::Countdown(_)));
}

#[test]
fn every_hotkey_does_the_same_on_a_russian_layout() {
    let after = |page: Page, before: &str, keys: &str| {
        let stage = Stage::demo(page);
        stage.wait_for_files();
        stage.app.feed(before.as_bytes());
        stage.wait_for_files();
        let untouched = stage.app.text();
        stage.app.feed(keys.as_bytes());
        stage.wait_for_files();
        (untouched, stage.app.text())
    };
    let compare = |(page, before, english, russian): &(Page, &str, &str, &str)| {
        let (untouched, expected) = after(*page, before, english);
        let (_, shown) = after(*page, before, russian);
        assert!(expected != untouched, "{english} does nothing");
        assert!(shown == expected, "{russian} is not {english}\n{shown}\n{expected}");
    };
    let every_key = [
        (Page::Cockpit, "", "L", "Д"),
        (Page::Journal, "", "H", "Р"),
        (Page::Cockpit, "", "j", "о"),
        (Page::Cockpit, "", "k", "л"),
        (Page::Cockpit, "", "l", "д"),
        (Page::Cockpit, "", "h", "р"),
        (Page::Cockpit, "", "gg", "пп"),
        (Page::Cockpit, "", "G", "П"),
        (Page::Cockpit, "", "g", "п"),
        (Page::Cockpit, "", "f", "а"),
        (Page::Cockpit, "", "a", "ф"),
        (Page::Cockpit, "", "o", "щ"),
        (Page::Cockpit, "", "x", "ч"),
        (Page::Cockpit, "", "i", "ш"),
        (Page::Cockpit, "", "e", "у"),
        (Page::Cockpit, "", "dd", "вв"),
        (Page::Cockpit, "dd", "u", "г"),
        (Page::Cockpit, "j", "!", "!"),
        (Page::Cockpit, "", ">", "Ю"),
        (Page::Cockpit, "jjjj", "t", "е"),
        (Page::Cockpit, "", "C", "С"),
        (Page::Cockpit, "", "E", "У"),
        (Page::Cockpit, "E", ">", "Ю"),
        (Page::Cockpit, "!", "!", "!"),
        (Page::Cockpit, "!", "i", "ш"),
        (Page::Cockpit, "", "z", "я"),
        (Page::Cockpit, "", "zlon\r", "ядщт\r"),
        (Page::Cockpit, "z51.5 -0.1\r", "z", "я"),
        (Page::Cockpit, "z51.5 -0.1\rz", "i", "ш"),
        (Page::Health, "j", "k", "л"),
        (Page::Health, "k", "j", "о"),
        (Page::Health, "", "l", "д"),
        (Page::Health, "l", "h", "р"),
        (Page::Health, "jj", "gg", "пп"),
        (Page::Health, "", "o", "щ"),
        (Page::Health, "", "T", "Е"),
        (Page::Health, "", "dd", "вв"),
        (Page::Health, "", "i", "ш"),
        (Page::Health, "ggjjjjl ", "102.5\t", "102ю5\t"),
        (Page::Health, "", "S", "Ы"),
        (Page::Health, "S", "S", "Ы"),
        (Page::Health, "k", "z", "я"),
        (Page::Health, "", "O", "Щ"),
        (Page::Health, "", "r", "к"),
        (Page::Health, "gglk ", "23:30-7:05\r", "23Ж30-7Ж05\r"),
        (Page::Library, "G", "r", "к"),
        (Page::Library, "", "j", "о"),
        (Page::Library, "j", "k", "л"),
        (Page::Library, "", "l", "д"),
        (Page::Library, "l", "h", "р"),
        (Page::Library, "", "<", "Б"),
        (Page::Library, "j", "o", "щ"),
        (Page::Library, "", "w", "ц"),
        (Page::Library, "", "r4", "к4"),
        (Page::Goals, "v", "l", "д"),
        (Page::Goals, "vl", "h", "р"),
        (Page::Goals, "vlj", "!", "!"),
        (Page::Goals, "vlj", "t", "е"),
        (Page::Goals, "v", "ACall Anna\r", "ФCall Anna\r"),
        (Page::Goals, "vl", "oCall Anna\r", "щCall Anna\r"),
        (Page::Goals, "v", "gl", "пд"),
        (Page::Goals, "vl", "gl", "пд"),
        (Page::Goals, "v\t\tjjj", "X", "Ч"),
        (Page::Goals, "v\t\tjjj", "+", "+"),
        (Page::Goals, "v\t\tjjj", "-", "-"),
        (Page::Goals, "v\t\t", "J", "О"),
        (Page::Goals, "v\t\tj", "K", "Л"),
        (Page::Goals, "v\t\tl", "h", "р"),
        (Page::Goals, "v\t\tl", "k", "л"),
        (Page::Goals, "v\t\tl", "[", "х"),
        (Page::Goals, "v\t\tlk", "t", "е"),
        (Page::Goals, "v\t\tlk", "j", "о"),
        (Page::Goals, "v\t\tlk", "x", "ч"),
        (Page::Goals, "v\t\tl", "gg", "пп"),
        (Page::Goals, "v\t\t\t\t", "!", "!"),
        (Page::Review, "", "v", "м"),
        (Page::Money, "", "[", "х"),
        (Page::Money, "[[", "]", "ъ"),
        (Page::Money, "", "w", "ц"),
        (Page::Review, "", "b", "и"),
        (Page::Review, "", "h", "р"),
        (Page::Review, "", "k", "л"),
        (Page::Review, "kk", "j", "о"),
        (Page::Review, "kk", "t", "е"),
        (Page::Review, "", "gd", "пв"),
        (Page::Review, " a\rb\rc\r", "o", "щ"),
        (Page::Library, "", "gx", "пч"),
        (Page::Projects, "", "l", "д"),
        (Page::Projects, "l", "gl", "пд"),
        (Page::Projects, "l", "y", "н"),
        (Page::Projects, "l", "o", "щ"),
        (Page::Projects, "l", "S", "Ы"),
        (Page::Projects, "l", "dd", "вв"),
        (Page::Projects, "", "v", "м"),
        (Page::Projects, "v", ">", "Ю"),
        (Page::Projects, "v", "<", "Б"),
        (Page::Projects, "", "+", "+"),
        (Page::Projects, "", "i", "ш"),
        (Page::Cockpit, "aWalk every day\r", "n", "т"),
        (Page::Cockpit, "aWalk every day\rml", "e", "у"),
        (Page::Cockpit, "", "?", ","),
        (Page::Cockpit, "jj", "gl", "пд"),
        (Page::Cockpit, "", "M", "Ь"),
        (Page::Cockpit, "", "p", "з"),
        (Page::Cockpit, "", "#", "№"),
        (Page::Tasks, "", "/", "."),
        (Page::Tasks, "h", "O", "Щ"),
        (Page::Tasks, "", "z", "я"),
        (Page::Tasks, "", "Z", "Я"),
        (Page::Tasks, "", "S", "Ы"),
        (Page::Tasks, "", "V", "М"),
        (Page::Tasks, "", "M", "Ь"),
        (Page::Tasks, "", "p", "з"),
        (Page::Tasks, "", "#", "№"),
        (Page::Tasks, "", "}", "Ъ"),
        (Page::Tasks, "}", "{", "Х"),
        (Page::Tasks, "hG", "o", "щ"),
        (Page::Tasks, "hjjjjjj", "J", "О"),
        (Page::Tasks, "hjjjjjjj", "K", "Л"),
        (Page::Tasks, "hjjjjjjjj", "J", "О"),
        (Page::Tasks, "hjjjjjjjjj", "K", "Л"),
        (Page::Tasks, "", "v", "м"),
        (Page::Tasks, "", "w", "ц"),
        (Page::Tasks, "v", "wl", "цд"),
        (Page::Tasks, "v", "J", "О"),
        (Page::Tasks, "v", "a", "ф"),
        (Page::Tasks, "vv", "S", "Ы"),
        (Page::Tasks, "vv", "wk\r", "цл\r"),
        (Page::Tasks, "vvgg", "ki", "лш"),
        (Page::Tasks, "vvv", "J", "О"),
        (Page::Tasks, "vvv", "K", "Л"),
        (Page::Tasks, "vvv", "+", "+"),
        (Page::Tasks, "vvv+", "-", "-"),
        (Page::Tasks, "vvv", "wl", "цд"),
        (Page::Tasks, "vvv", "<", "Б"),
        (Page::Tasks, "vvv", "P", "З"),
        (Page::Tasks, "vvv", "]", "ъ"),
        (Page::Tasks, "vvv", "[", "х"),
        (Page::Tasks, "vvv", "(", "("),
        (Page::Tasks, "vvv", ")", ")"),
        (Page::Tasks, "vvv", "gd", "пв"),
        (Page::Calendar, "", "v", "м"),
        (Page::Calendar, "", "l", "д"),
        (Page::Calendar, "", "j", "о"),
        (Page::Calendar, "", "[", "х"),
        (Page::Calendar, "", "]", "ъ"),
        (Page::Calendar, "", "}", "Ъ"),
        (Page::Calendar, "}}", "{", "Х"),
        (Page::Calendar, "", "P", "З"),
        (Page::Calendar, "", "S", "Ы"),
        (Page::Calendar, "", "z", "я"),
        (Page::Calendar, "", "J", "О"),
        (Page::Calendar, "", "K", "Л"),
        (Page::Calendar, "", "+", "+"),
        (Page::Calendar, "", "=", "="),
        (Page::Calendar, "+", "-", "-"),
        (Page::Calendar, "}", "w", "ц"),
        (Page::Calendar, "}", "<", "Б"),
        (Page::Calendar, "llll", "t", "е"),
        (Page::Calendar, "", "gg", "пп"),
        (Page::Calendar, "", "G", "П"),
        (Page::Calendar, "", "gd", "пв"),
        (Page::Cockpit, "f", "f", "а"),
        (Page::Cockpit, "f", "v", "м"),
        (Page::Cockpit, "f", "s", "ы"),
        (Page::Cockpit, "f", "b", "и"),
        (Page::Cockpit, "fb", "n", "т"),
        (Page::Cockpit, "fb", "0", "0"),
        (Page::Cockpit, "f", "+", "+"),
        (Page::Cockpit, "f\t", "v", "м"),
        (Page::Cockpit, "f\t", "h", "р"),
        (Page::Cockpit, "f\th", "l", "д"),
        (Page::Cockpit, "f\t", "[", "х"),
        (Page::Cockpit, "f\t", "S", "Ы"),
        (Page::Cockpit, "f\t", "dd", "вв"),
        (Page::Cockpit, "f\t", "gd", "пв"),
    ];
    let at_once = thread::available_parallelism().map_or(4, NonZero::get);
    thread::scope(|scope| {
        for share in every_key.chunks(every_key.len().div_ceil(at_once)) {
            scope.spawn(move || share.iter().for_each(compare));
        }
    });
}

#[test]
fn ctrl_keys_and_quit_work_on_a_russian_layout() {
    const CTRL_R: &[u8] = b"\x1b[1082::114;5u";
    const CTRL_C: &[u8] = b"\x1b[1089::99;5u";
    let stage = Stage::demo(Page::Cockpit);
    let total = stage.tasks().1;
    stage.app.feed("ввг".as_bytes());
    assert_eq!(stage.tasks().1, total);
    stage.app.feed(CTRL_R);
    assert_eq!(stage.tasks().1, total - 1);
    stage.app.feed("ф".as_bytes());
    assert!(stage.ui.is_typing());
    stage.app.feed(CTRL_C);
    assert!(!stage.ui.is_typing());
    stage.app.feed("й".as_bytes());
    assert!(stage.app.is_quitting());
}

#[test]
fn russian_text_is_saved_as_typed() {
    let stage = Stage::demo(Page::Cockpit);
    stage.app.feed("фПозвонить Юле, забрать ёлку".as_bytes());
    assert_eq!(stage.ui.capture_text(), "Позвонить Юле, забрать ёлку");
    stage.press(&["enter"]);
    assert!(stage.saved().today.entries.iter().any(|entry| entry.text == "Позвонить Юле, забрать ёлку"));
}

#[test]
fn adding_previews_what_the_text_means_and_saves_it() {
    let stage = Stage::demo(Page::Health);
    stage.select(RowId::Measure("weight".to_owned()));
    stage.press(&["a"]);
    assert_eq!(stage.ui.capture_text(), "weight ");
    stage.app.type_text("80.2");
    assert_eq!(stage.ui.capture_preview(), "measurement: Weight 80.2 kg, today");
    stage.press(&["enter"]);
    assert!(!stage.ui.is_typing());
    assert_eq!(stage.saved().health.weight.unwrap().value, 80.2);
    assert!(stage.shows("80.2 kg"));
}

#[test]
fn tab_completes_the_word_and_enter_saves_the_line() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.app.type_text("we");
    stage.settle();
    assert!(stage.line_with("› we").contains("› weight"), "the rest of the word is shown after the cursor");
    assert!(stage.shows("last time") && stage.line_with("last time").contains("Tab"));
    stage.press(&["tab"]);
    assert_eq!(stage.ui.capture_text(), "weight ");
    assert!(!stage.shows("last time"));
    stage.enter("80.2");
    assert_eq!(stage.saved().health.weight.unwrap().value, 80.2);
}

#[test]
fn enter_saves_what_was_typed_unless_a_suggestion_was_picked() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.enter("bo");
    assert!(stage.saved().today.entries.iter().any(|entry| entry.text == "bo"));
    stage.press(&["a"]);
    stage.app.type_text("bo");
    stage.press(&["down"]);
    assert!(stage.line_with("› bo").contains("› body-fat"));
    stage.press(&["enter"]);
    assert_eq!(stage.ui.capture_text(), "body-fat ");
    assert!(stage.ui.is_typing());
}

#[test]
fn arrows_and_ctrl_keys_walk_through_the_suggestions_on_both_layouts() {
    let stage = Stage::demo(Page::Cockpit);
    for (keys, picked) in [
        (&["down", "tab"][..], "@tomorrow"),
        (&["up", "tab"], "@fri"),
        (&["ctrl+n", "ctrl+n", "ctrl+p", "tab"], "@tomorrow"),
        (&["ctrl+т", "right"], "@tomorrow"),
        (&["down", "shift+tab", "tab"], "@today"),
    ] {
        stage.press(&["a", "ctrl+u"]);
        stage.app.type_text("Call Anna @");
        stage.press(keys);
        assert_eq!(stage.ui.capture_text(), format!("Call Anna {picked} "), "{keys:?}");
        stage.press(&["escape"]);
    }
}

#[test]
fn tab_on_an_empty_line_shows_every_command() {
    let stage = Stage::new(130, 48, Page::Cockpit, true);
    stage.press(&["a", "tab"]);
    for recipe in RECIPES.iter().filter(|recipe| !recipe.word.is_empty()) {
        assert!(stage.shows(recipe.example), "no {:?} in\n{}", recipe.example, stage.app.text());
    }
    stage.press(&["tab"]);
    assert_eq!(stage.ui.capture_text(), "weight ");
}

#[test]
fn a_line_typed_on_the_russian_layout_is_repaired_with_tab() {
    let stage = Stage::demo(Page::Cockpit);
    stage.app.feed("фцушпре 80ю2".as_bytes());
    stage.settle();
    assert!(stage.shows("weight 80.2") && stage.shows("typed on the Russian layout"));
    stage.press(&["tab", "enter"]);
    assert_eq!(stage.saved().health.weight.unwrap().value, 80.2);
}

#[test]
fn old_text_and_the_middle_of_a_line_are_edited_without_suggestions() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["i", "ctrl+u"]);
    stage.app.type_text("we");
    stage.press(&["tab"]);
    assert_eq!(stage.ui.capture_text(), "we");
    stage.press(&["escape", "a"]);
    stage.app.type_text("we");
    stage.press(&["left", "tab"]);
    assert_eq!(stage.ui.capture_text(), "we");
    assert!(!stage.shows("last time"));
    stage.press(&["right"]);
    assert!(stage.shows("last time"));
}

#[test]
fn suggestions_fit_every_window() {
    for (width, height) in [(24, 8), (40, 12), (60, 16), (80, 24), (130, 44)] {
        let stage = Stage::new(width, height, Page::Cockpit, true);
        stage.press(&["a", "tab"]);
        for _ in 0..20 {
            stage.press(&["down"]);
        }
        stage.press(&["ctrl+u"]);
        stage.app.type_text("Call Anna about the pricing page and the next release @to");
        stage.settle();
        let frame = stage.app.text();
        assert!(frame.lines().all(|line| line.chars().count() <= usize::from(width)), "{width}x{height}");
        stage.press(&["tab"]);
        assert!(stage.ui.capture_text().ends_with("@today "), "{width}x{height}");
    }
}

#[test]
fn an_unfinished_line_explains_itself() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["a"]);
    stage.app.type_text("goal");
    assert!(stage.ui.capture_preview().contains("press Enter for a form"));
    stage.app.type_text(" planning");
    let preview = stage.ui.capture_preview();
    assert!(preview.starts_with("By when? Add a day, or press Enter for a form"), "{preview}");
}

#[test]
fn escape_leaves_typing_without_saving_and_letters_do_not_act_as_shortcuts() {
    let stage = Stage::demo(Page::Cockpit);
    let before = stage.saved();
    stage.press(&["a"]);
    stage.app.type_text("quit dd u 3");
    stage.press(&["escape"]);
    assert_eq!(stage.saved(), before);
    assert!(!stage.app.is_quitting() && !stage.ui.is_typing());
    assert_eq!(stage.page(), Page::Cockpit);
}

#[test]
fn editing_starts_from_the_old_text() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["i"]);
    stage.enter(" today");
    assert!(stage.saved().today.entries.iter().any(|entry| entry.text == "Finish the pricing page today"));
}

#[test]
fn a_new_goal_can_be_filled_in_as_a_form() {
    let stage = Stage::empty(Page::Goals);
    stage.press(&["v", "a"]);
    stage.press(&["enter"]);
    assert!(stage.shows("New goal") && stage.shows("If-then plan"));
    stage.app.type_text("Learn Spanish");
    stage.press(&["enter"]);
    assert!(stage.ui.is_typing(), "a goal without a target must not be saved");
    assert!(stage.ui.form_hint().unwrap().contains("is needed"), "{:?}", stage.ui.form_hint());
    stage.app.type_text("500");
    stage.press(&["tab", "tab"]);
    stage.app.type_text("j");
    stage.press(&["backspace", "shift+tab"]);
    stage.app.type_text("2027-06-01");
    stage.press(&["enter"]);
    assert!(!stage.ui.is_typing(), "{:?}\n{}", stage.ui.form_hint(), stage.app.text());
    let goal = stage.saved().today.goals.remove(0);
    assert_eq!((goal.title.as_str(), goal.measure.as_str()), ("Learn Spanish", "learn-spanish"));
    assert_eq!((goal.target, goal.due), (500.0, date(2027, 6, 1)));
}

#[test]
fn a_form_changes_only_what_was_typed_and_can_clear_a_field() {
    let stage = Stage::demo(Page::Goals);
    stage.press(&["v"]);
    assert_eq!(stage.selected_title(), "Launch the product");
    stage.press(&["i"]);
    stage.press(&["ctrl+u"]);
    stage.app.type_text("Ship the product");
    stage.press(&["shift+tab", "ctrl+u", "enter"]);
    let goal = stage.saved().today.goals.remove(0);
    assert_eq!((goal.title.as_str(), goal.plan, goal.target), ("Ship the product", None, 8.0));
    stage.press(&["i", "escape"]);
    assert!(!stage.ui.is_typing());
    stage.press(&["i", "enter"]);
    assert!(stage.shows("Nothing changed"));
}

#[test]
fn a_row_shows_its_list_length_details_and_subtasks() {
    for (width, page) in [(300, Page::Cockpit), (130, Page::Journal)] {
        let stage = Stage::new(width, 60, page, true);
        let row = stage.line_with("★  Finish the pricing page");
        for part in ["1/3", "1h30m", "≡", "Work"] {
            assert!(row.contains(part), "no {part:?} on {page:?} in {row:?}");
        }
        if page == Page::Cockpit {
            assert!(!stage.shows("Write the headline"));
            continue;
        }
        let finished = stage.line_with("Write the headline");
        assert!(finished.contains("×  Write the headline") && !finished.contains("Work"), "{finished}");
        assert!(stage.line_with("Compare the three plans").contains("◦  Compare the three plans"));
        assert!(stage.line_with("Send the invoice to Acme").contains("!  Send the invoice"));
    }
}

#[test]
fn a_new_list_is_made_while_typing_and_offered_the_next_time() {
    let stage = Stage::demo(Page::Journal);
    stage.press(&["a"]);
    stage.app.type_text("Learn five chords ~music/guitar #evening !low for 20m");
    stage.settle();
    for part in ["in the new list Music", "#evening   low priority", "today"] {
        assert!(stage.shows(part), "no {part:?} in\n{}", stage.app.text());
    }
    stage.press(&["enter"]);
    assert_eq!(stage.selected_title(), "Learn five chords");
    let row = stage.line_with("!  Learn five chords");
    assert!(row.contains("20m") && row.contains("Music") && row.contains("#evening"), "{row}");
    let tasks = stage.saved().tasks;
    assert_eq!(tasks.list("music").unwrap().sections, ["Guitar"]);
    stage.press(&["a"]);
    stage.app.type_text("Buy strings Ёьг");
    stage.press(&["tab"]);
    assert_eq!(stage.ui.capture_text(), "Buy strings ~music ");
    stage.press(&["escape", "u"]);
    assert_eq!(stage.saved().tasks.list("music"), None, "the list goes away together with its task");
}

#[test]
fn subtasks_are_added_one_after_another_and_finished_with_their_task() {
    let stage = Stage::empty(Page::Journal);
    stage.add("Plan the trip");
    stage.press(&["A"]);
    assert!(stage.shows("Subtask of Plan the trip"));
    for subtask in ["Buy tickets", "Book a room !high"] {
        stage.enter(subtask);
        assert!(stage.ui.is_typing(), "the next subtask can be typed at once");
    }
    stage.press(&["escape"]);
    assert!(stage.line_with("Plan the trip").contains("0/2"));
    stage.press(&["j", "space"]);
    assert_eq!(stage.selected_title(), "Buy tickets");
    assert!(stage.line_with("Plan the trip").contains("1/2"));
    assert_eq!(stage.tasks(), (0, 1), "subtasks are not counted as tasks of the day");
    stage.press(&["Ф"]);
    assert!(stage.shows("Subtask of Plan the trip"), "a subtask gets a neighbour, not a child");
    stage.press(&["escape", "k", "space"]);
    let trip = stage.saved().today.entries.remove(0);
    assert_eq!((trip.subtasks_done_and_total(), stage.tasks()), ((2, 2), (1, 1)));
    stage.press(&["u"]);
    assert_eq!(stage.saved().today.entries[0].subtasks_done_and_total(), (1, 2));
}

#[test]
fn a_subtask_with_its_own_day_names_its_task() {
    let stage = Stage::empty(Page::Journal);
    stage.add("Plan the trip");
    stage.press(&["A"]);
    stage.enter("Buy tickets tomorrow");
    stage.press(&["escape"]);
    assert!(stage.line_with("Buy tickets").contains("‹ Plan the trip"));
    stage.press(&["l"]);
    assert!(stage.line_with("•  Buy tickets").contains("‹ Plan the trip"));
}

#[test]
fn only_a_task_gets_subtasks() {
    let stage = Stage::empty(Page::Journal);
    stage.press(&["A"]);
    assert!(!stage.ui.is_typing() && stage.shows("Choose a task first"));
    stage.add("9:30 Dentist");
    stage.press(&["A"]);
    assert!(!stage.ui.is_typing());
}

#[test]
fn a_task_without_a_date_waits_in_the_journal_until_it_is_brought_to_today() {
    let stage = Stage::new(130, 66, Page::Journal, true);
    assert!(stage.shows("no date"));
    let tap = stage.saved().tasks.open.into_iter().find(|entry| entry.text == "Fix the kitchen tap").unwrap();
    stage.select(RowId::Entry(tap.reference.clone()));
    stage.press(&["t"]);
    assert!(stage.saved().today.entries.iter().any(|entry| entry.reference == tap.reference));
}

#[test]
fn the_form_edits_every_part_of_a_task() {
    let stage = Stage::demo(Page::Cockpit);
    stage.select(RowId::Entry("pricing-page".to_owned()));
    stage.press(&["e"]);
    assert!(stage.shows("Task") && !stage.shows("Entry"));
    for label in ["How long", "Priority", "List", "Section", "Tags", "Details"] {
        assert!(stage.shows(label), "no {label:?} in\n{}", stage.app.text());
    }
    assert!(stage.shows("one price each. ⏎ Ask Olga for the photo."));
    let fill = |downs: usize, text: &str| {
        for _ in 0..downs {
            stage.press(&["tab"]);
        }
        stage.press(&["ctrl+u"]);
        stage.app.type_text(text);
    };
    fill(6, "2h");
    fill(2, "medium");
    fill(1, "Product launch");
    fill(1, "Texts");
    fill(1, "Deep work, calls");
    stage.press(&["enter"]);
    let task = stage.saved().today.entries.into_iter().find(|entry| entry.top).unwrap();
    assert_eq!((task.minutes, task.priority.unwrap().name()), (Some(120), "medium"));
    assert_eq!((task.list.as_deref(), task.section.as_deref()), (Some("product-launch"), Some("Texts")));
    assert_eq!(task.tags, ["deep-work", "calls"]);
    assert_eq!(task.details.unwrap(), "Three plans, one price each.\nAsk Olga for the photo.");
    assert_eq!(stage.saved().tasks.list("product-launch").unwrap().title, "Product launch");
}

#[test]
fn leaving_a_list_leaves_its_section_too() {
    let stage = Stage::demo(Page::Cockpit);
    stage.select(RowId::Entry("pricing-page".to_owned()));
    stage.press(&["e"]);
    for _ in 0..9 {
        stage.press(&["tab"]);
    }
    stage.press(&["ctrl+u", "enter"]);
    let task = stage.saved().today.entries.into_iter().find(|entry| entry.top).unwrap();
    assert_eq!((task.list, task.section), (None, None));
}

#[test]
fn a_list_is_made_from_a_line_or_a_form() {
    let stage = Stage::empty(Page::Cockpit);
    stage.add("list Work: To do, Waiting");
    stage.add("list");
    assert!(stage.shows("New list"));
    stage.app.type_text("Home repairs");
    stage.press(&["enter"]);
    let titles: Vec<String> = stage.saved().tasks.lists.into_iter().map(|list| list.title).collect();
    assert_eq!(titles, ["Work", "Home repairs"]);
    assert!(stage.saved().tasks.list("home-repairs").is_some());
}

#[test]
fn the_task_form_fits_a_small_window() {
    let stage = Stage::new(80, 24, Page::Cockpit, true);
    stage.select(RowId::Entry("pricing-page".to_owned()));
    stage.press(&["e"]);
    for label in ["Type", "Details", "Tab next, Enter save"] {
        assert!(stage.shows(label), "no {label:?} in\n{}", stage.app.text());
    }
}

#[test]
fn a_long_explanation_never_hides_a_field_of_a_small_form() {
    let stage = Stage::new(80, 24, Page::Cockpit, true);
    stage.add("Call Olga every day");
    stage.press(&["e"]);
    while !stage.ui.form_hint().unwrap().contains("every 3 days") {
        stage.press(&["tab"]);
    }
    stage.press(&["ctrl+u"]);
    stage.app.type_text("every 2 months on last fri until 2028-06-01");
    let labels = ["Type", "Text", "Day", "Month", "Time", "How long", "Most important", "Priority", "List"];
    let more =
        ["Section", "Tags", "Goal", "Details", "Repeats", "Remind me", "until 1 June 2028", "Tab next"];
    for label in labels.iter().chain(&more) {
        assert!(stage.shows(label), "no {label:?} in\n{}", stage.app.text());
    }
}

#[test]
fn leftovers_can_be_planned_finished_or_cleared_at_once() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["shift+c"]);
    assert!(stage.saved().today.leftovers.is_empty());
    stage.press(&["u"]);
    let before = stage.saved().today;
    assert_eq!(before.leftovers.len(), 2);
    stage.select(RowId::Leftover(before.leftovers[0].reference.clone()));
    stage.press(&["t"]);
    let after = stage.saved().today;
    assert_eq!((after.leftovers.len(), after.entries.len()), (1, before.entries.len() + 1));
}

#[test]
fn the_clock_never_covers_the_page_names() {
    for width in [60, 80, 82, 84, 88, 90, 92, 94, 96, 130] {
        let stage = Stage::new(width, 30, Page::Cockpit, true);
        let frame = stage.app.text();
        let header = frame.lines().find(|line| line.contains("1 Cockpit")).unwrap();
        assert!(header.contains(" 12:40"), "{width}: {header}");
        assert!(header.contains("9 Review ") || header.contains("8  9 "), "{width}: {header}");
    }
}

#[test]
fn a_habit_is_checked_from_the_list() {
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["tab", "tab", "space"]);
    assert!(stage.saved().today.habits[0].done_today);
    stage.press(&[">"]);
    assert!(stage.shows("That works on tasks, events and notes"));
}

#[test]
fn the_journal_turns_its_pages_and_comes_back() {
    let stage = Stage::new(130, 66, Page::Journal, true);
    assert!(stage.shows("Sunday") && stage.shows("Later") && stage.shows("Renew the passport"));
    stage.press(&["l"]);
    assert!(stage.shows("Monday") && stage.selected_title() == "Order the test prints");
    stage.press(&["h", "h"]);
    assert!(stage.shows("Saturday") && stage.shows("Reply to the landlord"));
    stage.press(&["escape"]);
    assert!(stage.shows("Sunday") && stage.page() == Page::Journal);
    stage.press(&["escape"]);
    assert_eq!(stage.page(), Page::Cockpit);
}

#[test]
fn a_plan_for_later_can_be_pulled_into_today() {
    let stage = Stage::empty(Page::Journal);
    stage.add("Renew the passport @2027-03");
    assert!(stage.shows("in Mar 2027"));
    stage.press(&["t"]);
    let saved = stage.saved();
    assert_eq!((saved.journal.later.len(), saved.today.entries.len()), (0, 1));
    assert_eq!(saved.today.entries[0].month, None);
}

#[test]
fn paying_a_bill_writes_the_expense_and_plans_the_next_one() {
    let stage = Stage::demo(Page::Cockpit);
    let need = stage.saved().needs.remove(0);
    stage.select(RowId::Need(need.need_type, need.about.clone()));
    stage.press(&["space"]);
    assert_eq!((stage.page(), stage.selected()), (Page::Money, RowId::Bill(need.about.clone())));
    let before = stage.saved().money;
    stage.press(&["space"]);
    let after = stage.saved().money;
    let bill = |money: &life_core::money::Money| {
        money.bills.iter().find(|bill| bill.reference == need.about).unwrap().next
    };
    assert_eq!(bill(&after), bill(&before).saturating_add(1.month()));
    assert_eq!(after.recent[0].text, "Hosting");
    assert_eq!(before.net_worth - after.net_worth, "24".parse().unwrap());
    stage.press(&["u"]);
    assert_eq!(stage.saved().money, before);
}

#[test]
fn an_account_is_counted_again_from_its_line() {
    let stage = Stage::demo(Page::Money);
    stage.select(RowId::Account("cash".to_owned()));
    stage.press(&["space"]);
    assert_eq!(stage.ui.capture_text(), "balance cash ");
    stage.enter("55");
    let money = stage.saved().money;
    assert_eq!(money.accounts[1].balance, "55".parse().unwrap());
    assert!(stage.line_with("Cash").contains("55 USD"));
}

#[test]
fn tape_measures_are_asked_one_after_another() {
    let stage = Stage::demo(Page::Cockpit);
    let tape = stage.saved().needs.into_iter().find(|need| need.text.starts_with("Measure")).unwrap();
    stage.select(RowId::Need(tape.need_type, tape.about));
    stage.press(&["space"]);
    assert_eq!(stage.page(), Page::Health);
    for (name, value) in [("Neck", "38.5"), ("Chest", "102"), ("Waist", "89")] {
        assert_eq!(stage.selected_title(), name);
        assert!(stage.ui.is_typing());
        stage.enter(value);
    }
    assert!(!stage.ui.is_typing());
    let saved = stage.saved();
    assert!(!saved.needs.iter().any(|need| need.text.starts_with("Measure")));
    assert_eq!(saved.health.measure("waist").unwrap().value, 89.0);
}

#[test]
fn a_book_goes_from_want_to_finished_with_a_thought_and_a_rating() {
    let stage = Stage::empty(Page::Library);
    stage.press(&["a"]);
    stage.enter("Dune by Frank Herbert");
    stage.press(&["space"]);
    assert_eq!(stage.saved().library.items[0].state, ItemState::Now);
    stage.press(&["space"]);
    stage.enter("Fear is the mind-killer");
    stage.press(&["r", "r"]);
    let book = stage.saved().library.items.remove(0);
    assert_eq!((book.state, book.rating, book.finished), (ItemState::Done, Some(4.0), Some(TODAY)));
    assert_eq!(book.takeaway.as_deref(), Some("Fear is the mind-killer"));
    assert_eq!(book.by.as_deref(), Some("Frank Herbert"));
}

#[test]
fn gx_opens_only_web_links() {
    let stage = Stage::demo(Page::Library);
    stage.app.type_text("gx");
    assert!(stage.opened.borrow().is_empty() && stage.shows("There is no web link here"));
    let items = stage.saved().library.items;
    let article = items.into_iter().find(|item| item.link.is_some()).unwrap();
    stage.select(RowId::Item(article.reference));
    stage.app.type_text("gx");
    assert_eq!(*stage.opened.borrow(), [article.link.unwrap()]);
}

#[test]
fn the_weekly_review_is_written_in_three_answers() {
    let stage = Stage::demo(Page::Cockpit);
    let review = stage.saved().needs.into_iter().find(|need| need.text.starts_with("Look back")).unwrap();
    stage.select(RowId::Need(review.need_type, review.about));
    stage.press(&["space"]);
    assert_eq!(stage.page(), Page::Review);
    stage.enter("Shipped the page");
    assert!(stage.ui.is_typing() && stage.saved().review.note.unwrap().change.is_none());
    stage.enter("Fewer calls");
    stage.enter("Sleep");
    assert!(!stage.ui.is_typing() && stage.shows("Saved the review"));
    let review = stage.saved().review;
    let note = review.note.unwrap();
    assert_eq!((note.went_well.as_deref(), note.focus.as_deref()), (Some("Shipped the page"), Some("Sleep")));
    assert!(!review.is_due && stage.shows("Fewer calls"));
}

#[test]
fn a_reached_goal_is_closed_with_space() {
    let stage = Stage::empty(Page::Goals);
    stage.add("goal Pages 0..10 pages @2027-06-01");
    stage.press(&["space"]);
    assert_eq!(stage.ui.capture_text(), "pages ");
    stage.enter("10");
    assert!(stage.saved().today.goals[0].is_reached());
    stage.press(&["space"]);
    assert!(stage.saved().today.goals.is_empty() && stage.shows("Well done"));
}

#[test]
fn dropping_works_on_every_page_and_is_always_undone() {
    let stage = Stage::demo(Page::Cockpit);
    let snapshot = stage.saved();
    for (page, id) in [
        (Page::Goals, RowId::Goal(snapshot.today.goals[0].reference.clone())),
        (Page::Goals, RowId::Habit(snapshot.today.habits[0].reference.clone())),
        (Page::Goals, RowId::Countdown(snapshot.countdowns.active[0].reference.clone())),
        (Page::Health, RowId::Measure("weight".to_owned())),
        (Page::Money, RowId::Account("euro".to_owned())),
        (Page::Money, RowId::Bill(snapshot.money.bills[0].reference.clone())),
        (Page::Money, RowId::Budget("food".to_owned())),
        (Page::Money, RowId::Transaction(snapshot.money.recent[0].reference.clone())),
        (Page::Library, RowId::Item(snapshot.library.items[0].reference.clone())),
        (Page::Review, RowId::Review(snapshot.review.earlier[0].week)),
    ] {
        stage.ui.perform(Act::Go(page));
        stage.select(id.clone());
        stage.app.type_text("dd");
        stage.settle();
        if matches!(id, RowId::Habit(_) | RowId::Countdown(_)) {
            assert_eq!(stage.saved(), snapshot, "it asks first");
            stage.press(&["enter"]);
        }
        assert_ne!(stage.saved(), snapshot, "{id:?}");
        stage.press(&["u"]);
        assert_eq!(stage.saved(), snapshot, "{id:?}");
    }
}

#[test]
fn changes_from_another_device_appear_by_themselves() {
    let stage = Stage::demo(Page::Cockpit);
    let task = fields! { "type": "task", "text": "Added on the phone", "state": "open", "day": TODAY };
    let mut phone = Store::open(stage.folder.path(), "phone").unwrap();
    phone.commit(Author::Me, vec![Change::create("entry", task)]).unwrap();
    assert!(!stage.shows("Added on the phone"));
    stage.app.advance(Duration::from_secs(2));
    assert!(stage.shows("Added on the phone"));
}

#[test]
fn a_new_day_turns_open_tasks_into_leftovers() {
    let stage = Stage::demo(Page::Cockpit);
    stage.clock.set(date(2026, 12, 28).at(0, 1, 0, 0));
    stage.app.advance(Duration::from_secs(2));
    assert!(stage.shows("Mon 28 Dec"));
    assert_eq!(stage.ui.screen().with(|screen| screen.data.today.leftovers.len()), 5);
}

#[test]
fn an_idle_screen_does_not_repaint() {
    let stage = Stage::demo(Page::Cockpit);
    stage.app.idle(Duration::from_secs(2));
    assert_eq!(stage.app.idle(Duration::from_secs(20)).frames, 0);
}

#[test]
fn help_lists_every_shortcut_and_every_thing_to_type() {
    for (page, keys) in [
        (Page::Tasks, &[][..]),
        (Page::Tasks, &["v", "v", "v"]),
        (Page::Calendar, &[]),
        (Page::Library, &[]),
        (Page::Cockpit, &[]),
        (Page::Cockpit, &["f"]),
    ] {
        let stage = Stage::demo(page);
        stage.press(keys);
        stage.press(&["?"]);
        for shortcut in
            SHORTCUTS.iter().filter(|shortcut| stage.ui.screen().with(|screen| screen.is_told(shortcut.told)))
        {
            assert!(stage.shows(shortcut.does), "{}", shortcut.does);
        }
    }
    let stage = Stage::demo(Page::Cockpit);
    stage.press(&["?"]);
    let frame = stage.app.text();
    for recipe in life_core::capture::RECIPES {
        assert!(frame.contains(recipe.example), "{}", recipe.example);
    }
    stage.press(&["q"]);
    assert!(!stage.app.is_quitting());
    stage.press(&["q"]);
    assert!(stage.app.is_quitting());
}

#[test]
fn a_click_on_a_day_opens_it_and_a_second_click_adds_there() {
    let stage = Stage::demo(Page::Journal);
    let dentist = date(2026, 12, 31);
    stage.click(&Hit::Day(dentist));
    assert_eq!((stage.shown_day(), stage.selected()), (dentist, RowId::Calendar));
    assert!(stage.shows("Thursday") && stage.shows("Dentist"));
    stage.click(&Hit::Day(dentist));
    stage.enter("Bring the X-ray");
    assert_eq!(stage.planned("Bring the X-ray"), Some(dentist));
    assert!(stage.shows("Bring the X-ray"));
}

#[test]
fn days_of_the_next_month_can_be_clicked_and_the_calendar_follows() {
    let stage = Stage::demo(Page::Journal);
    assert_eq!(stage.shown_month(), date(2026, 12, 1));
    stage.click(&Hit::Day(date(2027, 1, 5)));
    assert_eq!((stage.shown_day(), stage.shown_month()), (date(2027, 1, 5), date(2027, 1, 1)));
    assert!(stage.shows("January 2027") && stage.shows("Renew the domain"));
    stage.click(&Hit::Today);
    assert_eq!((stage.shown_day(), stage.shown_month()), (TODAY, date(2026, 12, 1)));
}

#[test]
fn arrows_and_the_wheel_browse_months_without_leaving_the_day() {
    let stage = Stage::demo(Page::Journal);
    stage.click(&Hit::Month(1));
    stage.click(&Hit::Month(1));
    assert!(stage.shows("February 2027"));
    assert_eq!(stage.shown_day(), TODAY);
    let (x, y) = stage.place_of(&Hit::Day(date(2027, 2, 10)));
    stage.app.scroll(x, y, false);
    stage.app.scroll(x, y, false);
    stage.settle();
    assert_eq!(stage.shown_month(), date(2027, 1, 1));
    stage.app.scroll(x, y, true);
    stage.settle();
    assert_eq!((stage.shown_month(), stage.shown_day()), (date(2027, 2, 1), TODAY));
    stage.press(&["l"]);
    assert_eq!((stage.shown_month(), stage.shown_day()), (date(2026, 12, 1), date(2026, 12, 28)));
}

#[test]
fn the_calendar_is_steered_with_the_same_keys_on_both_layouts() {
    for keys in [["l", "j", "k", "h", "]", "[", "v", "t"], ["д", "о", "л", "р", "ъ", "х", "м", "е"]] {
        let stage = Stage::demo(Page::Journal);
        stage.click(&Hit::Day(TODAY));
        let mut days = Vec::new();
        for key in &keys[..6] {
            stage.press(&[key]);
            days.push(stage.shown_day());
        }
        let expected = [(12, 28), (1, 4), (12, 28), (12, 27), (1, 27), (12, 27)];
        let expected = expected.map(|(month, day)| date(if month == 1 { 2027 } else { 2026 }, month, day));
        assert_eq!(days, expected);
        assert_eq!(stage.selected(), RowId::Calendar);
        stage.press(&[keys[7]]);
        assert_eq!(stage.shown_day(), TODAY);
        stage.press(&[keys[1], keys[6]]);
        assert_eq!(stage.page(), Page::Calendar);
        assert_eq!(stage.ui.screen().with(|screen| screen.calendar.day), date(2027, 1, 3));
    }
}

#[test]
fn tab_reaches_the_calendar_and_enter_goes_to_the_list_or_adds() {
    let stage = Stage::demo(Page::Journal);
    for _ in 0..2 {
        stage.press(&["tab"]);
    }
    assert_eq!(stage.selected(), RowId::Calendar);
    stage.press(&["l", "enter"]);
    assert_eq!(stage.selected_title(), "Order the test prints");
    stage.click(&Hit::Day(date(2027, 1, 7)));
    stage.press(&["enter"]);
    stage.enter("9:15 Haircut");
    assert_eq!(stage.planned("Haircut"), Some(date(2027, 1, 7)));
}

#[test]
fn a_new_plan_goes_to_the_shown_day_and_money_never_to_the_future() {
    let stage = Stage::demo(Page::Journal);
    stage.press(&["l", "l", "a"]);
    stage.app.type_text("Buy a present");
    stage.settle();
    assert!(stage.shows("○ task   Tue 29 Dec"));
    stage.press(&["enter"]);
    assert_eq!(stage.planned("Buy a present"), Some(date(2026, 12, 29)));
    let before = stage.saved().today.spent;
    stage.add("coffee 4 usd");
    assert_ne!(stage.saved().today.spent, before);
    stage.add("Call Anna @fri");
    assert_eq!(stage.planned("Call Anna"), Some(date(2027, 1, 1)));
    stage.press(&["1"]);
    stage.add("Sweep the floor");
    assert_eq!(stage.planned("Sweep the floor"), Some(TODAY));
}

#[test]
fn any_day_can_be_typed_from_any_page() {
    let stage = Stage::demo(Page::Money);
    stage.press(&["g", "d"]);
    assert!(stage.shows("Go to a day"));
    stage.app.type_text("15 jan");
    stage.settle();
    assert!(stage.shows("Enter opens Friday, 15 January 2027"));
    stage.press(&["enter"]);
    assert_eq!((stage.page(), stage.shown_day()), (Page::Journal, date(2027, 1, 15)));
    stage.press(&["g", "d"]);
    stage.enter("20");
    assert_eq!(stage.shown_day(), date(2027, 1, 20));
    stage.press(&["g", "d"]);
    stage.enter("soonish");
    assert_eq!(stage.shown_day(), date(2027, 1, 20));
    assert!(stage.shows("soonish is not a day"));
}

#[test]
fn a_task_is_moved_by_choosing_a_day_with_keys() {
    let stage = Stage::demo(Page::Cockpit);
    stage.select(stage.entry("Book the dentist"));
    stage.press(&["m"]);
    assert!(stage.shows("Move: Book the dentist") && stage.shows("Esc cancel"));
    stage.press(&["j", "l"]);
    assert!(stage.shows("in 8 days"));
    stage.press(&["escape"]);
    assert_eq!((stage.planned("Book the dentist"), stage.page()), (Some(TODAY), Page::Cockpit));
    stage.press(&["m", "j", "l", "enter"]);
    assert_eq!(stage.planned("Book the dentist"), Some(date(2027, 1, 4)));
    assert!(stage.shows("Moved to Monday, 4 January"));
    stage.press(&["u"]);
    assert_eq!(stage.planned("Book the dentist"), Some(TODAY));
}

#[test]
fn a_task_is_moved_by_clicking_a_day_and_a_click_outside_cancels() {
    let stage = Stage::demo(Page::Cockpit);
    stage.select(stage.entry("Book the dentist"));
    stage.press(&["m"]);
    stage.app.click(0, 0);
    stage.settle();
    assert!(!stage.shows("Move: Book the dentist"));
    stage.press(&["m"]);
    stage.click(&Hit::Day(date(2026, 12, 30)));
    assert_eq!(stage.planned("Book the dentist"), Some(date(2026, 12, 30)));
}

#[test]
fn a_task_can_be_dragged_onto_a_day() {
    let stage = Stage::demo(Page::Journal);
    let task = Hit::Row(stage.entry("Book the dentist"));
    let done = stage.tasks().0;
    stage.drag(&task, &Hit::Day(date(2026, 12, 30)));
    assert_eq!(stage.planned("Book the dentist"), Some(date(2026, 12, 30)));
    assert_eq!((stage.shown_day(), stage.tasks().0), (TODAY, done));
    let other = Hit::Row(stage.entry("Send the invoice to Acme"));
    let start = stage.place_of(&other);
    stage.app.drag(start, (start.0, start.1 + 1));
    stage.settle();
    assert_eq!((stage.planned("Send the invoice to Acme"), stage.tasks().0), (Some(TODAY), done));
}

#[test]
fn dragging_where_no_calendar_is_shown_opens_one() {
    let stage = Stage::demo(Page::Cockpit);
    let (x, y) = stage.place_of(&Hit::Row(stage.entry("Book the dentist")));
    let left = opentui::input::MouseButton::Left;
    stage.app.mouse(opentui::input::MouseEventKind::Down(left), x, y);
    stage.app.mouse(opentui::input::MouseEventKind::Drag(left), x + 3, y + 1);
    stage.settle();
    assert!(stage.shows("Move: Book the dentist"));
    let (x, y) = stage.place_of(&Hit::Day(date(2027, 1, 2)));
    stage.app.mouse(opentui::input::MouseEventKind::Drag(left), x, y);
    stage.settle();
    assert!(stage.shows("Move to Saturday, 2 January"));
    stage.app.mouse(opentui::input::MouseEventKind::Up(left), x, y);
    stage.settle();
    assert_eq!(stage.planned("Book the dentist"), Some(date(2027, 1, 2)));
    assert!(!stage.shows("Move: Book the dentist"));
}

#[test]
fn payments_and_deadlines_are_on_their_days() {
    let stage = Stage::demo(Page::Journal);
    let saved = stage.saved();
    let bill = saved.money.bills.iter().find(|bill| bill.next > TODAY).unwrap();
    stage.press(&["g", "d"]);
    stage.enter(&bill.next.to_string());
    assert!(stage.line_with(&bill.title).contains('▲') && stage.shows("payment"));
    let goal = &saved.today.goals[0];
    stage.press(&["g", "d"]);
    stage.enter(&goal.due.to_string());
    assert!(stage.shows("goal deadline") && stage.shows(&goal.title));
}

#[test]
fn help_shows_every_key_in_a_usual_small_window() {
    for (page, keys) in [
        (Page::Journal, &[][..]),
        (Page::Tasks, &[]),
        (Page::Tasks, &["v"]),
        (Page::Tasks, &["v", "v", "v"]),
        (Page::Calendar, &[]),
        (Page::Library, &[]),
        (Page::Journal, &["f"]),
    ] {
        let stage = Stage::new(80, 24, page, true);
        stage.press(keys);
        stage.press(&["?"]);
        for shortcut in
            SHORTCUTS.iter().filter(|shortcut| stage.ui.screen().with(|screen| screen.is_told(shortcut.told)))
        {
            assert!(stage.shows(shortcut.does), "{}", shortcut.does);
        }
    }
}

#[test]
fn pointing_at_a_day_tells_its_plans_until_a_key_is_pressed() {
    let stage = Stage::demo(Page::Journal);
    let (x, y) = stage.place_of(&Hit::Day(date(2026, 12, 31)));
    stage.app.hover(x, y);
    stage.settle();
    assert!(stage.shows("Thu 31 Dec  09:30 Dentist"));
    stage.press(&["j"]);
    assert!(!stage.shows("Thu 31 Dec") && stage.shows("○ event"));
    assert_eq!(stage.shown_day(), TODAY);
}

#[test]
fn a_narrow_window_keeps_a_clickable_week() {
    let stage = Stage::new(80, 30, Page::Journal, true);
    stage.click(&Hit::Day(date(2026, 12, 25)));
    assert_eq!(stage.shown_day(), date(2026, 12, 25));
}

#[test]
fn the_calendar_and_the_move_window_paint_at_every_size() {
    let stage = Stage::new(200, 60, Page::Journal, true);
    for keys in [&["v"][..], &["escape", "g", "g", "m"]] {
        stage.press(keys);
        for (width, height) in [(200, 60), (130, 44), (90, 24), (80, 24), (60, 20), (40, 12), (12, 5), (1, 1)]
        {
            stage.app.resize(width, height);
            stage.settle();
        }
        stage.app.resize(200, 60);
        stage.settle();
    }
}

fn after_a_pause(stage: &Stage) {
    stage.app.idle(Duration::from_secs(3));
}

fn at(stage: &Stage, hour: i8, minute: i8) {
    stage.clock.set(TODAY.at(hour, minute, 0, 0));
    after_a_pause(stage);
}

fn alone(texts: &[&str]) -> Stage {
    let stage = Stage::empty(Page::Journal);
    for text in texts {
        stage.add(text);
    }
    stage
}

fn on(stage: &Stage, day: Date) -> Vec<String> {
    let store = Store::open(stage.folder.path(), "desktop").unwrap();
    let entries = Snapshot::of(&store, TODAY, day).journal.entries;
    entries.iter().map(|entry| format!("{} {:?}", entry.text, entry.state)).collect()
}

#[test]
fn a_repeating_task_is_finished_for_today_and_comes_back() {
    let stage = alone(&["Water the plants every 3 days"]);
    assert!(stage.line_with("•  Water the plants").contains('↻'));
    stage.press(&["space"]);
    assert!(stage.shows("Done: Water the plants, u to undo. Next on Wednesday, 30 December"));
    assert!(stage.line_with("×  Water the plants").contains('↻'));
    assert_eq!(stage.tasks(), (1, 1));
    assert_eq!(on(&stage, date(2026, 12, 30)), ["Water the plants Open"]);
    stage.press(&["space"]);
    assert_eq!(stage.tasks(), (0, 1), "the same key opens it again");
    stage.press(&["u", "u"]);
    assert_eq!(stage.tasks(), (0, 1));
    assert!(on(&stage, date(2026, 12, 30)) == ["Water the plants Open"] && stage.shows("Undone"));
}

#[test]
fn the_last_time_of_a_repeating_task_says_so() {
    let stage = alone(&["Take the pills every day for 2 times"]);
    stage.press(&["space"]);
    assert!(stage.shows("Next on Monday, 28 December"));
    stage.press(&["l", "space"]);
    assert!(stage.shows("Done: Take the pills, u to undo. That was the last one"), "{}", stage.app.text());
}

#[test]
fn n_skips_one_time_and_dd_ends_all_of_them() {
    let stage = alone(&["Stretch every day", "Buy milk"]);
    stage.press(&["n"]);
    assert!(stage.shows("Only something that repeats can be skipped"));
    stage.press(&["g", "g", "n"]);
    assert!(stage.shows("Skipped: Stretch. Next on Monday, 28 December"), "{}", stage.app.text());
    assert_eq!(on(&stage, TODAY), ["Buy milk Open"]);
    stage.press(&["u", "g", "g", "d", "d"]);
    assert!(stage.shows("No longer repeats: Stretch"));
    assert_eq!((on(&stage, TODAY).len(), on(&stage, date(2026, 12, 29)).len()), (1, 0));
    stage.press(&["u"]);
    assert_eq!(on(&stage, date(2026, 12, 29)), ["Stretch Open"]);
}

#[test]
fn a_time_ahead_is_shown_quietly_and_waits_for_its_day() {
    let stage = alone(&["Yoga at 19:00 every sun"]);
    stage.press(&["g", "d"]);
    stage.enter("2027-01-03");
    assert!(stage.line_with("Yoga").contains("19:00"));
    stage.press(&["space"]);
    assert!(stage.shows("Too early: this one comes on Sunday, 3 January"));
    stage.press(&["n"]);
    assert!(stage.shows("Skipped: Yoga. The one on Sunday, 3 January is gone"));
    assert!(on(&stage, date(2027, 1, 3)).is_empty());
    assert_eq!(on(&stage, date(2027, 1, 10)), ["Yoga Open"]);
}

#[test]
fn one_time_or_every_time_moves_with_keys_and_with_the_mouse() {
    let friday = date(2027, 1, 1);
    let stage = alone(&["Yoga every wed @2026-12-30"]);
    stage.press(&["g", "d"]);
    stage.enter("2026-12-30");
    stage.press(&["m"]);
    assert!(stage.shows("Enter this one") && stage.shows("e every one"));
    stage.press(&["l", "l", "enter"]);
    assert!(stage.shows("Moved to Friday, 1 January, only this one: Yoga"), "{}", stage.app.text());
    assert_eq!(on(&stage, friday), ["Yoga Open"]);
    assert_eq!(on(&stage, date(2027, 1, 6)), ["Yoga Open"]);
    stage.press(&["u", "m", "l", "l", "e"]);
    assert!(stage.shows("Every one moved: Yoga, every Friday"), "{}", stage.app.text());
    assert_eq!((on(&stage, date(2027, 1, 8)).len(), on(&stage, date(2027, 1, 6)).len()), (1, 0));
    stage.press(&["u", "m"]);
    stage.click(&Hit::Day(date(2026, 12, 31)));
    assert!(stage.shows("Move: Yoga"), "a click only chooses the day");
    stage.click(&Hit::Act(Act::EditAll));
    assert!(stage.shows("every Thursday"));
    assert_eq!(on(&stage, date(2027, 1, 7)), ["Yoga Open"]);
}

#[test]
fn the_form_changes_one_time_or_every_time() {
    let stage = alone(&["19:00 Yoga every mon @2026-12-14"]);
    stage.press(&["g", "d"]);
    stage.enter("2026-12-28");
    stage.press(&["e"]);
    assert!(
        stage.line_with("Repeats").contains("every mon") && stage.line_with("Day").contains("2026-12-28")
    );
    assert!(stage.shows("Ctrl+o saves only this one"));
    stage.press(&["tab", "end"]);
    stage.app.type_text(" with Olga");
    stage.press(&["ctrl+o"]);
    assert!(stage.shows("Saved only this one"), "{}", stage.app.text());
    assert_eq!(on(&stage, date(2026, 12, 28)), ["Yoga with Olga Open"]);
    assert_eq!(on(&stage, date(2027, 1, 4)), ["Yoga Open"]);
    stage.press(&["u", "e"]);
    while !stage.ui.form_hint().unwrap().contains("every 3 days") {
        stage.press(&["tab"]);
    }
    stage.press(&["ctrl+u"]);
    stage.app.type_text("every month on last mon");
    assert!(stage.ui.form_hint().unwrap().starts_with("Every month on the last Monday"));
    stage.press(&["enter"]);
    assert!(!stage.ui.is_typing(), "{:?}", stage.ui.form_hint());
    for (day, count) in
        [(date(2026, 12, 21), 1), (date(2026, 12, 28), 1), (date(2027, 1, 4), 0), (date(2027, 1, 25), 1)]
    {
        assert_eq!(on(&stage, day).len(), count, "{day}");
    }
}

#[test]
fn the_form_makes_a_plain_task_repeat_and_explains_a_mistake() {
    let stage = Stage::empty(Page::Journal);
    stage.add("Pay rent @someday");
    stage.press(&["e"]);
    while !stage.ui.form_hint().unwrap().contains("every 3 days") {
        stage.press(&["tab"]);
    }
    stage.enter("sometimes");
    assert!(stage.ui.form_hint().unwrap().starts_with("Repeats is not clear"), "{:?}", stage.ui.form_hint());
    stage.press(&["ctrl+u"]);
    stage.enter("every month on 5");
    assert_eq!(on(&stage, date(2027, 1, 5)), ["Pay rent Open"]);
}

#[test]
fn a_fresh_start_only_skips_what_repeats() {
    let stage = alone(&["Water the plants every 3 days @2026-12-20", "Old thing @2026-12-20"]);
    assert!(stage.line_with("7 days ago").contains("Water the plants  ↻"));
    stage.press(&["shift+c"]);
    assert!(stage.saved().today.leftovers.is_empty());
    assert_eq!(on(&stage, date(2026, 12, 29)), ["Water the plants Open"]);
}

#[test]
fn a_reminder_opens_a_window_and_done_finishes_the_task() {
    let stage = alone(&["Call Olga at 15:00 remind 10m"]);
    assert!(stage.line_with("Call Olga").contains('♪'));
    at(&stage, 14, 49);
    assert!(!stage.shows("Reminder"));
    at(&stage, 14, 50);
    assert!(stage.shows("♪ Reminder") && stage.shows("15:00, in 10 min"), "{}", stage.app.text());
    at(&stage, 14, 51);
    assert!(stage.shows("15:00, in 9 min"));
    stage.press(&["j", "a"]);
    assert!(stage.shows("♪ Reminder") && !stage.ui.is_typing(), "other keys wait");
    stage.press(&["space"]);
    assert!(!stage.shows("♪ Reminder") && stage.shows("Done: Call Olga, u to undo"));
    assert_eq!(stage.tasks(), (1, 1));
}

#[test]
fn a_reminder_waits_until_nobody_is_typing() {
    let stage = alone(&["Call Olga at 15:00 remind 10m"]);
    stage.press(&["a"]);
    stage.app.type_text("Buy 1 bre");
    at(&stage, 14, 50);
    assert!(!stage.shows("♪ Reminder") && stage.shows("♪ Call Olga: 15:00, in 10 min"));
    stage.app.type_text("ad");
    stage.press(&["enter"]);
    assert!(stage.shows("Buy 1 bread") && !stage.shows("♪ Reminder"), "a key was pressed just now");
    after_a_pause(&stage);
    assert!(stage.shows("♪ Reminder"));
    stage.press(&["escape", "e"]);
    assert!(stage.ui.form_hint().is_some() && !stage.shows("♪ Reminder"));
}

#[test]
fn a_reminder_never_covers_a_form() {
    let stage = alone(&["Call Olga at 15:00 remind 10m"]);
    stage.press(&["e"]);
    at(&stage, 14, 50);
    assert!(stage.ui.form_hint().is_some() && !stage.shows("♪ Reminder"));
    assert!(stage.shows("♪ Call Olga: 15:00, in 10 min"));
    stage.press(&["escape"]);
    after_a_pause(&stage);
    assert!(stage.shows("♪ Reminder"));
}

#[test]
fn a_reminder_is_put_off_with_a_key_or_a_click_and_comes_again() {
    let stage = alone(&["Call Olga at 15:00 remind on time"]);
    at(&stage, 15, 0);
    assert!(stage.shows("15:00, now"));
    stage.press(&["2"]);
    assert!(stage.shows("Reminds you again at 15:15: Call Olga"));
    assert!(stage.line_with("•  15:00").contains("♪ 15:15"), "{}", stage.app.text());
    at(&stage, 15, 14);
    assert!(!stage.shows("♪ Reminder"));
    at(&stage, 15, 15);
    assert!(stage.shows("♪ Reminder") && stage.shows("15:00, 15 min ago"));
    stage.click(&Hit::Answer(Answer::Snooze(Snooze::Tomorrow)));
    assert!(stage.shows("Reminds you again tomorrow at 09:00"));
    at(&stage, 23, 59);
    assert!(!stage.shows("♪ Reminder"));
    stage.clock.set(date(2026, 12, 28).at(9, 0, 0, 0));
    after_a_pause(&stage);
    assert!(stage.shows("♪ Reminder") && stage.shows("Yesterday at 15:00"), "{}", stage.app.text());
    stage.click(&Hit::Answer(Answer::Dismiss));
    after_a_pause(&stage);
    assert!(!stage.shows("♪ Reminder"));
}

#[test]
fn several_reminders_are_handled_one_after_another() {
    let texts =
        ["One at 15:00 remind on time", "9:00-16:00 Two remind 9:00", "Three at 14:00 remind on time"];
    let stage = alone(&texts);
    at(&stage, 15, 0);
    assert!(stage.shows("2 more") && stage.shows("dismiss all 3"), "{}", stage.app.text());
    stage.press(&["escape"]);
    assert!(stage.shows("♪ Reminder") && stage.shows("1 more"));
    stage.press(&["0"]);
    assert!(!stage.shows("♪ Reminder"));
    after_a_pause(&stage);
    assert!(!stage.shows("♪ Reminder"));
}

#[test]
fn a_missed_reminder_is_told_once_when_life_opens() {
    let stage = alone(&["Call Olga at 15:00 remind 10m"]);
    let open = |stage: Stage| {
        let store = Store::open(stage.folder.path(), "desktop").unwrap().with_clock(long_ago);
        Stage::with(stage.folder, store, (130, 44), Page::Cockpit, false)
    };
    let folder = stage.folder.path().to_owned();
    let is_told = |stage: &Stage| {
        at(stage, 16, 0);
        stage.shows("♪ Reminder")
    };
    let second = open(stage);
    assert!(is_told(&second), "{folder:?}");
    assert!(!is_told(&open(second)));
}

#[test]
fn a_reminder_answered_on_another_device_goes_away() {
    let stage = alone(&["Call Olga at 15:00 remind 10m", "Buy milk"]);
    at(&stage, 14, 50);
    assert!(stage.shows("♪ Reminder"));
    let RowId::Entry(call) = stage.entry("Call Olga") else { unreachable!() };
    let mut phone = Store::open(stage.folder.path(), "phone").unwrap();
    phone.commit(Author::Me, vec![Change::set("entry", call, fields! { "state": "done" })]).unwrap();
    after_a_pause(&stage);
    assert!(!stage.shows("♪ Reminder") && stage.tasks() == (1, 2));
}

#[test]
fn a_window_in_the_background_also_sends_a_notification() {
    let stage = alone(&["One at 15:00 remind on time", "Two at 15:05 remind on time"]);
    at(&stage, 15, 0);
    assert!(stage.notified.borrow().is_empty());
    stage.press(&["escape"]);
    stage.app.feed(b"\x1b[O");
    at(&stage, 15, 5);
    assert_eq!(*stage.notified.borrow(), ["Two, 15:05, now"]);
    assert!(stage.shows("♪ Reminder"));
}

#[test]
fn the_reminder_window_paints_at_every_size() {
    let stage =
        alone(&["Call Olga about the photo for the new pricing page and the headline at 15:00 remind 10m"]);
    at(&stage, 14, 50);
    for (width, height) in [(200, 60), (80, 24), (60, 20), (40, 12), (24, 8), (12, 5), (1, 1), (130, 44)] {
        stage.app.resize(width, height);
        stage.settle();
    }
    stage.place_of(&Hit::Answer(Answer::Snooze(Snooze::Minutes(5))));
    stage.app.resize(24, 20);
    stage.settle();
    stage.place_of(&Hit::Answer(Answer::Done));
}

#[test]
fn undo_after_space_chooses_the_task_that_came_back() {
    for page in [Page::Cockpit, Page::Tasks, Page::Journal, Page::Projects] {
        let stage = Stage::new(130, 44, page, true);
        let task = stage.entry("Send the invoice to Acme");
        stage.select(task.clone());
        stage.press(&["space"]);
        assert!(!stage.saved().tasks.open.iter().any(|open| RowId::Entry(open.reference.clone()) == task));
        stage.press(&["u"]);
        assert_eq!(stage.selected(), task, "{page:?}");
    }
}

#[test]
fn a_day_is_typed_in_the_move_window_with_the_words_of_the_add_line() {
    for (typed, day) in [
        ("saturday", date(2027, 1, 2)),
        ("sat", date(2027, 1, 2)),
        ("5 jan", date(2027, 1, 5)),
        ("5", date(2027, 1, 5)),
        ("tuesday", date(2026, 12, 29)),
        ("tomorrow", TODAY.tomorrow().unwrap()),
        ("july 4", date(2027, 7, 4)),
        ("monday", date(2026, 12, 28)),
        ("next week", date(2026, 12, 28)),
        ("завтра", TODAY.tomorrow().unwrap()),
        ("пятница", date(2027, 1, 1)),
        ("четверг", date(2026, 12, 31)),
        ("2027-02-03", date(2027, 2, 3)),
    ] {
        let stage = Stage::demo(Page::Cockpit);
        stage.select(stage.row_called(DENTIST));
        stage.press(&["m"]);
        stage.app.type_text(typed);
        stage.settle();
        let shown = stage.ui.screen().with(|screen| screen.picker.clone()).unwrap();
        assert_eq!((shown.typed.as_str(), shown.day), (typed, day));
        stage.press(&["enter"]);
        let moved = stage.saved().tasks.open.into_iter().find(|task| task.text == DENTIST).unwrap();
        assert_eq!(moved.day, Some(day), "{typed}");
    }
}

#[test]
fn a_day_that_is_not_understood_is_told_and_moves_nothing() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Cockpit, true);
        stage.select(stage.row_called(DENTIST));
        stage.press(&["m"]);
        assert!(
            stage.shows("Type a day: sat, 5 jan, tomorrow") && stage.shows("• task"),
            "{}",
            stage.app.text()
        );
        stage.app.type_text("satu");
        stage.press(&["enter"]);
        assert!(stage.shows("\"satu\" is not a day. Try sat, 5 jan"), "{}", stage.app.text());
        let day = || stage.saved().tasks.open.into_iter().find(|task| task.text == DENTIST).unwrap().day;
        assert_eq!(day(), Some(TODAY));
        stage.press(&["backspace", "enter"]);
        assert_eq!(day(), Some(date(2027, 1, 2)));
        stage.select(stage.row_called(PRICING));
        stage.press(&["m"]);
        stage.app.type_text("sat");
        stage.press(&["escape"]);
        assert!(stage.ui.screen().with(|screen| screen.picker.is_some()));
        stage.press(&["t", "l", "l", "enter"]);
        let moved = stage.saved().tasks.open.into_iter().find(|task| task.text == PRICING).unwrap();
        assert_eq!(moved.day, Some(date(2026, 12, 29)));
    }
}

#[test]
fn a_click_chooses_a_field_of_the_form_and_a_category_is_offered_while_typing() {
    for size in [(130, 40), (80, 24)] {
        let stage = Stage::new(size.0, size.1, Page::Money, true);
        let spent = stage.saved().money.transactions[0].clone();
        stage.select(RowId::Transaction(spent.reference.clone()));
        stage.press(&["e"]);
        let place = |text: &str| {
            let frame = stage.app.text();
            let found = frame.lines().enumerate().find(|(_, line)| line.contains(text));
            let (y, line) = found.unwrap_or_else(|| panic!("no {text}\n{frame}"));
            (line[..line.find(text).unwrap()].chars().count() as u16, y as u16)
        };
        for beside in [0, 30] {
            stage.press(&["tab"]);
            let (x, y) = place("   Category");
            stage.app.click(x + 4 + beside, y);
            stage.settle();
            assert!(stage.shows("eating-out"), "{}", stage.app.text());
        }
        stage.press(&["end", "ctrl+u"]);
        stage.app.type_text("ca");
        stage.settle();
        stage.press(&["tab"]);
        stage.press(&["enter"]);
        let named = |reference: &str| {
            let all = stage.saved().money.transactions;
            all.into_iter().find(|one| one.reference == reference).unwrap().category
        };
        assert_eq!(named(&spent.reference).as_deref(), Some("car"), "{}", stage.app.text());
        stage.press(&["e"]);
        let (x, y) = place("   Category");
        stage.app.click(x + 4, y);
        stage.settle();
        let (x, y) = place("eating-out");
        stage.app.click(x + 1, y);
        stage.settle();
        stage.press(&["enter"]);
        assert_eq!(named(&spent.reference).as_deref(), Some("eating-out"), "{}", stage.app.text());
    }
}

#[test]
fn no_line_of_the_help_runs_over_another_on_any_page_at_any_size() {
    for (width, height) in [(24, 8), (59, 20), (80, 24), (100, 40), (130, 40), (160, 50), (200, 60)] {
        for page in Page::ALL {
            for keys in [&[][..], &["v"], &["v", "v"], &["v", "v", "v"], &["f"]] {
                let stage = Stage::new(width, height, page, true);
                stage.press(keys);
                stage.press(&["?"]);
                let frame = stage.app.text();
                let lines =
                    stage.ui.screen().with(|screen| life_tui::keys::help_lines(|told| screen.is_told(told)));
                let mut cut = 0;
                for line in &lines {
                    let told = format!("{:<8}{}", line.shown, line.does);
                    let is_whole = frame.lines().any(|row| {
                        row.split_once(&told)
                            .is_some_and(|(_, after)| after.is_empty() || after.starts_with(' '))
                    });
                    cut += usize::from(!is_whole);
                }
                let is_told = frame.contains("more in a taller window");
                assert!(cut == 0 || is_told || width < 40, "{width}x{height} {page:?} {keys:?}\n{frame}");
            }
        }
    }
}
