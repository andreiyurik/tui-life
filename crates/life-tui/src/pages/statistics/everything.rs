use super::{before_told, page_of, paint_columns, paint_top, side_by_side, stacked};
use crate::bigtext;
use crate::canvas::{Area, Canvas, Ink};
use crate::focus::Sorting;
use crate::habits::mark_of;
use crate::keys::Act;
use crate::panel::{big_number, panel, wrapped};
use crate::screen::{Hit, RowId, Screen, counted};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::focus::Period;
use life_core::habit::HabitDay;
use life_core::statistics::{Counted, HabitSeen, Punctual, Statistics, TasksSeen};
use life_core::text::{length_text, short_length};
use std::cmp::Ordering;

const LEAST_HEIGHT_FOR_BIG_NUMBERS: i32 = 28;
const LEAST_WIDTH_FOR_BIG_NUMBERS: i32 = 100;
const LEAST_WIDTH_FOR_TWO_COLUMNS: i32 = 60;
const LEAST_HEIGHT_FOR_AIR: i32 = 14;
const LEAST_HEIGHT_FOR_LOWER_PART: i32 = 13;
const LEAST_HEIGHT_FOR_PUNCTUAL_BAR: i32 = 9;
const MOST_HEIGHT_ALONE: i32 = 18;
const LONG_IN_MINUTES: u32 = 100 * 60;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let page = page_of(area);
    let numbers = screen.everything();
    paint_top(canvas, page, screen, &numbers.focus);
    let y = if area.height >= LEAST_HEIGHT_FOR_AIR { 3 } else { 2 };
    if numbers.is_empty() {
        paint_nothing(canvas, Area::new(page.x, y, page.width, page.bottom() - y), screen, &numbers);
        return;
    }
    let is_big = area.height >= LEAST_HEIGHT_FOR_BIG_NUMBERS && page.width >= LEAST_WIDTH_FOR_BIG_NUMBERS;
    let y = y + if is_big {
        paint_big_numbers(canvas, page, y, &numbers)
    } else {
        paint_finished(canvas, page, y, &numbers)
    };
    let body = Area::new(page.x, y, page.width, page.bottom() - y);
    let has_habits = !numbers.habits.is_empty();
    let has_focus = !screen.data.focus.sessions.is_empty();
    let has_lower = (has_habits || has_focus) && body.height >= LEAST_HEIGHT_FOR_LOWER_PART;
    let above = if has_lower { (body.height + 1) / 2 } else { body.height.min(MOST_HEIGHT_ALONE) };
    let [upper, lower] = stacked(body, [above, body.height - above]);
    let is_wide = page.width >= LEAST_WIDTH_FOR_TWO_COLUMNS;
    if is_wide {
        let [finished, shares] = side_by_side(upper, [5, 3]);
        paint_tasks(canvas, finished, screen, &numbers);
        paint_shares(canvas, shares, screen, &numbers.tasks);
    } else {
        paint_tasks(canvas, upper, screen, &numbers);
    }
    if !has_lower {
        return;
    }
    match (has_habits, has_focus) {
        (true, true) if is_wide => {
            let [habits, focus] = side_by_side(lower, [5, 3]);
            paint_habits(canvas, habits, screen, &numbers, is_big);
            paint_focus(canvas, focus, screen, &numbers, is_big);
        }
        (true, _) => paint_habits(canvas, lower, screen, &numbers, is_big),
        _ => paint_focus(canvas, lower, screen, &numbers, is_big),
    }
}

fn tasks_compared(numbers: &Statistics) -> String {
    let before = before_told(&numbers.focus);
    let (now, then) = (numbers.tasks.finished, numbers.tasks.finished_before);
    match now.cmp(&then) {
        _ if then == 0 => format!("None {before}"),
        Ordering::Greater => format!("{} more than {before}", now - then),
        Ordering::Less => format!("{} fewer than {before}", then - now),
        Ordering::Equal => format!("As many as {before}"),
    }
}

fn focus_compared(numbers: &Statistics) -> String {
    let (now, then) = (numbers.focus.total.minutes, numbers.focus.before.minutes);
    match now.cmp(&then) {
        _ if then == 0 => "nothing before".to_owned(),
        Ordering::Greater => format!("{} more", length_text(now - then)),
        Ordering::Less => format!("{} less", length_text(then - now)),
        Ordering::Equal => "as much as before".to_owned(),
    }
}

fn paint_finished(canvas: &mut Canvas<'_, '_>, page: Area, y: i32, numbers: &Statistics) -> i32 {
    let palette = canvas.palette;
    let finished = format!("{} finished", counted(numbers.tasks.finished, "task"));
    let x = canvas.text(page.x, y, &canvas.fit(&finished, page.width), Ink::new(palette.bright).bold()) + 3;
    canvas.text(x, y, &canvas.fit(&tasks_compared(numbers), page.right() - x), Ink::new(palette.muted));
    2
}

fn paint_big_numbers(canvas: &mut Canvas<'_, '_>, page: Area, y: i32, numbers: &Statistics) -> i32 {
    let palette = canvas.palette;
    let tasks = if numbers.tasks.finished == 1 { "task finished" } else { "tasks finished" };
    let mut blocks =
        vec![(numbers.tasks.finished.to_string(), tasks, tasks_compared(numbers), palette.accent)];
    if let Some((done, asked)) = numbers.days_kept() {
        let habits = numbers.habits.iter().filter(|habit| habit.days_asked.is_some()).count();
        let habits = format!("of {}", counted(habits, "habit"));
        blocks.push((format!("{done}/{asked}"), "habit days", habits, palette.good));
    }
    if numbers.focus.total.minutes + numbers.focus.before.minutes > 0 {
        let total = match numbers.focus.total.minutes {
            minutes @ LONG_IN_MINUTES.. => format!("{}h", minutes / 60),
            minutes => short_length(minutes),
        };
        blocks.push((total, "in Monk mode", focus_compared(numbers), palette.accent));
    }
    let width = page.width / blocks.len() as i32;
    for (x, (number, name, aside, color)) in (page.x..).step_by(width as usize).zip(blocks) {
        let end = big_number(canvas, x, y, &number, palette.bright, color.mix(palette.bright, 0.45)) + 3;
        let room = x + width - end - 2;
        canvas.text(end, y, &canvas.fit(name, room), Ink::new(palette.text));
        for (row, line) in (y + 1..).zip(wrapped(canvas, &aside, room).iter().take(2)) {
            canvas.text(end, row, line, Ink::new(palette.muted));
        }
    }
    bigtext::ROWS as i32 + 1
}

fn paint_nothing(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, numbers: &Statistics) {
    let today = screen.data.today.day;
    let is_new = screen.data.finishes.between(Date::MIN, Date::MAX).is_empty()
        && screen.data.focus.sessions.is_empty()
        && screen.data.today.habits.iter().all(|habit| habit.days.is_empty());
    let name = numbers.period.name();
    let text = match numbers.period {
        _ if is_new => "Nothing to count yet. Finished tasks, habits and Monk mode will be here".to_owned(),
        Period::Day if numbers.first == today => "Nothing yet today. h shows the day before".to_owned(),
        Period::Day => "Nothing on this day. h shows the day before".to_owned(),
        _ => format!("Nothing in this {name}. h shows the {name} before"),
    };
    let lines = wrapped(canvas, &text, area.width);
    let top = area.y + (area.height - lines.len() as i32) / 2;
    for (y, line) in (top..area.bottom()).zip(&lines) {
        canvas.hint_centered(area, y, line, Ink::new(canvas.palette.muted));
    }
}

fn paint_tasks(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, numbers: &Statistics) {
    let title = match numbers.period {
        Period::Day => "Finished",
        Period::Week | Period::Month => "Finished per day",
        Period::Year => "Finished per month",
    };
    let inner = panel(canvas, area, title, "", false);
    if inner.height < 1 {
        return;
    }
    let tasks = &numbers.tasks;
    if tasks.finished == 0 {
        let text = canvas.fit("No tasks finished", inner.width);
        canvas.text(inner.x, inner.y, &text, Ink::new(canvas.palette.muted));
        return;
    }
    let punctual = match inner.height {
        ..=3 => 0,
        4..LEAST_HEIGHT_FOR_PUNCTUAL_BAR => 1,
        _ => 2,
    };
    let gap = i32::from(punctual == 2);
    let chart = Area::new(inner.x, inner.y, inner.width, inner.height - punctual - gap);
    if numbers.period == Period::Day {
        paint_titles(canvas, chart, screen, numbers);
    } else {
        let bars: Vec<(Date, u32)> = tasks.bars.iter().map(|(day, count)| (*day, *count as u32)).collect();
        paint_columns(canvas, chart, screen, (numbers.period, &bars), |count| count.to_string());
    }
    if punctual > 0 {
        let place = Area::new(inner.x, inner.bottom() - punctual, inner.width, punctual);
        paint_punctual(canvas, place, tasks);
    }
}

fn paint_titles(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, numbers: &Statistics) {
    let palette = canvas.palette;
    let tasks = screen.data.finishes.between(numbers.first, numbers.last);
    let is_too_long = tasks.len() > area.height.max(0) as usize;
    let shown = if is_too_long { (area.height - 1).max(0) as usize } else { tasks.len() };
    for (y, task) in (area.y..).zip(tasks.iter().rev().take(shown)) {
        canvas.text(area.x, y, "×", Ink::new(palette.good));
        let end = match task.was {
            Punctual::Late => canvas.right(area.right(), y, "late", Ink::new(palette.muted)) - 2,
            _ => area.right(),
        };
        canvas.text(area.x + 3, y, &canvas.fit(&task.text, end - area.x - 3), Ink::new(palette.text));
    }
    if is_too_long && area.height > 0 {
        let more = format!("and {} more", tasks.len() - shown);
        canvas.text(area.x + 3, area.bottom() - 1, &more, Ink::new(palette.muted));
    }
}

fn parts_of(width: i32, counts: [usize; 3]) -> [i32; 3] {
    let total = counts.iter().sum::<usize>().max(1);
    let gaps = counts.iter().filter(|count| **count > 0).count() as i32 - 1;
    let room = (width - gaps.max(0)).max(0);
    let mut parts = counts.map(|count| match count {
        0 => 0,
        _ => ((count as f64 / total as f64 * f64::from(room)).round() as i32).max(1),
    });
    let longest = (0..3).max_by_key(|index| parts[*index]).unwrap_or_default();
    parts[longest] = (parts[longest] + room - parts.iter().sum::<i32>()).max(0);
    parts
}

fn paint_punctual(canvas: &mut Canvas<'_, '_>, area: Area, tasks: &TasksSeen) {
    let palette = canvas.palette;
    let parts = [
        (tasks.on_time, "on time", palette.cool),
        (tasks.late, "late", palette.warn),
        (tasks.without_a_date, "without a date", palette.muted),
    ];
    let told = |undated: &str, gap: i32| {
        let names = [parts[0].1, parts[1].1, undated];
        let texts = names.iter().zip(parts).filter(|(_, (count, ..))| *count > 0);
        let texts: Vec<_> =
            texts.map(|(name, (count, _, color))| (format!("{count} {name}"), color)).collect();
        let width = texts.iter().map(|(text, _)| 2 + canvas.width_of(text) + gap).sum::<i32>() - gap;
        (texts, gap, width)
    };
    let (texts, gap, _) = Some(told("without a date", 3))
        .filter(|(.., width)| *width <= area.width)
        .unwrap_or_else(|| told("no date", 2));
    if area.height > 1 {
        let widths = parts_of(area.width, parts.map(|(count, ..)| count));
        let mut x = area.x;
        for (width, (_, _, color)) in widths.into_iter().zip(parts).filter(|(width, _)| *width > 0) {
            x = canvas.text(x, area.y, &"━".repeat(width as usize), Ink::new(color)) + 1;
        }
    }
    let mut x = area.x;
    for (text, color) in texts {
        if x + 2 + canvas.width_of(&text) > area.right() {
            break;
        }
        canvas.text(x, area.bottom() - 1, "■", Ink::new(color));
        x = canvas.text(x + 2, area.bottom() - 1, &text, Ink::new(palette.text)) + gap;
    }
}

fn paint_shares(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, tasks: &TasksSeen) {
    let sorting = screen.focus.sorting;
    let next = format!("S {}", sorting.next().title().to_lowercase());
    let inner = panel(canvas, area, sorting.title(), &next, false);
    screen.mark(Area::new(area.x, area.y + 1, area.width, 1), Hit::Act(Act::Arrange));
    let palette = canvas.palette;
    let (shares, none): (&[Counted], &str) = match sorting {
        Sorting::Lists => (&tasks.lists, "No tasks finished"),
        Sorting::Tags => (&tasks.tags, "No tags on these tasks"),
        Sorting::Priorities => (&tasks.priorities, "No priorities on these tasks"),
    };
    if inner.height < 1 {
        return;
    }
    if shares.is_empty() {
        canvas.text(inner.x, inner.y, &canvas.fit(none, inner.width), Ink::new(palette.muted));
        return;
    }
    let most = shares.iter().map(|share| share.count).max().unwrap_or(1).max(1);
    let step = if inner.height >= 2 * shares.len() as i32 { 2 } else { 1 };
    let fit = (inner.height / step) as usize;
    let shown = if shares.len() > fit { fit.saturating_sub(1) } else { shares.len() };
    for (y, share) in (inner.y..).step_by(step as usize).zip(&shares[..shown]) {
        let end = canvas.right(inner.right(), y, &share.count.to_string(), Ink::new(palette.text)) - 2;
        canvas.text(inner.x, y, &canvas.fit(&share.title, end - inner.x), Ink::new(palette.bright));
        let (place, own) = (Area::new(inner.x, y, inner.width, step), share.reference.as_deref());
        match sorting {
            Sorting::Lists => super::mark_tasks_of_list(screen, place, &share.title, own),
            Sorting::Tags => super::mark_tasks_with(screen, place, own),
            Sorting::Priorities => {}
        }
        if step == 2 {
            let line = Area::new(inner.x, y + 1, inner.width, 1);
            canvas.bar(line, share.count as f64 / most as f64, None, palette.accent);
        }
    }
    if shares.len() > shown {
        let rest: usize = shares[shown..].iter().map(|share| share.count).sum();
        let y = inner.y + shown as i32 * step;
        let end = canvas.right(inner.right(), y, &rest.to_string(), Ink::new(palette.muted)) - 2;
        let others = canvas.fit(&format!("{} others", shares.len() - shown), end - inner.x);
        canvas.text(inner.x, y, &others, Ink::new(palette.muted));
    }
}

fn paint_habits(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    numbers: &Statistics,
    is_told_above: bool,
) {
    let aside = match numbers.days_kept().filter(|_| !is_told_above) {
        Some((done, asked)) => format!("{done} of {}", counted(asked, "day")),
        None => String::new(),
    };
    let title = if numbers.period == Period::Day { "Habits" } else { "Habits, days kept" };
    let inner = panel(canvas, area, title, &aside, false);
    let habits = &numbers.habits;
    let fit = inner.height.max(0) as usize;
    let shown = if habits.len() > fit { fit.saturating_sub(1) } else { habits.len() };
    let longest = habits.iter().map(|habit| canvas.width_of(&habit.title)).max().unwrap_or(0);
    let name = longest.min(inner.width * 2 / 5);
    for (y, habit) in (inner.y..).zip(&habits[..shown]) {
        let line = Area::new(inner.x, y, inner.width, 1);
        paint_habit(canvas, line, screen, numbers, (habit, name));
        screen.mark(line, Hit::ShowOnGoals(RowId::Habit(habit.reference.clone())));
    }
    if habits.len() > shown && inner.height > 0 {
        let more = format!("and {} more", habits.len() - shown);
        canvas.text(inner.x, inner.y + shown as i32, &more, Ink::new(canvas.palette.muted));
    }
}

fn paint_habit(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    screen: &Screen,
    numbers: &Statistics,
    (habit, name): (&HabitSeen, i32),
) {
    const COUNT: i32 = 7;
    const LONGEST_BAR: i32 = 48;
    let palette = canvas.palette;
    canvas.text(line.x, line.y, &canvas.fit(&habit.title, name), Ink::new(palette.text));
    let count = match (numbers.period, habit.days_asked) {
        (Period::Day, _) => String::new(),
        (_, Some(asked)) => format!("{}/{asked}", habit.days_done),
        (_, None) => habit.days_done.to_string(),
    };
    canvas.right(line.right(), line.y, &count, Ink::new(palette.text));
    let mut end = line.right() - COUNT;
    let start = line.x + name + 3;
    if let Some(amount) = &habit.amount
        && start + LONGEST_BAR + canvas.width_of(amount) <= end
    {
        end = canvas.right(end, line.y, amount, Ink::new(palette.muted)) - 2;
    }
    if start >= end {
        return;
    }
    let saved = screen.habit(&habit.reference);
    let last = numbers.last.min(screen.data.today.day);
    let days = numbers.first.series(1.day()).take_while(|day| *day <= last);
    let days: Vec<HabitDay> = days.filter_map(|day| Some(saved?.on(day))).collect();
    let step = if numbers.period == Period::Week { 2 } else { 1 };
    match numbers.period {
        Period::Day => {
            let day = days.first().copied().unwrap_or_default();
            let color = if day == HabitDay::default() { palette.faint } else { palette.good };
            let after = canvas.text(start, line.y, mark_of(day), Ink::new(color)) + 1;
            let told = saved.and_then(|saved| saved.progress_on(numbers.first)).unwrap_or_default();
            canvas.text(after, line.y, &canvas.fit(&told, end - after), Ink::new(palette.muted));
        }
        Period::Week | Period::Month if start + days.len() as i32 * step < end + step => {
            for (x, day) in (start..).step_by(step as usize).zip(&days) {
                let color = if *day == HabitDay::default() { palette.faint } else { palette.good };
                canvas.text(x, line.y, mark_of(*day), Ink::new(color));
            }
        }
        _ => {
            let asked = habit.days_asked.unwrap_or(habit.days_done).max(1);
            let bar = Area::new(start, line.y, (end - start).min(LONGEST_BAR), 1);
            canvas.bar(bar, habit.days_done as f64 / asked as f64, None, palette.good);
        }
    }
}

fn paint_focus(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    numbers: &Statistics,
    is_told_above: bool,
) {
    let focus = &numbers.focus;
    let aside = if is_told_above { "Tab more".to_owned() } else { length_text(focus.total.minutes) };
    let inner = panel(canvas, area, "Monk mode", &aside, false);
    screen.mark(Area::new(area.x, area.y + 1, area.width, 1), Hit::FocusTime);
    let palette = canvas.palette;
    if inner.height < 1 {
        return;
    }
    if focus.total.minutes == 0 {
        canvas.text(
            inner.x,
            inner.y,
            &canvas.fit("No time in Monk mode", inner.width),
            Ink::new(palette.muted),
        );
        return;
    }
    if numbers.period == Period::Day {
        for (y, share) in (inner.y..inner.bottom()).zip(&focus.tasks) {
            let end = canvas.right(inner.right(), y, &length_text(share.minutes), Ink::new(palette.text)) - 2;
            canvas.text(inner.x, y, &canvas.fit(&share.title, end - inner.x), Ink::new(palette.bright));
        }
        screen.mark(inner, Hit::FocusTime);
    } else {
        paint_columns(canvas, inner, screen, (numbers.period, &focus.bars), short_length);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_fill_the_whole_line_and_a_small_part_stays_visible() {
        for counts in [[18, 3, 2], [1, 0, 0], [0, 0, 5], [400, 1, 1], [1, 1, 1], [0, 2, 9]] {
            for width in [12, 40, 71] {
                let parts = parts_of(width, counts);
                let shown = parts.iter().filter(|part| **part > 0).count() as i32;
                assert_eq!(parts.iter().sum::<i32>() + shown - 1, width, "{counts:?} {width}");
                assert!(counts.iter().zip(parts).all(|(count, part)| (*count > 0) == (part > 0)));
            }
        }
    }
}
