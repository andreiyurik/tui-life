use super::{Columns, bars_on, hidden_on, is_target, paint_bar, paint_line_of_help, paint_plan_line};
use crate::canvas::{Area, Canvas, Ink};
use crate::pages::small_month::{is_same_month, paint_day_in_words, paint_name};
use crate::screen::{Hit, Screen};
use crate::tasks::Column;
use crate::theme::Rgb;
use crate::timegrid::Place;
use jiff::civil::{Date, Weekday};

const DAYS: usize = 7;
const LEAST_ROWS_WITH_A_GAP: i32 = 6;
const LEAST_ROWS_BESIDE_A_LINE: i32 = 3;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let chosen = screen.calendar.day;
    let days = screen.calendar.visible_days();
    let weeks = (days.len() / DAYS) as i32;
    let columns = Columns { left: area.x, width: area.width + 1, count: DAYS as i32 };
    let has_line = (area.height - 2) / weeks >= LEAST_ROWS_BESIDE_A_LINE;
    let rows = (area.height - 1 - i32::from(has_line)) / weeks;
    let is_row_spare = area.height > 1 + i32::from(has_line) + weeks * rows;
    let area = Area { y: area.y + i32::from(is_row_spare), ..area };
    for index in 0..DAYS {
        paint_name(canvas, columns.x(index), area.y, columns.narrowest(), index);
    }
    for (week, days) in (0..weeks).zip(days.chunks(DAYS)) {
        let height = if rows >= LEAST_ROWS_WITH_A_GAP { rows - 1 } else { rows };
        let top = area.y + 1 + week * rows;
        paint_week(canvas, (top, height), screen, (days, columns));
        for (index, day) in days.iter().enumerate() {
            let cell = columns.cell(index, top, rows);
            screen.mark(Area { width: cell.width + 1, ..cell }, Hit::Place(Place::Day(*day)));
        }
    }
    if has_line {
        let line = Area::new(area.x + 1, area.y + 1 + weeks * rows, area.width - 2, 1);
        if days.iter().any(|day| screen.things_on(*day).next().is_some()) {
            let told = screen.hovered_day.unwrap_or(chosen);
            paint_day_in_words(canvas, line, told, &screen.in_order_on(told));
            screen.mark(line, Hit::More(told));
        } else {
            let texts = [
                "Choose a day and press a to plan something, Enter opens the day",
                "Press a to plan something",
            ];
            paint_line_of_help(canvas, line, &texts);
        }
    }
}

fn paper_of(canvas: &Canvas<'_, '_>, screen: &Screen, day: Date) -> Rgb {
    let palette = canvas.palette;
    let page = &screen.calendar;
    let calm = match day.weekday() {
        _ if !is_same_month(day, page.month()) => palette.base.mix(palette.raised, 0.35),
        Weekday::Saturday | Weekday::Sunday => palette.base.mix(palette.raised, 0.7),
        _ => palette.raised,
    };
    match () {
        () if is_target(screen, day) => palette.raised.mix(palette.accent, 0.25),
        () if screen.draft.is_some() => calm,
        () if day == page.day && page.thing.is_none() && page.column == Column::Tasks => palette.selection,
        () if day == page.day => palette.selection.mix(palette.raised, 0.55),
        () => calm,
    }
}

fn paint_week(
    canvas: &mut Canvas<'_, '_>,
    (top, height): (i32, i32),
    screen: &Screen,
    (days, columns): (&[Date], Columns),
) {
    let palette = canvas.palette;
    let room = height - 1;
    let bars = bars_on(days, |day| screen.in_order_on(day));
    for (index, day) in days.iter().enumerate() {
        let place = columns.cell(index, top, height);
        canvas.fill(place, paper_of(canvas, screen, *day));
        if *day == screen.calendar.day {
            screen.chosen_place.set(Some(place));
        }
        let is_inside = is_same_month(*day, screen.calendar.month());
        let format = if day.day() == 1 && columns.narrowest() >= 9 { "%-d %b" } else { "%-d" };
        let number = format!(" {} ", day.strftime(format));
        if *day == screen.data.today.day {
            canvas.fill(Area::new(place.x, place.y, canvas.width_of(&number), 1), palette.accent);
            canvas.text(place.x, place.y, &number, Ink::new(palette.on(palette.accent)).bold());
        } else {
            let color = if is_inside { palette.text } else { palette.muted };
            canvas.text(place.x, place.y, &number, Ink::new(color));
        }
        let hidden = hidden_on(&bars, index, room);
        if hidden > 0 {
            let more = [format!("+{hidden} more"), format!("+{hidden}")];
            let free = place.width - canvas.width_of(&number) - 1;
            let more = more.iter().find(|more| canvas.width_of(more) <= free).unwrap_or(&more[1]);
            let start = canvas.right(place.right() - 1, place.y, more, Ink::new(palette.accent));
            screen.mark(Area::new(start, place.y, place.right() - start, 1), Hit::More(*day));
        }
    }
    for bar in bars.iter().filter(|bar| bar.row < room) {
        let y = top + 1 + bar.row;
        if bar.plan.last_day.is_some() {
            paint_bar(canvas, y, screen, bar, (days, columns));
        } else {
            let area = columns.cell(bar.first, y, 1);
            paint_plan_line(canvas, area, screen, bar.plan, days[bar.first]);
        }
    }
}
