use crate::canvas::{Area, Canvas, Ink};
use crate::goals::{OnGoal, color_of_forecast, is_behind, time_left, time_left_told};
use crate::list::{self, Item};
use crate::pages::goals::forecast;
use crate::panel::{LABEL, big_number, card, wrapped};
use crate::pixels::Squares;
use crate::road::{Pace, Prefers, Road, Signs, Walk};
use crate::screen::{Hit, RowId, Screen};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::goal::GoalNow;
use life_core::series::days_between;
use life_core::text::{signed, value_text};
use life_core::today::Entry;

const SIDE: i32 = 3;
const LEAST_HEIGHT_FOR_A_BIG_NUMBER: i32 = 28;
const LEAST_WIDTH_FOR_A_BIG_NUMBER: i32 = 48;
const TALLEST_PATH: i32 = 30;
const LOWEST_PATH: i32 = 7;
const LEAST_BETWEEN_STONES: f32 = 3.0;
const MOST_MONTHS_NAMED: i64 = 500;
const NEAR_A_MONTH: f32 = 4.0;
const ANYWHERE: f32 = f32::MAX;
const MOST_STEPS_AT_FIRST: i32 = 4;
const ADD_A_STEP: &str = "add a step";
const NO_STEPS: &str = "No next step yet";

fn share_on(goal: &GoalNow, day: Date) -> f32 {
    days_between(goal.begin, day) as f32 / days_between(goal.begin, goal.due).max(1) as f32
}

fn days_every(goal: &GoalNow, first: Date, span: jiff::Span) -> Vec<Date> {
    first.series(span).take_while(|day| *day < goal.due).filter(|day| *day > goal.begin).collect()
}

fn next_month(day: Date) -> Date {
    day.first_of_month().saturating_add(1.month())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stones {
    Weeks,
    Months,
    Years,
}

fn stones(goal: &GoalNow, road: &Road) -> Option<(Stones, Vec<f32>)> {
    let first_of_year = Date::new(goal.begin.year() + 1, 1, 1).unwrap_or(goal.due);
    let kinds = [
        (Stones::Weeks, goal.begin.saturating_add(1.week()), 1.week()),
        (Stones::Months, next_month(goal.begin), 1.month()),
        (Stones::Years, first_of_year, 1.year()),
    ];
    for (kind, first, span) in kinds {
        let days = days_every(goal, first, span);
        if (days.len() + 1) as f32 * LEAST_BETWEEN_STONES <= road.length() {
            return Some((kind, days.into_iter().map(|day| share_on(goal, day)).collect()));
        }
    }
    None
}

fn months_told(goal: &GoalNow) -> Vec<(f32, String)> {
    let has_many = days_between(goal.begin, goal.due) > MOST_MONTHS_NAMED;
    let days = if has_many {
        days_every(goal, Date::new(goal.begin.year() + 1, 1, 1).unwrap_or(goal.due), 1.year())
    } else {
        days_every(goal, next_month(goal.begin), 1.month())
    };
    let format = if has_many { "%Y" } else { "%b" };
    days.into_iter().map(|day| (share_on(goal, day), day.strftime(format).to_string())).collect()
}

pub fn paint_road(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, goal: Option<&GoalNow>) {
    let Some(road) = Road::within(area.width, Road::rows_within(area.height)) else { return };
    let palette = canvas.palette;
    let reached = goal.and_then(|goal| screen.reached(&goal.reference));
    let pace = match goal {
        _ if reached.is_some() => Pace::Closed,
        Some(goal) if is_behind(goal) => Pace::Behind,
        _ => Pace::Good,
    };
    let (kind, stones) = goal.and_then(|goal| stones(goal, &road)).unzip();
    let walk = Walk {
        you: goal.map_or(0.0, |goal| goal.progress as f32),
        today: goal.map(|goal| goal.expected as f32),
        stones: stones.unwrap_or_default(),
        road,
        pace,
        palette,
        is_plain: screen.squares == Squares::Joined,
    };
    let drawing = screen.goals.walks.get(walk.clone(), Walk::draw);
    drawing.paint(canvas, area);
    let Walk { road, you, .. } = &walk;
    let mut signs = Signs::on(&drawing, road.size);
    let mut put = |canvas: &mut Canvas<'_, '_>, share: f32, texts: &[String], prefers, reach, ink| {
        texts.iter().find_map(|text| {
            let place = signs.put(road.at(share), canvas.width_of(text), prefers, reach)?;
            let place = Area::new(area.x + place.x, area.y + place.y, place.width, 1);
            canvas.text(place.x, place.y, text, ink);
            Some(place)
        })
    };
    let Some(goal) = goal else {
        put(canvas, 0.0, &["you".to_owned()], Prefers::Above, ANYWHERE, Ink::new(palette.bright).bold());
        return;
    };
    if let Some(reached) = reached {
        let told = reached.on.strftime("reached on %-d %b %Y").to_string();
        let ink = Ink::new(palette.bright).bold();
        put(canvas, 1.0, &[told, "reached".to_owned()], Prefers::Below, ANYWHERE, ink);
    } else {
        let own = [format!("you, {:.0}%", goal.progress * 100.0), "you".to_owned()];
        let ink = Ink::new(palette.bright).bold();
        let to_value = Hit::OnGoal(OnGoal::Value, goal.reference.clone());
        let label = put(canvas, *you, &own, Prefers::Above, ANYWHERE, ink);
        let (x, y) = road.at(*you);
        let mark = Area::new(area.x + x as i32 - 2, area.y + y as i32 / 2 - 1, 5, 3);
        for place in label.into_iter().chain([mark]) {
            screen.mark(place, to_value.clone());
        }
        let own = [format!("today, {:.0}%", goal.expected * 100.0), "today".to_owned()];
        put(
            canvas,
            walk.today_apart().unwrap_or_default(),
            &own,
            Prefers::Below,
            ANYWHERE,
            Ink::new(palette.text),
        );
    }
    if road.size.rows > LOWEST_PATH + 1 || kind != Some(Stones::Weeks) {
        for (share, name) in months_told(goal) {
            put(canvas, share, &[name], Prefers::Below, NEAR_A_MONTH, Ink::new(palette.muted));
        }
    }
    let mut seen = walk.stones.iter().copied().filter(|share| walk.shows_stone(*share));
    if let Some(stone) = seen.next_back().filter(|_| kind == Some(Stones::Weeks)) {
        let own = ["each dot is a week".to_owned(), "dot = week".to_owned()];
        put(canvas, stone, &own, Prefers::Below, ANYWHERE, Ink::new(palette.muted));
    }
}

pub fn outlook(screen: &Screen, goal: &GoalNow) -> String {
    if let Some(reached) = screen.reached(&goal.reference) {
        return match days_between(reached.on, goal.due) {
            early @ 1.. => format!("Reached {} early", crate::screen::counted(early as usize, "day")),
            _ => "Reached. Well done".to_owned(),
        };
    }
    match () {
        () if goal.is_reached() => "You are there. Press Space to call it reached".to_owned(),
        () if goal.days_left < 0 => "Its day has passed. Press i to set a new one".to_owned(),
        () if goal.points.is_empty() && !goal.follows_money => {
            "Press Space to type the first value".to_owned()
        }
        () if goal.per_week.is_some() => forecast(goal.reaches_on, goal.due),
        () => "A forecast comes with a week of values".to_owned(),
    }
}

fn paint_outlook(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, goal: &GoalNow) {
    let ink = Ink::new(color_of_forecast(canvas.palette, goal));
    canvas.hint(line.x, line.y, &canvas.fit(&outlook(screen, goal), line.width), ink);
}

fn far_told(goal: &GoalNow) -> [String; 2] {
    let now = value_text(goal.current, "");
    let left = value_text((goal.target - goal.current).abs(), &goal.unit);
    if goal.is_reached() {
        return [value_text(goal.current, &goal.unit), value_text(goal.current, &goal.unit)];
    }
    [format!("{now} now, {left} to go"), format!("{now} → {}", value_text(goal.target, &goal.unit))]
}

fn paint_head(canvas: &mut Canvas<'_, '_>, inner: Area, screen: &Screen, goal: &GoalNow) -> i32 {
    let palette = canvas.palette;
    let reached = screen.reached(&goal.reference);
    let by = match reached {
        Some(reached) => reached.on.strftime("on %-d %B %Y").to_string(),
        None => goal.due.strftime("by %-d %B %Y").to_string(),
    };
    let is_active = screen.is_on_a_step();
    let title = Ink::new(if is_active { palette.accent } else { palette.bright }).bold();
    let far = |canvas: &Canvas<'_, '_>, room: i32| {
        let [long, short] = far_told(goal);
        if canvas.width_of(&long) <= room { long } else { canvas.fit(&short, room) }
    };
    let (count, words) = match reached {
        Some(_) => (None, "reached".to_owned()),
        None => time_left(goal.days_left),
    };
    let is_tall =
        inner.height >= LEAST_HEIGHT_FOR_A_BIG_NUMBER && inner.width >= LEAST_WIDTH_FOR_A_BIG_NUMBER;
    let open_form = |screen: &Screen, place: Area| {
        screen.mark(place, Hit::OnGoal(OnGoal::Edit, goal.reference.clone()));
    };
    if let Some(count) = count.filter(|_| is_tall) {
        let number = count.to_string();
        let wide = crate::bigtext::width(&number).unwrap_or(number.len()) as i32;
        let start = inner.right() - canvas.width_of(&words) - 2 - wide;
        big_number(canvas, start, inner.y, &number, palette.bright, palette.bright.mix(palette.accent, 0.4));
        canvas.right(inner.right(), inner.y + 1, &words, Ink::new(palette.bright).bold());
        let room = start - inner.x - 2;
        canvas.text(inner.x, inner.y, &canvas.fit(&goal.title, room), title);
        canvas.text(inner.x, inner.y + 1, &far(canvas, room), Ink::new(palette.text));
        let after = canvas.text(inner.x, inner.y + 2, &canvas.fit(&by, room), Ink::new(palette.muted));
        open_form(screen, Area::new(inner.x, inner.y + 2, after - inner.x, 1));
        return inner.y + 3;
    }
    let told = count.map_or(words.clone(), |count| format!("{count} {words}"));
    let is_by_shown = canvas.width_of(&goal.title) + 2 + canvas.width_of(&by) <= inner.width;
    let mut end = inner.right() + 2;
    if is_by_shown {
        end = canvas.right(inner.right(), inner.y, &by, Ink::new(palette.muted));
        open_form(screen, Area::new(end, inner.y, inner.right() - end, 1));
    }
    canvas.text(inner.x, inner.y, &canvas.fit(&goal.title, end - 2 - inner.x), title);
    let end = canvas.right(inner.right(), inner.y + 1, &told, Ink::new(palette.bright).bold());
    canvas.text(inner.x, inner.y + 1, &far(canvas, end - 2 - inner.x), Ink::new(palette.text));
    inner.y + 2
}

struct Fact {
    label: &'static str,
    parts: Vec<(String, Option<Hit>)>,
}

fn facts(screen: &Screen, goal: &GoalNow) -> Vec<Fact> {
    let edit = || Some(Hit::OnGoal(OnGoal::Edit, goal.reference.clone()));
    let mut facts = Vec::new();
    let lists = screen.lists_of(&goal.reference);
    if !lists.is_empty() {
        let show = |list: &str| Some(Hit::OnGoal(OnGoal::Show(list.to_owned()), goal.reference.clone()));
        let parts = lists.iter().map(|list| (list.title.clone(), show(&list.reference))).collect();
        facts.push(Fact { label: "Project", parts });
    }
    let habits = screen.data.today.habits.iter();
    let habits = habits.filter(|habit| habit.goal.as_ref() == Some(&goal.reference));
    let habits: Vec<(String, Option<Hit>)> = habits
        .map(|habit| {
            let shown = Hit::ShowOnGoals(RowId::Habit(habit.reference.clone()));
            (format!("{} {:.0}%", habit.title, habit.strength * 100.0), Some(shown))
        })
        .collect();
    if !habits.is_empty() {
        facts.push(Fact { label: "Habits", parts: habits });
    }
    if screen.reached(&goal.reference).is_none() {
        let why = goal.why.clone().unwrap_or_else(|| "Press i and write why it matters".to_owned());
        let plan = goal.plan.clone().unwrap_or_else(|| "Press i: If it is ..., I will ...".to_owned());
        facts.push(Fact { label: "Why", parts: vec![(why, edit())] });
        facts.push(Fact { label: "Plan", parts: vec![(plan, edit())] });
        let need = format!("you need {} {} a week", signed(goal.needed_per_week), goal.unit);
        let pace = goal
            .per_week
            .filter(|_| !goal.points.is_empty())
            .map(|pace| format!("{} {} a week, {need}", signed(pace), goal.unit));
        if !goal.is_reached() && goal.days_left > 0 {
            let pace = pace.unwrap_or(need);
            facts.push(Fact { label: "Pace", parts: vec![(pace, None)] });
        }
    } else if let Some(why) = goal.why.clone() {
        facts.push(Fact { label: "Why", parts: vec![(why, edit())] });
    }
    facts
}

impl Fact {
    fn lines(&self, canvas: &Canvas<'_, '_>, width: i32) -> Vec<Vec<(String, Option<Hit>)>> {
        if let [(text, hit)] = &self.parts[..] {
            let lines = wrapped(canvas, text, width - LABEL).into_iter();
            return lines.map(|line| vec![(line, hit.clone())]).collect();
        }
        let mut lines: Vec<Vec<(String, Option<Hit>)>> = vec![Vec::new()];
        let mut used = 0;
        for (text, hit) in &self.parts {
            let text = canvas.fit(text, width - LABEL);
            let wide = canvas.width_of(&text) + 3;
            if used > 0 && used + wide - 3 > width - LABEL {
                lines.push(Vec::new());
                used = 0;
            }
            used += wide;
            if let Some(line) = lines.last_mut() {
                line.push((text, hit.clone()));
            }
        }
        lines
    }

    fn paint(&self, canvas: &mut Canvas<'_, '_>, area: Area, y: i32, screen: &Screen) -> i32 {
        let palette = canvas.palette;
        canvas.text(area.x, y, self.label, Ink::new(palette.muted));
        let lines = self.lines(canvas, area.width);
        for (row, line) in lines.iter().enumerate() {
            let (mut x, y) = (area.x + LABEL, y + row as i32);
            for (text, hit) in line {
                let start = x;
                x = canvas.text(x, y, text, Ink::new(palette.text));
                if let Some(hit) = hit {
                    screen.mark(Area::new(start, y, x - start, 1), hit.clone());
                }
                x += 3;
            }
        }
        y + lines.len() as i32
    }
}

pub fn step_items<'a>(screen: &'a Screen, goal: &GoalNow) -> Vec<Item<'a>> {
    let steps = screen.steps_of(&goal.reference);
    let row = |step: &'a Entry| {
        Item::row(RowId::Entry(step.reference.clone()), move |canvas: &mut Canvas<'_, '_>, line| {
            list::paint_entry(canvas, line, screen, step);
        })
    };
    steps.into_iter().map(row).collect()
}

fn paint_add_a_step(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, goal: &GoalNow, room: i32) {
    let key = screen.key_for_a_step();
    let start = line.right() - canvas.width_of(key) - 1 - canvas.width_of(ADD_A_STEP);
    if screen.reached(&goal.reference).is_some() || line.right() - start > room {
        return;
    }
    let palette = canvas.palette;
    let after = canvas.text(start, line.y, key, Ink::new(palette.bright));
    canvas.text(after + 1, line.y, ADD_A_STEP, Ink::new(palette.muted));
    let place = Area::new(start - 1, line.y, line.right() - start + 2, 1);
    screen.mark(place, Hit::OnGoal(OnGoal::Step, goal.reference.clone()));
}

fn paint_steps(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, goal: &GoalNow) {
    let palette = canvas.palette;
    let color = if screen.is_on_a_step() { palette.accent } else { palette.text };
    canvas.text(area.x, area.y, "Next steps", Ink::new(color).bold());
    let is_open = screen.reached(&goal.reference).is_none();
    paint_add_a_step(canvas, area, screen, goal, area.width - 12);
    let items = step_items(screen, goal);
    let rows = Area::new(area.x, area.y + 1, area.width, area.height - 1);
    if items.is_empty() && rows.height > 0 {
        let text = if is_open { "What is the smallest next step?" } else { NO_STEPS };
        let after = canvas.text(rows.x, rows.y, &canvas.fit(text, rows.width), Ink::new(palette.muted));
        if is_open {
            let place = Area::new(rows.x, rows.y, after - rows.x, 1);
            screen.mark(place, Hit::OnGoal(OnGoal::Step, goal.reference.clone()));
        }
        return;
    }
    list::paint(canvas, rows, screen, &items);
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, goal: &GoalNow) {
    card(canvas, area);
    let inner = Area::new(area.x + SIDE, area.y + 1, area.width - 2 * SIDE, area.height - 2);
    if inner.height < 3 || inner.width < 1 {
        return;
    }
    let below_head = paint_head(canvas, inner, screen, goal);
    let steps = screen.steps_of(&goal.reference).len() as i32;
    let mut facts = facts(screen, goal);
    let facts_height = |canvas: &Canvas<'_, '_>, facts: &[Fact]| -> i32 {
        facts.iter().map(|fact| fact.lines(canvas, inner.width).len() as i32).sum()
    };
    let has_road = inner.width >= Road::LEAST_COLUMNS;
    let least_path = if has_road { LOWEST_PATH } else { 0 };
    let least_steps = 1 + steps.clamp(1, MOST_STEPS_AT_FIRST);
    let room = inner.bottom() - below_head;
    let around = |has_facts: bool| 3 + i32::from(has_facts);
    while !facts.is_empty() && facts_height(canvas, &facts) + least_steps + least_path + around(true) > room {
        facts.pop();
    }
    let facts_rows = facts_height(canvas, &facts);
    let rest = room - facts_rows - around(!facts.is_empty());
    let path = if has_road { Road::rows_within((rest - least_steps).clamp(0, TALLEST_PATH)) } else { 0 };
    let path = if path == 0 && has_road && rest - 2 >= LOWEST_PATH { LOWEST_PATH } else { path };
    paint_road(canvas, Area::new(inner.x, below_head, inner.width, path), screen, Some(goal));
    let mut y = below_head + path + i32::from(path > LOWEST_PATH + 1);
    if y < inner.bottom() {
        paint_outlook(canvas, Area::new(inner.x, y, inner.width, 1), screen, goal);
    }
    y += 2;
    let bottom = inner.bottom() - facts_rows - i32::from(!facts.is_empty());
    let height = (bottom - y).min(1 + steps.max(1));
    if height > 0 {
        paint_steps(canvas, Area::new(inner.x, y, inner.width, height), screen, goal);
    }
    let mut y = y + height.max(0) + 1;
    for fact in &facts {
        y = fact.paint(canvas, inner, y, screen);
    }
}

pub fn time_left_of(screen: &Screen, goal: &GoalNow) -> String {
    match screen.reached(&goal.reference) {
        Some(reached) => reached.on.strftime("reached %-d %b %Y").to_string(),
        None => time_left_told(goal.days_left),
    }
}

pub fn paint_head_in_one_line(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, goal: &GoalNow) {
    let palette = canvas.palette;
    let left = time_left_of(screen, goal);
    let end = canvas.right(line.right(), line.y, &left, Ink::new(palette.bright).bold()) - 2;
    let title = canvas.fit(&goal.title, end - line.x);
    let x = canvas.text(line.x, line.y, &title, Ink::new(palette.accent).bold()) + 2;
    let [_, short] = far_told(goal);
    if x + canvas.width_of(&short) <= end {
        canvas.text(x, line.y, &short, Ink::new(color_of_forecast(palette, goal)));
    }
}

pub fn paint_outlook_line(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, goal: &GoalNow) {
    paint_outlook(canvas, line, screen, goal);
    let room = line.width - canvas.width_of(&outlook(screen, goal)) - 2;
    paint_add_a_step(canvas, line, screen, goal, room);
}
