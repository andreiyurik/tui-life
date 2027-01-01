use crate::change_rows::{self, Stands, paper_of_a_card, rows_of};
use crate::key_row::{BETWEEN, How, KeyRow, button, key, told};
use crate::theme::Palette;
use life_tools::before_and_after::{BeforeAndAfter, answers_to, most_important_first, question_about};
use opentui::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub const TIME_TO_READ: Duration = Duration::from_millis(600);
const AFTER_LAYOUT: Duration = Duration::from_millis(40);
const SHARE_OF_THE_ROWS: i32 = 3;
const LEAST_ROWS: i32 = 2;
const ROWS_ABOVE_THE_CHANGES: i32 = 5;
const GO_DOWN: &str = "down";
const GO_TO_THE_UNREAD: &str = "to the unread";
const OR_SAY_WHY: &str = "or say what is wrong";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    Save,
    Refuse,
    ShowWhole,
}

struct Inner {
    app: App,
    palette: Cell<Palette>,
    card: View,
    title: Text,
    changes: ScrollBox,
    stack: View,
    below: Custom<KeyRow<Pressed>>,
    answers: Custom<KeyRow<Pressed>>,
    width: Cell<i32>,
    shown: RefCell<Vec<BeforeAndAfter>>,
    is_whole: Cell<bool>,
    rows_seen: Cell<i64>,
    reading_since: Cell<Option<Instant>>,
}

#[derive(Clone)]
pub struct ChangeCard(Rc<Inner>);

impl ChangeCard {
    pub fn new(app: &App, palette: Palette) -> Self {
        let row = || Custom::new(app, KeyRow::new(palette)).height(1).shrink(0.0);
        let card = Self(Rc::new(Inner {
            app: app.clone(),
            palette: Cell::new(palette),
            card: change_rows::card(app, palette).visible(false),
            title: Text::new(app, "").bold().padding_x(1).shrink(0.0),
            changes: ScrollBox::new(app).focusable(false).height(1),
            stack: View::new(app).column().shrink(0.0),
            below: row().margin_x(1),
            answers: row().margin_x(1),
            width: Cell::new(0),
            shown: RefCell::default(),
            is_whole: Cell::new(false),
            rows_seen: Cell::new(0),
            reading_since: Cell::new(None),
        }));
        let Inner { card: view, title, changes, stack, below, answers, .. } = &*card.0;
        changes.add(stack);
        view.child(title).child(changes).child(below).child(answers);
        let own = card.clone();
        stack.on_resize(move |_, stack| {
            own.0.changes.height(stack.height.max(1.0) as u32);
            own.read_from_the_top();
        });
        let own = card.clone();
        changes.on_scroll(move |_, _| own.note_what_is_on_the_screen());
        card.apply_palette(palette);
        card
    }

    pub fn on_press(&self, pressed: impl Fn(Pressed) + Clone + 'static) {
        for row in [&self.0.below, &self.0.answers] {
            KeyRow::listen(row, pressed.clone());
        }
    }

    pub fn view(&self) -> &View {
        &self.0.card
    }

    pub fn is_shown(&self) -> bool {
        self.0.card.is_visible()
    }

    pub fn place(&self, width: i32, rows_of_the_window: i32) {
        if self.0.width.replace(width) != width && self.is_shown() {
            self.draw();
        }
        let wanted = (rows_of_the_window / SHARE_OF_THE_ROWS).max(LEAST_ROWS);
        let room = (rows_of_the_window - ROWS_ABOVE_THE_CHANGES).max(1);
        self.0.changes.max_height(wanted.min(room) as u32);
        self.look_after_the_layout();
    }

    pub fn show(&self, changes: Option<&[BeforeAndAfter]>) {
        self.0.card.visible(changes.is_some());
        self.0.shown.replace(changes.map(most_important_first).unwrap_or_default());
        self.0.is_whole.set(false);
        let shown = self.0.shown.borrow();
        self.0.title.set_text(question_about(&shown)).visible(shown.len() > 1);
        drop(shown);
        self.draw();
    }

    pub fn show_whole_or_short(&self) {
        if self.0.shown.borrow().iter().any(BeforeAndAfter::is_shortened) {
            self.0.is_whole.set(!self.0.is_whole.get());
            self.draw();
        }
    }

    pub fn scroll(&self, action: ScrollAction) {
        self.0.changes.perform(action);
    }

    pub fn begin_to_read_again(&self) {
        if self.is_shown() {
            self.0.reading_since.set(Some(self.0.app.now()));
        }
    }

    pub fn may_be_saved(&self) -> bool {
        self.note_what_is_on_the_screen();
        let since = self.0.reading_since.get();
        if since.is_none_or(|since| self.0.app.now().duration_since(since) < TIME_TO_READ) {
            return false;
        }
        if self.is_read() {
            return true;
        }
        let (first, end) = self.rows_on_the_screen();
        let repeated = i64::from(end - first > 1);
        self.0.changes.scroll_to(0.0, (self.0.rows_seen.get() - repeated).max(0) as f64);
        false
    }

    fn draw(&self) {
        self.0.stack.clear();
        for change in &*self.0.shown.borrow() {
            let (app, palette) = (&self.0.app, self.0.palette.get());
            let (is_whole, width) = (self.0.is_whole.get(), self.0.width.get());
            self.0.stack.add(&rows_of(app, palette, (change, Stands::Asked), is_whole, width));
        }
        self.read_from_the_top();
    }

    fn read_from_the_top(&self) {
        self.0.rows_seen.set(0);
        self.0.reading_since.set(self.is_shown().then(|| self.0.app.now()));
        self.0.changes.scroll_to(0.0, 0.0);
        self.tell_how_far();
        self.look_after_the_layout();
    }

    fn look_after_the_layout(&self) {
        let own = self.clone();
        self.0.app.set_timeout(AFTER_LAYOUT, move |_| own.note_what_is_on_the_screen());
    }

    fn rows(&self) -> i64 {
        self.0.stack.rect().height as i64
    }

    fn rows_on_the_screen(&self) -> (i64, i64) {
        let place = self.0.changes.wrapper_view().rect();
        let window = f64::from(self.0.app.size().1);
        let room = (window - place.screen_y).clamp(0.0, place.height as f64) as i64;
        let first = self.0.changes.scroll_position().1 as i64;
        (first, (first + room).min(self.rows()))
    }

    fn is_read(&self) -> bool {
        self.rows() > 0 && self.0.rows_seen.get() >= self.rows()
    }

    fn note_what_is_on_the_screen(&self) {
        if !self.is_shown() {
            return;
        }
        let (first, end) = self.rows_on_the_screen();
        let seen = self.0.rows_seen.get();
        if first <= seen && end > seen {
            self.0.rows_seen.set(end);
            self.0.reading_since.set(Some(self.0.app.now()));
        }
        self.tell_how_far();
    }

    fn tell_how_far(&self) {
        let (_, end) = self.rows_on_the_screen();
        let more = (self.rows() - end).max(0);
        let shown = self.0.shown.borrow();
        let mut below = Vec::new();
        if more > 0 {
            below.extend([told(format!("{more} more below"), How::Warn), told("   ", How::Quiet)]);
        }
        if self.0.is_whole.get() || shown.iter().any(BeforeAndAfter::is_shortened) {
            let text = if self.0.is_whole.get() { "short text" } else { "whole text" };
            below.extend(key("Tab", text, Pressed::ShowWhole));
        }
        self.0.below.update(|row| row.pieces = below);
        let (save, refuse) = answers_to(&shown);
        let does = match self.is_read() || self.rows() == 0 {
            true => save,
            false if more > 0 => GO_DOWN,
            false => GO_TO_THE_UNREAD,
        };
        let mut answers = button("Enter", does, Pressed::Save).to_vec();
        answers.push(told(BETWEEN, How::Quiet));
        answers.extend(key("Esc", refuse, Pressed::Refuse));
        answers.extend([told(BETWEEN, How::Quiet), told(OR_SAY_WHY, How::Quiet)]);
        self.0.answers.update(|row| row.pieces = answers);
    }

    pub fn apply_palette(&self, palette: Palette) {
        let (own, paper) = (&self.0, paper_of_a_card(palette));
        own.palette.set(palette);
        let on_card = palette.on_paper(paper);
        own.card.bg(paper.color()).border_color(on_card.warn.color());
        own.title.fg(on_card.accent.color());
        for row in [&own.below, &own.answers] {
            row.update(|row| row.palette = on_card);
        }
        own.changes.scrollbar_colors(on_card.muted.color(), paper.color());
        if self.is_shown() {
            self.draw();
        }
    }
}
