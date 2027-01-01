mod day;
mod hero;
mod light;
mod meters;

use super::TWO_COLUMNS_FROM;
use crate::canvas::{Area, Canvas, Ink};
use crate::cockpit::OnCockpit;
use crate::goals::{color_of, time_left_told};
use crate::habits::Shelf;
use crate::keys::Act;
use crate::list::{self, Item};
use crate::screen::{Hit, LOOK, RowId, Screen, action_of_need, counted};
use life_core::countdown::Countdown;
use life_core::goal::GoalNow;

const NOTHING_YET: &str = "Nothing yet. Press a to add the first thing";
const NOTHING_PLANNED: &str = "Nothing planned for today. Press a to add";
const CLOSE_THE_DAY: &str = "E close the day";
const GAP_BETWEEN_COUNTDOWNS: i32 = 3;
const ROOM_FOR_MORE: i32 = 4;
const WIDTH_FOR_METERS: i32 = 116;
const WIDTH_FOR_FOUR_LISTS: i32 = 170;
const WIDTH_FOR_A_DIAL: i32 = 66;
const HEIGHT_FOR_A_LARGE_DIAL: i32 = 32;
const HEIGHT_FOR_A_DIAL: i32 = 17;
const HEIGHT_FOR_COUNTDOWNS: i32 = 14;
const LARGE_DIAL: i32 = 54;
const LARGEST_DIAL: i32 = 74;
const SMALL_DIAL: i32 = 30;
const LISTS_BELOW_A_LARGE_DIAL: i32 = 16;
const SIDE: i32 = 2;
const ROOM_BESIDE_A_DIAL: i32 = 5;
const BETWEEN: i32 = 4;
const HEIGHT_FOR_AIR: i32 = 8;
const HEIGHT_FOR_THE_LIGHT_ALONE: i32 = 14;
const HEIGHT_FOR_AIR_AROUND_THE_LIGHT: i32 = 22;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let before = canvas.legible_on(Some(canvas.palette.base));
    paint_page(canvas, area, screen);
    canvas.legible_on(before);
}

fn paint_page(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let has_countdowns = screen.data.countdowns.shown_today().next().is_some();
    let is_wide = area.width >= TWO_COLUMNS_FROM;
    let has_line_of_days = has_countdowns && is_wide && area.height >= HEIGHT_FOR_COUNTDOWNS;
    let mut body = if has_line_of_days { paint_countdowns_below(canvas, area, screen) } else { area };
    if has_line_of_days && body.height > HEIGHT_FOR_A_LARGE_DIAL {
        body.height -= 1;
    }
    let has_dial = body.width >= WIDTH_FOR_A_DIAL && body.height >= HEIGHT_FOR_A_DIAL;
    let has_meters = body.width >= WIDTH_FOR_METERS && body.height >= HEIGHT_FOR_A_LARGE_DIAL;
    screen.cockpit.shows_the_one_thing.set(has_dial);
    let whole = body.height;
    let mut is_light_told = !screen.is_light_open();
    let mut take = |height: i32, gap: i32| {
        let height = height.min(body.height);
        let part = Area::new(body.x, body.y, body.width, height);
        let taken = (height + gap).min(body.height);
        body = Area::new(body.x, body.y + taken, body.width, body.height - taken);
        part
    };
    if has_meters {
        let columns = large_dial(area);
        let rows = day::rows_of(columns);
        let top = take(rows, 3);
        day::paint_large(canvas, Area::new(top.x, top.y, columns, rows), screen);
        let line = Area::new(top.x, top.y + rows + 1, columns + ROOM_BESIDE_A_DIAL, 1);
        light::paint_line(canvas, line, screen, Some(top.x + columns / 2));
        is_light_told = true;
        let hero = Area::new(top.x + columns + 7, top.y + 1, top.width - columns - 7, rows - 1);
        hero::paint(canvas, hero, screen, true);
        meters::paint(canvas, take(meters::ROWS, 2), screen);
    } else if has_dial {
        let rows = day::rows_of(SMALL_DIAL);
        let top = take(rows, 1);
        day::paint_small(canvas, Area::new(top.x, top.y, SMALL_DIAL, rows), screen);
        let hero = Area::new(top.x + SMALL_DIAL + 5, top.y + 1, top.width - SMALL_DIAL - 5, rows - 1);
        if !is_light_told && hero.width >= light::WIDTH {
            light::paint_sheet(canvas, hero, screen, false);
            is_light_told = true;
        } else {
            hero::paint(canvas, hero, screen, false);
        }
        let line = take(1, i32::from(whole >= HEIGHT_FOR_AIR_AROUND_THE_LIGHT));
        light::paint_line(canvas, Area::new(line.x + 1, line.y, line.width - 2, 1), screen, None);
        meters::paint_line(canvas, take(1, 1), screen);
    } else {
        if whole >= 3 {
            day::paint_line(canvas, take(1, 0), screen);
        }
        if whole >= HEIGHT_FOR_THE_LIGHT_ALONE {
            let line = take(1, 0);
            light::paint_line(canvas, Area::new(line.x + 2, line.y, line.width - 4, 1), screen, None);
        }
        if whole >= 6 {
            meters::paint_line(canvas, take(1, 1), screen);
        }
    }
    if !is_light_told {
        let sheet = take(light::ROWS, 1);
        let sheet = Area::new(sheet.x + SIDE, sheet.y, sheet.width - 2 * SIDE, sheet.height);
        light::paint_sheet(canvas, sheet, screen, false);
    }
    paint_lists(canvas, body, screen, has_line_of_days);
}

fn large_dial(area: Area) -> i32 {
    let by_width = (area.width * 54 / 124).clamp(LARGE_DIAL, LARGEST_DIAL);
    let fits = |columns: &i32| {
        day::rows_of(*columns) + 3 + meters::ROWS + 2 + LISTS_BELOW_A_LARGE_DIAL <= area.height
    };
    (LARGE_DIAL..=by_width).rev().find(fits).unwrap_or(LARGE_DIAL)
}

fn paint_lists(canvas: &mut Canvas<'_, '_>, body: Area, screen: &Screen, has_line_of_days: bool) {
    let inner = Area::new(body.x + SIDE, body.y, body.width - 2 * SIDE, body.height);
    let columns = |shares: &[i32]| -> Vec<Area> {
        let room = inner.width - BETWEEN * (shares.len() as i32 - 1);
        let whole: i32 = shares.iter().sum();
        let mut x = inner.x;
        let place = |share: &i32| {
            let area = Area::new(x, inner.y, room * share / whole, inner.height);
            x = area.right() + BETWEEN;
            area
        };
        shares.iter().map(place).collect()
    };
    if inner.width < TWO_COLUMNS_FROM - 2 * SIDE {
        paint_everything_in_one_list(canvas, inner, screen, has_line_of_days);
    } else if inner.width < WIDTH_FOR_METERS - 2 * SIDE {
        let areas = columns(&[56, 44]);
        paint_day(canvas, areas[0], screen);
        paint_the_rest(canvas, areas[1], screen);
    } else if inner.width < WIDTH_FOR_FOUR_LISTS {
        let areas = columns(&[48, 40, 24]);
        paint_day(canvas, areas[0], screen);
        paint_needs(canvas, areas[1], screen);
        paint_habits(canvas, areas[2], screen, true);
    } else {
        let areas = columns(&[66, 45, 34, 35]);
        paint_day(canvas, areas[0], screen);
        paint_needs(canvas, areas[1], screen);
        paint_habits(canvas, areas[2], screen, false);
        paint_goals(canvas, areas[3], screen);
    }
}

fn paint_countdowns_below(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) -> Area {
    let palette = canvas.palette;
    let line = Area::new(area.x + 1, area.bottom() - 1, area.width - 2, 1);
    let shown: Vec<&Countdown> = screen.data.countdowns.shown_today().collect();
    let widths: Vec<i32> = shown.iter().map(|countdown| countdown_width(canvas, countdown)).collect();
    let chosen = shown.iter().position(|one| screen.is_selected(&RowId::Countdown(one.reference.clone())));
    let first = (0..=chosen.unwrap_or(0))
        .find(|first| {
            let gaps = (chosen.unwrap_or(0) - first) as i32 * GAP_BETWEEN_COUNTDOWNS;
            widths[*first..=chosen.unwrap_or(0)].iter().sum::<i32>() + gaps + ROOM_FOR_MORE <= line.width
        })
        .or(chosen)
        .unwrap_or(0);
    let mut x = line.x;
    for (at, countdown) in shown.iter().enumerate().skip(first) {
        let is_last = at + 1 == shown.len();
        let room = line.right() - x - if is_last { 0 } else { ROOM_FOR_MORE };
        if widths[at] > room && at > first {
            canvas.text(x, line.y, &format!("+{}", shown.len() - at), Ink::new(palette.muted));
            break;
        }
        let id = RowId::Countdown(countdown.reference.clone());
        let place = Area::new(x - 1, line.y, widths[at].min(room) + 2, 1);
        let mut paper = palette.base;
        if screen.is_selected(&id) {
            paper = palette.selection;
            canvas.fill(place, paper);
        }
        let before = canvas.legible_on(Some(paper));
        let sign = if countdown.pinned { "★" } else { "◆" };
        x = canvas.text(x, line.y, sign, Ink::new(palette.accent)) + 1;
        let when = countdown.when();
        let title = canvas.fit(&countdown.label(), room - canvas.width_of(&when) - 3);
        let title_ink = Ink::new(if countdown.is_today() { palette.bright } else { palette.text });
        x = canvas.text(x, line.y, &title, title_ink) + 1;
        let when_ink = Ink::new(if countdown.is_today() { palette.accent } else { palette.muted });
        x = canvas.text(x, line.y, &when, when_ink) + GAP_BETWEEN_COUNTDOWNS;
        canvas.legible_on(before);
        screen.mark_row(place, id);
    }
    Area::new(area.x, area.y, area.width, area.height - 1)
}

fn countdown_width(canvas: &Canvas<'_, '_>, countdown: &Countdown) -> i32 {
    canvas.width_of(&countdown.label()) + canvas.width_of(&countdown.when()) + 3
}

fn rows_of_a_heading(area: Area) -> i32 {
    if area.height >= HEIGHT_FOR_AIR { 2 } else { 1 }
}

fn section(canvas: &mut Canvas<'_, '_>, area: Area, title: &str, aside: &str, is_active: bool) -> Area {
    let palette = canvas.palette;
    let rows = rows_of_a_heading(area);
    if area.height > rows {
        let color = if is_active { palette.accent } else { palette.bright };
        let end = canvas.text(area.x, area.y, &canvas.fit(title, area.width), Ink::new(color).bold());
        if end + 2 + canvas.width_of(aside) <= area.right() {
            canvas.hint(area.right() - canvas.width_of(aside), area.y, aside, Ink::new(palette.muted));
        }
        return Area::new(area.x, area.y + rows, area.width, area.height - rows);
    }
    area
}

fn is_of_the_day(id: &RowId) -> bool {
    matches!(id, RowId::Entry(_) | RowId::Leftover(_))
}

fn day_items(screen: &Screen) -> Vec<Item<'_>> {
    let when_empty = if screen.is_almost_new() { NOTHING_YET } else { NOTHING_PLANNED };
    let mut items = list::entry_items(screen, &screen.data.today.entries, when_empty);
    items.extend(list::leftover_items(screen));
    items
}

fn done_text(screen: &Screen) -> String {
    let (done, total) = screen.data.today.tasks_done_and_total();
    if total == 0 { String::new() } else { format!("{done} of {total} done") }
}

fn day_section(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) -> Area {
    let done = done_text(screen);
    let title = hero::title_of_the_list(screen);
    let is_active = screen.is_pane_active(is_of_the_day);
    if !screen.is_day_open() || screen.can_close_the_day() {
        return section(canvas, area, &title, &done, is_active);
    }
    let beside = Area { width: area.width - canvas.width_of(CLOSE_THE_DAY) - 3, ..area };
    if canvas.width_of(&title) + 2 > beside.width {
        return section(canvas, area, &title, &done, is_active);
    }
    let inner = section(canvas, beside, &title, &done, is_active);
    if inner.y > area.y {
        let x = area.right() - canvas.width_of(CLOSE_THE_DAY);
        let after = canvas.text(x, area.y, "E", Ink::new(canvas.palette.text));
        canvas.text(after, area.y, &CLOSE_THE_DAY[1..], Ink::new(canvas.palette.muted));
        screen.mark(Area::new(x, area.y, area.right() - x, 1), Hit::Key(Act::CloseDay));
    }
    Area { width: area.width, ..inner }
}

fn paint_day(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let inner = day_section(canvas, area, screen);
    let mut items = hero::items(screen);
    items.extend(day_items(screen));
    list::paint(canvas, inner, screen, &items);
}

fn paint_everything_in_one_list<'s>(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &'s Screen,
    has_line_of_days: bool,
) {
    let mut items = hero::items(screen);
    items.extend(day_items(screen));
    let mut section_of = |title: &str, rows: Vec<Item<'s>>| {
        if !rows.is_empty() {
            items.extend([Item::Gap, Item::Heading(title.to_owned())]);
            items.extend(rows);
        }
    };
    section_of("Needs you", need_items(screen));
    section_of("Habits", list::habit_items(screen));
    section_of("Goals", goal_items(screen));
    if !has_line_of_days {
        section_of("Days that matter", countdown_items(screen));
    }
    let mut inner = day_section(canvas, area, screen);
    let steps = starts(screen).len() as i32;
    let used = list::height(&items) + 1;
    let shown = (inner.height - used - 1).min(steps);
    if !has_needs(screen) && shown > 0 {
        let below = Area::new(inner.x, inner.y + used, inner.width, shown + 1);
        inner.height = used;
        paint_first_steps(canvas, below, screen);
    }
    let is_among_the_day =
        screen.selected().is_none_or(|id| is_of_the_day(id) || matches!(id, RowId::Candidate(_)));
    if is_among_the_day && inner.height >= 5 && list::height(&items) > inner.height {
        inner = paint_needs_in_a_line(canvas, inner, screen);
    }
    list::paint(canvas, inner, screen, &items);
}

fn paint_needs_in_a_line(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) -> Area {
    let waits = screen.waits.as_ref().map(|waits| (waits.sign(), RowId::Waiting));
    let needs = screen.data.needs.iter();
    let needs = needs.map(|need| (need.text.clone(), RowId::Need(need.need_type, need.about.clone())));
    let mut all = waits.into_iter().chain(needs);
    let Some((first, id)) = all.next() else { return area };
    let count = all.count() + 1;
    let palette = canvas.palette;
    let line = Area::new(area.x, area.bottom() - 1, area.width, 1);
    let told = if count == 1 { "1 thing needs you".to_owned() } else { format!("{count} things need you") };
    canvas.text(line.x, line.y, "▲", Ink::new(palette.warn));
    let x = canvas.text(line.x + 3, line.y, &canvas.fit(&told, line.width - 3), Ink::new(palette.text)) + 2;
    if line.right() - x > 12 {
        canvas.text(x, line.y, &canvas.fit(&first, line.right() - x), Ink::new(palette.muted));
    }
    screen.mark(line, Hit::Row(id));
    Area::new(area.x, area.y, area.width, area.height - 1)
}

fn has_needs(screen: &Screen) -> bool {
    screen.waits.is_some() || !screen.data.needs.is_empty()
}

struct NeedRow {
    id: RowId,
    text: String,
    in_short: Option<String>,
    does: &'static str,
    is_urgent: bool,
}

fn need_item(screen: &Screen, row: NeedRow) -> Item<'static> {
    let NeedRow { id, text, in_short, does, is_urgent } = row;
    let is_chosen = screen.is_selected(&id);
    Item::row(id, move |canvas, line| {
        let palette = canvas.palette;
        let color = if is_urgent { palette.warn } else { palette.muted };
        canvas.text(line.x, line.y, "▲", Ink::new(color));
        let start = line.x + 3;
        let room = line.right() - start;
        let text = in_short.as_ref().filter(|_| canvas.width_of(&text) > room).unwrap_or(&text);
        let has_room = start + canvas.width_of(text) + 2 + canvas.width_of(does) <= line.right();
        let end = match () {
            () if is_chosen && has_room => canvas.button(line.right() + 1, line.y, does, Act::Toggle) - 1,
            () if has_room => {
                let start = canvas.right(line.right(), line.y, does, Ink::new(palette.accent));
                if does == LOOK {
                    canvas.press(Area::new(start, line.y, line.right() - start, 1), Act::Waiting);
                }
                start - 1
            }
            () => line.right(),
        };
        let text = canvas.fit(text, end - start);
        canvas.text(start, line.y, &text, Ink::new(palette.text));
    })
}

fn need_items(screen: &Screen) -> Vec<Item<'static>> {
    let waits = screen.waits.iter();
    let waits = waits.map(|waits| {
        let (text, in_short) = (waits.first.clone(), Some(waits.sign()));
        need_item(screen, NeedRow { id: RowId::Waiting, text, in_short, does: LOOK, is_urgent: true })
    });
    let needs = screen.data.needs.iter().map(|need| {
        let id = RowId::Need(need.need_type, need.about.clone());
        let does = action_of_need(need.need_type);
        let (text, is_urgent) = (need.text.clone(), need.deserves_notification());
        need_item(screen, NeedRow { id, text, in_short: None, does, is_urgent })
    });
    waits.chain(needs).collect()
}

fn paint_needs(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Need(..) | RowId::Waiting));
    if !has_needs(screen) {
        paint_first_steps(canvas, area, screen);
        return;
    }
    let inner = section(canvas, area, "Needs you", "", is_active);
    paint_action_above(canvas, area, screen);
    list::paint(canvas, inner, screen, &need_items(screen));
}

fn paint_action_above(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let does = match screen.selected() {
        Some(RowId::Need(need_type, _)) => action_of_need(*need_type),
        Some(RowId::Waiting) => LOOK,
        _ => return,
    };
    let width = canvas.width_of("Space ") + canvas.width_of(does);
    if area.height >= 2 && width + 12 <= area.width {
        let x = area.right() - width;
        let after = canvas.text(x, area.y, "Space ", Ink::new(canvas.palette.bright));
        canvas.text(after, area.y, does, Ink::new(canvas.palette.accent));
        screen.mark(Area::new(x, area.y, width, 1), Hit::Key(Act::Toggle));
    }
}

const ASK_FIRST: &str = "or press c and ask: What first today?";
const FIRST_QUESTION: &str = "What first today?";

fn starts(screen: &Screen) -> Vec<(String, OnCockpit)> {
    let step = screen
        .goal_without_a_step()
        .map(|goal| (format!("The first step to {}", goal.title), OnCockpit::StepTo(goal.reference.clone())));
    let examples = screen.data.first_steps().into_iter();
    let examples = examples.map(|example| (example.to_owned(), OnCockpit::Try(example)));
    let mut starts: Vec<_> = step.into_iter().chain(examples).collect();
    if !starts.is_empty() {
        starts.push((ASK_FIRST.to_owned(), OnCockpit::Ask(FIRST_QUESTION)));
    }
    starts
}

fn paint_first_steps(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let mut steps = starts(screen);
    if steps.is_empty() {
        let inner = section(canvas, area, "Needs you", "", false);
        let texts = ["Nothing. Everything is under control.", "Nothing. All is well.", "Nothing."];
        let text = texts.into_iter().find(|text| canvas.width_of(text) <= inner.width).unwrap_or_default();
        canvas.text(inner.x, inner.y, text, Ink::new(canvas.palette.good));
        return;
    }
    let has_room = area.height - rows_of_a_heading(area) >= steps.len() as i32;
    let asks = OnCockpit::Ask(FIRST_QUESTION);
    let how = if has_room { "press a and type" } else { "press a and type, or c and ask" };
    let inner = section(canvas, area, "Start here", how, false);
    if !has_room {
        steps.retain(|(_, does)| *does != asks);
        screen.mark(Area::new(area.x, area.y, area.width, 1), Hit::OnCockpit(asks));
    }
    for ((example, does), y) in steps.into_iter().zip(inner.y..inner.bottom()) {
        canvas.text(inner.x, y, "›", Ink::new(canvas.palette.accent));
        canvas.text(inner.x + 3, y, &canvas.fit(&example, inner.width - 3), Ink::new(canvas.palette.text));
        screen.mark(Area::new(inner.x, y, inner.width, 1), Hit::OnCockpit(does));
    }
}

fn goal_items(screen: &Screen) -> Vec<Item<'static>> {
    let goals = screen.data.today.goals.iter().cloned();
    let row = |goal: GoalNow| {
        Item::row(RowId::Goal(goal.reference.clone()), move |canvas, line| paint_goal(canvas, line, &goal))
    };
    goals.map(row).collect()
}

fn paint_goal(canvas: &mut Canvas<'_, '_>, line: Area, goal: &GoalNow) {
    let palette = canvas.palette;
    let color = color_of(palette, goal);
    let whole = time_left_told(goal.days_left);
    let short = whole.replace(" weeks left", "w").replace(" days left", "d").replace(" day left", "d");
    let start = line.x + 3;
    let needs = |time: &String| start + canvas.width_of(&goal.title) + 2 + canvas.width_of(time);
    let time = if needs(&whole) <= line.right() { whole } else { short };
    canvas.text(line.x, line.y, "→", Ink::new(color));
    let end = canvas.right(line.right(), line.y, &time, Ink::new(palette.muted)) - 2;
    canvas.text(start, line.y, &canvas.fit(&goal.title, end - start), Ink::new(palette.text));
}

fn paint_goals(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Goal(_)));
    let inner = section(canvas, area, "Goals", "", is_active);
    let items = goal_items(screen);
    if items.is_empty() {
        let text = canvas.fit("Press a: goal Spanish 0..500 words @06-01", inner.width);
        canvas.hint(inner.x, inner.y, &text, Ink::new(canvas.palette.muted));
        return;
    }
    list::paint(canvas, inner, screen, &items);
}

fn is_of_habits(id: &RowId) -> bool {
    matches!(id, RowId::Habit(_) | RowId::Shelf(Shelf::Habits))
}

fn with_goals<'a>(screen: &'a Screen, mut items: Vec<Item<'a>>) -> Vec<Item<'a>> {
    let goals = goal_items(screen);
    if !goals.is_empty() {
        items.extend([Item::Gap, Item::Heading("Goals".to_owned())]);
        items.extend(goals);
    }
    items
}

fn paint_habits(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, holds_goals: bool) {
    let mut items = list::habit_items(screen);
    let has_habits = !items.is_empty();
    if holds_goals && has_habits {
        items = with_goals(screen, items);
    }
    let is_active =
        screen.is_pane_active(|id| is_of_habits(id) || (holds_goals && matches!(id, RowId::Goal(_))));
    if !has_habits && holds_goals && !screen.data.today.goals.is_empty() {
        paint_goals(canvas, area, screen);
        return;
    }
    let inner = section(canvas, area, "Habits", "", is_active);
    if !has_habits {
        let texts = ["Press a: habit Read 20 pages, in bed", "Press a: habit Read"];
        let text = texts.into_iter().find(|text| canvas.width_of(text) <= inner.width).unwrap_or_default();
        canvas.hint(inner.x, inner.y, text, Ink::new(canvas.palette.muted));
        return;
    }
    list::paint(canvas, inner, screen, &items);
    screen.mark(area, Hit::Habits);
}

fn paint_the_rest(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Need(..)) || is_of_habits(id));
    if screen.data.needs.is_empty() {
        let steps = starts(screen).len() as i32;
        let height = (steps.max(1) + 3).min(area.height);
        paint_first_steps(canvas, Area::new(area.x, area.y, area.width, height), screen);
        let rest = Area::new(area.x, area.y + height, area.width, area.height - height);
        if rest.height >= 2 && !(screen.data.today.habits.is_empty() && screen.data.today.goals.is_empty()) {
            paint_habits(canvas, rest, screen, true);
        }
        return;
    }
    let mut items = need_items(screen);
    if !screen.data.today.habits.is_empty() {
        items.extend([Item::Gap, Item::Heading("Habits".to_owned())]);
        items.extend(list::habit_items(screen));
    }
    let items = with_goals(screen, items);
    let count = counted(screen.data.needs.len(), "thing");
    let is_on_a_need = matches!(screen.selected(), Some(RowId::Need(..)));
    let inner = section(canvas, area, "Needs you", if is_on_a_need { "" } else { &count }, is_active);
    paint_action_above(canvas, area, screen);
    list::paint(canvas, inner, screen, &items);
}

fn countdown_items(screen: &Screen) -> Vec<Item<'static>> {
    let shown = screen.data.countdowns.shown_today().cloned();
    let row = |countdown: Countdown| {
        Item::row(RowId::Countdown(countdown.reference.clone()), move |canvas, line| {
            let palette = canvas.palette;
            canvas.text(line.x, line.y, if countdown.pinned { "★" } else { "◆" }, Ink::new(palette.accent));
            let end = canvas.right(line.right(), line.y, &countdown.when(), Ink::new(palette.muted)) - 2;
            let title = canvas.fit(&countdown.label(), end - line.x - 3);
            canvas.text(line.x + 3, line.y, &title, Ink::new(palette.text));
        })
    };
    shown.map(row).collect()
}
