use crate::canvas::{Area, Canvas, Ink};
use crate::cockpit::{DayLeft, OnCockpit, share_of_day};
use crate::dial::{Arc, Band, Dial, Needle};
use crate::panel::big_number;
use crate::pixels::Squares;
use crate::screen::{Hit, RowId, Screen};
use crate::theme::Palette;

const SWEEP: f32 = 200.0;
const GLOW: f32 = 0.45;
const HALF_GAP: f32 = 0.006;
const AROUND_THE_NEEDLE: f32 = 0.03;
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
    for one in &day.planned {
        let (from, to) = (share_of_day(one.from), share_of_day(one.to));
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
    let event = day.planned.iter().rev().find(|one| is_here(one.from, one.to));
    Some(match event {
        Some(event) => Hit::Row(RowId::Entry(event.reference.clone())),
        None => Hit::OnCockpit(OnCockpit::Calendar),
    })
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
    paint_large_number(canvas, area, middle, &day.in_large(true));
    canvas.centered(area, middle + 4, day.what_is_left(), Ink::new(palette.text));
    canvas.centered(area, middle + 5, &day.how_free(), Ink::new(palette.muted));
    mark_the_middle(area, (middle, middle + 5), screen);
    if let Some((event, when)) = day.next(&screen.data.today.entries) {
        let room = area.width - 14;
        let title = canvas.fit(&event.text, room - canvas.width_of(&when) - 1);
        let text = format!("{title} {when}");
        let y = area.bottom() - 1;
        let x = area.x + (area.width - canvas.width_of(&text)) / 2;
        let end = canvas.text(x, y, &text, Ink::new(palette.cool));
        screen.mark(Area::new(x, y, end - x, 1), Hit::Row(RowId::Entry(event.reference.clone())));
    }
}

pub fn paint_small(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let day = screen.day_left();
    paint_dial(canvas, area, screen, &day);
    let middle = area.y + 4;
    paint_large_number(canvas, area, middle, &day.in_large(false));
    let left = if day.is_before() { "ahead, from 6:00" } else { day.what_is_left() };
    canvas.centered(area, middle + 3, left, Ink::new(palette.text));
    let free = day.how_free().replace(" of it", "");
    canvas.centered(area, middle + 4, &free, Ink::new(palette.muted));
    mark_the_middle(area, (middle, middle + 4), screen);
}

pub fn paint_line(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let day = screen.day_left();
    let left = if day.is_before() { "ahead, from 6:00" } else { day.what_is_left() };
    let x = canvas.text(area.x + 2, area.y, &day.in_large(true), Ink::new(palette.bright).bold()) + 1;
    let end = canvas.text(x, area.y, left, Ink::new(palette.text));
    if let Some((event, when)) = day.next(&screen.data.today.entries) {
        let text = format!("{} {when}", event.text);
        if end + 3 + canvas.width_of(&text) <= area.right() {
            let start = end + 3;
            let after = canvas.text(start, area.y, &text, Ink::new(palette.cool));
            screen.mark(
                Area::new(start, area.y, after - start, 1),
                Hit::Row(RowId::Entry(event.reference.clone())),
            );
        }
    }
    let end = end.min(area.right());
    screen.mark(Area::new(area.x + 2, area.y, end - area.x - 2, 1), Hit::OnCockpit(OnCockpit::Calendar));
}
