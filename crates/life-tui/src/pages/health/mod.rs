mod history;
mod labels;

use crate::body::{Asks, Button, Figure, Layout, Place, Tape, Typed, Wanted};
use crate::canvas::{Area, Canvas, Ink};
use crate::keys::Act;
use crate::pixels::Squares;
use crate::screen::{Hit, RowId, Screen};
use crate::theme::{Palette, Rgb};
use jiff::civil::Date;
use life_core::health::MeasureNow;
use life_core::series::days_between;

impl Screen {
    pub fn health_layout(&self) -> Layout {
        let chosen = self.chosen_place();
        let wanted = Wanted { chosen, is_shape: self.health.is_shape, places: self.places_shown() };
        Layout::of(self.health.area.get(), &wanted)
    }

    pub fn place_named(&self, name: &str) -> Option<Place> {
        let own = || self.data.health.wellbeing.tracked.own();
        Place::named(name).or_else(|| own().iter().find(|own| own.name == name).map(Place::own))
    }

    pub fn places_shown(&self) -> Vec<Place> {
        let health = &self.data.health;
        let tracked = &health.wellbeing.tracked;
        let chosen = self.chosen_place();
        let is_shown = |place: &Place| match place {
            place if *place == chosen => true,
            Place::Garmin => !tracked.is_hidden(place.name()),
            place if self.health.is_shape && place.is_on_the_tape() => !tracked.is_hidden(place.name()),
            place => health.is_shown(place.name()),
        };
        let own = tracked.own().iter().map(Place::own).collect::<Vec<_>>();
        Place::ALL.into_iter().chain(own).filter(is_shown).collect()
    }

    pub fn chosen_place(&self) -> Place {
        let name = match self.selected() {
            Some(RowId::Measure(name) | RowId::MeasureDay(name, _)) => Some(name.as_str()),
            _ => None,
        };
        name.and_then(|name| self.place_named(name)).unwrap_or_else(|| self.first_to_look_at())
    }

    fn first_to_look_at(&self) -> Place {
        let health = &self.data.health;
        let is_empty = health.weight.is_none() && health.measures.iter().all(|one| one.value.is_none());
        let in_front = || Place::IN_FRONT.into_iter().filter(|place| health.is_shown(place.name()));
        let has_a_value = |place: &Place| !health.told(place.name()).value.is_empty();
        let needs_something = |place: &Place| !health.told(place.name()).is_good;
        match () {
            () if self.very_high_pressure().is_some() => Place::Pressure,
            () if is_empty => Place::Waist,
            () => in_front()
                .filter(has_a_value)
                .find(needs_something)
                .or_else(|| health.weight.as_ref().map(|_| Place::Weight))
                .or_else(|| in_front().find(needs_something))
                .unwrap_or(Place::Waist),
        }
    }

    pub fn very_high_pressure(&self) -> Option<(f64, f64)> {
        let high = self.data.health.wellbeing.pressure?.very_high_now?;
        Some((high.upper, high.lower))
    }

    pub fn works_out_fat(&self) -> bool {
        let health = &self.data.health;
        health.is_shown("neck") || health.has_values("neck")
    }

    pub fn measured(&self, place: Place) -> Option<&MeasureNow> {
        self.data.health.measure(place.name())
    }

    pub fn unit_of(&self, place: Place) -> String {
        self.measured(place).map_or_else(|| place.usual_unit().to_owned(), |measure| measure.unit.clone())
    }

    pub fn is_worked_out(&self, place: Place) -> bool {
        place == Place::BodyFat && self.data.health.body_fat_is_calculated
    }

    pub fn day_in_history(&self) -> Option<Date> {
        match self.selected() {
            Some(RowId::MeasureDay(_, day)) => Some(*day).filter(|day| self.health.shows(*day)),
            _ => None,
        }
    }

    pub fn field_on_health(&self) -> Option<Area> {
        let typed = self.health.typed?;
        let (layout, unit) = (self.health_layout(), self.unit_typed(typed));
        let field = match self.field_in_history(typed, &layout) {
            Some(field) => field,
            None => labels::field_area(layout.label(typed.place)?, typed),
        };
        let taken = 2 + unit.chars().count() as i32;
        Some(Area::new(field.x + 1, field.y, (field.width - taken).max(1), 1))
    }

    fn field_in_history(&self, typed: Typed, layout: &Layout) -> Option<Area> {
        let Asks::Correct(day) = typed.asks else { return None };
        matches!(self.selected(), Some(RowId::MeasureDay(..))).then_some(())?;
        history::field_area(layout.history?, self, typed.place, day)
    }

    pub fn is_tape_due(&self) -> bool {
        self.data.health.tape_due.is_some_and(|due| due <= self.data.today.day)
    }

    pub fn unit_typed(&self, typed: Typed) -> String {
        match typed.asks {
            Asks::Value | Asks::Correct(_) | Asks::Target => match typed.place {
                Place::Sleep | Place::Pressure => String::new(),
                Place::Strength => "min".to_owned(),
                Place::Endurance if typed.asks == Asks::Value => "min".to_owned(),
                place => self.unit_of(place),
            },
            Asks::Height => "cm".to_owned(),
            Asks::Sex => String::new(),
        }
    }
}

fn tone(palette: Palette, measure: &MeasureNow) -> Rgb {
    if measure.left_to_target(measure.value) == Some(0.0) {
        return palette.good;
    }
    let change = measure.since_last.filter(|change| *change != 0.0).or(measure.per_week);
    match change.and_then(|change| measure.moves_toward_target(change)) {
        Some(true) => palette.good,
        Some(false) => palette.warn,
        None => palette.cool,
    }
}

fn clear(color: Rgb, paper: Rgb) -> Ink {
    Ink::new(color.legible_on(paper, 4.5))
}

fn paint_field(canvas: &mut Canvas<'_, '_>, field: Area, unit: &str) {
    let palette = canvas.palette;
    let paper = palette.base.mix(palette.accent, 0.34);
    canvas.fill(field, paper);
    canvas.right(field.right(), field.y, unit, clear(palette.muted, paper));
}

fn fitting<'a>(canvas: &Canvas<'_, '_>, room: i32, texts: &'a [String]) -> Option<&'a str> {
    texts.iter().map(String::as_str).find(|text| canvas.width_of(text) <= room)
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    screen.health.area.set(area);
    let layout = screen.health_layout();
    if let Some(figure) = layout.figure {
        paint_figure(canvas, figure, &layout, screen);
    }
    for (area, button) in &layout.buttons {
        paint_button(canvas, *area, *button, screen);
    }
    for label in &layout.labels {
        let typed = screen.health.typed.filter(|typed| typed.place == label.place);
        let typed = typed.filter(|typed| screen.field_in_history(*typed, &layout).is_none());
        labels::paint(canvas, *label, typed, screen);
    }
    paint_note(canvas, layout.note, screen);
    screen.health.shown_days.borrow_mut().clear();
    if let Some(area) = layout.history {
        if layout.figure.is_some() && area.width < history::WIDE_FROM {
            let faint = Ink::new(canvas.palette.faint);
            for y in area.y..area.bottom() {
                canvas.text(area.x - 3, y, "│", faint);
            }
        }
        history::paint(canvas, area, screen, screen.chosen_place());
    }
}

fn paint_figure(canvas: &mut Canvas<'_, '_>, figure: Figure, layout: &Layout, screen: &Screen) {
    let palette = canvas.palette;
    let chosen = screen.chosen_place();
    let color = screen.measured(chosen).map_or(palette.cool, |measure| tone(palette, measure));
    let tape = chosen.height_on_body().is_some().then_some(Tape { place: chosen, color });
    let is_plain = screen.squares == Squares::Joined;
    let drawing = screen.health.portraits.get(figure.size(), palette, tape, is_plain);
    drawing.paint(canvas, figure.area);
    for label in layout.labels.iter().filter(|label| label.area.height > 1) {
        let Some(edge) = figure.edge_of(label.place, label.side) else { continue };
        let line = if label.place == chosen { palette.accent } else { palette.faint };
        let (from, to) =
            if edge < figure.center() { (label.paper().right(), edge) } else { (edge + 1, label.paper().x) };
        let row = label.area.y - figure.area.y;
        for x in from..to {
            if !drawing.covers(x - figure.area.x, row) {
                canvas.text(x, label.area.y, "─", Ink::new(line));
            }
        }
        let has_the_arm_before_it =
            !matches!(label.place, Place::Neck | Place::Sleep | Place::Arm | Place::Strength);
        let is_behind_an_arm = label.place != chosen && has_the_arm_before_it;
        let over = if edge < figure.center() { edge + 1..edge + 3 } else { edge - 2..edge };
        for x in over.filter(|_| is_behind_an_arm) {
            let paper = drawing.paper_at(x - figure.area.x, row).unwrap_or(palette.base);
            canvas.cell(x, label.area.y, '─', paper.mix(palette.text, 0.6), paper);
        }
    }
    let half = figure.floor.width / 2;
    let light = if chosen.height_on_body().is_some() { palette.muted } else { palette.accent };
    for (index, x) in (figure.floor.x..figure.floor.right()).enumerate() {
        let from_center = (index as i32 - half) as f32 / half as f32;
        let ink = Ink::new(palette.base.mix(light, 1.0 - from_center * from_center * 0.75));
        canvas.text(x, figure.floor.y, "▔", ink);
    }
    let is_shape = layout.label(Place::Endurance).is_none() && screen.health.is_shape;
    for (area, place) in figure.spots(is_shape) {
        if layout.label(place).is_some() {
            screen.mark_row(area, RowId::Measure(place.name().to_owned()));
        }
    }
}

fn paint_button(canvas: &mut Canvas<'_, '_>, area: Area, button: Button, screen: &Screen) {
    let palette = canvas.palette;
    let (key, does, act) = match button {
        Button::Shape if screen.health.is_shape => ("S", "back".to_owned(), Act::Arrange),
        Button::Shape => ("S", "shape".to_owned(), Act::Arrange),
        Button::Add => ("O", "+ add".to_owned(), Act::AddFilter),
        Button::More(count, place) => {
            let end =
                canvas.text(area.x, area.y, &format!("▾ {count} more"), clear(palette.muted, palette.base));
            screen.mark_row(
                Area::new(area.x, area.y, end - area.x, 1),
                RowId::Measure(place.name().to_owned()),
            );
            return;
        }
    };
    let x = canvas.text(area.x, area.y, key, clear(palette.bright, palette.base).bold());
    let end = canvas.text(x + 2, area.y, &does, clear(palette.muted, palette.base));
    canvas.press(Area::new(area.x, area.y, end - area.x, 1), act);
}

fn paint_note(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let (health, today) = (&screen.data.health, screen.data.today.day);
    let mut y = area.y + i32::from(area.height > 4);
    if let Some((upper, lower)) = screen.very_high_pressure().filter(|_| y < area.bottom()) {
        let texts = [
            format!("▲ {upper}/{lower}: measure again"),
            "▲ Measure BP again".to_owned(),
            "▲ Measure again".to_owned(),
            "▲ BP again".to_owned(),
        ];
        if let Some(text) = fitting(canvas, area.width, &texts) {
            let end = told_as_due(canvas, area.x, y, text);
            let place = Area::new(area.x, y, end - area.x, 1);
            screen.mark(place, Hit::Ask(Typed { place: Place::Pressure, asks: Asks::Value }));
            y += 1;
        }
    }
    let tape_due = health.tape_due.map(|due| days_between(today, due));
    let ago = |days: i64| if days == 1 { "1 day ago".to_owned() } else { format!("{days} days ago") };
    if let Some(days) = health.days_since_tape(today).filter(|_| screen.is_tape_due()) {
        let texts = [format!("▲ Tape, {}", ago(days)), format!("▲ Tape, {days} days"), "▲ Tape".to_owned()];
        if y + 1 < area.bottom()
            && let Some(text) = fitting(canvas, area.width, &texts)
        {
            told_as_due(canvas, area.x, y, text);
            y += 1;
            y += i32::from(paint_measure_all(canvas, Area::new(area.x, y, area.width, 1)));
        }
    }
    let weighed =
        health.weigh_due.filter(|due| *due <= today).and_then(|_| health.days_since_weighing(today));
    if let Some(days) = weighed.filter(|_| y < area.bottom()) {
        let texts =
            [format!("▲ Weight, {}", ago(days)), format!("▲ Weight, {days} days"), "▲ Weight".to_owned()];
        if let Some(text) = fitting(canvas, area.width, &texts) {
            let end = told_as_due(canvas, area.x, y, text);
            let place = Area::new(area.x, y, end - area.x, 1);
            screen.mark(place, Hit::Ask(Typed { place: Place::Weight, asks: Asks::Value }));
            y += 1;
        }
    }
    if let Some(days) = tape_due.filter(|days| *days > 0 && y < area.bottom()) {
        let when = if days == 1 { "tomorrow".to_owned() } else { format!("in {days} days") };
        if let Some(text) = fitting(canvas, area.width, &[format!("Tape {when}")]) {
            canvas.text(area.x, y, text, clear(palette.muted, palette.base));
        }
    }
}

fn told_as_due(canvas: &mut Canvas<'_, '_>, x: i32, y: i32, text: &str) -> i32 {
    let palette = canvas.palette;
    let end = canvas.text(x, y, text, Ink::new(palette.text));
    canvas.text(x, y, "▲", Ink::new(palette.warn));
    end
}

fn paint_measure_all(canvas: &mut Canvas<'_, '_>, area: Area) -> bool {
    const KEY: &str = " o ";
    const DOES: &str = "measure all ";
    let palette = canvas.palette;
    let width = canvas.width_of(KEY) + canvas.width_of(DOES);
    if width > area.width {
        return false;
    }
    let paper = palette.base.mix(palette.text, 0.2);
    let button = Area { width, ..area };
    canvas.fill(button, paper);
    let x = canvas.text(area.x, area.y, KEY, clear(palette.accent, paper).bold());
    canvas.text(x, area.y, DOES, clear(palette.bright, paper));
    canvas.press(button, Act::AddList);
    true
}
