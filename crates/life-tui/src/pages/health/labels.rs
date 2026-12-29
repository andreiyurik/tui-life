use super::{clear, fitting, tone};
use crate::body::{Asks, Label, Place, Side, Typed};
use crate::canvas::{Area, Canvas, Ink};
use crate::screen::{Hit, RowId, Screen};
use life_core::capture::trimmed;
use life_core::health::{MeasureNow, NEEDS_HEIGHT, NEEDS_SEX};
use life_core::text::signed;
use life_core::wellbeing::Told;

const NEW: &str = "+ add";
const NEW_TARGET: &str = "+ target";

fn title_typed(typed: Typed) -> &'static str {
    match typed.asks {
        Asks::Height => "Height",
        Asks::Sex => "Sex",
        Asks::Target => "Target",
        Asks::Value | Asks::Correct(_) if typed.place == Place::Endurance => "Brisk",
        Asks::Value | Asks::Correct(_) => typed.place.short_title(),
    }
}

pub fn field_area(label: Label, typed: Typed) -> Area {
    if label.area.height > 1 {
        return label.field_row();
    }
    let taken = title_typed(typed).chars().count() as i32 + 1;
    let row = label.field_row();
    Area::new(row.x + taken, row.y, (row.width - taken).max(1), 1)
}

pub fn paint(canvas: &mut Canvas<'_, '_>, label: Label, typed: Option<Typed>, screen: &Screen) {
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
    let measure = screen.measured(place);
    let told = screen.data.health.told(place.name());
    match typed {
        Some(typed) => paint_field(canvas, label, typed, measure, screen),
        None if place == Place::Garmin => paint_watch(canvas, label, screen),
        None if told.value.is_empty() => paint_unmeasured(canvas, label, is_chosen, screen),
        None => paint_value(canvas, label, &told, measure, screen),
    }
    screen.mark_row(label.paper(), row);
}

const SHORT_PRESSURE: &str = "BP";

fn title(canvas: &Canvas<'_, '_>, place: Place, room: i32) -> String {
    if canvas.width_of(place.title()) <= room {
        place.title().to_owned()
    } else if place == Place::Pressure {
        SHORT_PRESSURE.to_owned()
    } else {
        canvas.fit(place.short_title(), room)
    }
}

fn values_told(place: Place, told: &Told, unit: &str) -> Vec<String> {
    let bare = told.value.strip_suffix(unit).map(|bare| bare.trim().to_owned());
    let about = told.value.strip_prefix("about ").map(|bare| format!("~{bare}"));
    let mut values = vec![told.value.clone()];
    values.extend(about.into_iter().chain(bare.filter(|_| !unit.is_empty())));
    if place == Place::BodyFat {
        values.retain(|value| value.contains('%'));
    }
    values
}

fn paint_value(
    canvas: &mut Canvas<'_, '_>,
    label: Label,
    told: &Told,
    measure: Option<&MeasureNow>,
    screen: &Screen,
) {
    let palette = canvas.palette;
    let (area, place) = (label.area, label.place);
    let is_chosen = screen.chosen_place() == place;
    let paper = if is_chosen { palette.selection } else { palette.base };
    let is_very_high = place == Place::Pressure && screen.very_high_pressure().is_some();
    let ink_of_the_value = match () {
        () if is_very_high => palette.warn,
        () if told.is_good => palette.good,
        () => palette.bright,
    };
    let name_width =
        canvas.width_of(if place == Place::Pressure { SHORT_PRESSURE } else { place.short_title() });
    let values = values_told(place, told, measure.map_or("", |measure| measure.unit.as_str()));
    let value = fitting(canvas, area.width - name_width - 1, &values).unwrap_or(&values[values.len() - 1]);
    let start = canvas.right(area.right(), area.y, value, clear(ink_of_the_value, paper).bold());
    let name = title(canvas, place, start - area.x - 1);
    let ink = if is_chosen { palette.bright } else { palette.text };
    canvas.text(area.x, area.y, &name, clear(ink, paper));
    if area.height < 2 {
        return;
    }
    let y = area.y + 1;
    let change = measure.and_then(|measure| measure.since_last).filter(|_| place.takes_a_target());
    let change = change.map(|change| match signed(change).as_str() {
        "0" => "same".to_owned(),
        change => change.to_owned(),
    });
    let mut unders = vec![told.under.clone()];
    unders.extend(told.under.strip_suffix(" a week").map(|pace| format!("{pace}/week")));
    unders.extend(told.under.strip_prefix("tape about ").map(|fat| format!("tape ~{fat}")));
    unders.extend(told.under.strip_suffix(" this week").map(str::to_owned));
    unders.extend(told.under.strip_suffix(" today").map(str::to_owned));
    if told.under.is_empty() {
        unders = change.into_iter().collect();
    }
    let mut from = area.x;
    if let Some(text) = fitting(canvas, area.width, &unders) {
        let has_way = measure.is_some_and(|measure| measure.target.is_some());
        let color = match measure.filter(|_| has_way && !matches!(place, Place::Waist | Place::BodyFat)) {
            _ if is_very_high => palette.warn,
            Some(measure) => tone(palette, measure),
            None if told.is_good => palette.good,
            None => palette.muted,
        };
        from = canvas.text(area.x, y, text, clear(color, paper)) + 1;
    }
    let targets = match measure.and_then(|measure| measure.target) {
        Some(target) => vec![format!("target {}", trimmed(target)), format!("to {}", trimmed(target))],
        None if is_chosen && measure.is_some() && place.takes_a_target() => vec![NEW_TARGET.to_owned()],
        None => Vec::new(),
    };
    if let Some(text) = fitting(canvas, area.right() - from, &targets) {
        let start = canvas.right(area.right(), y, text, clear(palette.muted, paper));
        let asks = Asks::Target;
        screen.mark(Area::new(start, y, area.right() - start, 1), Hit::Ask(Typed { place, asks }));
    }
}

fn paint_watch(canvas: &mut Canvas<'_, '_>, label: Label, screen: &Screen) {
    let palette = canvas.palette;
    let (area, watch) = (label.area, &screen.health.watch);
    let is_chosen = screen.chosen_place() == label.place;
    let paper = if is_chosen { palette.selection } else { palette.base };
    if !watch.is_connected {
        let names = ["Connect Garmin".to_owned(), "+ Garmin".to_owned()];
        let name = fitting(canvas, area.width, &names).unwrap_or_default();
        canvas.text(area.x, area.y, name, clear(palette.accent, paper));
        return;
    }
    let color = if watch.is_a_problem { palette.warn } else { palette.muted };
    let short = if watch.is_fetching { "…" } else { &watch.short };
    let short = canvas.fit(short, area.width - 7);
    canvas.right(area.right(), area.y, &short, clear(color, paper));
    let ink = if is_chosen { palette.bright } else { palette.text };
    canvas.text(area.x, area.y, "Garmin", clear(ink, paper));
}

fn paint_unmeasured(canvas: &mut Canvas<'_, '_>, label: Label, is_chosen: bool, screen: &Screen) {
    let palette = canvas.palette;
    let (area, place) = (label.area, label.place);
    let paper = if is_chosen { palette.selection } else { palette.base };
    let new = if place.takes_a_value() { NEW } else { "none yet" };
    let start = area.right() - canvas.width_of(new);
    let name = if is_chosen { palette.bright } else { palette.muted };
    canvas.text(area.x, area.y, &title(canvas, place, start - area.x - 1), clear(name, paper));
    let ink = if place.takes_a_value() { palette.accent } else { palette.muted };
    canvas.text(start, area.y, new, clear(ink, paper));
    if place.takes_a_value() {
        let add = Typed { place, asks: Asks::Value };
        screen.mark(Area::new(start, area.y, area.right() - start, 1), Hit::Ask(add));
    }
    if area.height < 2 {
        return;
    }
    let mut x = area.x;
    for (need, text, asks) in [(NEEDS_HEIGHT, "+ height", Asks::Height), (NEEDS_SEX, "+ sex", Asks::Sex)] {
        let is_needed = match place {
            Place::BodyFat if !screen.works_out_fat() => false,
            Place::BodyFat => screen.data.health.body_fat_needs.contains(&need),
            Place::Waist => asks == Asks::Height && !screen.data.health.wellbeing.has_height(),
            _ => false,
        };
        if is_needed && x + canvas.width_of(text) <= area.right() {
            let end = canvas.text(x, area.y + 1, text, clear(palette.accent, paper));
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
        Asks::Value if !typed.place.is_one_number() => None,
        Asks::Value => measure.map(|measure| format!("was {}", trimmed(measure.value))),
        Asks::Correct(day) => Some(format!("{}", day.strftime("of %-d %b"))),
        Asks::Target => {
            measure.and_then(|measure| measure.target).map(|target| format!("was {}", trimmed(target)))
        }
        Asks::Height => None,
        Asks::Sex => Some("m or f".to_owned()),
    };
    let whole = match typed.asks {
        Asks::Target => format!("{} target", typed.place.title()),
        Asks::Value | Asks::Correct(_) => typed.place.title().to_owned(),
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
        let short = before.trim_start_matches("was ").trim_start_matches("of ").to_owned();
        if let Some(text) = fitting(canvas, area.right() - after, &[before, short]) {
            canvas.right(area.right(), area.y, text, clear(palette.muted, paper));
        }
    }
    super::paint_field(canvas, field_area(label, typed), &screen.unit_typed(typed));
}
