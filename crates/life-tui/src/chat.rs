use crate::suggestions::SuggestionList;
use crate::theme::Palette;
use life_core::complete::Completion;
use life_tools::before_and_after::{BeforeAndAfter, Does, answers_to, question_about};
use opentui::prelude::*;
use opentui::widget::MarkdownColors;
use std::cell::{Cell, RefCell};
use std::time::Duration;

const NARROWEST: i32 = 46;
const WIDEST: i32 = 68;
const SHARE_OF_THE_WINDOW: i32 = 36;
const LEAST_WINDOW_FOR_BOTH: i32 = 100;
const PADDING: u32 = 2;
const AFTER_LAYOUT: Duration = Duration::from_millis(40);
const GAP_BEFORE_SCROLLBAR: u32 = 1;
const MOST_INPUT_ROWS: u32 = 6;
const LEAST_TALK_ROWS: i32 = 3;
const INTRO: &str = "Ask about your data, or say what to change:\n\n  What should I focus on today?\n  How much did I spend on food?\n  Move this to Friday\n\nIt sees the line you have selected and remembers the last things you said here. /new forgets them.";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Quiet,
    Good,
    Problem,
}

enum Piece {
    Mine { mark: Text, text: Text },
    Theirs(Markdown),
    Looked { shown: Text, at: Vec<String> },
    Fact { shown: Text, tone: Tone },
}

struct CardLine {
    text: Text,
    deletes: bool,
}

impl CardLine {
    fn color(&self, palette: Palette) {
        self.text.fg(if self.deletes { palette.warn } else { palette.bright }.color());
    }
}

pub struct ChatPanel {
    app: App,
    palette: Cell<Palette>,
    pub panel: View,
    name: Text,
    model: Text,
    status: Text,
    talk: ScrollBox,
    intro: Text,
    card: View,
    card_title: Text,
    card_changes: ScrollBox,
    card_stack: View,
    card_lines: RefCell<Vec<CardLine>>,
    card_keys: Text,
    pub list: Custom<SuggestionList>,
    prompt: Text,
    pub input: Textarea,
    hint: Text,
    pieces: RefCell<Vec<Piece>>,
}

pub fn width_in(window: i32) -> i32 {
    if window < LEAST_WINDOW_FOR_BOTH {
        window
    } else {
        (window * SHARE_OF_THE_WINDOW / 100).clamp(NARROWEST, WIDEST)
    }
}

impl ChatPanel {
    pub fn new(app: &App, palette: Palette) -> Self {
        let one_line = |text: &str| Text::new(app, text).wrap(WrapMode::None).truncate(true);
        let chat = Self {
            app: app.clone(),
            palette: Cell::new(palette),
            panel: View::new(app).absolute().column().padding_x(PADDING).padding_y(1).visible(false),
            name: Text::new(app, "").bold().shrink(0.0),
            model: one_line("").grow(1.0).basis(0),
            status: Text::new(app, "").shrink(0.0),
            talk: ScrollBox::new(app)
                .grow(1.0)
                .basis(0)
                .min_height(0)
                .sticky(true)
                .content_gap(1)
                .focusable(false),
            intro: Text::new(app, INTRO),
            card: View::new(app).column().shrink(0.0).padding_x(2).padding_y(1).visible(false),
            card_title: Text::new(app, "").bold(),
            card_changes: ScrollBox::new(app).focusable(false).height(1),
            card_stack: View::new(app).column().shrink(0.0),
            card_lines: RefCell::default(),
            card_keys: Text::new(app, "").margin_edge(Edge::Top, 1),
            list: Custom::new(app, SuggestionList::new(palette)).shrink(0.0).visible(false),
            prompt: Text::new(app, "› ").bold(),
            input: Textarea::new(app).grow(1.0).basis(0).max_height(MOST_INPUT_ROWS).scroll_margin(0.0),
            hint: one_line(""),
            pieces: RefCell::default(),
        };
        let header = View::new(app).row().height(1).shrink(0.0).gap(1);
        header.child(&chat.name).child(&chat.model).child(&chat.status);
        let changes = chat.card_changes.clone();
        chat.card_stack.on_resize(move |_, stack| {
            changes.height(stack.height.max(1.0) as u32);
        });
        chat.card_changes.add(&chat.card_stack);
        chat.card.child(&chat.card_title).child(&chat.card_changes).child(&chat.card_keys);
        let line = View::new(app).row().shrink(0.0).child(&chat.prompt).child(&chat.input);
        let gap = || Text::new(app, " ").shrink(0.0);
        chat.talk.add(&chat.intro);
        chat.panel
            .child(&header)
            .child(&gap())
            .child(&chat.talk)
            .child(&chat.card)
            .child(&gap())
            .child(&chat.list)
            .child(&line)
            .child(&chat.hint);
        chat.apply_palette(palette);
        chat
    }

    pub fn place(&self, window: (i32, i32)) {
        let (across, down) = window;
        let width = width_in(across).max(1);
        self.panel
            .width(width as u32)
            .height(down.max(1) as u32)
            .position(Edge::Left, (across - width).max(0) as u32)
            .position(Edge::Top, 0);
        self.card_changes.max_height((down / 3).max(2) as u32);
        let rows = self.list.with(|list| list.height_within(down - 8 - LEAST_TALK_ROWS));
        if self.list.is_visible() != (rows > 0) {
            self.settle_scrollbar();
        }
        self.list.visible(rows > 0).height(rows as u32);
    }

    pub fn offer(&self, completion: Completion) {
        self.list.update(|list| list.show(completion));
    }

    pub fn show_agent(&self, name: &str, model: &str) {
        self.name.set_text(name);
        self.model.set_text(model);
    }

    pub fn show_status(&self, text: &str, is_waiting: bool) {
        let palette = self.palette.get();
        self.status.set_text(text);
        self.status.fg(if is_waiting { palette.warn } else { palette.muted }.color());
    }

    pub fn show_hint(&self, text: &str) {
        self.hint.set_text(text);
    }

    pub fn show_focus(&self, has_focus: bool) {
        let palette = self.palette.get();
        self.prompt.fg(if has_focus { palette.accent } else { palette.faint }.color());
    }

    pub fn show_card(&self, changes: Option<&[BeforeAndAfter]>) {
        let mut lines = self.card_lines.borrow_mut();
        for line in lines.drain(..) {
            line.text.detach();
        }
        self.card.visible(changes.is_some());
        self.settle_scrollbar();
        let Some(changes) = changes else { return };
        self.card_title.set_text(question_about(changes));
        self.card_keys.set_text(answers_to(changes));
        for change in changes {
            for text in change.in_lines() {
                let line =
                    CardLine { text: Text::new(&self.app, text), deletes: change.does == Does::Deletes };
                line.color(self.palette.get());
                self.card_stack.add(&line.text);
                lines.push(line);
            }
        }
        self.card_changes.scroll_to(0.0, 0.0);
    }

    fn settle_scrollbar(&self) {
        let talk = self.talk.clone();
        self.app.set_timeout(AFTER_LAYOUT, move |_| {
            talk.scrollbars(false).scrollbars(true);
        });
    }

    pub fn scroll(&self, action: ScrollAction) {
        let target = if self.card.is_visible() { &self.card_changes } else { &self.talk };
        target.perform(action);
    }

    pub fn clear(&self) {
        for piece in self.pieces.borrow_mut().drain(..) {
            match piece {
                Piece::Mine { mark, .. } => {
                    if let Some(row) = mark.parent() {
                        row.detach();
                    }
                }
                Piece::Theirs(text) => text.detach(),
                Piece::Looked { shown, .. } | Piece::Fact { shown, .. } => shown.detach(),
            }
        }
        self.intro.visible(true);
    }

    pub fn add_mine(&self, text: &str) {
        self.end_theirs();
        let mark = Text::new(&self.app, "› ").bold().shrink(0.0);
        let text = Text::new(&self.app, text).grow(1.0).basis(0);
        self.show(&View::new(&self.app).row().child(&mark).child(&text));
        self.push(Piece::Mine { mark, text });
        self.talk.scroll_to_bottom();
    }

    pub fn append_theirs(&self, chunk: &str) {
        if let Some(Piece::Theirs(text)) = self.pieces.borrow().last() {
            text.append(chunk);
            return;
        }
        let chunk = chunk.trim_start();
        if chunk.is_empty() {
            return;
        }
        let text = Markdown::new(&self.app).streaming(true);
        text.append(chunk);
        self.show(&text);
        self.push(Piece::Theirs(text));
    }

    pub fn end_theirs(&self) {
        if let Some(Piece::Theirs(text)) = self.pieces.borrow().last() {
            text.streaming(false);
        }
    }

    pub fn add_looked(&self, what: &str) {
        self.end_theirs();
        if let Some(Piece::Looked { shown, at }) = self.pieces.borrow_mut().last_mut() {
            if !at.iter().any(|seen| seen == what) {
                at.push(what.to_owned());
            }
            shown.set_text(looked(at));
            return;
        }
        let at = vec![what.to_owned()];
        let shown = Text::new(&self.app, looked(&at));
        self.show(&shown);
        self.push(Piece::Looked { shown, at });
    }

    pub fn add_fact(&self, text: &str, tone: Tone) {
        self.end_theirs();
        let shown = Text::new(&self.app, text);
        self.show(&shown);
        self.push(Piece::Fact { shown, tone });
    }

    fn show(&self, piece: &impl Widget) {
        piece.margin_edge(Edge::Right, GAP_BEFORE_SCROLLBAR);
        self.talk.add(piece);
    }

    fn push(&self, piece: Piece) {
        color(&piece, self.palette.get());
        self.intro.visible(false);
        self.pieces.borrow_mut().push(piece);
    }

    pub fn apply_palette(&self, palette: Palette) {
        self.palette.set(palette);
        let raised = palette.raised.color();
        self.panel.bg(raised);
        self.name.fg(palette.accent.color());
        self.model.fg(palette.muted.color());
        self.status.fg(palette.muted.color());
        self.intro.fg(palette.muted.color());
        self.card.bg(palette.selection.color());
        self.card_title.fg(palette.accent.color());
        self.card_keys.fg(palette.text.color());
        self.hint.fg(palette.muted.color());
        self.prompt.fg(palette.accent.color());
        self.input
            .colors(palette.text.color(), Color::TRANSPARENT)
            .focused_colors(palette.bright.color(), Color::TRANSPARENT)
            .cursor_color(palette.accent.color());
        self.list.update(|list| list.palette = palette);
        self.talk.scrollbar_colors(palette.faint.color(), raised);
        self.card_changes.scrollbar_colors(palette.muted.color(), palette.selection.color());
        for line in self.card_lines.borrow().iter() {
            line.color(palette);
        }
        for piece in self.pieces.borrow().iter() {
            color(piece, palette);
        }
    }
}

fn looked(at: &[String]) -> String {
    format!("looked at {}", at.join(", "))
}

fn color(piece: &Piece, palette: Palette) {
    match piece {
        Piece::Mine { mark, text } => {
            mark.fg(palette.accent.color());
            text.fg(palette.bright.color());
        }
        Piece::Theirs(text) => {
            text.colors(MarkdownColors {
                text: palette.text.color(),
                heading: palette.bright.color(),
                emphasis: palette.bright.color(),
                code: palette.cool.color(),
                code_bg: Color::TRANSPARENT,
                link: palette.cool.color(),
                quote: palette.muted.color(),
                marker: palette.accent.color(),
                rule: palette.faint.color(),
            });
        }
        Piece::Looked { shown, .. } => {
            shown.fg(palette.muted.color());
        }
        Piece::Fact { shown, tone } => {
            let ink = match tone {
                Tone::Quiet => palette.muted,
                Tone::Good => palette.good,
                Tone::Problem => palette.warn,
            };
            shown.fg(ink.color());
        }
    }
}
