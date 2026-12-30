use super::super::side_by_side;
use crate::canvas::{Area, Canvas, Ink};
use crate::keys::Act;
use crate::list::{self, Item};
use crate::mountains::OnBigGoal;
use crate::panel::{card, told_fact, wrapped};
use crate::pixels::Squares;
use crate::range::{EDGE, RAYS, Range, Rays, Shown, Sky, Standing, fitting, hue_of};
use crate::raster::Size;
use crate::screen::{Hit, RowId, Screen, counted};
use jiff::civil::Date;
use life_core::big_goal::{BigGoal, MOST_IN_FRONT, Milestone, Next, State, WEEKS_OF_WORK, Way};
use life_core::text::{short_length, value_text};

const ADD_A_STEP: &str = "add a next step";
const TINY_BELOW: i32 = 18;
const SMALL_BELOW: i32 = 25;
const LARGE_FROM: i32 = 45;
const ROWS_OF_TINY: i32 = 9;
const ROWS_OF_SMALL: i32 = 11;
const ROWS_OF_LARGE: i32 = 27;
const ROWS_UNDER: i32 = 18;
const ROWS_OF_LABELS: i32 = 7;
const LEAST_FOR_A_PICTURE: (i32, i32) = (50, 13);
const LABEL: i32 = 11;
const SPARK: &str = " ▁▂▃▄▅▆▇█";
const LIGHTS_FROM: usize = 5;

#[derive(Clone, Copy)]
struct Heights {
    picture: i32,
    labels: i32,
}

impl Heights {
    fn of(area: Area) -> Self {
        let picture = match area.height {
            _ if area.width < LEAST_FOR_A_PICTURE.0 || area.height < LEAST_FOR_A_PICTURE.1 => 0,
            height if height < TINY_BELOW => ROWS_OF_TINY,
            height if height < SMALL_BELOW => ROWS_OF_SMALL,
            height if height < LARGE_FROM => height - ROWS_UNDER,
            _ => ROWS_OF_LARGE,
        };
        let labels = match area.height {
            _ if picture < ROWS_OF_SMALL => 0,
            height if height < SMALL_BELOW => 2,
            _ => ROWS_OF_LABELS,
        };
        Self { picture, labels }
    }
}

fn state_ink(canvas: &Canvas<'_, '_>, goal: &BigGoal) -> Ink {
    let palette = canvas.palette;
    match goal.state {
        State::Active if goal.is_still() => Ink::new(palette.text),
        State::Active | State::Reached => Ink::new(palette.good),
        State::Waiting | State::Dropped => Ink::new(palette.muted),
    }
}

pub fn sign_of(goal: &BigGoal) -> &'static str {
    match goal.state {
        State::Active if goal.is_still() => "■",
        State::Active | State::Reached => "▲",
        State::Waiting | State::Dropped => "·",
    }
}

fn step_of(screen: &Screen, goal: &BigGoal) -> (String, bool) {
    match &goal.next {
        _ if goal.state != State::Active => (String::new(), true),
        Next::Step { .. } => {
            (screen.step_ahead_of(goal).map(|step| step.text.clone()).unwrap_or_default(), true)
        }
        Next::Waits { waiting_for, .. } => match waiting_for {
            Some(whom) => (format!("waits for {whom}"), true),
            None => ("its project waits".to_owned(), true),
        },
        Next::Missing => (ADD_A_STEP.to_owned(), false),
    }
}

fn number_within(canvas: &Canvas<'_, '_>, goal: &BigGoal, width: i32) -> String {
    let Some(told) = goal.number_told() else { return String::new() };
    let short = told.strip_suffix(&goal.unit).map(str::trim_end).filter(|_| canvas.width_of(&told) > width);
    canvas.fit(short.unwrap_or(&told), width)
}

fn number_and_day(goal: &BigGoal) -> String {
    let told = [goal.number_told(), goal.by_told()];
    told.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn has_stood_a_year(goal: &BigGoal, today: Date) -> bool {
    goal.since.is_some_and(|day| life_core::series::days_between(day, today) >= 365)
}

fn part_shown(count: usize, chosen: usize, fits: usize) -> std::ops::Range<usize> {
    let first = chosen.saturating_sub(fits - 1).min(count.saturating_sub(fits));
    first..(first + fits).min(count)
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let goals = screen.big_goals_shown();
    let Some(chosen) = screen.shown_big_goal() else {
        screen.mountains.is_a_list.set(false);
        paint_start(canvas, area, screen);
        return;
    };
    let at = goals.iter().position(|goal| goal.reference == chosen.reference).unwrap_or_default();
    let heights = Heights::of(area);
    let part = part_shown(goals.len(), at, fitting(area.width + EDGE * 2));
    screen.mountains.is_a_list.set(heights.labels != ROWS_OF_LABELS && !screen.shows_peaks());
    let picture = Area::new(area.x - EDGE, area.y, area.width + EDGE * 2, heights.picture);
    if heights.picture > 0 {
        paint_range(canvas, picture, screen, (&goals, part.clone(), at));
    }
    let shown = &goals[part.clone()];
    let mut y = picture.bottom();
    if heights.labels > 0 {
        paint_labels(canvas, picture, heights.labels, screen, (shown, chosen));
        y += heights.labels;
    }
    let under = Area::new(area.x, y, area.width, area.bottom() - y);
    match () {
        () if screen.shows_peaks() => {
            paint_peak(canvas, under, screen, &goals, (chosen, heights.labels == ROWS_OF_LABELS))
        }
        () if heights.labels == ROWS_OF_LABELS => {
            let rest = goals.len() - shown.len();
            let y = if rest > 0 { paint_haze(canvas, under, screen, &goals, part) } else { under.y };
            let y = y + i32::from(area.height >= LARGE_FROM - 5 && rest == 0);
            paint_card(canvas, Area::new(area.x, y, area.width, area.bottom() - y), screen, chosen);
        }
        () if screen.is_inside_a_big_goal() => paint_inside(canvas, under, screen, chosen),
        () => paint_small_list(canvas, under, screen, &goals, chosen),
    }
}

fn paint_range(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    (goals, part, at): (&[&BigGoal], std::ops::Range<usize>, usize),
) {
    let (hidden_before, hidden_after) = (part.start, goals.len() - part.end);
    let today = screen.data.today.day;
    let lit = screen.mountains.lit.as_ref();
    let shown_of = |goal: &&BigGoal| {
        let mut shown = Shown::of(goal);
        shown.has_gold = shown.standing == Standing::Reached && has_stood_a_year(goal, today);
        if let Some(lit) = lit.filter(|lit| lit.goal == goal.reference) {
            shown.share = lit.share_at_a_time(shown.share);
            if !lit.is_the_lamp_on() {
                shown.lamps = shown.lamps.map(|(done, all)| (done.saturating_sub(1), all));
            }
        }
        shown
    };
    let shown: Vec<Shown> = goals[part.clone()].iter().map(shown_of).collect();
    let hidden = goals.iter().enumerate().filter(|(at, _)| !part.contains(at)).map(|(_, goal)| goal);
    let haze: Vec<Shown> = if screen.shows_peaks() { Vec::new() } else { hidden.map(shown_of).collect() };
    let rays = lit.and_then(|lit| {
        let over = goals[part.clone()].iter().position(|goal| goal.reference == lit.goal)?;
        Some(Rays { over, step: lit.ray().filter(|step| *step < RAYS)? })
    });
    let sky = match screen.shows_peaks() {
        true if goals.len() >= LIGHTS_FROM => Sky::Lights,
        true => Sky::Dawn,
        false => Sky::Night,
    };
    let range = Range {
        size: Size { columns: area.width, rows: area.height },
        palette: canvas.palette,
        is_plain: screen.squares == Squares::Joined,
        goals: shown,
        haze,
        chosen: Some(at - part.start),
        rays,
        sky,
    };
    for (slot, goal) in goals[part].iter().enumerate() {
        if let Some(climber) = range.climber(slot) {
            let climber = Area { x: area.x + climber.x, y: area.y + climber.y, ..climber };
            screen.mark(climber, Hit::OnBigGoal(OnBigGoal::OnClimber, goal.reference.clone()));
        }
        let columns = range.slot(slot);
        let place = Area::new(area.x + columns.start, area.y, columns.end - columns.start + 1, area.height);
        screen.mark_row(place, RowId::BigGoal(goal.reference.clone()));
    }
    range.paint(canvas, area, &screen.mountains.ranges);
    if screen.shows_peaks() {
        let muted = Ink::new(canvas.palette.muted);
        if hidden_before > 0 {
            canvas.text(area.x + EDGE, area.y, &format!("← {hidden_before} more"), muted);
        }
        if hidden_after > 0 {
            canvas.right(area.right() - EDGE, area.y, &format!("{hidden_after} more →"), muted);
        }
    }
}

fn paint_labels(
    canvas: &mut Canvas<'_, '_>,
    picture: Area,
    rows: i32,
    screen: &Screen,
    (goals, chosen): (&[&BigGoal], &BigGoal),
) {
    let palette = canvas.palette;
    let each = (picture.width - EDGE * 2) / goals.len() as i32;
    for (at, goal) in (0..).zip(goals) {
        let mut area = Area::new(picture.x + EDGE + each * at, picture.bottom(), each - 1, rows);
        if goals.len() == 1 {
            let width = area.width.min(36);
            area = Area { x: area.x + (area.width - width) / 2, width, ..area };
        }
        let is_chosen = goal.reference == chosen.reference;
        let paper = if is_chosen { palette.selection } else { palette.base };
        if is_chosen {
            canvas.fill(area, paper);
        }
        let before = canvas.legible_on(Some(paper));
        paint_label(canvas, Area { x: area.x + 1, width: area.width - 2, ..area }, screen, goal);
        canvas.legible_on(before);
        screen.mark_row(area, RowId::BigGoal(goal.reference.clone()));
    }
}

fn paint_label(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, goal: &BigGoal) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let title = if goal.state == State::Waiting { muted } else { Ink::new(palette.bright).bold() };
    let mut lines: Vec<(String, Ink)> =
        two_lines(canvas, &goal.title, area.width).into_iter().map(|line| (line, title)).collect();
    if area.height > 2 {
        if goal.state == State::Reached {
            lines.extend(told_of_a_peak(goal).into_iter().map(|line| (line, muted)));
        } else {
            let state = format!("{} {}", sign_of(goal), goal.told_state());
            let ink = state_ink(canvas, goal);
            lines.push((state, if goal.state == State::Active { ink.bold() } else { ink }));
            lines.push((number_within(canvas, goal, area.width), muted));
            let near = goal.near_hill().filter(|_| goal.state == State::Active);
            lines.push((
                near.map(|(near, _)| format!("now to {}", near.title)).unwrap_or_default(),
                Ink::new(palette.text),
            ));
            lines.push((goal.by_told().unwrap_or_default(), muted));
        }
        lines.retain(|(line, _)| !line.is_empty());
    }
    for ((line, ink), y) in lines.iter().zip(area.y..area.bottom()) {
        canvas.text(area.x, y, &canvas.fit(line, area.width), *ink);
    }
    let y = area.y + lines.len() as i32;
    let (step, is_there) = step_of(screen, goal);
    if area.height <= 2 || step.is_empty() || y >= area.bottom() {
        return;
    }
    canvas.text(area.x, y, if is_there { "→" } else { "o" }, Ink::new(palette.accent));
    let ink = Ink::new(if is_there { palette.text } else { palette.warn });
    for (line, y) in two_lines(canvas, &step, area.width - 2).iter().zip(y..area.bottom()) {
        canvas.text(area.x + 2, y, line, ink);
    }
    if !is_there {
        let place = Area::new(area.x, y, area.width, 1);
        screen.mark(place, Hit::OnBigGoal(OnBigGoal::Do(Act::AddList), goal.reference.clone()));
    }
}

fn two_lines(canvas: &Canvas<'_, '_>, text: &str, width: i32) -> Vec<String> {
    let lines = wrapped(canvas, text, width);
    match lines.len() {
        0..=2 => lines,
        _ => vec![lines[0].clone(), canvas.fit(&lines[1..].join(" "), width)],
    }
}

fn paint_haze(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    goals: &[&BigGoal],
    part: std::ops::Range<usize>,
) -> i32 {
    let muted = Ink::new(canvas.palette.muted);
    let hidden: Vec<&&BigGoal> =
        goals.iter().enumerate().filter(|(at, _)| !part.contains(at)).map(|(_, goal)| goal).collect();
    let in_front = goals.iter().filter(|goal| goal.state == State::Active).count();
    let count = match in_front > MOST_IN_FRONT {
        true => format!("{in_front} in front. Could one of them wait?"),
        false => format!("{} more in the haze", hidden.len()),
    };
    let mut x = canvas.text(area.x + 1, area.y, &count, muted.bold()) + 3;
    for goal in hidden {
        let title = canvas.fit(&goal.title, area.right() - x);
        if canvas.width_of(&title) < 4 {
            break;
        }
        let end = canvas.text(x, area.y, &title, muted);
        screen.mark_row(Area::new(x, area.y, end - x, 1), RowId::BigGoal(goal.reference.clone()));
        x = end + 2;
    }
    area.y + 1
}

fn paint_card(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, goal: &BigGoal) {
    if area.height < 5 {
        return;
    }
    card(canvas, area);
    let palette = canvas.palette;
    let before = canvas.legible_on(Some(palette.raised));
    let inner = Area::new(area.x + 3, area.y + 1, area.width - 6, area.height - 2);
    let x = canvas.text(
        inner.x,
        inner.y,
        &canvas.fit(&goal.title, inner.width / 2),
        Ink::new(palette.bright).bold(),
    );
    let x = canvas.text(x + 3, inner.y, &goal.told_state(), state_ink(canvas, goal).bold());
    let told = canvas.fit(&number_and_day(goal), inner.right() - x - 3);
    canvas.text(x + 3, inner.y, &told, Ink::new(palette.muted));
    let columns = Area { y: inner.y + 2, height: inner.height - 2, ..inner };
    let [marks, leads, about] = side_by_side(columns, [25, 34, 41]);
    let marks = Area { width: marks.width - 2, ..marks };
    let leads = Area { width: leads.width - 2, ..leads };
    head(canvas, marks, "Milestones", ("A add", Act::AddSubtask));
    list::paint(canvas, below_the_head(marks), screen, &milestones(goal));
    head(canvas, leads, "What leads there", ("b tie a project", Act::TakeBreak));
    list::paint(canvas, below_the_head(leads), screen, &what_leads(screen, goal));
    paint_about(canvas, about, screen, goal);
    canvas.legible_on(before);
}

fn below_the_head(area: Area) -> Area {
    Area { y: area.y + 1, height: area.height - 1, ..area }
}

fn head(canvas: &mut Canvas<'_, '_>, area: Area, title: &str, (aside, act): (&str, Act)) {
    let palette = canvas.palette;
    let end = canvas.text(area.x, area.y, title, Ink::new(palette.bright).bold());
    let width = canvas.width_of(aside);
    if area.right() - width > end + 1 {
        canvas.right(area.right(), area.y, aside, Ink::new(palette.muted));
        canvas.press(Area::new(area.right() - width, area.y, width, 1), act);
    }
}

fn milestones(goal: &BigGoal) -> Vec<Item<'_>> {
    let next = goal.next_milestone().map(|next| next.reference.as_str());
    let row = |milestone: &'_ Milestone| {
        let (milestone, is_next) = (milestone.clone(), Some(milestone.reference.as_str()) == next);
        let row = RowId::Milestone(milestone.reference.clone());
        Item::row(row, move |canvas, line| paint_milestone(canvas, line, &milestone, is_next))
    };
    match goal.milestones.is_empty() {
        true => vec![Item::Heading("A adds the first one".to_owned())],
        false => goal.milestones.iter().map(row).collect(),
    }
}

fn paint_milestone(canvas: &mut Canvas<'_, '_>, line: Area, milestone: &Milestone, is_next: bool) {
    let palette = canvas.palette;
    let (mark, color) = if milestone.is_done { ("✓", palette.good) } else { ("□", palette.muted) };
    canvas.text(line.x, line.y, mark, Ink::new(color));
    let aside = match (milestone.done_on, milestone.by) {
        (Some(day), _) if milestone.is_done => day.strftime("%b %Y").to_string(),
        (_, Some(day)) if !milestone.is_done => life_core::big_goal::by_told(day),
        _ if is_next => "next".to_owned(),
        _ => String::new(),
    };
    let ink = Ink::new(if is_next { palette.accent } else { palette.muted });
    let wanted = canvas.width_of(&milestone.title) + canvas.width_of(&aside) + 5;
    let end = match wanted <= line.width {
        true => canvas.right(line.right(), line.y, &aside, ink) - 1,
        false => line.right(),
    };
    let ink = Ink::new(if milestone.is_done { palette.muted } else { palette.text });
    let title = canvas.fit(&milestone.title, end - line.x - 3);
    canvas.text(line.x + 3, line.y, &title, if is_next { ink.bold() } else { ink });
}

fn what_leads<'a>(screen: &'a Screen, goal: &'a BigGoal) -> Vec<Item<'a>> {
    let mut items: Vec<Item<'_>> = Vec::new();
    for step in screen.steps_to(goal) {
        items.push(Item::row(RowId::Entry(step.reference.clone()), |canvas, line| {
            list::paint_entry(canvas, line, screen, step);
        }));
    }
    if goal.next == Next::Missing && goal.state == State::Active {
        let reference = goal.reference.clone();
        items.push(Item::block(1, move |canvas, line| {
            let palette = canvas.palette;
            canvas.text(line.x, line.y, "o", Ink::new(palette.accent));
            canvas.text(line.x + 3, line.y, ADD_A_STEP, Ink::new(palette.warn));
            screen.mark(line, Hit::OnBigGoal(OnBigGoal::Do(Act::AddList), reference.clone()));
        }));
    }
    let aside_row = |row: RowId, title: &str, aside: String| {
        let title = title.to_owned();
        Item::row(row, move |canvas, line| {
            let palette = canvas.palette;
            canvas.text(line.x, line.y, "▸", Ink::new(palette.muted));
            let end = canvas.right(line.right(), line.y, &aside, Ink::new(palette.muted)) - 2;
            canvas.text(line.x + 3, line.y, &canvas.fit(&title, end - line.x - 3), Ink::new(palette.text));
        })
    };
    for project in goal.lists.iter().filter_map(|list| screen.data.projects.get(list)) {
        items.push(aside_row(RowId::Project(project.list.clone()), &project.title, "project".to_owned()));
    }
    for small in goal.goals.iter().filter_map(|own| screen.goal(own)) {
        let aside = format!("{} now", value_text(small.current, &small.unit));
        items.push(aside_row(RowId::Goal(small.reference.clone()), &small.title, aside));
    }
    items
}

fn told_at_the_top(goal: &BigGoal) -> Option<&'static str> {
    let is_ahead = goal.state == State::Active || goal.state == State::Waiting;
    (is_ahead && goal.is_at_its_target()).then_some(match goal.way {
        Way::Milestones => "All milestones done. Space: is it the top?",
        _ => "The top is reached. Space plants the flag",
    })
}

fn pace_of(goal: &BigGoal) -> Option<String> {
    if goal.is_at_its_target() {
        return None;
    }
    let per_week = goal.per_week.filter(|_| matches!(goal.way, Way::Money | Way::Number))?;
    let month = |day: Date| day.strftime("%b %Y").to_string();
    let sign = if per_week > 0.0 { "+" } else { "" };
    let told = format!("{sign}{} a week", value_text(per_week.round(), ""));
    Some(match (goal.reaches_on, goal.by) {
        (Some(day), Some(by)) if day <= by => format!("At this pace {}, in time", month(day)),
        (_, Some(by)) => {
            let weeks = life_core::series::days_between(goal.today(), by).max(0) as f64 / 7.0;
            let then = goal.current.unwrap_or_default() + per_week * weeks;
            let then = (then / 10.0).round() * 10.0;
            format!("{told} makes {} {}", value_text(then, ""), life_core::big_goal::by_told(by))
        }
        (Some(day), None) => format!("At this pace {}", month(day)),
        (None, None) => told,
    })
}

fn paint_about(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, goal: &BigGoal) {
    let palette = canvas.palette;
    let mut y = area.y;
    if let Some(told) = told_at_the_top(goal) {
        canvas.hint(area.x, y, &canvas.fit(told, area.width), Ink::new(palette.good).bold());
        y += 1;
    }
    let work = (goal.minutes_in_all > 0).then(|| {
        let week = goal.minutes_this_week;
        let week = if week > 0 { format!("{} this week, ", short_length(week)) } else { String::new() };
        format!("{week}{} in all", short_length(goal.minutes_in_all))
    });
    let facts = [
        ("Done when", goal.done_when.clone()),
        ("In the way", goal.obstacle.clone()),
        ("Pace", pace_of(goal)),
        ("Not counted", goal.not_counted.clone()),
        ("Work", work.clone()),
        ("Why", goal.why.clone()),
    ];
    let missing = match (&goal.why, &goal.obstacle) {
        (None, None) => Some("i adds why it matters and what may stop you"),
        (None, Some(_)) => Some("i adds why it matters"),
        (Some(_), None) => Some("i adds what may stop you"),
        (Some(_), Some(_)) => None,
    };
    for (label, text) in facts {
        let Some(text) = text else { continue };
        if y >= area.bottom() {
            break;
        }
        canvas.text(area.x, y, label, Ink::new(palette.muted));
        for line in two_lines(canvas, &text, area.width - LABEL) {
            if y < area.bottom() {
                canvas.text(area.x + LABEL, y, &line, Ink::new(palette.text));
                y += 1;
            }
        }
        if label == "Work" && y < area.bottom() && area.height > 7 {
            paint_work(canvas, area.x + LABEL, y, goal);
            y += 1;
        }
    }
    if !goal.links.is_empty() && y < area.bottom() {
        canvas.text(area.x, y, "Links", Ink::new(palette.muted));
        paint_links(canvas, Area::new(area.x + LABEL, y, area.width - LABEL, 1), screen, goal);
        y += 1;
    }
    if let Some(missing) = missing.filter(|_| y < area.bottom()) {
        let hint = canvas.fit(missing, area.width);
        canvas.hint(area.x, y, &hint, Ink::new(palette.muted));
    }
}

fn paint_links(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, goal: &BigGoal) {
    let mut x = area.x;
    for link in &goal.links {
        let label = canvas.fit(&link.label(), area.right() - x);
        if canvas.width_of(&label) < 2 {
            break;
        }
        let end = canvas.text(x, area.y, &label, Ink::new(canvas.palette.cool));
        let what = OnBigGoal::OpenLink(link.url.clone());
        screen.mark(Area::new(x, area.y, end - x, 1), Hit::OnBigGoal(what, goal.reference.clone()));
        x = end + 2;
    }
}

fn paint_work(canvas: &mut Canvas<'_, '_>, x: i32, y: i32, goal: &BigGoal) {
    let palette = canvas.palette;
    let most = goal.minutes_by_week.iter().max().copied().unwrap_or_default().max(1);
    let color = hue_of(palette, goal.hue);
    for (at, minutes) in (0..WEEKS_OF_WORK as i32).zip(goal.minutes_by_week) {
        let level = (minutes * 8).div_ceil(most) as usize;
        let sign = SPARK.chars().nth(level).filter(|_| level > 0).unwrap_or('·');
        let ink = Ink::new(if level > 0 { color } else { palette.muted });
        canvas.text(x + at * 2, y, &sign.to_string(), ink);
    }
}

fn paint_inside(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, goal: &BigGoal) {
    let palette = canvas.palette;
    let inner = Area::new(area.x + 2, area.y, area.width - 4, area.height);
    let mut items: Vec<Item<'_>> = vec![Item::block(1, |canvas, line| {
        let end = canvas.right(line.right(), line.y, &goal.told_state(), state_ink(canvas, goal));
        let title = canvas.fit(&goal.title, end - line.x - 2);
        canvas.text(line.x, line.y, &title, Ink::new(palette.bright).bold());
    })];
    items.push(Item::Heading(format!("Milestones, {} of {}", goal.milestones_done(), goal.milestones.len())));
    items.extend(milestones(goal));
    items.push(Item::Heading("What leads there".to_owned()));
    items.extend(what_leads(screen, goal));
    items.push(Item::Gap);
    let height = facts_height(goal);
    items.push(Item::block(height, |canvas, line| paint_about(canvas, line, screen, goal)));
    list::paint(canvas, inner, screen, &items);
}

fn facts_height(goal: &BigGoal) -> i32 {
    let facts =
        [goal.done_when.is_some(), goal.obstacle.is_some(), pace_of(goal).is_some(), goal.why.is_some()];
    let more = [goal.not_counted.is_some(), told_at_the_top(goal).is_some()];
    2 * facts.into_iter().chain(more).map(i32::from).sum::<i32>() + 3
}

fn paint_small_list(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    goals: &[&BigGoal],
    chosen: &BigGoal,
) {
    let has_a_foot = area.height >= 6;
    let gap = i32::from(area.height > goals.len() as i32 + 1);
    let room = Area::new(area.x + 2, area.y + gap, area.width - 4, area.height - gap - i32::from(has_a_foot));
    let rows: Vec<Item<'_>> = goals
        .iter()
        .map(|goal| {
            Item::row(RowId::BigGoal(goal.reference.clone()), |canvas, line| {
                paint_goal_line(canvas, line, screen, goal);
            })
        })
        .collect();
    list::paint(canvas, room, screen, &rows);
    if has_a_foot {
        let next = chosen.next_milestone().map(|next| format!("   next {}", next.title)).unwrap_or_default();
        let told = match told_at_the_top(chosen) {
            Some(told) => told.to_owned(),
            None => chosen.not_counted.clone().unwrap_or(format!("{}{next}", number_and_day(chosen))),
        };
        let told = canvas.fit(&told, room.width);
        canvas.hint(room.x, area.bottom() - 1, &told, Ink::new(canvas.palette.muted));
    }
}

fn paint_goal_line(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, goal: &BigGoal) {
    let palette = canvas.palette;
    let is_ahead = goal.state != State::Waiting;
    let state = state_ink(canvas, goal);
    canvas.text(line.x, line.y, sign_of(goal), state);
    let end = canvas.right(line.right(), line.y, &goal.told_state(), state) - 2;
    let (step, is_there) = step_of(screen, goal);
    let width = if line.width > 54 && !step.is_empty() { 22 } else { end - line.x - 2 };
    let ink = if is_ahead { Ink::new(palette.bright).bold() } else { Ink::new(palette.muted) };
    canvas.text(line.x + 2, line.y, &canvas.fit(&goal.title, width), ink);
    let x = line.x + 2 + width + 2;
    if end - x < 8 || step.is_empty() {
        return;
    }
    canvas.text(x, line.y, if is_there { "→" } else { "o" }, Ink::new(palette.accent));
    let ink = Ink::new(if is_there { palette.text } else { palette.warn });
    canvas.text(x + 2, line.y, &canvas.fit(&step, end - x - 2), ink);
    if !is_there {
        let place = Area::new(x, line.y, end - x, 1);
        screen.mark(place, Hit::OnBigGoal(OnBigGoal::Do(Act::AddList), goal.reference.clone()));
    }
}

fn told_of_a_peak(goal: &BigGoal) -> Vec<String> {
    let day = goal.since.map(|day| day.strftime("%-d %b %Y").to_string());
    let took = format!("after {}", time_told(goal.days_it_took()));
    let hours = (goal.minutes_in_all >= 60).then(|| counted(goal.minutes_in_all as usize / 60, "hour"));
    let steps = (goal.steps_done > 0).then(|| counted(goal.steps_done, "step"));
    [day, Some(took), hours, steps].into_iter().flatten().collect()
}

pub fn time_told(days: i64) -> String {
    let count = |count: i64, unit: &str| counted(count as usize, unit);
    match days {
        ..=1 => "1 day".to_owned(),
        2..=60 => count(days, "day"),
        61..=364 => count(days * 12 / 365, "month"),
        _ => {
            let (years, months) = (days / 365, days % 365 * 12 / 365);
            let years = count(years, "year");
            if months > 0 { format!("{years} {}", count(months, "month")) } else { years }
        }
    }
}

fn paint_peak(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    goals: &[&BigGoal],
    (chosen, is_told): (&BigGoal, bool),
) {
    let palette = canvas.palette;
    let mut y = area.y + i32::from(area.height > 4);
    let line = |text: String, y: i32, ink: Ink, canvas: &mut Canvas<'_, '_>| {
        if y < area.bottom() && !text.is_empty() {
            canvas.text(area.x + 1, y, &canvas.fit(&text, area.width - 2), ink);
            return y + 1;
        }
        y
    };
    if !is_told {
        y = line(told_of_a_peak(chosen).join(", "), y, Ink::new(palette.text), canvas);
    }
    let why = chosen.why.clone().unwrap_or_default();
    y = line(why, y, Ink::new(hue_of(palette, chosen.hue)).italic(), canvas);
    let hours = goals.iter().map(|goal| goal.minutes_in_all / 60).sum::<u32>();
    let first = goals.iter().filter_map(|goal| goal.since).min();
    let since = first.map(|day| day.strftime(" since %B %Y").to_string()).unwrap_or_default();
    let hours = if hours > 0 { format!(", {}", counted(hours as usize, "hour")) } else { String::new() };
    let total = format!("{}{since}{hours}", counted(goals.len(), "peak"));
    y = line(total, y + i32::from(area.height > 6), Ink::new(palette.bright), canvas);
    if y < area.bottom() {
        let hint = match screen.has_only_peaks() {
            true => "O a new big goal. Enter shows the day again",
            false => "Enter shows the day again, z goes back",
        };
        canvas.hint(area.x + 1, y, &canvas.fit(hint, area.width - 2), Ink::new(palette.muted));
    }
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let inner = crate::panel::panel(canvas, area, "Big goals", "", true);
    let palette = canvas.palette;
    let before = canvas.legible_on(Some(palette.raised));
    let end = canvas.text(inner.x, inner.y, "O", Ink::new(palette.accent).bold());
    let end = canvas.text(end + 1, inner.y, "Your first big goal", Ink::new(palette.bright).bold());
    canvas.press(Area::new(inner.x, inner.y, end - inner.x, 1), Act::AddFilter);
    let mut y = inner.y + 2;
    for (label, text) in [
        ("What", "The few things of years: Buy a house, Ride across all Japan, 100 000 on YouTube"),
        ("How", "Only the name is asked for, the rest may stay empty"),
        ("Then", "o adds the first step, b ties a project, A adds milestones"),
    ] {
        y = told_fact(canvas, inner, y, label, text) + i32::from(inner.height > 10);
    }
    if !screen.data.big_goals.let_go.is_empty() {
        told_fact(canvas, inner, y, "Let go", "z shows what you let go, to take it up again");
    }
    canvas.legible_on(before);
}
