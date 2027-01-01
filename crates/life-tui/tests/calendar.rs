use jiff::civil::{Date, DateTime, date};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use life_agent::agent::Standing;
use life_agent::keys::Keys;
use life_core::event::Value;
use life_core::remind::Told;
use life_core::timer::Keeper;
use life_core::views::{CalendarView, Views};
use life_core::{Author, Change, Fields, Store, demo, fields};
use life_tui::details::Detail;
use life_tui::keys::Act;
use life_tui::outside::Outside;
use life_tui::page::Page;
use life_tui::pixels::Squares;
use life_tui::screen::{Hit, RowId, Screen};
use life_tui::tasks::Column;
use life_tui::theme::Palette;
use life_tui::timegrid::Place;
use life_tui::ui::{Assistant, Options, Ui};
use opentui::input::Modifiers;
use opentui::prelude::{Event, MouseButton, MouseEvent, MouseEventKind};
use opentui::testing::TestApp;
use std::cell::Cell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);
const USUAL: (u16, u16) = (130, 40);
const TOMORROW: Date = date(2026, 12, 28);
const TUESDAY: Date = date(2026, 12, 29);
const WEDNESDAY: Date = date(2026, 12, 30);
const SMALL: (u16, u16) = (80, 24);

fn long_ago() -> Timestamp {
    "2026-12-01T08:00:00Z".parse().unwrap()
}

struct Stage {
    app: TestApp,
    ui: Ui,
    folder: TempDir,
    clock: Rc<Cell<DateTime>>,
}

impl Stage {
    fn open(folder: TempDir, size: (u16, u16), page: Page, is_demo: bool) -> Self {
        let store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        let app = TestApp::new(size.0, size.1);
        let clock = Rc::new(Cell::new(TODAY.at(12, 40, 0, 0)));
        let (shown, state) = (clock.clone(), folder.path().join("state"));
        let options = Options {
            clock: Box::new(move || shown.get().to_zoned(TimeZone::UTC).unwrap()),
            palette: Box::new(Palette::default),
            open_link: Box::new(|_| Ok(())),
            notify: Box::new(|_, _| {}),
            told: Told::in_folder(state.clone()),
            views: Views::in_folder(state.clone()),
            keeper: Keeper::in_folder(state.clone()),
            squares: Squares::default(),
            outside: Outside::untouched(folder.path().join("home")),
            page,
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
        let stage = Self { app, ui, folder, clock };
        stage.settle();
        stage
    }

    fn demo() -> Self {
        Self::demo_at(USUAL, Page::Calendar)
    }

    fn demo_at(size: (u16, u16), page: Page) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        demo::fill(&mut store, TODAY).unwrap();
        Self::open(folder, size, page, true)
    }

    fn with(changes: Vec<Change>) -> Self {
        let folder = TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap().with_clock(long_ago);
        store.commit(Author::Me, changes).unwrap();
        Self::open(folder, USUAL, Page::Calendar, false)
    }

    fn opened_again(self) -> Self {
        let Self { app, ui, folder, .. } = self;
        drop((app, ui));
        Self::open(folder, USUAL, Page::Calendar, false)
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
        self.press(&["a"]);
        self.enter(text);
    }

    fn choose(&self, text: &str) {
        let id = RowId::Entry(self.reference(text));
        self.ui.screen().update(|screen| screen.select(id.clone()));
        self.settle();
        assert_eq!(self.selected(), id, "{text} is not shown");
    }

    fn store(&self) -> Store {
        Store::open(self.folder.path(), "desktop").unwrap()
    }

    fn reference(&self, text: &str) -> String {
        let store = self.store();
        let mut found = store.records("entry").filter(|record| record.fields["text"] == text);
        found.next().unwrap_or_else(|| panic!("no task {text}")).reference.clone()
    }

    fn field(&self, text: &str, name: &str) -> Value {
        let store = self.store();
        let record = store.record("entry", &self.reference(text)).unwrap();
        record.fields.get(name).cloned().unwrap_or(Value::Null)
    }

    fn selected(&self) -> RowId {
        self.ui.screen().with(|screen| screen.selected().cloned().unwrap())
    }

    fn selected_title(&self) -> String {
        self.ui.screen().with(|screen| screen.title_of(screen.selected().unwrap()))
    }

    fn shows(&self, text: &str) -> bool {
        self.app.text().contains(text)
    }

    fn must_show(&self, text: &str) {
        assert!(self.shows(text), "no {text:?} in\n{}", self.app.text());
    }

    fn places_of(&self, wanted: &Hit) -> Vec<(u16, u16)> {
        let (width, height) = self.app.size();
        let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let is_wanted = |(x, y): &(u16, u16)| {
            let hit = self.ui.screen().with(|screen| screen.hit(i32::from(*x), i32::from(*y)));
            hit.as_ref() == Some(wanted)
        };
        places.filter(is_wanted).collect()
    }

    fn place_of(&self, wanted: &Hit) -> (u16, u16) {
        let places = self.places_of(wanted);
        *places.last().unwrap_or_else(|| panic!("no {wanted:?} in\n{}", self.app.text()))
    }

    fn click(&self, wanted: &Hit) {
        let (x, y) = self.place_of(wanted);
        self.app.click(x, y);
        self.settle();
    }

    fn click_with(&self, wanted: &Hit, button: MouseButton, modifiers: Modifiers) {
        let (x, y) = self.place_of(wanted);
        for kind in [MouseEventKind::Down(button), MouseEventKind::Up(button)] {
            self.app.event(Event::Mouse(MouseEvent { kind, x, y, modifiers }));
        }
        self.settle();
    }

    fn hold(&self, from: (u16, u16), to: (u16, u16)) {
        let left = MouseButton::Left;
        self.app.mouse(MouseEventKind::Down(left), from.0, from.1);
        for (x, y) in between(from, to) {
            self.app.mouse(MouseEventKind::Drag(left), x, y);
        }
        self.settle();
    }

    fn let_go(&self, at: (u16, u16)) {
        self.app.mouse(MouseEventKind::Up(MouseButton::Left), at.0, at.1);
        self.settle();
    }

    fn carry(&self, from: (u16, u16), to: (u16, u16)) {
        self.hold(from, to);
        self.let_go(to);
    }

    fn block(&self, text: &str, day: Date) -> (u16, u16) {
        self.first_place_of(&Hit::Thing(RowId::Entry(self.reference(text)), day))
    }

    fn first_place_of(&self, wanted: &Hit) -> (u16, u16) {
        *self.places_of(wanted).first().unwrap_or_else(|| panic!("no {wanted:?} in\n{}", self.app.text()))
    }

    fn time(&self, day: Date, minute: u32) -> (u16, u16) {
        let (width, height) = self.app.size();
        let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
        let is_it = |(x, y): &(u16, u16)| {
            let place = self.ui.screen().with(|screen| screen.place_at(i32::from(*x), i32::from(*y)));
            matches!(place, Some(Place::Time(on, row)) if on == day && row.from <= minute && minute < row.to)
        };
        let found: Vec<(u16, u16)> = places.filter(is_it).collect();
        *found.get(6).unwrap_or_else(|| panic!("no {minute} on {day} in\n{}", self.app.text()))
    }

    fn see<T>(&self, look: impl FnOnce(&Screen) -> T) -> T {
        self.ui.screen().with(look)
    }

    fn show(&self, view: CalendarView) {
        self.click(&Hit::View(view));
        assert_eq!(self.see(|screen| screen.calendar.view()), view, "{}", self.app.text());
    }

    fn stand_at(&self, day: Date, minute: u32) {
        let (x, y) = self.time(day, minute);
        self.app.click(x, y);
        self.settle();
        assert_eq!(self.selected(), RowId::Calendar);
    }

    fn after_a_pause(&self) {
        self.app.idle(Duration::from_millis(900));
    }

    fn when(&self, text: &str) -> [Value; 4] {
        ["day", "time", "minutes", "last_day"].map(|name| self.field(text, name))
    }

    fn write_elsewhere(&self, changes: Vec<Change>) {
        let mut store = Store::open(self.folder.path(), "phone").unwrap().with_clock(long_ago);
        store.commit(Author::Me, changes).unwrap();
        self.app.idle(Duration::from_millis(1500));
    }
}

fn between(from: (u16, u16), to: (u16, u16)) -> Vec<(u16, u16)> {
    let steps = 6_i32;
    let at = |one: u16, other: u16, step: i32| {
        (i32::from(one) + (i32::from(other) - i32::from(one)) * step / steps) as u16
    };
    (1..=steps).map(|step| (at(from.0, to.0, step), at(from.1, to.1, step))).collect()
}

fn thing(kind: &str, text: &str, more: Fields) -> Change {
    let mut fields = fields! { "type": kind, "text": text, "state": "open" };
    fields.extend(more);
    Change::set("entry", text.to_lowercase().replace(' ', "-"), fields)
}

fn meeting(day: Date, time: &str, minutes: u32) -> Change {
    thing("event", "Meeting", fields! { "day": day, "time": time, "minutes": minutes })
}

fn something_to_plan() -> Vec<Change> {
    vec![thing("task", "Read a book", Fields::new())]
}

fn told(day: &str, time: &str, minutes: u32) -> [Value; 4] {
    [day.into(), time.into(), minutes.into(), Value::Null]
}

#[test]
fn a_block_is_dragged_to_another_time_and_day_and_one_undo_takes_it_back() {
    let stage = Stage::with(vec![meeting(TODAY, "10:15", 60)]);
    let from = stage.block("Meeting", TODAY);
    let to = stage.time(TOMORROW, 14 * 60);
    stage.hold(from, to);
    stage.must_show("Move to Mon 28 Dec, 14:15–15:15: Meeting");
    stage.must_show("14:15–15:15");
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "10:15", 60));
    stage.let_go(to);
    assert_eq!(stage.when("Meeting"), told("2026-12-28", "14:15", 60));
    stage.must_show("Moved to Mon 28 Dec, 14:15–15:15: Meeting. Press u to undo");
    assert_eq!(stage.selected(), RowId::Entry("meeting".to_owned()));
    stage.press(&["u"]);
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "10:15", 60));
}

#[test]
fn the_lower_edge_makes_it_longer_and_escape_leaves_everything_as_it_was() {
    let stage = Stage::with(vec![meeting(TODAY, "10:00", 60)]);
    let edge = stage.place_of(&Hit::Edge("meeting".to_owned(), TODAY));
    let (_, y) = stage.time(TODAY, 12 * 60 + 30);
    stage.hold(edge, (edge.0, y));
    stage.must_show("10:00–13:00");
    stage.press(&["escape"]);
    stage.let_go((edge.0, y));
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "10:00", 60));
    let edge = stage.place_of(&Hit::Edge("meeting".to_owned(), TODAY));
    stage.carry(edge, (edge.0, y));
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "10:00", 180));
    stage.must_show("Takes 3h now: Meeting");
}

#[test]
fn an_empty_area_becomes_a_new_thing_with_exactly_that_time_and_length() {
    let stage = Stage::with(something_to_plan());
    stage.carry(stage.time(TUESDAY, 9 * 60), stage.time(TUESDAY, 10 * 60));
    assert!(stage.ui.is_typing());
    stage.app.type_text("Write the report");
    stage.settle();
    let preview = stage.ui.capture_preview();
    assert!(preview.contains("09:00") && preview.contains("29 Dec"), "{preview}");
    stage.press(&["enter"]);
    assert_eq!(stage.when("Write the report"), told("2026-12-29", "09:00", 90));
    assert_eq!(stage.field("Write the report", "type"), "task");
    assert_eq!(stage.selected_title(), "Write the report");
}

#[test]
fn a_click_chooses_a_time_a_second_one_adds_there_and_typed_words_win() {
    let stage = Stage::with(something_to_plan());
    let place = stage.time(TOMORROW, 15 * 60);
    stage.app.click(place.0, place.1);
    stage.settle();
    assert!(!stage.ui.is_typing());
    stage.must_show("+ 15:00");
    stage.app.click(place.0, place.1);
    stage.settle();
    stage.enter("Call Anna");
    assert_eq!(stage.field("Call Anna", "time"), "15:00");
    assert_eq!(stage.field("Call Anna", "minutes"), Value::Null);
    stage.stand_at(TOMORROW, 17 * 60);
    stage.add("9:15 Dentist @wed");
    assert_eq!([stage.field("Dentist", "day"), stage.field("Dentist", "time")], ["2026-12-30", "09:15"]);
}

#[test]
fn a_block_is_chosen_with_a_click_and_opened_with_the_next_one() {
    let stage = Stage::demo();
    let prints = Hit::Thing(RowId::Entry(stage.reference("Order the test prints")), TOMORROW);
    stage.click(&prints);
    assert_eq!(stage.selected_title(), "Order the test prints");
    assert!(!stage.shows("+ Subtask"));
    stage.click(&prints);
    stage.must_show("Tomorrow, 28 December");
    assert!(matches!(stage.selected(), RowId::Detail(Detail::Title)));
    stage.must_show("Lunch with Marta");
    stage.press(&["escape"]);
    assert_eq!(stage.selected_title(), "Order the test prints");
    assert!(!stage.shows("+ Subtask"));
}

#[test]
fn the_details_take_the_place_of_the_grid_in_a_small_window() {
    let stage = Stage::demo_at(SMALL, Page::Calendar);
    stage.press(&["1", "3", "g", "g", "}"]);
    stage.press(&["enter"]);
    stage.must_show("‹ Calendar");
    assert!(!stage.shows("all day"));
    stage.press(&["escape"]);
    stage.must_show("all day");
}

#[test]
fn the_all_day_row_takes_the_time_away_and_the_grid_gives_one() {
    let stage = Stage::with(vec![
        meeting(TODAY, "10:00", 60),
        thing("task", "Buy milk", fields! { "day": TOMORROW }),
    ]);
    stage.carry(stage.block("Meeting", TODAY), stage.first_place_of(&Hit::Place(Place::AllDay(TUESDAY))));
    assert_eq!(stage.field("Meeting", "day"), "2026-12-29");
    assert_eq!(stage.field("Meeting", "time"), Value::Null);
    stage.carry(stage.block("Buy milk", TOMORROW), stage.time(TODAY, 18 * 60 + 30));
    assert_eq!([stage.field("Buy milk", "day"), stage.field("Buy milk", "time")], ["2026-12-27", "18:30"]);
    assert_eq!(stage.field("Buy milk", "minutes"), Value::Null);
}

#[test]
fn waiting_tasks_are_dragged_onto_the_grid_and_back() {
    let stage = Stage::demo();
    stage.press(&["shift+p"]);
    stage.must_show("Fix the kitchen tap");
    let tap = Hit::Row(RowId::Entry(stage.reference("Fix the kitchen tap")));
    stage.carry(stage.place_of(&tap), stage.time(TUESDAY, 9 * 60));
    let when = stage.when("Fix the kitchen tap");
    assert_eq!(when, ["2026-12-29".into(), "09:00".into(), Value::Null, Value::Null]);
    let list = stage.first_place_of(&Hit::Place(Place::ToPlan));
    stage.hold(stage.block("Fix the kitchen tap", TUESDAY), (list.0 + 3, list.1 + 20));
    stage.must_show("Take its day away: Fix the kitchen tap");
    stage.let_go((list.0 + 3, list.1 + 20));
    assert_eq!(stage.when("Fix the kitchen tap"), [Value::Null, Value::Null, Value::Null, Value::Null]);
    stage.press(&["u"]);
    assert_eq!(stage.field("Fix the kitchen tap", "time"), "09:00");
}

#[test]
fn waiting_tasks_are_put_one_after_another_with_keys() {
    let stage = Stage::demo();
    stage.stand_at(TOMORROW, 16 * 60);
    stage.press(&["shift+p", "G", "enter"]);
    assert_eq!(stage.field("Coffee beans", "time"), "16:00");
    stage.press(&["enter"]);
    assert_eq!(stage.field("Oat milk", "time"), "16:30");
    assert_eq!(stage.field("Oat milk", "day"), "2026-12-28");
    let again = stage.opened_again();
    assert!(again.see(|screen| screen.choices().shows_to_plan));
    again.press(&["shift+p"]);
    assert!(!again.see(Screen::is_to_plan_shown), "one key closes what is shown");
}

#[test]
fn a_small_window_shows_the_list_first_and_then_the_grid_to_put_it_on() {
    let stage = Stage::demo_at(SMALL, Page::Calendar);
    stage.press(&["shift+p", "G"]);
    assert!(stage.shows("Coffee beans") && !stage.shows("all day"));
    stage.press(&["enter"]);
    stage.must_show("Coffee beans. hjkl JK move it");
    stage.press(&["l", "j", "shift+j"]);
    stage.must_show("Mon 28 Dec, 13:15: Coffee beans");
    assert_eq!(stage.field("Coffee beans", "day"), Value::Null);
    stage.press(&["enter"]);
    assert_eq!(
        [stage.field("Coffee beans", "day"), stage.field("Coffee beans", "time")],
        ["2026-12-28", "13:15"]
    );
}

#[test]
fn several_quick_steps_are_one_change() {
    let stage = Stage::with(vec![meeting(TODAY, "15:00", 60)]);
    let before = stage.store().event_count();
    stage.press(&["}", "shift+j", "shift+j", "shift+j", "+"]);
    stage.must_show("Sun 27 Dec, 15:45–17:00: Meeting");
    assert_eq!(stage.store().event_count(), before);
    stage.after_a_pause();
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "15:45", 75));
    stage.press(&["u"]);
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "15:00", 60));
    stage.press(&["shift+k", "-", "j"]);
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "14:45", 45), "another key saves at once");
    stage.press(&["shift+k", "escape"]);
    stage.after_a_pause();
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "14:45", 45));
}

#[test]
fn an_empty_time_is_chosen_to_the_quarter_with_its_length() {
    let stage = Stage::with(something_to_plan());
    stage.stand_at(TOMORROW, 9 * 60);
    stage.press(&["shift+j", "+", "+"]);
    stage.add("Plan the week");
    assert_eq!(stage.when("Plan the week"), told("2026-12-28", "09:15", 60));
}

#[test]
fn keys_walk_through_things_and_free_times() {
    let stage = Stage::with(vec![
        meeting(TODAY, "10:00", 45),
        thing("task", "Buy milk", fields! { "day": TODAY }),
        thing("event", "Dinner", fields! { "day": TUESDAY, "time": "18:00" }),
    ]);
    stage.press(&["g", "g"]);
    let mut seen = Vec::new();
    for _ in 0..10 {
        seen.push(stage.selected_title());
        stage.press(&["j"]);
    }
    assert_eq!(seen[..4], ["Sun 27 Dec", "Buy milk", "Sun 27 Dec, 07:00", "Sun 27 Dec, 07:30"]);
    assert_eq!(seen[8..], ["Meeting", "Sun 27 Dec, 10:45"].map(str::to_owned).to_vec()[..], "{seen:?}");
    stage.press(&["}"]);
    assert_eq!(stage.selected_title(), "Dinner");
    stage.press(&["{", "{"]);
    assert_eq!(stage.selected_title(), "Buy milk");
    stage.press(&["shift+g"]);
    assert_eq!(stage.selected_title(), "Sun 27 Dec, 20:30");
    stage.press(&["h", "t"]);
    assert_eq!(stage.selected_title(), "Sun 27 Dec, 12:30");
}

#[test]
fn something_that_repeats_asks_whether_one_or_all_of_them_move() {
    let every_day = fields! { "day": TODAY, "time": "09:00", "minutes": 30, "repeat": "every day" };
    let stage = Stage::with(vec![thing("event", "Standup", every_day)]);
    let one = Hit::Thing(RowId::Entry("standup/2026-12-29".to_owned()), TUESDAY);
    let at = |stage: &Stage, day: Date| {
        stage.see(|screen| screen.things_on(day).filter_map(|plan| plan.time.clone()).collect::<Vec<_>>())
    };
    stage.carry(stage.first_place_of(&one), stage.time(TUESDAY, 11 * 60));
    stage.must_show("this one");
    assert_eq!(at(&stage, TUESDAY), ["09:00"]);
    stage.press(&["enter"]);
    stage.must_show("only this one: Standup");
    assert_eq!(
        (at(&stage, TUESDAY), at(&stage, WEDNESDAY)),
        (vec!["11:00".to_owned()], vec!["09:00".to_owned()])
    );
    stage.press(&["u"]);
    stage.carry(stage.first_place_of(&one), stage.time(TUESDAY, 11 * 60));
    stage.click(&Hit::Act(Act::EditAll));
    stage.must_show("every one: Standup");
    assert_eq!(
        (at(&stage, TUESDAY), at(&stage, WEDNESDAY)),
        (vec!["11:00".to_owned()], vec!["11:00".to_owned()])
    );
    stage.press(&["shift+j"]);
    stage.after_a_pause();
    stage.must_show("every one");
    stage.press(&["escape"]);
    assert_eq!(at(&stage, TUESDAY), ["11:00"]);
}

#[test]
fn a_block_goes_over_midnight_and_below_the_last_row() {
    let stage = Stage::with(vec![meeting(TODAY, "23:45", 60)]);
    stage.press(&["G"]);
    assert_eq!(stage.see(|screen| screen.timed_on(TOMORROW).len()), 1);
    stage.must_show("23:45–00:45");
    let edge = stage.see(|screen| screen.hours_shown().unwrap());
    let from = stage.block("Meeting", TODAY);
    stage.carry(from, (from.0, edge.bottom() as u16 + 1));
    assert_eq!(stage.field("Meeting", "day"), "2026-12-27");
    let stage = Stage::with(vec![meeting(TODAY, "18:00", 60)]);
    stage.press(&["}"]);
    stage.carry(stage.block("Meeting", TODAY), stage.time(TODAY, 21 * 60));
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "21:00", 60));
    stage.must_show("21:00–22:00");
    assert_eq!(stage.see(|screen| screen.hour_rows().open.to), 22 * 60);
}

#[test]
fn the_page_goes_on_with_the_new_day() {
    let stage = Stage::with(vec![meeting(TOMORROW, "09:00", 30)]);
    stage.clock.set(TOMORROW.at(0, 1, 0, 0));
    stage.app.advance(Duration::from_secs(2));
    stage.settle();
    assert_eq!(
        stage.see(|screen| (screen.calendar.day, screen.calendar.visible_days()[0])),
        (TOMORROW, TOMORROW)
    );
    stage.must_show("28–30 December 2026");
}

#[test]
fn views_are_chosen_with_a_click_or_a_key_and_remembered() {
    let stage = Stage::demo();
    assert_eq!(stage.see(|screen| screen.calendar.view()), CalendarView::ThreeDays);
    stage.show(CalendarView::Week);
    stage.press(&["v"]);
    assert_eq!(stage.see(|screen| screen.calendar.view()), CalendarView::Month);
    let stage = stage.opened_again();
    assert_eq!(stage.see(|screen| screen.calendar.view()), CalendarView::Month);
    stage.show(CalendarView::Week);
    stage.app.resize(80, 24);
    stage.settle();
    assert_eq!(stage.see(|screen| screen.calendar.view()), CalendarView::ThreeDays);
    stage.app.resize(130, 40);
    stage.settle();
    assert_eq!(stage.see(|screen| screen.calendar.view()), CalendarView::Week);
    let small = Stage::demo_at(SMALL, Page::Calendar);
    assert_eq!(small.see(|screen| screen.calendar.view()), CalendarView::Day);
}

#[test]
fn a_day_is_zoomed_into_from_the_year_and_the_month_and_escape_goes_back() {
    let stage = Stage::demo();
    let view = || stage.see(|screen| (screen.calendar.view(), screen.calendar.day));
    stage.show(CalendarView::Year);
    let may = Hit::Place(Place::Day(date(2026, 5, 9)));
    stage.click(&may);
    stage.click(&may);
    assert_eq!(view(), (CalendarView::Month, date(2026, 5, 9)));
    stage.press(&["l", "enter"]);
    assert_eq!(view(), (CalendarView::Day, date(2026, 5, 10)));
    stage.press(&["escape"]);
    assert_eq!(view(), (CalendarView::Month, date(2026, 5, 10)));
}

#[test]
fn a_thing_is_dragged_to_another_day_of_the_month_and_keeps_its_time() {
    let stage = Stage::demo();
    stage.show(CalendarView::Month);
    let to = stage.place_of(&Hit::Place(Place::Day(date(2027, 1, 2))));
    stage.carry(stage.block("Order the test prints", TOMORROW), to);
    assert_eq!(stage.when("Order the test prints"), told("2027-01-02", "14:00", 90));
    let trip = stage.block("Trip to the sea", date(2027, 1, 2));
    stage.carry(trip, stage.place_of(&Hit::Place(Place::Day(date(2026, 12, 16)))));
    assert_eq!(stage.field("Trip to the sea", "day"), "2026-12-15");
    assert_eq!(stage.field("Trip to the sea", "last_day"), "2026-12-16");
}

#[test]
fn every_day_of_the_month_begins_at_its_number_in_windows_of_any_height() {
    let stage = Stage::demo();
    stage.show(CalendarView::Month);
    for (width, height) in [(80, 24), (100, 30), (130, 40), (130, 41), (180, 50)] {
        stage.app.resize(width, height);
        stage.settle();
        let text = stage.app.text();
        let rows = text.lines().map(|line| line.chars().collect::<Vec<_>>()).collect::<Vec<_>>();
        for day in stage.see(|screen| screen.calendar.visible_days()) {
            let (x, y) = stage.first_place_of(&Hit::Place(Place::Day(day)));
            let told = rows[usize::from(y)].iter().skip(usize::from(x)).take(4).collect::<String>();
            let number = told.trim_matches(|sign: char| !sign.is_ascii_digit());
            assert_eq!(number, day.day().to_string(), "{day} at {width}x{height}\n{text}");
        }
    }
}

#[test]
fn an_expected_time_is_dragged_in_the_month_and_the_others_stay() {
    let weekly = fields! { "day": WEDNESDAY, "time": "19:00", "repeat": "every wed" };
    let stage = Stage::with(vec![thing("event", "Yoga", weekly)]);
    stage.press(&["g", "d"]);
    stage.enter("2027-01-06");
    stage.show(CalendarView::Month);
    let january = date(2027, 1, 13);
    let one = stage.first_place_of(&Hit::Thing(RowId::Entry(format!("yoga/{january}")), january));
    stage.carry(one, stage.place_of(&Hit::Place(Place::Day(date(2027, 1, 12)))));
    stage.press(&["enter"]);
    let count = |day: Date| stage.see(|screen| screen.things_on(day).count());
    assert_eq!([12, 13, 20].map(|day| count(date(2027, 1, day))), [1, 0, 1]);
}

#[test]
fn too_many_things_say_how_many_and_open_the_day() {
    let changes = (1..=12).map(|number| thing("task", &format!("Step {number}"), fields! { "day": TODAY }));
    let stage = Stage::with(changes.collect());
    stage.must_show("+8");
    stage.click(&Hit::More(TODAY));
    assert_eq!(stage.see(|screen| screen.calendar.view()), CalendarView::Day);
    stage.must_show("Step 12");
    stage.press(&["escape"]);
    assert_eq!(stage.see(|screen| screen.calendar.view()), CalendarView::ThreeDays);
}

#[test]
fn what_is_shown_is_switched_and_remembered_and_a_sign_says_so() {
    let stage = Stage::demo();
    stage.must_show("Hosting, 24 USD");
    stage.press(&["shift+s", "down", "enter"]);
    assert_eq!(stage.ui.offered()[..2], ["Finished", "Bills"]);
    stage.press(&["escape"]);
    assert!(!stage.shows("Hosting, 24 USD"));
    stage.must_show("1 hidden");
    let stage = stage.opened_again();
    assert!(!stage.shows("Hosting, 24 USD"));
    stage.click(&Hit::Act(Act::Arrange));
    stage.press(&["down", "enter", "escape"]);
    stage.must_show("Hosting, 24 USD");
    assert!(!stage.shows("hidden"));
}

#[test]
fn night_hours_open_with_a_click_and_when_something_is_in_them() {
    let stage = Stage::with(something_to_plan());
    stage.must_show("21–24");
    stage.press(&["z"]);
    assert!(!stage.shows("21–24"));
    stage.press(&["z"]);
    stage.click(&Hit::Act(Act::Fold));
    assert!(!stage.shows("21–24"));
    let stage = Stage::with(vec![meeting(TODAY, "22:00", 30)]);
    stage.press(&["G"]);
    stage.must_show("Meeting 22:00–22:30");
}

#[test]
fn a_task_is_finished_moved_and_starred_with_the_usual_keys() {
    let stage = Stage::demo();
    stage.choose("Order the test prints");
    stage.press(&["!"]);
    stage.must_show("★ Order the test");
    stage.press(&[">"]);
    stage.press(&["m", "l", "enter"]);
    assert_eq!(stage.field("Order the test prints", "day"), "2026-12-29");
    assert_eq!(stage.selected_title(), "Order the test prints");
    stage.press(&["space"]);
    assert_eq!(stage.field("Order the test prints", "state"), "done");
    stage.press(&["u", "<"]);
    assert_eq!(stage.field("Order the test prints", "time"), Value::Null);
    assert_eq!(stage.field("Order the test prints", "day"), Value::Null);
}

#[test]
fn a_right_click_opens_the_menu_of_a_block() {
    let stage = Stage::demo();
    let prints = Hit::Thing(RowId::Entry(stage.reference("Order the test prints")), TOMORROW);
    stage.click_with(&prints, MouseButton::Right, Modifiers::NONE);
    assert!(stage.ui.offered().contains(&"Another list".to_owned()));
    stage.press(&["2"]);
    assert_eq!(stage.field("Order the test prints", "day"), "2026-12-27");
}

#[test]
fn details_are_written_beside_the_grid() {
    let stage = Stage::demo();
    stage.choose("Order the test prints");
    stage.press(&["enter", "i", "ctrl+u"]);
    stage.app.type_text("Order the new prints");
    stage.press(&["enter"]);
    assert_eq!(stage.field("Order the new prints", "time"), "14:00");
    stage.click(&Hit::Chip(Detail::Remind));
    stage.app.type_text("10m");
    stage.press(&["enter"]);
    assert_eq!(stage.field("Order the new prints", "remind"), Value::from(vec!["10m"]));
}

#[test]
fn a_task_of_several_days_grows_moves_and_waits_as_a_whole() {
    let stage = Stage::with(something_to_plan());
    stage.add("Paint the fence @12-28..12-30");
    let days = || [stage.field("Paint the fence", "day"), stage.field("Paint the fence", "last_day")];
    assert_eq!(days(), ["2026-12-28", "2026-12-30"], "{}", stage.app.text());
    stage.choose("Paint the fence");
    stage.press(&["+", "shift+j"]);
    stage.after_a_pause();
    assert_eq!(days(), ["2026-12-29", "2027-01-01"]);
    stage.press(&["m", "h", "enter"]);
    assert_eq!(days(), ["2026-12-28", "2026-12-31"]);
    stage.press(&["enter", "j", "d", "d"]);
    assert_eq!(days(), [Value::Null, Value::Null], "{}", stage.app.text());
    stage.press(&["u"]);
    assert_eq!(days(), ["2026-12-28", "2026-12-31"]);
}

#[test]
fn several_pasted_lines_go_to_the_day_without_a_time() {
    let stage = Stage::with(something_to_plan());
    stage.stand_at(TOMORROW, 9 * 60);
    stage.press(&["a"]);
    stage.app.paste("Bread\nButter");
    stage.press(&["enter"]);
    for text in ["Bread", "Butter"] {
        assert_eq!(stage.field(text, "day"), "2026-12-28");
        assert_eq!(stage.field(text, "time"), Value::Null);
    }
}

#[test]
fn an_open_event_is_moved_with_keys_and_has_no_subtasks() {
    let stage = Stage::with(vec![meeting(TODAY, "15:00", 60)]);
    stage.press(&["}", "enter"]);
    assert!(
        stage.shows("○  Meeting") && !stage.shows("+ Subtask") && !stage.shows("A subtask"),
        "{}",
        stage.app.text()
    );
    stage.press(&["shift+a"]);
    stage.must_show("Only a task has subtasks");
    stage.press(&["shift+j", "+"]);
    stage.after_a_pause();
    assert_eq!(stage.when("Meeting"), told("2026-12-27", "15:15", 75));
    assert!(matches!(stage.selected(), RowId::Detail(Detail::Title)));
    stage.must_show("15:15 to 16:30");
}

#[test]
fn someone_with_three_plain_tasks_reads_what_can_be_done_here() {
    let plain = ["Buy milk", "Call mum", "Read"].map(|text| thing("task", text, Fields::new()));
    let stage = Stage::with(plain.to_vec());
    stage.must_show("Drag over an empty time to plan something, or choose one and press a");
    stage.must_show("3 to plan");
    stage.show(CalendarView::Month);
    stage.must_show("press a to plan something");
    stage.show(CalendarView::Agenda);
    stage.must_show("Press a to plan something");
}

#[test]
fn every_view_paints_at_every_size_and_stays_quiet() {
    for view in CalendarView::ALL {
        let stage = Stage::demo_at((200, 60), Page::Calendar);
        stage.show(view);
        for keys in [&[][..], &["shift+p"], &["tab", "}", "enter"], &["escape", "w"]] {
            stage.press(keys);
            for (width, height) in
                [(130, 40), (100, 30), (80, 24), (60, 20), (40, 12), (24, 8), (12, 5), (200, 60)]
            {
                stage.app.resize(width, height);
                stage.settle();
            }
        }
        stage.press(&["escape"]);
        stage.app.idle(Duration::from_secs(5));
        assert_eq!(stage.app.idle(Duration::from_secs(20)).frames, 0, "{view:?}");
    }
}

#[test]
fn a_change_from_another_device_is_shown_and_the_choice_stays() {
    let stage = Stage::with(vec![meeting(TODAY, "15:00", 60)]);
    stage.press(&["}"]);
    stage.write_elsewhere(vec![Change::set(
        "entry",
        "meeting",
        fields! { "day": TOMORROW, "time": "16:00" },
    )]);
    stage.must_show("16:00–17:00");
    assert_eq!(
        (stage.selected_title(), stage.see(|screen| screen.calendar.day)),
        ("Meeting".to_owned(), TOMORROW)
    );
    assert_eq!(stage.see(Screen::column), Column::Tasks);
}

#[test]
fn the_journal_opens_its_day_in_the_calendar() {
    let stage = Stage::demo_at(USUAL, Page::Journal);
    stage.press(&["l", "l", "v"]);
    assert_eq!(stage.see(|screen| (screen.page, screen.calendar.day)), (Page::Calendar, TUESDAY));
    stage.press(&["escape"]);
    assert_eq!(stage.see(|screen| screen.page), Page::Cockpit);
}

#[test]
#[ignore = "measures speed on this computer"]
fn five_thousand_tasks_and_a_year_of_repeating_things_stay_smooth() {
    let tasks = (0..5000_i64).map(|number| {
        let day = TODAY.saturating_add((number % 90 - 20).days());
        let more = match number % 4 {
            0 => Fields::new(),
            1 => fields! { "day": day },
            _ => {
                let time = format!("{:02}:{:02}", 7 + number % 13, number % 4 * 15);
                fields! { "day": day, "time": time, "minutes": 30 + number % 5 * 15 }
            }
        };
        thing("task", &format!("Task {number}"), more)
    });
    let routines = (0..20).map(|number| {
        let more =
            fields! { "day": TODAY, "time": format!("{:02}:30", 7 + number % 12), "repeat": "every day" };
        thing("task", &format!("Routine {number}"), more)
    });
    let stage = Stage::with(tasks.chain(routines).collect());
    let timed = |name: &str, act: &dyn Fn(u16)| {
        let start = std::time::Instant::now();
        for step in 0..20 {
            act(step);
        }
        println!("{name}: {:?}", start.elapsed() / 20);
    };
    for view in CalendarView::ALL {
        stage.show(view);
        let keys = if view.days_with_hours().is_some() { ["j", "k"] } else { ["l", "h"] };
        timed(&format!("{}, one step, painted", view.name()), &|step| {
            stage.app.press(keys[usize::from(step % 2)]);
            stage.app.render();
        });
    }
    stage.show(CalendarView::Week);
    timed("one wheel step, painted", &|step| {
        stage.app.scroll(60, 25, step % 2 == 0);
        stage.app.render();
    });
    let shown =
        (0..5000).map(|number| Hit::Thing(RowId::Entry(format!("task-{number}")), date(2026, 12, 22)));
    let from = shown.flat_map(|thing| stage.places_of(&thing)).find(|(_, y)| *y > 16).unwrap();
    stage.app.mouse(MouseEventKind::Down(MouseButton::Left), from.0, from.1);
    timed("one step of a drag, painted", &|step| {
        stage.app.mouse(MouseEventKind::Drag(MouseButton::Left), from.0 + step, from.1 + step % 5);
        stage.app.render();
    });
    let start = std::time::Instant::now();
    stage.app.mouse(MouseEventKind::Up(MouseButton::Left), from.0 + 19, from.1 + 4);
    stage.app.render();
    println!("dropped and saved, painted: {:?}", start.elapsed());
    assert!(stage.shows("Moved to"), "{}", stage.app.text());
}

#[test]
fn the_title_the_hours_the_arrows_and_the_line_under_a_month_answer_a_click() {
    let stage = Stage::demo();
    let click = |text: &str| {
        let frame = stage.app.text();
        let found = frame
            .lines()
            .enumerate()
            .find_map(|(y, line)| Some((line[..line.find(text)?].chars().count(), y)));
        let (x, y) = found.unwrap_or_else(|| panic!("no {text} in\n{frame}"));
        stage.app.click(x as u16, y as u16);
        stage.settle();
    };
    click("15:00");
    assert_eq!(stage.ui.screen().with(|screen| screen.calendar.minute), Some(15 * 60));
    let before = stage.app.text();
    click("↑");
    assert!(before != stage.app.text() && stage.shows("↓"));
    click("↓");
    assert!(stage.shows("↑"));
    click("December 2026");
    stage.app.type_text("2026-12-10");
    stage.press(&["enter"]);
    assert_eq!(stage.ui.screen().with(|screen| screen.calendar.day), date(2026, 12, 10));
    stage.press(&["t"]);
    stage.click(&Hit::View(CalendarView::Month));
    let shown = stage.app.text();
    let (y, _) = shown.lines().enumerate().filter(|(_, line)| line.contains("Sun 27 Dec  ")).last().unwrap();
    stage.app.click(8, y as u16);
    stage.settle();
    assert_eq!(stage.ui.screen().with(|screen| screen.calendar.view()), CalendarView::Day);
}

#[test]
fn the_line_says_event_or_task_at_a_chosen_hour() {
    for size in [USUAL, SMALL] {
        let stage = Stage::with(something_to_plan());
        stage.app.resize(size.0, size.1);
        stage.settle();
        stage.stand_at(TODAY, 9 * 60);
        stage.press(&["a"]);
        stage.must_show("event Dentist");
        stage.app.type_text("Dentist");
        stage.settle();
        stage.must_show("○ task   today   09:00");
        stage.must_show("Type event before it");
        stage.press(&["ctrl+u"]);
        stage.app.type_text("event Dentist");
        stage.settle();
        stage.must_show("◆ event   today   09:00");
        assert!(!stage.shows("Type event before it"));
        stage.press(&["enter"]);
        assert_eq!(stage.field("Dentist", "type"), "event");
        assert_eq!(stage.field("Dentist", "time"), "09:00");
        stage.add("9:30-10 Bank");
        assert_eq!(stage.field("Bank", "type"), "event");
        assert_eq!(
            (stage.field("Bank", "time"), stage.field("Bank", "minutes")),
            ("09:30".into(), 30.into())
        );
    }
}

#[test]
fn the_footer_beside_to_plan_tells_where_the_task_goes() {
    let mut records = something_to_plan();
    records.push(meeting(TODAY, "15:00", 60));
    let stage = Stage::with(records);
    stage.stand_at(TODAY, 9 * 60);
    stage.press(&["shift+p"]);
    stage.must_show("put at the chosen time");
    stage.press(&["shift+p"]);
    stage.choose("Meeting");
    stage.press(&["shift+p"]);
    stage.must_show("put on the chosen day");
    assert!(!stage.shows("put at the chosen time"));
}

#[test]
fn no_key_of_the_window_of_the_assistant_reaches_a_line_that_is_held_in_the_calendar() {
    let stage = Stage::with(vec![meeting(TODAY, "10:15", 60)]);
    let to = stage.time(TOMORROW, 14 * 60);
    stage.hold(stage.block("Meeting", TODAY), to);
    let held = "Move to Mon 28 Dec, 14:15–15:15: Meeting";
    stage.must_show(held);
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
    stage.press(&["ctrl+l"]);
    stage.must_show(held);
    stage.let_go(to);
    assert_eq!(stage.when("Meeting"), told("2026-12-28", "14:15", 60));
}
