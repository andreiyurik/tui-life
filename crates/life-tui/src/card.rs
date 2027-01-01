use crate::theme::Palette;
use life_tools::before_and_after::{BeforeAndAfter, Does, answers_to, most_important_first, question_about};
use opentui::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub const TIME_TO_READ: Duration = Duration::from_millis(600);
const AFTER_LAYOUT: Duration = Duration::from_millis(40);
const SHARE_OF_THE_ROWS: i32 = 3;
const LEAST_ROWS: i32 = 2;
const ROWS_ABOVE_THE_CHANGES: i32 = 5;
const GO_DOWN: &str = "Enter down";
const GO_TO_THE_UNREAD: &str = "Enter to the unread";
const SHOW_WHOLE: &str = "Tab whole text";
const SHOW_SHORT: &str = "Tab short text";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressed {
    Save,
    Refuse,
}

struct Line {
    text: Text,
    deletes: bool,
}

struct Inner {
    app: App,
    palette: Cell<Palette>,
    card: View,
    title: Text,
    changes: ScrollBox,
    stack: View,
    lines: RefCell<Vec<Line>>,
    below: Text,
    whole: Text,
    save: Text,
    refuse: Text,
    reply: Text,
    shown: RefCell<Vec<BeforeAndAfter>>,
    is_whole: Cell<bool>,
    rows_seen: Cell<i64>,
    reading_since: Cell<Option<Instant>>,
}

#[derive(Clone)]
pub struct ChangeCard(Rc<Inner>);

impl ChangeCard {
    pub fn new(app: &App, palette: Palette) -> Self {
        let fixed = || Text::new(app, "").shrink(0.0);
        let card = Self(Rc::new(Inner {
            app: app.clone(),
            palette: Cell::new(palette),
            card: View::new(app).column().shrink(0.0).padding_x(2).padding_y(1).visible(false),
            title: Text::new(app, "").bold(),
            changes: ScrollBox::new(app).focusable(false).height(1),
            stack: View::new(app).column().shrink(0.0),
            lines: RefCell::default(),
            below: fixed().bold(),
            whole: fixed(),
            save: fixed().bold(),
            refuse: fixed(),
            reply: Text::new(app, "or reply").wrap(WrapMode::None).truncate(true),
            shown: RefCell::default(),
            is_whole: Cell::new(false),
            rows_seen: Cell::new(0),
            reading_since: Cell::new(None),
        }));
        let Inner { card: view, title, changes, stack, below, whole, save, refuse, reply, .. } = &*card.0;
        changes.add(stack);
        let row = || View::new(app).row().height(1).shrink(0.0).gap(3);
        let more = row().child(below).child(whole);
        let answers = row().child(save).child(refuse).child(reply);
        view.child(title).child(changes).child(&more).child(&answers);
        let own = card.clone();
        stack.on_resize(move |_, stack| {
            own.0.changes.height(stack.height.max(1.0) as u32);
            own.read_from_the_top();
        });
        let own = card.clone();
        changes.on_scroll(move |_, _| own.note_what_is_on_the_screen());
        let own = card.clone();
        whole.on_mouse(move |_, event| {
            if event.kind == MouseEventKind::Down(MouseButton::Left) {
                own.show_whole_or_short();
            }
        });
        card.apply_palette(palette);
        card
    }

    pub fn on_press(&self, pressed: impl Fn(Pressed) + Clone + 'static) {
        for (button, answer) in [(&self.0.save, Pressed::Save), (&self.0.refuse, Pressed::Refuse)] {
            let pressed = pressed.clone();
            button.on_mouse(move |_, event| {
                if event.kind == MouseEventKind::Down(MouseButton::Left) {
                    pressed(answer);
                }
            });
        }
    }

    pub fn view(&self) -> &View {
        &self.0.card
    }

    pub fn is_shown(&self) -> bool {
        self.0.card.is_visible()
    }

    pub fn place(&self, rows_of_the_window: i32) {
        let wanted = (rows_of_the_window / SHARE_OF_THE_ROWS).max(LEAST_ROWS);
        let room = (rows_of_the_window - ROWS_ABOVE_THE_CHANGES).max(1);
        self.0.changes.max_height(wanted.min(room) as u32);
        self.look_after_the_layout();
    }

    pub fn show(&self, changes: Option<&[BeforeAndAfter]>) {
        self.0.card.visible(changes.is_some());
        self.0.shown.replace(changes.map(most_important_first).unwrap_or_default());
        self.0.is_whole.set(false);
        self.0.title.set_text(question_about(&self.0.shown.borrow()));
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
        let mut lines = self.0.lines.borrow_mut();
        for line in lines.drain(..) {
            line.text.detach();
        }
        for change in &*self.0.shown.borrow() {
            let texts = if self.0.is_whole.get() { change.in_lines() } else { change.in_short_lines() };
            for text in texts {
                let line = Line { text: Text::new(&self.0.app, text), deletes: change.does == Does::Deletes };
                line.color(self.0.palette.get());
                self.0.stack.add(&line.text);
                lines.push(line);
            }
        }
        drop(lines);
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
        self.0.below.set_text(if more > 0 { format!("{more} more below") } else { String::new() });
        let shown = self.0.shown.borrow();
        self.0.whole.set_text(match self.0.is_whole.get() {
            true => SHOW_SHORT,
            false if shown.iter().any(BeforeAndAfter::is_shortened) => SHOW_WHOLE,
            false => "",
        });
        let (save, refuse) = answers_to(&shown);
        self.0.save.set_text(match self.is_read() || self.rows() == 0 {
            true => save,
            false if more > 0 => GO_DOWN,
            false => GO_TO_THE_UNREAD,
        });
        self.0.refuse.set_text(refuse);
    }

    pub fn apply_palette(&self, palette: Palette) {
        let own = &self.0;
        own.palette.set(palette);
        own.card.bg(palette.selection.color());
        own.title.fg(palette.accent.color());
        own.below.fg(palette.warn.color());
        own.whole.fg(palette.accent.color());
        own.save.fg(palette.bright.color());
        for quiet in [&own.refuse, &own.reply] {
            quiet.fg(palette.text.color());
        }
        own.changes.scrollbar_colors(palette.muted.color(), palette.selection.color());
        for line in own.lines.borrow().iter() {
            line.color(palette);
        }
    }
}

impl Line {
    fn color(&self, palette: Palette) {
        self.text.fg(if self.deletes { palette.warn } else { palette.bright }.color());
    }
}
