use super::{TWO_COLUMNS_FROM, cockpit, side_by_side, stacked};
use crate::canvas::{Area, Canvas, Ink};
use crate::chart::{self, Plot};
use crate::list::{self, Item};
use crate::panel::{PANEL_FRAME, big_number, fact, panel};
use crate::screen::{RowId, Screen, counted};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::capture::times_a_week;
use life_core::goal::GoalNow;
use life_core::series::days_between;
use life_core::text::{signed, value_text};
use life_core::today::{EntryState, HabitToday};

const FACTS_HEIGHT: i32 = 11;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let habits = screen.data.today.habits.len().max(1) as i32 + PANEL_FRAME;
    if area.width < TWO_COLUMNS_FROM {
        let mut items = cockpit::goal_items(screen, 3);
        items.push(Item::Gap);
        items.extend(list::habit_items(screen));
        let inner = panel(canvas, area, "Goals and habits", "", true);
        list::paint(canvas, inner, screen, &items);
        return;
    }
    let [left, right] = side_by_side(area, [46, 54]);
    let [goals, habit_area] = stacked(left, [left.height - habits.min(left.height / 2), left.height]);
    cockpit::paint_goals(canvas, goals, screen);
    cockpit::paint_habits(canvas, habit_area, screen);
    let habit = match screen.selected() {
        Some(RowId::Habit(reference)) => screen.habit(reference),
        _ => None,
    };
    let goal = match screen.selected() {
        Some(RowId::Goal(reference)) => screen.goal(reference),
        _ => screen.data.today.goals.first(),
    };
    match (habit, goal) {
        (Some(habit), _) => paint_habit(canvas, right, screen, habit),
        (None, Some(goal)) => paint_goal(canvas, right, screen, goal),
        (None, None) => paint_start(canvas, right),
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
        y = fact(canvas, inner, y, label, text) + 1;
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
    y = fact(canvas, inner, y, "Why", goal.why.as_deref().unwrap_or("Press i and write why it matters"));
    y = fact(canvas, inner, y, "Plan", goal.plan.as_deref().unwrap_or("Press i: If it is ..., I will ..."));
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

fn paint_habit(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, habit: &HabitToday) {
    let inner = panel(canvas, area, &habit.title, &times_a_week(habit.per_week), false);
    let palette = canvas.palette;
    let share = format!("{:.0}%", habit.strength * 100.0);
    let after =
        big_number(canvas, inner.x, inner.y, &share, palette.good, palette.good.mix(palette.bright, 0.4)) + 3;
    let week = format!("{} of {} in the last 7 days", habit.done_this_week, habit.per_week);
    canvas.text(after, inner.y, &canvas.fit(&week, inner.right() - after), Ink::new(palette.bright));
    let note = "One missed day costs little, a missed week costs more";
    canvas.text(after, inner.y + 1, &canvas.fit(note, inner.right() - after), Ink::new(palette.muted));
    let map = Area::new(inner.x, inner.y + 4, inner.width, 8);
    if map.bottom() <= inner.bottom() {
        paint_year_map(canvas, map, screen.data.today.day, habit);
    }
    let mut y = map.bottom() + 1;
    y = fact(canvas, inner, y, "Cue", habit.cue.as_deref().unwrap_or("Press i: after what do you do it?"));
    if let Some(goal) = habit.goal.as_deref().and_then(|goal| screen.goal(goal)) {
        fact(canvas, inner, y, "Goal", &goal.title);
    }
}

fn paint_year_map(canvas: &mut Canvas<'_, '_>, area: Area, today: Date, habit: &HabitToday) {
    const NAMES: i32 = 5;
    let palette = canvas.palette;
    for (row, name) in ["Mon", "", "Wed", "", "Fri", "", "Sun"].iter().enumerate() {
        canvas.text(area.x, area.y + 1 + row as i32, name, Ink::new(palette.muted));
    }
    let weeks = i64::from((area.width - NAMES) / 2).min(52);
    let monday = today.saturating_sub(i64::from(today.weekday().to_monday_zero_offset()).days());
    let mut free_from = area.x + NAMES;
    for back in (0..weeks).rev() {
        let week = monday.saturating_sub((back * 7).days());
        let x = area.x + NAMES + (weeks - 1 - back) as i32 * 2;
        let is_new_month = week.day() <= 7;
        if is_new_month && x >= free_from && x + 3 <= area.right() {
            let name = week.strftime("%b").to_string();
            free_from = canvas.text(x, area.y, &name, Ink::new(palette.muted)) + 1;
        }
        for (row, day) in week.series(1.day()).take(7).enumerate().filter(|(_, day)| *day <= today) {
            let (mark, color) =
                if habit.days.contains(&day) { ("■", palette.good) } else { ("·", palette.faint) };
            canvas.text(x, area.y + 1 + row as i32, mark, Ink::new(color));
        }
    }
}
