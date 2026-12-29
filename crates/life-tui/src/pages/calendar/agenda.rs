use super::{fill_of, is_chosen, is_target, mark_plan, paint_line_of_help, sign_ink, sign_of, title_ink};
use crate::canvas::{Area, Canvas, Ink};
use crate::details::settled;
use crate::list::REPEATS;
use crate::panel::card;
use crate::screen::{Hit, Screen};
use crate::tasks::Column;
use crate::timegrid::{Place, later};
use jiff::civil::Date;
use life_core::calendar::{Plan, PlanKind};
use life_core::series::days_between;

const SIDE: i32 = 3;
const DAY_WIDTH: i32 = 13;
const DAY_WIDTH_WITH_DISTANCE: i32 = 25;
const TIME_WIDTH: i32 = 13;
const ROOM_FOR_DISTANCE: i32 = 80;
const ROOM_FOR_LISTS: i32 = 60;

enum Row<'a> {
    Gap,
    Free { first: Date, count: i64 },
    Nothing(Date),
    Thing { day: Date, plan: &'a Plan, is_first: bool },
}

fn rows<'a>(screen: &'a Screen, days: &[Date]) -> Vec<Row<'a>> {
    let mut rows = Vec::new();
    let mut free: Option<(Date, i64)> = None;
    let is_told = |day: Date| day == screen.data.today.day || day == screen.calendar.day;
    for day in days {
        let plans = screen.in_order_on(*day);
        if plans.is_empty() && !is_told(*day) {
            free = Some(free.map_or((*day, 1), |(first, count)| (first, count + 1)));
            continue;
        }
        if let Some((first, count)) = free.take() {
            rows.extend([Row::Free { first, count }, Row::Gap]);
        }
        if plans.is_empty() {
            rows.push(Row::Nothing(*day));
        }
        let things = plans.into_iter().enumerate();
        rows.extend(things.map(|(index, plan)| Row::Thing { day: *day, plan, is_first: index == 0 }));
        rows.push(Row::Gap);
    }
    if let Some((first, count)) = free {
        rows.push(Row::Free { first, count });
    }
    rows
}

fn is_row_chosen(screen: &Screen, row: &Row<'_>) -> bool {
    let page = &screen.calendar;
    match row {
        Row::Thing { day, plan, is_first } if *day == page.day => {
            is_chosen(screen, plan) || page.thing.is_none() && *is_first
        }
        Row::Nothing(day) => *day == page.day,
        _ => false,
    }
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    card(canvas, area);
    let inner = Area::new(area.x + SIDE, area.y + 1, area.width - 2 * SIDE, area.height - 2);
    let days = screen.calendar.visible_days();
    let rows = rows(screen, &days);
    let at = rows.iter().position(|row| is_row_chosen(screen, row)).map(|at| (at as i32, at as i32 + 1));
    let scroll = &screen.calendar.scrolls[Column::Tasks as usize];
    let offset = settled(scroll, inner.height, rows.len() as i32, at);
    let day_width = if inner.width >= ROOM_FOR_DISTANCE { DAY_WIDTH_WITH_DISTANCE } else { DAY_WIDTH };
    for (y, row) in (inner.y..inner.bottom()).zip(rows.iter().skip(offset as usize)) {
        let line = Area::new(inner.x, y, inner.width, 1);
        let rest = Area::new(inner.x + day_width, y, inner.width - day_width, 1);
        match row {
            Row::Gap => {}
            Row::Free { first, count } => {
                let last = later(*first, count - 1);
                let text = match count {
                    1 => format!("{} is free", first.strftime("%a %-d %b")),
                    _ => {
                        format!("{} to {} are free", first.strftime("%a %-d %b"), last.strftime("%a %-d %b"))
                    }
                };
                canvas.text(
                    rest.x,
                    y,
                    &canvas.fit(&text, rest.width),
                    Ink::new(palette.faint.mix(palette.muted, 0.6)),
                );
                screen.mark(line, Hit::Place(Place::Day(*first)));
            }
            Row::Nothing(day) => {
                if is_row_chosen(screen, row) || is_target(screen, *day) {
                    screen.chosen_place.set(Some(line));
                    canvas.fill(Area::new(line.x - 2, y, line.width + 4, 1), palette.selection);
                }
                paint_day(canvas, line, screen, *day, day_width);
                canvas.text(rest.x, y, "Nothing planned", Ink::new(palette.muted));
                screen.mark(line, Hit::Place(Place::Day(*day)));
            }
            Row::Thing { day, plan, is_first } => {
                if is_row_chosen(screen, row) {
                    screen.chosen_place.set(Some(line));
                    let is_active = screen.calendar.column == Column::Tasks;
                    let paper = palette.selection.mix(palette.raised, if is_active { 0.0 } else { 0.55 });
                    canvas.fill(Area::new(line.x - 2, y, line.width + 4, 1), paper);
                } else if is_target(screen, *day) {
                    let paper = palette.raised.mix(palette.accent, 0.25);
                    canvas.fill(Area::new(line.x - 2, y, line.width + 4, 1), paper);
                }
                if *is_first || y == inner.y {
                    paint_day(canvas, line, screen, *day, day_width);
                }
                paint_thing(canvas, rest, screen, plan, *day);
                screen.mark(Area::new(line.x, y, day_width, 1), Hit::Place(Place::Day(*day)));
                mark_plan(screen, rest, plan, *day);
            }
        }
    }
    let has_things = rows.iter().any(|row| matches!(row, Row::Thing { .. }));
    if !has_things {
        let line = Area::new(inner.x, inner.y + rows.len() as i32 + 1, inner.width, 1);
        let texts = ["The coming weeks are free. Press a to plan something", "Press a to plan something"];
        paint_line_of_help(canvas, line, &texts);
    }
    let muted = Ink::new(palette.muted);
    if offset > 0 {
        canvas.right(inner.right() + 2, inner.y, "↑", muted);
        screen.mark(Area::new(inner.right(), inner.y, 2, 1), Hit::Hours(2 - inner.height));
    }
    if offset + inner.height < rows.len() as i32 {
        canvas.right(inner.right() + 2, inner.bottom() - 1, "↓", muted);
        screen.mark(Area::new(inner.right(), inner.bottom() - 1, 2, 1), Hit::Hours(inner.height - 2));
    }
}

fn paint_day(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, day: Date, width: i32) {
    let palette = canvas.palette;
    let is_today = day == screen.data.today.day;
    let (name, number) = if is_today {
        (palette.accent, Ink::new(palette.accent).bold())
    } else {
        (palette.muted, Ink::new(palette.bright).bold())
    };
    let x = canvas.text(line.x, line.y, &day.strftime("%a").to_string(), Ink::new(name)) + 1;
    let x = canvas.text(x, line.y, &day.strftime("%-d %b").to_string(), number) + 2;
    if width >= DAY_WIDTH_WITH_DISTANCE {
        canvas.text(x, line.y, &screen.distance_in_words(day), Ink::new(palette.muted));
    }
}

fn time_told(plan: &Plan, day: Date) -> String {
    if let Some(last) = plan.last_day {
        let at = days_between(plan.first_day, day) + 1;
        return format!("day {at} of {}", days_between(plan.first_day, last) + 1);
    }
    match (&plan.time, &plan.until) {
        (Some(time), Some(until)) => format!("{time}–{until}"),
        (Some(time), None) => time.clone(),
        (None, _) => match plan.kind {
            PlanKind::Bill => "payment".to_owned(),
            PlanKind::Deadline => "deadline".to_owned(),
            _ => String::new(),
        },
    }
}

fn paint_thing(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, plan: &Plan, day: Date) {
    let palette = canvas.palette;
    let fill = fill_of(palette, screen, plan);
    canvas.text(line.x - 1, line.y, "▎", Ink::new(fill.edge));
    canvas.text(line.x + 1, line.y, &time_told(plan, day), Ink::new(palette.muted));
    let mut x = line.x + 1 + TIME_WIDTH;
    let mut end = line.right();
    let list = plan.list.as_deref().and_then(|list| screen.data.tasks.list(list));
    if let Some(list) = list.filter(|_| line.width >= ROOM_FOR_LISTS) {
        let title = canvas.fit(&list.title, line.width / 4);
        end = canvas.right(end, line.y, &title, Ink::new(palette.of_list(list))) - 2;
    }
    if plan.repeats {
        end = canvas.right(end, line.y, REPEATS, Ink::new(palette.muted)) - 2;
    }
    x = canvas.text(x, line.y, sign_of(plan), sign_ink(palette, plan));
    let is_quiet = plan.done || plan.expected && plan.kind != PlanKind::Event;
    let color = if is_quiet { palette.muted } else { palette.text };
    canvas.text(x, line.y, &canvas.fit(&plan.text, end - x), title_ink(screen, plan, color));
}
