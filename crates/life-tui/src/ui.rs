mod about_you;
mod act;
mod answers;
mod ask;
mod back;
mod birth;
mod board;
mod calendar;
mod carry;
mod choose;
mod cockpit;
mod consent;
mod days;
mod filters;
mod find;
mod focus;
mod goals;
mod habits;
mod health;
mod lanes;
mod library;
mod light;
mod lists;
mod matrix;
mod money;
mod mountains;
mod pointer;
mod projects;
mod remind;
mod review;
mod sheet;
mod signs;
mod suggest;
mod talk;
mod tasks;
mod timeline;
mod victory;
mod voice;
mod watch;
mod whereabouts;
mod window;
mod writing;

use crate::bookcase::Thought;
use crate::choices::{Choice, Pick};
use crate::form::{Context, Form};
use crate::history::{History, Turn};
use crate::keys::{SHORTCUTS, on_us_layout, turns_the_window};
use crate::lanes::takes_new;
use crate::outside::Outside;
use crate::page::Page;
use crate::pixels::Squares;
use crate::screen::{Message, RowId, Screen};
use crate::suggestions::SuggestionList;
use crate::theme::Palette;
use crate::typing_window::{self, PADDING, TypingWindow};
use crate::voxtype::Voxtype;
use answers::Answerer;
use back::{turn_by, turns_the_wheel};
use birth::Midwife;
use board::Wait;
use choose::Chooser;
use consent::{HOW_TO_SAY_WHY, Questions};
use filters::{Draft, FilterStep};
use find::Finder;
use health::Measurer;
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan, Zoned};
use library::Rated;
use life_agent::garmin::Garmin;
use life_core::action;
use life_core::big_goal::BIG_GOAL;
use life_core::calendar::day_to_go;
use life_core::capture::{
    self, Capture, CaptureKind, Target, kept_note_without_a_list, kept_word_without_a_colon, recipe_for,
    starts_a_kept_note, trimmed,
};
use life_core::filter::Filter;
use life_core::focus::Period;
use life_core::place::Place;
use life_core::project::Stage;
use life_core::remind::{Alert, Told};
use life_core::repeat::weekday_named;
use life_core::series::days_between;
use life_core::text::value_text;
use life_core::text::with_capital;
use life_core::timer::Keeper;
use life_core::today::{Entry, find_entry};
use life_core::tracked::Thing;
use life_core::views::Views;
use life_core::{Author, Change, Fields, Snapshot, Store, fields};
use lists::Naming;
use mountains::{LinkFor, told_link};
use opentui::input::KeyEventKind;
use opentui::keymap::{Binding, Disposer, Keymap, Layer, addons};
use opentui::prelude::*;
use projects::Files;
use sheet::Overlay;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};
use talk::Talking;
pub use talk::{Assistant, Connect};
use voice::Voice;
use watch::Watching;
use window::Anchor;
use writing::Writer;

const REVEAL: Duration = Duration::from_millis(260);
const SWEEP: Duration = Duration::from_millis(280);
const MESSAGE_TIME: Duration = Duration::from_secs(4);
const REFRESH: Duration = Duration::from_secs(1);
const CAPTURE_PROMPT: &str = "› ";
const EXAMPLES: &str = "Try: Call Anna tomorrow, weight 82.4, coffee 4 usd";
const MORE: &str = "Tab shows more";
const LINE_MARK: &str = "⏎";
const LONGEST_PASTE: usize = 100_000;

pub type OpenLink = Box<dyn Fn(&str) -> std::io::Result<()>>;
pub type Notify = Box<dyn Fn(&str, &str)>;

pub struct Options {
    pub clock: Box<dyn Fn() -> Zoned>,
    pub palette: Box<dyn Fn() -> Palette>,
    pub open_link: OpenLink,
    pub notify: Notify,
    pub told: Told,
    pub page: Page,
    pub views: Views,
    pub keeper: Keeper,
    pub squares: Squares,
    pub outside: Outside,
    pub is_demo: bool,
    pub assistant: Assistant,
    pub watch: Option<Arc<Garmin>>,
    pub voxtype: Option<Voxtype>,
}

#[derive(Clone)]
struct CapturePanel {
    panel: View,
    window: Custom<TypingWindow>,
    line: View,
    prompt: Text,
    input: Input,
    ghost: Text,
    list: Custom<SuggestionList>,
}

#[derive(Clone, Debug, PartialEq)]
struct Asked {
    words: String,
}

impl Asked {
    fn value_in<'a>(&self, text: &'a str) -> &'a str {
        let text = text.trim();
        let words = self.words.len();
        let starts = text.get(..words).is_some_and(|start| start.eq_ignore_ascii_case(&self.words));
        let ends = text.get(words..).is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
        if starts && ends { text[words..].trim() } else { text }
    }

    fn line(&self, text: &str) -> String {
        format!("{} {}", self.words, self.value_in(text))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Typing {
    Nothing,
    New,
    Value(Asked),
    Subtask(String),
    Step(String),
    BigStep(String),
    Milestones(String),
    Link(LinkFor),
    Editing(String),
    Thought(String, Thought),
    GoToDay,
    Amount(String, Date),
    Naming(Naming),
    Waiting(Wait),
    Refusing,
    ProjectIn(Stage),
    Choosing,
    Writing,
    Measuring,
    Answering,
    Finding,
    BigGoal,
}

struct Inner {
    app: App,
    store: RefCell<Store>,
    screen: Custom<Screen>,
    capture: CapturePanel,
    talk: Talking,
    chooser: Chooser,
    finder: Finder,
    writer: Writer,
    measurer: Measurer,
    answerer: Answerer,
    midwife: Midwife,
    files: Files,
    typing: RefCell<Typing>,
    form: RefCell<Option<Rc<Form>>>,
    overlay: Overlay,
    watching: Watching,
    voice: Voice,
    journal_day: Cell<Option<Date>>,
    typed_place: RefCell<Option<Place>>,
    press: RefCell<Option<pointer::Press>>,
    nudge_number: Cell<u64>,
    wheeled_at: Cell<Option<Instant>>,
    clicked: RefCell<Option<RowId>>,
    clicked_day: Cell<Option<pointer::DayClicked>>,
    rated: RefCell<Option<Rated>>,
    opened_from: RefCell<Option<(Page, RowId)>>,
    history: RefCell<History>,
    keymap: Keymap<u32>,
    message_number: Cell<u64>,
    is_unreadable: Cell<bool>,
    is_unsaved: Cell<bool>,
    is_saved: Cell<bool>,
    preview: RefCell<String>,
    refused: RefCell<String>,
    typed_for_you: RefCell<String>,
    left_line: RefCell<String>,
    is_left_line_told: Cell<bool>,
    is_telling_left_line: Cell<bool>,
    across: Cell<i32>,
    anchor: Cell<Option<Anchor>>,
    movement: Cell<u64>,
    reminders: RefCell<VecDeque<Alert>>,
    questions: Questions,
    is_away: Cell<bool>,
    touched_at: Cell<Option<Instant>>,
    is_pressed: Cell<bool>,
    reminded_at: Cell<Option<Instant>>,
    timer_version: Cell<Option<(SystemTime, u64)>>,
    tick: Cell<Option<TimerId>>,
    asked_about: Cell<Option<Timestamp>>,
    focus_note: RefCell<Option<String>>,
    finished: RefCell<Option<focus::Finished>>,
    filter_note: RefCell<Option<String>>,
    filter_draft: RefCell<Option<Draft>>,
    filter_step: Cell<Option<FilterStep>>,
    options: Options,
}

#[derive(Clone)]
pub struct Ui(Rc<Inner>);

impl Ui {
    pub fn new(app: &App, store: Store, mut options: Options) -> Self {
        let now = (options.clock)().datetime();
        let data = Snapshot::of(&store, now.date(), now.date());
        let palette = (options.palette)();
        let views = std::mem::take(&mut options.views);
        let typed_place = Place::load(views.folder());
        let mut screen = Screen::new(data, now, palette, options.page, views, options.is_demo);
        screen.issue_count = store.issues().len();
        screen.squares = options.squares;
        screen.projects.home = options.outside.home.clone();
        let screen = Custom::new(app, screen).absolute().size(Length::percent(100.0), Length::percent(100.0));
        let on_line = |view: View| view.absolute().position(Edge::Left, PADDING as u32);
        let capture = CapturePanel {
            panel: View::new(app).absolute().visible(false),
            window: Custom::new(app, TypingWindow::new(palette))
                .absolute()
                .size(Length::percent(100.0), Length::percent(100.0)),
            line: on_line(View::new(app)).position(Edge::Right, PADDING as u32).row().height(1),
            prompt: Text::new(app, CAPTURE_PROMPT).bold(),
            input: Input::new(app).scroll_margin(0.0).grow(1.0).max_length(LONGEST_PASTE),
            ghost: Text::new(app, "").absolute(),
            list: Custom::new(app, SuggestionList::new(palette))
                .absolute()
                .position(Edge::Left, PADDING as u32)
                .position(Edge::Right, PADDING as u32)
                .visible(false),
        };
        capture.line.add(&capture.prompt).add(&capture.input);
        capture.panel.add(&capture.window).add(&capture.line).add(&capture.ghost).add(&capture.list);
        let talk = Talking::new(app, palette, &options.assistant.folder, options.is_demo);
        app.root().add(&screen);
        let files = Files::new(app);
        app.root().add(files.picture());
        let writer = Writer::new(app);
        let measurer = Measurer::new(app);
        let answerer = Answerer::new(app);
        let midwife = Midwife::new(app);
        app.root().add(&capture.panel).add(&talk.window.panel);
        let chooser = Chooser::new(app, palette);
        let overlay = Overlay::new(app, palette);
        let finder = Finder::new(app, palette);
        let is_new = store.event_count() == 0 && !options.is_demo;

        let ui = Self(Rc::new(Inner {
            app: app.clone(),
            store: RefCell::new(store),
            screen,
            capture,
            talk,
            chooser,
            finder,
            writer,
            measurer,
            answerer,
            midwife,
            files,
            typing: RefCell::new(Typing::Nothing),
            form: RefCell::new(None),
            overlay,
            watching: Watching::new(options.watch.clone()),
            voice: Voice::new(options.voxtype.clone()),
            journal_day: Cell::new(None),
            typed_place: RefCell::new(typed_place),
            press: RefCell::new(None),
            nudge_number: Cell::new(0),
            wheeled_at: Cell::new(None),
            clicked: RefCell::default(),
            clicked_day: Cell::new(None),
            rated: RefCell::default(),
            opened_from: RefCell::default(),
            history: RefCell::default(),
            keymap: Keymap::new(),
            message_number: Cell::new(0),
            is_unreadable: Cell::new(false),
            is_unsaved: Cell::new(false),
            is_saved: Cell::new(false),
            preview: RefCell::default(),
            refused: RefCell::default(),
            typed_for_you: RefCell::default(),
            left_line: RefCell::default(),
            is_left_line_told: Cell::new(false),
            is_telling_left_line: Cell::new(false),
            across: Cell::new(1),
            anchor: Cell::new(None),
            movement: Cell::new(0),
            reminders: RefCell::default(),
            questions: Questions::default(),
            is_away: Cell::new(false),
            touched_at: Cell::new(None),
            is_pressed: Cell::new(false),
            reminded_at: Cell::new(None),
            timer_version: Cell::new(None),
            tick: Cell::new(None),
            asked_about: Cell::new(None),
            focus_note: RefCell::default(),
            finished: RefCell::default(),
            filter_note: RefCell::default(),
            filter_draft: RefCell::default(),
            filter_step: Cell::new(None),
            options,
        }));
        ui.apply_palette(palette);
        ui.look_at_the_sky();
        ui.place_windows();
        ui.listen();
        if is_new {
            ui.open_setup();
        } else {
            ui.reveal();
        }
        ui.watch_timer();
        ui.look_for_questions(true);
        ui.notice_reminders();
        ui.show_reminder();
        ui.follow_files();
        ui.begin_with_the_watch();
        ui
    }

    pub fn screen(&self) -> &Custom<Screen> {
        &self.0.screen
    }

    pub fn capture_preview(&self) -> String {
        self.0.preview.borrow().clone()
    }

    pub fn capture_text(&self) -> String {
        self.0.capture.input.value()
    }

    pub fn form_hint(&self) -> Option<String> {
        self.0.form.borrow().as_ref().map(|form| form.hint())
    }

    pub fn is_typing(&self) -> bool {
        *self.0.typing.borrow() != Typing::Nothing
            || self.0.form.borrow().is_some()
            || self.0.overlay.is_open()
            || self.0.talk.is_open.get()
    }

    fn listen(&self) {
        let app = &self.0.app;
        let keymap = self.0.keymap.clone();
        let bindings = SHORTCUTS.iter().flat_map(|shortcut| {
            shortcut.keys.iter().map(|key| {
                let (inner, act) = (Rc::downgrade(&self.0), shortcut.act);
                Binding::new(*key).run(move |_| {
                    if let Some(inner) = inner.upgrade() {
                        Self(inner).perform(act);
                    }
                })
            })
        });
        Disposer::all(vec![
            addons::base_layout_fallback(&keymap),
            addons::escape_clears_pending_sequence(&keymap, 0),
            keymap.register_layer(Layer::new().bindings(bindings)),
        ])
        .forget();
        let screen = self.0.screen.clone();
        keymap
            .on_pending_sequence(move |parts| {
                let keys = parts.iter().map(|part| part.stroke.to_string()).collect::<String>();
                screen.update(|screen| screen.pending_keys = keys);
            })
            .forget();

        let ui = self.clone();
        app.on_key_capture(move |cx, key| {
            if key.kind == KeyEventKind::Release {
                ui.hear_a_key_let_go(key);
                cx.stop_propagation();
                cx.prevent_default();
                return;
            }
            if ui.is_taken_by_the_voice(key) {
                cx.stop_propagation();
                cx.prevent_default();
                return;
            }
            let is_the_page_free = !ui.0.talk.is_open.get();
            if is_the_page_free && (ui.end_the_walk() || ui.end_victory_with(&on_us_layout(key))) {
                cx.stop_propagation();
                cx.prevent_default();
                return;
            }
            ui.forget_problem();
            ui.note_place();
            ui.feel_enter(key);
            if key.modifiers.contains(Modifiers::CTRL) || key.modifiers.contains(Modifiers::ALT) {
                ui.forget_half_a_command();
            }
            let is_back = on_us_layout(key).matches("ctrl+o") && is_the_page_free;
            if turns_the_window(key) {
                ui.turn_the_window();
                cx.stop_propagation();
                cx.prevent_default();
            } else if ui.is_typing() && is_back && !ui.is_in_a_series() {
                ui.turn(Turn::Back);
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        app.on_mouse(move |_, event| {
            ui.feel(event);
            if matches!(event.kind, MouseEventKind::Down(_)) {
                ui.end_victory();
                ui.end_the_walk();
            }
            if let Some(turn) = turn_by(event) {
                ui.turn(turn);
            }
        });
        let ui = self.clone();
        app.on_key(move |cx, key| {
            ui.0.touched_at.set(Some(ui.0.app.now()));
            if ui.0.talk.is_open.get() {
                return;
            }
            if ui.steer_the_signs(key) {
                cx.stop_propagation();
                cx.prevent_default();
                return;
            }
            if ui.is_typing() {
                return;
            }
            if ui.is_alarming() {
                ui.answer_alarm_with(key);
                cx.stop_propagation();
                cx.prevent_default();
            } else if ui.is_reminding() {
                ui.answer_with(key);
                cx.stop_propagation();
                cx.prevent_default();
            } else if ui.is_asking() {
                ui.answer_question_with(key);
                cx.stop_propagation();
                cx.prevent_default();
            } else if ui.steer_the_end(&on_us_layout(key))
                || ui.type_in_picker(key)
                || ui.rate_with(&on_us_layout(key))
                || keymap.handle_key(&on_us_layout(key)).handled
            {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        self.0.capture.input.on_key(move |cx, key| {
            if ui.steer_capture(&on_us_layout(key)) {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        self.0.capture.input.on_change(move |_, text| {
            if !ui.is_voice_arriving() {
                ui.show_preview(text);
                ui.suggest(text);
            }
        });
        let ui = self.clone();
        self.0.capture.input.on_paste(move |cx, text| {
            if let Some(line) = in_one_line(text).filter(|_| ui.takes_several()) {
                ui.0.capture.input.insert(line);
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        app.on_paste(move |cx, text| {
            if ui.is_kept_for_later(text) {
                cx.prevent_default();
                return;
            }
            let is_busy = ui.is_reminding() || ui.is_asking() || ui.is_born();
            if !ui.is_typing() && !is_busy && !text.trim().is_empty() {
                let is_an_address = life_core::link::read(text).is_some_and(|(_, name)| name.is_none());
                if is_an_address && ui.add_a_link(text.trim()) {
                    cx.prevent_default();
                    return;
                }
                let line = in_one_line(text).unwrap_or_else(|| text.trim().to_owned());
                ui.open_capture(Typing::New, &line);
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        self.0.capture.input.on_cursor_change(move |_, _, _| {
            if !ui.is_voice_arriving() {
                ui.suggest(&ui.capture_text());
            }
        });
        let ui = self.clone();
        self.0.capture.input.on_submit(move |_, text| ui.submit(text));
        let ui = self.clone();
        self.0.screen.on_mouse(move |_, event| {
            ui.feel(event);
            if matches!(event.kind, MouseEventKind::Down(_)) {
                ui.forget_half_a_command();
            }
            if ui.is_picking_a_sign() {
                ui.point_at_the_signs(event);
                return;
            }
            if ui.is_creating() {
                ui.point_at_the_birth(event);
                return;
            }
            if turns_the_wheel(event) {
                ui.note_place();
                ui.turn_period();
            }
            if event.kind == MouseEventKind::Down(MouseButton::Left) {
                ui.note_place();
                ui.forget_problem();
                let closes_a_window = ui.leave_the_window_by_a_click() || ui.is_finding() || ui.is_choosing();
                ui.close_finder();
                ui.close_chooser();
                if closes_a_window {
                    ui.0.press.take();
                    return;
                }
                ui.finish_writing();
                ui.finish_answer();
                if ui.is_measuring() && ui.click_while_measuring(event) {
                    return;
                }
            }
            if !ui.is_typing() || ui.0.talk.is_strip.get() && turns_the_wheel(event) {
                ui.point(event);
            }
        });
        let ui = self.clone();
        app.on_terminal_focus(move |_, is_here| {
            ui.0.is_away.set(!is_here);
            if !is_here {
                ui.stop_when_the_key_is_out_of_sight();
            } else {
                ui.make_room_for_the_voice();
                ui.look_again();
            }
        });
        let ui = self.clone();
        app.on_resize(move |_, _, _| {
            ui.begin_to_read_again();
            ui.place_windows();
            ui.place_the_line_again_soon();
        });
        let ui = self.clone();
        app.set_interval(REFRESH, move |_| {
            if ui.0.tick.get().is_none() {
                ui.refresh();
            }
        });
        self.listen_to_window();
        self.listen_to_the_window();
        self.listen_to_sheet();
        self.listen_to_chooser();
        self.listen_to_finder();
        self.listen_to_writer();
        self.listen_to_measurer();
        self.listen_to_answerer();
        self.listen_to_the_birth();
        self.listen_to_files();
        self.listen_to_the_watch();
        self.listen_to_the_voice();
    }

    pub fn keep_what_is_typed(&self) {
        self.end_an_own_recording();
        self.settle_nudges();
        self.finish_writing();
        self.finish_answer();
        self.save_the_note();
        self.keep_the_draft();
        self.keep_the_line();
        self.show_sign_of_life();
    }

    fn today(&self) -> Date {
        self.0.screen.with(|screen| screen.data.today.day)
    }

    fn selected(&self) -> Option<RowId> {
        self.0.screen.with(|screen| screen.selected().cloned())
    }

    fn shows(&self, id: &RowId) -> bool {
        self.0.screen.with(|screen| screen.shows(id))
    }

    fn select(&self, id: Option<RowId>) {
        if let Some(id) = id {
            self.0.screen.update(|screen| screen.select(id));
            self.follow_files();
        }
    }

    fn go(&self, page: Page) {
        self.leave_the_end();
        self.forget_half_a_command();
        let is_new = self.0.screen.with(|screen| screen.page != page || screen.is_focused);
        self.0.opened_from.take();
        if is_new {
            self.0.screen.update(|screen| {
                screen.projects.grow_stale();
                screen.projects.look_closer(false);
                screen.keep_the_main_one();
                screen.open(page);
            });
            self.reveal();
            self.follow_files();
            self.tell_what_was_reached_elsewhere();
            if page == Page::Health {
                self.look_at_the_watch_again();
            }
        }
    }

    fn commit(&self, changes: Vec<Change>) -> Option<Vec<String>> {
        match self.try_commit(changes) {
            Ok(references) => {
                self.0.is_saved.set(true);
                Some(references)
            }
            Err(error) => {
                self.0.is_unsaved.set(true);
                self.complain(&error);
                None
            }
        }
    }

    fn try_commit(&self, changes: Vec<Change>) -> Result<Vec<String>, String> {
        self.0.focus_note.take();
        self.0.filter_note.take();
        self.forget_the_refusal();
        let watched = self.watch_the_filter();
        let asked = changes.len();
        let changes = action::one_star_a_day(&self.0.store.borrow(), changes, self.today());
        let taken_stars = changes.len() - asked;
        if let Some(finished) = self.commit_and_tell_timer(changes.clone()) {
            return finished.map(|references| references.into_iter().skip(taken_stars).collect());
        }
        let result = self.0.store.borrow_mut().commit(Author::Me, changes);
        let references = result.map_err(|error| error.not_saved())?.split_off(taken_stars);
        self.reload();
        self.tell_what_left_the_filter(watched, &references);
        Ok(references)
    }

    fn entry_now(&self, reference: &str) -> Option<Entry> {
        find_entry(&self.0.store.borrow(), reference, self.today())
    }

    fn reload(&self) {
        let now = (self.0.options.clock)().datetime();
        let store = self.0.store.borrow();
        let journal_day = self.0.journal_day.get().unwrap_or(now.date());
        let data = Snapshot::of(&store, now.date(), journal_day);
        let issue_count = store.issues().len();
        let can_undo = store.can_undo();
        self.0.screen.update(|screen| {
            screen.can_undo = can_undo;
            screen.now = now;
            screen.issue_count = issue_count;
            screen.replace_data(data);
        });
        drop(store);
        self.look_at_the_sky();
        self.settle_focus();
        self.place_writer();
        self.place_measurer();
        self.place_answerer();
        self.forget_answered_reminders();
        self.renew_question();
        self.renew_finder();
        self.follow_files();
        self.tell_what_is_saved_now();
        self.keep_the_keys_in_the_window();
    }

    fn refresh(&self) {
        let palette = (self.0.options.palette)();
        if palette != self.0.screen.with(|screen| screen.palette) {
            self.apply_palette(palette);
        }
        let changed = self.0.store.borrow_mut().refresh();
        self.put_right_after_a_wrong_clock();
        let now = (self.0.options.clock)().datetime();
        let shown = self.0.screen.with(|screen| screen.now);
        let new_minute =
            (now.date(), now.hour(), now.minute()) != (shown.date(), shown.hour(), shown.minute());
        let was_unreadable = self.0.is_unreadable.replace(changed.is_err());
        if was_unreadable && changed.is_ok() {
            self.forget_problem();
        }
        match changed {
            Ok(changed) if changed || new_minute => {
                self.reload();
                self.notice_reminders();
            }
            Ok(_) => {}
            Err(_) if self.shows_problem() => {}
            Err(error) => self.complain(&format!("Cannot read your data: {error}")),
        }
        self.look_for_questions(new_minute);
        self.watch_timer();
        self.show_reminder();
        self.follow_files();
    }

    fn put_right_after_a_wrong_clock(&self) {
        let back = self.0.store.borrow_mut().put_right_after_a_wrong_clock();
        if let Ok(Some(back)) = back {
            self.reload();
            self.complain(&back.told("laptop"));
        }
    }

    fn apply_palette(&self, palette: Palette) {
        let CapturePanel { prompt, input, ghost, window, list, .. } = &self.0.capture;
        let own = palette.on_paper(typing_window::paper(palette));
        prompt.fg(own.accent.color());
        input
            .colors(own.bright.color(), Color::TRANSPARENT)
            .focused_colors(own.bright.color(), Color::TRANSPARENT)
            .cursor_color(own.accent.color())
            .placeholder_color(own.muted.color());
        ghost.fg(own.muted.color());
        list.update(|list| list.palette = own);
        window.update(|window| window.palette = own);
        self.0.talk.window.apply_palette(palette);
        self.show_hints();
        self.show_the_queue();
        self.0.overlay.apply_palette(palette);
        self.0.chooser.apply_palette(palette);
        self.0.finder.apply_palette(palette);
        self.0.writer.apply_palette(palette);
        self.0.measurer.apply_palette(palette);
        self.0.answerer.apply_palette(palette);
        self.0.midwife.apply_palette(palette);
        if let Some(form) = &*self.0.form.borrow() {
            form.apply_palette(palette);
        }
        self.0.screen.update(|screen| screen.palette = palette);
    }

    fn place_windows(&self) {
        let (width, height) = self.0.app.size();
        let across = i32::from(width);
        self.place_the_window();
        self.0.files.set_room(across, i32::from(height));
        self.0.across.set(across);
        self.place_capture();
        if let Some(form) = &*self.0.form.borrow() {
            form.place((across.max(1) as u16, height));
        }
        self.place_the_birth();
        self.place_sheet();
        self.place_chooser();
        self.place_finder();
        self.place_writer();
        self.place_measurer();
        self.place_answerer();
        self.follow_files();
    }

    fn takes_several(&self) -> bool {
        matches!(
            *self.0.typing.borrow(),
            Typing::New | Typing::Subtask(_) | Typing::Step(_) | Typing::BigStep(_)
        )
    }

    fn target_of_the_line(&self, screen: &Screen) -> Target {
        let is_journal = screen.page == Page::Journal && !screen.is_focused;
        let wanted_on = screen.asks_for_the_one_on().filter(|_| *self.0.typing.borrow() == Typing::New);
        let planned =
            if is_journal { screen.data.journal.day } else { wanted_on.unwrap_or(screen.data.today.day) };
        let target = if screen.is_on_tasks() {
            Self::target_of_new(screen)
        } else if screen.is_on_calendar() {
            screen.target_on_calendar()
        } else if let Some(project) = screen.project().filter(|_| screen.is_on_projects()) {
            let stage = match &*self.0.typing.borrow() {
                Typing::ProjectIn(stage) => Some(*stage),
                _ => None,
            };
            Target { list: Some(project.list.clone()), is_about_projects: true, stage, ..Target::default() }
        } else {
            let is_about_money = screen.page == Page::Money && !screen.is_focused;
            Target {
                day: Some(planned),
                is_about_money,
                is_about_library: screen.is_on_library(),
                ..Target::default()
            }
        };
        let is_a_value = matches!(&*self.0.typing.borrow(), Typing::Value(_));
        let target = Target {
            names_its_measure: is_a_value,
            is_about_health: is_a_value || (screen.is_on_health() && !screen.is_focused),
            now: Some(self.now().time()),
            ..target
        };
        match &*self.0.typing.borrow() {
            Typing::Step(goal) => screen.target_of_a_step(goal),
            Typing::BigStep(goal) => screen.target_of_a_big_step(goal),
            _ => target,
        }
    }

    fn understand(&self, text: &str) -> Option<Capture> {
        let is_new = *self.0.typing.borrow() == Typing::New;
        self.0.screen.with(|screen| {
            let (today, known) = (screen.data.today.day, &screen.data.known);
            let wanted_on = screen.asks_for_the_one_on().filter(|_| is_new);
            let target = self.target_of_the_line(screen);
            let lines = || text.split(LINE_MARK).map(str::trim).filter(|line| !line.is_empty());
            match &*self.0.typing.borrow() {
                Typing::Subtask(parent) if text.contains(LINE_MARK) => {
                    capture::parse_subtasks(lines(), parent, today, known)
                }
                Typing::Subtask(parent) => capture::parse_subtask(text, parent, today, known),
                Typing::New | Typing::Step(_) | Typing::BigStep(_) if text.contains(LINE_MARK) => {
                    let target = Target { time: None, minutes: None, order: None, ..target };
                    capture::parse_several(lines(), &target, today, known)
                }
                Typing::Value(asked) => {
                    capture::parse_into(&asked.line(text), &target, today, known).filter(|capture| {
                        matches!(
                            capture.kind,
                            CaptureKind::Measure | CaptureKind::Balance | CaptureKind::Rate
                        )
                    })
                }
                _ if screen.is_on_health() && text.trim() == screen.first_words().trim() => None,
                _ => {
                    let capture = capture::parse_into(text, &target, today, known);
                    capture.map(|capture| match wanted_on {
                        Some(day) => as_the_one_thing(capture, day),
                        None => capture,
                    })
                }
            }
        })
    }

    fn meant<'a>(&self, text: &'a str) -> &'a str {
        let words = self.0.screen.with(Screen::first_words);
        let is_new = *self.0.typing.borrow() == Typing::New && !words.is_empty();
        let own = text.strip_prefix(words).filter(|own| is_new && own.trim_start().starts_with("big goal "));
        own.unwrap_or(text)
    }

    fn show_preview(&self, text: &str) {
        let text = self.meant(text);
        let preview = match &*self.0.typing.borrow() {
            Typing::Editing(_) => "Enter saves the new text, Esc leaves it as it was".to_owned(),
            Typing::GoToDay => self.told_day(text),
            Typing::Amount(habit, day) => self.told_amount(text, habit, *day),
            Typing::Thought(_, Thought::Why) => {
                "Why you want it, in one line. Enter saves it, Esc leaves it as it was".to_owned()
            }
            Typing::Thought(_, Thought::Takeaway) => {
                "One thing worth remembering. Enter saves it, Esc skips it".to_owned()
            }
            Typing::Subtask(parent) => self.told_subtask(text, parent),
            Typing::Naming(naming) => self.told_name(naming),
            Typing::Value(asked) => self.told_value(text, asked),
            Typing::Waiting(_) => self.told_wait(text),
            Typing::Refusing => HOW_TO_SAY_WHY.to_owned(),
            Typing::Milestones(goal) => self.told_milestones(text, goal),
            Typing::Link(_) => told_link(text),
            _ => self.preview_of(text),
        };
        let preview = self.told_by_the_voice(text).unwrap_or(preview);
        self.read_line(text, &preview);
        *self.0.preview.borrow_mut() = preview;
    }

    fn told_value(&self, text: &str, asked: &Asked) -> String {
        match self.understand(text) {
            _ if asked.value_in(text).is_empty() => {
                format!("{}. Enter saves it, Esc leaves it as it was", self.wanted_for(asked))
            }
            Some(capture) => capture.told(self.today()),
            None => self.refused_value(text, asked),
        }
    }

    fn wanted_for(&self, asked: &Asked) -> String {
        let latest = self.0.screen.with(|screen| {
            if let Some(name) = asked.words.strip_prefix("balance ") {
                let accounts = &screen.data.known.accounts;
                let account = accounts.iter().find(|account| account.name == name)?;
                return Some(format!("{} {}", trimmed(account.balance), account.currency.to_lowercase()));
            }
            let measure = screen.data.known.measures.get(&asked.words)?;
            Some(value_text(measure.latest?, measure.unit.as_deref().unwrap_or_default()))
        });
        let example = if asked.words.starts_with("rate ") {
            let main = self.0.screen.with(|screen| screen.data.known.currency.to_lowercase());
            format!("1.08 {main}")
        } else {
            "82.4".to_owned()
        };
        match latest {
            Some(latest) => format!("Type the new value, the last one is {latest}"),
            None => format!("Type the value, like {example}"),
        }
    }

    fn refused_value(&self, text: &str, asked: &Asked) -> String {
        let value = asked.value_in(text);
        format!("{value} is not a value for {}. {}", asked.words, self.wanted_for(asked))
    }

    fn ask_value(&self, words: &str) {
        let asked = Asked { words: words.to_owned() };
        self.open_capture(Typing::Value(asked), &format!("{words} "));
    }

    fn told_subtask(&self, text: &str, parent: &str) -> String {
        match self.understand(text) {
            Some(capture) => format!("sub{}", capture.told(self.today())),
            None => format!("Subtask of {}. Enter adds it, Esc ends", self.title_of_entry(parent)),
        }
    }

    fn told_day(&self, text: &str) -> String {
        match self.typed_day(text) {
            Some(day) => day.strftime("Enter opens %A, %-d %B %Y").to_string(),
            None => "Go to a day: fri, 15, 15 jan, 2027-03, +10, yesterday".to_owned(),
        }
    }

    fn typed_day(&self, text: &str) -> Option<Date> {
        let day = self.0.screen.with(|screen| match () {
            () if screen.is_on_calendar() => screen.calendar.day,
            () if screen.is_on_timeline() => screen.tasks.timeline.day,
            () if screen.is_on_statistics() => screen.focus.day,
            () if screen.is_on_review() => screen.shown_week(),
            () if screen.is_on_goals() => {
                screen.selected_habit().map_or(screen.data.today.day, |(_, day)| day)
            }
            () => screen.data.journal.day,
        });
        let to = day_to_go(text, day, self.today())?;
        Some(if self.is_on_a_habit() || self.is_on_review() {
            latest_meant(text, to, self.today())
        } else {
            to
        })
    }

    fn is_on_a_habit(&self) -> bool {
        self.0.screen.with(|screen| screen.is_on_goals() && screen.selected_habit().is_some())
    }

    fn hint(&self) -> String {
        if let Typing::Step(goal) = &*self.0.typing.borrow() {
            let title = self.title_of(&RowId::Goal(goal.clone()));
            return format!("The next step to {title}. {}", self.example());
        }
        if let Typing::BigStep(goal) = &*self.0.typing.borrow() {
            return self.hint_for_a_big_step(goal);
        }
        let is_new = matches!(*self.0.typing.borrow(), Typing::New);
        if is_new && let Some(day) = self.0.screen.with(Screen::asks_for_the_one_on) {
            let named = if day == self.today() { "Today" } else { "Tomorrow" };
            return format!("{named}'s one thing. {}", self.example());
        }
        let place = self.0.screen.with(place_to_add_to);
        match place.filter(|_| is_new) {
            Some(place) => format!("Goes to {place}. {}", self.example()),
            None => format!("{EXAMPLES}. {MORE}"),
        }
    }

    fn example(&self) -> String {
        let is_new = *self.0.typing.borrow() == Typing::New;
        let is_new_on = |wanted: fn(&Screen) -> bool| is_new && self.0.screen.with(wanted);
        let example = match () {
            () if !is_new => "Try: Call Anna, or Call Anna tomorrow",
            () if is_new_on(|screen| screen.asks_for_the_one_on().is_some()) => {
                "Try: Write the report for 45m"
            }
            () if self.chosen_hour().is_some() => "Try: Call Anna for a task, event Dentist for an event",
            () if is_new_on(adds_to_a_place) => "Try: Call Anna, or Write for 45m",
            () => EXAMPLES,
        };
        example.to_owned()
    }

    fn is_typing_a_step(&self) -> bool {
        matches!(*self.0.typing.borrow(), Typing::Step(_) | Typing::BigStep(_))
    }

    fn preview_of(&self, text: &str) -> String {
        let recipe = recipe_for(text).filter(|_| !self.is_typing_a_step());
        let is_bare = text.split_whitespace().count() == 1;
        if let Some(recipe) = recipe.filter(|_| is_bare) {
            return match recipe.form {
                Some(_) => format!("{}, or press Enter for a form", recipe.example),
                None => recipe.example.to_owned(),
            };
        }
        if let Some(known) = self.unfinished_goal(text) {
            let wanted = if known.contains_key("title") { "By when? Add a day" } else { "What is it?" };
            return format!("{wanted}, or press Enter for a form: goal Spanish 0..500 words @06-01");
        }
        if let Some(reason) = self.refusal_of(text) {
            return reason;
        }
        let Some(capture) = self.understand(text) else { return self.hint() };
        let described = self.told(&capture);
        if let Some(hint) = self.lacks_a_project(text) {
            return format!("{described}. {hint}");
        }
        let without_a_colon = kept_word_without_a_colon(text);
        if let Some(kept) =
            without_a_colon.filter(|_| capture.kind == CaptureKind::Task && self.is_on_board())
        {
            return format!("{described}. {kept}: saves a {kept}");
        }
        if self.may_be_an_event(&capture) {
            return format!("{described}. Type event before it to make it an event");
        }
        match recipe {
            Some(recipe) if capture.kind == CaptureKind::Task => {
                format!("{described}. For a {}: {}", recipe.makes, recipe.example)
            }
            _ => described,
        }
    }

    fn lacks_a_project(&self, text: &str) -> Option<String> {
        self.0.screen.with(|screen| {
            let goes_to_the_chosen = screen.is_on_projects() && screen.project().is_some();
            let hint = kept_note_without_a_list(text, &screen.data.known);
            hint.filter(|_| !goes_to_the_chosen)
        })
    }

    fn chosen_hour(&self) -> Option<String> {
        self.0.screen.with(|screen| screen.target_on_calendar().time.filter(|_| screen.is_on_calendar()))
    }

    fn may_be_an_event(&self, capture: &Capture) -> bool {
        let time_of = |change: &Change| match change {
            Change::Set { fields, .. } => fields.get("time")?.as_str().map(str::to_owned),
            Change::Drop { .. } => None,
        };
        let is_a_new_task = *self.0.typing.borrow() == Typing::New && capture.kind == CaptureKind::Task;
        let hour = self.chosen_hour().filter(|_| is_a_new_task && capture.count == 1);
        hour.is_some() && capture.changes.last().and_then(time_of) == hour
    }

    fn refusal_of(&self, text: &str) -> Option<String> {
        if text.contains(LINE_MARK) && text.split(LINE_MARK).any(starts_a_kept_note) {
            return Some("A decision or a fact is one line. Add them one by one".to_owned());
        }
        self.0.screen.with(|screen| {
            let target = self.target_of_the_line(screen);
            capture::refusal_into(text, &target, screen.data.today.day, &screen.data.known)
        })
    }

    fn submit(&self, text: &str) {
        let typing = self.0.typing.borrow().clone();
        self.0.is_unsaved.set(false);
        self.0.is_saved.set(false);
        if self.lacks_a_reason(text) {
            return;
        }
        self.save_line(text);
        if self.0.is_unsaved.take() {
            let typed_for_you = self.0.typed_for_you.borrow().clone();
            self.open_capture(typing, text);
            *self.0.typed_for_you.borrow_mut() = typed_for_you;
            self.show_refused(text);
        } else if self.0.is_saved.take() {
            self.show_saved();
        }
    }

    fn save_line(&self, text: &str) {
        let text = self.meant(text);
        if let Some(known) = self.unfinished_goal(text) {
            self.close_capture();
            self.open_form_with("goal", None, Some(known));
            return;
        }
        let understood = self.understand(text);
        let typing = self.0.typing.replace(Typing::Nothing);
        self.close_capture();
        self.begin_to_read_again();
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let may_be_empty =
            matches!(typing, Typing::Naming(Naming::Filter) | Typing::Thought(..) | Typing::Refusing);
        if text.is_empty() && !may_be_empty {
            return;
        }
        match typing {
            Typing::Editing(reference) => {
                if self.commit(vec![Change::set("entry", reference, fields! { "text": text })]).is_some() {
                    self.say("Saved");
                }
            }
            Typing::Thought(reference, thought) => self.save_thought(reference, thought, &text),
            Typing::GoToDay => match self.typed_day(&text).inspect(|_| self.0.history.borrow_mut().jumps()) {
                Some(day) if self.is_on_calendar() => self.go_on_calendar(day),
                Some(day) if self.is_on_timeline() => self.go_on_timeline(day),
                Some(day) if self.is_on_focus_statistics() => self.look_at(Period::Day, day),
                Some(day) if self.is_on_review() => self.go_to_week(day),
                Some(day) if self.is_on_a_habit() => self.choose_habit_day(day),
                Some(day) => self.open_day(day),
                None => {
                    self.0.is_unsaved.set(true);
                    self.complain(&format!("{text} is not a day. Try fri, 15 or 15 jan"));
                }
            },
            Typing::Subtask(parent) => {
                if let Some(capture) = understood
                    && self.commit(capture.changes).is_some()
                {
                    self.open_capture(Typing::Subtask(parent), "");
                }
            }
            Typing::Amount(habit, day) => self.log_amount(&text, habit, day),
            Typing::Naming(naming) => self.give_name(naming, &text),
            Typing::New if self.asks_which_goal(&text) => {}
            Typing::New => self.add(understood, &text),
            Typing::Step(_) => self.add_a_step(understood),
            Typing::BigStep(goal) => self.add_big_step(&goal, understood, &text),
            Typing::Milestones(goal) => self.add_milestones(&goal, &text),
            Typing::Link(owner) => self.save_link(&owner, &text),
            Typing::Waiting(wait) => self.save_wait(wait, &text),
            Typing::Refusing => self.refuse_question(&text),
            Typing::ProjectIn(stage) => self.add_project_in(stage, understood, &text),
            Typing::Value(asked) if asked.value_in(&text).is_empty() => {}
            Typing::Value(asked) if understood.is_none() => {
                self.0.is_unsaved.set(true);
                self.complain(&format!("Not saved. {}", self.refused_value(&text, &asked)));
            }
            Typing::Value(_) => self.add(understood, &text),
            Typing::Nothing
            | Typing::Choosing
            | Typing::Writing
            | Typing::Measuring
            | Typing::Answering
            | Typing::Finding
            | Typing::BigGoal => {}
        }
    }

    fn add(&self, understood: Option<Capture>, text: &str) {
        let is_bare = !text.contains(' ');
        if let Some(kind) = recipe_for(text).filter(|_| is_bare).and_then(|recipe| recipe.form) {
            self.open_form(kind, None);
            return;
        }
        let words = self.0.screen.with(Screen::first_words).trim();
        if is_bare && !words.is_empty() && text == words {
            self.0.is_unsaved.set(true);
            self.complain(&format!("Nothing added yet. Type a value after {words}"));
            return;
        }
        let is_a_note = understood.as_ref().is_some_and(|capture| capture.kind == CaptureKind::Note);
        if let Some(reason) = self.refusal_of(text).filter(|_| !is_a_note) {
            self.0.is_unsaved.set(true);
            self.complain(&format!("Not saved. {reason}"));
            return;
        }
        if let Some(capture) = understood {
            self.keep_new(capture);
        }
    }

    fn add_a_step(&self, understood: Option<Capture>) {
        match understood {
            Some(capture) => self.keep_new(capture),
            None => {
                self.0.is_unsaved.set(true);
                self.complain("Not saved. Type what to do, like Call Anna tomorrow");
            }
        }
    }

    fn asks_which_goal(&self, text: &str) -> bool {
        let fits = self.0.screen.with(|screen| capture::goals_it_counts_for(text, &screen.data.known));
        if fits.len() < 2 {
            return false;
        }
        let choice = |fit: &capture::CountsFor| {
            Choice::new(&fit.title, Pick::LineToSave(fit.line.clone())).aside(&fit.line)
        };
        self.choose("Which goal is this number for?", Vec::new(), fits.iter().map(choice).collect(), None);
        true
    }

    pub(super) fn save_the_chosen_line(&self, line: &str) {
        let capture = self.0.screen.with(|screen| {
            let target = Target { names_its_measure: true, ..Target::default() };
            capture::parse_into(line, &target, screen.data.today.day, &screen.data.known)
        });
        if let Some(capture) = capture {
            self.keep_new(capture);
        }
    }

    fn keep_new(&self, mut capture: Capture) {
        if is_the_one_thing(&capture) {
            let earlier = self.0.screen.with(Screen::replaced);
            capture
                .changes
                .splice(0..0, earlier.map(|task| Change::set("entry", task, fields! { "top": false })));
        }
        let said = self.told(&capture);
        let notes: String = capture.notes.iter().map(|note| format!(". {note}")).collect();
        let Some(references) = self.commit(capture.changes.clone()) else { return };
        let mut new =
            capture.changes.iter().zip(&references).filter_map(|(change, new)| row_for(change, new));
        let chosen = if capture.count > 1 { new.next() } else { new.next_back() };
        let chosen = chosen.map(|id| match id {
            RowId::List(Filter::List(list)) if self.is_on_projects() => RowId::Project(list),
            RowId::Account(name) if self.is_on_health() => RowId::Measure(name),
            id => id,
        });
        if let Some(RowId::Entry(task)) = chosen.as_ref().filter(|id| !self.shows(id)) {
            self.unfold(task);
        }
        self.select(chosen.filter(|id| self.shows(id)));
        self.say(&match () {
            () if capture.kind == CaptureKind::Setting => {
                format!("Saved: {}. Press u to undo", capture.summary)
            }
            () if is_the_one_thing(&capture) => format!("{}. Press u to undo", with_capital(&said)),
            () => format!("Added {said}{notes}"),
        });
        self.tell_the_alarm(capture.alarm);
    }

    fn told(&self, capture: &Capture) -> String {
        let told = capture.told(self.today());
        match is_the_one_thing(capture) {
            true => format!("main {told}"),
            false => told,
        }
    }

    fn unfinished_goal(&self, text: &str) -> Option<Fields> {
        if text.contains(LINE_MARK) || *self.0.typing.borrow() != Typing::New {
            return None;
        }
        self.0.screen.with(|screen| capture::unfinished_goal(text, screen.data.today.day, &screen.data.known))
    }

    fn open_form(&self, kind: &'static str, reference: Option<String>) {
        if kind == BIG_GOAL && reference.is_none() {
            self.begin_a_big_goal(None);
            return;
        }
        let values = reference.as_ref().and_then(|reference| match kind {
            "entry" => self.values_of_entry(reference),
            _ => self.0.store.borrow().record(kind, reference).map(|record| record.fields.clone()),
        });
        self.open_form_with(kind, reference, values);
    }

    fn values_of_entry(&self, reference: &str) -> Option<Fields> {
        let entry = self.entry_now(reference)?;
        let store = self.0.store.borrow();
        if let Some(record) = store.record("entry", reference).filter(|_| !entry.is_repeating()) {
            return Some(record.fields.clone());
        }
        let mut fields = store.record("entry", entry.series.as_deref().unwrap_or(reference))?.fields.clone();
        fields.remove("repeat");
        fields.extend(fields! { "day": entry.day });
        if let Some(repeat) = &entry.repeat {
            fields.extend(fields! { "repeat": repeat });
        }
        Some(fields)
    }

    fn open_form_with(&self, kind: &'static str, reference: Option<String>, values: Option<Fields>) {
        let form = self.0.screen.with(|screen| {
            let context = form_context(screen);
            Form::new(&self.0.app, screen.palette, kind, reference, values, &context)
        });
        let Some(form) = form.map(Rc::new) else { return };
        self.forget_half_a_command();
        for (index, input) in form.inputs().enumerate() {
            let ui = self.clone();
            input.on_key(move |cx, key| {
                let Some(form) = ui.0.form.borrow().clone() else { return };
                match () {
                    () if form.is_series() && on_us_layout(key).matches("ctrl+o") => ui.save_form(true),
                    () if key.matches("escape") || key.matches("ctrl+c") => ui.close_form(),
                    () if key.matches("tab") && form.take_what_is_offered() => {}
                    () if key.matches("tab") || key.matches("down") => form.step(1),
                    () if key.matches("shift+tab") || key.matches("up") => form.step(-1),
                    () => return,
                }
                cx.stop_propagation();
                cx.prevent_default();
            });
            let ui = self.clone();
            input.on_submit(move |_, _| {
                let is_refused = ui.0.form.borrow().as_ref().is_some_and(|form| {
                    ui.0.screen.with(|screen| form.refuses_the_day(Some(index), &form_context(screen)))
                });
                if is_refused || ui.pick_a_sign_in_the_form() {
                    return;
                }
                let asks_more =
                    ui.0.form.borrow().as_ref().is_some_and(|form| form.asks_the_next_after(index));
                if !asks_more {
                    ui.save_form(false);
                }
            });
            let ui = self.clone();
            input.on_change(move |_, _| {
                if let Some(form) = ui.0.form.borrow().clone() {
                    ui.0.screen.with(|screen| form.tell_in_words(&form_context(screen)));
                }
            });
        }
        for (index, row) in form.rows().enumerate() {
            let ui = self.clone();
            row.on_mouse(move |cx, event| {
                let form = ui.0.form.borrow().clone();
                if let Some(form) = form.filter(|_| event.kind == MouseEventKind::Down(MouseButton::Left)) {
                    form.focus(index);
                    cx.stop_propagation();
                }
            });
        }
        for (index, offer) in form.offers().enumerate() {
            let ui = self.clone();
            offer.on_mouse(move |cx, event| {
                let form = ui.0.form.borrow().clone();
                if let Some(form) = form.filter(|_| event.kind == MouseEventKind::Down(MouseButton::Left)) {
                    form.take_offer(index);
                    cx.stop_propagation();
                }
            });
        }
        if form.is_series() {
            let ui = self.clone();
            form.only_this_one().on_mouse(move |cx, event| {
                if event.kind == MouseEventKind::Down(MouseButton::Left) {
                    ui.save_form(true);
                    cx.stop_propagation();
                }
            });
        }
        self.0.app.root().add(form.panel());
        form.focus_first();
        *self.0.form.borrow_mut() = Some(form);
        self.cover_the_page();
        self.place_windows();
    }

    fn close_form(&self) {
        let form = self.0.form.borrow_mut().take();
        self.cover_the_page();
        self.0.app.blur();
        if let Some(form) = form {
            form.close();
        }
    }

    fn save_form(&self, is_only_this_one: bool) {
        let Some(form) = self.0.form.borrow().clone() else { return };
        if self.0.screen.with(|screen| form.refuses_the_day(None, &form_context(screen))) {
            return;
        }
        let changes = self.0.screen.with(|screen| form.changes(&form_context(screen)));
        let Some((changes, change)) =
            changes.and_then(|changes| Some((changes.clone(), changes.last()?.clone())))
        else {
            self.close_form();
            self.say("Nothing changed");
            return;
        };
        let changes = self.with_its_stage(self.for_a_series(changes, is_only_this_one));
        if changes.is_empty() {
            form.explain("Every one repeats in the same way, so save this for every one");
            return;
        }
        match self.try_commit(changes) {
            Ok(references) => {
                self.close_form();
                let own = match &change {
                    Change::Set { reference: Some(own), .. } => Some(own),
                    _ => references.last(),
                };
                let new = own.and_then(|reference| row_for(&change, reference));
                self.select(new.filter(|id| self.shows(id)));
                let saved = if is_only_this_one { "Saved only this one" } else { "Saved the" };
                let name = if form.kind() == "focus" {
                    "Monk mode record".to_owned()
                } else {
                    form.kind().replace('_', " ")
                };
                self.say(&format!("{saved} {name}"));
            }
            Err(problem) => form.complain(&problem),
        }
    }

    fn for_a_series(&self, mut changes: Vec<Change>, is_only_this_one: bool) -> Vec<Change> {
        let Some(Change::Set { kind, reference: Some(reference), fields }) = changes.last().cloned() else {
            return changes;
        };
        let Some(series) = self.entry_now(&reference).filter(|_| kind == "entry").filter(Entry::is_repeating)
        else {
            return changes;
        };
        changes.pop();
        changes.extend(if is_only_this_one {
            let mut fields = fields;
            fields.remove("repeat");
            if fields.is_empty() {
                return Vec::new();
            }
            action::change_this_one(&series, fields, self.today())
        } else {
            action::change_every_one(&self.0.store.borrow(), &series, fields)
        });
        changes
    }

    fn say(&self, text: &str) {
        let text = self.with_filter_note(text);
        self.show_message(Message { text, is_problem: false });
    }

    fn complain(&self, text: &str) {
        self.show_message(Message { text: text.to_owned(), is_problem: true });
    }

    fn show_message(&self, message: Message) {
        let is_shown = self.0.screen.with(|screen| screen.message.as_ref() == Some(&message));
        if message.is_problem && is_shown {
            return;
        }
        let stays = message.is_problem;
        let number = self.0.message_number.get() + 1;
        self.0.message_number.set(number);
        self.0.screen.update(|screen| screen.message = Some(message));
        if stays {
            return;
        }
        let ui = self.clone();
        self.0.app.set_timeout(MESSAGE_TIME, move |_| {
            if ui.0.message_number.get() == number {
                ui.0.screen.update(|screen| screen.message = None);
            }
        });
    }

    fn shows_problem(&self) -> bool {
        self.0.screen.with(|screen| screen.message.as_ref().is_some_and(|message| message.is_problem))
    }

    fn forget_problem(&self) {
        if self.shows_problem() {
            self.0.screen.update(|screen| screen.message = None);
        }
    }

    fn reveal(&self) {
        self.0.screen.update(|screen| screen.reveal = 0.0);
        let screen = self.0.screen.clone();
        let mut passed = Duration::ZERO;
        self.0.app.animate(move |_, step| {
            passed += step;
            let progress = passed.as_secs_f32() / REVEAL.as_secs_f32();
            screen.update(|screen| screen.reveal = progress.min(1.0));
            progress < 1.0
        });
    }

    fn sweep(&self, id: RowId) {
        self.0.screen.update(|screen| {
            screen.sweep = Some((id.clone(), 0.0));
            screen.focus.is_offered |= screen.is_on_timer();
        });
        let ui = self.clone();
        let mut passed = Duration::ZERO;
        self.0.app.animate(move |_, step| {
            passed += step;
            let progress = passed.as_secs_f32() / SWEEP.as_secs_f32();
            ui.0.screen.update(|screen| {
                if !screen.sweep.as_ref().is_some_and(|(swept, _)| *swept == id) {
                    return false;
                }
                screen.sweep = (progress < 1.0).then(|| (id.clone(), progress));
                if progress >= 1.0
                    && screen.is_focused
                    && screen.is_selected(&id)
                    && let Some(next) = screen.first_open()
                {
                    screen.select(next);
                    screen.focus.is_offered = true;
                }
                progress < 1.0
            })
        });
    }
}

fn place_to_add_to(screen: &Screen) -> Option<String> {
    let page = &screen.tasks;
    match screen.selected()? {
        RowId::Calendar if screen.is_on_calendar() => Some(screen.place_in_words(screen.chosen_when())),
        RowId::Calendar if screen.is_on_timeline() => Some(screen.place_in_words(page.timeline.when())),
        _ if screen.is_on_projects() => screen.project().map(|project| project.title.clone()),
        _ if screen.is_on_tasks() && page.has_lanes() => {
            let key = page.chosen_group().filter(|key| takes_new(key))?;
            Some(key.title(&screen.data.tasks, screen.data.today.day))
        }
        _ => None,
    }
}

fn adds_to_a_place(screen: &Screen) -> bool {
    place_to_add_to(screen).is_some()
}

fn as_the_one_thing(mut capture: Capture, day: Date) -> Capture {
    let is_for_the_day = capture.kind == CaptureKind::Task && capture.count == 1 && capture.when == Some(day);
    if let Some(Change::Set { fields, .. }) = capture.changes.last_mut().filter(|_| is_for_the_day) {
        fields.extend(fields! { "top": true });
    }
    capture
}

fn is_the_one_thing(capture: &Capture) -> bool {
    matches!(capture.changes.last(), Some(Change::Set { fields, .. }) if fields.get("top") == Some(&true.into()))
}

fn form_context(screen: &Screen) -> Context<'_> {
    Context {
        today: screen.data.today.day,
        known: &screen.data.known,
        goals: &screen.data.today.goals,
        sessions: &screen.data.focus.sessions,
    }
}

fn latest_meant(typed: &str, day: Date, today: Date) -> Date {
    const FAR_AHEAD: i64 = 31;
    match () {
        () if day <= today => day,
        () if weekday_named(&typed.trim().to_lowercase()).is_some() => day.saturating_sub(1.week()),
        () if days_between(today, day) > FAR_AHEAD => day.saturating_sub(1.year()),
        () => day,
    }
}

fn in_one_line(text: &str) -> Option<String> {
    let lines: Vec<&str> = text.split(['\n', '\r']).filter(|line| !line.trim().is_empty()).collect();
    (lines.len() > 1).then(|| lines.join(&format!(" {LINE_MARK} ")))
}

fn rows_of(text: &str, width: i32) -> i32 {
    let mut rows = 1;
    let mut used = 0;
    for word in text.split_whitespace() {
        let length = word.chars().count() as i32;
        if used > 0 && used + 1 + length > width {
            rows += 1;
            used = length;
        } else {
            used += length + i32::from(used > 0);
        }
    }
    rows
}

fn row_for(change: &Change, reference: &str) -> Option<RowId> {
    let Change::Set { kind, fields, .. } = change else { return None };
    let reference = reference.to_owned();
    Some(match kind.as_str() {
        "entry" => RowId::Entry(reference),
        "habit" => RowId::Habit(reference),
        "check" | "portion" => RowId::Habit(fields.get("habit")?.as_str()?.to_owned()),
        "countdown" => RowId::Countdown(reference),
        "focus" => RowId::Session(reference),
        "goal" => RowId::Goal(reference),
        "big_goal" => RowId::BigGoal(reference),
        "milestone" => RowId::Milestone(reference),
        "bill" => RowId::Bill(reference),
        "budget" => RowId::Budget(reference),
        "transaction" => RowId::Transaction(reference),
        "item" => RowId::Item(reference),
        "list" => RowId::List(Filter::List(reference)),
        "attachment" if fields.is_empty() => RowId::Attachment(reference),
        "project" if fields.is_empty() => RowId::Project(reference),
        "attachment" => RowId::Project(fields.get("list")?.as_str()?.to_owned()),
        "filter" => RowId::List(Filter::Own(reference)),
        "account" | "target" => RowId::Account(reference),
        "balance" => RowId::Account(fields.get("account")?.as_str()?.to_owned()),
        "review" => RowId::Review(reference.parse().ok()?),
        "measure" => {
            let name = fields.get("name")?.as_str()?;
            RowId::Measure(Thing::of_measure(name).map_or(name, |thing| thing.name).to_owned())
        }
        "tracked" => RowId::Measure(reference),
        _ => return None,
    })
}
