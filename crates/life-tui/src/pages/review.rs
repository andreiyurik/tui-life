use super::{TWO_COLUMNS_FROM, side_by_side, stacked};
use crate::canvas::{Area, Canvas, Ink};
use crate::list::{self, Item};
use crate::panel::{panel, wrapped};
use crate::screen::{Hit, RowId, Screen, counted};
use life_core::focus::Period;
use life_core::money::amount_text;
use life_core::review::{Review, ReviewNote};
use life_core::text::{length_text, signed, value_text};
use std::cmp::Ordering;

const QUESTIONS: [&str; 3] = ["What went well?", "What will you change?", "What matters next week?"];

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if area.width < TWO_COLUMNS_FROM {
        let [week, notes] = stacked(area, [area.height / 2, area.height]);
        paint_week(canvas, week, screen);
        paint_notes(canvas, notes, screen);
        return;
    }
    let [left, right] = side_by_side(area, [52, 48]);
    paint_week(canvas, left, screen);
    let [notes, earlier] = stacked(right, [right.height * 3 / 5, right.height]);
    paint_notes(canvas, notes, screen);
    paint_earlier(canvas, earlier, screen);
}

fn paint_week(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let review = &screen.data.review;
    let is_one_month = review.week.month() == review.last_day.month();
    let first = review.week.strftime(if is_one_month { "%-d" } else { "%-d %B" });
    let title = format!("{first} to {}", review.last_day.strftime("%-d %B %Y"));
    let (done, total) = review.tasks_done_and_total();
    let inner = panel(canvas, area, &title, &format!("{done} of {total} tasks done  v more"), false);
    screen.mark(area, Hit::Statistics(Period::Week, review.week));
    let palette = canvas.palette;
    let mut y = inner.y;
    let column = inner.width / 7;
    for (index, (day, done, total)) in review.tasks_by_day.iter().enumerate() {
        let x = inner.x + index as i32 * column;
        canvas.text(x, y, &day.strftime("%a").to_string(), Ink::new(palette.muted));
        let shown = (*total as i32).min(column - 1);
        let filled = if *total > 0 { shown * *done as i32 / *total as i32 } else { 0 };
        let x = canvas.text(x, y + 1, &"■".repeat(filled as usize), Ink::new(palette.good));
        canvas.text(x, y + 1, &"□".repeat((shown - filled) as usize), Ink::new(palette.muted));
    }
    y += 3;
    let heading = |canvas: &mut Canvas<'_, '_>, y: &mut i32, text: &str| {
        if *y < inner.bottom() {
            canvas.text(inner.x, *y, text, Ink::new(palette.muted));
        }
        *y += 1;
    };
    let row = |canvas: &mut Canvas<'_, '_>, y: &mut i32, left: &str, right: &str, color| {
        if *y < inner.bottom() {
            let end = canvas.right(inner.right(), *y, right, Ink::new(color)) - 2;
            canvas.text(inner.x, *y, &canvas.fit(left, end - inner.x), Ink::new(palette.text));
        }
        *y += 1;
    };
    if !review.goals.is_empty() {
        heading(canvas, &mut y, "Goals");
        for goal in &review.goals {
            let change = goal.after - goal.before;
            let text = if change == 0.0 {
                "no change".to_owned()
            } else {
                format!("{} to {}", signed(change), value_text(goal.after, &goal.unit))
            };
            let color = if goal.is_progress { palette.good } else { palette.warn };
            row(canvas, &mut y, &goal.title, &text, color);
        }
        y += 1;
    }
    if !review.habits.is_empty() {
        heading(canvas, &mut y, "Habits");
        for habit in &review.habits {
            let color = if habit.done as f64 >= habit.per_week { palette.good } else { palette.warn };
            row(canvas, &mut y, &habit.title, &format!("{} of {}", habit.done, habit.per_week), color);
        }
        y += 1;
    }
    heading(canvas, &mut y, "Also");
    if let Some(change) = review.weight_change {
        row(canvas, &mut y, "Weight", &signed(change), palette.text);
    }
    if review.focus.minutes + review.focus_before.minutes > 0 {
        row(canvas, &mut y, "Focus", &focus_told(review), palette.text);
    }
    let (income, spent) = (amount_text(review.income), amount_text(review.spent));
    let money = format!("{income} {0} in, {spent} {0} out", review.currency);
    row(canvas, &mut y, "Money", &money, palette.text);
    if !review.finished.is_empty() {
        row(canvas, &mut y, "Finished", &review.finished.join(", "), palette.good);
    }
}

fn focus_told(review: &Review) -> String {
    let (now, before) = (review.focus.minutes, review.focus_before.minutes);
    let change = match now.cmp(&before) {
        Ordering::Greater => format!(", {} more", length_text(now - before)),
        Ordering::Less => format!(", {} less", length_text(before - now)),
        Ordering::Equal => String::new(),
    };
    format!("{} in {}{change}", length_text(now), counted(review.focus.rounds as usize, "round"))
}

fn answers(note: &ReviewNote) -> [Option<&String>; 3] {
    [note.went_well.as_ref(), note.change.as_ref(), note.focus.as_ref()]
}

fn paint_notes(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let review = &screen.data.review;
    let id = RowId::Review(review.week);
    let is_active = screen.is_selected(&id);
    let aside = if review.note.is_some() { "Space: change" } else { "Space: write, 5 minutes" };
    let inner = panel(canvas, area, "Look back", aside, is_active);
    screen.mark_row(area, id);
    let palette = canvas.palette;
    let shown = match screen.selected() {
        Some(RowId::Review(week)) if *week != review.week => {
            review.earlier.iter().find(|note| note.week == *week)
        }
        _ => review.note.as_ref(),
    };
    let given = shown.map_or([None; 3], answers);
    let mut y = inner.y;
    for (question, answer) in QUESTIONS.iter().zip(given) {
        if y >= inner.bottom() {
            return;
        }
        canvas.text(inner.x, y, question, Ink::new(palette.accent));
        y += 1;
        let (text, color) = answer.map_or(("–", palette.muted), |text| (text.as_str(), palette.bright));
        for line in wrapped(canvas, text, inner.width) {
            if y < inner.bottom() {
                canvas.text(inner.x, y, &line, Ink::new(color));
            }
            y += 1;
        }
        y += 1;
    }
}

fn paint_earlier(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let review = &screen.data.review;
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Review(week) if *week != review.week));
    let inner = panel(canvas, area, "Earlier weeks", "", is_active);
    let mut items: Vec<Item<'_>> = review
        .earlier
        .iter()
        .map(|note| {
            Item::row(RowId::Review(note.week), move |canvas, line| {
                let palette = canvas.palette;
                let week = note.week.strftime("%-d %b %Y").to_string();
                canvas.text(line.x, line.y, &week, Ink::new(palette.muted));
                let x = line.x + 13;
                let text = answers(note).into_iter().rev().flatten().next().cloned().unwrap_or_default();
                canvas.text(x, line.y, &canvas.fit(&text, line.right() - x), Ink::new(palette.text));
            })
        })
        .collect();
    if items.is_empty() {
        items.push(Item::Heading("Your past reviews will be here".to_owned()));
    }
    list::paint(canvas, inner, screen, &items);
}
