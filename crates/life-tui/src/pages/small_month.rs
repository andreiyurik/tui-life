use crate::canvas::{Area, Canvas, Ink};
use crate::keys::Act;
use crate::panel::card;
use crate::screen::{Hit, Picker, RowId, Screen};
use crate::theme::Rgb;
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::calendar::{Plan, PlanKind};

const WEEKS: i32 = 6;
const DAYS: i32 = 7;
const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const NARROWEST_CELL: i32 = 3;
const WIDEST_CELL: i32 = 9;
const PICKER_CELL: i32 = 6;
const PICKER_FRAME: i32 = 9;
const OF_ANOTHER_MONTH: f32 = 3.0;
pub const STRIP_HEIGHT: i32 = 3;

#[derive(Clone, Copy)]
struct Shown {
    month: Date,
    chosen: Date,
}

pub fn first_cell(month: Date) -> Date {
    let first = month.first_of_month();
    first.saturating_sub(i32::from(first.weekday().to_monday_zero_offset()).days())
}

pub fn is_same_month(one: Date, other: Date) -> bool {
    (one.year(), one.month()) == (other.year(), other.month())
}

fn mark(plan: &Plan, day: Date, today: Date, canvas: &Canvas<'_, '_>) -> (&'static str, Rgb) {
    let palette = canvas.palette;
    match plan.kind {
        _ if plan.done => ("×", palette.good),
        PlanKind::Countdown => ("◆", palette.accent),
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
        () if !is_inside => palette.muted,
        () if plans.iter().all(is_expected_task) => palette.text,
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

pub fn paint_name(canvas: &mut Canvas<'_, '_>, x: i32, y: i32, room: i32, weekday: usize) {
    let letters = match room {
        ..6 => 2,
        6..11 => 3,
        _ => usize::MAX,
    };
    let name = NAMES[weekday];
    canvas.text(x + 1, y, &name[..name.len().min(letters)], Ink::new(canvas.palette.muted));
}

fn paint_names(canvas: &mut Canvas<'_, '_>, x: i32, y: i32, cell: i32) {
    for index in 0..NAMES.len() {
        paint_name(canvas, x + index as i32 * cell, y, cell, index);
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
    let color = cell_color(canvas, day, screen, shown.chosen);
    if let Some(color) = color {
        canvas.fill(cell, color);
    }
    let before = canvas.legible_on(None);
    canvas.legible_on(color.or(before));
    let is_inside = is_same_month(day, shown.month);
    let ink = number_ink(canvas, day, screen, is_inside);
    let number = format!("{:>2}", day.day());
    if is_inside || day == screen.data.today.day {
        canvas.text(cell.x + 1, cell.y, &number, ink);
    } else {
        let paper = color.or(before).unwrap_or(canvas.palette.raised);
        let faint = paper.mix(canvas.palette.muted, 0.3).legible_on(paper, OF_ANOTHER_MONTH);
        canvas.legible_on(None);
        canvas.text(cell.x + 1, cell.y, &number, Ink::new(faint));
        canvas.legible_on(color.or(before));
    }
    if cell.height > 1 {
        paint_marks(canvas, Area::new(cell.x + 1, cell.y + 1, cell.width - 1, 1), day, screen);
    }
    canvas.legible_on(before);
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

fn plan_in_words(plan: &Plan) -> String {
    match &plan.time {
        Some(time) => format!("{time} {}", plan.text),
        None => plan.text.clone(),
    }
}

fn plans_in_words(plans: &[&Plan]) -> String {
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

fn paint_legend(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let matters = ("◆", palette.accent, "day");
    let matters = (!screen.data.countdowns.active.is_empty()).then_some(matters);
    let marks = [
        ("○", palette.cool, "event"),
        ("•", palette.bright, "task"),
        ("▲", palette.warn, "due"),
        ("×", palette.good, "done"),
    ];
    let marks = marks.into_iter().chain(matters);
    let mut x = area.x;
    for (mark, color, name) in marks {
        if x + 2 + name.len() as i32 > area.right() {
            return;
        }
        x = canvas.text(x, area.y, mark, Ink::new(color)) + 1;
        x = canvas.text(x, area.y, name, Ink::new(palette.muted)) + 2;
    }
}

pub fn paint_day_in_words(canvas: &mut Canvas<'_, '_>, area: Area, day: Date, plans: &[&Plan]) {
    let palette = canvas.palette;
    let name = day.strftime("%a %-d %b").to_string();
    let x = canvas.text(area.x, area.y, &name, Ink::new(palette.bright)) + 2;
    let words = canvas.fit(&plans_in_words(plans), area.right() - x);
    canvas.text(x, area.y, &words, Ink::new(palette.muted));
}

fn frame_when_chosen(canvas: &mut Canvas<'_, '_>, inside: Area, screen: &Screen) {
    if !screen.is_selected(&RowId::Calendar) || screen.is_focused {
        return;
    }
    let ink = Ink::new(canvas.palette.accent);
    let line = "─".repeat(inside.width.max(0) as usize);
    canvas.text(inside.x - 1, inside.y - 1, &format!("╭{line}╮"), ink);
    canvas.text(inside.x - 1, inside.bottom(), &format!("╰{line}╯"), ink);
    for y in inside.y..inside.bottom() {
        canvas.text(inside.x - 1, y, "│", ink);
        canvas.text(inside.right(), y, "│", ink);
    }
}

pub fn paint_month(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, is_tall: bool) -> i32 {
    let palette = canvas.palette;
    let shown = Shown { month: screen.shown_month(), chosen: screen.data.journal.day };
    let (rows, gap) = if is_tall { (2, 1) } else { (1, 0) };
    let grid = Area::new(area.x - 1, area.y + 1 + gap, area.width + 1, 1 + WEEKS * rows);
    let last = Area::new(area.x, grid.bottom() + gap, area.width, 1);
    let is_active = screen.is_pane_active(|id| *id == RowId::Calendar);
    let ink = Ink::new(if is_active { palette.accent } else { palette.bright }).bold();
    let after = canvas.text(area.x, area.y, &shown.month.strftime("%B").to_string(), ink) + 1;
    canvas.text(after, area.y, &shown.month.strftime("%Y").to_string(), Ink::new(palette.muted));
    paint_controls(canvas, area.right(), area.y, screen, shown);
    paint_grid(canvas, grid, screen, shown);
    match screen.hovered_day {
        Some(day) if screen.drag.is_none() => {
            let plans: Vec<&Plan> = screen.data.calendar.on(day).iter().collect();
            paint_day_in_words(canvas, last, day, &plans);
        }
        _ => paint_legend(canvas, last, screen),
    }
    let whole = Area::new(grid.x, area.y, grid.width, last.bottom() - area.y);
    frame_when_chosen(canvas, Area { width: whole.width + 1, ..whole }, screen);
    screen.mark(whole, Hit::Calendar);
    last.bottom()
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
    frame_when_chosen(canvas, Area::new(area.x - 1, area.y, DAYS * cell, area.height), screen);
    screen.mark(area, Hit::Calendar);
}

fn paint_typed(canvas: &mut Canvas<'_, '_>, line: Area, picker: &Picker, today: Date) {
    let palette = canvas.palette;
    if picker.is_refused {
        let told = |typed: &str| format!("\"{typed}\" is not a day. Try sat, 5 jan");
        let room = line.width - canvas.width_of(&told(""));
        let text = told(&canvas.fit(picker.typed.trim(), room));
        canvas.text(line.x, line.y, &text, Ink::new(palette.warn));
        return;
    }
    if picker.typed.is_empty() {
        canvas.text(line.x, line.y, "Type a day: sat, 5 jan, tomorrow", Ink::new(palette.muted));
        return;
    }
    let x = canvas.text(line.x, line.y, "› ", Ink::new(palette.accent));
    let x = canvas.text(x, line.y, &canvas.fit(&picker.typed, line.width / 2), Ink::new(palette.bright));
    let x = canvas.text(x, line.y, "▏", Ink::new(palette.accent)) + 1;
    if let Some(day) = picker.day_typed(today) {
        let named = day.strftime(if line.width > 40 { "%A, %-d %B" } else { "%a, %-d %b" }).to_string();
        canvas.text(x, line.y, &canvas.fit(&named, line.right() - x), Ink::new(palette.text));
    }
}

pub fn paint_picker(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let Some(picker) = &screen.picker else { return };
    screen.forget_hits();
    let palette = canvas.palette;
    let shown = Shown { month: screen.shown_month(), chosen: picker.day };
    let rows = if area.height >= PICKER_FRAME + 2 * WEEKS { 2 } else { 1 };
    let width = (PICKER_CELL * DAYS + 6).min(area.width);
    let has_legend = rows == 2 && area.height > PICKER_FRAME + rows * WEEKS;
    let height = (PICKER_FRAME + rows * WEEKS + i32::from(has_legend)).min(area.height);
    let window = Area::new((area.width - width) / 2, (area.height - height) / 2, width, height);
    canvas.fill(window, palette.base);
    card(canvas, window);
    let inner = Area::new(window.x + 3, window.y + 1, window.width - 6, window.height - 2);
    let heading = canvas.fit(
        &format!("{}: {}", if picker.is_about_a_project { "Ask again" } else { "Move" }, picker.title),
        inner.width,
    );
    canvas.text(inner.x, inner.y, &heading, Ink::new(palette.accent).bold());
    paint_typed(canvas, Area::new(inner.x, inner.y + 1, inner.width, 1), picker, screen.data.today.day);
    canvas.text(inner.x, inner.y + 2, &title(shown.month), Ink::new(palette.bright).bold());
    paint_controls(canvas, inner.right(), inner.y + 2, screen, shown);
    let grid = Area::new(inner.x - 1, inner.y + 3, inner.width + 1, 1 + rows * WEEKS);
    paint_grid(canvas, grid, screen, shown);
    let told = screen.hovered_day.unwrap_or(picker.day);
    let below = grid.bottom() + 1;
    if below < inner.bottom() {
        let plans: Vec<&Plan> = screen.data.calendar.on(told).iter().collect();
        paint_day_in_words(canvas, Area::new(inner.x, below, inner.width, 1), told, &plans);
    }
    if has_legend {
        paint_legend(canvas, Area::new(inner.x, below + 2, inner.width, 1), screen);
    }
    if picker.is_asked_to_stay {
        canvas.text(inner.x, below + 1, "Enter takes this day, Esc clears it", Ink::new(palette.text));
    } else if below + 2 < inner.bottom() + 1 {
        let far = screen.distance_in_words(told);
        canvas.text(inner.x, below + 1, &far, Ink::new(palette.muted));
        let ways: &[(&str, Act)] = if picker.repeats {
            &[("Enter this one", Act::Toggle), ("e every one", Act::EditAll)]
        } else {
            &[
                (if picker.is_about_a_project { "Enter choose" } else { "Enter move" }, Act::Toggle),
                ("Esc cancel", Act::Close),
            ]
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
