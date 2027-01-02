use jiff::civil::{Date, DateTime, date};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use life_agent::agent::Standing;
use life_agent::keys::Keys;
use life_core::focus::{Period, Session};
use life_core::remind::Told;
use life_core::timer::Keeper;
use life_core::today::EntryState;
use life_core::views::Views;
use life_core::{Author, Change, Fields, Snapshot, Store, demo, fields};
use life_tui::focus::Stage as Moment;
use life_tui::keys::Act;
use life_tui::outside::Outside;
use life_tui::page::Page;
use life_tui::pixels::Squares;
use life_tui::screen::{Hit, RowId, Screen};
use life_tui::theme::Palette;
use life_tui::ui::{Assistant, Options, Ui};
use opentui::testing::TestApp;
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);
const USUAL: (u16, u16) = (130, 40);
const SMALL: (u16, u16) = (80, 24);
const REPORT: &str = "report";
const LETTER: &str = "letter";
const READING: &str = "reading";

fn long_ago() -> Timestamp {
    "2026-12-01T08:00:00Z".parse().unwrap()
}

fn three_things() -> Vec<Change> {
    let task = |text: &str, more: Fields| {
        let mut fields = fields! { "type": "task", "text": text, "day": TODAY, "state": "open" };
        fields.extend(more);
        fields
    };
    vec![
        Change::set("entry", REPORT, task("Write the report", fields! { "top": true, "minutes": 90 })),
        Change::set("entry", LETTER, task("Answer the letter", Fields::new())),
        Change::set(
            "habit",
            READING,
            fields! { "title": "Read 20 pages", "per_week": 7, "state": "active", "since": TODAY },
        ),
    ]
}

struct Stage {
    app: TestApp,
    ui: Ui,
    folder: Rc<TempDir>,
    clock: Rc<Cell<DateTime>>,
    notified: Rc<RefCell<Vec<String>>>,
}

impl Stage {
    fn open(folder: Rc<TempDir>, clock: Rc<Cell<DateTime>>, size: (u16, u16), is_demo: bool) -> Self {
        let store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        let app = TestApp::new(size.0, size.1);
        let notified = Rc::new(RefCell::new(Vec::new()));
        let (shown, sent, state) = (clock.clone(), notified.clone(), folder.path().join("state"));
        let options = Options {
            clock: Box::new(move || shown.get().to_zoned(TimeZone::UTC).unwrap()),
            palette: Box::new(Palette::default),
            open_link: Box::new(|_| Ok(())),
            notify: Box::new(move |title, text| sent.borrow_mut().push(format!("{title}: {text}"))),
            told: Told::in_folder(state.clone()),
            views: Views::in_folder(state.clone()),
            keeper: Keeper::in_folder(state.clone()),
            squares: Squares::default(),
            outside: Outside::untouched(folder.path().join("home")),
            page: Page::Cockpit,
            is_demo,
            watch: None,
            voxtype: None,
            assistant: Assistant {
                connect: Box::new(|_, _| Err("no agent in this test".to_owned())),
                standing: Arc::new(|_| Standing::Ready("installed".to_owned())),
                keys: Arc::new(Keys::in_memory()),
                program: PathBuf::new(),
                folder: state,
            },
        };
        let ui = Ui::new(&app, store, options);
        let stage = Self { app, ui, folder, clock, notified };
        stage.settle();
        stage
    }

    fn with(changes: Vec<Change>, size: (u16, u16)) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        store.commit(Author::Me, changes).unwrap();
        Self::open(Rc::new(folder), Rc::new(Cell::new(TODAY.at(12, 40, 0, 0))), size, false)
    }

    fn new() -> Self {
        Self::with(three_things(), USUAL)
    }

    fn with_rhythm(settings: &[(&str, &str)]) -> Self {
        let mut changes = three_things();
        changes.extend(
            settings.iter().map(|(name, value)| {
                Change::set("setting", *name, fields! { "name": *name, "value": *value })
            }),
        );
        Self::with(changes, USUAL)
    }

    fn demo(size: (u16, u16)) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        demo::fill(&mut store, TODAY).unwrap();
        Self::open(Rc::new(folder), Rc::new(Cell::new(TODAY.at(12, 40, 0, 0))), size, true)
    }

    fn beside(&self) -> Self {
        Self::open(self.folder.clone(), self.clock.clone(), USUAL, false)
    }

    fn closed_for(self, minutes: i64) -> Self {
        let Self { app, ui, folder, clock, .. } = self;
        app.press("q");
        drop((app, ui));
        clock.set(clock.get().saturating_add(minutes.minutes()));
        Self::open(folder, clock, USUAL, false)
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

    fn sleep(&self, minutes: i64) {
        self.clock.set(self.clock.get().saturating_add(minutes.minutes()));
        self.app.idle(Duration::from_millis(2100));
    }

    fn pass(&self, minutes: i64) {
        for _ in 0..minutes {
            self.sleep(1);
        }
    }

    fn work(&self, id: &str) {
        self.focus_on(id);
        self.press(&["enter"]);
    }

    fn focus_on(&self, id: &str) {
        self.select(id);
        self.press(&["f"]);
    }

    fn select(&self, id: &str) {
        let row = if id == READING { RowId::Habit(id.to_owned()) } else { RowId::Entry(id.to_owned()) };
        self.ui.screen().update(|screen| screen.select(row));
        self.settle();
    }

    fn moment(&self) -> Moment {
        self.ui.screen().with(|screen| screen.focus.stage())
    }

    fn time(&self) -> String {
        self.ui.screen().with(|screen| screen.focus.time_text(screen.rhythm()))
    }

    fn sign(&self) -> String {
        self.ui.screen().with(|screen| screen.focus.sign(screen.rhythm())).unwrap_or_default()
    }

    fn is_focused(&self) -> bool {
        self.ui.screen().with(|screen| screen.is_focused)
    }

    fn saved(&self) -> Snapshot {
        Snapshot::of(&Store::open(self.folder.path(), "desktop").unwrap(), TODAY, TODAY)
    }

    fn sessions(&self) -> Vec<Session> {
        self.saved().focus.sessions
    }

    fn told(&self) -> Vec<String> {
        let told = |session: &Session| {
            let round = if session.round { " round" } else { "" };
            let time = session.time.as_deref().unwrap_or("no time");
            format!("{time} {}m {}{round}", session.minutes, session.name())
        };
        self.sessions().iter().map(told).collect()
    }

    fn state_of(&self, id: &str) -> EntryState {
        let entries = self.saved().today.entries;
        entries.iter().find(|entry| entry.reference == id).unwrap().state
    }

    fn shows(&self, text: &str) -> bool {
        self.app.text().contains(text)
    }

    fn must_show(&self, texts: &[&str]) {
        for text in texts {
            assert!(self.shows(text), "no {text:?} in\n{}", self.app.text());
        }
    }

    fn line_with(&self, text: &str) -> String {
        let frame = self.app.text();
        let found = frame.lines().find(|line| line.contains(text));
        found.unwrap_or_else(|| panic!("no {text:?} in\n{frame}")).to_owned()
    }

    fn click(&self, wanted: &Hit) {
        let (width, height) = self.app.size();
        let mut places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let is_wanted = |(x, y): &(u16, u16)| {
            let hit = self.ui.screen().with(|screen| screen.hit(i32::from(*x), i32::from(*y)));
            hit.as_ref() == Some(wanted)
        };
        let place = places.find(is_wanted);
        let (x, y) = place.unwrap_or_else(|| panic!("no {wanted:?} in\n{}", self.app.text()));
        self.app.click(x, y);
        self.settle();
    }
}

#[test]
fn f_on_a_task_and_enter_start_pause_and_go_on() {
    let stage = Stage::new();
    stage.focus_on(LETTER);
    assert_eq!((stage.moment(), stage.time().as_str()), (Moment::Rest, "25:00"));
    stage.must_show(&["25 min round", "start", "another task"]);
    stage.press(&["enter"]);
    assert_eq!(stage.moment(), Moment::Work);
    stage.must_show(&["Answer the letter", "until 13:05", "pause"]);
    stage.pass(10);
    assert_eq!(stage.time(), "15:00");
    stage.press(&["enter"]);
    assert_eq!(stage.moment(), Moment::Paused);
    stage.pass(7);
    assert_eq!(stage.time(), "15:00");
    stage.press(&["enter"]);
    stage.must_show(&["until 13:12"]);
    stage.press(&["+"]);
    stage.must_show(&["until 13:17"]);
    stage.press(&["-", "-"]);
    stage.must_show(&["until 13:07"]);
    assert!(stage.sessions().is_empty());
}

#[test]
fn a_stopped_round_is_saved_and_u_takes_it_back() {
    let stage = Stage::new();
    stage.work(REPORT);
    stage.pass(12);
    stage.press(&["0"]);
    assert_eq!(stage.told(), ["12:40 12m Write the report"]);
    assert_eq!(stage.moment(), Moment::Rest);
    stage.must_show(&["Saved 12 min on Write the report. u takes it back", "12 min of 1 h 30 min"]);
    stage.press(&["u"]);
    assert!(stage.sessions().is_empty());
    stage.press(&["ctrl+r"]);
    assert_eq!(stage.sessions().len(), 1);
}

#[test]
fn less_than_two_minutes_is_not_saved_and_life_says_so() {
    let stage = Stage::new();
    stage.work(REPORT);
    stage.pass(1);
    stage.press(&["0"]);
    stage.must_show(&["Less than 2 minutes, so it is not saved"]);
    assert!(stage.sessions().is_empty());
}

#[test]
fn a_round_that_is_over_is_told_once_and_counts_on_until_the_break() {
    let stage = Stage::new();
    stage.work(REPORT);
    stage.press(&["2"]);
    stage.pass(25);
    assert_eq!(*stage.notified.borrow(), ["The round is over: Write the report. Time for a break of 5 min"]);
    stage.must_show(&["The round is over", "● +00:00"]);
    stage.pass(4);
    assert_eq!((stage.sign().as_str(), stage.notified.borrow().len()), ("● +04:00", 1));
    stage.click(&Hit::Timer);
    stage.must_show(&["The round is over", "Write the report", "break of 5 min", "go on"]);
    stage.press(&["enter"]);
    assert_eq!(stage.told(), ["12:40 29m Write the report round"]);
    assert_eq!((stage.moment(), stage.time().as_str()), (Moment::Break, "05:00"));
    stage.pass(5);
    assert_eq!(stage.moment(), Moment::BreakOver);
    assert_eq!(stage.notified.borrow()[1], "The break is over: Write the report. Ready for the next round?");
    stage.press(&["enter"]);
    assert_eq!((stage.moment(), stage.time().as_str()), (Moment::Work, "25:00"));
    stage.must_show(&["● ○ ○ ○", "29 min of 1 h 30 min"]);
}

#[test]
fn n_goes_on_without_a_break_and_b_takes_one_early() {
    let stage = Stage::new();
    stage.work(REPORT);
    stage.pass(26);
    stage.press(&["n"]);
    assert_eq!((stage.moment(), stage.sessions().len()), (Moment::Work, 1));
    stage.pass(3);
    stage.press(&["b"]);
    assert_eq!((stage.moment(), stage.sessions().len()), (Moment::Break, 2));
    stage.press(&["n"]);
    assert_eq!(stage.moment(), Moment::Work);
    assert_eq!(stage.told(), ["12:40 26m Write the report round", "13:06 3m Write the report"]);
}

#[test]
fn the_next_one_starts_by_itself_when_asked_to() {
    let stage = Stage::with_rhythm(&[("focus-round", "10m"), ("focus-next", "by-itself")]);
    stage.work(REPORT);
    stage.pass(12);
    assert_eq!((stage.moment(), stage.time().as_str()), (Moment::Break, "03:00"));
    assert_eq!(stage.told(), ["12:40 10m Write the report round"]);
    stage.pass(4);
    assert_eq!((stage.moment(), stage.time().as_str()), (Moment::Work, "09:00"));
}

#[test]
fn finishing_the_task_saves_its_time_and_one_undo_takes_back_both() {
    let stage = Stage::new();
    stage.work(REPORT);
    stage.pass(12);
    stage.press(&["space"]);
    assert_eq!((stage.state_of(REPORT), stage.told().len()), (EntryState::Done, 1));
    assert_eq!(stage.moment(), Moment::Waiting);
    stage.must_show(&["Done, what is next?", "Answer the letter", "12 min of Monk mode saved"]);
    stage.press(&["enter"]);
    stage.pass(13);
    assert_eq!(stage.moment(), Moment::RoundOver);
    stage.press(&["enter"]);
    assert_eq!(stage.told(), ["12:40 12m Write the report", "12:52 13m Answer the letter round"]);
    let stage = Stage::new();
    stage.work(REPORT);
    stage.pass(12);
    stage.press(&["escape", "1"]);
    stage.select(REPORT);
    stage.press(&["space"]);
    stage.must_show(&["12 min of Monk mode saved"]);
    assert_eq!((stage.state_of(REPORT), stage.told().len()), (EntryState::Done, 1));
    stage.press(&["u"]);
    assert_eq!((stage.state_of(REPORT), stage.told().len()), (EntryState::Open, 0));
}

#[test]
fn f_on_another_task_offers_it_and_the_time_is_split() {
    let stage = Stage::new();
    stage.work(REPORT);
    stage.pass(8);
    stage.press(&["escape"]);
    assert!(!stage.is_focused());
    stage.focus_on(LETTER);
    stage.must_show(&["What are you working on?", "Answer the letter"]);
    stage.press(&["enter"]);
    stage.pass(6);
    stage.press(&["f"]);
    stage.enter("read 20");
    stage.pass(4);
    stage.press(&["0"]);
    assert_eq!(
        stage.told(),
        ["12:40 8m Write the report", "12:48 6m Answer the letter", "12:54 4m Read 20 pages"]
    );
}

#[test]
fn a_habit_and_no_task_at_all_can_be_timed() {
    let stage = Stage::new();
    stage.work(READING);
    stage.must_show(&["Read 20 pages"]);
    stage.pass(5);
    stage.press(&["0", "f"]);
    stage.enter("no task");
    stage.press(&["enter"]);
    stage.pass(3);
    stage.must_show(&["No task"]);
    stage.press(&["space"]);
    stage.must_show(&["There is no task here. f chooses one"]);
    stage.press(&["0"]);
    assert_eq!(stage.told(), ["12:40 5m Read 20 pages", "12:45 3m No task"]);
}

#[test]
fn every_page_shows_the_time_left_in_a_small_window() {
    let stage = Stage::demo(SMALL);
    for page in Page::ALL {
        stage.ui.perform(Act::Go(page));
        stage.settle();
        assert_eq!(stage.sign(), "");
    }
    stage.press(&["1", "f", "enter"]);
    stage.pass(3);
    for page in Page::ALL {
        stage.ui.perform(Act::Go(page));
        stage.settle();
        let header = stage.app.text().lines().take(2).collect::<String>();
        assert!(header.contains("● 22:00") && header.contains("12:43"), "{page:?}\n{}", stage.app.text());
        assert!(!stage.is_focused());
        stage.click(&Hit::Timer);
        assert!(stage.is_focused(), "{page:?}");
    }
}

#[test]
fn nothing_repaints_while_nothing_runs_and_once_a_second_while_it_does() {
    let stage = Stage::new();
    let run = |seconds: i64| {
        let mut frames = 0;
        for _ in 0..seconds {
            stage.clock.set(stage.clock.get().saturating_add(1.second()));
            frames += stage.app.idle(Duration::from_secs(1)).frames;
        }
        frames
    };
    stage.focus_on(REPORT);
    run(2);
    assert_eq!(run(20), 0);
    stage.press(&["enter"]);
    run(2);
    let running = run(20);
    assert!((19..=21).contains(&running), "{running}");
    stage.press(&["escape"]);
    run(2);
    let elsewhere = run(20);
    assert!((19..=21).contains(&elsewhere), "{elsewhere}");
    stage.press(&["f", "enter"]);
    run(2);
    assert_eq!(run(20), 0);
}

#[test]
fn a_running_round_goes_on_after_life_was_closed() {
    let stage = Stage::new();
    stage.work(REPORT);
    stage.pass(5);
    let stage = stage.closed_for(10);
    assert_eq!((stage.moment(), stage.sign().as_str()), (Moment::Work, "● 10:00"));
    let stage = stage.closed_for(50);
    assert_eq!(
        (stage.moment(), stage.told()),
        (Moment::Rest, vec!["12:40 25m Write the report round".to_owned()])
    );
    stage.must_show(&["Saved 25 min on Write the report, the round ended while Life was away"]);
}

#[test]
fn a_stopwatch_left_alone_asks_how_much_to_keep() {
    let left_alone = || {
        let stage = Stage::new();
        stage.focus_on(REPORT);
        stage.press(&["v", "enter"]);
        stage.must_show(&["stopwatch, counts up"]);
        stage.pass(6);
        assert_eq!(stage.time(), "06:00");
        stage.sleep(60);
        stage.must_show(&["How long did you work on Write the report?", "Until Life was away, 12:46"]);
        stage
    };
    let stage = left_alone();
    stage.press(&["enter", "0"]);
    assert_eq!(stage.told(), ["12:40 6m Write the report"]);
    let stage = left_alone();
    stage.press(&["down", "enter"]);
    assert_eq!((stage.moment(), stage.time().as_str()), (Moment::Work, "1:06:00"));
    let stage = left_alone();
    stage.enter("40m");
    assert_eq!((stage.moment(), stage.time().as_str()), (Moment::Paused, "40:00"));
    let stage = left_alone();
    stage.press(&["escape"]);
    assert_eq!((stage.moment(), stage.sign().as_str()), (Moment::Unsure, "● how long?"));
    stage.press(&["enter"]);
    stage.must_show(&["How long did you work on Write the report?"]);
}

#[test]
fn two_windows_share_one_timer_and_save_a_round_once() {
    let one = Stage::new();
    let two = one.beside();
    one.work(REPORT);
    two.app.idle(Duration::from_millis(2100));
    assert_eq!(two.sign(), "● 25:00");
    for _ in 0..26 {
        one.sleep(1);
        two.app.idle(Duration::from_millis(2100));
    }
    assert_eq!((one.moment(), two.moment()), (Moment::RoundOver, Moment::RoundOver));
    assert_eq!(one.notified.borrow().len() + two.notified.borrow().len(), 1);
    one.press(&["0"]);
    two.press(&["f", "0"]);
    assert_eq!(one.told(), ["12:40 26m Write the report round"]);
    assert_eq!(two.moment(), Moment::Rest);
}

#[test]
fn the_lengths_are_changed_from_focus_and_from_the_settings() {
    let stage = Stage::new();
    stage.press(&["f", "s"]);
    stage.must_show(&["Monk mode timer", "A round", "25 min", "Rounds before the long break"]);
    stage.press(&["enter"]);
    stage.enter("50m");
    stage.must_show(&["A round", "50 min"]);
    stage.press(&["escape"]);
    assert_eq!(stage.time(), "50:00");
    stage.press(&["u"]);
    assert_eq!(stage.time(), "25:00");
    stage.press(&["escape", "escape", "s", "k", "k", "k", "k", "k", "enter"]);
    stage.must_show(&["Monk mode timer", "The next one starts by itself"]);
    stage.press(&["5"]);
    assert!(stage.saved().focus.rhythm.goes_on);
}

#[test]
fn a_changed_length_is_only_for_the_next_round() {
    let stage = Stage::new();
    stage.press(&["f", "+", "+"]);
    assert_eq!(stage.time(), "35:00");
    stage.press(&["enter"]);
    stage.pass(35);
    stage.press(&["n"]);
    assert_eq!(stage.time(), "25:00");
}

#[test]
fn statistics_show_a_day_a_week_a_month_and_a_year() {
    let stage = Stage::demo(USUAL);
    let looked_at = || stage.ui.screen().with(|screen: &Screen| (screen.focus.period, screen.focus.day));
    stage.press(&["f", "tab", "tab"]);
    stage.must_show(&[
        "21 to 27 December",
        "Time per day",
        "Hours",
        "By task",
        "By list",
        "By tag",
        "Records",
    ]);
    stage.press(&["h"]);
    stage.must_show(&["14 to 20 December", "the week before"]);
    stage.press(&["l", "l"]);
    stage.must_show(&["There is nothing later yet", "21 to 27 December"]);
    stage.press(&["v"]);
    stage.must_show(&["December 2026"]);
    stage.press(&["["]);
    stage.must_show(&["November 2026"]);
    stage.press(&["t", "v"]);
    stage.must_show(&["Every day", "Jan", "Dec"]);
    stage.click(&Hit::Statistics(Period::Day, date(2026, 12, 21)));
    assert_eq!(looked_at(), (Period::Day, date(2026, 12, 21)));
    stage.must_show(&["Monday, 21 December"]);
    stage.click(&Hit::Statistics(Period::Week, date(2026, 12, 21)));
    stage.click(&Hit::Act(Act::PreviousPeriod));
    stage.must_show(&["14 to 20 December"]);
    stage.press(&["tab", "tab", "tab", "escape"]);
    assert!(stage.is_focused());
    stage.press(&["escape", "escape"]);
    assert!(!stage.is_focused());
}

#[test]
fn an_empty_page_of_statistics_says_how_to_begin() {
    let stage = Stage::new();
    stage.press(&["f", "shift+tab"]);
    stage.must_show(&["Press f on a task and Enter to begin, or a to write down time that has passed"]);
    stage.press(&["a"]);
    stage.enter("45m Write the report");
    assert_eq!(stage.told().len(), 1);
    stage.must_show(&["These records have no time of day"]);
    stage.press(&["h"]);
    stage.must_show(&["No time in Monk mode in this week. Press a to add some, h for the week before"]);
}

#[test]
fn the_form_of_a_new_record_says_monk_mode() {
    let stage = Stage::new();
    stage.press(&["/"]);
    stage.enter("new monk mode record");
    stage.must_show(&["New Monk mode record", "How long", "Whole round"]);
    assert!(!stage.app.text().to_lowercase().contains("focus"), "{}", stage.app.text());
}

#[test]
fn the_details_of_a_task_keep_a_space_after_monk_mode() {
    for size in [SMALL, (100, 30), USUAL, (200, 55)] {
        let stage = Stage::demo(size);
        stage.press(&["2"]);
        stage.ui.screen().update(|screen| screen.select(RowId::Entry("pricing-page".to_owned())));
        stage.press(&["enter"]);
        stage.must_show(&["Monk mode 50 min of 1 h 30 min"]);
    }
}

#[test]
fn a_record_is_added_corrected_and_dropped() {
    let stage = Stage::new();
    stage.press(&["f", "tab", "tab", "a"]);
    stage.enter("45m Write the report");
    let added = stage.sessions().remove(0);
    assert_eq!((added.minutes, added.entry.as_deref(), added.day), (45, Some(REPORT), TODAY));
    stage.press(&["i"]);
    stage.must_show(&["Monk mode record", "How long", "Write the report", "Whole round"]);
    assert!(!stage.app.text().to_lowercase().contains("focus"), "{}", stage.app.text());
    stage.press(&["tab", "ctrl+u"]);
    stage.enter("1h");
    let corrected = stage.sessions().remove(0);
    assert_eq!((corrected.minutes, corrected.entry.as_deref()), (60, Some(REPORT)));
    stage.press(&["d", "d"]);
    assert!(stage.sessions().is_empty());
    stage.press(&["u"]);
    assert_eq!(stage.sessions(), [corrected]);
}

const EVERY_SIZE: [(u16, u16); 3] = [SMALL, USUAL, (200, 55)];

#[test]
fn the_page_says_monk_mode_and_that_it_silences_nothing() {
    let in_two_lines: &[&str] = &["One task and a timer. It does not", "silence your phone or laptop."];
    let in_short: &[&str] = &["Monk mode silences nothing."];
    let told =
        [(SMALL, in_two_lines), (USUAL, in_two_lines), ((200, 55), in_two_lines), ((60, 16), in_short)];
    for (size, lines) in told {
        let stage = Stage::demo(size);
        stage.press(&["f"]);
        stage.must_show(&["Monk mode", "start", "another task"]);
        stage.must_show(lines);
        assert!(stage.shows("silence"), "{size:?}\n{}", stage.app.text());
        stage.press(&["enter"]);
        stage.must_show(&["pause"]);
        assert!(!stage.shows("silence"), "{size:?}");
    }
}

#[test]
fn no_screen_shows_the_old_name_of_the_mode() {
    for size in EVERY_SIZE {
        let stage = Stage::demo(size);
        let is_clean = |place: &str| {
            let shown = stage.app.text().to_lowercase();
            assert!(!shown.contains("focus"), "{size:?} {place}\n{}", stage.app.text());
        };
        for page in ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"] {
            stage.press(&[page]);
            is_clean(page);
            stage.press(&["v"]);
            is_clean(&format!("the next view of {page}"));
            stage.press(&["s"]);
            is_clean("settings");
            stage.press(&["escape", "escape"]);
        }
        stage.press(&["f"]);
        is_clean("before a round");
        for key in ["?", "escape", "s", "escape", "enter", "enter", "0", "tab", "tab", "tab"] {
            stage.press(&[key]);
            if key != "?" || size != USUAL && size != (200, 55) {
                is_clean(key);
            }
        }
        stage.press(&["escape", "escape", "3", "shift+s"]);
        is_clean("what the calendar shows");
    }
}

#[test]
fn the_old_word_finds_monk_mode_and_old_lines_still_save_a_focus_record() {
    let stage = Stage::new();
    stage.press(&["/"]);
    stage.app.type_text("focus");
    stage.settle();
    stage.must_show(&["Monk mode, with a timer", "New Monk mode record"]);
    stage.press(&["escape", "a"]);
    stage.enter("focus 45m Write the report");
    assert_eq!(stage.told().len(), 1);
    assert_eq!(stage.saved().focus.sessions[0].minutes, 45);
    stage.press(&["/"]);
    stage.enter("focus");
    assert!(stage.is_focused(), "{}", stage.app.text());
}

#[test]
fn a_click_on_u_after_a_saved_round_still_undoes_it() {
    let stage = Stage::new();
    stage.work(REPORT);
    stage.pass(12);
    stage.press(&["escape", "1"]);
    stage.select(REPORT);
    stage.press(&["space"]);
    let (y, line) = (0..)
        .zip(stage.app.text().lines().map(str::to_owned).collect::<Vec<_>>())
        .find(|(_, line)| line.contains("u to undo"))
        .expect("nothing to click");
    let x = line[..line.find("u to undo").unwrap()].chars().count();
    assert!(line.contains("12 min of Monk mode saved"), "{line}");
    stage.app.click(x as u16, y);
    stage.settle();
    assert_eq!((stage.state_of(REPORT), stage.told().len()), (EntryState::Open, 0));
}

#[test]
fn a_task_tells_how_much_was_planned_and_done() {
    let stage = Stage::demo(USUAL);
    stage.must_show(&["50m of 1h30m"]);
    stage.ui.screen().update(|screen| screen.select(RowId::Entry("pricing-page".to_owned())));
    stage.press(&["f"]);
    stage.must_show(&["50 min of 1 h 30 min, 2 rounds to go"]);
    stage.press(&["enter"]);
    stage.pass(10);
    stage.must_show(&["1 h of 1 h 30 min, 2 rounds to go"]);
    stage.press(&["escape", "2"]);
    stage.ui.screen().update(|screen| screen.select(RowId::Entry("pricing-page".to_owned())));
    stage.settle();
    assert!(stage.line_with("Monk mode ").contains("1 h of 1 h 30 min"));
    stage.must_show(&["2 rounds to go"]);
}

#[test]
fn the_calendar_and_the_review_know_the_time_in_focus() {
    let stage = Stage::demo(USUAL);
    stage.press(&["9"]);
    assert!(stage.line_with("Monk mode ").contains("rounds"));
    stage.press(&["3", "["]);
    assert!(!stage.shows("┃"));
    stage.press(&["shift+s"]);
    stage.must_show(&["Monk mode"]);
    stage.enter("monk");
    stage.press(&["escape"]);
    assert!(stage.shows("┃"), "{}", stage.app.text());
}

#[test]
fn every_moment_paints_at_every_size() {
    let moments: [(&[&str], i64, &[&str]); 7] = [
        (&["f"], 0, &[]),
        (&["f", "enter"], 3, &[]),
        (&["f", "enter"], 3, &["enter"]),
        (&["f", "enter"], 27, &[]),
        (&["f", "enter"], 27, &["enter"]),
        (&["f", "enter"], 5, &["space"]),
        (&["f", "v", "enter"], 5, &[]),
    ];
    for (before, minutes, after) in moments {
        let stage = Stage::demo((200, 60));
        stage.press(before);
        stage.pass(minutes);
        stage.press(after);
        for size in [
            (200, 60),
            (160, 45),
            (120, 40),
            (89, 24),
            (80, 24),
            (60, 20),
            (40, 12),
            (24, 8),
            (10, 3),
            (1, 1),
        ] {
            stage.app.resize(size.0, size.1);
            for page in Page::ALL {
                stage.ui.perform(Act::Go(page));
                stage.app.render();
            }
            stage.click_timer_or_focus();
            stage.app.render();
            for _ in 0..2 {
                stage.ui.perform(Act::NextPane);
                for _ in Period::ALL {
                    stage.ui.perform(Act::NextView);
                    stage.app.render();
                }
            }
            stage.ui.perform(Act::Close);
            stage.ui.perform(Act::Close);
        }
    }
}

type Color = (u8, u8, u8);

impl Stage {
    fn colors_of_the_sun(&self) -> Vec<(u16, Vec<Color>)> {
        let (width, height) = self.app.size();
        let frame = self.app.render();
        let is_sun = |x: u16, y: u16| {
            self.ui.screen().with(|screen| screen.hit(i32::from(x), i32::from(y))) == Some(Hit::Sun)
        };
        let rows = (0..height).map(|y| {
            let background = |x: u16| {
                let color = frame.cell(u32::from(x), u32::from(y)).unwrap().bg;
                (color.r, color.g, color.b)
            };
            let row = (0..width).filter(|x| is_sun(*x, y)).map(background).collect::<Vec<_>>();
            (y, row)
        });
        rows.filter(|(_, row)| !row.is_empty()).collect()
    }

    fn lit_rows(&self) -> Vec<u16> {
        let base = Palette::default().base;
        let is_lit = |color: &Color| {
            let far = |one: u8, other: u8| i32::from(one.abs_diff(other));
            far(color.0, base.0) + far(color.1, base.1) + far(color.2, base.2) > 150
        };
        let rows = self.colors_of_the_sun().into_iter();
        rows.filter(|(_, row)| row.iter().filter(|color| is_lit(color)).count() * 2 > row.len())
            .map(|(y, _)| y)
            .collect()
    }

    fn middle_of_the_sun(&self) -> (u16, u16) {
        let (width, height) = self.app.size();
        let is_sun = |(x, y): &(u16, u16)| {
            self.ui.screen().with(|screen| screen.hit(i32::from(*x), i32::from(*y))) == Some(Hit::Sun)
        };
        let places: Vec<(u16, u16)> =
            (0..height).flat_map(|y| (0..width).map(move |x| (x, y))).filter(is_sun).collect();
        places[places.len() / 2]
    }
}

#[test]
fn the_sun_sinks_with_a_round_and_rises_with_a_stopwatch() {
    for size in [USUAL, SMALL] {
        let stage = Stage::with(three_things(), size);
        stage.focus_on(REPORT);
        let whole = stage.lit_rows();
        assert_eq!(whole.len(), if size == USUAL { 26 } else { 18 });
        stage.press(&["enter"]);
        stage.pass(10);
        let later = stage.lit_rows();
        assert!(later.len() < whole.len() * 7 / 10 && later.last() == whole.last(), "{later:?}");
        stage.pass(10);
        assert!(stage.lit_rows().len() < later.len());
        stage.pass(6);
        assert!(stage.lit_rows().is_empty());
        stage.press(&["0", "v"]);
        assert!(stage.lit_rows().is_empty());
        stage.press(&["enter"]);
        stage.pass(20);
        let risen = stage.lit_rows();
        assert!((whole.len() / 4..=whole.len() / 2).contains(&risen.len()), "{risen:?}");
        assert_eq!(risen.last(), whole.last());
    }
}

#[test]
fn a_click_on_the_sun_starts_and_pauses_and_the_wheel_moves_the_end() {
    let stage = Stage::new();
    stage.focus_on(LETTER);
    let (x, y) = stage.middle_of_the_sun();
    stage.app.scroll(x, y, false);
    stage.settle();
    assert_eq!(stage.time(), "30:00");
    stage.app.scroll(x, y, true);
    stage.settle();
    assert_eq!(stage.time(), "25:00");
    stage.app.click(x, y);
    stage.settle();
    assert_eq!(stage.moment(), Moment::Work);
    stage.app.click(x, y);
    stage.settle();
    assert_eq!(stage.moment(), Moment::Paused);
    stage.must_show(&["paused", "go on"]);
    stage.click(&Hit::Act(Act::Focus));
    stage.must_show(&["What are you working on?"]);
}

#[test]
fn the_page_says_what_the_task_is_for_and_what_comes_next() {
    let stage = Stage::demo(SMALL);
    stage.ui.screen().update(|screen| screen.select(RowId::Entry("pricing-page".to_owned())));
    stage.press(&["f"]);
    stage.must_show(&["★ Finish the pricing page", "for Launch the product", "2 rounds to go"]);
    assert!(!stage.shows("…"), "{}", stage.app.text());
    let long = "Write to everyone who answered the first letter and ask what they would pay for it";
    let mut things = three_things();
    let day = fields! { "type": "task", "text": long, "day": TODAY, "state": "open" };
    things.push(Change::set("entry", "long", day));
    let stage = Stage::with(things, SMALL);
    stage.focus_on("long");
    stage.must_show(&["Write to everyone who answered", "would pay for it"]);
}

fn with_steps() -> Vec<Change> {
    let step = |reference: &str, text: &str| {
        let fields = fields! { "type": "task", "text": text, "state": "open", "parent": REPORT };
        Change::set("entry", reference, fields)
    };
    let mut things = three_things();
    things.extend([step("plan", "Plan it"), step("draft", "Draft it"), step("send", "Send it")]);
    things
}

#[test]
fn a_finished_task_comes_back_into_focus_with_its_round() {
    let stage = Stage::new();
    stage.focus_on(REPORT);
    stage.press(&["space"]);
    stage.app.idle(Duration::from_secs(2));
    assert!(!stage.shows("★ Write the report"));
    stage.press(&["u"]);
    assert_eq!(stage.state_of(REPORT), EntryState::Open);
    stage.must_show(&["★ Write the report", "Space done"]);

    stage.press(&["enter"]);
    stage.pass(10);
    stage.press(&["space"]);
    assert_eq!((stage.moment(), stage.told().len()), (Moment::Waiting, 1));
    stage.pass(5);
    stage.press(&["u"]);
    assert_eq!((stage.moment(), stage.time().as_str()), (Moment::Work, "15:00"));
    stage.must_show(&["★ Write the report"]);
    assert!(stage.told().is_empty());
    stage.pass(2);
    stage.press(&["0"]);
    assert_eq!(stage.told(), ["12:40 12m Write the report"]);
}

#[test]
fn a_finished_habit_comes_back_into_focus() {
    let stage = Stage::new();
    stage.focus_on(READING);
    stage.press(&["space"]);
    stage.app.idle(Duration::from_secs(2));
    stage.press(&["u"]);
    stage.must_show(&["Read 20 pages"]);
}

#[test]
fn j_and_k_in_focus_pass_over_done_things_and_notes() {
    let mut things = three_things();
    things.push(Change::set("entry", LETTER, fields! { "state": "done" }));
    let note = fields! { "type": "note", "text": "An idea", "day": TODAY, "state": "open" };
    things.push(Change::set("entry", "idea", note));
    let stage = Stage::with(things, USUAL);
    stage.focus_on(REPORT);
    for _ in 0..5 {
        assert!(!stage.shows("An idea") && !stage.shows("Answer the letter"), "{}", stage.app.text());
        stage.press(&["j"]);
    }
    stage.must_show(&["Read 20 pages"]);
    stage.press(&["k", "enter"]);
    assert_eq!(stage.moment(), Moment::Work);
    stage.must_show(&["Write the report"]);
}

#[test]
fn f_on_a_done_task_or_a_note_says_why_and_stays() {
    let mut things = three_things();
    things.push(Change::set("entry", LETTER, fields! { "state": "done" }));
    let note = fields! { "type": "note", "text": "An idea", "day": TODAY, "state": "open" };
    things.push(Change::set("entry", "idea", note));
    let stage = Stage::with(things, USUAL);
    stage.press(&["4"]);
    for (id, why) in [(LETTER, "This one is done"), ("idea", "A note takes no time")] {
        stage.focus_on(id);
        assert!(!stage.is_focused());
        stage.must_show(&[why]);
    }
    stage.focus_on(REPORT);
    assert!(stage.is_focused());
}

#[test]
fn a_plain_number_is_a_length_in_minutes() {
    for (typed, time) in
        [("40", "40:00"), ("1", "01:00"), ("2", "02:00"), ("90", "1:30:00"), ("1h", "1:00:00")]
    {
        let stage = Stage::new();
        stage.focus_on(REPORT);
        stage.press(&["s", "enter"]);
        stage.enter(typed);
        stage.press(&["escape"]);
        assert_eq!(stage.time(), time, "{typed}");
    }
}

#[test]
fn finishing_a_task_says_how_many_open_steps_it_closes() {
    for keys in [&["space"][..], &["f", "space"]] {
        let stage = Stage::with(with_steps(), USUAL);
        stage.select(REPORT);
        stage.press(keys);
        stage.must_show(&["Done: Write the report and 3 open steps, u to undo"]);
        stage.press(&["u"]);
        stage.must_show(&["Undone: Write the report and 3 more"]);
    }
}

#[test]
fn open_steps_stand_under_the_task_and_a_click_chooses_one() {
    for size in [USUAL, SMALL] {
        let stage = Stage::with(with_steps(), size);
        stage.focus_on(REPORT);
        stage.must_show(&["◦ Plan it", "◦ Draft it", "◦ Send it"]);
        stage.click(&Hit::Row(RowId::Entry("draft".to_owned())));
        assert!(!stage.shows("◦ Plan it"), "{}", stage.app.text());
        stage.must_show(&["Draft it"]);
    }
}

#[test]
fn a_time_with_hours_is_readable_in_every_window() {
    for size in [(130, 40), (100, 30), (80, 24), (80, 18), (60, 20), (40, 12)] {
        let stage = Stage::with(three_things(), size);
        stage.focus_on(REPORT);
        stage.press(&["s", "enter"]);
        stage.enter("90");
        stage.press(&["escape"]);
        let has_sun = !stage.colors_of_the_sun().is_empty();
        let is_plain = stage.shows("1:30:00");
        assert_eq!(
            is_plain,
            matches!(size, (60, 20) | (80, 18) | (40, 12)),
            "{size:?} {has_sun}\n{}",
            stage.app.text()
        );
    }
}

impl Stage {
    fn click_timer_or_focus(&self) {
        self.ui.perform(Act::Go(Page::Cockpit));
        self.ui.perform(Act::Focus);
        self.ui.perform(Act::Close);
        if !self.is_focused() {
            self.ui.perform(Act::Focus);
        }
    }
}

#[test]
fn a_second_space_never_finishes_the_task_that_is_only_offered() {
    for before in [&[][..], &["enter"]] {
        let stage = Stage::new();
        stage.focus_on(REPORT);
        stage.press(before);
        if !before.is_empty() {
            stage.pass(5);
        }
        stage.app.press("space");
        stage.app.press("space");
        stage.settle();
        stage.press(&["space"]);
        assert_eq!(
            (stage.state_of(REPORT), stage.state_of(LETTER)),
            (EntryState::Done, EntryState::Open),
            "{}",
            stage.app.text()
        );
        stage.must_show(&["Enter starts it", "Answer the letter"]);
        stage.press(&["u"]);
        assert_eq!(stage.state_of(REPORT), EntryState::Open);
        stage.must_show(&["★ Write the report"]);
        stage.press(&["space"]);
        assert_eq!(stage.state_of(REPORT), EntryState::Done);
        stage.press(&["enter"]);
        assert_eq!(stage.moment(), Moment::Work);
        stage.must_show(&["Answer the letter"]);
        stage.press(&["space"]);
        assert_eq!(stage.state_of(LETTER), EntryState::Done);
    }
}

#[test]
fn redo_after_undo_offers_the_next_task_and_not_the_finished_one() {
    let stage = Stage::new();
    stage.work(REPORT);
    stage.pass(5);
    stage.press(&["space", "u"]);
    stage.pass(1);
    stage.press(&["ctrl+r"]);
    assert_eq!(stage.state_of(REPORT), EntryState::Done);
    stage.must_show(&["Answer the letter"]);
    stage.press(&["enter"]);
    stage.pass(3);
    stage.press(&["0"]);
    assert!(stage.told().last().unwrap().contains("Answer the letter"), "{:?}", stage.told());
}

#[test]
fn the_buttons_of_focus_keep_their_places() {
    for size in [USUAL, SMALL, (118, 30), (60, 20)] {
        let stage = Stage::with(with_steps(), size);
        stage.focus_on(REPORT);
        let place = |act: Act| {
            let places = (0..size.1).flat_map(|y| (0..size.0).map(move |x| (x, y)));
            let is_there = |(x, y): &(u16, u16)| {
                let hit = stage.ui.screen().with(|screen| screen.hit(i32::from(*x), i32::from(*y)));
                hit == Some(Hit::Act(act))
            };
            places.filter(|(_, y)| *y > 1).find(is_there)
        };
        let shown = |acts: &[Act]| acts.iter().map(|act| place(*act)).collect::<Vec<_>>();
        let first = [Act::Open, Act::Toggle, Act::Longer, Act::Shorter];
        let at_rest = shown(&first);
        assert!(at_rest.iter().all(Option::is_some), "{size:?}\n{}", stage.app.text());
        stage.press(&["enter"]);
        let stop = shown(&[Act::StopTimer]);
        for keys in [&["enter"][..], &["enter"], &["b"], &["n"], &["space"], &["space"]] {
            stage.press(keys);
            assert_eq!(shown(&first), at_rest, "{size:?} {keys:?}\n{}", stage.app.text());
            assert_eq!(shown(&[Act::StopTimer]), stop, "{size:?} {keys:?}");
        }
        let (x, y) = at_rest[1].unwrap();
        stage.app.click(x, y);
        stage.settle();
        assert_eq!(stage.state_of(LETTER), EntryState::Open, "{size:?}");
    }
}

#[test]
fn a_refusal_goes_away_with_the_next_task_and_a_length_out_of_range_is_explained() {
    let mut things = three_things();
    things.push(Change::set("entry", LETTER, fields! { "state": "done" }));
    let stage = Stage::with(things, USUAL);
    stage.press(&["4"]);
    stage.focus_on(LETTER);
    stage.must_show(&["This one is done"]);
    stage.focus_on(REPORT);
    assert!(stage.is_focused() && !stage.shows("This one is done"));
    stage.press(&["s", "enter"]);
    stage.app.type_text("9999");
    stage.settle();
    stage.must_show(&["A length is 1 minute to 24 hours"]);
}
