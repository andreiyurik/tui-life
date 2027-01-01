use super::back::{HOW_TO_LEAVE, HOW_TO_OPEN, turn_by};
use super::{CAPTURE_PROMPT, CapturePanel, Typing, Ui, is_the_one_thing, rows_of};
use crate::bookcase::Thought;
use crate::canvas::Area;
use crate::screen::Cover;
use crate::suggestions::SuggestionList;
use crate::typing_window::{MOST_ROWS_READ, Outcome, PADDING, Press, Reading, Rows, Tone, Understood};
use jiff::civil::Date;
use life_core::capture::{Capture, CaptureKind, is_a_body_word, recipe_for};
use life_core::series::days_between;
use life_core::text::with_capital;
use opentui::prelude::*;
use std::time::Duration;

const MOST_WIDTH: i32 = 96;
const PLAIN_WIDTH: i32 = 76;
const LEAST_FRAMED: (i32, i32) = (60, 17);
const ROOMY_FROM: i32 = 30;
const LEAST_BESIDE: i32 = 50;
const ROWS_AT_THE_BOTTOM: i32 = 2;
const ROWS_FOR_SUGGESTIONS: i32 = 7;
const LEAST_SUGGESTIONS: i32 = 5;
const MOST_SUGGESTIONS_ABOVE: i32 = 11;
const PLAIN_ROWS_KEPT_FREE: i32 = 4;
const DRAWING: Duration = Duration::from_millis(150);
const FLASH: Duration = Duration::from_millis(150);
const UNTIL_REPAINTED: Duration = Duration::from_millis(50);
const NEEDS_A_YEAR_AFTER_DAYS: i64 = 300;
const A_WORD: &str = "x";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Anchor {
    room: (i32, i32),
    left: i32,
    top: i32,
    width: i32,
    most_suggestions: i32,
    is_list_above: bool,
}

struct Sizes {
    rows: Rows,
    tall: i32,
}

fn sizes(height: i32) -> Sizes {
    let rows = if height >= ROOMY_FROM { Rows::ROOMY } else { Rows::TIGHT };
    Sizes { rows, tall: rows.list + 1 }
}

fn is_framed((across, height): (i32, i32)) -> bool {
    across >= LEAST_FRAMED.0 && height >= LEAST_FRAMED.1
}

fn overlap(window: Area, chosen: Area) -> bool {
    window.x < chosen.right()
        && chosen.x < window.right()
        && window.y < chosen.bottom()
        && chosen.y < window.bottom()
}

fn standing_at(place: Area, (across, height): (i32, i32), chosen: Option<Area>) -> Anchor {
    let bottom = height - ROWS_AT_THE_BOTTOM;
    let chosen = chosen.filter(|chosen| place.x < chosen.right() && chosen.x < place.right());
    let end = chosen.map(|chosen| chosen.y).filter(|top| *top >= place.bottom()).unwrap_or(bottom);
    let start = chosen.map(Area::bottom).filter(|end| *end <= place.y).unwrap_or(0);
    let (below, above) = (end - place.bottom(), (place.y - start).min(MOST_SUGGESTIONS_ABOVE));
    let is_list_above = below < ROWS_FOR_SUGGESTIONS && above > below;
    Anchor {
        room: (across, height),
        left: place.x,
        top: place.y,
        width: place.width,
        most_suggestions: if is_list_above { above } else { below },
        is_list_above,
    }
}

fn anchored(room: (i32, i32), chosen: Option<Area>) -> Anchor {
    let (across, height) = room;
    let Sizes { rows, tall } = sizes(height);
    let width = MOST_WIDTH.min(across - 2);
    let bottom = height - ROWS_AT_THE_BOTTOM;
    let usual = Area::new((across - width) / 2, (height - tall) / 3, width, tall);
    let Some(chosen) = chosen else { return standing_at(usual, room, None) };
    let gap = i32::from(chosen.bottom() + tall < bottom);
    let below = Area { y: chosen.bottom() + gap, ..usual };
    let just_below = Area { y: chosen.bottom(), ..usual };
    let far_above = Area { y: (chosen.y - tall - ROWS_FOR_SUGGESTIONS).min(usual.y), ..usual };
    let near_above = Area { y: chosen.y - tall, ..usual };
    let (before, after) = (chosen.x - 1, across - chosen.right() - 1);
    let beside = before.max(after).min(MOST_WIDTH) - 1;
    let left = if after >= before { chosen.right() + 1 } else { chosen.x - 1 - beside };
    let beside = Area { x: left, width: beside, ..usual };
    let (places, wanted) = match rows {
        Rows::TIGHT => ([below, just_below, usual, near_above, far_above, beside], LEAST_SUGGESTIONS),
        _ => ([usual, below, just_below, far_above, near_above, beside], ROWS_FOR_SUGGESTIONS),
    };
    let is_free = |place: &Area| {
        place.y >= 0 && place.bottom() <= bottom && place.width >= LEAST_BESIDE && !overlap(*place, chosen)
    };
    let free: Vec<Anchor> =
        places.into_iter().filter(is_free).map(|place| standing_at(place, room, Some(chosen))).collect();
    let with_room = |rows: i32| free.iter().find(|anchor| anchor.most_suggestions >= rows).copied();
    with_room(wanted)
        .or_else(|| with_room(LEAST_SUGGESTIONS))
        .or_else(|| free.iter().copied().max_by_key(|anchor| anchor.most_suggestions))
        .unwrap_or_else(|| standing_at(usual, room, None))
}

fn day_in_short(day: Date, today: Date) -> String {
    match day {
        day if day == today => "today".to_owned(),
        day if days_between(today, day).abs() > NEEDS_A_YEAR_AFTER_DAYS => {
            day.strftime("%a %-d %b %Y").to_string()
        }
        day => day.strftime("%a %-d %b").to_string(),
    }
}

fn days_of(capture: &Capture, today: Date) -> Option<String> {
    let first = day_in_short(capture.when?, today);
    Some(match capture.last_day {
        Some(last) => format!("{first} to {}", day_in_short(last, today)),
        None if capture.repeats => format!("from {first}"),
        None => first,
    })
}

impl Typing {
    pub(super) const fn is_a_line(&self) -> bool {
        !matches!(
            self,
            Self::Nothing
                | Self::Choosing
                | Self::Writing
                | Self::Measuring
                | Self::Answering
                | Self::Finding
                | Self::BigGoal
        )
    }
}

pub(super) fn chip(text: impl Into<String>, tone: Tone) -> Understood {
    Understood { text: text.into(), tone }
}

impl Ui {
    pub(super) fn open_capture(&self, typing: Typing, text: &str) {
        self.forget_half_a_command();
        let title = self.title_of_line(&typing, text);
        text.clone_into(&mut self.0.typed_for_you.borrow_mut());
        if typing == Typing::New && text.is_empty() {
            self.0.is_telling_left_line.set(!self.0.is_left_line_told.replace(true));
        }
        let enter = match typing {
            Typing::GoToDay => "open",
            Typing::Refusing => "refuse",
            _ => "save",
        };
        *self.0.typing.borrow_mut() = typing;
        let CapturePanel { panel, input, window, .. } = &self.0.capture;
        window.update(|window| (window.title, window.enter) = (title, enter));
        panel.visible(true);
        self.0.anchor.take();
        input.set_value("").perform(EditorAction::VisualLineHome);
        input.set_value(text);
        input.focus();
        self.show_preview(text);
        self.suggest(text);
        self.cover_the_page();
        self.draw_the_border();
    }

    pub(super) fn keep_the_line_open(&self) -> bool {
        let is_changed = self.capture_text().trim() != self.0.typed_for_you.borrow().trim();
        if is_changed {
            let is_a_day = *self.0.typing.borrow() == Typing::GoToDay;
            let words = if is_a_day { HOW_TO_OPEN } else { HOW_TO_LEAVE };
            words.clone_into(&mut self.0.preview.borrow_mut());
            self.0.capture.window.update(|window| words.clone_into(&mut window.reading.words));
            self.place_windows();
        }
        is_changed
    }

    pub(super) fn close_capture(&self) {
        *self.0.typing.borrow_mut() = Typing::Nothing;
        self.0.app.blur();
        self.0.capture.panel.visible(false);
        self.next_movement();
        self.cover_the_page();
    }

    pub(super) fn cover_the_page(&self) {
        let typing = self.0.typing.borrow();
        let is_framed = self.0.capture.window.with(|window| window.is_framed);
        let cover = match &*typing {
            _ if self.is_page_covered_by_the_window() => Cover::Window,
            Typing::Finding => Cover::Window,
            _ if self.is_picking_a_sign() => Cover::Nothing,
            _ if self.0.form.borrow().is_some() => Cover::Window,
            typing if typing.is_a_line() && is_framed => Cover::Line,
            _ => Cover::Nothing,
        };
        let is_line_below = typing.is_a_line() && !is_framed;
        self.0.screen.update(|screen| {
            screen.cover = cover;
            screen.is_line_below = is_line_below;
        });
    }

    fn next_movement(&self) -> u64 {
        let number = self.0.movement.get() + 1;
        self.0.movement.set(number);
        number
    }

    fn draw_the_border(&self) {
        let number = self.next_movement();
        self.0.capture.window.update(|window| (window.drawn, window.outcome) = (0.0, Outcome::Open));
        let ui = self.clone();
        let mut passed = Duration::ZERO;
        self.0.app.animate(move |_, step| {
            if ui.0.movement.get() != number {
                return false;
            }
            passed += step;
            let drawn = (passed.as_secs_f32() / DRAWING.as_secs_f32()).min(1.0);
            ui.0.capture.window.update(|window| window.drawn = drawn);
            drawn < 1.0
        });
    }

    pub(super) fn show_refused(&self, text: &str) {
        text.clone_into(&mut self.0.refused.borrow_mut());
        self.next_movement();
        self.0.capture.window.update(|window| (window.drawn, window.outcome) = (1.0, Outcome::Refused));
    }

    pub(super) fn show_saved(&self) {
        let is_open = self.0.typing.borrow().is_a_line();
        let is_free = *self.0.typing.borrow() == Typing::Nothing
            && self.0.form.borrow().is_none()
            && !self.0.overlay.is_open();
        let CapturePanel { panel, window, list, ghost, .. } = &self.0.capture;
        if !window.with(|window| window.is_framed) || !(is_open || is_free) {
            return;
        }
        let number = self.next_movement();
        window.update(|window| (window.drawn, window.outcome) = (1.0, Outcome::Saved));
        if is_free {
            list.update(|list| list.show(life_core::complete::Completion::default()));
            ghost.set_text("");
            self.place_capture();
            panel.visible(true);
        }
        let ui = self.clone();
        let mut passed = Duration::ZERO;
        self.0.app.animate(move |_, step| {
            if ui.0.movement.get() != number {
                return false;
            }
            passed += step;
            if passed < FLASH {
                return true;
            }
            ui.end_the_flash();
            false
        });
    }

    fn end_the_flash(&self) {
        let CapturePanel { panel, window, .. } = &self.0.capture;
        if !self.0.typing.borrow().is_a_line() {
            panel.visible(false);
        }
        window.update(|window| window.outcome = Outcome::Open);
    }

    pub(super) fn place_capture(&self) {
        let height = i32::from(self.0.app.size().1);
        let across = self.0.across.get();
        let room = (across, height);
        let CapturePanel { panel, line, ghost, window, list, .. } = &self.0.capture;
        let is_framed = is_framed(room);
        if !is_framed {
            let width = PLAIN_WIDTH.min(across - 2).max(1);
            let told = rows_of(&self.0.preview.borrow(), width - 2 * PADDING).min(MOST_ROWS_READ);
            let own = told + 3;
            let most = height - own - PLAIN_ROWS_KEPT_FREE;
            let offered = list.with(|list| list.height_within(most));
            list.visible(offered > 0).height(offered as u32).position(Edge::Top, 1);
            let rows = Rows { line: 1 + offered, reading: 2 + offered, list: 1 };
            line.position(Edge::Top, rows.line as u32);
            ghost.position(Edge::Top, rows.line as u32);
            window.update(|window| (window.is_framed, window.rows) = (false, rows));
            let tall = own + offered;
            panel
                .width(width as u32)
                .height(tall as u32)
                .position(Edge::Left, ((across - width) / 2).max(0) as u32)
                .position(Edge::Top, (height - 1 - tall).max(0) as u32);
            return;
        }
        let anchor = self.0.anchor.get().filter(|anchor| anchor.room == room).unwrap_or_else(|| {
            let chosen =
                self.0.screen.with(|screen| screen.chosen_place.get().filter(|_| screen.is_on_calendar()));
            anchored(room, chosen)
        });
        self.0.anchor.set(Some(anchor));
        let Sizes { rows, tall } = sizes(height);
        let offered = list.with(|list| list.height_within(anchor.most_suggestions));
        let above = if anchor.is_list_above { offered } else { 0 };
        let list_at = if anchor.is_list_above { rows.line } else { rows.list };
        let rows = Rows { line: rows.line + above, reading: rows.reading + above, list: list_at };
        list.visible(offered > 0).height(offered as u32).position(Edge::Top, rows.list as u32);
        line.position(Edge::Top, rows.line as u32);
        ghost.position(Edge::Top, rows.line as u32);
        window.update(|window| (window.is_framed, window.rows) = (true, rows));
        panel
            .width(anchor.width as u32)
            .height((tall + offered) as u32)
            .position(Edge::Left, anchor.left.max(0) as u32)
            .position(Edge::Top, (anchor.top - above).max(0) as u32);
    }

    pub(super) fn place_the_line_again_soon(&self) {
        if !self.0.typing.borrow().is_a_line() {
            return;
        }
        let ui = self.clone();
        self.0.app.set_timeout(UNTIL_REPAINTED, move |_| {
            ui.0.anchor.take();
            ui.place_capture();
            ui.show_preview(&ui.capture_text());
        });
    }

    pub(super) fn width_of_line(&self) -> i32 {
        let anchor = self.0.anchor.get();
        let width = anchor.map_or(PLAIN_WIDTH.min(self.0.across.get() - 2), |anchor| anchor.width);
        width - 2 * PADDING - CAPTURE_PROMPT.chars().count() as i32
    }

    fn title_of_line(&self, typing: &Typing, text: &str) -> String {
        match typing {
            Typing::New => match self.0.screen.with(|screen| screen.asks_for_the_one_on()) {
                Some(day) if day == self.today() => "Main task".to_owned(),
                Some(_) => "Main task for tomorrow".to_owned(),
                None => {
                    let is_a_value =
                        self.is_on_health() && text.split_whitespace().next().is_some_and(is_a_body_word);
                    let made = recipe_for(text).map(|recipe| recipe.makes);
                    let made = made.or_else(|| is_a_value.then(|| CaptureKind::Measure.name()));
                    made.map_or_else(|| "Add".to_owned(), with_capital)
                }
            },
            Typing::Step(_) => "Next step".to_owned(),
            Typing::BigStep(_) => "Next step".to_owned(),
            Typing::Milestones(_) => "Milestones".to_owned(),
            Typing::Link(_) => "Link".to_owned(),
            Typing::Subtask(_) => "Subtask".to_owned(),
            Typing::Editing(_) => "Edit".to_owned(),
            Typing::GoToDay => "Go to a day".to_owned(),
            Typing::Amount(..) => "How much".to_owned(),
            Typing::Thought(_, Thought::Why) => "Why".to_owned(),
            Typing::Thought(_, Thought::Takeaway) => "Takeaway".to_owned(),
            Typing::Value(asked) => with_capital(&asked.words),
            Typing::Naming(naming) => naming.title().to_owned(),
            Typing::Refusing => "What is wrong with it?".to_owned(),
            Typing::Waiting(_) => "What or whom do you wait for?".to_owned(),
            Typing::ProjectIn(stage) => format!("New project in {}", stage.title()),
            _ => String::new(),
        }
    }

    pub(super) fn read_line(&self, text: &str, preview: &str) {
        let is_the_refused_one = *self.0.refused.borrow() == text;
        let is_empty = text.trim().is_empty();
        let is_adding = matches!(*self.0.typing.borrow(), Typing::New | Typing::Step(_));
        let example = if is_empty && is_adding { self.example() } else { String::new() };
        let is_about_the_voice = self.told_by_the_voice(text).is_some();
        let understood = match () {
            () if is_about_the_voice || !self.0.capture.window.with(|window| window.is_framed) => None,
            () if matches!(*self.0.typing.borrow(), Typing::Waiting(_)) => Some(self.read_wait(text)),
            () if is_empty && is_adding => self.understand(A_WORD).map(|capture| {
                let mut chips = self.chips_of(&capture, "");
                if !matches!(capture.kind, CaptureKind::Task | CaptureKind::Event) {
                    chips.truncate(1);
                }
                chips[0].tone = Tone::Quiet;
                (chips, String::new())
            }),
            () => self.understand(text).and_then(|capture| {
                let is_a_part = matches!(*self.0.typing.borrow(), Typing::Subtask(_));
                let told = self.told(&capture);
                let (before, told) = if is_a_part { ("sub", format!("sub{told}")) } else { ("", told) };
                let rest = preview.strip_prefix(&told)?.trim_start_matches(". ");
                Some((self.chips_of(&capture, before), rest.to_owned()))
            }),
        };
        let has_chips = understood.is_some();
        let (understood, words) = understood.unwrap_or_else(|| (Vec::new(), preview.to_owned()));
        let placeholder = if has_chips { example.as_str() } else { "" };
        let words = match self.hint_about_the_left_one(text) {
            Some(hint) if has_chips => hint,
            _ => words,
        };
        self.0.capture.input.placeholder(placeholder);
        let adds = self.may_add_speech().then_some(("Ctrl+D", "add speech"));
        let speak = self.what_space_does().map(|does| ("Space", does)).or(adds);
        self.0.capture.window.update(|window| {
            window.speak = speak;
            window.reading = Reading { understood, words };
            if !is_the_refused_one {
                window.outcome = Outcome::Open;
            }
        });
    }

    fn chips_of(&self, capture: &Capture, before: &str) -> Vec<Understood> {
        let (sign, main) = match capture.kind {
            _ if is_the_one_thing(capture) => ("★", "main "),
            CaptureKind::Task => ("○", ""),
            _ => ("◆", ""),
        };
        let kind = match capture.count {
            0 | 1 => format!("{sign} {main}{before}{}", capture.kind.name()),
            count => format!("{sign} {count} {before}{}s", capture.kind.name()),
        };
        let told = |text: String| Understood { text, tone: Tone::Told };
        let parts = capture.parts.iter().map(|part| Understood {
            text: part.text.clone(),
            tone: if part.is_missing { Tone::Quiet } else { Tone::Told },
        });
        std::iter::once(Understood { text: kind, tone: Tone::Kind })
            .chain(days_of(capture, self.today()).map(told))
            .chain(parts)
            .collect()
    }

    pub(super) fn listen_to_window(&self) {
        let ui = self.clone();
        self.0.capture.panel.on_mouse(move |cx, event| {
            ui.feel(event);
            if turn_by(event).is_some() {
                return;
            }
            cx.stop_propagation();
            if !ui.0.typing.borrow().is_a_line() {
                ui.0.capture.panel.visible(false);
                if event.kind == MouseEventKind::Down(MouseButton::Left) {
                    ui.note_place();
                }
                ui.point(event);
                cx.prevent_default();
                return;
            }
            let rect = ui.0.capture.window.rect();
            let x = (f64::from(event.x) - rect.screen_x) as i32;
            let y = (f64::from(event.y) - rect.screen_y) as i32;
            if event.kind == MouseEventKind::Down(MouseButton::Left) {
                match ui.0.capture.window.with(|window| window.pressed(x, y)) {
                    Some(Press::Enter) if ui.0.capture.list.with(SuggestionList::is_chosen) => ui.accept(),
                    Some(Press::Enter) => ui.submit(&ui.capture_text()),
                    Some(Press::More) => ui.offer_every_command(),
                    Some(Press::Speak) => ui.speak_or_stop(),
                    Some(Press::Close) => {
                        ui.close_the_ear();
                        ui.leave_capture();
                    }
                    None => {}
                }
            }
            let input = ui.0.capture.input.rect();
            let is_in_the_text = f64::from(event.y) == input.screen_y && f64::from(event.x) >= input.screen_x;
            if !is_in_the_text {
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        self.0.capture.list.on_mouse(move |cx, event| {
            if turn_by(event).is_some() {
                return;
            }
            let list = &ui.0.capture.list;
            let rect = list.rect();
            let height = rect.height as usize;
            match event.kind {
                MouseEventKind::Down(MouseButton::Left) => {
                    let row = (f64::from(event.y) - rect.screen_y).max(0.0) as usize;
                    if list.update(|list| list.point_at(row, height)) {
                        ui.accept();
                    }
                }
                MouseEventKind::ScrollUp => ui.turn_suggestions(-1, height),
                MouseEventKind::ScrollDown => ui.turn_suggestions(1, height),
                _ => {}
            }
            cx.prevent_default();
            cx.stop_propagation();
        });
    }
}
