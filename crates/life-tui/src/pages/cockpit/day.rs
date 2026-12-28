use crate::canvas::{Area, Canvas, Ink};
use crate::cockpit::{DayLeft, OnCockpit, Told, share_of_day};
use crate::dial::{Arc, Band, Dial, Needle};
use crate::panel::big_number;
use crate::pixels::Squares;
use crate::screen::{Hit, RowId, Screen};
use crate::theme::Palette;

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
    Dial { arc: arc(columns), bands, needle: Some(needle), paper: palette.base, is_plain }
}

fn paint_dial(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, day: &DayLeft) {
    let dial = dial(canvas.palette, day, area.width, screen.squares == Squares::Joined);
    let arc = dial.arc;
    screen.cockpit.dials.get(dial, Dial::draw).paint(canvas, area);
    for row in 0..area.height {
        let mut column = 0;
        while column < area.width {
            let hit = hit_at(arc, day, column, row);
            let start = column;
            while column < area.width && hit_at(arc, day, column, row) == hit {
                column += 1;
            }
            if let Some(hit) = hit {
                screen.mark(Area::new(area.x + start, area.y + row, column - start, 1), hit);
            }
        }
    }
}

fn hit_at(arc: Arc, day: &DayLeft, column: i32, row: i32) -> Option<Hit> {
    let share = arc.share_of_cell(column, row)?;
    let is_here = |from: i32, to: i32| (share_of_day(from)..=share_of_day(to)).contains(&share);
    let mut on_the_dial = day.planned.iter().rev().filter(|one| one.is_on_the_dial());
    Some(hit_of(
        on_the_dial.find(|one| is_here(one.from, one.drawn_to)).and_then(|one| one.reference.as_ref()),
    ))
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
    let is_clear = |hour: &i32| (share_of_day(hour * 60) - share_of_day(day.now)).abs() > AROUND_THE_NEEDLE;
    for hour in HOURS_TOLD.into_iter().filter(is_clear) {
        let (column, row) = arc(area.width).cell_at(share_of_day(hour * 60), 2.2);
        canvas.text(area.x + column - 1, area.y + row, &format!("{hour:02}"), Ink::new(palette.muted));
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
