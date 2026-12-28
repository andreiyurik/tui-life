use super::{color_of_group, ink_of_title, nothing_here, paint_ends, paint_row};
use crate::calendar::{Draft, LEAST_DAYS_WIDTH, WAITING_WIDTH, Way};
use crate::canvas::{Area, Canvas, Ink};
use crate::details::settled;
use crate::list::REPEATS;
use crate::pages::calendar::hue;
use crate::pages::calendar::waiting::{Head, paint_head, paint_task_to_plan};
use crate::panel::card;
use crate::screen::{Hit, RowId, Screen};
use crate::tasks::{Column, TaskRow};
use crate::theme::Weight;
use crate::timegrid::Place;
use jiff::civil::{Date, Weekday};
use life_core::action::When;
use life_core::arrange::GroupKey;
use life_core::calendar::PlanKind;
use life_core::timeline::{Bar, Scale, TitlePlace, Window, is_weekend};
use life_core::today::Entry;

const HEAD: i32 = 2;
const GAP: i32 = 2;
const ARROWS: &str = "‹  ›";
const LEAST_MONTH: i32 = 4;

pub struct Parts {
    pub days: Option<Area>,
    pub waiting: Option<Area>,
}

pub fn parts(area: Area, shows_waiting: bool, is_among_waiting: bool) -> Parts {
    let days = area.width - WAITING_WIDTH;
    match () {
        () if !shows_waiting => Parts { days: Some(area), waiting: None },
        () if days >= LEAST_DAYS_WIDTH => Parts {
            days: Some(Area { width: days, ..area }),
            waiting: Some(Area::new(area.x + days + GAP, area.y, WAITING_WIDTH - GAP, area.height)),
        },
        () if is_among_waiting => Parts { days: None, waiting: Some(area) },
        () => Parts { days: Some(area), waiting: None },
    }
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    screen.tasks.timeline.has_room_to_plan.set(area.width - WAITING_WIDTH >= LEAST_DAYS_WIDTH);
    let shows_waiting = screen.tasks.views.timeline().shows_to_plan;
    let Parts { days, waiting } = parts(area, shows_waiting, screen.tasks.is_among_waiting());
    if let Some(area) = waiting {
        paint_waiting(canvas, area, screen, days.is_none());
    }
    if let Some(area) = days {
        paint_days(canvas, area, screen);
    }
}

fn paint_waiting(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, is_alone: bool) {
    let page = &screen.tasks;
    let from = page.waiting_from();
    let rows = page.rows.get(from + 1..).unwrap_or_default();
    let is_active = page.is_among_waiting() && page.column == Column::Tasks;
    let list = paint_head(canvas, area, screen, Head { count: rows.len(), is_active, is_alone });
    let place = page.place_of_task().and_then(|at| at.checked_sub(from + 1));
    let place = place.map(|at| (at as i32, at as i32 + 1));
    let offset = settled(&page.timeline.waiting, list.height, rows.len() as i32, place);
    for (y, row) in (list.y..list.bottom()).zip(rows.iter().skip(offset as usize)) {
        let Some(entry) = row.task().and_then(|task| screen.entry(task)) else { continue };
        let id = RowId::Entry(entry.reference.clone());
        let line = Area::new(list.x, y, list.width, 1);
        paint_row(canvas, line, screen, Column::Tasks, page.task_at.as_ref() == Some(&id));
        paint_task_to_plan(canvas, line, screen, entry, page.marked.contains(&entry.reference));
        screen.mark_row(Area::new(line.x - 2, y, line.width + 4, 1), id);
    }
    paint_ends(canvas, list, offset, rows.len() as i32);
    screen.mark(area, Hit::Place(Place::ToPlan));
}

fn paint_axis(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, window: Window) {
    let palette = canvas.palette;
    let today = screen.data.today.day;
    let muted = Ink::new(palette.muted);
    let mut end = area.right();
    let start = canvas.right(end, area.y, ARROWS, Ink::new(palette.text));
    screen.mark(Area::new(start - 1, area.y, 2, 1), Hit::Period(-1));
    screen.mark(Area::new(end - 1, area.y, 2, 1), Hit::Period(1));
    end = start - 2;
    if !window.holds(today) {
        let start = canvas.right(end, area.y, "today", muted);
        screen.mark(Area::new(start, area.y, end - start, 1), Hit::Today);
        end = start - 2;
    }
    let months = window.months();
    for (index, (cell, first)) in months.iter().enumerate() {
        let next = months.get(index + 1).map_or(end, |(next, _)| area.x + next - 1).min(end);
        let room = next - area.x - cell;
        let formats = ["%B %Y", "%B", "%b"];
        let names = formats.iter().skip(usize::from(first.year() == today.year()));
        let mut names = names.map(|format| first.strftime(format).to_string());
        if let Some(name) =
            names.find(|name| canvas.width_of(name) <= room).filter(|_| room >= LEAST_MONTH - 1)
        {
            canvas.text(area.x + cell, area.y, &name, Ink::new(palette.text).bold());
        }
    }
    for (cell, day) in window.every_day() {
        let text = match window.scale {
            Scale::Days => day.strftime("%a %-d").to_string(),
            Scale::Weeks => day.strftime("%e").to_string(),
            Scale::Months if day.weekday() == Weekday::Monday => day.strftime("%-d").to_string(),
            Scale::Months => continue,
        };
        let ink = match () {
            () if day == today => Ink::new(palette.accent).bold(),
            () if is_weekend(day) => Ink::new(palette.muted.mix(palette.raised, 0.3)),
            () => muted,
        };
        canvas.text(area.x + cell, area.y + 1, &text, ink);
    }
}

fn paint_columns(canvas: &mut Canvas<'_, '_>, area: Area, window: Window, today: Date) {
    let palette = canvas.palette;
    let cells = window.scale.cells_a_day();
    for (cell, day) in window.every_day() {
        let color = match () {
            () if day == today => palette.raised.mix(palette.accent, 0.16),
            () if is_weekend(day) => palette.raised.mix(palette.text, 0.05),
            () => continue,
        };
        canvas.fill(Area::new(area.x + cell, area.y, cells, area.height), color);
    }
}

fn paint_days(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    card(canvas, area);
    let page = &screen.tasks;
    let inner = Area::new(area.x + 3, area.y + 1, area.width - 6, area.height - 2);
    let window = page.timeline.fill(
        Area::new(inner.x, inner.y + HEAD, inner.width, inner.height - HEAD),
        page.views.timeline().scale,
    );
    let list = page.timeline.area.get();
    if list.height < 1 {
        return;
    }
    paint_axis(canvas, inner, screen, window);
    paint_columns(canvas, list, window, screen.data.today.day);
    let rows = &page.rows[..page.waiting_from()];
    let chosen = page.place_of_task().filter(|at| *at < rows.len());
    let chosen = chosen.map(|at| (at as i32, at as i32 + 1));
    let total = rows.len() as i32;
    let offset = settled(&page.scrolls[Column::Tasks as usize], list.height, total, chosen);
    let below = list.y + total - offset..list.bottom();
    let place = place_to_add(screen, page.is_on_days());
    let own_row = page.timeline.pointed_row.get().filter(|y| place.is_some() && below.contains(y));
    for (y, row) in (list.y..list.bottom()).zip(rows.iter().skip(offset as usize)) {
        let line = Area::new(list.x, y, list.width, 1);
        let is_chosen = row.id().is_some() && row.id() == page.task_at;
        if is_chosen && !matches!(row, TaskRow::Days) {
            paint_row(canvas, line, screen, Column::Tasks, true);
        }
        match row {
            TaskRow::Gap => {}
            TaskRow::Days => {
                if own_row.is_some() || place.is_none() {
                    paint_add(canvas, line, screen);
                }
                if let Some(place) = place {
                    let line = Area { y: own_row.unwrap_or(line.y), ..line };
                    paint_place_to_add(canvas, line, screen, window, place);
                }
            }
            TaskRow::Group { key, title, count, is_folded } => {
                let palette = canvas.palette;
                let color = color_of_group(palette, key).unwrap_or(palette.muted);
                let sign = if *is_folded { "▸ " } else { "▾ " };
                let x = canvas.text(line.x, y, sign, Ink::new(palette.muted));
                let x = canvas.text(x, y, &canvas.fit(title, line.width - 8), Ink::new(color).bold());
                let x = canvas.text(x + 1, y, &count.to_string(), Ink::new(palette.muted));
                screen.mark_row(Area::new(line.x - 2, y, x - line.x + 3, 1), RowId::Group(key.clone()));
            }
            TaskRow::Task { reference, .. } => {
                if let Some(entry) = screen.entry(reference) {
                    paint_bar(canvas, line, screen, window, entry);
                }
            }
        }
    }
    paint_ends(canvas, list, offset, total);
    if own_row.is_none()
        && !rows.iter().any(|row| matches!(row, TaskRow::Task { .. } | TaskRow::Group { .. }))
    {
        let middle = Area::new(list.x, list.y + 1 + list.height / 3, list.width, 1);
        let waiting = page.rows.len() - rows.len();
        let texts = match (&page.hidden, waiting) {
            (Some((GroupKey::Span(_), count)), _) => [
                "Nothing has a day yet.".to_owned(),
                format!("Press P for {count} to plan, or drag over some days."),
            ],
            (None, 0) => nothing_here(screen),
            _ => {
                ["Nothing has a day yet.".to_owned(), "Drag a task here, or press w to carry it.".to_owned()]
            }
        };
        for (y, text) in (middle.y..list.bottom()).zip(texts) {
            let color = if y == middle.y { canvas.palette.text } else { canvas.palette.muted };
            if y == middle.y {
                canvas.centered(middle, y, &text, Ink::new(color));
            } else {
                canvas.hint_centered(middle, y, &text, Ink::new(color));
            }
        }
    }
    let cells = window.scale.cells_a_day();
    for (cell, day) in window.every_day() {
        let column = Area::new(list.x + cell, inner.y + 1, cells, inner.height - 1);
        screen.mark(column, Hit::Place(Place::Day(day)));
    }
}

fn span_of(window: Window, when: When) -> Bar {
    window.bar(when.day, when.last_day.unwrap_or(when.day))
}

fn paint_title(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    window: Window,
    (from, to): (i32, i32),
    (title, inside, beside): (&str, Ink, Ink),
) -> (i32, i32) {
    let (x, end) = (line.x + from, line.x + to);
    match window.title_place((from, to), canvas.width_of(title)) {
        TitlePlace::Inside => {
            canvas.text(x + 1, line.y, title, inside);
            (x, end)
        }
        TitlePlace::Right(room) => (x, canvas.text(end + 1, line.y, &canvas.fit(title, room), beside)),
        TitlePlace::Left(room) => (canvas.right(x - 1, line.y, &canvas.fit(title, room), beside), end),
    }
}

fn paint_add(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen) {
    let end = canvas.text(line.x, line.y, "+ Add a task", Ink::new(canvas.palette.muted));
    screen.mark(Area::new(line.x - 1, line.y, end - line.x + 2, 1), Hit::AddHere);
}

fn place_to_add(screen: &Screen, is_chosen: bool) -> Option<(When, Option<&Draft>)> {
    let page = &screen.tasks;
    let rows = &page.rows[..page.waiting_from()];
    let is_listed = |draft: &Draft| {
        draft.reference.is_some() && rows.iter().any(|row| row.task() == draft.reference.as_deref())
    };
    let is_over_a_day = |draft: &Draft| draft.over.is_some_and(|over| over != Place::ToPlan);
    let draft = screen.draft.as_ref().filter(|draft| !is_listed(draft));
    let draft = draft.filter(|draft| !draft.is_held() || is_over_a_day(draft));
    draft.map(|draft| (draft.when, Some(draft))).or(is_chosen.then(|| (page.timeline.when(), None)))
}

fn paint_place_to_add(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    screen: &Screen,
    window: Window,
    (when, draft): (When, Option<&Draft>),
) {
    let palette = canvas.palette;
    let title = draft.map_or("", |draft| &draft.title);
    let Bar::Shown { from, to, .. } = span_of(window, when) else { return };
    let color = match draft {
        Some(draft) => hue(palette, screen, draft.kind, draft.list.as_deref()),
        None => palette.accent,
    };
    let is_active = draft.is_some() || screen.tasks.column == Column::Tasks;
    let fill = palette.fill(color, if is_active { Weight::Strong } else { Weight::Calm });
    canvas.fill(Area::new(line.x + from, line.y, to - from, 1), fill.paper);
    let told = if title.is_empty() { format!("+ {}", screen.place_in_words(when)) } else { title.to_owned() };
    let inks = (told.as_str(), Ink::new(fill.ink).bold(), Ink::new(palette.text));
    paint_title(canvas, line, window, (from, to), inks);
}

fn paint_bar(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, window: Window, entry: &Entry) {
    let palette = canvas.palette;
    let page = &screen.tasks;
    let id = RowId::Entry(entry.reference.clone());
    let Some(own) = When::of(entry) else { return };
    let color = hue(palette, screen, PlanKind::Task, entry.list.as_deref());
    let draft = screen.draft.as_ref().filter(|draft| draft.is_about(&entry.reference));
    let is_chosen = page.task_at.as_ref() == Some(&id);
    let is_marked = page.marked.contains(&entry.reference);
    let today = screen.data.today.day;
    let is_late = entry.final_day().is_some_and(|last| last < today);
    if let (Some(_), Bar::Shown { from, to, .. }) = (draft, span_of(window, own)) {
        let ghost = palette.fill(color, Weight::Quiet);
        canvas.fill(Area::new(line.x + from, line.y, to - from, 1), ghost.paper);
    }
    let when = draft.map_or(own, |draft| draft.when);
    let sign = match () {
        () if is_marked => "▣ ",
        () if entry.top => "★ ",
        () if entry.priority.is_some() => "! ",
        () => "",
    };
    let sign_color = entry.priority.filter(|_| !entry.top && !is_marked);
    let sign_color = sign_color.map_or(palette.accent, |priority| palette.of_priority(priority));
    let repeats = if entry.is_repeating() { format!(" {REPEATS}") } else { String::new() };
    let title = format!("{sign}{}{repeats}", entry.text);
    let far =
        |day: Date| day.strftime(if day.year() == today.year() { "%-d %b" } else { "%-d %b %Y" }).to_string();
    let quiet = Ink::new(if is_late { palette.warn } else { palette.muted });
    match span_of(window, when) {
        Bar::Before => {
            let last = when.last_day.unwrap_or(when.day);
            let told = canvas.fit(&format!("‹ {title}, {}", far(last)), line.width);
            let end = canvas.text(line.x, line.y, &told, quiet);
            screen.mark_row(Area::new(line.x - 1, line.y, end - line.x + 1, 1), id);
        }
        Bar::After => {
            let told = canvas.fit(&format!("{title}, {} ›", far(when.day)), line.width);
            let start = canvas.right(line.right(), line.y, &told, quiet);
            screen.mark_row(Area::new(start, line.y, line.right() - start + 1, 1), id);
        }
        Bar::Shown { from, to, starts_before, ends_after } => {
            let is_strong = is_chosen || draft.is_some();
            let fill = palette.fill(color, if is_strong { Weight::Strong } else { Weight::Calm });
            let area = Area::new(line.x + from, line.y, to - from, 1);
            canvas.fill(area, fill.paper);
            let edge = Ink::new(fill.edge);
            canvas.text(area.x, line.y, if starts_before { "‹" } else { "▎" }, edge);
            if ends_after {
                canvas.right(area.right(), line.y, "›", edge);
            }
            let bold = |ink: Ink| if is_strong || entry.top { ink.bold() } else { ink };
            let beside = if is_late { Ink::new(palette.warn) } else { ink_of_title(palette, entry) };
            let inks = (title.as_str(), bold(Ink::new(fill.ink)), bold(beside));
            let (start, end) = paint_title(canvas, line, window, (from, to), inks);
            if !sign.is_empty() {
                let is_beside = canvas.width_of(&title) + 2 > to - from;
                let x = match () {
                    () if !is_beside => area.x + 1,
                    () if start < area.x => start,
                    () => area.right() + 1,
                };
                if !is_beside || end > area.right() + 2 || start < area.x {
                    canvas.text(x, line.y, sign.trim_end(), Ink::new(sign_color));
                }
            }
            let is_one_day_long =
                entry.is_repeating() || draft.is_some_and(|draft| matches!(draft.way, Way::Asking));
            if !is_one_day_long {
                if !ends_after && area.width >= 2 {
                    screen.mark(
                        Area::new(area.right() - 1, line.y, 1, 1),
                        Hit::LastDay(entry.reference.clone()),
                    );
                }
                if !starts_before && area.width >= 3 {
                    screen.mark(Area::new(area.x, line.y, 1, 1), Hit::FirstDay(entry.reference.clone()));
                }
            }
            screen.mark_row(Area::new(start, line.y, end - start, 1), id);
        }
    }
}
