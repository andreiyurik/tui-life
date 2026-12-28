mod countdown;
mod habit;

use self::habit::Beside;
use super::{TWO_COLUMNS_FROM, cockpit, side_by_side, stacked};
use crate::canvas::{Area, Canvas, Ink};
use crate::chart::{self, Plot};
use crate::habits::Shelf;
use crate::list::{self, Item};
use crate::panel::{PANEL_FRAME, big_number, fact, fact_or_hint, panel, told_fact};
use crate::screen::{Hit, RowId, Screen, counted};
use jiff::civil::Date;
use life_core::goal::GoalNow;
use life_core::series::days_between;
use life_core::text::{signed, value_text};
use life_core::today::EntryState;

const FACTS_HEIGHT: i32 = 11;
const LEAST_GOALS: i32 = 5;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let shown = screen.selected();
    let habit = shown.and_then(|id| screen.habit_at(id));
    let countdown = match shown {
        Some(RowId::Countdown(reference)) => screen.countdown(reference),
        _ => None,
    };
    if area.width < TWO_COLUMNS_FROM {
        match habit.filter(|_| screen.is_on_a_habit_day()) {
            Some(shown) => habit::paint(canvas, area, screen, shown, Beside::Nothing),
            None => paint_in_one_list(canvas, area, screen),
        }
        return;
    }
    let [left, right] = side_by_side(area, [46, 54]);
    paint_lists(canvas, left, screen);
    let goal = match shown {
        Some(RowId::Goal(reference)) => screen.goal(reference),
        _ => screen.data.today.goals.first(),
    };
    match (habit, countdown, goal) {
        (Some(shown), _, _) => habit::paint(canvas, right, screen, shown, Beside::TheLists),
        (None, Some(countdown), _) => countdown::paint(canvas, right, screen, countdown),
        (None, None, Some(goal)) => paint_goal(canvas, right, screen, goal),
        (None, None, None) => paint_start(canvas, right),
    }
}

fn habit_items(screen: &Screen) -> Vec<Item<'_>> {
    let mut items = list::habit_items(screen);
    items.extend(list::resting_items(screen));
    items
}

fn paint_in_one_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if screen.rows().is_empty() {
        paint_start(canvas, area);
        return;
    }
    let mut items = cockpit::goal_items(screen, 3);
    items.push(Item::Gap);
    items.extend(habit_items(screen));
    let countdowns = countdown::items(screen);
    if !countdowns.is_empty() {
        items.extend([Item::Gap, Item::Heading("Countdowns".to_owned())]);
        items.extend(countdowns);
    }
    let inner = panel(canvas, area, "Goals and habits", "", true);
    list::paint(canvas, inner, screen, &items);
    screen.mark(area, Hit::Habits);
}

fn paint_lists(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let habits = habit_items(screen);
    let countdowns = countdown::items(screen);
    let habits_height = list::height(&habits).max(1) + PANEL_FRAME;
    let countdowns_height = if countdowns.is_empty() { 0 } else { list::height(&countdowns) + PANEL_FRAME };
    let least_for_goals = LEAST_GOALS + PANEL_FRAME;
    if !countdowns.is_empty() && habits_height + countdowns_height + least_for_goals > area.height {
        paint_in_one_list(canvas, area, screen);
        return;
    }
    let habits_height = habits_height.min(area.height / 2);
    let goals = area.height - habits_height - countdowns_height;
    let [goals, habit_area, countdown_area] = stacked(area, [goals, habits_height, countdowns_height]);
    cockpit::paint_goals(canvas, goals, screen);
    cockpit::paint_habit_list(canvas, habit_area, screen, &habits);
    if !countdowns.is_empty() {
        let is_active =
            screen.is_pane_active(|id| matches!(id, RowId::Countdown(_) | RowId::Shelf(Shelf::Countdowns)));
        let inner = panel(canvas, countdown_area, "Countdowns", "", is_active);
        list::paint(canvas, inner, screen, &countdowns);
    }
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area) {
    let inner = panel(canvas, area, "Your first goal", "", false);
    let mut y = inner.y;
    for (label, text) in [
        ("1", "Press a and type what you want to reach, from where to where, and by when."),
        ("", "goal Learn Spanish 0..500 words @2027-06-01"),
        ("2", "Press i on the goal to add why it matters and a plan: \"If it is 8:00, I learn 5 words\"."),
        ("3", "Add a habit that moves it forward: habit Learn words, after coffee"),
    ] {
        y = told_fact(canvas, inner, y, label, text) + 1;
    }
}

pub fn paint_goal_trend(canvas: &mut Canvas<'_, '_>, area: Area, goal: &GoalNow) {
    let color = if goal.on_track() { canvas.palette.good } else { canvas.palette.warn };
    let mut points = goal.points.clone();
    if points.first().is_none_or(|(day, _)| *day > goal.begin) {
        points.insert(0, (goal.begin, goal.start));
    }
    let plot = Plot {
        points: &points,
        from: goal.begin,
        to: goal.due,
        guide: Some([(goal.begin, goal.start), (goal.due, goal.target)]),
        level: None,
        color,
    };
    chart::labelled_trend(canvas, area, &plot, |value| value_text(value, ""));
}

pub fn forecast(reaches_on: Option<Date>, due: Date) -> String {
    let Some(day) = reaches_on else { return "At this pace you do not get there".to_owned() };
    let shown = day.strftime("%-d %B %Y");
    match days_between(day, due) {
        0 => format!("At this pace: {shown}, right on time"),
        early @ 1.. => {
            format!("At this pace: {shown}, {} early", counted(early as usize, "day"))
        }
        late => format!("At this pace: {shown}, {} late", counted(-late as usize, "day")),
    }
}

fn paint_goal(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, goal: &GoalNow) {
    let by = format!("by {}", goal.due.strftime("%-d %B %Y"));
    let inner = panel(canvas, area, &goal.title, &by, false);
    let palette = canvas.palette;
    let color = if goal.on_track() { palette.good } else { palette.warn };
    let share = format!("{:.0}%", goal.progress * 100.0);
    let after = big_number(canvas, inner.x, inner.y, &share, color, color.mix(palette.bright, 0.4)) + 3;
    let now = format!(
        "{} now, {} to go",
        value_text(goal.current, &goal.unit),
        value_text((goal.target - goal.current).abs(), &goal.unit)
    );
    canvas.text(after, inner.y, &canvas.fit(&now, inner.right() - after), Ink::new(palette.bright));
    let expected = format!("{:.0}% is where you should be today", goal.expected * 100.0);
    canvas.text(after, inner.y + 1, &canvas.fit(&expected, inner.right() - after), Ink::new(palette.muted));
    let forecast = forecast(goal.reaches_on, goal.due);
    if !goal.is_reached() && goal.per_week.is_some() {
        canvas.text(after, inner.y + 2, &canvas.fit(&forecast, inner.right() - after), Ink::new(color));
    }
    let chart_height = (inner.height - 4 - FACTS_HEIGHT).clamp(0, 26);
    if chart_height >= 5 {
        paint_goal_trend(canvas, Area::new(inner.x, inner.y + 4, inner.width, chart_height), goal);
    }
    let mut y = inner.y + 4 + if chart_height >= 5 { chart_height + 1 } else { 0 };
    let pace = goal.per_week.map_or_else(
        || format!("You need {} {} a week", signed(goal.needed_per_week), goal.unit),
        |pace| {
            let (now, need) = (signed(pace), signed(goal.needed_per_week));
            format!("{now} {} a week, you need {need}", goal.unit)
        },
    );
    y = fact(canvas, inner, y, "Pace", &pace);
    y = fact_or_hint(canvas, inner, y, "Why", goal.why.as_deref(), "Press i and write why it matters");
    y = fact_or_hint(canvas, inner, y, "Plan", goal.plan.as_deref(), "Press i: If it is ..., I will ...");
    let habits: Vec<String> = screen
        .data
        .today
        .habits
        .iter()
        .filter(|habit| habit.goal.as_ref() == Some(&goal.reference))
        .map(|habit| format!("{} {:.0}%", habit.title, habit.strength * 100.0))
        .collect();
    if !habits.is_empty() {
        y = fact(canvas, inner, y, "Habits", &habits.join(", "));
    }
    let open: Vec<&str> = screen
        .data
        .today
        .entries
        .iter()
        .chain(&screen.data.journal.later)
        .filter(|entry| entry.goal.as_ref() == Some(&goal.reference) && entry.state == EntryState::Open)
        .map(|entry| entry.text.as_str())
        .collect();
    if !open.is_empty() {
        fact(canvas, inner, y, "Next", &open.join(", "));
    }
}
