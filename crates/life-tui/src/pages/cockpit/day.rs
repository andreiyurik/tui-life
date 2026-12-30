use super::light;
use crate::canvas::{Area, Canvas, Ink};
use crate::cockpit::OnCockpit;
use crate::dial::{Arc, Band, Body, Dial, Mark, Needle, Shape, Thread};
use crate::panel::big_number;
use crate::pixels::Squares;
use crate::screen::{Hit, RowId, Screen};
use crate::sky::{Colors, bands};
use crate::theme::Palette;
use life_core::day_left::{DayLeft, Planned, Told, share_of_day};
use life_core::light_of_day::LightOfDay;

const SWEEP: f32 = 200.0;
const GLOW: f32 = 0.45;
const HALF_GAP: f32 = 0.006;
const AROUND_THE_NEEDLE: f32 = 0.03;
const AHEAD: &str = "ahead, from 6:00";
const HOURS_TOLD: [i32; 5] = [9, 12, 15, 18, 21];

fn arc(columns: i32) -> Arc {
    Arc { columns, sweep: SWEEP, thickness: if columns >= super::LARGE_DIAL { 3.4 } else { 2.0 } }
}

pub fn rows_of(columns: i32) -> i32 {
    arc(columns).rows()
}

fn dial(palette: Palette, day: &DayLeft, columns: i32, is_plain: bool) -> Dial {
    let now = share_of_day(day.now);
    let lit = palette.accent.mix(palette.bright, 0.55);
    let mut bands = vec![
        Band::plain(0.0, now, palette.base.mix(palette.text, 0.13)),
        Band::plain(now, 1.0, palette.accent),
        Band { from: now, to: (now + GLOW).min(1.0), colors: Some((lit, palette.accent)) },
    ];
    for one in day.planned.iter().filter(|one| one.is_on_the_dial()) {
        let (from, to) = (share_of_day(one.from), share_of_day(one.drawn_to));
        let color = if one.is_over { palette.base.mix(palette.text, 0.3) } else { palette.cool };
        bands.push(Band::plain(from, to, color));
        if !one.is_over {
            bands.extend([Band::gap(from, HALF_GAP), Band::gap(to, HALF_GAP)]);
        }
    }
    let is_large = columns >= super::LARGE_DIAL;
    let needle = Needle { at: now, longer: if is_large { 1.6 } else { 0.9 }, color: palette.bright };
    let mark = Some(Mark::Needle(needle));
    Dial { arc: arc(columns), bands, thread: None, mark, paper: palette.base, is_plain }
}

fn thread_of_events(palette: Palette, day: &DayLeft, is_large: bool) -> Thread {
    let color = |is_over: bool| if is_over { palette.base.mix(palette.text, 0.3) } else { palette.cool };
    let events = day.planned.iter().filter(|one| one.is_on_the_dial());
    let band =
        |one: &Planned| Band::plain(share_of_day(one.from), share_of_day(one.drawn_to), color(one.is_over));
    let (gap, thickness) = if is_large { (0.8, 1.0) } else { (0.6, 1.1) };
    Thread { bands: events.map(band).collect(), gap, thickness }
}

fn body_of(palette: Palette, light: &LightOfDay, now: i32, is_large: bool) -> Body {
    let colors = Colors::of(palette);
    let is_golden = light.golden_hour_at(now).is_some();
    let shape = if light.daylight.is_up_at(now) { Shape::Sun } else { Shape::Moon };
    let color = match shape {
        Shape::Sun if is_golden && is_large => colors.sun_on_gold,
        Shape::Sun => colors.sun,
        Shape::Moon => colors.moon,
    };
    let (inside, radius, air) = match (is_large, shape) {
        (true, Shape::Sun) => (-1.7, 1.75, if is_golden { 0.0 } else { 0.75 }),
        (true, Shape::Moon) => (-1.7, 2.1, if is_golden { 0.0 } else { 0.75 }),
        (false, Shape::Sun) => (2.0, 1.15, 0.4),
        (false, Shape::Moon) => (2.1, 1.3, 0.3),
    };
    Body { shape, at: share_of_day(now), inside, radius, air, color }
}

fn dial_under(light: &LightOfDay, palette: Palette, day: &DayLeft, columns: i32, is_plain: bool) -> Dial {
    let is_large = columns >= super::LARGE_DIAL;
    Dial {
        arc: arc(columns),
        bands: bands(light, palette, day.now),
        thread: Some(thread_of_events(palette, day, is_large)),
        mark: Some(Mark::Body(body_of(palette, light, day.now, is_large))),
        paper: palette.base,
        is_plain,
    }
}

fn paint_dial(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, day: &DayLeft) {
    let is_plain = screen.squares == Squares::Joined;
    let dial = match &screen.cockpit.light {
        Some(light) => dial_under(light, canvas.palette, day, area.width, is_plain),
        None => dial(canvas.palette, day, area.width, is_plain),
    };
    let arc = dial.arc;
    let depth = dial.thread.as_ref().map_or(0.0, Thread::depth);
    screen.cockpit.dials.get(dial, Dial::draw).paint(canvas, area);
    for row in 0..area.height {
        let mut column = 0;
        while column < area.width {
            let hit = hit_at(arc, day, (column, row), depth);
            let start = column;
            while column < area.width && hit_at(arc, day, (column, row), depth) == hit {
                column += 1;
            }
            if let Some(hit) = hit {
                screen.mark(Area::new(area.x + start, area.y + row, column - start, 1), hit);
            }
        }
    }
}

fn hit_at(arc: Arc, day: &DayLeft, (column, row): (i32, i32), depth: f32) -> Option<Hit> {
    let share = arc.share_of_cell_within(column, row, depth)?;
    let is_here = |from: i32, to: i32| (share_of_day(from)..=share_of_day(to)).contains(&share);
    let mut on_the_dial = day.planned.iter().rev().filter(|one| one.is_on_the_dial());
    let event = on_the_dial.find(|one| is_here(one.from, one.drawn_to));
    let is_on_the_ring = arc.share_of_cell(column, row).is_some();
    (is_on_the_ring || event.is_some()).then(|| hit_of(event.and_then(|one| one.reference.as_ref())))
}

fn hit_of(event: Option<&String>) -> Hit {
    match event {
        Some(event) => Hit::Row(RowId::Entry(event.clone())),
        None => Hit::OnCockpit(OnCockpit::Calendar),
    }
}

fn told(event: &Told) -> String {
    format!("{} {}", event.title, event.when)
}

fn events_that_fit(canvas: &Canvas<'_, '_>, day: &DayLeft, room: i32) -> Option<(Vec<Told>, i32)> {
    let width =
        |events: &[Told]| events.iter().map(|event| canvas.width_of(&told(event)) + 2).sum::<i32>() - 2;
    let mut kinds = day.next();
    let last = kinds.pop()?;
    let events = kinds.into_iter().find(|events| width(events) <= room).unwrap_or(last);
    let width = width(&events);
    Some((events, width))
}

fn paint_events(
    canvas: &mut Canvas<'_, '_>,
    (mut x, y): (i32, i32),
    room: i32,
    events: &[Told],
    screen: &Screen,
) {
    let ink = Ink::new(canvas.palette.cool);
    for (at, event) in events.iter().enumerate() {
        if at > 0 {
            x = canvas.text(x, y, ", ", Ink::new(canvas.palette.muted));
        }
        let title = match events {
            [_] => canvas.fit(&event.title, room - canvas.width_of(&event.when) - 1),
            _ => event.title.clone(),
        };
        let start = x;
        x = canvas.text(x, y, &format!("{title} {}", event.when), ink);
        screen.mark(Area::new(start, y, x - start, 1), hit_of(event.reference.as_ref()));
    }
}

fn paint_large_number(canvas: &mut Canvas<'_, '_>, area: Area, y: i32, text: &str) {
    let palette = canvas.palette;
    let width = crate::bigtext::width(text).unwrap_or_default() as i32;
    let x = area.x + (area.width - width) / 2;
    big_number(canvas, x, y, text, palette.bright, palette.bright.mix(palette.accent, 0.55));
}

fn mark_the_middle(area: Area, (first, last): (i32, i32), screen: &Screen) {
    let width = area.width / 2;
    let x = area.x + (area.width - width) / 2;
    screen.mark(Area::new(x, first, width, last - first + 1), Hit::OnCockpit(OnCockpit::Calendar));
}

pub fn paint_large(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let day = screen.day_left();
    paint_dial(canvas, area, screen, &day);
    let is_open = screen.is_light_open();
    let is_clear = |hour: &i32| {
        let is_beside = !is_open || *hour == 15;
        is_beside && (share_of_day(hour * 60) - share_of_day(day.now)).abs() > AROUND_THE_NEEDLE
    };
    let inside = if screen.cockpit.light.is_some() { 3.0 } else { 2.2 };
    for hour in HOURS_TOLD.into_iter().filter(is_clear) {
        let (column, row) = arc(area.width).cell_at(share_of_day(hour * 60), inside);
        canvas.text(area.x + column - 1, area.y + row, &format!("{hour:02}"), Ink::new(palette.muted));
    }
    if is_open {
        let above = (area.height - light::ROWS_WITH_AIR) / 2 + 3;
        let x = area.x + (area.width - light::WIDTH) / 2 + 1;
        let sheet = Area::new(x, area.y + above, light::WIDTH, light::ROWS_WITH_AIR);
        light::paint_sheet(canvas, sheet, screen, true);
        return;
    }
    let middle = area.y + area.height / 2;
    paint_large_number(canvas, area, middle, &day.in_large());
    canvas.centered(area, middle + 4, day.what_is_left(), Ink::new(palette.text));
    canvas.centered(area, middle + 5, &day.how_free(), Ink::new(palette.muted));
    mark_the_middle(area, (middle, middle + 5), screen);
    let room = area.width - 14;
    if let Some((events, width)) = events_that_fit(canvas, &day, room) {
        let x = area.x + (area.width - width.min(room)) / 2;
        paint_events(canvas, (x, area.bottom() - 1), room, &events, screen);
    }
}

pub fn paint_small(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let day = screen.day_left();
    paint_dial(canvas, area, screen, &day);
    let middle = area.y + 4;
    let (hours, minutes) = day.hours_and_minutes();
    let taken = if minutes.is_empty() { 0 } else { canvas.width_of(&minutes) + 1 };
    paint_large_number(canvas, Area { width: area.width - taken, ..area }, middle, &hours);
    let wide = crate::bigtext::width(&hours).unwrap_or_default() as i32;
    let after = area.x + (area.width - taken - wide) / 2 + wide + 1;
    canvas.text(after, middle + 1, &minutes, Ink::new(palette.bright).bold());
    let left = if day.is_before() { AHEAD } else { day.what_is_left() };
    canvas.centered(area, middle + 3, left, Ink::new(palette.text));
    let free = day.how_free().replace(" of it", "");
    canvas.centered(area, middle + 4, &free, Ink::new(palette.muted));
    mark_the_middle(area, (middle, middle + 4), screen);
}

pub fn paint_line(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let day = screen.day_left();
    let left = if day.is_before() { AHEAD } else { day.what_is_left() };
    let x = canvas.text(area.x + 2, area.y, &day.in_large(), Ink::new(palette.bright).bold()) + 1;
    let end = canvas.text(x, area.y, left, Ink::new(palette.text));
    let room = area.right() - end - 3;
    if let Some((events, _)) = events_that_fit(canvas, &day, room).filter(|(_, width)| *width <= room) {
        paint_events(canvas, (end + 3, area.y), room, &events, screen);
    }
    let end = end.min(area.right());
    screen.mark(Area::new(area.x + 2, area.y, end - area.x - 2, 1), Hit::OnCockpit(OnCockpit::Calendar));
}
