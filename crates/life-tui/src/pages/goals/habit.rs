use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{Chip, chip, placed};
use crate::habits::{OnHabit, days_up_to, mark_of};
use crate::keys::Act;
use crate::panel::{big_number, fact, fact_or_hint, panel};
use crate::screen::{Hit, RowId, Screen};
use crate::theme::{Palette, Rgb};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::capture::times_a_week;
use life_core::habit::{HabitDay, HabitToday, PartOfDay};

const HEAD_HEIGHT: i32 = 4;
const DAY_HEIGHT: i32 = 3;
const YEAR_HEIGHT: i32 = 8;
const NARROWEST_CELL: i32 = 5;
const WIDEST_CELL: i32 = 8;
const NAMES: [&str; 7] = ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Beside {
    TheLists,
    Nothing,
}

pub fn paint(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    (habit, day): (&HabitToday, Date),
    beside: Beside,
) {
    let often = times_a_week(habit.per_week);
    let aside = match &habit.daily {
        Some(daily) => format!("{}, {often}", daily.told()),
        None => often,
    };
    let inner = panel(canvas, area, &habit.title, &aside, screen.is_on_a_habit_day());
    let month = screen.habit_month();
    let weeks = weeks_in(month);
    let needed = weeks + 3 + DAY_HEIGHT;
    let mut y = inner.y;
    if inner.height >= needed + HEAD_HEIGHT {
        paint_head(canvas, inner, habit);
        y += HEAD_HEIGHT;
    }
    let rows = (weeks + 2).min(inner.bottom() - y);
    paint_month(canvas, Area::new(inner.x, y, inner.width, rows), screen, habit, month);
    y += weeks + 3;
    if y < inner.bottom() {
        let mut chips = chips(screen, habit, day);
        if beside == Beside::Nothing {
            chips.push(chip("Esc", "back", Hit::Act(Act::Close)));
        }
        paint_day(
            canvas,
            Area::new(inner.x, y, inner.width, inner.bottom() - y),
            screen,
            (habit, day),
            chips,
        );
    }
    y += DAY_HEIGHT;
    if y + YEAR_HEIGHT <= inner.bottom() {
        paint_year(canvas, Area::new(inner.x, y, inner.width, YEAR_HEIGHT), habit);
        y += YEAR_HEIGHT + 1;
    }
    if inner.bottom() > y {
        let hint = "Press i: after what do you do it?";
        y = fact_or_hint(canvas, inner, y, "Cue", habit.cue.as_deref(), hint);
    }
    for (label, text) in facts(screen, habit) {
        if y < inner.bottom() {
            y = fact(canvas, inner, y, label, &text);
        }
    }
}

fn facts(screen: &Screen, habit: &HabitToday) -> Vec<(&'static str, String)> {
    let mut facts = Vec::new();
    if let Some(goal) = habit.goal.as_deref().and_then(|goal| screen.goal(goal)) {
        facts.push(("Goal", goal.title.clone()));
    }
    if habit.part_of_day.is_some() {
        facts.push(("When", PartOfDay::title(habit.part_of_day).to_owned()));
    }
    if !habit.remind.is_empty() {
        facts.push(("Reminds", habit.remind.join(", ")));
    }
    facts
}

fn paint_head(canvas: &mut Canvas<'_, '_>, area: Area, habit: &HabitToday) {
    let palette = canvas.palette;
    let share = format!("{:.0}%", habit.strength * 100.0);
    let after =
        big_number(canvas, area.x, area.y, &share, palette.good, palette.good.mix(palette.bright, 0.4)) + 3;
    let week = format!("{} of {} in the last 7 days", habit.done_this_week, habit.per_week);
    canvas.text(after, area.y, &canvas.fit(&week, area.right() - after), Ink::new(palette.bright));
    let note = "A missed day costs little, a week costs more";
    canvas.text(after, area.y + 1, &canvas.fit(note, area.right() - after), Ink::new(palette.muted));
}

fn color_of(palette: Palette, day: HabitDay) -> Rgb {
    match () {
        () if day.is_done() => palette.good,
        () if day.is_partly_done() => palette.good.mix(palette.raised, 0.3),
        () => palette.faint,
    }
}

fn offset_of(month: Date) -> i32 {
    i32::from(month.first_of_month().weekday().to_monday_zero_offset())
}

fn weeks_in(month: Date) -> i32 {
    (offset_of(month) + i32::from(month.days_in_month()) + 6) / 7
}

fn paint_month(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, habit: &HabitToday, month: Date) {
    if area.height < 3 {
        return;
    }
    let palette = canvas.palette;
    let today = habit.seen_on;
    let muted = Ink::new(palette.muted);
    let title = month.strftime("%B %Y").to_string();
    let after = canvas.text(area.x, area.y, &title, Ink::new(palette.bright).bold()) + 3;
    let place = |canvas: &mut Canvas<'_, '_>, end: i32, text: &str, hit: Hit| {
        let start = canvas.right(end, area.y, text, Ink::new(palette.text));
        screen.mark(Area::new(start, area.y, end - start, 1), hit);
        start
    };
    let mut end = area.right() + 1;
    if month < today.first_of_month() {
        end = place(canvas, end, " › ", Hit::HabitMonth(1));
        let this_day = RowId::HabitDay(habit.reference.clone(), today);
        end = place(canvas, end, " today ", Hit::Row(this_day));
    }
    end = place(canvas, end, " ‹ ", Hit::HabitMonth(-1));
    let legend = if habit.daily.is_some() { "■ done  ▪ partly  · not" } else { "■ done  · not" };
    if after + canvas.width_of(legend) < end {
        canvas.text(after, area.y, legend, muted);
    }
    let cell = (area.width / 7).clamp(NARROWEST_CELL.min(area.width / 7).max(1), WIDEST_CELL);
    for (index, name) in NAMES.iter().enumerate() {
        canvas.text(area.x + index as i32 * cell, area.y + 1, name, muted);
    }
    let offset = offset_of(month);
    let place_of = |day: Date| {
        let index = offset + i32::from(day.day()) - 1;
        Area::new(area.x - 1 + index % 7 * cell, area.y + 2 + index / 7, cell, 1)
    };
    for day in days_up_to(month, month.last_of_month()) {
        let place = place_of(day);
        if place.y >= area.bottom() {
            break;
        }
        let number = format!("{:>2}", day.day());
        if day > today {
            canvas.text(place.x + 1, place.y, &number, muted.italic());
            continue;
        }
        let id = RowId::HabitDay(habit.reference.clone(), day);
        if screen.is_selected(&id) {
            canvas.fill(place, palette.selection);
        }
        let ink = if day == today { Ink::new(palette.accent).bold() } else { muted };
        let paper = if screen.is_selected(&id) { palette.selection } else { palette.raised };
        let before = canvas.legible_on(Some(paper));
        canvas.text(place.x + 1, place.y, &number, ink);
        canvas.legible_on(before);
        let on_day = habit.on(day);
        canvas.text(place.x + 4, place.y, mark_of(on_day), Ink::new(color_of(palette, on_day)));
        screen.mark_row(place, id);
    }
}

fn state_told(habit: &HabitToday, day: Date) -> String {
    let on_day = habit.on(day);
    let state = match () {
        () if on_day.is_done() => "done",
        () if on_day.is_partly_done() => "partly done",
        () if day == habit.seen_on => "not yet",
        () => "not done",
    };
    match habit.progress_on(day) {
        Some(progress) => format!("{progress}, {state}"),
        None => state.to_owned(),
    }
}

fn chips(screen: &Screen, habit: &HabitToday, day: Date) -> Vec<Chip> {
    let is_day = screen.is_on_a_habit_day();
    let id = if is_day {
        RowId::HabitDay(habit.reference.clone(), day)
    } else {
        RowId::Habit(habit.reference.clone())
    };
    let on = |what: OnHabit| Hit::OnHabit(what, id.clone());
    let is_done = habit.on(day).is_done();
    match &habit.daily {
        _ if !is_day && !habit.is_active() => vec![chip("Space", "go on", on(OnHabit::Press))],
        None => vec![chip("Space", if is_done { "not done" } else { "done" }, on(OnHabit::Press))],
        Some(daily) => vec![
            chip("+", daily.told_part(daily.portion), on(OnHabit::More)),
            chip("-", "take back", on(OnHabit::Less)),
            chip("X", "all", on(OnHabit::Fill)),
            chip("Enter", "amount", on(OnHabit::Type)),
        ],
    }
}

fn paint_day(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    (habit, day): (&HabitToday, Date),
    chips: Vec<Chip>,
) {
    let palette = canvas.palette;
    let name = if day == habit.seen_on { "Today".to_owned() } else { day.strftime("%A, %-d %B").to_string() };
    let x = canvas.text(area.x, area.y, &name, Ink::new(palette.bright)) + 2;
    let state = canvas.fit(&state_told(habit, day), area.right() - x);
    let color = if habit.on(day).share > 0.0 { palette.good } else { palette.muted };
    canvas.text(x, area.y, &state, Ink::new(color));
    if area.height > 1
        && let Some(line) = placed(canvas, chips, area.width).into_iter().next()
    {
        for (x, chip) in line {
            chip.paint(canvas, area.x + x, area.y + 1, screen);
        }
    }
}

fn paint_year(canvas: &mut Canvas<'_, '_>, area: Area, habit: &HabitToday) {
    const NAMES: i32 = 5;
    let palette = canvas.palette;
    let today = habit.seen_on;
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
            let on_day = habit.on(day);
            canvas.text(x, area.y + 1 + row as i32, mark_of(on_day), Ink::new(color_of(palette, on_day)));
        }
    }
}
