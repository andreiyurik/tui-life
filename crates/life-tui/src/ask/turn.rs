use super::{Look, OnPress, Press, pressing};
use crate::change_rows::{Stands, card, rows_of};
use crate::key_row::{How, KeyRow, Piece, key, told};
use crate::theme::{Palette, Rgb};
use life_core::text::shortened;
use life_tools::before_and_after::{BeforeAndAfter, Length, told_as_declined, told_as_declined_within};
use opentui::prelude::*;
use opentui::widget::MarkdownColors;
use std::cell::RefCell;
use std::time::{Duration, Instant};

const INDENT: u32 = 2;
const LETTERS_OF_A_SUMMARY: usize = 200;
const LEAST_BETWEEN_STEPS: Duration = Duration::from_millis(400);
const LONG_WORK: Duration = Duration::from_secs(20);
const IT_GOES_ON: &str = "Still working. You can close, it goes on";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Quiet,
    Good,
    Problem,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Undone {
    #[default]
    No,
    Partly,
    Wholly,
}

const MORE: &str = "  ▸ more ";
const STOPPED: &str = "Stopped";
const STOPPED_HALFWAY: &str = "Stopped. What is saved already stays, and you can undo it";

enum NotSaved {
    Declined(Vec<BeforeAndAfter>),
    Failed(String),
}

pub(super) struct Turn {
    app: App,
    pub view: View,
    pub said: String,
    pub you: String,
    pub corrections: Vec<String>,
    pub steps: Vec<String>,
    pub saved: Vec<BeforeAndAfter>,
    pub facts: Vec<(String, Tone)>,
    not_saved: Vec<NotSaved>,
    is_stopped: bool,
    pub came_back_with: Vec<String>,
    pub what_is_saved: String,
    pub undone: Undone,
    pub undo_told: Option<String>,
    is_unfolded: bool,
    pub is_open_to_read: bool,
    pub shows_steps: bool,
    began: Option<Instant>,
    took: Option<Duration>,
    answer: Option<Markdown>,
    heard: String,
    begins_a_paragraph: bool,
    live: Custom<KeyRow<Press>>,
    step_shown: RefCell<(String, Option<Instant>)>,
}

impl Turn {
    pub fn new(app: &App, palette: Palette, on_press: &OnPress, (said, you): (&str, &str)) -> Self {
        let live =
            Custom::new(app, KeyRow::new(palette)).height(1).shrink(0.0).margin_edge(Edge::Left, INDENT);
        pressing(&live, on_press);
        Self {
            app: app.clone(),
            view: View::new(app).column().shrink(0.0),
            said: said.to_owned(),
            you: you.to_owned(),
            corrections: Vec::new(),
            steps: Vec::new(),
            saved: Vec::new(),
            facts: Vec::new(),
            not_saved: Vec::new(),
            is_stopped: false,
            came_back_with: Vec::new(),
            what_is_saved: String::new(),
            undone: Undone::No,
            undo_told: None,
            is_unfolded: false,
            is_open_to_read: false,
            shows_steps: false,
            began: None,
            took: None,
            answer: None,
            heard: String::new(),
            begins_a_paragraph: false,
            live,
            step_shown: RefCell::default(),
        }
    }

    pub fn begin(&mut self, now: Instant) {
        self.began = Some(now);
    }

    pub fn is_at_work(&self) -> bool {
        self.began.is_some() && self.took.is_none()
    }

    pub fn finish(&mut self, now: Instant) {
        if let Some(began) = self.began.filter(|_| self.took.is_none()) {
            self.took = Some(now.duration_since(began));
        }
        if let Some(answer) = &self.answer {
            answer.streaming(false);
        }
    }

    pub fn look_at(&mut self, what: &str) {
        self.begins_a_paragraph = true;
        if !self.steps.iter().any(|seen| seen == what) {
            self.steps.push(what.to_owned());
        }
    }

    pub fn save(&mut self, changes: &[BeforeAndAfter]) {
        self.begins_a_paragraph = true;
        self.saved.extend_from_slice(changes);
    }

    pub fn decline(&mut self, changes: &[BeforeAndAfter]) {
        self.not_saved.push(NotSaved::Declined(changes.to_vec()));
        self.facts.push((told_as_declined(changes), Tone::Quiet));
    }

    pub fn fail_to_save(&mut self, told: &str) {
        self.not_saved.push(NotSaved::Failed(told.to_owned()));
        self.facts.push((told.to_owned(), Tone::Problem));
    }

    pub fn stop(&mut self) {
        self.is_stopped = true;
        let stays = !self.saved.is_empty() && self.undone != Undone::Wholly;
        let told = if stays { STOPPED_HALFWAY } else { STOPPED };
        self.facts.push((told.to_owned(), Tone::Quiet));
    }

    pub fn hear(&mut self, chunk: &str) -> bool {
        let begins = self.begins_a_paragraph || self.heard.is_empty();
        let chunk = if begins { chunk.trim_start() } else { chunk };
        if chunk.is_empty() {
            return false;
        }
        let gap = if begins && !self.heard.is_empty() { "\n\n" } else { "" };
        self.begins_a_paragraph = false;
        let is_new = self.answer.is_none();
        let answer = self.answer.get_or_insert_with(|| {
            Markdown::new(&self.app).streaming(true).padding_edge(Edge::Left, INDENT).shrink(0.0)
        });
        answer.append(&format!("{gap}{chunk}"));
        self.heard.push_str(gap);
        self.heard.push_str(chunk);
        is_new
    }

    pub fn is_long_at_work(&self, now: Instant) -> bool {
        self.is_at_work() && self.began.is_some_and(|began| now.duration_since(began) >= LONG_WORK)
    }

    pub fn show_work(&self, palette: Palette, (spinner, does): (&str, &str), now: Instant) {
        let mut shown = self.step_shown.borrow_mut();
        let wanted = match self.steps.last().filter(|_| self.begins_a_paragraph) {
            Some(step) => format!("looked at {step}"),
            None => does.to_owned(),
        };
        let may_change = shown.1.is_none_or(|since| now.duration_since(since) >= LEAST_BETWEEN_STEPS);
        if shown.0 != wanted && may_change {
            *shown = (wanted, Some(now));
        }
        let mut pieces = vec![told(format!("{spinner} "), How::Key), told(shown.0.clone(), How::Told)];
        pieces.push(told("   ", How::Quiet));
        pieces.extend(key("Ctrl+C", "stop", Press::Stop));
        self.live.update(|row| (row.palette, row.pieces) = (palette, pieces));
    }

    fn summary_within(&self, width: i32) -> (String, bool) {
        let in_full = self.summary(None);
        if !self.tells_more_than(&in_full, width) {
            return (in_full, false);
        }
        let room = usize::try_from(width - INDENT as i32).unwrap_or_default();
        let room = room.saturating_sub(MORE.chars().count());
        let least = self.summary(Some(0)).chars().count();
        let (mut fitting, mut too_much) = (0, room + 1);
        while least < room && too_much - fitting > 1 {
            let middle = usize::midpoint(fitting, too_much);
            if self.summary(Some(middle)).chars().count() <= room {
                fitting = middle;
            } else {
                too_much = middle;
            }
        }
        (self.summary(Some(fitting)), true)
    }

    fn summary(&self, room_of_each: Option<usize>) -> String {
        let first_line = || {
            let words = self.heard.lines().chain(self.facts.iter().flat_map(|(text, _)| text.lines()));
            let words = words.map(without_marks);
            words.into_iter().find(|line| !line.is_empty()).map(|line| shortened(&line, LETTERS_OF_A_SUMMARY))
        };
        let saved = match (self.undone, self.saved.len()) {
            (Undone::Wholly, _) => Some("× taken back".to_owned()),
            (_, 0) => None,
            (_, 1) => Some("✓ one change".to_owned()),
            (_, count) => Some(format!("✓ {count} changes")),
        };
        let stopped = self.is_stopped.then(|| STOPPED.to_owned());
        let not_saved = self.not_saved.iter().map(|one| match (one, room_of_each) {
            (NotSaved::Failed(told), _) => told.clone(),
            (NotSaved::Declined(changes), None) => told_as_declined(changes),
            (NotSaved::Declined(changes), Some(room)) => told_as_declined_within(changes, room),
        });
        let of_life: Vec<String> = not_saved.chain(saved).chain(stopped).collect();
        if of_life.is_empty() { first_line().unwrap_or_default() } else { of_life.join("   ") }
    }

    pub fn turn_over(&mut self) {
        let is_open = self.is_unfolded || self.is_open_to_read;
        (self.is_unfolded, self.is_open_to_read) = (!is_open, false);
    }

    fn is_short(&self, is_strip: bool) -> bool {
        let is_open = self.is_unfolded || (self.is_open_to_read && !is_strip);
        !is_open && !self.is_at_work()
    }

    pub fn is_cut_within(&self, width: i32) -> bool {
        self.is_short(false) && self.summary_within(width).1
    }

    fn tells_more_than(&self, summary: &str, width: i32) -> bool {
        let heard = without_marks(&self.heard);
        let is_heard_in_full = heard.is_empty() || heard == summary;
        let is_told_in_full = self.saved.is_empty()
            && self.corrections.is_empty()
            && self.what_is_saved.is_empty()
            && self.undo_told.is_none()
            && self.facts.iter().all(|(text, _)| summary.contains(text.as_str()));
        let room = usize::try_from(width - INDENT as i32).unwrap_or_default();
        !is_heard_in_full || !is_told_in_full || summary.chars().count() > room
    }

    pub fn draw(&self, look: Look, index: usize, is_last: bool, on_press: &OnPress) {
        self.view.clear();
        let palette = look.palette;
        let is_short = !is_last && self.is_short(look.is_strip);
        let show = |piece: &dyn Fn() -> View| self.view.add(&piece());
        let row_of_keys = |pieces: Vec<Piece<Press>>| {
            let row = Custom::new(&self.app, KeyRow::new(palette)).height(1).shrink(0.0);
            row.update(|row| row.pieces = pieces);
            pressing(&row, on_press);
            row.margin_edge(Edge::Left, INDENT)
        };
        let you_ink = if is_last { palette.text } else { palette.muted };
        let you = || self.line(("› ", palette.accent), (&self.you, you_ink));
        if !look.is_strip && !self.you.is_empty() {
            let line = you();
            if !is_last {
                press_on(&line, on_press, Press::Unfold(index));
            }
            self.view.add(&line);
        }
        if is_short {
            let (summary, tells_more) = self.summary_within(look.width);
            let line = self.line(("  ", palette.muted), (&summary, palette.muted));
            if tells_more {
                line.add(&Text::new(&self.app, MORE).fg(palette.accent.color()).shrink(0.0));
            }
            press_on(&line, on_press, Press::Unfold(index));
            self.view.visible(!look.is_strip).add(&line.height(1));
            return;
        }
        self.view.visible(true);
        let is_working = self.is_at_work();
        if !self.steps.is_empty() && !is_working && !look.is_strip {
            let (mark, things) = (if self.shows_steps { "▾" } else { "▸" }, self.steps.len());
            let things = if things == 1 { "one thing".to_owned() } else { format!("{things} things") };
            let seconds = self.took.unwrap_or_default().as_secs_f32().round();
            let took = if seconds < 1.0 { String::new() } else { format!(", {seconds} s") };
            let pieces = vec![
                Piece { text: format!("{mark} "), how: How::Key, press: Some(Press::Steps(index)) },
                Piece {
                    text: format!("looked at {things}{took}"),
                    how: How::Quiet,
                    press: Some(Press::Steps(index)),
                },
            ];
            self.view.add(&row_of_keys(pieces));
        }
        if self.shows_steps && !look.is_strip {
            for step in &self.steps {
                show(&|| self.line(("    ", palette.muted), (step, palette.muted)));
            }
        }
        if !self.saved.is_empty() && !look.is_strip {
            let stands = if self.undone == Undone::Wholly { Stands::TakenBack } else { Stands::Saved };
            let tone = if self.undone == Undone::Wholly { palette.muted } else { palette.good };
            let card = card(&self.app, palette).border_color(tone.color()).margin_edge(Edge::Top, 1);
            let length = if self.shows_steps { Length::Whole } else { Length::Short };
            for change in &self.saved {
                card.add(&rows_of(&self.app, palette, (change, stands), length, look.width - 1));
            }
            self.view.add(&card);
        }
        for correction in self.corrections.iter().filter(|_| !look.is_strip) {
            show(&|| self.line(("› ", palette.accent), (correction, palette.text)).margin_edge(Edge::Top, 1));
        }
        if let Some(answer) = &self.answer {
            answer.colors(colors_of(palette)).margin_edge(Edge::Top, u32::from(!look.is_strip));
            self.view.add(answer);
        }
        for (index, (text, tone)) in self.facts.iter().enumerate() {
            let ink = match tone {
                Tone::Quiet => palette.muted,
                Tone::Good => palette.good,
                Tone::Problem => palette.warn,
            };
            let gap = u32::from(index == 0 && !look.is_strip && !self.you.is_empty());
            show(&|| self.line(("  ", ink), (text, ink)).margin_edge(Edge::Top, gap));
        }
        if !self.what_is_saved.is_empty() {
            show(&|| self.line(("  ", palette.warn), (&self.what_is_saved, palette.warn)));
        }
        if let Some(told) = &self.undo_told {
            show(&|| self.line(("  ", palette.muted), (told, palette.text)).margin_edge(Edge::Top, 1));
        }
        if is_working && !look.is_asking {
            self.view.add(&self.live);
        }
        if !is_working && !look.is_strip && !self.saved.is_empty() {
            let pieces = match self.undone {
                Undone::No if self.saved.len() == 1 => key("Ctrl+Z", "takes it back", Press::Undo),
                Undone::No => key("Ctrl+Z", "takes all of it back", Press::Undo),
                _ => key("Ctrl+Y", "does it again", Press::Redo),
            };
            if is_last {
                self.view.add(&row_of_keys(pieces.to_vec()).margin_edge(Edge::Top, 1));
            }
        }
    }

    pub fn tell_it_goes_on(&mut self) -> bool {
        let is_told = self.facts.iter().any(|(text, _)| text == IT_GOES_ON);
        if !is_told {
            self.facts.push((IT_GOES_ON.to_owned(), Tone::Quiet));
        }
        !is_told
    }

    pub fn forget_it_goes_on(&mut self) {
        self.facts.retain(|(text, _)| text != IT_GOES_ON);
    }

    fn line(&self, (mark, mark_ink): (&str, Rgb), (text, ink): (&str, Rgb)) -> View {
        let mark = Text::new(&self.app, mark).fg(mark_ink.color()).shrink(0.0);
        let text = Text::new(&self.app, text).fg(ink.color()).grow(1.0).basis(0);
        View::new(&self.app).row().shrink(0.0).child(&mark).child(&text)
    }
}

fn without_marks(text: &str) -> String {
    text.trim_matches(|letter: char| letter.is_whitespace() || "#*->`_".contains(letter))
        .replace(['*', '`'], "")
}

fn press_on(view: &View, on_press: &OnPress, press: Press) {
    let on_press = on_press.clone();
    view.on_mouse(move |_, event| {
        if event.kind == MouseEventKind::Down(MouseButton::Left) {
            on_press.press(press.clone());
        }
    });
}

fn colors_of(palette: Palette) -> MarkdownColors {
    MarkdownColors {
        text: palette.bright.color(),
        heading: palette.bright.color(),
        emphasis: palette.bright.color(),
        code: palette.cool.color(),
        code_bg: Color::TRANSPARENT,
        link: palette.cool.color(),
        quote: palette.muted.color(),
        marker: palette.accent.color(),
        rule: palette.faint.color(),
    }
}
