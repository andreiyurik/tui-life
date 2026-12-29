use super::{Typing, Ui};
use crate::body::{Asks, Place, Typed, Way};
use crate::canvas::Area;
use crate::keys::Act;
use crate::screen::{Hit, Message, RowId, Screen};
use crate::theme::Palette;
use jiff::civil::Date;
use life_core::capture::{Capture, CaptureKind, Target, parse_into, trimmed};
use life_core::health::{MeasureNow, NEEDS_HEIGHT, NEEDS_SEX, unbelievable};
use life_core::layout;
use life_core::setup::sex_named;
use life_core::text::value_text;
use life_core::{Change, fields};
use opentui::prelude::*;
use std::cell::RefCell;

#[derive(Debug, Default)]
struct Round {
    places: Vec<Place>,
    at: usize,
    measured: Vec<Place>,
}

pub(super) struct Measurer {
    line: Input,
    round: RefCell<Option<Round>>,
    before: RefCell<String>,
}

impl Measurer {
    pub fn new(app: &App) -> Self {
        let line = Input::new(app).scroll_margin(0.0).absolute().visible(false);
        app.root().add(&line);
        Self { line, round: RefCell::default(), before: RefCell::default() }
    }

    pub fn apply_palette(&self, palette: Palette) {
        let paper = palette.base.mix(palette.accent, 0.34);
        self.line
            .focused_colors(palette.bright.legible_on(paper, 4.5).color(), paper.color())
            .cursor_color(palette.accent.color())
            .placeholder_color(palette.muted.color());
    }
}

struct Read {
    changes: Vec<Change>,
    said: String,
}

fn as_a_number(typed: &str) -> String {
    let point = |letter: char| match letter {
        'ю' | 'Ю' => '.',
        'б' | 'Б' => ',',
        letter => letter,
    };
    let starts_with_a_digit = typed.starts_with(|letter: char| letter.is_ascii_digit());
    if starts_with_a_digit { typed.chars().map(point).collect() } else { typed.to_owned() }
}

fn value_on(measure: &MeasureNow, day: Date) -> Option<f64> {
    measure.points.iter().find(|(known, _)| *known == day).map(|(_, value)| *value)
}

fn in_words(places: &[Place]) -> String {
    match places {
        [] => String::new(),
        [one] => one.name().to_owned(),
        [first @ .., last] => {
            let first: Vec<&str> = first.iter().map(|place| place.name()).collect();
            format!("{} and {}", first.join(", "), last.name())
        }
    }
}

impl Ui {
    pub(super) fn is_on_health(&self) -> bool {
        self.0.screen.with(Screen::is_on_health)
    }

    pub(super) fn is_measuring(&self) -> bool {
        *self.0.typing.borrow() == Typing::Measuring
    }

    pub(super) fn listen_to_measurer(&self) {
        let line = &self.0.measurer.line;
        let ui = self.clone();
        line.on_key(move |cx, key| {
            match () {
                () if key.matches("escape") || key.matches("ctrl+c") => ui.leave_measuring(),
                () if key.matches("return") => ui.enter_value(None),
                () if key.matches("tab") || key.matches("down") => ui.enter_value(Some(1)),
                () if key.matches("shift+tab") || key.matches("up") => ui.enter_value(Some(-1)),
                () => return,
            }
            cx.stop_propagation();
            cx.prevent_default();
        });
        let ui = self.clone();
        line.on_change(move |_, _| {
            if ui.0.screen.with(|screen| screen.writing_hint.is_some()) {
                ui.0.screen.update(|screen| screen.writing_hint = None);
            }
        });
        let ui = self.clone();
        line.on_focus(move |_, has_focus| {
            if !has_focus && ui.is_measuring() && !ui.0.measurer.line.is_focused() {
                ui.finish_measuring();
                ui.close_measurer();
            }
        });
    }

    pub(super) fn act_on_health(&self, act: Act) -> bool {
        if !self.is_on_health() {
            return false;
        }
        let place = self.0.screen.with(Screen::chosen_place);
        let day = self.0.screen.with(Screen::day_in_history);
        if day.is_none() && matches!(self.selected(), Some(RowId::MeasureDay(..))) {
            self.select_measure(place);
        }
        let place_at = |end: fn(&crate::body::Layout) -> Option<Place>| {
            self.0.screen.with(|screen| end(&screen.health_layout()))
        };
        match (act, day) {
            (Act::Down, Some(day)) => self.step_in_history(day, 1),
            (Act::Up, Some(day)) => self.step_in_history(day, -1),
            (Act::First | Act::Last, Some(_)) => {
                self.enter_history(act == Act::First);
            }
            (Act::Left | Act::NextPane | Act::PreviousPane | Act::Close, Some(_)) => {
                self.select_measure(place)
            }
            (Act::Right, Some(_)) => {}
            (Act::Down, None) => self.step_on_body(place, Way::Down),
            (Act::Up, None) => self.step_on_body(place, Way::Up),
            (Act::Left, None) => self.step_on_body(place, Way::Left),
            (Act::Right, None) => self.step_on_body(place, Way::Right),
            (Act::First, None) => self.select_measure(place_at(crate::body::Layout::first).unwrap_or(place)),
            (Act::Last, None) => self.select_measure(place_at(crate::body::Layout::last).unwrap_or(place)),
            (Act::NextPane | Act::PreviousPane, None) => {
                if !self.enter_history(false) {
                    self.say("No earlier values are shown here");
                }
            }
            (Act::AddList, _) => self.measure_all(),
            (Act::Target, _) => self.ask_in_place(Typed { place, asks: Asks::Target }),
            _ => return false,
        }
        true
    }

    fn select_measure(&self, place: Place) {
        self.select(Some(RowId::Measure(place.name().to_owned())));
    }

    fn step_on_body(&self, from: Place, way: Way) {
        match self.0.screen.with(|screen| screen.health_layout().step(from, way)) {
            Some(place) => self.select_measure(place),
            None if way == Way::Right => {
                self.enter_history(false);
            }
            None => {}
        }
    }

    fn enter_history(&self, is_first: bool) -> bool {
        let (place, day) = self.0.screen.with(|screen| {
            let days = screen.health.shown_days.borrow();
            let day = if is_first { days.first() } else { days.last() };
            (screen.chosen_place(), day.copied())
        });
        if let Some(day) = day {
            self.select(Some(RowId::MeasureDay(place.name().to_owned(), day)));
        }
        day.is_some()
    }

    fn step_in_history(&self, from: Date, by: isize) {
        let next = self.0.screen.with(|screen| {
            let days = screen.health.shown_days.borrow();
            let next = if by > 0 {
                days.iter().find(|day| **day > from)
            } else {
                days.iter().rev().find(|day| **day < from)
            };
            next.map(|day| RowId::MeasureDay(screen.chosen_place().name().to_owned(), *day))
        });
        if next.is_some() {
            self.select(next);
        }
    }

    pub(super) fn row_of_measure(&self, reference: &str) -> Option<RowId> {
        let (name, day) = reference.split_once('/')?;
        let was_in_history = matches!(self.selected(), Some(RowId::MeasureDay(..)));
        match day.parse().ok().filter(|_| was_in_history) {
            Some(day) => Some(RowId::MeasureDay(name.to_owned(), day)),
            None => Some(RowId::Measure(name.to_owned())),
        }
    }

    pub(super) fn measure(&self, name: &str) {
        let Some(place) = Place::named(name).filter(|_| self.is_on_health()) else {
            self.ask_value(name);
            return;
        };
        let asks = self.0.screen.with(|screen| {
            let needs = &screen.data.health.body_fat_needs;
            match () {
                () if place != Place::BodyFat || screen.measured(place).is_some() => Asks::Value,
                () if needs.contains(&NEEDS_HEIGHT) => Asks::Height,
                () if needs.contains(&NEEDS_SEX) => Asks::Sex,
                () => Asks::Value,
            }
        });
        self.ask_in_place(Typed { place, asks });
    }

    pub(super) fn correct(&self, name: &str, day: Option<Date>) {
        let known = self.0.screen.with(|screen| {
            let place = Place::named(name)?;
            let latest = screen.measured(place).map(|measure| measure.day)?;
            Some((place, day.unwrap_or(latest)))
        });
        let Some((place, day)) = known else {
            self.say("There is no value to correct yet. Press Space to type the first one");
            return;
        };
        let reference = format!("{name}/{day}");
        let is_saved = self.0.store.borrow().record("measure", &reference).is_some();
        if !is_saved {
            self.say("Life calculates this from your other measures");
        } else if self.is_on_health() {
            self.ask_in_place(Typed { place, asks: Asks::Correct(day) });
        } else {
            self.open_form("measure", Some(reference));
        }
    }

    pub(super) fn measure_all(&self) {
        let today = self.today();
        let mut places: Vec<Place> = self.0.screen.with(|screen| {
            let health = &screen.data.health;
            let known = |only_older: bool| {
                let known = health.still_measured().filter(move |measure| !only_older || measure.day < today);
                known.filter_map(|measure| Place::named(&measure.name)).collect::<Vec<_>>()
            };
            let older = known(true);
            let known = if older.is_empty() { known(false) } else { older };
            let every = || Place::ALL.into_iter().filter(|place| place.is_on_the_tape()).collect();
            if known.is_empty() { every() } else { known }
        });
        places.sort_unstable();
        self.ask_in_place(Typed { place: places[0], asks: Asks::Value });
        *self.0.measurer.round.borrow_mut() = Some(Round { places, at: 0, measured: Vec::new() });
    }

    pub(super) fn ask_in_place(&self, typed: Typed) {
        let is_measured = self.0.screen.with(|screen| screen.measured(typed.place).is_some());
        if typed.asks == Asks::Target && !is_measured {
            let title = typed.place.title();
            self.say(&format!("{title} has no value yet. Press Space to type it, then T sets a target"));
            return;
        }
        self.0.measurer.round.take();
        self.open_field(typed);
    }

    fn open_field(&self, typed: Typed) {
        self.forget_half_a_command();
        if !matches!(typed.asks, Asks::Correct(_)) {
            self.select_measure(typed.place);
        }
        let is_measured_again = self.is_measured_in_the_round(typed);
        let text = self.0.screen.with(|screen| {
            let measure = screen.measured(typed.place)?;
            match typed.asks {
                Asks::Value => is_measured_again.then_some(measure.value),
                Asks::Correct(day) => value_on(measure, day),
                Asks::Target => measure.target,
                Asks::Height | Asks::Sex => None,
            }
        });
        let text = text.map(trimmed).unwrap_or_default();
        *self.0.typing.borrow_mut() = Typing::Measuring;
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.writing_hint = None;
            screen.health.typed = Some(typed);
        });
        let line = &self.0.measurer.line;
        line.set_value(&text);
        *self.0.measurer.before.borrow_mut() = text;
        line.visible(true).focus();
        line.perform(EditorAction::SelectAll);
        self.place_measurer();
    }

    fn is_measured_in_the_round(&self, typed: Typed) -> bool {
        let round = self.0.measurer.round.borrow();
        let is_measured = round.as_ref().is_some_and(|round| round.measured.contains(&typed.place));
        typed.asks == Asks::Value && is_measured
    }

    pub(super) fn is_a_new_measure_typed(&self) -> bool {
        self.0.measurer.line.value().trim() != self.0.measurer.before.borrow().as_str()
    }

    fn close_measurer(&self) {
        if !self.is_measuring() {
            return;
        }
        *self.0.typing.borrow_mut() = Typing::Nothing;
        self.0.measurer.round.take();
        self.0.app.blur();
        self.0.measurer.line.visible(false);
        self.0.screen.update(|screen| {
            screen.health.typed = None;
            screen.writing_hint = None;
        });
    }

    fn leave_measuring(&self) {
        let measured = self.0.measurer.round.take().map(|round| round.measured).unwrap_or_default();
        self.close_measurer();
        if !measured.is_empty() {
            self.say(&format!("Measured {}", in_words(&measured)));
        }
    }

    pub(super) fn click_while_measuring(&self, event: &MouseEvent) -> bool {
        let hit = self.0.screen.with(|screen| screen.hit(i32::from(event.x), i32::from(event.y)));
        let typed = self.0.screen.with(|screen| screen.health.typed);
        let is_inside = self.0.screen.with(|screen| {
            let is_in = |area: Area| area.contains(i32::from(event.x), i32::from(event.y));
            let label = typed.and_then(|typed| screen.health_layout().label(typed.place));
            let is_in_history = screen.day_in_history().is_some();
            let is_in_label = label.is_some_and(|label| is_in(label.paper())) && !is_in_history;
            is_in_label || hit.as_ref().is_some_and(|hit| *hit == Hit::Row(self.row_typed(screen)))
        });
        match hit {
            _ if is_inside => {
                self.0.measurer.line.focus();
            }
            Some(Hit::Key(Act::Close)) => self.leave_measuring(),
            Some(Hit::Key(Act::Open)) => self.enter_value(None),
            Some(Hit::Key(Act::NextPane)) => self.enter_value(Some(1)),
            _ => return !self.finish_measuring(),
        }
        true
    }

    fn row_typed(&self, screen: &Screen) -> RowId {
        let name = screen.chosen_place().name().to_owned();
        match screen.day_in_history() {
            Some(day) => RowId::MeasureDay(name, day),
            None => RowId::Measure(name),
        }
    }

    fn finish_measuring(&self) -> bool {
        let Some(said) = self.save_typed() else { return false };
        self.close_measurer();
        if let Some(said) = said {
            self.say(&format!("{said}. Press u to undo"));
        }
        true
    }

    fn save_typed(&self) -> Option<Option<String>> {
        let typed = self.0.screen.with(|screen| screen.health.typed)?;
        let text = self.0.measurer.line.value();
        let read = match self.read_typed(typed, text.trim()) {
            Ok(Some(read)) => read,
            Ok(None) => return Some(None),
            Err(problem) => return self.keep_measuring(problem),
        };
        if let Err(problem) = self.try_commit(read.changes) {
            return self.keep_measuring(problem);
        }
        if typed.asks == Asks::Value
            && let Some(round) = &mut *self.0.measurer.round.borrow_mut()
        {
            round.measured.retain(|place| *place != typed.place);
            round.measured.push(typed.place);
        }
        Some(Some(read.said))
    }

    fn keep_measuring<T>(&self, problem: String) -> Option<T> {
        let hint = Message { text: problem, is_problem: true };
        self.0.screen.update(|screen| screen.writing_hint = Some(hint));
        None
    }

    fn enter_value(&self, step: Option<isize>) {
        let Some(typed) = self.0.screen.with(|screen| screen.health.typed) else { return };
        let Some(said) = self.save_typed() else { return };
        let is_in_a_round = self.0.measurer.round.borrow().is_some();
        if is_in_a_round {
            self.go_on_with_the_round(step.unwrap_or(1));
            return;
        }
        if let Some(next) = self.asked_after(typed, step, said.is_some()) {
            self.open_field(next);
            return;
        }
        self.close_measurer();
        if let Some(said) = said {
            self.say(&format!("{said}. Press u to undo"));
        }
    }

    fn go_on_with_the_round(&self, step: isize) {
        let next = self.0.measurer.round.borrow_mut().as_mut().and_then(|round| {
            round.at = round.at.saturating_add_signed(step);
            round.places.get(round.at).copied()
        });
        if let Some(place) = next {
            self.open_field(Typed { place, asks: Asks::Value });
            return;
        }
        let measured = self.0.measurer.round.take().map(|round| round.measured).unwrap_or_default();
        self.close_measurer();
        if measured.is_empty() {
            return;
        }
        let due = self.0.screen.with(|screen| screen.data.health.tape_due).filter(|due| *due > self.today());
        let next = due.map(|due| due.strftime(". Next on %-d %B").to_string()).unwrap_or_default();
        self.say(&format!("Measured {}{next}", in_words(&measured)));
    }

    fn asked_after(&self, typed: Typed, step: Option<isize>, is_saved: bool) -> Option<Typed> {
        let Typed { place, asks } = typed;
        let needs_sex = self.0.screen.with(|screen| screen.data.health.body_fat_needs.contains(&NEEDS_SEX));
        match (asks, step) {
            (Asks::Height, None) => (is_saved && needs_sex).then_some(Typed { place, asks: Asks::Sex }),
            (Asks::Height, Some(1)) if needs_sex => Some(Typed { place, asks: Asks::Sex }),
            (Asks::Height | Asks::Sex, Some(1)) => Some(Typed { place, asks: Asks::Value }),
            (_, None) | (Asks::Correct(_), _) => None,
            (Asks::Target, Some(by)) => {
                let around = (1..Place::ALL.len() as isize).map(|steps| place.beside(by * steps));
                let is_measured =
                    |place: &Place| self.0.screen.with(|screen| screen.measured(*place).is_some());
                around.into_iter().find(is_measured).map(|place| Typed { place, asks })
            }
            (_, Some(by)) => Some(Typed { place: place.beside(by), asks: Asks::Value }),
        }
    }

    fn read_typed(&self, typed: Typed, text: &str) -> Result<Option<Read>, String> {
        let Typed { place, asks } = typed;
        if asks == Asks::Target && text.is_empty() {
            return Ok(self.without_target(place));
        }
        let is_as_it_was = || {
            let was = self.0.screen.with(|screen| match asks {
                Asks::Correct(day) => value_on(screen.measured(place)?, day),
                Asks::Target => screen.measured(place)?.target,
                _ => screen.measured(place).map(|measure| measure.value),
            });
            let is_shown =
                matches!(asks, Asks::Correct(_) | Asks::Target) || self.is_measured_in_the_round(typed);
            is_shown && was.is_some_and(|was| trimmed(was) == text)
        };
        if text.is_empty() || is_as_it_was() {
            return Ok(None);
        }
        if asks == Asks::Sex {
            let sex = sex_named(text).or_else(|| sex_named(&layout::on_us_layout(text)));
            let sex = sex.ok_or("Type m for male or f for female")?;
            let change = Change::create("setting", fields! { "name": "sex", "value": sex });
            return Ok(Some(Read {
                changes: vec![change],
                said: format!("Saved: {sex}{}", self.still_needed("sex")),
            }));
        }
        let number = as_a_number(text);
        let name = if asks == Asks::Height { "height" } else { place.name() };
        let unit = self.0.screen.with(|screen| screen.unit_typed(typed));
        let (line, kind) = match asks {
            Asks::Target => (format!("target {name} {number}"), CaptureKind::Target),
            _ => (format!("{name} {number}"), CaptureKind::Measure),
        };
        let capture = self.0.screen.with(|screen| {
            let today = screen.data.today.day;
            parse_into(&line, &Target { day: Some(today), ..Target::default() }, today, &screen.data.known)
        });
        let capture = capture.filter(|capture| capture.kind == kind);
        let refused = || {
            let reason = self.refusal_of(&line).filter(|reason| reason.contains("hard to believe"));
            reason.unwrap_or_else(|| self.not_a_number(typed, text, &unit))
        };
        let capture = capture.ok_or_else(refused)?;
        self.checked(typed, name, capture)
    }

    fn not_a_number(&self, typed: Typed, text: &str, unit: &str) -> String {
        let latest = self.0.screen.with(|screen| {
            let measure = screen.measured(typed.place)?;
            if typed.asks == Asks::Target {
                measure.target.or(Some(measure.value))
            } else {
                Some(measure.value)
            }
        });
        let example = match typed.asks {
            Asks::Height => ", like 175".to_owned(),
            _ => latest.map(|latest| format!(", like {}", trimmed(latest))).unwrap_or_default(),
        };
        format!("{text} is not a value in {unit}. Type a number{example}")
    }

    fn checked(&self, typed: Typed, name: &str, capture: Capture) -> Result<Option<Read>, String> {
        let written = capture.changes.first().and_then(|change| match change {
            Change::Set { fields, .. } => {
                Some((fields.get("value")?.as_f64()?, fields.get("unit")?.as_str()?.to_owned()))
            }
            Change::Drop { .. } => None,
        });
        let Some((value, unit)) = written else { return Ok(None) };
        if let Some(reason) = unbelievable(name, value, &unit) {
            return Err(reason);
        }
        let usual = self.0.screen.with(|screen| {
            screen
                .measured(typed.place)
                .filter(|_| typed.asks != Asks::Height)
                .map(|measure| measure.unit.clone())
        });
        if let Some(usual) = usual.filter(|usual| *usual != unit) {
            return Err(format!("Your values are in {usual}. Type the number in {usual}"));
        }
        let title = typed.place.title();
        let told = value_text(value, &unit);
        let said = match typed.asks {
            Asks::Target => format!("Target of {title}: {told}{}", self.goal_beside(name, value)),
            Asks::Height => format!("Saved: height {told}{}", self.still_needed("height")),
            Asks::Correct(day) => format!("Corrected: {title} {told} on {}", day.strftime("%-d %B")),
            _ => format!("Saved: {title} {told}"),
        };
        let changes = match typed.asks {
            Asks::Correct(day) => {
                vec![Change::set("measure", format!("{name}/{day}"), fields! { "value": value })]
            }
            _ => capture.changes,
        };
        Ok(Some(Read { changes, said }))
    }

    fn goal_beside(&self, name: &str, target: f64) -> String {
        self.0.screen.with(|screen| {
            let goals = &screen.data.today.goals;
            let goal = goals.iter().find(|goal| goal.measure == name && goal.target != target);
            goal.map(|goal| format!(", the goal {} stays", goal.title)).unwrap_or_default()
        })
    }

    fn still_needed(&self, just_told: &str) -> String {
        let left: Vec<&str> = self.0.screen.with(|screen| {
            let needs = screen.data.health.body_fat_needs.iter();
            let names = needs.filter_map(|need| need.split_whitespace().next());
            names.filter(|name| *name != just_told).collect()
        });
        if left.is_empty() { String::new() } else { format!(". Body fat still needs {}", left.join(" and ")) }
    }

    fn without_target(&self, place: Place) -> Option<Read> {
        self.0.store.borrow().record("target", place.name())?;
        let said = format!("No target for {}", place.title());
        Some(Read { changes: vec![Change::drop("target", place.name())], said })
    }

    pub(super) fn place_measurer(&self) {
        if !self.is_measuring() {
            return;
        }
        let (width, height) = self.0.app.size();
        let across = self.0.chat.place((i32::from(width), i32::from(height)));
        let (_, _, body) = Screen::inside(Area::new(0, 0, across, i32::from(height)));
        let field = self.0.screen.with(|screen| {
            screen.health.area.set(body);
            screen.field_on_health()
        });
        if let Some(field) = field {
            let at = |value: i32| value.max(0) as u32;
            let line = &self.0.measurer.line;
            line.width(at(field.width)).height(1);
            line.position(Edge::Left, at(field.x)).position(Edge::Top, at(field.y));
        }
    }
}
