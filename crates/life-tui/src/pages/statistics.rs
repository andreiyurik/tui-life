mod everything;

use super::{side_by_side, stacked};
use crate::bigtext;
use crate::canvas::{Area, Canvas, Ink, Mosaic};
use crate::chart::{self, Column};
use crate::focus::{FocusView, Split};
use crate::keys::Act;
use crate::list::{self, Item};
use crate::panel::{PANEL_FRAME, big_number, panel, wrapped};
use crate::pixels::SQUARE;
use crate::screen::{Hit, RowId, Screen, counted};
use crate::theme::{Palette, Rgb};
use jiff::ToSpan;
use jiff::civil::{Date, Weekday};
use life_core::filter::Filter;
use life_core::focus::{Period, Session, Share, Statistics};
use life_core::tasks::INBOX;
use life_core::text::{length_text, short_length};

const PAGE_WIDTH: i32 = 150;
const ROOM_FOR_EVERY_SPLIT: i32 = 110;
const LEAST_HEIGHT_FOR_BIG_TOTAL: i32 = 28;
const LEAST_HEIGHT_FOR_AIR: i32 = 14;
const MONTHS: i32 = 12;
const LONGEST_MONTH: i32 = 31;
const MONTH_LABEL: i32 = 4;
const TOTAL_OF_A_MONTH: i32 = 6;
const DAYS_WITH_A_NUMBER: [i32; 7] = [1, 5, 10, 15, 20, 25, 30];
const HOURS_WITH_A_NUMBER: usize = 6;

fn page_of(area: Area) -> Area {
    let side = if area.width >= 80 { 3 } else { 1 };
    let width = (area.width - 2 * side).min(PAGE_WIDTH);
    Area::new((area.width - width) / 2, area.y, width, area.height)
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if screen.focus.view == FocusView::Everything {
        everything::paint(canvas, area, screen);
        return;
    }
    let page = page_of(area);
    let numbers = screen.statistics();
    paint_top(canvas, page, screen, &numbers);
    let is_big = area.height >= LEAST_HEIGHT_FOR_BIG_TOTAL;
    let y = if area.height >= LEAST_HEIGHT_FOR_AIR { 3 } else { 2 };
    if numbers.total.minutes == 0 {
        paint_nothing(canvas, Area::new(page.x, y, page.width, page.bottom() - y), screen, &numbers);
        return;
    }
    let y = y + if is_big {
        paint_big_total(canvas, page, y, &numbers)
    } else {
        paint_total(canvas, page, y, &numbers)
    };
    let body = Area::new(page.x, y, page.width, page.bottom() - y);
    let above = height_of_charts(body, &numbers);
    let [charts, rest] = stacked(body, [above, body.height - above]);
    if above > 0 {
        paint_charts(canvas, charts, screen, &numbers);
    }
    if rest.height <= PANEL_FRAME {
        return;
    }
    if rest.width >= ROOM_FOR_EVERY_SPLIT {
        let [tasks, others, records] = side_by_side(rest, [4, 3, 5]);
        let split = screen.focus.split;
        let after = split.next();
        screen.mark(Area::new(rest.x, rest.y + 1, records.x - rest.x, 1), Hit::Act(Act::Arrange));
        paint_split(canvas, tasks, split, &numbers, (screen, ""));
        let half = rest.height / 2;
        let [lists, tags] = stacked(others, [half, rest.height - half]);
        paint_split(canvas, lists, after, &numbers, (screen, ""));
        paint_split(canvas, tags, after.next(), &numbers, (screen, ""));
        paint_records(canvas, records, screen);
    } else if rest.width >= 60 {
        let [split, records] = side_by_side(rest, [1, 1]);
        screen.mark(Area::new(split.x, split.y + 1, split.width, 1), Hit::Act(Act::Arrange));
        paint_split(
            canvas,
            split,
            screen.focus.split,
            &numbers,
            (screen, &format!("S {}", next_split(screen))),
        );
        paint_records(canvas, records, screen);
    } else {
        paint_records(canvas, rest, screen);
    }
}

fn next_split(screen: &Screen) -> String {
    screen.focus.split.next().title().to_lowercase()
}

fn height_of_charts(body: Area, numbers: &Statistics) -> i32 {
    let is_year = numbers.period == Period::Year;
    match body.height {
        ..=11 => 0,
        12..=19 => if is_year { 10 } else { 8 }.min(body.height - PANEL_FRAME - 2),
        20..=27 => {
            if is_year {
                10
            } else {
                11
            }
        }
        _ if is_year => MONTHS + 1 + PANEL_FRAME,
        height => (height * 2 / 5).clamp(12, 16),
    }
}

fn told_range(numbers: &Statistics) -> String {
    let (first, last) = (numbers.first, numbers.last);
    match numbers.period {
        Period::Day => first.strftime("%A, %-d %B").to_string(),
        Period::Week if first.month() == last.month() => {
            format!("{} to {}", first.day(), last.strftime("%-d %B"))
        }
        Period::Week => format!("{} to {}", first.strftime("%-d %b"), last.strftime("%-d %b")),
        Period::Month => first.strftime("%B %Y").to_string(),
        Period::Year => first.strftime("%Y").to_string(),
    }
}

fn paint_top(canvas: &mut Canvas<'_, '_>, page: Area, screen: &Screen, numbers: &Statistics) {
    let palette = canvas.palette;
    let mut x = page.x;
    for period in Period::ALL {
        let name = life_core::money::capitalized(period.name());
        let is_here = period == numbers.period;
        let ink = if is_here { Ink::new(palette.bright).bold() } else { Ink::new(palette.muted) };
        let end = canvas.text(x, 1, &name, ink);
        if is_here && page.height >= LEAST_HEIGHT_FOR_AIR {
            canvas.text(x, 2, &"▔".repeat((end - x) as usize), Ink::new(palette.accent));
        }
        screen.mark(Area::new(x, 1, end - x + 1, 1), Hit::Statistics(period, screen.focus.day));
        x = end + 2;
    }
    x += 1;
    let range = told_range(numbers);
    if x + canvas.width_of(&range) + 6 <= page.right() {
        canvas.text(x, 1, "‹", Ink::new(palette.accent));
        screen.mark(Area::new(x - 1, 1, 3, 1), Hit::Act(Act::PreviousPeriod));
        let after = canvas.text(x + 2, 1, &range, Ink::new(palette.text)) + 1;
        let has_later = numbers.last < screen.data.today.day;
        screen.mark(Area::new(x + 2, 1, after - x - 3, 1), Hit::Act(Act::GoToDay));
        canvas.text(after, 1, "›", Ink::new(if has_later { palette.accent } else { palette.faint }));
        screen.mark(Area::new(after - 1, 1, 3, 1), Hit::Act(Act::NextPeriod));
        x = after + 3;
    }
    let sign = screen.focus.sign(screen.rhythm());
    let name = match screen.focus.view {
        FocusView::Everything => "Monk mode".to_owned(),
        _ => sign.unwrap_or_else(|| "timer".to_owned()),
    };
    let start = page.right() - canvas.width_of(&name) - 4;
    if start >= x {
        let after = canvas.text(start, 1, "Tab", Ink::new(palette.accent));
        canvas.text(after + 1, 1, &name, Ink::new(palette.muted));
        screen.mark(Area::new(start, 1, page.right() - start, 1), Hit::Act(Act::NextPane));
    }
}

fn before_told(numbers: &Statistics) -> String {
    match (numbers.is_compared_by_now, numbers.period) {
        (true, Period::Day) => "yesterday by this time".to_owned(),
        (true, period) => format!("last {} by this time", period.name()),
        (false, period) => format!("the {} before", period.name()),
    }
}

fn compared(numbers: &Statistics) -> String {
    let before = before_told(numbers);
    let (now, then) = (numbers.total.minutes, numbers.before.minutes);
    match now.cmp(&then) {
        _ if then == 0 => format!("Nothing {before}"),
        std::cmp::Ordering::Greater => format!("{} more than {before}", length_text(now - then)),
        std::cmp::Ordering::Less => format!("{} less than {before}", length_text(then - now)),
        std::cmp::Ordering::Equal => format!("As much as {before}"),
    }
}

fn paint_total(canvas: &mut Canvas<'_, '_>, page: Area, y: i32, numbers: &Statistics) -> i32 {
    let palette = canvas.palette;
    let total = length_text(numbers.total.minutes);
    let x = canvas.text(page.x, y, &total, Ink::new(palette.bright).bold()) + 3;
    let rounds = counted(numbers.total.rounds as usize, "round");
    let x = canvas.text(x, y, &canvas.fit(&rounds, page.right() - x), Ink::new(palette.text)) + 3;
    canvas.text(x, y, &canvas.fit(&compared(numbers), page.right() - x), Ink::new(palette.muted));
    2
}

fn paint_big_total(canvas: &mut Canvas<'_, '_>, page: Area, y: i32, numbers: &Statistics) -> i32 {
    let palette = canvas.palette;
    let total = short_length(numbers.total.minutes);
    let end = big_number(canvas, page.x, y, &total, palette.bright, palette.accent.mix(palette.bright, 0.45));
    let x = end + 4;
    let rounds = counted(numbers.total.rounds as usize, "round");
    let rounds = format!("{rounds}, {} before", numbers.before.rounds);
    let busiest =
        numbers.busiest_hours().map(|(from, to)| format!("Most of it between {from}:00 and {to}:00"));
    let lines = [
        (rounds, palette.text),
        (compared(numbers), palette.muted),
        (busiest.unwrap_or_default(), palette.muted),
    ];
    for (row, (text, color)) in (y..).zip(lines) {
        canvas.text(x, row, &canvas.fit(&text, page.right() - x), Ink::new(color));
    }
    bigtext::ROWS as i32 + 1
}

fn paint_nothing(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, numbers: &Statistics) {
    let is_new = screen.data.focus.sessions.is_empty();
    let when = match numbers.period {
        Period::Day if numbers.first == screen.data.today.day => "today".to_owned(),
        Period::Day => "on this day".to_owned(),
        period => format!("in this {}", period.name()),
    };
    let text = if is_new {
        "Press f on a task and Enter to begin, or a to write down time that has passed".to_owned()
    } else {
        format!(
            "No time in Monk mode {when}. Press a to add some, h for the {} before",
            numbers.period.name()
        )
    };
    let lines = wrapped(canvas, &text, area.width);
    let top = area.y + (area.height - lines.len() as i32) / 2;
    for (y, line) in (top..area.bottom()).zip(&lines) {
        canvas.hint_centered(area, y, line, Ink::new(canvas.palette.muted));
    }
}

fn paint_charts(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, numbers: &Statistics) {
    if numbers.period == Period::Day {
        paint_hours(canvas, area, numbers);
        return;
    }
    let is_narrow = area.width < 60;
    let [days, hours] = if is_narrow { [area, Area::new(0, 0, 0, 0)] } else { side_by_side(area, [5, 3]) };
    if numbers.period == Period::Year {
        paint_year(canvas, days, screen, numbers);
    } else {
        paint_days(canvas, days, screen, numbers);
    }
    if !is_narrow {
        paint_hours(canvas, hours, numbers);
    }
}

fn best_day(screen: &Screen, numbers: &Statistics) -> String {
    let days = numbers.first.series(1.day()).take_while(|day| *day <= numbers.last);
    let best = days.map(|day| (screen.data.focus.on_day(day), day)).max_by_key(|(minutes, _)| *minutes);
    let told =
        |(minutes, day): (u32, Date)| format!("most: {} on {}", length_text(minutes), day.strftime("%-d %b"));
    best.map(told).unwrap_or_default()
}

fn paint_days(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, numbers: &Statistics) {
    let inner = panel(canvas, area, "Time per day", &best_day(screen, numbers), false);
    paint_columns(canvas, inner, screen, (numbers.period, &numbers.bars), short_length);
}

fn monday_before(day: Date) -> Date {
    day.saturating_sub(i64::from(day.weekday().to_monday_zero_offset()).days())
}

fn joined_in_weeks(days: &[(Date, u32)]) -> Vec<(Date, u32)> {
    let mut weeks: Vec<(Date, u32)> = Vec::new();
    for (day, value) in days {
        match weeks.last_mut().filter(|_| day.weekday() != Weekday::Monday) {
            Some((_, sum)) => *sum += value,
            None => weeks.push((*day, *value)),
        }
    }
    weeks
}

fn paint_columns(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    (period, bars): (Period, &[(Date, u32)]),
    told: fn(u32) -> String,
) {
    let palette = canvas.palette;
    let today = screen.data.today.day;
    let is_in_weeks = period == Period::Month && bars.len() as i32 > area.width;
    let weeks = if is_in_weeks { joined_in_weeks(bars) } else { Vec::new() };
    let bars = if is_in_weeks { &weeks } else { bars };
    let (is_now, opens): (fn(Date, Date) -> bool, _) = match period {
        _ if is_in_weeks => (|day, today| monday_before(day) == monday_before(today), Period::Week),
        Period::Year => (|month, today| month == today.first_of_month(), Period::Month),
        _ => (|day, today| day == today, Period::Day),
    };
    let group = chart::group_width(area, bars.len());
    let columns: Vec<Column> = bars
        .iter()
        .map(|(day, value)| {
            let label = match period {
                Period::Week => day.strftime("%a"),
                Period::Year if group < 4 => day.strftime("%-m"),
                Period::Year => day.strftime("%b"),
                _ => day.strftime("%-d"),
            };
            let has_label = period != Period::Month || is_in_weeks || day.day() == 1 || day.day() % 5 == 0;
            let color =
                if is_now(*day, today) { palette.accent } else { palette.accent.mix(palette.raised, 0.25) };
            Column { value: *value, label: if has_label { label.to_string() } else { String::new() }, color }
        })
        .collect();
    chart::columns(canvas, area, &columns, Some(told));
    for (index, (day, _)) in (0..).zip(bars) {
        let place = Area::new(area.x + index * group, area.y, group, area.height);
        screen.mark(place, Hit::Statistics(opens, *day));
    }
}

fn paint_hours(canvas: &mut Canvas<'_, '_>, area: Area, numbers: &Statistics) {
    let busiest =
        numbers.busiest_hours().map(|(from, to)| format!("mostly {from} to {to}")).unwrap_or_default();
    let inner = panel(canvas, area, "Hours", &busiest, false);
    if numbers.hours.iter().all(|minutes| *minutes == 0) {
        let text = canvas.fit("These records have no time of day", inner.width);
        let middle = inner.y + inner.height / 2;
        canvas.centered(inner, middle, &text, Ink::new(canvas.palette.muted));
        return;
    }
    let color = canvas.palette.cool;
    let columns: Vec<Column> = numbers
        .hours
        .iter()
        .enumerate()
        .map(|(hour, minutes)| {
            let label = if hour % HOURS_WITH_A_NUMBER == 0 { hour.to_string() } else { String::new() };
            Column { value: *minutes, label, color }
        })
        .collect();
    chart::columns(canvas, inner, &columns, None);
}

fn shade(palette: Palette, minutes: u32) -> Rgb {
    let depth = match minutes {
        0 => return palette.raised.mix(palette.text, 0.09),
        1..=29 => 0.35,
        30..=74 => 0.55,
        75..=134 => 0.78,
        _ => 0.95,
    };
    palette.raised.mix(palette.accent, depth)
}

fn paint_year(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, numbers: &Statistics) {
    let inner = panel(canvas, area, "Every day", &best_day(screen, numbers), false);
    let today = screen.data.today.day;
    let days_of = |month: Date| {
        month.series(1.day()).take(month.days_in_month() as usize).take_while(move |day| *day <= today)
    };
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let has_squares = inner.height > MONTHS && inner.width >= MONTH_LABEL + LONGEST_MONTH * SQUARE;
    let x = inner.x + MONTH_LABEL;
    if has_squares {
        for day in DAYS_WITH_A_NUMBER {
            canvas.text(x + (day - 1) * SQUARE, inner.y, &day.to_string(), muted);
        }
        let end = x + LONGEST_MONTH * SQUARE;
        for (row, (month, minutes)) in (inner.y + 1..).zip(&numbers.bars) {
            canvas.text(inner.x, row, &month.strftime("%b").to_string(), muted);
            for day in days_of(*month) {
                let place = (x + (i32::from(day.day()) - 1) * SQUARE, row);
                let color = shade(palette, screen.data.focus.on_day(day));
                screen.squares.paint(canvas, place, color, palette.raised);
                screen.mark(Area::new(place.0, row, SQUARE, 1), Hit::Statistics(Period::Day, day));
            }
            if *minutes > 0 && end + TOTAL_OF_A_MONTH <= inner.right() {
                canvas.right(inner.right(), row, &format!("{} h", (minutes + 30) / 60), muted);
            }
            screen.mark(Area::new(inner.x, row, inner.width, 1), Hit::Statistics(Period::Month, *month));
        }
        return;
    }
    let cell = ((inner.width - MONTH_LABEL) / LONGEST_MONTH).clamp(1, SQUARE);
    let mut mosaic = Mosaic::new(LONGEST_MONTH * cell, MONTHS / 2, palette.raised);
    for (index, (month, _)) in (0..).zip(&numbers.bars) {
        for day in days_of(*month) {
            let across = ((i32::from(day.day()) - 1) * cell, cell);
            mosaic.fill(across, (index, index + 1), shade(palette, screen.data.focus.on_day(day)));
        }
        let row = inner.y + index / 2;
        if index % 2 == 0 && row < inner.bottom() {
            canvas.text(inner.x, row, &month.strftime("%b").to_string(), muted);
            screen.mark(Area::new(inner.x, row, inner.width, 1), Hit::Statistics(Period::Month, *month));
        }
    }
    let height = (MONTHS / 2).min(inner.height);
    mosaic.paint(canvas, Area::new(x, inner.y, LONGEST_MONTH * cell, height), 0);
}

fn mark_tasks_of_list(screen: &Screen, place: Area, title: &str, reference: Option<&str>) {
    match reference {
        Some(list) if screen.data.tasks.list(list).is_some() => {
            screen.mark(place, Hit::ShowTasks(Filter::List(list.to_owned())));
        }
        None if title == INBOX => screen.mark(place, Hit::ShowTasks(Filter::Inbox)),
        _ => {}
    }
}

fn mark_tasks_with(screen: &Screen, place: Area, tag: Option<&str>) {
    if let Some(tag) = tag {
        screen.mark(place, Hit::ShowTasks(Filter::Tag(tag.to_owned())));
    }
}

fn mark_share(screen: &Screen, place: Area, split: Split, share: &Share) {
    match (split, &share.reference) {
        (Split::Tasks, Some(thing)) if screen.habit(thing).is_some() => {
            screen.mark(place, Hit::ShowOnGoals(RowId::Habit(thing.clone())));
        }
        (Split::Tasks, Some(thing)) if screen.entry(thing).is_some() => {
            screen.mark(place, Hit::ShowTask(thing.clone()));
        }
        (Split::Tasks, _) => {}
        (Split::Lists, list) => mark_tasks_of_list(screen, place, &share.title, list.as_deref()),
        (Split::Tags, tag) => mark_tasks_with(screen, place, tag.as_deref()),
    }
}

fn paint_split(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    split: Split,
    numbers: &Statistics,
    (screen, aside): (&Screen, &str),
) {
    let inner = panel(canvas, area, split.title(), aside, false);
    let palette = canvas.palette;
    let shares: &[Share] = match split {
        Split::Tasks => &numbers.tasks,
        Split::Lists => &numbers.lists,
        Split::Tags => &numbers.tags,
    };
    if shares.is_empty() && inner.height > 0 {
        let text = canvas.fit("No tags on these tasks", inner.width);
        canvas.text(inner.x, inner.y, &text, Ink::new(palette.muted));
        return;
    }
    let most = shares.first().map_or(1, |share| share.minutes.max(1));
    let is_tall = inner.height >= 2 * shares.len() as i32 - 1 || inner.height >= 12;
    let step = if is_tall { 2 } else { 1 };
    for (index, share) in (0..).zip(shares) {
        let y = inner.y + index * step;
        if y + step - 1 > inner.bottom() || y >= inner.bottom() {
            break;
        }
        let percent = share.minutes * 100 / numbers.total.minutes.max(1);
        let end = canvas.right(inner.right(), y, &format!("{percent:>3}%"), Ink::new(palette.muted)) - 1;
        let end = canvas.right(end, y, &length_text(share.minutes), Ink::new(palette.text)) - 2;
        let title = canvas.fit(&share.title, end - inner.x);
        canvas.text(inner.x, y, &title, Ink::new(palette.bright));
        mark_share(screen, Area::new(inner.x, y, inner.width, step), split, share);
        if is_tall && y + 1 < inner.bottom() {
            let line = Area::new(inner.x, y + 1, inner.width, 1);
            canvas.bar(line, f64::from(share.minutes) / f64::from(most), None, palette.accent);
        }
    }
}

fn paint_records(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let keys = [("a add", Act::Add), ("i correct", Act::Edit), ("dd drop", Act::Drop)];
    let aside = keys.map(|(told, _)| told).join("  ");
    let inner = panel(canvas, area, "Records", &aside, true);
    let mut x = inner.right() - canvas.width_of(&aside);
    if x > inner.x + canvas.width_of("Records") + 1 {
        for (told, act) in keys {
            let width = canvas.width_of(told);
            screen.mark(Area::new(x, area.y + 1, width, 1), Hit::Act(act));
            x += width + 2;
        }
    }
    let has_days = screen.focus.period != Period::Day;
    let mut last_day = None;
    let items: Vec<Item<'_>> = screen
        .sessions_shown()
        .map(|session| {
            let is_new_day = last_day.replace(session.day) != Some(session.day);
            Item::row(RowId::Session(session.reference.clone()), move |canvas, line| {
                paint_record(canvas, line, session, has_days.then_some(is_new_day));
            })
        })
        .collect();
    list::paint(canvas, inner, screen, &items);
}

fn paint_record(canvas: &mut Canvas<'_, '_>, line: Area, session: &Session, new_day: Option<bool>) {
    const DAY: i32 = 7;
    const TIME: i32 = 7;
    const LENGTH: i32 = 7;
    const ROOM_FOR_TIMES: i32 = 36;
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let mut x = line.x;
    if let Some(is_new) = new_day {
        if is_new {
            canvas.text(x, line.y, &session.day.strftime("%-d %b").to_string(), muted);
        }
        x += DAY;
    }
    if new_day.is_none() || line.width >= ROOM_FOR_TIMES {
        canvas.text(x, line.y, session.time.as_deref().unwrap_or(""), Ink::new(palette.cool));
        x += TIME;
    }
    canvas.text(x, line.y, &short_length(session.minutes), Ink::new(palette.bright));
    x += LENGTH;
    let mark = if session.round { "●" } else { "" };
    canvas.text(x, line.y, mark, Ink::new(palette.accent));
    let has_name = session.title.is_some() || session.note.is_some();
    let ink = if has_name { Ink::new(palette.text) } else { muted };
    let name = match (&session.title, &session.note) {
        (Some(title), Some(note)) => format!("{title}: {note}"),
        _ => session.name().to_owned(),
    };
    canvas.text(x + 2, line.y, &canvas.fit(&name, line.right() - x - 2), ink);
}
