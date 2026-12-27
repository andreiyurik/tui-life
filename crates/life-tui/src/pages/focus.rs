use crate::bigtext;
use crate::canvas::{Area, Canvas, Ink};
use crate::screen::{DayRow, RowId, Screen};
use jiff::civil::Time;
use life_core::today::{EntryState, EntryType};

const PAGE_WIDTH: i32 = 96;
const NEXT_COUNT: usize = 3;
const BIG_LINES: usize = 2;
const LINE_HEIGHT: i32 = bigtext::ROWS as i32 + 1;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let width = (area.width - 6).min(PAGE_WIDTH);
    let page = Area::new((area.width - width) / 2, area.y, width, area.height);
    let palette = canvas.palette;
    let date = screen.data.today.day.strftime("%A, %-d %B %Y").to_string();
    canvas.text(page.x, 1, &date, Ink::new(palette.muted));
    canvas.right(page.right(), 1, &screen.now.strftime("%H:%M").to_string(), Ink::new(palette.muted));

    let next = next_rows(screen);
    let title = title(screen);
    let big = bigtext::wrap(&title, page.width as usize, BIG_LINES).filter(|_| area.height >= 20);
    let title_height = big.as_ref().map_or(1, |lines| lines.len() as i32 * LINE_HEIGHT - 1);
    let height = 2 + title_height + 2 + 2 + next.len() as i32 + 1;
    let mut y = page.y + ((page.height - height) / 2).max(3);

    canvas.centered(page, y, &spaced(label(screen)), Ink::new(palette.accent).bold());
    y += 2;
    paint_title(canvas, Area::new(page.x, y, page.width, title_height), screen, &title, big);
    if let Some(id) = screen.selected() {
        screen.mark_row(Area::new(page.x, y, page.width, title_height), id.clone());
    }
    y += title_height + 1;
    if let Some(aside) = aside(screen) {
        canvas.centered(page, y, &aside, Ink::new(palette.muted).italic());
    }
    y += 2;
    paint_progress(canvas, page, y, screen);
    y += 2;
    for (id, title) in &next {
        if y < area.bottom() - 2 {
            canvas.centered(page, y, title, Ink::new(palette.muted));
            screen.mark_row(Area::new(page.x, y, page.width, 1), id.clone());
        }
        y += 1;
    }
    if y < area.bottom() - 1
        && let Some(event) = next_event(screen)
    {
        canvas.centered(page, area.bottom() - 2, &event, Ink::new(palette.cool));
    }
}

fn spaced(text: &str) -> String {
    text.to_uppercase().chars().map(String::from).collect::<Vec<_>>().join(" ")
}

fn all_done(screen: &Screen) -> bool {
    !screen.rows().is_empty()
        && screen.sweep.is_none()
        && !screen.rows().iter().any(|id| screen.day_row(id).is_some_and(|row| row.is_open()))
}

fn title(screen: &Screen) -> String {
    match screen.selected_day_row() {
        _ if all_done(screen) => "All done".to_owned(),
        Some(row) => row.title().to_owned(),
        None => "A free day".to_owned(),
    }
}

fn label(screen: &Screen) -> &'static str {
    match screen.selected_day_row() {
        _ if all_done(screen) => "today",
        Some(DayRow::Entry(entry)) if entry.state == EntryState::Done => "done",
        Some(DayRow::Entry(entry)) if entry.entry_type == EntryType::Event => "event",
        Some(DayRow::Entry(entry)) if entry.entry_type == EntryType::Note => "note",
        Some(DayRow::Entry(entry)) if entry.top => "most important",
        Some(DayRow::Entry(_)) => "now",
        Some(DayRow::Leftover(_)) => "left from earlier",
        Some(DayRow::Habit(habit)) if habit.done_today => "habit done",
        Some(DayRow::Habit(_)) => "habit",
        None => "today",
    }
}

fn aside(screen: &Screen) -> Option<String> {
    match screen.selected_day_row()? {
        _ if all_done(screen) => Some("Nothing is waiting for you. Enjoy the evening.".to_owned()),
        DayRow::Entry(entry) => match (&entry.time, &entry.goal) {
            (Some(time), _) => Some(format!("at {time}")),
            (None, Some(goal)) => screen.data.today.goal_title(goal).map(|title| format!("for \"{title}\"")),
            (None, None) => None,
        },
        DayRow::Leftover(_) => Some("press t for today, > for tomorrow, dd to let it go".to_owned()),
        DayRow::Habit(habit) => {
            let cue = habit.cue.as_ref().map(|cue| format!("{}, ", cue.to_lowercase())).unwrap_or_default();
            Some(format!("{cue}{} of {} this week", habit.done_this_week, habit.per_week))
        }
    }
}

fn paint_title(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    title: &str,
    big: Option<Vec<String>>,
) {
    let palette = canvas.palette;
    let finished = match screen.selected_day_row() {
        Some(row) => !row.is_open() || all_done(screen),
        None => false,
    };
    let sweep = screen.selected().and_then(|id| screen.sweep_of(id)).unwrap_or(1.0);
    let (from, to) = if finished {
        (palette.good, palette.bright.mix(palette.good, sweep))
    } else {
        (palette.bright, palette.accent.mix(palette.bright, 0.25))
    };
    let Some(lines) = big else {
        canvas.centered(area, area.y, title, Ink::new(from).bold());
        return;
    };
    for (index, line) in lines.iter().enumerate() {
        let Some(rows) = bigtext::render(line) else { continue };
        let x = area.x + (area.width - rows[0].chars().count() as i32) / 2;
        for (row, text) in rows.iter().enumerate() {
            canvas.gradient(x, area.y + index as i32 * LINE_HEIGHT + row as i32, text, from, to);
        }
    }
}

fn paint_progress(canvas: &mut Canvas<'_, '_>, page: Area, y: i32, screen: &Screen) {
    let palette = canvas.palette;
    let (done, total) = screen.data.today.tasks_done_and_total();
    if total == 0 {
        return;
    }
    let width = 40.min(page.width);
    let area = Area::new(page.x + (page.width - width) / 2, y, width, 1);
    canvas.bar(area, done as f64 / total as f64, None, palette.good);
}

fn next_rows(screen: &Screen) -> Vec<(RowId, String)> {
    let rows = screen.rows();
    let start = screen.selected().and_then(|id| rows.iter().position(|row| row == id)).map_or(0, |at| at + 1);
    rows.into_iter()
        .skip(start)
        .filter_map(|id| {
            let row = screen.day_row(&id)?;
            row.is_open().then(|| row.title().to_owned()).map(|title| (id, title))
        })
        .take(NEXT_COUNT)
        .collect()
}

fn next_event(screen: &Screen) -> Option<String> {
    let now = screen.now.time();
    let is_open_event = |entry: &&life_core::today::Entry| {
        entry.entry_type == EntryType::Event && entry.state == EntryState::Open
    };
    screen.data.today.entries.iter().filter(is_open_event).find_map(|entry| {
        let time = entry.time.as_deref()?.parse::<Time>().ok().filter(|time| *time > now)?;
        let minutes = now.until(time).ok()?.total(jiff::Unit::Minute).ok()?.ceil() as i64;
        let wait = match (minutes / 60, minutes % 60) {
            (0, minutes) => format!("{minutes} min"),
            (hours, 0) => format!("{hours} h"),
            (hours, minutes) => format!("{hours} h {minutes} min"),
        };
        Some(format!("{} in {wait}", entry.text))
    })
}
