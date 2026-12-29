use super::is_target;
use crate::canvas::{Area, Canvas, Ink};
use crate::pages::small_month::{first_cell, paint_day_in_words};
use crate::screen::{Hit, Screen};
use crate::theme::{Palette, Rgb};
use crate::timegrid::Place;
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::series::days_between;

const CELL: i32 = 3;
const MONTH_WIDTH: i32 = 7 * CELL;
const MONTH_HEIGHT: i32 = 7;
const WAYS_TO_STAND: [i32; 3] = [6, 4, 3];
const LABEL: i32 = 4;
const MOST_DAYS: i32 = 31;
const DAYS_WITH_A_NUMBER: [i32; 7] = [1, 5, 10, 15, 20, 25, 30];

fn months_beside(area: Area) -> Option<i32> {
    WAYS_TO_STAND.into_iter().find(|columns| {
        let rows = 12 / columns;
        columns * (MONTH_WIDTH + 1) <= area.width && rows * (MONTH_HEIGHT + 1) < area.height
    })
}

fn depth(count: usize) -> f32 {
    match count {
        0 => 0.0,
        1 => 0.16,
        2..=3 => 0.3,
        4..=5 => 0.46,
        _ => 0.64,
    }
}

fn paper_of(palette: Palette, screen: &Screen, day: Date) -> Rgb {
    let page = &screen.calendar;
    let calm = palette.raised.mix(palette.cool, depth(screen.things_on(day).count()));
    match () {
        () if is_target(screen, day) => palette.raised.mix(palette.accent, 0.5),
        () if day == page.day => palette.selection.mix(palette.accent, 0.35),
        () => calm,
    }
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let first = screen.calendar.day.first_of_year();
    let months = first.series(1.month()).take(12);
    let columns = months_beside(area);
    screen.calendar.stand_as_a_strip(columns.is_none());
    let bottom = match columns {
        Some(columns) => {
            let rows = 12 / columns;
            let width = area.width / columns;
            let height = ((area.height - 2) / rows).min(MONTH_HEIGHT + 3);
            for (index, month) in months.enumerate() {
                let (row, column) = (index as i32 / columns, index as i32 % columns);
                let place =
                    Area::new(area.x + column * width, area.y + 1 + row * height, MONTH_WIDTH, height);
                paint_month(canvas, place, screen, month);
            }
            area.y + 1 + rows * height
        }
        None => {
            let cell = ((area.width - LABEL) / MOST_DAYS).clamp(2, CELL);
            for day in DAYS_WITH_A_NUMBER {
                let x = area.x + LABEL + (day - 1) * cell;
                canvas.text(x, area.y + 1, &day.to_string(), Ink::new(canvas.palette.muted));
            }
            for (index, month) in months.enumerate() {
                let line = Area::new(area.x, area.y + 2 + index as i32, LABEL + MOST_DAYS * cell, 1);
                paint_strip(canvas, line, screen, month, cell);
            }
            area.y + 15
        }
    };
    if bottom < area.bottom() {
        let told = screen.hovered_day.unwrap_or(screen.calendar.day);
        paint_day_in_words(
            canvas,
            Area::new(area.x + 1, bottom, area.width - 2, 1),
            told,
            &screen.in_order_on(told),
        );
    }
}

fn name_ink(palette: Palette, screen: &Screen, month: Date) -> Ink {
    let today = screen.data.today.day.first_of_month();
    let chosen = screen.calendar.day.first_of_month();
    match () {
        () if month == today => Ink::new(palette.accent).bold(),
        () if month == chosen => Ink::new(palette.bright).bold(),
        () => Ink::new(palette.muted),
    }
}

fn paint_month(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, month: Date) {
    let palette = canvas.palette;
    let name = month.strftime("%B").to_string();
    canvas.text(area.x + 1, area.y, &name, name_ink(palette, screen, month));
    let first = first_cell(month);
    for day in month.series(1.day()).take(month.days_in_month() as usize) {
        let at = days_between(first, day) as i32;
        let cell = Area::new(area.x + at % 7 * CELL, area.y + 1 + at / 7, CELL, 1);
        if day == screen.calendar.day {
            screen.chosen_place.set(Some(cell));
        }
        let paper = paper_of(palette, screen, day);
        let is_free = screen.things_on(day).next().is_none();
        canvas.fill(cell, paper);
        let ink = match () {
            () if day == screen.data.today.day => {
                canvas.fill(cell, palette.accent);
                Ink::new(palette.on(palette.accent)).bold()
            }
            () if is_free && day != screen.calendar.day => Ink::new(palette.muted),
            () => Ink::new(palette.on(paper)),
        };
        canvas.text(cell.x, cell.y, &format!("{:>2}", day.day()), ink);
        screen.mark(cell, Hit::Place(Place::Day(day)));
    }
    screen.mark(Area::new(area.x, area.y, area.width, 1), Hit::Place(Place::Day(month)));
}

fn paint_strip(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, month: Date, width: i32) {
    let palette = canvas.palette;
    let name = month.strftime("%b").to_string();
    canvas.text(line.x, line.y, &name, name_ink(palette, screen, month));
    for day in month.series(1.day()).take(month.days_in_month() as usize) {
        let cell = Area::new(line.x + LABEL + (i32::from(day.day()) - 1) * width, line.y, width, 1);
        let is_today = day == screen.data.today.day;
        if day == screen.calendar.day {
            screen.chosen_place.set(Some(cell));
        }
        let paper = if is_today { palette.accent } else { paper_of(palette, screen, day) };
        canvas.fill(cell, paper);
        if day == screen.calendar.day || is_today {
            let number = format!("{:>2}", day.day());
            canvas.text(cell.x, cell.y, &number, Ink::new(palette.on(paper)).bold());
        }
        screen.mark(cell, Hit::Place(Place::Day(day)));
    }
    screen.mark(Area::new(line.x, line.y, LABEL, 1), Hit::Place(Place::Day(month)));
}
