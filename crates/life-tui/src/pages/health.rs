use super::{TWO_COLUMNS_FROM, side_by_side};
use crate::canvas::{Area, Canvas, Ink};
use crate::chart::{self, Plot};
use crate::list::{self, Item};
use crate::panel::{big_number, fact, panel, told_fact};
use crate::screen::{RowId, Screen};
use jiff::civil::Date;
use life_core::capture::trimmed;
use life_core::health::{BODY_FAT, MeasureNow};
use life_core::money::capitalized;
use life_core::series::days_between;
use life_core::text::{signed, value_text};

const FACTS_HEIGHT: i32 = 5;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_empty = screen.rows().is_empty();
    if is_empty {
        paint_start(canvas, area);
        return;
    }
    if area.width < TWO_COLUMNS_FROM {
        paint_measures(canvas, area, screen);
        return;
    }
    let [left, right] = side_by_side(area, [44, 56]);
    paint_measures(canvas, left, screen);
    let selected = match screen.selected() {
        Some(RowId::Measure(name)) => screen.measure(name),
        _ => screen.data.health.weight.as_ref(),
    };
    if let Some(measure) = selected {
        paint_measure(canvas, right, screen, measure);
    }
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area) {
    let inner = panel(canvas, area, "Health", "", false);
    let mut y = inner.y;
    for (label, text) in [
        ("Weight", "Press a and type weight 82.4, then target weight 78"),
        ("Tape", "waist 90, neck 38 and any of hips, chest, arm, thigh. Life reminds you every 2 weeks."),
        ("Body fat", "Life calculates it from height 180, sex male, waist and neck. Or type bodyfat 18."),
    ] {
        y = told_fact(canvas, inner, y, label, text) + 1;
    }
}

fn due_text(what: &str, due: Date, today: Date) -> String {
    match days_between(today, due) {
        ..=0 => format!("{what} now"),
        1 => format!("{what} tomorrow"),
        days => format!("{what} in {days} days"),
    }
}

fn paint_measures(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let health = &screen.data.health;
    let today = screen.data.today.day;
    let inner = panel(canvas, area, "Body", "since last time, target", true);
    let mut items: Vec<Item<'_>> = Vec::new();
    let mut add = |measure: &MeasureNow| {
        let measure = measure.clone();
        items.push(Item::tall(RowId::Measure(measure.name.clone()), 2, move |canvas, line| {
            paint_row(canvas, line, &measure, today);
        }));
        items.push(Item::Gap);
    };
    health.weight.iter().chain(&health.body_fat).for_each(&mut add);
    health.tape.iter().for_each(&mut add);
    if !health.body_fat_needs.is_empty() {
        items.push(Item::Heading(format!("Body fat still needs: {}", health.body_fat_needs.join(", "))));
    }
    let due = [("Weigh", health.weigh_due), ("Measure with the tape", health.tape_due)];
    for (what, due) in due {
        if let Some(due) = due {
            items.push(Item::Heading(due_text(what, due, today)));
        }
    }
    list::paint(canvas, inner, screen, &items);
}

fn paint_row(canvas: &mut Canvas<'_, '_>, line: Area, measure: &MeasureNow, today: Date) {
    let palette = canvas.palette;
    let name = capitalized(&measure.name);
    let after = canvas.text(line.x, line.y, &name, Ink::new(palette.bright)) + 2;
    let end = canvas.right(
        line.right(),
        line.y,
        &value_text(measure.value, &measure.unit),
        Ink::new(palette.bright).bold(),
    ) - 2;
    if let Some(change) = measure.since_last.filter(|change| *change != 0.0) {
        let color = match measure.moves_toward_target(change) {
            Some(true) => palette.good,
            Some(false) => palette.warn,
            None => palette.muted,
        };
        let text = signed(change);
        if end - canvas.width_of(&text) > after {
            canvas.right(end, line.y, &text, Ink::new(color));
        }
    }
    let aside = match measure.target {
        Some(target) if measure.moves_toward_target(1.0).is_some() => format!("target {}", trimmed(target)),
        Some(_) => "on target".to_owned(),
        None => match days_between(measure.day, today) {
            0 => "today".to_owned(),
            1 => "yesterday".to_owned(),
            days => format!("{days} days ago"),
        },
    };
    let end = canvas.right(line.right(), line.y + 1, &aside, Ink::new(palette.muted)) - 2;
    let spark = Area::new(line.x, line.y + 1, end - line.x, 1);
    paint_line(canvas, spark, measure, today);
}

fn plot(canvas: &Canvas<'_, '_>, measure: &MeasureNow, today: Date) -> Plot<'static> {
    let color = match measure.per_week.and_then(|pace| measure.moves_toward_target(pace)) {
        Some(true) => canvas.palette.good,
        Some(false) => canvas.palette.warn,
        None => canvas.palette.cool,
    };
    let from = measure.points.first().map_or(today, |(day, _)| *day);
    Plot { points: &[], from, to: today, guide: None, level: None, color }
}

fn paint_line(canvas: &mut Canvas<'_, '_>, area: Area, measure: &MeasureNow, today: Date) {
    let plot = Plot { points: &measure.points, ..plot(canvas, measure, today) };
    chart::trend(canvas, area, &plot);
}

fn paint_measure(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, measure: &MeasureNow) {
    let today = screen.data.today.day;
    let is_calculated = measure.name == BODY_FAT && screen.data.health.body_fat_is_calculated;
    let aside = if is_calculated { "calculated from the tape" } else { "" };
    let inner = panel(canvas, area, &capitalized(&measure.name), aside, false);
    let palette = canvas.palette;
    let after = big_number(
        canvas,
        inner.x,
        inner.y,
        &trimmed(measure.value),
        palette.bright,
        palette.bright.mix(palette.accent, 0.55),
    );
    let after = canvas.text(after + 1, inner.y + 2, &measure.unit, Ink::new(palette.muted)) + 3;
    let room = inner.right() - after;
    let to_go = measure.target.map(|target| match measure.moves_toward_target(1.0) {
        None => format!("You are on your target of {}", value_text(target, &measure.unit)),
        Some(_) => {
            let left = value_text((target - measure.value).abs(), &measure.unit);
            format!("{left} to go to {}", value_text(target, &measure.unit))
        }
    });
    let hint = format!("Press a: target {} {}", measure.name, trimmed(measure.value.floor()));
    canvas.hint(after, inner.y, &canvas.fit(&to_go.unwrap_or(hint), room), Ink::new(palette.bright));
    if let Some(pace) = measure.per_week {
        let text = format!("{} {} a week", signed(pace), measure.unit);
        canvas.text(after, inner.y + 1, &canvas.fit(&text, room), Ink::new(palette.muted));
    }
    let chart_height = (inner.height - 4 - FACTS_HEIGHT).clamp(0, 28);
    if chart_height >= 5 {
        let plot = Plot { points: &measure.points, level: measure.target, ..plot(canvas, measure, today) };
        let chart = Area::new(inner.x, inner.y + 4, inner.width, chart_height);
        chart::labelled_trend(canvas, chart, &plot, trimmed);
    }
    let mut y = inner.y + 4 + if chart_height >= 5 { chart_height + 1 } else { 0 };
    if let (Some(change), Some((first, _))) = (measure.since_first, measure.points.first()) {
        let text = format!("{} {} since {}", signed(change), measure.unit, first.strftime("%-d %B %Y"));
        y = fact(canvas, inner, y, "Change", &text);
    }
    if let Some(day) = measure.reaches_on {
        let text = format!("At this pace you reach your target on {}", day.strftime("%-d %B %Y"));
        y = fact(canvas, inner, y, "Forecast", &text);
    }
    if is_calculated {
        fact(
            canvas,
            inner,
            y,
            "Accuracy",
            "About 3 points either way, so trust the direction, not the number",
        );
    }
}
