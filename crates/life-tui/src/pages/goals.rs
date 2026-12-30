pub mod birth;
mod countdown;
mod habit;
mod mountains;
mod path;
pub mod signs;

pub use self::mountains::{sign_of, time_told};

use self::habit::Beside;
use super::{TWO_COLUMNS_FROM, side_by_side, stacked};
use crate::canvas::{Area, Canvas, Ink};
use crate::chart::{self, Plot};
use crate::goals::{color_of, color_of_forecast, distance_told};
use crate::habits::Shelf;
use crate::keys::Act;
use crate::list::{self, Item, shelf_item};
use crate::panel::{LABEL, PANEL_FRAME, card, panel, told_fact, wrapped};
use crate::road::Road;
use crate::screen::{Hit, RowId, Screen, counted};
use jiff::civil::Date;
use life_core::goal::{GoalNow, Reached};
use life_core::series::days_between;
use life_core::text::value_text;
use life_core::views::GoalsView;

const ADD_A_GOAL: &str = "Press a: goal Spanish 0..500 words @06-01";
const LEAST_GOALS: i32 = 5;
const LEAST_LIST: i32 = 4;
const LEAST_FOR_TWO_COLUMNS: i32 = 12;
const LEAST_FOR_A_HEAD: i32 = 8;
const SMALL_PATH: i32 = 7;
const ROOM_FOR_A_BAR: i32 = 50;
const ROOM_FOR_A_BAR_AND_WORDS: i32 = 64;
const DISTANCE: i32 = 16;
const SIDE: i32 = 3;
const TALLEST_FIRST_PATH: i32 = 16;
const FIRST_STEPS: [(&str, &str); 4] = [
    ("1", "Press a and type what you want to reach, from where to where, and by when."),
    ("", "goal Learn Spanish 0..500 words @2027-06-01"),
    ("2", "Press i on the goal to add why it matters and a plan: \"If it is 8:00, I learn 5 words\"."),
    ("3", "Add a habit that moves it forward: habit Learn words, after coffee"),
];

const ROOM_FOR_THE_PAGES: i32 = 20;

pub fn paint_switch(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let now = screen.goals_view();
    let sides = [(GoalsView::Mountains, "Big goals"), (GoalsView::Goals, "Small goals and habits")];
    let width: i32 = sides.iter().map(|(_, words)| canvas.width_of(words) + 2).sum::<i32>() + 3;
    if width > area.width - ROOM_FOR_THE_PAGES {
        return;
    }
    let mut x = area.right() - width;
    for (view, words) in sides {
        let place = Area::new(x, area.y, canvas.width_of(words) + 2, 1);
        if view == now {
            canvas.fill(place, palette.selection);
        }
        let before = canvas.legible_on(Some(if view == now { palette.selection } else { palette.base }));
        let ink = if view == now { Ink::new(palette.bright).bold() } else { Ink::new(palette.accent) };
        canvas.text(x + 1, area.y, words, ink);
        canvas.legible_on(before);
        screen.mark(place, Hit::GoalsView(view));
        x = place.right();
    }
    canvas.text(x + 1, area.y, "v", Ink::new(palette.muted));
    canvas.press(Area::new(x, area.y, 3, 1), Act::NextView);
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if screen.is_on_mountains() {
        mountains::paint(canvas, area, screen);
        return;
    }
    let before = canvas.legible_on(Some(canvas.palette.raised));
    paint_page(canvas, area, screen);
    canvas.legible_on(before);
}

pub fn paint_a_birth(canvas: &mut Canvas<'_, '_>, body: Area, screen: &Screen) {
    match (&screen.sign_picker, &screen.birth) {
        (Some(picker), _) => signs::paint(canvas, body, screen, picker),
        (None, Some(birth)) => birth::paint(canvas, body, screen, birth),
        (None, None) => {}
    }
}

fn paint_page(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let shown = screen.selected();
    let habit = shown.and_then(|id| screen.habit_at(id));
    let countdown = match shown {
        Some(RowId::Countdown(reference)) => screen.countdown(reference),
        _ => None,
    };
    let has_two_columns = area.width >= TWO_COLUMNS_FROM && area.height >= LEAST_FOR_TWO_COLUMNS;
    screen.goals.has_two_columns.set(has_two_columns);
    if !has_two_columns {
        match habit.filter(|_| screen.is_on_a_habit_day()) {
            Some(shown) => habit::paint(canvas, area, screen, shown, Beside::Nothing),
            None if screen.rows().is_empty() => paint_start(canvas, area, screen),
            None => paint_in_one_list(canvas, area, screen),
        }
        return;
    }
    if screen.rows().is_empty() {
        paint_start(canvas, area, screen);
        return;
    }
    let [left, right] = side_by_side(area, [46, 54]);
    paint_lists(canvas, left, screen);
    match (habit, countdown, screen.shown_goal()) {
        (Some(shown), _, _) => habit::paint(canvas, right, screen, shown, Beside::TheLists),
        (None, Some(countdown), _) => countdown::paint(canvas, right, screen, countdown),
        (None, None, Some(goal)) => path::paint(canvas, right, screen, goal),
        (None, None, None) => paint_start(canvas, right, screen),
    }
}

fn habit_items(screen: &Screen) -> Vec<Item<'_>> {
    let mut items = list::habit_items(screen);
    items.extend(list::resting_items(screen));
    items
}

fn reached_items(screen: &Screen) -> Vec<Item<'_>> {
    let reached = &screen.data.today.reached;
    if reached.is_empty() {
        return Vec::new();
    }
    let is_open = screen.habits.is_open(Shelf::Goals);
    let row = |reached: &Reached| {
        let title = reached.goal.title.clone();
        let on = reached.on.strftime("%-d %b %Y").to_string();
        Item::row(RowId::Goal(reached.goal.reference.clone()), move |canvas, line| {
            let palette = canvas.palette;
            canvas.text(line.x, line.y, "■", Ink::new(palette.good));
            let end = canvas.right(line.right(), line.y, &on, Ink::new(palette.muted)) - 2;
            let title = canvas.fit(&title, end - line.x - 3);
            canvas.text(line.x + 3, line.y, &title, Ink::new(palette.text));
        })
    };
    let shelf = shelf_item(Shelf::Goals, format!("{} reached", reached.len()), is_open);
    std::iter::once(shelf).chain(reached.iter().filter(|_| is_open).map(row)).collect()
}

fn paint_goal_line(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, goal: &GoalNow) {
    let palette = canvas.palette;
    let color = color_of(palette, goal);
    let is_shown = screen.shown_goal().is_some_and(|shown| shown.reference == goal.reference);
    let left = path::time_left_of(screen, goal);
    let end = canvas.right(line.right(), line.y, &left, Ink::new(palette.muted)) - 2;
    let has_bar = line.width >= ROOM_FOR_A_BAR;
    let start = line.x + if has_bar { line.width * 2 / 5 } else { end - line.x };
    let ink = Ink::new(if is_shown { palette.bright } else { palette.text });
    let title = canvas.fit(&goal.title, start - 2 - line.x);
    canvas.text(line.x, line.y, &title, if is_shown { ink.bold() } else { ink });
    if has_bar {
        let mut end = line.right() - "13 weeks left".len() as i32 - 2;
        if line.width >= ROOM_FOR_A_BAR_AND_WORDS {
            let ink = Ink::new(color_of_forecast(palette, goal));
            canvas.text(end - DISTANCE, line.y, &canvas.fit(&distance_told(goal), DISTANCE), ink);
            end -= DISTANCE + 2;
        }
        let width = end - start;
        let bar = Area::new(start, line.y, width.min(end - start), 1);
        canvas.bar(bar, goal.progress, Some(goal.expected), color);
    }
}

fn paint_goal(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, goal: &GoalNow) {
    let palette = canvas.palette;
    let color = Ink::new(color_of_forecast(palette, goal));
    let is_shown = screen.shown_goal().is_some_and(|shown| shown.reference == goal.reference);
    let muted = Ink::new(palette.muted);
    let end = canvas.right(line.right(), line.y, &path::time_left_of(screen, goal), muted) - 2;
    let title = canvas.fit(&goal.title, end - line.x);
    let ink = Ink::new(palette.bright);
    canvas.text(line.x, line.y, &title, if is_shown { ink.bold() } else { ink });
    let distance = distance_told(goal);
    let mut width = line.width;
    if line.height < 3 {
        width = canvas.right(line.right(), line.y + 1, &distance, color) - 2 - line.x;
    }
    let bar = Area::new(line.x, line.y + 1, width, 1);
    canvas.bar(bar, goal.progress, Some(goal.expected), color_of(palette, goal));
    if line.height >= 3 {
        let y = line.y + 2;
        let end = canvas.right(line.right(), y, &distance, color) - 2;
        let x = canvas.text(line.x, y, &value_text(goal.current, ""), color);
        let target = format!(" → {}", value_text(goal.target, &goal.unit));
        canvas.text(x, y, &canvas.fit(&target, end - x), muted);
    }
}

fn goal_items(screen: &Screen, height: i32, has_gaps: bool) -> Vec<Item<'_>> {
    let mut items = Vec::new();
    for goal in &screen.data.today.goals {
        if has_gaps && !items.is_empty() {
            items.push(Item::Gap);
        }
        items.push(Item::tall(RowId::Goal(goal.reference.clone()), height, move |canvas, line| {
            if height == 1 {
                paint_goal_line(canvas, line, screen, goal);
            } else {
                paint_goal(canvas, line, screen, goal);
            }
        }));
    }
    let reached = reached_items(screen);
    if !reached.is_empty() && !items.is_empty() && height > 1 {
        items.push(Item::Gap);
    }
    items.extend(reached);
    items
}

fn paint_goals(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Goal(_) | RowId::Shelf(Shelf::Goals)));
    let aside = if screen.data.today.goals.is_empty() { "" } else { "┃ today" };
    let inner = panel(canvas, area, "Goals", aside, is_active);
    let kinds = [(3, true), (2, true), (2, false)].map(|(height, gaps)| goal_items(screen, height, gaps));
    let items = kinds.into_iter().reduce(
        |taller, next| {
            if list::height(&taller) <= inner.height { taller } else { next }
        },
    );
    let items = items.unwrap_or_default();
    if items.is_empty() {
        let text = canvas.fit(ADD_A_GOAL, inner.width);
        canvas.hint(inner.x, inner.y, &text, Ink::new(canvas.palette.muted));
        return;
    }
    list::paint(canvas, inner, screen, &items);
}

fn paint_in_one_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let shown = screen.shown_goal();
    let mut inner = if shown.is_some() {
        card(canvas, area);
        Area::new(area.x + SIDE, area.y + 1, area.width - 2 * SIDE, area.height - 2)
    } else {
        panel(canvas, area, "Goals and habits", "", true)
    };
    if let Some(goal) = shown.filter(|_| inner.height >= LEAST_FOR_A_HEAD) {
        let mut take = |height: i32| {
            let part = Area::new(inner.x, inner.y, inner.width, height);
            inner = Area::new(inner.x, inner.y + height, inner.width, inner.height - height);
            part
        };
        path::paint_head_in_one_line(canvas, take(1), screen, goal);
        let has_road =
            area.height - 2 >= SMALL_PATH + 3 + LEAST_LIST && area.width - 2 * SIDE >= Road::LEAST_COLUMNS;
        if has_road {
            let tall = area.height - 2 - 3 - LEAST_LIST * 3;
            path::paint_road(canvas, take(Road::rows_within(tall.max(SMALL_PATH))), screen, Some(goal));
        }
        path::paint_outlook_line(canvas, take(1), screen, goal);
        take(1);
    }
    let mut items = goal_items(screen, 1, false);
    if screen.data.today.goals.is_empty() {
        items.insert(0, Item::Heading(ADD_A_GOAL.to_owned()));
    }
    let sections = [
        ("Next steps", shown.map(|goal| path::step_items(screen, goal)).unwrap_or_default()),
        ("Habits", habit_items(screen)),
        ("Countdowns", countdown::items(screen)),
    ];
    for (title, rows) in sections {
        if rows.is_empty() {
            continue;
        }
        if !items.is_empty() {
            items.push(Item::Gap);
        }
        items.push(Item::Heading(title.to_owned()));
        items.extend(rows);
    }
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
        let mut items = goal_items(screen, 2, false);
        for (title, rows) in [("Habits", habits), ("Countdowns", countdowns)] {
            if !rows.is_empty() {
                items.extend([Item::Gap, Item::Heading(title.to_owned())]);
                items.extend(rows);
            }
        }
        let inner = panel(canvas, area, "Goals and habits", "", !screen.is_on_a_step());
        list::paint(canvas, inner, screen, &items);
        screen.mark(area, Hit::Habits);
        return;
    }
    let habits_height = habits_height.min(area.height / 2);
    let goals = area.height - habits_height - countdowns_height;
    let [goals, habit_area, countdown_area] = stacked(area, [goals, habits_height, countdowns_height]);
    paint_goals(canvas, goals, screen);
    paint_habit_list(canvas, habit_area, screen, &habits);
    if !countdowns.is_empty() {
        let is_active =
            screen.is_pane_active(|id| matches!(id, RowId::Countdown(_) | RowId::Shelf(Shelf::Countdowns)));
        let inner = panel(canvas, countdown_area, "Countdowns", "", is_active);
        list::paint(canvas, inner, screen, &countdowns);
    }
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let mut inner = panel(canvas, area, "Your first goal", "", false);
    if screen.data.big_goals.all.is_empty() {
        let used = offer_a_big_goal(canvas, inner, screen) - inner.y;
        inner = Area { y: inner.y + used, height: inner.height - used, ..inner };
    }
    let lines = FIRST_STEPS.iter().map(|(_, text)| wrapped(canvas, text, inner.width - LABEL).len() as i32);
    let texts: i32 = lines.sum();
    let gaps = FIRST_STEPS.len() as i32;
    let gap = i32::from(inner.height >= texts + gaps + SMALL_PATH);
    let rows = Road::rows_within((inner.height - 1 - texts - gap * gaps).min(TALLEST_FIRST_PATH));
    path::paint_road(canvas, Area::new(inner.x, inner.y, inner.width, rows), screen, None);
    let mut y = inner.y + rows + i32::from(rows > 0);
    for (label, text) in FIRST_STEPS {
        y = told_fact(canvas, inner, y, label, text) + gap;
    }
}

fn offer_a_big_goal(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) -> i32 {
    let palette = canvas.palette;
    let end = canvas.text(area.x, area.y, "O", Ink::new(palette.accent).bold());
    let way = canvas.fit(&screen.way_to_a_big_goal(), area.right() - end - 1);
    let end = canvas.text(end + 1, area.y, &way, Ink::new(palette.bright).bold());
    canvas.press(Area::new(area.x, area.y, end - area.x, 1), Act::AddFilter);
    let example = canvas.fit("Buy a house, ride across all Japan", area.right() - end - 3);
    canvas.text(end + 3, area.y, &example, Ink::new(palette.muted));
    if area.height > 1 {
        let small = canvas.fit("Or a small one, for the coming months:", area.width);
        canvas.text(area.x, area.y + 1, &small, Ink::new(palette.muted));
    }
    area.y + if area.height > 12 { 3 } else { 2 }
}

fn paint_habit_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, items: &[Item<'_>]) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Habit(_) | RowId::Shelf(Shelf::Habits)));
    let aside = if items.is_empty() { "" } else { "this week, strength" };
    let inner = panel(canvas, area, "Habits", aside, is_active);
    if items.is_empty() {
        let text = canvas.fit("Press a: habit Read 20 pages, in bed", inner.width);
        canvas.hint(inner.x, inner.y, &text, Ink::new(canvas.palette.muted));
        return;
    }
    list::paint(canvas, inner, screen, items);
    screen.mark(area, Hit::Habits);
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
        late => format!("At this pace: {shown}, {} later", counted(-late as usize, "day")),
    }
}
