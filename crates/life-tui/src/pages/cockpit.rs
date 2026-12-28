use super::{THREE_COLUMNS_FROM, TWO_COLUMNS_FROM, side_by_side, stacked};
use crate::bigtext;
use crate::canvas::{Area, Canvas, Ink};
use crate::chart::{self, Plot};
use crate::habits::Shelf;
use crate::keys::Act;
use crate::list::{self, Item};
use crate::page::Page;
use crate::panel::{PANEL_FRAME, big_number, card, compact, panel};
use crate::screen::{Hit, RowId, Screen, action_of_need};
use crate::theme::Rgb;
use jiff::ToSpan;
use jiff::civil::Time;
use life_core::capture::trimmed;
use life_core::countdown::Countdown;
use life_core::goal::GoalNow;
use life_core::need::NeedType;
use life_core::series::Point;
use life_core::text::{signed, signed_amount, value_text};
use life_core::today::{Entry, EntryState, EntryType};

const DAY_STARTS: f64 = 6.0;
const DAY_ENDS: f64 = 24.0;
const RIBBON_HEIGHT: i32 = 3;
const GAUGE_HEIGHT: i32 = 8;
const NOTHING_PLANNED: &str = "Nothing planned yet. Press a to add the first thing.";
const NO_VALUE: &str = "–";
const SPARK_DAYS: i64 = 90;
const MOST_HABIT_LINES: i32 = 8;
const GAP_BETWEEN_COUNTDOWNS: i32 = 3;
const ROOM_FOR_MORE: i32 = 4;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let mut body = area;
    if screen.data.countdowns.shown_today().next().is_some() {
        body = paint_countdowns_below(canvas, body, screen);
    }
    let mut take = |height: i32| {
        let part = Area::new(body.x, body.y, body.width, height);
        body = Area::new(body.x, body.y + height, body.width, body.height - height);
        part
    };
    if area.height >= 31 {
        let ribbon = take(RIBBON_HEIGHT);
        paint_ribbon(canvas, Area::new(ribbon.x + 1, ribbon.y, ribbon.width - 2, ribbon.height), screen);
    }
    if area.width < TWO_COLUMNS_FROM {
        let status = take(1);
        paint_status_line(canvas, status, screen);
        paint_everything_in_one_list(canvas, body, screen);
        return;
    }
    if area.height >= 24 {
        let gauges = take(GAUGE_HEIGHT);
        paint_gauges(canvas, gauges, screen);
    }
    let habits = habits_height(screen);
    if area.width < THREE_COLUMNS_FROM {
        let [left, right] = side_by_side(body, [54, 46]);
        let [day, habit_area] = stacked(left, [left.height - habits, habits]);
        paint_day(canvas, day, screen);
        paint_habits(canvas, habit_area, screen);
        let [needs, goals] = stacked(right, [needs_height(screen), right.height]);
        paint_needs(canvas, needs, screen);
        paint_goals(canvas, goals, screen);
        return;
    }
    let [left, middle, right] = side_by_side(body, [38, 31, 31]);
    let [day, habit_area] = stacked(left, [left.height - habits, habits]);
    paint_day(canvas, day, screen);
    paint_habits(canvas, habit_area, screen);
    let goals_height = screen.data.today.goals.len().max(1) as i32 * 3 - 1 + PANEL_FRAME;
    let [needs, goals, coming] =
        stacked(middle, [needs_height(screen), goals_height.max(PANEL_FRAME + 2), middle.height]);
    paint_needs(canvas, needs, screen);
    paint_goals(canvas, goals, screen);
    super::journal::paint_later(canvas, coming, screen);
    let [trend, budget] = stacked(right, [right.height / 2, right.height]);
    paint_trend(canvas, trend, screen);
    super::money::paint_budget(canvas, budget, screen);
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
        if screen.is_selected(&id) {
            canvas.fill(place, palette.selection);
        }
        let sign = if countdown.pinned { "★" } else { "◆" };
        x = canvas.text(x, line.y, sign, Ink::new(palette.accent)) + 1;
        let when = countdown.when();
        let title = canvas.fit(&countdown.label(), room - canvas.width_of(&when) - 3);
        let title_ink = Ink::new(if countdown.is_today() { palette.bright } else { palette.text });
        x = canvas.text(x, line.y, &title, title_ink) + 1;
        let when_ink = Ink::new(if countdown.is_today() { palette.accent } else { palette.muted });
        x = canvas.text(x, line.y, &when, when_ink) + GAP_BETWEEN_COUNTDOWNS;
        screen.mark_row(place, id);
    }
    Area::new(area.x, area.y, area.width, area.height - 1)
}

fn countdown_width(canvas: &Canvas<'_, '_>, countdown: &Countdown) -> i32 {
    canvas.width_of(&countdown.label()) + canvas.width_of(&countdown.when()) + 3
}

fn hours(time: Time) -> f64 {
    f64::from(time.hour()) + f64::from(time.minute()) / 60.0
}

fn paint_ribbon(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let last = area.width - 1;
    let column = |hour: f64| {
        ((hour - DAY_STARTS) / (DAY_ENDS - DAY_STARTS) * f64::from(last)).round().clamp(0.0, f64::from(last))
            as i32
    };
    for hour in (6..24).step_by(3) {
        let x = area.x + column(f64::from(hour));
        canvas.text(x, area.y, &format!("{hour:02}"), Ink::new(palette.muted));
    }
    let now = column(hours(screen.now.time()));
    let passed = "━".repeat(now as usize);
    canvas.gradient(area.x, area.y + 1, &passed, palette.faint, palette.accent);
    canvas.text(area.x + now, area.y + 1, &"─".repeat((area.width - now) as usize), Ink::new(palette.faint));
    let mut free_from = area.x;
    let is_shown = |entry: &&Entry| match entry.entry_type {
        EntryType::Event => true,
        EntryType::Task => entry.minutes.is_some() && entry.state == EntryState::Open,
        EntryType::Note => false,
    };
    for entry in screen.data.today.entries.iter().filter(is_shown) {
        let Some(time) = entry.time.as_deref().and_then(|time| time.parse::<Time>().ok()) else { continue };
        let x = area.x + column(hours(time));
        let length = f64::from(entry.minutes.unwrap_or(0)) / 60.0;
        let passed = hours(time) + length < hours(screen.now.time());
        let ink = Ink::new(if passed { palette.muted } else { palette.cool });
        let end = area.x + column(hours(time) + length);
        canvas.text(x, area.y + 1, &"━".repeat((end - x).max(0) as usize), ink);
        canvas.text(x, area.y + 1, "◆", ink);
        let label = canvas.fit(&entry.text, area.width / 3);
        let start = x.min(area.right() - canvas.width_of(&label));
        if start >= free_from {
            let ink = Ink::new(if passed { palette.muted } else { palette.text });
            free_from = canvas.text(start, area.y + 2, &label, ink) + 2;
        }
    }
    canvas.text(area.x + now, area.y + 1, "●", Ink::new(palette.accent).bold());
}

struct Gauge {
    page: Page,
    title: &'static str,
    value: String,
    unit: String,
    captions: Vec<String>,
    is_good: Option<bool>,
    picture: Picture,
}

enum Picture {
    Nothing,
    Bar(f64),
    Line(Vec<Point>),
    Levels(Vec<f64>),
    Shares(Vec<(f64, bool)>),
}

fn gauges(screen: &Screen) -> [Gauge; 5] {
    let data = &screen.data;
    let has_need = |types: &[NeedType]| data.needs.iter().any(|need| types.contains(&need.need_type));
    let (done, total) = data.today.tasks_done_and_total();
    let day = Gauge {
        page: Page::Journal,
        title: "Day",
        value: if total == 0 { NO_VALUE.to_owned() } else { format!("{done}/{total}") },
        unit: "done".to_owned(),
        captions: day_captions(screen, total - done),
        is_good: (total > 0).then_some(data.today.leftovers.is_empty()),
        picture: if total == 0 { Picture::Nothing } else { Picture::Bar(done as f64 / total as f64) },
    };
    let weight = data.health.weight.as_ref();
    let health = Gauge {
        page: Page::Health,
        title: "Health",
        value: weight.map_or(NO_VALUE.to_owned(), |weight| trimmed(weight.value)),
        unit: weight.map(|weight| weight.unit.clone()).unwrap_or_default(),
        captions: match weight {
            Some(weight) => weight.per_week.map_or_else(
                || texts(["weigh again in a week", "just started"]),
                |pace| vec![format!("{} {} a week", signed(pace), weight.unit)],
            ),
            None => texts(["type weight 82.4", "weight 82.4"]),
        },
        is_good: weight.map(|weight| {
            !has_need(&[NeedType::Tape, NeedType::Weigh])
                && weight.per_week.and_then(|pace| weight.moves_toward_target(pace)) != Some(false)
        }),
        picture: weight.map_or(Picture::Nothing, |weight| Picture::Line(weight.points.clone())),
    };
    let has_accounts = !data.money.accounts.is_empty();
    let money = Gauge {
        page: Page::Money,
        title: "Money",
        value: if has_accounts { compact(data.money.net_worth) } else { NO_VALUE.to_owned() },
        unit: if has_accounts { data.money.currency.clone() } else { String::new() },
        captions: if has_accounts {
            let change = signed_amount(data.money.month_change);
            vec![
                format!("{change} this month"),
                format!("{change} in {}", data.today.day.strftime("%b")),
                change,
            ]
        } else {
            texts(["type balance bank 900", "type balance"])
        },
        is_good: has_accounts
            .then(|| !has_need(&[NeedType::Bill, NeedType::Budget, NeedType::Balances, NeedType::Rate])),
        picture: Picture::Line(data.money.history.clone()),
    };
    let goal_list = &data.today.goals;
    let on_track = goal_list.iter().filter(|goal| goal.on_track()).count();
    let goals = Gauge {
        page: Page::Goals,
        title: "Goals",
        value: if goal_list.is_empty() {
            NO_VALUE.to_owned()
        } else {
            format!("{on_track}/{}", goal_list.len())
        },
        unit: "on track".to_owned(),
        captions: match goal_list.iter().find(|goal| !goal.on_track()) {
            _ if goal_list.is_empty() => texts(["type goal"]),
            None => texts(["all on track", "on track"]),
            Some(goal) => {
                vec![format!("behind: {}", goal.title), format!("{} behind", goal_list.len() - on_track)]
            }
        },
        is_good: (!goal_list.is_empty()).then_some(on_track == goal_list.len()),
        picture: Picture::Shares(goal_list.iter().map(|goal| (goal.progress, goal.on_track())).collect()),
    };
    let habit_list = &data.today.habits;
    let count = habit_list.len().max(1) as f64;
    let strength = habit_list.iter().map(|habit| habit.strength).sum::<f64>() / count;
    let days = habit_list.first().map_or(0, |habit| habit.recent.len());
    let levels = (0..days)
        .map(|day| habit_list.iter().filter(|habit| habit.recent[day]).count() as f64 / count)
        .collect();
    let habits = Gauge {
        page: Page::Goals,
        title: "Habits",
        value: if habit_list.is_empty() { NO_VALUE.to_owned() } else { format!("{:.0}%", strength * 100.0) },
        unit: "strong".to_owned(),
        captions: if habit_list.is_empty() {
            texts(["type habit Read"])
        } else {
            let done = habit_list.iter().filter(|habit| habit.done_today).count();
            vec![format!("{done} of {} today", habit_list.len())]
        },
        is_good: (!habit_list.is_empty()).then_some(strength >= 0.5),
        picture: Picture::Levels(levels),
    };
    [day, health, money, goals, habits]
}

fn texts<const COUNT: usize>(texts: [&str; COUNT]) -> Vec<String> {
    texts.map(str::to_owned).to_vec()
}

fn day_captions(screen: &Screen, open: usize) -> Vec<String> {
    let now = screen.now.time();
    let next = screen.data.today.entries.iter().find(|entry| {
        entry.entry_type == EntryType::Event
            && entry.state == EntryState::Open
            && entry.time.as_deref().and_then(|time| time.parse::<Time>().ok()).is_some_and(|time| time > now)
    });
    match next {
        Some(event) => {
            let time = event.time.as_deref().unwrap_or_default();
            vec![format!("{time} {}", event.text), format!("{open} to do, {time}"), format!("{open} to do")]
        }
        None if open == 0 => texts(["nothing is waiting", "all clear"]),
        None => vec![format!("{open} to do")],
    }
}

fn lamp(canvas: &Canvas<'_, '_>, is_good: Option<bool>) -> Rgb {
    match is_good {
        Some(true) => canvas.palette.good,
        Some(false) => canvas.palette.warn,
        None => canvas.palette.faint,
    }
}

fn paint_gauges(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let gauges = gauges(screen);
    for (gauge, area) in gauges.iter().zip(side_by_side(area, [1; 5])) {
        paint_gauge(canvas, area, screen, gauge);
        screen.mark(area, Hit::Page(gauge.page));
    }
}

fn paint_gauge(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, gauge: &Gauge) {
    let palette = canvas.palette;
    card(canvas, area);
    let inner = Area::new(area.x + 2, area.y + 1, area.width - 4, area.height - 2);
    let color = lamp(canvas, gauge.is_good);
    canvas.text(inner.x, inner.y, gauge.title, Ink::new(palette.muted));
    canvas.right(inner.right(), inner.y, "●", Ink::new(color));
    let is_too_wide = bigtext::width(&gauge.value).is_some_and(|width| width as i32 > inner.width);
    let shorter = gauge.value.split_once('.').map(|(whole, rest)| {
        format!("{whole}{}", rest.trim_start_matches(|character: char| character.is_ascii_digit()))
    });
    let value = shorter.filter(|_| is_too_wide).unwrap_or_else(|| gauge.value.clone());
    let is_set_up = value != NO_VALUE;
    let (from, to) = if is_set_up {
        (palette.bright, palette.bright.mix(palette.accent, 0.55))
    } else {
        (palette.faint, palette.faint)
    };
    let after = big_number(canvas, inner.x, inner.y + 1, &value, from, to);
    if is_set_up && after + 1 + canvas.width_of(&gauge.unit) <= inner.right() {
        canvas.text(after + 1, inner.y + 3, &gauge.unit, Ink::new(palette.muted));
    }
    paint_picture(canvas, Area::new(inner.x, inner.y + 4, inner.width, 1), screen, &gauge.picture, color);
    let fitting = gauge.captions.iter().find(|caption| canvas.width_of(caption) <= inner.width);
    let caption = fitting.or(gauge.captions.last()).cloned().unwrap_or_default();
    canvas.text(inner.x, inner.y + 5, &canvas.fit(&caption, inner.width), Ink::new(palette.text));
}

fn paint_picture(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, picture: &Picture, color: Rgb) {
    match picture {
        Picture::Nothing => {}
        Picture::Bar(share) => canvas.bar(area, *share, None, color),
        Picture::Line(points) => {
            let today = screen.data.today.day;
            let oldest = today.saturating_sub(SPARK_DAYS.days());
            let from = points.iter().map(|(day, _)| *day).find(|day| *day >= oldest).unwrap_or(oldest);
            let plot = Plot { points, from, to: today, guide: None, level: None, color };
            chart::trend(canvas, area, &plot);
        }
        Picture::Levels(levels) => {
            let shown = &levels[levels.len().saturating_sub(area.width as usize)..];
            canvas.gradient(area.x, area.y, &chart::level_marks(shown), canvas.palette.faint, color);
        }
        Picture::Shares(shares) => {
            let count = shares.len().max(1) as i32;
            let width = ((area.width - (count - 1)) / count).max(1);
            for (index, (share, is_good)) in shares.iter().enumerate() {
                let x = area.x + index as i32 * (width + 1);
                if x + width <= area.right() {
                    canvas.bar(Area::new(x, area.y, width, 1), *share, None, lamp(canvas, Some(*is_good)));
                }
            }
        }
    }
}

fn paint_status_line(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let mut x = area.x + 1;
    for gauge in gauges(screen) {
        let text = format!("{} {} {}", gauge.title, gauge.value, gauge.unit);
        let width = canvas.width_of(text.trim_end()) + 2;
        if x + width > area.right() {
            break;
        }
        let start = x;
        x = canvas.text(x, area.y, "●", Ink::new(lamp(canvas, gauge.is_good))) + 1;
        x = canvas.text(x, area.y, text.trim_end(), Ink::new(canvas.palette.text));
        screen.mark(Area::new(start, area.y, x - start, 1), Hit::Page(gauge.page));
        x += 2;
    }
}

fn day_items(screen: &Screen) -> Vec<Item<'_>> {
    let mut items = list::entry_items(screen, &screen.data.today.entries, NOTHING_PLANNED);
    items.extend(list::leftover_items(screen));
    items
}

fn paint_everything_in_one_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let mut items = day_items(screen);
    let mut section = |title: &str, rows: Vec<Item<'static>>| {
        if !rows.is_empty() {
            items.extend([Item::Gap, Item::Heading(title.to_owned())]);
            items.extend(rows);
        }
    };
    section("Needs you", need_items(screen));
    section("Goals", goal_items(screen, 2));
    if !screen.data.today.habits.is_empty() {
        items.extend([Item::Gap, Item::Heading("Habits".to_owned())]);
        items.extend(list::habit_items(screen));
    }
    let inner = panel(canvas, area, "Today", &done_text(screen), true);
    list::paint(canvas, inner, screen, &items);
}

fn done_text(screen: &Screen) -> String {
    let (done, total) = screen.data.today.tasks_done_and_total();
    if total == 0 { String::new() } else { format!("{done} of {total} done") }
}

fn paint_day(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Entry(_) | RowId::Leftover(_)));
    let inner = panel(canvas, area, "Today", &done_text(screen), is_active);
    list::paint(canvas, inner, screen, &day_items(screen));
}

fn needs_height(screen: &Screen) -> i32 {
    let first_steps = if screen.data.needs.is_empty() { screen.data.first_steps().len() } else { 0 };
    screen.data.needs.len().max(first_steps).clamp(1, 6) as i32 + PANEL_FRAME
}

fn need_items(screen: &Screen) -> Vec<Item<'static>> {
    let needs = screen.data.needs.iter().cloned();
    needs
        .map(|need| {
            let id = RowId::Need(need.need_type, need.about.clone());
            let is_chosen = screen.is_selected(&id);
            Item::row(id, move |canvas, line| {
                let palette = canvas.palette;
                let is_urgent = need.deserves_notification();
                let color = if is_urgent { palette.warn } else { palette.muted };
                canvas.text(line.x, line.y, "▲", Ink::new(color));
                let does = action_of_need(need.need_type);
                let end = if is_chosen {
                    canvas.button(line.right() + 1, line.y, does, Act::Toggle)
                } else {
                    canvas.right(line.right(), line.y, does, Ink::new(palette.accent))
                };
                let text = canvas.fit(&need.text, end - 1 - line.x - 3);
                canvas.text(line.x + 3, line.y, &text, Ink::new(palette.text));
            })
        })
        .collect()
}

fn paint_needs(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Need(..)));
    let steps = screen.data.first_steps();
    if screen.data.needs.is_empty() && !steps.is_empty() {
        let inner = panel(canvas, area, "Start here", "press a and type", false);
        for (row, example) in steps.iter().enumerate().take(inner.height.max(0) as usize) {
            let y = inner.y + row as i32;
            canvas.text(inner.x, y, "›", Ink::new(canvas.palette.accent));
            canvas.text(inner.x + 3, y, &canvas.fit(example, inner.width - 3), Ink::new(canvas.palette.text));
            canvas.press(Area::new(inner.x, y, inner.width, 1), Act::Add);
        }
        return;
    }
    let inner = panel(canvas, area, "Needs you", "", is_active);
    if screen.data.needs.is_empty() {
        let text = "Nothing. Everything is under control.";
        canvas.text(inner.x, inner.y, &canvas.fit(text, inner.width), Ink::new(canvas.palette.good));
        return;
    }
    list::paint(canvas, inner, screen, &need_items(screen));
}

pub fn paint_goal(canvas: &mut Canvas<'_, '_>, line: Area, goal: &GoalNow) {
    let palette = canvas.palette;
    let color = if goal.on_track() { palette.good } else { palette.warn };
    let target = value_text(goal.target, &goal.unit);
    let mut end = canvas.right(line.right(), line.y, &target, Ink::new(palette.muted)) - 1;
    end = canvas.right(end, line.y, "→", Ink::new(palette.muted)) - 1;
    end = canvas.right(end, line.y, &value_text(goal.current, ""), Ink::new(color)) - 2;
    canvas.text(line.x, line.y, &canvas.fit(&goal.title, end - line.x), Ink::new(palette.bright));
    let left = match goal.days_left {
        days if days < 0 => "over".to_owned(),
        days => format!("{days} days left"),
    };
    let end = canvas.right(line.right(), line.y + 1, &left, Ink::new(palette.muted)) - 2;
    canvas.bar(Area::new(line.x, line.y + 1, end - line.x, 1), goal.progress, Some(goal.expected), color);
}

pub fn goal_items(screen: &Screen, height: i32) -> Vec<Item<'static>> {
    let mut items = Vec::new();
    for goal in screen.data.today.goals.iter().cloned() {
        if !items.is_empty() && height > 2 {
            items.push(Item::Gap);
        }
        items.push(Item::tall(RowId::Goal(goal.reference.clone()), 2, move |canvas, line| {
            paint_goal(canvas, line, &goal);
        }));
    }
    items
}

pub fn paint_goals(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Goal(_)));
    let count = screen.data.today.goals.len() as i32;
    let aside = if count == 0 { "" } else { "┃ where you should be" };
    let inner = panel(canvas, area, "Goals", aside, is_active);
    if count == 0 {
        let text = canvas.fit("Press a: goal Spanish 0..500 words @06-01", inner.width);
        canvas.hint(inner.x, inner.y, &text, Ink::new(canvas.palette.muted));
        return;
    }
    let height = if inner.height >= count * 3 - 1 { 3 } else { 2 };
    list::paint(canvas, inner, screen, &goal_items(screen, height));
}

fn habits_height(screen: &Screen) -> i32 {
    list::height(&list::habit_items(screen)).clamp(1, MOST_HABIT_LINES) + PANEL_FRAME
}

fn paint_habits(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    paint_habit_list(canvas, area, screen, &list::habit_items(screen));
}

pub fn paint_habit_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, items: &[Item<'_>]) {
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

fn paint_trend(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let goals = &screen.data.today.goals;
    let selected = goals.iter().find(|goal| screen.is_selected(&RowId::Goal(goal.reference.clone())));
    let Some(goal) = selected.or_else(|| goals.iter().max_by_key(|goal| goal.points.len())) else {
        panel(canvas, area, "Trend", "", false);
        return;
    };
    let inner = panel(canvas, area, &goal.title, "dashes show the pace", false);
    super::goals::paint_goal_trend(canvas, inner, goal);
}
