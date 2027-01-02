pub mod mention;
pub mod names;
mod sight;
mod turn;

use crate::canvas::{Area, Canvas, Ink};
use crate::card::{ChangeCard, Purpose};
use crate::key_row::{KeyRow, Piece, Presses};
use crate::suggestions::SuggestionList;
use crate::theme::Palette;
use crate::who_answers::WhoAnswers;
use life_core::complete::Completion;
use life_tools::before_and_after::BeforeAndAfter;
use opentui::prelude::*;
use sight::Sight;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;
use turn::Turn;
pub use turn::{Tone, Undone};

const REVEALED: f32 = 1.0;
const LONGEST_GAP_AT_THE_END: i32 = 12;
const ROWS_AROUND_A_PREVIEW: i32 = 5;
const ROWS_OF_HINTS: i32 = 2;
const ROWS_OF_THE_VOICE: i32 = 2;
const ROWS_AROUND_A_CHOICE: i32 = 4;
const WIDEST: i32 = 100;
const BESIDE: i32 = 2;
const LEAST_FRAMED: (i32, i32) = (60, 17);
const ROOMY_FROM: i32 = 30;
const MOST_INPUT_ROWS: u32 = 6;
const MOST_SUGGESTIONS: i32 = 9;
const AFTER_LAYOUT: Duration = Duration::from_millis(40);
const TITLE: &str = " Ask ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Press {
    Send,
    Stop,
    Close,
    Earlier,
    Later,
    Undo,
    Redo,
    Unfold(usize),
    Steps(usize),
    TakeFromTheQueue(String),
    Try(usize),
    Commands,
    Mention,
    Take,
    Speak,
    ThrowAway,
    OtherName,
    ChooseWho(usize),
    AboutYou,
}

type Handler = Rc<dyn Fn(Press)>;

#[derive(Clone, Default)]
pub(crate) struct OnPress(Rc<RefCell<Option<Handler>>>);

impl OnPress {
    fn press(&self, press: Press) {
        let handler = self.0.borrow().clone();
        if let Some(handler) = handler {
            handler(press);
        }
    }
}

fn pressing(row: &Custom<KeyRow<Press>>, on_press: &OnPress) {
    let on_press = on_press.clone();
    KeyRow::listen(row, move |press| on_press.press(press));
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    Framed,
    Strip,
    Plain,
}

#[derive(Clone, Copy)]
pub(crate) struct Look {
    palette: Palette,
    width: i32,
    is_strip: bool,
    is_asking: bool,
}

struct Frame {
    palette: Palette,
    form: Form,
    answers: String,
    has_earlier: bool,
    has_newer: bool,
    presses: Presses<Press>,
}

impl Component for Frame {
    fn paint(&self, painter: &mut Painter<'_>) {
        let palette = self.palette;
        let mut canvas = Canvas::new(painter, palette, REVEALED);
        let area = canvas.area();
        canvas.fill(area, palette.raised);
        if self.form == Form::Plain {
            self.presses.replace(Vec::new());
            return;
        }
        let edge = Ink::new(palette.accent);
        let (left, right, bottom) = (1, area.width - 2, area.height - 1);
        let line = "─".repeat((right - left - 1).max(0) as usize);
        canvas.text(left, 0, &format!("╭{line}╮"), edge);
        canvas.text(left, bottom, &format!("╰{line}╯"), edge);
        for y in 1..bottom {
            canvas.text(left, y, "│", edge);
            canvas.text(right, y, "│", edge);
        }
        let mut label = |x: i32, y: i32, key: &str, does: &str| {
            let place = Area::new(x, y, canvas.width_of(key) + canvas.width_of(does), 1);
            canvas.fill(place, palette.raised);
            let x = canvas.text(x, y, key, Ink::new(palette.accent).bold());
            canvas.text(x, y, does, Ink::new(palette.muted));
            place
        };
        label(3, 0, TITLE, "");
        let answers = format!(" {} ", self.answers);
        label(right - 1 - answers.chars().count() as i32, 0, "", &answers);
        let (close, does) = (" Ctrl+L ", "close ");
        let close = label(right - 1 - (close.len() + does.len()) as i32, bottom, close, does);
        let mut presses = vec![(close, Press::Close)];
        let mut next = 3;
        for (_, key, does, press) in [
            (self.has_earlier, " PageUp ", "earlier ", Press::Earlier),
            (self.has_newer, " PageDown ", "newer ", Press::Later),
        ]
        .into_iter()
        .filter(|(is_there, ..)| *is_there)
        {
            let place = label(next, bottom, key, does);
            next = place.right() + 1;
            presses.push((place, press));
        }
        self.presses.replace(presses);
    }
}

pub struct AskWindow {
    app: App,
    palette: Cell<Palette>,
    on_press: OnPress,
    pub panel: View,
    frame: Custom<Frame>,
    body: View,
    talk: ScrollBox,
    stack: View,
    pub card: ChangeCard,
    waiting: View,
    waits: RefCell<Vec<(String, String)>>,
    is_waiting_folded: Cell<bool>,
    rows_inside: Cell<i32>,
    gap: Text,
    line: View,
    prompt: Text,
    pub input: Textarea,
    voice: Custom<KeyRow<Press>>,
    pub list: Custom<SuggestionList>,
    pub who: Custom<WhoAnswers>,
    gap_below: Text,
    pub preview: ChangeCard,
    hints: Custom<KeyRow<Press>>,
    tips: View,
    goes_along: Custom<KeyRow<Press>>,
    turns: RefCell<Vec<Turn>>,
    look: Cell<Look>,
    sight: Sight,
}

pub fn form_in(window: (i32, i32), is_strip: bool) -> Form {
    match window {
        (across, down) if across < LEAST_FRAMED.0 || down < LEAST_FRAMED.1 => Form::Plain,
        _ if is_strip => Form::Strip,
        _ => Form::Framed,
    }
}

fn on_the_window(palette: Palette) -> Palette {
    palette.on_paper(palette.raised.mix(palette.text, 0.06))
}

impl AskWindow {
    pub fn new(app: &App, palette: Palette) -> Self {
        let palette = on_the_window(palette);
        let gap = || Text::new(app, " ").shrink(0.0);
        let frame = Frame {
            palette,
            form: Form::Framed,
            answers: String::new(),
            has_earlier: false,
            has_newer: false,
            presses: Presses::new(),
        };
        let frame = Custom::new(app, frame)
            .absolute()
            .position(Edge::Left, 0)
            .position(Edge::Top, 0)
            .size(Length::percent(100.0), Length::percent(100.0));
        let talk = ScrollBox::new(app).shrink(1.0).min_height(0).height(0).sticky(true).focusable(false);
        let stack = View::new(app).column().shrink(0.0).gap(1);
        let sight = Sight::new(&frame, &talk, &stack);
        let window = Self {
            app: app.clone(),
            palette: Cell::new(palette),
            on_press: OnPress::default(),
            panel: View::new(app).absolute().column().z_index(1).visible(false),
            frame,
            body: View::new(app).column().min_height(0).shrink(1.0),
            talk,
            stack,
            card: ChangeCard::new(app, palette, Purpose::ToAgree),
            waiting: View::new(app).column().shrink(0.0).margin_edge(Edge::Top, 1).visible(false),
            waits: RefCell::default(),
            is_waiting_folded: Cell::new(false),
            rows_inside: Cell::new(0),
            gap: gap().visible(false),
            line: View::new(app).row().shrink(0.0),
            prompt: Text::new(app, "› ").bold().shrink(0.0),
            input: Textarea::new(app).grow(1.0).basis(0).max_height(MOST_INPUT_ROWS).scroll_margin(0.0),
            voice: Custom::new(app, KeyRow::new(palette)).height(1).shrink(0.0).visible(false),
            list: Custom::new(app, SuggestionList::new(palette)).shrink(0.0).visible(false),
            who: Custom::new(app, WhoAnswers::new(palette)).shrink(0.0).visible(false),
            gap_below: gap(),
            preview: ChangeCard::new(app, palette, Purpose::Understood),
            hints: Custom::new(app, KeyRow::new(palette)).height(1).shrink(0.0),
            tips: View::new(app).column().shrink(0.0).margin_edge(Edge::Top, 1),
            goes_along: Custom::new(app, KeyRow::new(palette)).height(1).shrink(0.0).visible(false),
            turns: RefCell::default(),
            look: Cell::new(Look { palette, width: 1, is_strip: false, is_asking: false }),
            sight,
        };
        window.talk.add(&window.stack);
        window.line.child(&window.prompt).child(&window.input);
        window
            .body
            .child(&window.talk)
            .child(window.card.view())
            .child(&window.waiting)
            .child(&window.gap)
            .child(&window.line)
            .child(&window.voice)
            .child(&window.list)
            .child(&window.who)
            .child(&window.gap_below)
            .child(window.preview.view())
            .child(&window.hints)
            .child(&window.tips)
            .child(&window.goes_along);
        window.panel.child(&window.frame).child(&window.body);
        let talk = window.talk.clone();
        let sight = window.sight.clone();
        window.stack.on_resize(move |_, stack| {
            talk.height(stack.height.ceil().max(0.0) as u32);
            sight.tell();
        });
        pressing(&window.hints, &window.on_press);
        pressing(&window.voice, &window.on_press);
        pressing(&window.goes_along, &window.on_press);
        let on_press = window.on_press.clone();
        window.who.with(|who| who.presses.listen(&window.who, move |press| on_press.press(press)));
        let on_press = window.on_press.clone();
        window.frame.with(|frame| frame.presses.listen(&window.frame, move |press| on_press.press(press)));
        window.color();
        window
    }

    pub fn width(&self) -> i32 {
        self.look.get().width
    }

    pub fn on_press(&self, pressed: impl Fn(Press) + 'static) {
        *self.on_press.0.borrow_mut() = Some(Rc::new(pressed));
    }

    pub fn place(&self, (across, down): (i32, i32), is_strip: bool) {
        let form = form_in((across, down), is_strip);
        let at_least_one = |value: i32| value.max(1) as u32;
        let (wide, tall, sides, above) = match form {
            Form::Framed if down >= ROOMY_FROM => (WIDEST.min(across - 2 * BESIDE), down * 3 / 5, 4, 2),
            Form::Framed => (WIDEST.min(across - 2 * BESIDE), down - 3, 4, 2),
            Form::Strip if self.preview.is_shown() => (WIDEST.min(across - 2 * BESIDE), down - 3, 4, 1),
            Form::Strip => (WIDEST.min(across - 2 * BESIDE), down * 2 / 5, 4, 1),
            Form::Plain => (across, down, i32::from(across > 30), 0),
        };
        let panel = &self.panel;
        panel.width(at_least_one(wide)).max_height(at_least_one(tall)).padding_x(sides as u32);
        panel.padding_y(above).position(Edge::Left, ((across - wide) / 2).max(0) as u32);
        if form == Form::Framed {
            panel.position(Edge::Bottom, Length::Auto);
            panel.position(Edge::Top, if down >= ROOMY_FROM { 2 } else { 1 });
        } else {
            panel.position(Edge::Top, Length::Auto).position(Edge::Bottom, 0);
        }
        let is_framed = form == Form::Framed;
        let before = self.look.get();
        let look = Look { width: wide - 2 * sides, is_strip: form == Form::Strip, ..before };
        self.look.set(look);
        self.card.place(look.width, if is_framed { tall } else { down });
        self.rows_inside.set(tall - 2 * above);
        self.share_the_rows();
        let most = (tall - 2 * above - 4).min(MOST_SUGGESTIONS);
        let rows = self.list.with(|list| list.height_within(most));
        let changed = self.list.is_visible() != (rows > 0);
        self.list.visible(rows > 0).height(rows.max(0) as u32).margin_edge(Edge::Top, u32::from(is_framed));

        self.frame.update(|frame| frame.form = form);
        if (before.width, before.is_strip) != (look.width, look.is_strip) {
            self.draw_all();
        }
        self.show_gaps();
        if changed {
            self.settle_scrollbar();
        }
    }

    fn show_gaps(&self) {
        let has_talk = !self.turns.borrow().is_empty() || self.card.is_shown();
        self.talk.visible(!self.turns.borrow().is_empty());
        let form = self.frame.with(|frame| frame.form);
        let has_hints = self.hints.with(|row| !row.pieces.is_empty());
        let has_voice = self.voice.is_visible();
        self.voice.margin_edge(Edge::Top, u32::from(form == Form::Framed));
        self.hints.visible(has_hints && (form != Form::Strip || has_voice));
        let is_framed = u32::from(form == Form::Framed);
        let is_choosing = self.who.is_visible();
        let rows_of_a_choice = self.who.with(WhoAnswers::rows) + ROWS_AROUND_A_CHOICE;
        let has_room_below = !is_choosing || rows_of_a_choice <= self.rows_inside.get();
        self.gap_below.visible(has_hints && form == Form::Framed && has_room_below);
        self.who.margin_edge(Edge::Top, is_framed);
        self.goes_along.margin_edge(Edge::Top, is_framed);
        self.gap.visible(has_talk && form == Form::Framed);
        self.preview.view().margin_edge(Edge::Top, u32::from(form == Form::Framed));
        let is_apart = form == Form::Framed && !self.turns.borrow().is_empty();
        self.card.view().margin_edge(Edge::Top, u32::from(is_apart));
        let is_untouched = !has_talk && self.input.text().is_empty();
        let has_room = form == Form::Framed && self.list.with(SuggestionList::is_empty);
        self.tips.visible(is_untouched && has_room && !is_choosing && !has_voice);
    }

    fn settle_scrollbar(&self) {
        let talk = self.talk.clone();
        self.app.set_timeout(AFTER_LAYOUT, move |_| {
            talk.scrollbars(false).scrollbars(true);
        });
    }

    pub fn offer(&self, completion: Completion) {
        self.list.update(|list| list.show(completion));
    }

    pub fn offer_orders(&self, orders: Completion) {
        self.list.update(|list| list.show_orders(orders));
    }

    pub fn show_who_answers(&self, answers: String) {
        self.frame.update(|frame| frame.answers = answers);
    }

    pub fn show_hints(&self, pieces: Vec<Piece<Press>>, placeholder: &str) {
        self.hints.update(|row| row.pieces = pieces);
        self.input.placeholder(placeholder);
        self.show_gaps();
        self.share_the_rows();
    }

    pub fn show_voice(&self, pieces: Vec<Piece<Press>>) {
        let is_shown = !pieces.is_empty();
        self.voice.update(|row| row.pieces = pieces);
        if self.voice.is_visible() != is_shown {
            self.voice.visible(is_shown);
            self.show_gaps();
            self.share_the_rows();
        }
    }

    pub fn show_who_could_answer(&self, is_choosing: bool) {
        self.who.visible(is_choosing).height(self.who.with(WhoAnswers::rows) as u32);
    }

    pub fn show_what_goes_along(&self, pieces: Vec<Piece<Press>>) {
        self.goes_along.visible(!pieces.is_empty());
        self.goes_along.update(|row| row.pieces = pieces);
    }

    pub fn show_preview(&self, shown: Option<&[BeforeAndAfter]>) {
        self.preview.show_if_new(shown);
        self.show_gaps();
    }

    pub fn came_back(&self, said: &str, saids: Vec<String>) {
        self.change(said, |turn| {
            turn.came_back_with = saids;
            false
        });
    }

    pub fn tell_of_returned_requests(&self, told_of: impl Fn(&[String]) -> String) {
        let mut turns = self.turns.borrow_mut();
        let last = turns.len().saturating_sub(1);
        for (index, turn) in turns.iter_mut().enumerate().filter(|(_, turn)| !turn.came_back_with.is_empty())
        {
            let told = told_of(&turn.came_back_with);
            if turn.what_is_saved != told {
                turn.what_is_saved = told;
                turn.draw(self.look.get(), index, index == last, &self.on_press);
            }
        }
    }

    pub fn color_of_a_mention(&self) -> Color {
        self.palette.get().cool.color()
    }

    pub fn show_tips(&self, tips: &[&str], chosen: Option<usize>) {
        let palette = self.palette.get();
        self.tips.clear();
        self.tips.add(&Text::new(&self.app, "Try").fg(palette.muted.color()));
        for (index, tip) in tips.iter().enumerate() {
            let is_chosen = chosen == Some(index);
            let (mark, ink) = if is_chosen { ("› ", palette.bright) } else { ("  ", palette.text) };
            let spans: Vec<Span<'_>> = vec![mark.fg(palette.accent.color()).bold(), (*tip).fg(ink.color())];
            let line = Text::new(&self.app, spans).truncate(true).wrap(WrapMode::None);
            let on_press = self.on_press.clone();
            line.on_mouse(move |_, event| {
                if event.kind == MouseEventKind::Down(MouseButton::Left) {
                    on_press.press(Press::Try(index));
                }
            });
            self.tips.add(&line);
        }
    }

    pub fn show_waiting(&self, waiting: &[(String, String)]) {
        *self.waits.borrow_mut() = waiting.to_vec();
        self.draw_waiting();
        self.share_the_rows();
    }

    fn rows_of_the_line(&self) -> i32 {
        let wide = (self.look.get().width - LONGEST_GAP_AT_THE_END).max(1);
        let rows: i32 =
            self.input.text().split('\n').map(|line| line.chars().count() as i32 / wide + 1).sum();
        rows.min(MOST_INPUT_ROWS as i32)
    }

    fn share_the_rows(&self) {
        let has_hints = self.hints.with(|row| !row.pieces.is_empty());
        let rows_of_hints = if has_hints { ROWS_OF_HINTS } else { 0 };
        let rows_of_hints = rows_of_hints + if self.voice.is_visible() { ROWS_OF_THE_VOICE } else { 0 };
        let room = self.rows_inside.get() - self.rows_of_the_line() - ROWS_AROUND_A_PREVIEW - rows_of_hints;
        let waiting = self.waits.borrow().len() as i32;
        let is_folded = waiting > 1 && waiting + 1 > room / 2;
        if self.is_waiting_folded.replace(is_folded) != is_folded {
            self.draw_waiting();
        }
        let rows_of_waiting = match waiting {
            0 => 0,
            _ if is_folded => 2,
            waiting => waiting + 1,
        };
        self.preview.fit(self.look.get().width, room - rows_of_waiting);
    }

    fn draw_waiting(&self) {
        let palette = self.palette.get();
        let waiting = self.waits.borrow();
        self.waiting.clear();
        self.waiting.visible(!waiting.is_empty());
        if self.is_waiting_folded.get() {
            let told = Text::new(&self.app, format!("{} wait", waiting.len())).height(1).shrink(0.0);
            self.waiting.add(&told.fg(palette.muted.color()));
            return;
        }
        for (said, words) in &*waiting {
            let row = View::new(&self.app).row().height(1).shrink(0.0);
            let words = Text::new(&self.app, format!("› {words}")).truncate(true).wrap(WrapMode::None);
            let after = Text::new(&self.app, "  waits  ×").fg(palette.accent.color()).shrink(0.0);
            row.child(&words.fg(palette.muted.color()).shrink(1.0)).child(&after);
            let (on_press, said) = (self.on_press.clone(), said.clone());
            row.on_mouse(move |_, event| {
                if event.kind == MouseEventKind::Down(MouseButton::Left) {
                    on_press.press(Press::TakeFromTheQueue(said.clone()));
                }
            });
            self.waiting.add(&row);
        }
    }

    pub fn show_card(&self, changes: Option<&[BeforeAndAfter]>) {
        self.card.show(changes);
        self.look.set(Look { is_asking: changes.is_some(), ..self.look.get() });
        self.draw_all();
        self.show_gaps();
        self.settle_scrollbar();
    }

    pub fn scroll(&self, action: ScrollAction) {
        if self.card.is_shown() {
            self.card.scroll(action);
        } else if action != ScrollAction::PageUp || !self.open_what_is_folded(None) {
            self.talk.perform(action);
        }
    }

    pub fn open_by_a_wheel(&self) -> bool {
        self.open_what_is_folded(Some(sight::ROWS_OF_ONE_STEP))
    }

    pub fn listen_to_the_wheel(&self, turned_up: impl Fn() -> bool + 'static) {
        self.talk.on_mouse(move |cx, event| {
            if event.kind == MouseEventKind::ScrollUp && turned_up() {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
    }

    fn open_what_is_folded(&self, rows: Option<f64>) -> bool {
        if !self.sight.has_folded() || self.look.get().is_strip {
            return false;
        }
        let step_up = self.sight.step_above_what_opens(&self.app, rows);
        self.turns.borrow_mut().iter_mut().for_each(|turn| turn.is_open_to_read = true);
        self.draw_all();
        step_up();
        true
    }

    pub fn show_the_newest(&self) {
        self.turns.borrow_mut().iter_mut().for_each(|turn| turn.is_open_to_read = false);
        self.draw_all();
        self.talk.scroll_to_bottom();
    }

    pub fn clear(&self) {
        self.turns.borrow_mut().clear();
        self.stack.clear();
        self.talk.height(0);
        self.show_earlier();
        self.show_gaps();
    }

    pub fn begin(&self, said: &str, you: &str) {
        let turn = Turn::new(&self.app, self.palette.get(), &self.on_press, (said, you));
        self.stack.add(&turn.view);
        self.turns.borrow_mut().push(turn);
        self.show_the_newest();
        self.show_gaps();
    }

    pub fn has_turns(&self) -> bool {
        !self.turns.borrow().is_empty()
    }

    pub fn has_turn(&self, said: &str) -> bool {
        self.turns.borrow().iter().any(|turn| turn.said == said)
    }

    fn change(&self, said: &str, change: impl FnOnce(&mut Turn) -> bool) {
        let mut turns = self.turns.borrow_mut();
        let last = turns.len().saturating_sub(1);
        if let Some((index, turn)) = turns.iter_mut().enumerate().rfind(|(_, turn)| turn.said == said)
            && change(turn)
        {
            turn.draw(self.look.get(), index, index == last, &self.on_press);
        }
    }

    pub fn set_to_work(&self, said: &str) {
        self.change(said, |turn| {
            turn.begin(self.app.now());
            true
        });
    }

    pub fn look_at(&self, said: &str, what: &str) {
        self.change(said, |turn| {
            turn.look_at(what);
            turn.shows_steps
        });
    }

    pub fn hear(&self, said: &str, chunk: &str) {
        self.change(said, |turn| turn.hear(chunk));
    }

    pub fn save(&self, said: &str, changes: &[BeforeAndAfter]) {
        self.change(said, |turn| {
            turn.save(changes);
            true
        });
    }

    pub fn correct(&self, said: &str, words: &str) {
        self.change(said, |turn| {
            turn.corrections.push(words.to_owned());
            true
        });
    }

    pub fn finish(&self, said: &str) {
        self.change(said, |turn| {
            turn.forget_it_goes_on();
            turn.finish(self.app.now());
            true
        });
    }

    pub fn take_back(&self, said: &str, undone: Undone, told: &str) {
        self.change(said, |turn| {
            (turn.undone, turn.undo_told) = (undone, Some(told.to_owned()));
            true
        });
    }

    pub fn tell(&self, text: &str, tone: Tone) {
        let wanted = {
            let turns = self.turns.borrow();
            let at_work = turns.iter().rfind(|turn| turn.is_at_work());
            at_work.or(turns.last()).map(|turn| turn.said.clone())
        };
        let said = wanted.unwrap_or_else(|| {
            self.begin("", "");
            String::new()
        });
        self.tell_of(&said, text, tone);
    }

    pub fn decline(&self, said: &str, changes: &[BeforeAndAfter]) {
        self.change(said, |turn| {
            turn.decline(changes);
            true
        });
    }

    pub fn fail_to_save(&self, said: &str, told: &str) {
        self.change(said, |turn| {
            turn.fail_to_save(told);
            true
        });
    }

    pub fn tell_it_stopped(&self, said: Option<&str>) {
        let last = self.turns.borrow().last().map(|turn| turn.said.clone());
        if let Some(said) = said.map(str::to_owned).or(last) {
            self.change(&said, |turn| {
                turn.stop();
                true
            });
        }
    }

    pub fn tell_of(&self, said: &str, text: &str, tone: Tone) {
        self.change(said, |turn| {
            turn.facts.push((text.to_owned(), tone));
            true
        });
    }

    pub fn show_work(&self, said: &str, spinner: &str, does: &str) {
        let now = self.app.now();
        self.change(said, |turn| {
            turn.show_work(self.palette.get(), (spinner, does), now);
            let is_long = turn.is_long_at_work(now);
            if is_long { turn.tell_it_goes_on() } else { false }
        });
    }

    pub fn unfold(&self, index: usize) {
        self.change_at(index, |turn| turn.turn_over());
    }

    pub fn show_steps(&self, index: usize) {
        self.change_at(index, |turn| turn.shows_steps = !turn.shows_steps);
    }

    pub fn show_last_steps(&self) {
        let last = self.turns.borrow().len().saturating_sub(1);
        self.show_steps(last);
    }

    fn change_at(&self, index: usize, change: impl FnOnce(&mut Turn)) {
        let mut turns = self.turns.borrow_mut();
        let last = turns.len().saturating_sub(1);
        if let Some(turn) = turns.get_mut(index) {
            change(turn);
            turn.draw(self.look.get(), index, index == last, &self.on_press);
        }
        drop(turns);
        self.show_earlier();
    }

    fn show_earlier(&self) {
        let Look { width, is_strip, is_asking, .. } = self.look.get();
        let turns = self.turns.borrow();
        let before_the_last = &turns[..turns.len().saturating_sub(1)];
        let has_folded = !is_strip && before_the_last.iter().any(|turn| turn.is_cut_within(width));
        self.sight.is_now(has_folded, is_asking);
    }

    fn draw_all(&self) {
        let turns = self.turns.borrow();
        for (index, turn) in turns.iter().enumerate() {
            turn.draw(self.look.get(), index, index + 1 == turns.len(), &self.on_press);
        }
        drop(turns);
        self.show_earlier();
    }

    pub fn apply_palette(&self, palette: Palette) {
        let palette = on_the_window(palette);
        self.palette.set(palette);
        self.look.set(Look { palette, ..self.look.get() });
        self.color();
        self.draw_all();
    }

    fn color(&self) {
        let palette = self.palette.get();
        self.frame.update(|frame| frame.palette = palette);
        self.hints.update(|row| row.palette = palette);
        self.voice.update(|row| row.palette = palette);
        self.goes_along.update(|row| row.palette = palette);
        self.who.update(|who| who.palette = palette);
        self.preview.apply_palette(palette);
        self.prompt.fg(palette.accent.color());
        self.input
            .colors(palette.bright.color(), Color::TRANSPARENT)
            .focused_colors(palette.bright.color(), Color::TRANSPARENT)
            .placeholder_color(palette.muted.color())
            .cursor_color(palette.accent.color());
        self.list.update(|list| list.palette = palette);
        self.card.apply_palette(palette);
        self.talk.scrollbar_colors(palette.faint.color(), palette.raised.color());
    }
}
