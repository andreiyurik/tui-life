use super::{clear, fitting, tone};
use crate::body::{Asks, Label, Place, Side, Typed};
use crate::canvas::{Area, Canvas, Ink};
use crate::screen::{Hit, RowId, Screen};
use life_core::capture::trimmed;
use life_core::health::{MeasureNow, NEEDS_HEIGHT, NEEDS_SEX};
use life_core::text::{signed, value_text};

const NEW: &str = "+ add";
const NEW_TARGET: &str = "+ target";

fn title_typed(typed: Typed) -> &'static str {
    match typed.asks {
        Asks::Height => "Height",
        Asks::Sex => "Sex",
        Asks::Target => "Target",
        Asks::Value if typed.place == Place::BodyFat => "Fat",
        Asks::Value => typed.place.title(),
    }
}

fn field_area(label: Label, typed: Typed) -> Area {
    if label.area.height > 1 {
        return label.field_row();
    }
    let taken = title_typed(typed).len() as i32 + 1;
    let row = label.field_row();
    Area::new(row.x + taken, row.y, (row.width - taken).max(1), 1)
}

pub fn input_area(label: Label, typed: Typed, unit: &str) -> Area {
    let field = field_area(label, typed);
    let taken = 2 + unit.chars().count() as i32;
    Area::new(field.x + 1, field.y, (field.width - taken).max(1), 1)
}

pub fn paint(canvas: &mut Canvas<'_, '_>, label: Label, has_scale: bool, screen: &Screen) {
    let palette = canvas.palette;
    let (place, area) = (label.place, label.area);
    let row = RowId::Measure(place.name().to_owned());
    let is_chosen = screen.chosen_place() == place;
    let paper = if is_chosen { palette.selection } else { palette.base };
    if is_chosen {
        canvas.fill(label.paper(), paper);
        let (x, bar) = match label.side {
            Side::Left => (label.paper().right() - 1, "▕"),
            Side::Right => (label.paper().x, "▎"),
        };
        for y in area.y..area.bottom() {
            canvas.text(x, y, bar, Ink::new(palette.accent));
        }
    }
    let typed = screen.health.typed.filter(|typed| typed.place == place);
    match (typed, screen.measured(place)) {
        (Some(typed), measure) => paint_field(canvas, label, typed, measure, screen),
        (None, Some(measure)) => paint_value(canvas, label, measure, is_chosen, has_scale, screen),
        (None, None) => paint_unmeasured(canvas, label, is_chosen, screen),
    }
    screen.mark_row(label.paper(), row);
}

fn title(canvas: &Canvas<'_, '_>, place: Place, room: i32) -> String {
    let short = if place == Place::BodyFat { "Fat" } else { place.title() };
    if canvas.width_of(place.title()) <= room { place.title().to_owned() } else { canvas.fit(short, room) }
}

fn paint_value(
    canvas: &mut Canvas<'_, '_>,
    label: Label,
    measure: &MeasureNow,
    is_chosen: bool,
    has_scale: bool,
    screen: &Screen,
) {
    let palette = canvas.palette;
    let (area, place) = (label.area, label.place);
    let paper = if is_chosen { palette.selection } else { palette.base };
    let name_width = canvas.width_of(if place == Place::BodyFat { "Fat" } else { place.title() });
    let values = [value_text(measure.value, &measure.unit), trimmed(measure.value)];
    let shown_alone = has_scale && place.is_on_the_tape() && area.width < 17;
    let values = if shown_alone { &values[1..] } else { &values[..] };
    let value = fitting(canvas, area.width - name_width - 1, values).unwrap_or(&values[values.len() - 1]);
    let start = canvas.right(area.right(), area.y, value, clear(palette.bright, paper).bold());
    let name = title(canvas, place, start - area.x - 1);
    let ink = if is_chosen { palette.bright } else { palette.text };
    canvas.text(area.x, area.y, &name, clear(ink, paper));
    if area.height < 2 {
        return;
    }
    let y = area.y + 1;
    let mut from = area.x;
    if let Some(change) = measure.since_last {
        let text = signed(change);
        let text = if text == "0" { "same" } else { &text };
        let color =
            if measure.target.is_some() && change != 0.0 { tone(palette, measure) } else { palette.muted };
        from = canvas.text(area.x, y, text, clear(color, paper)) + 1;
    }
    let targets = match measure.target {
        Some(target) => vec![format!("target {}", trimmed(target)), format!("to {}", trimmed(target))],
        None if is_chosen => vec![NEW_TARGET.to_owned()],
        None => Vec::new(),
    };
    if let Some(text) = fitting(canvas, area.right() - from, &targets) {
        let start = canvas.right(area.right(), y, text, clear(palette.muted, paper));
        let asks = Asks::Target;
        screen.mark(Area::new(start, y, area.right() - start, 1), Hit::Ask(Typed { place, asks }));
    }
}

fn paint_unmeasured(canvas: &mut Canvas<'_, '_>, label: Label, is_chosen: bool, screen: &Screen) {
    let palette = canvas.palette;
    let (area, place) = (label.area, label.place);
    let paper = if is_chosen { palette.selection } else { palette.base };
    let start = area.right() - canvas.width_of(NEW);
    let (name, new) =
        if is_chosen { (palette.bright, palette.accent) } else { (palette.muted, palette.muted) };
    canvas.text(area.x, area.y, &title(canvas, place, start - area.x - 1), clear(name, paper));
    canvas.text(start, area.y, NEW, clear(new, paper));
    let add = Typed { place, asks: Asks::Value };
    screen.mark(Area::new(start, area.y, area.right() - start, 1), Hit::Ask(add));
    if place != Place::BodyFat || area.height < 2 {
        return;
    }
    let mut x = area.x;
    for (need, text, asks) in [(NEEDS_HEIGHT, "+ height", Asks::Height), (NEEDS_SEX, "+ sex", Asks::Sex)] {
        if screen.data.health.body_fat_needs.contains(&need) && x + canvas.width_of(text) <= area.right() {
            let end = canvas.text(x, area.y + 1, text, clear(new, paper));
            screen.mark(Area::new(x, area.y + 1, end - x, 1), Hit::Ask(Typed { place, asks }));
            x = end + 2;
        }
    }
}

fn paint_field(
    canvas: &mut Canvas<'_, '_>,
    label: Label,
    typed: Typed,
    measure: Option<&MeasureNow>,
    screen: &Screen,
) {
    let palette = canvas.palette;
    let (area, paper) = (label.area, palette.selection);
    let before = match typed.asks {
        Asks::Value => measure.map(|measure| format!("was {}", trimmed(measure.value))),
        Asks::Target => {
            measure.and_then(|measure| measure.target).map(|target| format!("was {}", trimmed(target)))
        }
        Asks::Height => None,
        Asks::Sex => Some("m or f".to_owned()),
    };
    let whole = match typed.asks {
        Asks::Target => format!("{} target", typed.place.title()),
        Asks::Value => typed.place.title().to_owned(),
        Asks::Height | Asks::Sex => title_typed(typed).to_owned(),
    };
    let names = if area.height > 1 {
        vec![whole, title_typed(typed).to_owned()]
    } else {
        vec![title_typed(typed).to_owned()]
    };
    let name = fitting(canvas, area.width, &names).unwrap_or_default();
    let after = canvas.text(area.x, area.y, name, clear(palette.bright, paper)) + 1;
    if let Some(before) = before.filter(|_| area.height > 1) {
        let short = before.trim_start_matches("was ").to_owned();
        if let Some(text) = fitting(canvas, area.right() - after, &[before, short]) {
            canvas.right(area.right(), area.y, text, clear(palette.muted, paper));
        }
    }
    let field = field_area(label, typed);
    let paper = palette.base.mix(palette.accent, 0.34);
    canvas.fill(field, paper);
    let unit = screen.unit_typed(typed);
    canvas.right(field.right(), field.y, &unit, clear(palette.muted, paper));
}
