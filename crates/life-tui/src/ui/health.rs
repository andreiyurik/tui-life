use super::{Typing, Ui};
use crate::body::{Asks, GARMIN, Place, Typed, Way};
use crate::canvas::Area;
use crate::choices::{Choice, Maker, Pick};
use crate::keys::Act;
use crate::screen::{Hit, Message, RowId, Screen};
use crate::theme::Palette;
use jiff::civil::Date;
use life_core::capture::{Capture, CaptureKind, Target, parse_into, trimmed};
use life_core::health::{Alarm, MeasureNow, NEEDS_HEIGHT, NEEDS_SEX, unbelievable};
use life_core::layout;
use life_core::series::readings_in;
use life_core::setup::sex_named;
use life_core::text::value_text;
use life_core::tracked::{Group, OwnMeasure, THINGS, Thing, own, shown};
use life_core::vital::{VO2MAX, Vital, clock_of, is_from_the_watch, length_of, title_of};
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
    pub(super) line: Input,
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
    alarm: Option<Alarm>,
}

impl Read {
    fn new(changes: Vec<Change>, said: String) -> Self {
        Self { changes, said, alarm: None }
    }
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

fn is_known_by_life(name: &str) -> bool {
    Thing::of_measure(name).is_some()
        || Thing::named(name).is_some()
        || Vital::named(name).is_some()
        || is_from_the_watch(name)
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

fn own_measure(text: &str) -> Option<Choice> {
    let words = text.split_whitespace().map(as_a_number).collect::<Vec<_>>().join(" ");
    let own = OwnMeasure::read(&words)?;
    let label = match own.value {
        Some(value) => format!("{}, {} today", own.title, value_text(value, &own.unit)),
        None => format!("Follow {}", own.title),
    };
    Some(Choice::new(label, Pick::FollowOwn(own)).aside("Your own measure"))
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
            (Act::Target, _) if !place.takes_a_target() => {
                self.say(&format!(
                    "{} has its own aim. A target is for weight, fat and the tape",
                    place.title()
                ));
            }
            (Act::Target, _) => self.ask_in_place(Typed { place, asks: Asks::Target }),
            (Act::Arrange, _) => self.turn_the_shape(),
            (Act::Fold, _) => self.hide_or_show(place),
            (Act::AddFilter, _) => self.choose_a_measure(),
            (Act::Rate, _) => self.fetch_from_the_watch(),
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
        let name = Thing::of_measure(name).map_or(name, |thing| thing.name);
        let was_in_history = matches!(self.selected(), Some(RowId::MeasureDay(..)));
        match day.parse().ok().filter(|_| was_in_history) {
            Some(day) => Some(RowId::MeasureDay(name.to_owned(), day)),
            None => Some(RowId::Measure(name.to_owned())),
        }
    }

    pub(super) fn measure(&self, name: &str) {
        let place = self.0.screen.with(|screen| screen.place_named(name));
        let Some(place) = place.filter(|_| self.is_on_health()) else {
            self.ask_value(place.map_or(name, |place| place.first_words().trim()));
            return;
        };
        if place == Place::Garmin {
            self.open_the_watch();
            return;
        }
        if !place.takes_a_value() {
            self.say(&format!("{} comes from the watch", place.title()));
            return;
        }
        let asks = self.0.screen.with(|screen| {
            let needs = &screen.data.health.body_fat_needs;
            match () {
                () if place != Place::BodyFat || screen.measured(place).is_some() => Asks::Value,
                () if !screen.works_out_fat() => Asks::Value,
                () if needs.contains(&NEEDS_HEIGHT) => Asks::Height,
                () if needs.contains(&NEEDS_SEX) => Asks::Sex,
                () => Asks::Value,
            }
        });
        self.ask_in_place(Typed { place, asks });
    }

    fn typed_on(&self, place: Place, day: Option<Date>) -> Option<(Date, Vec<&'static str>)> {
        let store = self.0.store.borrow();
        let is_saved = |name: &str, day: Date| store.record("measure", &format!("{name}/{day}")).is_some();
        let latest = |name: &str| {
            let days = store.records("measure").filter_map(|record| {
                let (known, day) = record.reference.split_once('/')?;
                day.parse::<Date>().ok().filter(|_| known == name)
            });
            days.max()
        };
        let groups = place.groups_of_measures().into_iter().filter_map(|names| {
            let day = day.or_else(|| latest(names[0]))?;
            let saved: Vec<&str> = names.into_iter().filter(|name| is_saved(name, day)).collect();
            (!saved.is_empty()).then_some((day, saved))
        });
        groups.max_by_key(|(day, _)| *day)
    }

    fn saved_for(&self, place: Place, day: Option<Date>) -> Result<(Date, Vec<&'static str>), String> {
        let shown = self.0.screen.with(|screen| {
            let measure = screen.measured(place)?;
            let day = day.unwrap_or(measure.day);
            Some((day, screen.data.health.wellbeing.is_from_the_watch(place.name(), day)))
        });
        let typed = self.typed_on(place, day);
        match (typed, shown) {
            (typed, Some((shown, true))) if typed.as_ref().is_none_or(|(day, _)| *day < shown) => {
                Err(format!("This value of {} comes from the watch. Space adds your own", place.title()))
            }
            (Some(typed), _) => Ok(typed),
            (None, Some(_)) => Err("Life calculates this from your other measures".to_owned()),
            (None, None) => {
                Err("There is no value to correct yet. Press Space to type the first one".to_owned())
            }
        }
    }

    pub(super) fn correct(&self, name: &str, day: Option<Date>) {
        let place = self.0.screen.with(|screen| screen.place_named(name));
        let Some(place) = place.filter(|place| *place != Place::Garmin) else {
            self.measure(name);
            return;
        };
        match self.saved_for(place, day) {
            Err(reason) => self.say(&reason),
            Ok((day, _)) if self.is_on_health() => {
                self.ask_in_place(Typed { place, asks: Asks::Correct(day) });
            }
            Ok((day, names)) => self.open_form("measure", Some(format!("{}/{day}", names[0]))),
        }
    }

    pub(super) fn drops_of_measure(&self, name: &str, day: Option<Date>) -> Option<Vec<Change>> {
        let place = self.0.screen.with(|screen| screen.place_named(name));
        let Some(place) = place else {
            let day = day.or_else(|| self.0.screen.with(|screen| Some(screen.measure(name)?.day)))?;
            return Some(vec![Change::drop("measure", format!("{name}/{day}"))]);
        };
        if place == Place::Garmin {
            self.open_the_watch();
            return None;
        }
        match self.saved_for(place, day) {
            Ok((day, names)) => {
                Some(names.iter().map(|name| Change::drop("measure", format!("{name}/{day}"))).collect())
            }
            Err(reason) => {
                self.say(&reason);
                None
            }
        }
    }

    pub(super) fn readings_on(&self, name: &str, day: Date) -> usize {
        let place = self.0.screen.with(|screen| screen.place_named(name));
        let typed = place.and_then(|place| self.typed_on(place, Some(day)));
        let store = self.0.store.borrow();
        let count = |name: &&str| {
            store.record("measure", &format!("{name}/{day}")).map(|record| readings_in(&record.fields).len())
        };
        typed.and_then(|(_, names)| names.iter().filter_map(count).max()).unwrap_or(1)
    }

    pub(super) fn readings_of_the_last_day(&self, name: &str) -> usize {
        let place = self.0.screen.with(|screen| screen.place_named(name));
        let last = place.and_then(|place| self.saved_for(place, None).ok());
        last.map_or(1, |(day, _)| self.readings_on(name, day))
    }

    pub(super) fn drop_measure(&self, name: &str, day: Option<Date>, said: &str) {
        let Some(changes) = self.drops_of_measure(name, day) else { return };
        if self.commit(changes).is_some() {
            self.say(&format!("{said}. Press u to undo"));
        }
    }

    pub(super) fn is_alarming(&self) -> bool {
        self.0.screen.with(|screen| screen.alarm.is_some())
    }

    pub(super) fn tell_the_alarm(&self, alarm: Option<Alarm>) {
        if alarm.is_some() {
            self.0.screen.update(|screen| screen.alarm = alarm);
        }
    }

    pub(super) fn answer_alarm_with(&self, key: &KeyEvent) {
        if key.matches("return") {
            self.answer_alarm(true);
        } else if key.matches("escape") || key.matches("ctrl+c") {
            self.answer_alarm(false);
        }
    }

    pub(super) fn answer_alarm(&self, is_measured_again: bool) {
        self.0.screen.update(|screen| screen.alarm = None);
        if is_measured_again {
            self.open_capture(Typing::New, Place::Pressure.first_words());
        }
    }

    fn turn_the_shape(&self) {
        let place = self.0.screen.with(Screen::chosen_place);
        let is_shape = self.0.screen.update(|screen| {
            screen.health.is_shape = !screen.health.is_shape;
            screen.health.is_shape
        });
        let is_followed = self.0.screen.with(|screen| screen.data.health.is_shown(place.name()));
        let stays = match is_shape {
            true => place.is_on_the_tape() || place.is_a_plate(),
            false => is_followed || place == Place::Garmin,
        };
        if !stays {
            self.select_measure(Place::Waist);
        }
    }

    fn hide_or_show(&self, place: Place) {
        let (is_hidden, count) = self.0.screen.with(|screen| {
            let is_hidden = screen.data.health.wellbeing.tracked.is_hidden(place.name());
            (is_hidden, screen.measured(place).map_or(0, |measure| measure.points.len()))
        });
        if self.commit(vec![shown(place.name(), is_hidden)]).is_none() {
            return;
        }
        if is_hidden {
            self.say(&format!("{} is shown again", place.title()));
            return;
        }
        let next = self.0.screen.with(|screen| {
            let is_other = |other: &Place| *other != place;
            screen
                .places_shown()
                .into_iter()
                .filter(is_other)
                .find(|other| other.is_on_the_tape() || other.is_a_plate())
        });
        self.select_measure(next.unwrap_or(Place::Weight));
        let stay = match count {
            0 => String::new(),
            1 => " Its value stays.".to_owned(),
            count => format!(" Its {count} values stay."),
        };
        self.say(&format!("{} is hidden.{stay} u brings it back", place.title()));
    }

    fn choose_a_measure(&self) {
        let choices = self.0.screen.with(|screen| {
            let health = &screen.data.health;
            let tracked = &health.wellbeing.tracked;
            let things = Group::ALL
                .into_iter()
                .flat_map(|group| THINGS.iter().filter(move |thing| thing.group == group));
            let known =
                things.map(|thing| (thing.name.to_owned(), thing.title.to_owned(), thing.group, thing.about));
            let own =
                tracked.own().into_iter().map(|own| (own.name, own.title, Group::Own, "Your own measure"));
            let garmin = (
                GARMIN.to_owned(),
                "Garmin".to_owned(),
                Group::More,
                "Sleep, endurance and more from a watch",
            );
            let garmin = std::iter::once(garmin).filter(|_| tracked.is_hidden(GARMIN));
            let is_absent =
                |(name, ..): &(String, String, Group, &str)| name == GARMIN || !health.is_shown(name);
            let mut counted: Vec<(String, String)> = Vec::new();
            for (name, measure) in &screen.data.known.measures {
                let is_other = measure.has_goal || measure.day.is_none() || is_known_by_life(name);
                if !is_other && screen.place_named(name).is_none() {
                    counted.push((name.clone(), title_of(name)));
                }
            }
            let counted = counted
                .into_iter()
                .map(|(name, title)| (name, title, Group::Own, "Has values, not on the page yet"));
            let all = known.chain(own).chain(counted).chain(garmin).filter(is_absent);
            let choice = |(name, title, group, about): (String, String, Group, &str)| {
                let aside = match tracked.is_hidden(&name) {
                    true if health.has_values(&name) => "Hidden, its values stay".to_owned(),
                    true => "Hidden".to_owned(),
                    false if group == Group::More => about.to_owned(),
                    false => format!("{}. {about}", group.title()),
                };
                Choice::new(title, Pick::Follow(name)).aside(aside)
            };
            all.map(choice).collect::<Vec<_>>()
        });
        let maker: Maker = Box::new(|text| own_measure(text).into_iter().collect());
        self.choose("Add a measure", Vec::new(), choices, Some(maker));
        self.0.chooser.asks_for("Type to find, or your own: grip 48 kg");
        self.hint_in_chooser("Enter adds it. Your own: grip 48 kg");
    }

    pub(super) fn follow_measure(&self, name: &str) {
        let before = self.0.screen.with(|screen| {
            let measure = screen.data.known.measures.get(name)?;
            let is_new = !is_known_by_life(name) && screen.place_named(name).is_none();
            is_new.then(|| own(name, &title_of(name), measure.unit.as_deref().unwrap_or_default()))
        });
        if self.commit(vec![before.unwrap_or_else(|| shown(name, true))]).is_none() {
            return;
        }
        let place = self.0.screen.with(|screen| screen.place_named(name));
        let Some(place) = place else { return };
        self.select_measure(place);
        let has_values = self.0.screen.with(|screen| screen.data.health.has_values(name));
        if place.takes_a_value() && !has_values {
            self.ask_in_place(Typed { place, asks: Asks::Value });
        } else {
            self.say(&format!("{} is shown now. Press u to undo", place.title()));
        }
    }

    pub(super) fn follow_own_measure(&self, new: &OwnMeasure) {
        let OwnMeasure { name, title, unit, value } = new;
        let is_followed = self.0.screen.with(|screen| screen.place_named(name).is_some());
        if is_followed || new.is_known_already() {
            self.0.is_unsaved.set(true);
            self.complain(&format!("Life already knows {name}. Choose it in the list, or take another name"));
            return;
        }
        let used = self.0.screen.with(|screen| screen.data.known.measures.get(name)?.unit.clone());
        if let Some(used) = used.as_ref().filter(|used| !unit.is_empty() && *used != unit) {
            self.0.is_unsaved.set(true);
            self.complain(&format!("Your values of {title} are in {used}. Type it in {used}"));
            return;
        }
        let unit = used.as_ref().unwrap_or(unit);
        let changes = OwnMeasure { unit: unit.clone(), ..new.clone() }.changes(self.today());
        if self.commit(changes).is_none() {
            return;
        }
        let place = self.0.screen.with(|screen| screen.place_named(name));
        let Some(place) = place else { return };
        self.select_measure(place);
        match value {
            Some(value) => {
                self.say(&format!("Added {title} {}. Press u to undo", value_text(*value, unit)));
            }
            None => self.ask_in_place(Typed { place, asks: Asks::Value }),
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
            let shown = screen.places_shown();
            let older = known(true);
            let known = if older.is_empty() { known(false) } else { older };
            let every = || shown.into_iter().filter(|place| place.is_on_the_tape()).collect::<Vec<_>>();
            let places = if known.is_empty() { every() } else { known };
            if places.is_empty() { vec![Place::Waist] } else { places }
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
        let text = match typed.asks {
            Asks::Correct(day) if text.is_none() || !typed.place.is_one_number() => {
                self.text_of_the_day(typed.place, day)
            }
            _ => text.map(trimmed).unwrap_or_default(),
        };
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

    fn text_of_the_day(&self, place: Place, day: Date) -> String {
        let Some((_, names)) = self.typed_on(place, Some(day)) else { return String::new() };
        if let Some(told) = self
            .0
            .screen
            .with(|screen| screen.data.health.wellbeing.readings_told(day))
            .filter(|_| place == Place::Pressure)
        {
            return told;
        }
        let store = self.0.store.borrow();
        let value = |name: &str| {
            let record = store.record("measure", &format!("{name}/{day}"))?;
            record.fields.get("value")?.as_f64()
        };
        let values: Vec<f64> = names.iter().filter_map(|name| value(name)).collect();
        match (place, values.as_slice()) {
            (Place::Sleep, [_, start, end]) => format!("{}-{}", clock_of(*start), clock_of(*end)),
            (Place::Sleep, [length, ..]) => length_of(*length),
            (Place::Pressure, [upper, lower]) => format!("{}/{}", trimmed(*upper), trimmed(*lower)),
            (_, [value, ..]) => trimmed(*value),
            _ => String::new(),
        }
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
            self.say_measured(&said);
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
        self.tell_the_alarm(read.alarm);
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
            self.say_measured(&said);
        }
    }

    fn say_measured(&self, said: &str) {
        self.say(&format!("{said}. Press u to undo"));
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
        let has_height = self.0.screen.with(|screen| screen.data.health.wellbeing.has_height());
        let is_for_fat = place == Place::BodyFat;
        match (asks, step) {
            (Asks::Value, None) if place == Place::Waist && is_saved && !has_height => {
                Some(Typed { place, asks: Asks::Height })
            }
            (Asks::Height, None) => {
                (is_saved && is_for_fat && needs_sex).then_some(Typed { place, asks: Asks::Sex })
            }
            (Asks::Height, Some(1)) if is_for_fat && needs_sex => Some(Typed { place, asks: Asks::Sex }),
            (Asks::Height | Asks::Sex, Some(1)) => Some(Typed { place, asks: Asks::Value }),
            (_, None) | (Asks::Correct(_), _) => None,
            (Asks::Target, Some(by)) => {
                let is_measured = |other: Place| {
                    let is_there = self.0.screen.with(|screen| screen.measured(other).is_some());
                    other.takes_a_target() && is_there
                };
                self.beside(place, by, is_measured).map(|place| Typed { place, asks })
            }
            (_, Some(by)) => {
                self.beside(place, by, Place::takes_a_value).map(|place| Typed { place, asks: Asks::Value })
            }
        }
    }

    fn beside(&self, from: Place, by: isize, is_wanted: impl Fn(Place) -> bool) -> Option<Place> {
        let places = self.0.screen.with(Screen::places_shown);
        let at = places.iter().position(|place| *place == from)? as isize;
        let count = places.len() as isize;
        let around = (1..count).map(|steps| places[(at + by * steps).rem_euclid(count) as usize]);
        around.into_iter().find(|place| is_wanted(*place))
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
            return Ok(Some(Read::new(vec![change], format!("Saved: {sex}{}", self.still_needed("sex")))));
        }
        if !place.is_one_number() && asks != Asks::Height {
            return self.read_words(typed, text);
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
            let is_corrected = matches!(asks, Asks::Correct(_));
            let target =
                Target { day: Some(today), is_about_health: true, is_corrected, ..Target::default() };
            parse_into(&line, &target, today, &screen.data.known)
        });
        let capture = capture.filter(|capture| capture.kind == kind);
        let refused = || {
            let reason = self.refusal_of(&line).filter(|reason| reason.contains("hard to believe"));
            reason.unwrap_or_else(|| self.not_a_number(typed, text, &unit))
        };
        let capture = capture.ok_or_else(refused)?;
        self.checked(typed, name, capture)
    }

    fn read_words(&self, typed: Typed, text: &str) -> Result<Option<Read>, String> {
        let Typed { place, asks } = typed;
        let day = if let Asks::Correct(day) = asks { day } else { self.today() };
        if matches!(asks, Asks::Correct(_)) && !self.is_a_new_measure_typed() {
            return Ok(None);
        }
        let saved = matches!(asks, Asks::Correct(_)).then(|| self.typed_on(place, Some(day))).flatten();
        let saved = saved.map(|(_, names)| names).unwrap_or_default();
        let word = if saved.contains(&VO2MAX) { VO2MAX } else { place.first_words().trim() };
        let text = match place {
            Place::Pressure if text.contains('/') => text.to_owned(),
            Place::Pressure => text.replace(['.', ',', '-', '\\'], "/"),
            Place::Sleep => text.replace(['Ж', 'ж'], ":"),
            _ => as_a_number(text),
        };
        let line = format!("{word} {text}");
        let capture = self.0.screen.with(|screen| {
            let target = Target {
                day: Some(day),
                is_about_health: true,
                is_corrected: matches!(asks, Asks::Correct(_)),
                now: Some(self.now().time()),
                ..Target::default()
            };
            parse_into(&line, &target, screen.data.today.day, &screen.data.known)
        });
        let Some(capture) = capture.filter(|capture| capture.kind == CaptureKind::Measure) else {
            let not_a_value =
                || format!("{text} is not a value for {}. Type it like {}", place.title(), place.example());
            return Err(self.refusal_of(&line).unwrap_or_else(not_a_value));
        };
        let mut changes = capture.changes;
        let is_written = |name: &str| {
            let reference = format!("{name}/{day}");
            changes.iter().any(|change| change.reference().as_deref() == Some(reference.as_str()))
        };
        let stale: Vec<Change> = saved
            .iter()
            .filter(|name| !is_written(name))
            .map(|name| Change::drop("measure", format!("{name}/{day}")))
            .collect();
        changes.extend(stale);
        let mut said = match asks {
            Asks::Correct(day) => format!("Corrected: {} on {}", capture.summary, day.strftime("%-d %B")),
            _ => format!("Saved: {}", capture.summary),
        };
        for note in capture.notes.iter().filter(|_| asks == Asks::Value) {
            said = format!("{said}. {note}");
        }
        Ok(Some(Read { changes, said, alarm: capture.alarm }))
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
        let notes: String = capture.notes.iter().map(|note| format!(". {note}")).collect();
        let said = match typed.asks {
            Asks::Target => format!("Target of {title}: {told}{}", self.goal_beside(name, value)),
            Asks::Height => format!("Saved: height {told}{}", self.still_needed("height")),
            Asks::Correct(day) => format!("Corrected: {title} {told} on {}", day.strftime("%-d %B")),
            _ => format!("Saved: {title} {told}{notes}"),
        };
        let changes = match typed.asks {
            Asks::Correct(day) => {
                vec![Change::set("measure", format!("{name}/{day}"), fields! { "value": value })]
            }
            _ => capture.changes,
        };
        Ok(Some(Read::new(changes, said)))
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
        Some(Read::new(vec![Change::drop("target", place.name())], said))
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
