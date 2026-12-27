use crate::canvas::{Area, Canvas, Ink};
use crate::keys::Act;
use crate::panel::{PANEL_FRAME, card, panel};
use crate::screen::{Hit, RowId, Screen};
use crate::theme::Rgb;
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use life_core::calendar::{Plan, PlanKind};
use life_core::series::days_between;

const WEEKS: i32 = 6;
const DAYS: i32 = 7;
const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const NARROWEST_CELL: i32 = 3;
const WIDEST_CELL: i32 = 9;
const NARROWEST_WITH_TITLES: i32 = 11;
const LEAST_ROWS_WITH_TITLES: i32 = 3;
const LEAST_ROWS_FOR_A_GAP: i32 = 5;
const ROWS_AROUND_WEEKS: i32 = 3;
const LEGEND_WIDTH: i32 = 30;
const PICKER_CELL: i32 = 6;
const PICKER_FRAME: i32 = 9;
pub const STRIP_HEIGHT: i32 = 3;
pub const PANEL_HEIGHT: i32 = PANEL_FRAME + 1 + WEEKS + 1;
pub const TALL_PANEL_HEIGHT: i32 = PANEL_HEIGHT + WEEKS + 1;

#[derive(Clone, Copy)]
struct Shown {
    month: Date,
    chosen: Date,
}

fn first_cell(month: Date) -> Date {
    let first = month.first_of_month();
    first.saturating_sub(i32::from(first.weekday().to_monday_zero_offset()).days())
}

fn is_same_month(one: Date, other: Date) -> bool {
    (one.year(), one.month()) == (other.year(), other.month())
}

fn mark(plan: &Plan, day: Date, today: Date, canvas: &Canvas<'_, '_>) -> (&'static str, Rgb) {
    let palette = canvas.palette;
    match plan.kind {
        _ if plan.done => ("×", palette.good),
        PlanKind::Event if day < today || plan.expected => ("○", palette.muted),
        PlanKind::Event => ("○", palette.cool),
        PlanKind::Bill | PlanKind::Deadline if plan.expected => ("▲", palette.muted),
        PlanKind::Bill | PlanKind::Deadline => ("▲", palette.warn),
        PlanKind::Task if plan.expected => ("•", palette.muted),
        PlanKind::Task if day < today => ("•", palette.warn),
        PlanKind::Task => ("•", palette.bright),
    }
}

fn is_expected_task(plan: &Plan) -> bool {
    plan.expected && plan.kind == PlanKind::Task
}

fn number_ink(canvas: &Canvas<'_, '_>, day: Date, screen: &Screen, is_inside: bool) -> Ink {
    let palette = canvas.palette;
    let today = screen.data.today.day;
    let plans = screen.data.calendar.on(day);
    let open_tasks = plans.iter().any(|plan| plan.kind == PlanKind::Task && !plan.done);
    let color = match () {
        () if day == today => return Ink::new(palette.accent).bold(),
        () if !is_inside => palette.muted.mix(palette.raised, 0.5),
        () if plans.iter().all(is_expected_task) => palette.muted,
        () if day < today && open_tasks => palette.warn,
        () if day < today => palette.good,
        () => palette.bright,
    };
    Ink::new(color)
}

fn cell_color(canvas: &Canvas<'_, '_>, day: Date, screen: &Screen, chosen: Date) -> Option<Rgb> {
    let palette = canvas.palette;
    let is_hovered = screen.hovered_day == Some(day);
    if screen.drag.is_some() {
        return is_hovered.then(|| palette.raised.mix(palette.accent, 0.45));
    }
    if day == chosen {
        return Some(palette.selection);
    }
    (is_hovered || screen.day_of_selected() == Some(day)).then(|| palette.raised.mix(palette.text, 0.14))
}

fn paint_names(canvas: &mut Canvas<'_, '_>, x: i32, y: i32, cell: i32) {
    let ink = Ink::new(canvas.palette.muted);
    let letters = match cell {
        ..6 => 2,
        6..11 => 3,
        _ => usize::MAX,
    };
    for (index, name) in NAMES.iter().enumerate() {
        let name = &name[..name.len().min(letters)];
        canvas.text(x + index as i32 * cell + 1, y, name, ink);
    }
}

fn paint_marks(canvas: &mut Canvas<'_, '_>, area: Area, day: Date, screen: &Screen) {
    let mut plans: Vec<&Plan> = screen.data.calendar.on(day).iter().collect();
    let mut expected_tasks = 0;
    plans.retain(|plan| {
        expected_tasks += usize::from(is_expected_task(plan));
        !is_expected_task(plan) || expected_tasks == 1
    });
    let room = area.width.max(0) as usize;
    let shown = if plans.len() > room { room.saturating_sub(1) } else { plans.len() };
    let mut x = area.x;
    for plan in &plans[..shown] {
        let (mark, color) = mark(plan, day, screen.data.today.day, canvas);
        x = canvas.text(x, area.y, mark, Ink::new(color));
    }
    if shown < plans.len() {
        canvas.text(x, area.y, "+", Ink::new(canvas.palette.muted));
    }
}

fn paint_small_day(canvas: &mut Canvas<'_, '_>, cell: Area, day: Date, screen: &Screen, shown: Shown) {
    if let Some(color) = cell_color(canvas, day, screen, shown.chosen) {
        canvas.fill(cell, color);
    }
    let ink = number_ink(canvas, day, screen, is_same_month(day, shown.month));
    canvas.text(cell.x + 1, cell.y, &format!("{:>2}", day.day()), ink);
    if cell.height > 1 {
        paint_marks(canvas, Area::new(cell.x + 1, cell.y + 1, cell.width - 1, 1), day, screen);
    }
    screen.mark(cell, Hit::Day(day));
}

fn paint_grid(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, shown: Shown) {
    let cell = (area.width / DAYS).clamp(NARROWEST_CELL, WIDEST_CELL);
    let rows = ((area.height - 1) / WEEKS).clamp(1, 2);
    paint_names(canvas, area.x, area.y, cell);
    let first = first_cell(shown.month);
    for (index, day) in first.series(1.day()).take((WEEKS * DAYS) as usize).enumerate() {
        let (week, weekday) = (index as i32 / DAYS, index as i32 % DAYS);
        let place = Area::new(area.x + weekday * cell, area.y + 1 + week * rows, cell, rows);
        if place.bottom() <= area.bottom() {
            paint_small_day(canvas, place, day, screen, shown);
        }
    }
}

fn paint_controls(canvas: &mut Canvas<'_, '_>, end: i32, y: i32, screen: &Screen, shown: Shown) {
    let palette = canvas.palette;
    let ink = Ink::new(palette.text);
    let place = |canvas: &mut Canvas<'_, '_>, end: i32, text: &str, hit: Hit| {
        let start = canvas.right(end, y, text, ink);
        screen.mark(Area::new(start, y, end - start, 1), hit);
        start
    };
    let mut x = place(canvas, end + 1, " › ", Hit::Month(1));
    let today = screen.data.today.day;
    if shown.chosen != today || !is_same_month(shown.month, today) {
        x = place(canvas, x, " today ", Hit::Today);
    }
    place(canvas, x, " ‹ ", Hit::Month(-1));
}

fn title(month: Date) -> String {
    month.strftime("%B %Y").to_string()
}

fn distance(day: Date, today: Date) -> String {
    match days_between(today, day) {
        0 => "today".to_owned(),
        1 => "tomorrow".to_owned(),
        -1 => "yesterday".to_owned(),
        days @ 1.. => format!("in {days} days"),
        days => format!("{} days ago", -days),
    }
}

fn plan_in_words(plan: &Plan) -> String {
    match &plan.time {
        Some(time) => format!("{time} {}", plan.text),
        None => plan.text.clone(),
    }
}

fn plans_in_words(plans: &[Plan]) -> String {
    let mut open = plans.iter().filter(|plan| !plan.done);
    let Some(first) = open.next() else {
        return if plans.is_empty() { "nothing planned".to_owned() } else { "all done".to_owned() };
    };
    let text = plan_in_words(first);
    match open.count() {
        0 => text,
        more => format!("{text}, +{more}"),
    }
}

fn paint_legend(canvas: &mut Canvas<'_, '_>, area: Area) {
    let palette = canvas.palette;
    let marks = [
        ("○", palette.cool, "event"),
        ("•", palette.bright, "task"),
        ("▲", palette.warn, "due"),
        ("×", palette.good, "done"),
    ];
    let mut x = area.x;
    for (mark, color, name) in marks {
        if x + 2 + name.len() as i32 > area.right() {
            return;
        }
        x = canvas.text(x, area.y, mark, Ink::new(color)) + 1;
        x = canvas.text(x, area.y, name, Ink::new(palette.muted)) + 2;
    }
}

fn paint_day_in_words(canvas: &mut Canvas<'_, '_>, area: Area, day: Date, screen: &Screen) {
    let palette = canvas.palette;
    let name = day.strftime("%a %-d %b").to_string();
    let x = canvas.text(area.x, area.y, &name, Ink::new(palette.bright)) + 2;
    let words = canvas.fit(&plans_in_words(screen.data.calendar.on(day)), area.right() - x);
    canvas.text(x, area.y, &words, Ink::new(palette.muted));
}

pub fn paint_panel(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let shown = Shown { month: screen.shown_month(), chosen: screen.data.journal.day };
    let is_active = screen.is_pane_active(|id| *id == RowId::Calendar);
    let inner = panel(canvas, area, &title(shown.month), "", is_active);
    if inner.height < 2 {
        return;
    }
    paint_controls(canvas, inner.right(), area.y + 1, screen, shown);
    let left = inner.x - 1;
    paint_grid(canvas, Area::new(left, inner.y, inner.right() - left, inner.height - 1), screen, shown);
    let last = Area::new(inner.x, inner.bottom() - 1, inner.width, 1);
    match screen.hovered_day {
        Some(day) if screen.drag.is_none() => paint_day_in_words(canvas, last, day, screen),
        _ => paint_legend(canvas, last),
    }
    screen.mark(area, Hit::Calendar);
}

pub fn paint_strip(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let day = screen.data.journal.day;
    let shown = Shown { month: day, chosen: day };
    let cell = (area.width / DAYS).clamp(NARROWEST_CELL, WIDEST_CELL);
    let monday = day.saturating_sub(i32::from(day.weekday().to_monday_zero_offset()).days());
    paint_names(canvas, area.x - 1, area.y, cell);
    for (index, day) in monday.series(1.day()).take(DAYS as usize).enumerate() {
        let place = Area::new(area.x - 1 + index as i32 * cell, area.y + 1, cell, STRIP_HEIGHT - 1);
        paint_small_day(canvas, place, day, screen, shown);
    }
    screen.mark(area, Hit::Calendar);
}

pub fn paint_month(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let shown = Shown { month: screen.shown_month(), chosen: screen.data.journal.day };
    let cell = area.width / DAYS;
    let rows = (area.height - ROWS_AROUND_WEEKS) / WEEKS;
    let spare = area.height - ROWS_AROUND_WEEKS - rows * WEEKS;
    if cell < NARROWEST_WITH_TITLES || rows < LEAST_ROWS_WITH_TITLES {
        paint_panel(canvas, area, screen);
        return;
    }
    canvas.text(area.x + 1, area.y, &title(shown.month), Ink::new(palette.accent).bold());
    let end = area.x + cell * DAYS - 1;
    paint_controls(canvas, end, area.y, screen, shown);
    let names = area.y + if spare > 0 { 2 } else { 1 };
    paint_names(canvas, area.x, names, cell);
    let height = if rows >= LEAST_ROWS_FOR_A_GAP { rows - 1 } else { rows };
    let first = first_cell(shown.month);
    for (index, day) in first.series(1.day()).take((WEEKS * DAYS) as usize).enumerate() {
        let (week, weekday) = (index as i32 / DAYS, index as i32 % DAYS);
        let place = Area::new(area.x + weekday * cell, names + 1 + week * rows, cell - 1, height);
        paint_large_day(canvas, place, day, screen, shown);
    }
    let told = screen.hovered_day.unwrap_or(shown.chosen);
    let line = Area::new(area.x + 1, names + 1 + WEEKS * rows, end - area.x - 1, 1);
    let legend = Area::new(line.right() - LEGEND_WIDTH, line.y, LEGEND_WIDTH, 1);
    paint_legend(canvas, legend);
    paint_whole_day(canvas, Area::new(line.x, line.y, legend.x - line.x - 2, 1), told, screen);
    screen.mark(area, Hit::Calendar);
}

fn paint_whole_day(canvas: &mut Canvas<'_, '_>, area: Area, day: Date, screen: &Screen) {
    let palette = canvas.palette;
    let mut x =
        canvas.text(area.x, area.y, &day.strftime("%A %-d").to_string(), Ink::new(palette.bright)) + 2;
    let plans = screen.data.calendar.on(day);
    if plans.is_empty() {
        canvas.text(x, area.y, "Nothing planned", Ink::new(palette.muted));
    }
    for plan in plans {
        let room = area.right() - x;
        if room < NARROWEST_WITH_TITLES {
            return;
        }
        let width = room.min(plan_in_words(plan).chars().count() as i32 + 2);
        paint_plan(canvas, Area::new(x, area.y, width, 1), day, plan, screen);
        x += width + 2;
    }
}

fn paint_large_day(canvas: &mut Canvas<'_, '_>, cell: Area, day: Date, screen: &Screen, shown: Shown) {
    let palette = canvas.palette;
    let today = screen.data.today.day;
    let is_inside = is_same_month(day, shown.month);
    let calm = match day.weekday() {
        _ if !is_inside => palette.base.mix(palette.raised, 0.35),
        Weekday::Saturday | Weekday::Sunday => palette.base.mix(palette.raised, 0.75),
        _ => palette.raised,
    };
    canvas.fill(cell, cell_color(canvas, day, screen, shown.chosen).unwrap_or(calm));
    let number =
        if day.day() == 1 { day.strftime("%-d %b").to_string() } else { format!("{:>2}", day.day()) };
    canvas.text(cell.x + 1, cell.y, &number, number_ink(canvas, day, screen, is_inside));
    if day == today {
        canvas.right(cell.right() - 1, cell.y, "today", Ink::new(palette.accent));
    }
    let plans = screen.data.calendar.on(day);
    let room = (cell.height - 1).max(0) as usize;
    let fitting = if plans.len() > room { room.saturating_sub(1) } else { plans.len() };
    for (index, plan) in plans[..fitting].iter().enumerate() {
        let line = Area::new(cell.x + 1, cell.y + 1 + index as i32, cell.width - 2, 1);
        paint_plan(canvas, line, day, plan, screen);
    }
    if fitting < plans.len() && room > 0 {
        let more = format!("+{} more", plans.len() - fitting);
        canvas.text(cell.x + 3, cell.bottom() - 1, &more, Ink::new(palette.muted));
    }
    screen.mark(cell, Hit::Day(day));
}

fn paint_plan(canvas: &mut Canvas<'_, '_>, line: Area, day: Date, plan: &Plan, screen: &Screen) {
    let palette = canvas.palette;
    let (sign, color) = mark(plan, day, screen.data.today.day, canvas);
    canvas.text(line.x, line.y, sign, Ink::new(color));
    let is_quiet = plan.done || plan.expected || day < screen.data.today.day;
    let ink = Ink::new(if is_quiet { palette.muted } else { palette.text });
    canvas.text(line.x + 2, line.y, &canvas.fit(&plan_in_words(plan), line.width - 2), ink);
    if matches!(plan.kind, PlanKind::Event | PlanKind::Task) {
        screen.mark(line, Hit::Plan(plan.reference.clone(), day));
    }
}

pub fn paint_picker(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let Some(picker) = &screen.picker else { return };
    screen.forget_hits();
    let palette = canvas.palette;
    let shown = Shown { month: screen.shown_month(), chosen: picker.day };
    let rows = if area.height >= PICKER_FRAME + 2 * WEEKS { 2 } else { 1 };
    let width = (PICKER_CELL * DAYS + 6).min(area.width);
    let height = (PICKER_FRAME + rows * WEEKS).min(area.height);
    let window = Area::new((area.width - width) / 2, (area.height - height) / 2, width, height);
    canvas.fill(window, palette.base);
    card(canvas, window);
    let inner = Area::new(window.x + 3, window.y + 1, window.width - 6, window.height - 2);
    let heading = canvas.fit(&format!("Move: {}", picker.title), inner.width);
    canvas.text(inner.x, inner.y, &heading, Ink::new(palette.accent).bold());
    canvas.text(inner.x, inner.y + 2, &title(shown.month), Ink::new(palette.bright).bold());
    paint_controls(canvas, inner.right(), inner.y + 2, screen, shown);
    let grid = Area::new(inner.x - 1, inner.y + 3, inner.width + 1, 1 + rows * WEEKS);
    paint_grid(canvas, grid, screen, shown);
    let told = screen.hovered_day.unwrap_or(picker.day);
    let below = grid.bottom() + 1;
    if below < inner.bottom() {
        paint_day_in_words(canvas, Area::new(inner.x, below, inner.width, 1), told, screen);
    }
    if below + 2 < inner.bottom() + 1 {
        let far = distance(told, screen.data.today.day);
        canvas.text(inner.x, below + 1, &far, Ink::new(palette.muted));
        let ways: &[(&str, Act)] = if picker.repeats {
            &[("Enter this one", Act::Toggle), ("e every one", Act::EditAll)]
        } else {
            &[("Enter move", Act::Toggle), ("Esc cancel", Act::Close)]
        };
        let mut end = inner.right();
        for (text, act) in ways.iter().rev() {
            let start = canvas.right(end, below + 1, text, Ink::new(palette.muted));
            screen.mark(Area::new(start, below + 1, end - start, 1), Hit::Act(*act));
            end = start - 2;
        }
    }
    screen.mark(window, Hit::Calendar);
}
