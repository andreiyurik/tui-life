use super::small_month::{PANEL_HEIGHT, STRIP_HEIGHT, TALL_PANEL_HEIGHT, paint_panel, paint_strip};
use super::{TWO_COLUMNS_FROM, side_by_side, stacked};
use crate::canvas::{Area, Canvas, Ink};
use crate::list::{self, Item};
use crate::panel::{big_number, panel};
use crate::screen::{RowId, Screen};
use jiff::civil::Date;
use life_core::calendar::{Plan, PlanKind};
use life_core::series::days_between;
use life_core::today::{Entry, EntryState, EntryType};

const PROGRESS_WIDTH: i32 = 20;
const DATE_HEIGHT: i32 = 5;
const LEAST_HEIGHT_FOR_STRIP: i32 = 14;
const ROWS_KEPT_FOR_LATER: i32 = 14;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if area.width < TWO_COLUMNS_FROM {
        paint_day(canvas, area, screen, false);
        return;
    }
    let [left, right] = side_by_side(area, [62, 38]);
    paint_day(canvas, left, screen, true);
    let has_room = right.height >= TALL_PANEL_HEIGHT + ROWS_KEPT_FOR_LATER;
    let height = if has_room { TALL_PANEL_HEIGHT } else { PANEL_HEIGHT };
    let [calendar, later] = stacked(right, [height, right.height]);
    paint_panel(canvas, calendar, screen);
    paint_later(canvas, later, screen);
}

fn paint_day(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, has_side: bool) {
    let page = Area::new(area.x + 3, area.y + 1, area.width - 6, area.height - 1);
    paint_date(canvas, page, screen);
    let today = &screen.data.today;
    let journal = &screen.data.journal;
    let mut items = if screen.is_on_today() {
        let empty = "Nothing planned yet. Press a to add the first thing.";
        let mut items = list::entry_items(screen, &today.entries, empty);
        items.extend(due_items(screen));
        items.extend(list::leftover_items(screen));
        if !today.habits.is_empty() {
            items.push(Item::Gap);
            items.extend(list::habit_items(screen));
        }
        items
    } else {
        let mut items = list::entry_items(screen, &journal.entries, "Nothing on this day. Press a to add.");
        items.extend(due_items(screen));
        items
    };
    if !has_side && !journal.later.is_empty() {
        items.extend([Item::Gap, Item::Heading("Later".to_owned())]);
        items.extend(later_items(screen));
    }
    let mut top = page.y + DATE_HEIGHT;
    if !has_side && page.height >= LEAST_HEIGHT_FOR_STRIP {
        paint_strip(canvas, Area::new(page.x, top - 1, page.width, STRIP_HEIGHT), screen);
        top += STRIP_HEIGHT;
    }
    let list = Area::new(page.x, top, page.width, page.bottom() - top);
    list::paint(canvas, list, screen, &items);
}

fn paint_date(canvas: &mut Canvas<'_, '_>, page: Area, screen: &Screen) {
    let palette = canvas.palette;
    let day = screen.data.journal.day;
    let color = if screen.is_on_today() { palette.accent } else { palette.cool };
    let number = day.day().to_string();
    let x = big_number(canvas, page.x, page.y, &number, color, color.mix(palette.bright, 0.35)) + 3;
    canvas.text(x, page.y, &day.strftime("%A").to_string(), Ink::new(palette.bright).bold());
    let month = format!("{}, week {}", day.strftime("%B %Y"), day.iso_week_date().week());
    let month = canvas.fit(&month, page.right() - x);
    canvas.text(x, page.y + 1, &month, Ink::new(palette.muted));
    let distance = match days_between(screen.data.today.day, day) {
        0 => String::new(),
        1 => "tomorrow".to_owned(),
        -1 => "yesterday".to_owned(),
        days @ 1.. => format!("in {days} days"),
        days => format!("{} days ago", -days),
    };
    canvas.right(page.right(), page.y, &distance, Ink::new(palette.muted));
    let is_planned = |entry: &&Entry| entry.entry_type == EntryType::Task && !entry.expected;
    let tasks = screen.data.journal.entries.iter().filter(is_planned);
    let (done, total) = tasks.fold((0, 0), |(done, total), entry| {
        (done + usize::from(entry.state == EntryState::Done), total + 1)
    });
    if total > 0 {
        let width = PROGRESS_WIDTH.min(page.right() - x - 14);
        canvas.bar(Area::new(x, page.y + 2, width, 1), done as f64 / total as f64, None, palette.good);
        let label = format!("{done} of {total} done");
        canvas.text(x + width.max(0) + 2, page.y + 2, &label, Ink::new(palette.muted));
    }
}

fn due_items(screen: &Screen) -> Vec<Item<'_>> {
    let mut items = Vec::new();
    for (countdown, label) in screen.data.countdowns.on(screen.data.journal.day) {
        if items.is_empty() {
            items.push(Item::Gap);
        }
        items.push(Item::row(RowId::Countdown(countdown.reference.clone()), move |canvas, line| {
            let palette = canvas.palette;
            canvas.text(line.x, line.y, "◆", Ink::new(palette.accent));
            let text = canvas.fit(&label, line.width - 3);
            canvas.text(line.x + 3, line.y, &text, Ink::new(palette.bright));
        }));
    }
    for plan in screen.data.calendar.due_on(screen.data.journal.day) {
        if items.is_empty() {
            items.push(Item::Gap);
        }
        if plan.expected {
            items.push(Item::Heading(format!("▲  {}, expected", plan.text)));
            continue;
        }
        items.push(Item::row(due_row(plan), move |canvas, line| {
            let palette = canvas.palette;
            canvas.text(line.x, line.y, "▲", Ink::new(palette.warn));
            let aside = if plan.kind == PlanKind::Bill { "payment" } else { "goal deadline" };
            let end = canvas.right(line.right(), line.y, aside, Ink::new(palette.muted)) - 2;
            let text = canvas.fit(&plan.text, end - line.x - 3);
            canvas.text(line.x + 3, line.y, &text, Ink::new(palette.text));
        }));
    }
    items
}

pub fn due_row(plan: &Plan) -> RowId {
    match plan.kind {
        PlanKind::Bill => RowId::Bill(plan.reference.clone()),
        _ => RowId::Goal(plan.reference.clone()),
    }
}

fn later_items(screen: &Screen) -> Vec<Item<'_>> {
    let today = screen.data.today.day;
    let mut items = Vec::new();
    let mut last_heading = String::new();
    for entry in &screen.data.journal.later {
        let heading = later_heading(entry, today);
        if heading != last_heading {
            if !items.is_empty() {
                items.push(Item::Gap);
            }
            items.push(Item::Heading(heading.clone()));
            last_heading = heading;
        }
        items.push(Item::row(RowId::Entry(entry.reference.clone()), move |canvas, line| {
            let palette = canvas.palette;
            let (mark, color) = match (entry.entry_type, entry.priority) {
                (EntryType::Event, _) => ("○", palette.cool),
                (_, Some(priority)) => ("!", palette.of_priority(priority)),
                _ => ("•", palette.bright),
            };
            canvas.text(line.x, line.y, mark, Ink::new(color));
            let mut x = line.x + 3;
            if let Some(time) = &entry.time {
                x = canvas.text(x, line.y, time, Ink::new(palette.cool)) + 2;
            }
            let mut end = line.right();
            if let Some((place, ink)) = list::place(palette, screen, entry)
                && x + canvas.width_of(&entry.text) + canvas.width_of(&place) + 2 <= end
            {
                end = canvas.right(end, line.y, &place, ink) - 2;
            }
            let repeats = if entry.comes_from_a_series() { list::REPEATS } else { "" };
            let room = end - x - if repeats.is_empty() { 0 } else { 3 };
            let x = canvas.text(x, line.y, &canvas.fit(&entry.text, room), Ink::new(palette.text));
            canvas.text(x + 2, line.y, repeats, Ink::new(palette.muted));
        }));
    }
    items
}

fn later_heading(entry: &Entry, today: Date) -> String {
    match (entry.day, &entry.month) {
        (Some(day), _) => match days_between(today, day) {
            1 => "Tomorrow".to_owned(),
            2..=6 => day.strftime("%A").to_string(),
            _ if day.year() == today.year() => day.strftime("%-d %B").to_string(),
            _ => day.strftime("%-d %B %Y").to_string(),
        },
        (None, None) => "Without a date".to_owned(),
        (None, Some(month)) => Some(month)
            .and_then(|month| format!("{month}-01").parse::<Date>().ok())
            .map(|day| day.strftime("Some day in %B %Y").to_string())
            .unwrap_or_default(),
    }
}

pub fn paint_later(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let later = &screen.data.journal.later;
    let is_active = screen.is_pane_active(
        |id| matches!(id, RowId::Entry(reference) if later.iter().any(|entry| entry.reference == *reference)),
    );
    let inner = panel(canvas, area, "Later", "", is_active);
    if later.is_empty() {
        let text = canvas.fit("Press a: Renew the passport @2027-03", inner.width);
        canvas.hint(inner.x, inner.y, &text, Ink::new(canvas.palette.muted));
        return;
    }
    list::paint(canvas, inner, screen, &later_items(screen));
}
