use super::stacked;
use crate::canvas::{Area, Canvas, Ink, Mosaic};
use crate::list::{self, Item, ListPlace};
use crate::page::Page;
use crate::panel::wrapped;
use crate::screen::{Hit, RowId, Screen, counted};
use crate::theme::{Palette, Rgb};
use crate::weeks::{
    Life, LifeGrid, OnReview, QUESTIONS, Steps, WEEKS_A_YEAR, WeekOfLife, YearGrid, weeks_of_year, year_of,
};
use jiff::civil::Date;
use life_core::focus::Period;
use life_core::money::amount_text;
use life_core::review::{CountedIn, Effort, Review};
use life_core::text::{length_text, signed, value_text};
use std::collections::BTreeMap;

const TWO_PARTS_FROM: i32 = 70;
const FRAMED_FROM: i32 = 121;
const PANE: i32 = 30;
const NARROW_GRID: i32 = 41;
const HIGH_ENOUGH_FOR_LISTS_BELOW: i32 = 35;
const LISTS_BELOW: i32 = 6;
const HIGHEST_PANE: i32 = 34;
const LEAST_HEIGHT_OF_A_GRID: i32 = 10;
const ROWS_LEFT_FOR_THE_SUMMARY: i32 = 3;
const LEAST_ROWS_OF_COLUMNS: i32 = 3;
const MOST_ROWS_OF_COLUMNS: i32 = 11;
const DAYS: i32 = 7;
const EIGHTHS: i32 = 8;

struct Sides {
    grid: Option<Area>,
    pane: Area,
    below: Option<Area>,
    is_framed: bool,
}

fn sides(area: Area, wanted: i32) -> Sides {
    if area.width < TWO_PARTS_FROM || area.height < LEAST_HEIGHT_OF_A_GRID {
        return Sides { grid: None, pane: area, below: None, is_framed: false };
    }
    let is_framed = area.width >= FRAMED_FROM;
    let has_lists_below = is_framed && area.height >= HIGH_ENOUGH_FOR_LISTS_BELOW;
    let below = if has_lists_below { LISTS_BELOW + 1 } else { 0 };
    let height = if has_lists_below { (area.height - below).min(HIGHEST_PANE) } else { area.height };
    let [upper, lower] = stacked(area, [height, area.height]);
    let left = if is_framed { wanted } else { (area.width - PANE - 3).min(NARROW_GRID) };
    let gap = if is_framed { 2 } else { 3 };
    let right = Area::new(upper.x + left + gap, upper.y, upper.width - left - gap, upper.height);
    Sides {
        grid: Some(Area { width: left, ..upper }),
        pane: right,
        below: has_lists_below.then_some(Area::new(lower.x, lower.y + 1, lower.width, lower.height - 1)),
        is_framed,
    }
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let before = canvas.legible_on(Some(canvas.palette.base));
    screen.review.lists.borrow_mut().clear();
    let review = screen.shown_review();
    let life = Life::of(&screen.data.weeks);
    let whole = life.map_or(YearGrid::within(i32::MAX, 28).map_or(0, YearGrid::width), |life| {
        LifeGrid::within(life.years, i32::MAX, i32::MAX).map_or(0, LifeGrid::columns)
    });
    let sides = sides(area, whole.max(87).min(area.width - PANE - 6));
    let spot = sides.grid.and_then(|grid| match life {
        Some(life) => paint_life(canvas, grid, screen, life),
        None => paint_year(canvas, grid, screen),
    });
    if spot.is_none() {
        screen.review.steps.set(Steps::ByWeek);
    }
    let inside = paint_edge(canvas, &sides, spot);
    paint_pane(canvas, inside, screen, &review, sides.below.is_none());
    if let Some(below) = sides.below.filter(|_| screen.is_written_week(review.week)) {
        paint_lists(canvas, below, screen, &review);
    }
    canvas.legible_on(before);
}

fn paint_edge(canvas: &mut Canvas<'_, '_>, sides: &Sides, spot: Option<(i32, i32)>) -> Area {
    let palette = canvas.palette;
    let faint = Ink::new(palette.faint);
    let pane = sides.pane;
    let Some(grid) = sides.grid else { return Area { width: pane.width - 2, ..pane } };
    let edge = if sides.is_framed { pane.x } else { pane.x - 2 };
    if sides.is_framed {
        let line = "─".repeat((pane.width - 2).max(0) as usize);
        canvas.text(pane.x, pane.y, &format!("╭{line}╮"), faint);
        canvas.text(pane.x, pane.bottom() - 1, &format!("╰{line}╯"), faint);
        for y in pane.y + 1..pane.bottom() - 1 {
            canvas.text(pane.x, y, "│", faint);
            canvas.text(pane.right() - 1, y, "│", faint);
        }
    } else {
        for y in grid.y..grid.bottom() {
            canvas.text(edge, y, "│", faint);
        }
    }
    if let Some((x, y)) = spot {
        let calm = Ink::new(palette.base.mix(palette.bright, 0.55));
        canvas.text(x, y, &"─".repeat((edge - x).max(0) as usize), calm);
        canvas.text(edge, y, "┤", Ink::new(palette.bright));
    }
    if sides.is_framed { pane.inset(3, 1) } else { Area { width: pane.width - 1, ..pane } }
}

fn tone_of_goals(palette: Palette, share: f32) -> Rgb {
    palette.base.mix(palette.good, 0.28 + 0.62 * share)
}

fn tone_of_life(palette: Palette, is_lived: bool, is_odd: bool) -> Rgb {
    match (is_lived, palette.is_dark()) {
        (true, true) => palette.base.mix(palette.accent, if is_odd { 0.30 } else { 0.42 }),
        (true, false) => palette.base.mix(palette.accent, if is_odd { 0.26 } else { 0.38 }),
        (false, _) => palette.base.mix(palette.text, if is_odd { 0.06 } else { 0.12 }),
    }
}

type Written = BTreeMap<WeekOfLife, (Date, f32)>;

fn written_in(screen: &Screen, life: Life) -> Written {
    let weeks = &screen.data.weeks;
    let share = |week: Date| weeks.share_on_goals(week).unwrap_or_default();
    weeks.written().map(|week| (life.cell_of(week), (week, share(week)))).collect()
}

fn paint_life(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, life: Life) -> Option<(i32, i32)> {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let has_legend = area.height >= 14;
    let room = area.height - 2 - if has_legend { 2 } else { 0 };
    let grid = LifeGrid::within(life.years, area.width, area.height - 2)
        .filter(|grid| grid.is_whole)
        .or_else(|| LifeGrid::within(life.years, area.width, room))?;
    screen.review.steps.set(Steps::DownTheYears);
    let now = screen.data.review.week;
    let lived = amount_text((life.number_of(now) - 1).into());
    let measure = format!("a measure of {} years", life.years);
    let width = grid.columns().max(40).min(area.width);
    let start = canvas.right(area.x + width, area.y, &format!("{lived} lived"), muted);
    let title = "Your life in weeks";
    let end =
        canvas.text(area.x, area.y, &canvas.fit(title, start - area.x - 1), Ink::new(palette.text).bold());
    if end + 3 + canvas.width_of(&measure) < start {
        canvas.text(end + 2, area.y, &measure, muted);
    }
    for year in (0..life.years).step_by(10) {
        let x = area.x + grid.column_of(year);
        let label = if year == 0 && grid.is_whole { "age 0".to_owned() } else { year.to_string() };
        if x + canvas.width_of(&label) <= area.x + width {
            canvas.text(x, area.y + 1, &label, muted);
        }
    }
    let top = area.y + 2;
    let written = written_in(screen, life);
    let (at, shown) = (life.cell_of(now), life.cell_of(screen.shown_week()));
    if grid.is_whole {
        paint_whole_life(canvas, Area { y: top, ..area }, grid, &written, (at, shown));
    } else {
        paint_small_life(canvas, Area { y: top, ..area }, grid, &written, (at, shown));
    }
    mark_weeks(screen, Area { y: top, ..area }, grid, life, &written, at);
    let below = top + grid.rows() + 1;
    if has_legend && !grid.is_whole && below < area.bottom() {
        let x = canvas.text(area.x, below, "■", Ink::new(palette.bright));
        let x = canvas.text(x + 1, below, "this week", muted) + 3;
        canvas.text(x, below, "⣿", Ink::new(palette.good));
        canvas.text(x + 2, below, "greener: more on goals", muted);
        if below + 1 < area.bottom() {
            canvas.text(area.x, below + 1, &canvas.fit(&capital(&measure), area.width), muted);
        }
    }
    Some((area.x + grid.column_of(shown.year) + 1, top + grid.row_of(shown.week)))
}

fn capital(text: &str) -> String {
    life_core::money::capitalized(text)
}

fn paint_whole_life(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    grid: LifeGrid,
    written: &Written,
    (now, shown): (WeekOfLife, WeekOfLife),
) {
    let palette = canvas.palette;
    let mut mosaic = Mosaic::new(grid.columns(), grid.rows(), palette.base);
    for year in 0..grid.years {
        for week in 0..WEEKS_A_YEAR {
            let at = WeekOfLife { year, week };
            let color = match written.get(&at) {
                _ if at == now => palette.bright,
                _ if at == shown => palette.accent,
                Some((_, share)) => tone_of_goals(palette, *share),
                None => tone_of_life(palette, at < now, (year + week) % 2 == 1),
            };
            mosaic.fill((grid.column_of(year), 1), (week, week + 1), color);
        }
    }
    mosaic.paint(canvas, Area::new(area.x, area.y, grid.columns(), grid.rows()), 0);
}

fn weeks_inside(grid: LifeGrid, column: i32, row: i32) -> impl Iterator<Item = WeekOfLife> {
    let years = (0..grid.years).filter(move |year| grid.column_of(*year) == column);
    years.flat_map(move |year| {
        let first = row * grid.weeks_in_a_row;
        (first..(first + grid.weeks_in_a_row).min(WEEKS_A_YEAR)).map(move |week| WeekOfLife { year, week })
    })
}

fn paint_small_life(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    grid: LifeGrid,
    written: &Written,
    (now, shown): (WeekOfLife, WeekOfLife),
) {
    let palette = canvas.palette;
    let on = |ink: Rgb, share: f32| palette.base.mix(ink, share);
    for row in 0..grid.rows() {
        for column in 0..grid.columns() {
            let inside: Vec<WeekOfLife> = weeks_inside(grid, column, row).collect();
            let shares = inside.iter().filter_map(|week| written.get(week)).map(|(_, share)| *share);
            let best = shares.reduce(f32::max);
            let is_lived = inside.first().is_some_and(|week| *week < now);
            let paper = match best {
                Some(share) => on(palette.good, 0.12 + 0.24 * share),
                None if is_lived => on(palette.accent, 0.24),
                None => on(palette.text, 0.06),
            };
            let (character, ink) = match best {
                _ if inside.contains(&now) => ('■', palette.bright),
                _ if inside.contains(&shown) => ('■', palette.accent),
                Some(share) => ('⣿', on(palette.good, 0.5 + 0.5 * share)),
                None if is_lived => ('⣿', on(palette.accent, 0.75)),
                None => ('⣿', on(palette.text, 0.26)),
            };
            canvas.cell(area.x + column, area.y + row, character, ink, paper);
        }
    }
}

fn mark_weeks(screen: &Screen, area: Area, grid: LifeGrid, life: Life, written: &Written, now: WeekOfLife) {
    for row in 0..grid.rows() {
        for year in (0..=now.year).step_by(grid.years_in_a_cell as usize) {
            let column = grid.column_of(year);
            let inside: Vec<WeekOfLife> =
                weeks_inside(grid, column, row).filter(|week| *week <= now).collect();
            let latest_written = || inside.iter().rev().find(|week| written.contains_key(week));
            let week = match inside.first() {
                _ if inside.contains(&now) => screen.data.review.week,
                Some(first) => {
                    let chosen = *latest_written().unwrap_or(first);
                    written.get(&chosen).map_or_else(|| life.week_at(chosen), |(week, _)| *week)
                }
                None => continue,
            };
            screen.mark_row(Area::new(area.x + column, area.y + row, 1, 1), RowId::Review(week));
        }
    }
}

fn paint_year(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) -> Option<(i32, i32)> {
    const ROWS_FOR_THE_BUTTON: i32 = 2;
    let palette = canvas.palette;
    let grid = YearGrid::within(area.width, area.height - 2 - ROWS_FOR_THE_BUTTON)?;
    screen.review.steps.set(Steps::AlongTheYear);
    let (now, shown) = (screen.data.review.week, screen.shown_week());
    let year = year_of(shown);
    let muted = Ink::new(palette.muted);
    let title = format!("The weeks of {year}");
    let end = canvas.text(area.x, area.y, &title, Ink::new(palette.text).bold());
    let right = area.x + grid.width() - grid.step.0;
    let legend = ["greener: more time on goals", "greener: more on goals"];
    if let Some(legend) = legend.into_iter().find(|legend| end + 2 + canvas.width_of(legend) <= right) {
        canvas.right(right, area.y, legend, muted);
    }
    let top = area.y + 2;
    let weeks = weeks_of_year(year);
    let mut spot = None;
    let mut named = None;
    for (index, week) in weeks.iter().enumerate() {
        let (x, y) = grid.place_of(index as i32);
        let square = Area::new(area.x + x, top + y, grid.square.0, grid.square.1);
        let month = week.saturating_add(jiff::Span::new().days(3)).strftime("%b").to_string();
        if grid.has_names && named.as_ref() != Some(&month) {
            canvas.text(square.x, square.y - 1, &month, muted);
        }
        named = Some(month);
        let color = match () {
            () if *week == now => palette.bright,
            () if *week == shown => palette.accent,
            () if *week > now => palette.base.mix(palette.text, 0.06),
            () if screen.data.weeks.is_written(*week) => {
                tone_of_goals(palette, screen.data.weeks.share_on_goals(*week).unwrap_or_default())
            }
            () => palette.base.mix(palette.text, 0.13),
        };
        canvas.fill(square, color);
        if *week == now && square.width >= 5 {
            let before = canvas.legible_on(Some(color));
            canvas.centered(square, square.y + square.height / 2, "now", Ink::new(palette.on(color)).bold());
            canvas.legible_on(before);
        }
        if *week <= now {
            screen.mark_row(square, RowId::Review(*week));
        }
        if *week == shown {
            spot = Some((square.right(), square.y + square.height / 2));
        }
    }
    let y = (top + grid.height() + 1).min(area.bottom() - 1);
    paint_birth_date_button(canvas, Area::new(area.x, y, area.width, 1), screen);
    spot
}

fn paint_birth_date_button(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen) {
    let palette = canvas.palette;
    let paper = palette.base.mix(palette.text, 0.24);
    let button = Area { width: 14, ..line };
    canvas.fill(button, paper);
    let before = canvas.legible_on(Some(paper));
    canvas.text(line.x + 1, line.y, "b", Ink::new(palette.accent).bold());
    canvas.text(line.x + 3, line.y, "birth date", Ink::new(palette.bright));
    canvas.legible_on(before);
    screen.mark(button, Hit::OnReview(OnReview::BirthDate));
    let words = ["shows this week among all the weeks of your life", "shows all your weeks"];
    let x = button.right() + 2;
    if let Some(words) = words.into_iter().find(|words| x + canvas.width_of(words) <= line.right()) {
        canvas.text(x, line.y, words, Ink::new(palette.muted));
    }
}

fn paint_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, items: &[Item<'_>]) {
    screen.review.lists.borrow_mut().push(ListPlace::of(area, screen));
    list::paint(canvas, area, screen, items);
}

fn paint_pane(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, review: &Review, has_lists: bool) {
    let mut items = vec![title_item(screen, review)];
    if !screen.is_written_week(review.week) {
        items.push(Item::Gap);
        let is_ahead = review.week > screen.data.review.week;
        let text = if is_ahead { "This week is still ahead" } else { "Nothing was written that week" };
        items.push(plain_item(text.to_owned(), Paper::Muted));
        paint_list(canvas, area, screen, &items);
        return;
    }
    let effort = effort_items(canvas, area.width, review);
    let mut questions = question_items(canvas, area.width, screen, review);
    if !has_lists {
        questions.pop();
    }
    let below = if has_lists { ROWS_LEFT_FOR_THE_SUMMARY } else { 0 };
    let taken = list::height(&items) + list::height(&effort) + list::height(&questions) + below;
    let gaps_and_names = 3;
    let rows = (area.height - taken - gaps_and_names).min(MOST_ROWS_OF_COLUMNS);
    if rows >= LEAST_ROWS_OF_COLUMNS && !review.effort.is_empty() {
        items.push(Item::Gap);
        items.push(Item::block(rows + 1, |canvas, area| paint_columns(canvas, area, &review.effort)));
        items.push(Item::Gap);
    } else if review.effort.is_empty() && rows > 0 {
        items.push(Item::Gap);
    }
    items.extend(effort);
    items.push(Item::Gap);
    items.extend(questions);
    if has_lists {
        items.extend(summary_items(screen, review));
        items.push(Item::Gap);
        items.extend(goal_items(screen, review));
        items.push(Item::Gap);
        items.extend(habit_items(screen, review));
        if !review.finished.is_empty() {
            items.push(Item::Gap);
            items.push(Item::Heading("Finished".to_owned()));
            items.extend(review.finished.iter().map(|title| {
                link_item(title.clone(), String::new(), Paper::Good, visit(Page::Library), screen)
            }));
        }
    }
    paint_list(canvas, area, screen, &items);
}

#[derive(Clone, Copy)]
enum Paper {
    Text,
    Muted,
    Good,
    Warn,
}

impl Paper {
    fn ink(self, palette: Palette) -> Ink {
        Ink::new(match self {
            Self::Text => palette.text,
            Self::Muted => palette.muted,
            Self::Good => palette.good,
            Self::Warn => palette.warn,
        })
    }
}

fn plain_item(text: String, ink: Paper) -> Item<'static> {
    Item::block(1, move |canvas, line| {
        canvas.text(line.x, line.y, &canvas.fit(&text, line.width), ink.ink(canvas.palette));
    })
}

fn link_item<'a>(left: String, right: String, ink: Paper, hit: Hit, screen: &'a Screen) -> Item<'a> {
    Item::block(1, move |canvas, line| {
        let palette = canvas.palette;
        let right = canvas.fit(&right, line.width * 2 / 3);
        let is_alone = right.is_empty();
        let end = if is_alone {
            line.right()
        } else {
            canvas.right(line.right(), line.y, &right, ink.ink(palette)) - 2
        };
        let own = if is_alone { ink.ink(palette) } else { Ink::new(palette.text) };
        canvas.text(line.x, line.y, &canvas.fit(&left, end - line.x), own);
        screen.mark(line, hit.clone());
    })
}

fn title_item<'a>(screen: &'a Screen, review: &'a Review) -> Item<'a> {
    let is_one_month = review.week.month() == review.last_day.month();
    let first = review.week.strftime(if is_one_month { "%-d" } else { "%-d %B" }).to_string();
    let last = review.last_day.strftime("%-d %B").to_string();
    let title = format!("{first} to {last}");
    let year = if review.last_day.year() == screen.data.today.day.year() {
        String::new()
    } else {
        review.last_day.strftime(" %Y").to_string()
    };
    let number = match Life::of(&screen.data.weeks) {
        Some(life) => format!("week {}", amount_text(life.number_of(review.week).into())),
        None => format!("week {}", review.week.iso_week_date().week()),
    };
    Item::block(1, move |canvas, line| {
        let palette = canvas.palette;
        let title = format!("{title}{year}");
        let end =
            canvas.text(line.x, line.y, &canvas.fit(&title, line.width), Ink::new(palette.bright).bold());
        if end + 1 + canvas.width_of(&number) <= line.right() {
            canvas.right(line.right(), line.y, &number, Ink::new(palette.muted));
        }
    })
}

fn short(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (hours @ 1.., minutes @ 1..) => format!("{hours} h {minutes:02}"),
        _ => length_text(minutes),
    }
}

fn effort_told(effort: &Effort) -> (String, &'static str, String) {
    let (goals, rest) = (effort.total_on_goals(), effort.total_rest());
    match effort.counted_in {
        CountedIn::Minutes => (short(goals), "on goals", short(rest)),
        CountedIn::Tasks => (counted(goals as usize, "task"), "for goals", rest.to_string()),
    }
}

fn without_told(effort: &Effort, has_goals: bool) -> Option<String> {
    let what = match effort.counted_in {
        CountedIn::Minutes => "time",
        CountedIn::Tasks => "finished task",
    };
    match &effort.goals_without[..] {
        [] if has_goals => Some(format!("Every goal had {}", if what == "time" { "time" } else { "a task" })),
        [] => None,
        [one] => Some(format!("No {what} for {one}")),
        [first @ .., last] => Some(format!("No {what} for {} and {last}", first.join(", "))),
    }
}

fn effort_items<'a>(canvas: &Canvas<'_, '_>, width: i32, review: &'a Review) -> Vec<Item<'a>> {
    let effort = &review.effort;
    if effort.is_empty() {
        let text = "Time from Focus will be here, on goals and the rest";
        return wrapped(canvas, text, width).into_iter().map(|line| plain_item(line, Paper::Muted)).collect();
    }
    let mut items = Vec::new();
    items.push(Item::block(1, move |canvas, line| {
        let palette = canvas.palette;
        let (goals, words, rest) = effort_told(effort);
        let x = canvas.text(line.x, line.y, &goals, Ink::new(palette.good).bold());
        let x = canvas.text(x + 1, line.y, words, Ink::new(palette.text));
        let told = ["the rest", "rest"].map(|words| format!("{rest} {words}"));
        if let Some(rest) = told.iter().find(|told| x + 1 + canvas.width_of(told) <= line.right()) {
            canvas.right(line.right(), line.y, rest, Ink::new(palette.muted));
        }
    }));
    items.push(Item::block(1, move |canvas, line| {
        let palette = canvas.palette;
        let (goals, rest) = (effort.total_on_goals() as f32, effort.total_rest() as f32);
        let part = ((line.width as f32 * goals / (goals + rest)).round() as i32)
            .clamp(i32::from(goals > 0.0), line.width - i32::from(rest > 0.0));
        let x = canvas.text(line.x, line.y, &"▀".repeat(part as usize), Ink::new(palette.good));
        canvas.text(x, line.y, &"▀".repeat((line.width - part) as usize), Ink::new(tone_of_rest(palette)));
    }));
    if effort.counted_in == CountedIn::Tasks {
        items.push(plain_item("Tasks done, no focus time".to_owned(), Paper::Muted));
    }
    let without = without_told(effort, !review.goals.is_empty()).unwrap_or_default();
    items.extend(wrapped(canvas, &without, width).into_iter().map(|line| plain_item(line, Paper::Text)));
    items
}

fn tone_of_rest(palette: Palette) -> Rgb {
    palette.base.mix(palette.text, 0.34)
}

fn paint_columns(canvas: &mut Canvas<'_, '_>, area: Area, effort: &Effort) {
    const WIDEST: i32 = 14;
    let palette = canvas.palette;
    let rows = area.height - 1;
    let step = (area.width / DAYS).min(WIDEST);
    let start = area.x + (area.width - step * DAYS + 1) / 2;
    let most = effort.on_goals.iter().zip(&effort.rest).map(|(goals, rest)| goals + rest).max();
    let most = most.unwrap_or_default().max(1);
    let full = (rows * EIGHTHS) as u32;
    let eighths = |amount: u32| ((amount * full).div_ceil(most)).min(full) as i32;
    for (index, name) in ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"].iter().enumerate() {
        let x = start + index as i32 * step;
        let (goals, all) = (effort.on_goals[index], effort.on_goals[index] + effort.rest[index]);
        let (goals, all) = (eighths(goals), eighths(all));
        for row in 0..rows {
            let inside = |height: i32| (height - row * EIGHTHS).clamp(0, EIGHTHS);
            let y = area.y + rows - 1 - row;
            let (low, high) = (inside(goals), inside(all));
            let (cut, ink, paper) = match (low, high) {
                (0, high) => (high, tone_of_rest(palette), palette.base),
                (low, high) if high - low >= EIGHTHS - high => (low, palette.good, tone_of_rest(palette)),
                (low, _) => (low, palette.good, palette.base),
            };
            for column in x..x + step - 1 {
                canvas.cell(column, y, eighth_block(cut), ink, paper);
            }
        }
        canvas.text(x, area.y + rows, &canvas.fit(name, step - 1), Ink::new(palette.muted));
    }
}

fn eighth_block(eighths: i32) -> char {
    [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'][eighths.clamp(0, EIGHTHS) as usize]
}

fn question_items<'a>(
    canvas: &Canvas<'_, '_>,
    width: i32,
    screen: &'a Screen,
    review: &'a Review,
) -> Vec<Item<'a>> {
    let mut items: Vec<Item<'a>> = Vec::new();
    let chosen = screen.question(review);
    for (index, (question, answer)) in QUESTIONS.into_iter().zip(Screen::answers_of(review)).enumerate() {
        let is_chosen = chosen == Some(index);
        let lines = answer.map(|answer| wrapped(canvas, answer, width));
        let plans = index == 2 && screen.answer_to_plan().is_some();
        let height = 1 + lines.as_ref().map_or(1, |lines| lines.len() as i32) + i32::from(plans);
        items.push(Item::block(height, move |canvas, area| {
            let palette = canvas.palette;
            let around = Area::new(area.x - 1, area.y, area.width + 2, area.height);
            let before = canvas.legible_on(Some(if is_chosen { palette.selection } else { palette.base }));
            if is_chosen {
                canvas.fill(around, palette.selection);
                for y in around.y..around.bottom() {
                    canvas.text(around.x, y, "▏", Ink::new(palette.accent));
                }
            }
            let ink = Ink::new(palette.accent);
            canvas.text(area.x, area.y, question, if is_chosen { ink.bold() } else { ink });
            match &lines {
                Some(lines) => {
                    for (line, y) in lines.iter().zip(area.y + 1..) {
                        canvas.text(area.x, y, line, Ink::new(palette.bright));
                    }
                }
                None if is_chosen => {
                    canvas.hint(area.x, area.y + 1, "Space: write a line", Ink::new(palette.muted).italic());
                }
                None => {
                    canvas.text(area.x, area.y + 1, "write a line", Ink::new(palette.muted).italic());
                }
            }
            if plans {
                canvas.text(area.x, area.bottom() - 1, "o: make it a task", Ink::new(palette.muted));
                let button = Area::new(area.x, area.bottom() - 1, 17, 1);
                screen.mark(button, Hit::OnReview(OnReview::MakeTask));
            }
            canvas.legible_on(before);
            screen.mark(around, Hit::OnReview(OnReview::Question(index)));
        }));
        items.push(Item::Gap);
    }
    items
}

fn visit(page: Page) -> Hit {
    Hit::OnReview(OnReview::Visit(page, None))
}

fn statistics_of(review: &Review) -> Hit {
    Hit::Statistics(Period::Week, review.week)
}

fn money_told(review: &Review) -> String {
    let (income, spent) = (amount_text(review.income), amount_text(review.spent));
    let currency = &review.currency;
    match (review.income.is_zero(), review.spent.is_zero()) {
        (true, true) => "nothing written".to_owned(),
        (true, false) => format!("{spent} {currency} out"),
        (false, true) => format!("{income} {currency} in"),
        (false, false) => format!("{income} in, {spent} {currency} out"),
    }
}

fn summary_items<'a>(screen: &'a Screen, review: &Review) -> Vec<Item<'a>> {
    let mut items = Vec::new();
    let mut row = |left: &str, right: String, ink: Paper, hit: Hit| {
        items.push(link_item(left.to_owned(), right, ink, hit, screen));
    };
    if !review.goals.is_empty() {
        let moved = review.goals_moved();
        let ink = if moved > 0 { Paper::Good } else { Paper::Warn };
        row("Goals", format!("{moved} of {} moved", review.goals.len()), ink, visit(Page::Goals));
    }
    let (done, total) = review.tasks_done_and_total();
    row("Tasks", format!("{done} of {total}"), Paper::Text, statistics_of(review));
    if !review.habits.is_empty() {
        let done: usize = review.habits.iter().map(|habit| habit.done).sum();
        let asked: f64 = review.habits.iter().map(|habit| habit.per_week).sum();
        row("Habits", format!("{done} of {asked:.0}"), Paper::Text, statistics_of(review));
    }
    if let Some(change) = review.weight_change {
        row("Weight", weight_told(screen, change), Paper::Text, visit(Page::Health));
    }
    row("Money", money_told(review), Paper::Text, visit(Page::Money));
    items
}

fn weight_told(screen: &Screen, change: f64) -> String {
    let unit = screen.measure("weight").map(|weight| weight.unit.clone()).unwrap_or_default();
    format!("{} {unit}", signed(change)).trim_end().to_owned()
}

fn goal_items<'a>(screen: &'a Screen, review: &Review) -> Vec<Item<'a>> {
    let rows = review.goals.iter().map(|goal| {
        let change = goal.after - goal.before;
        let text = if change == 0.0 {
            "no change".to_owned()
        } else {
            format!("{} to {}", signed(change), value_text(goal.after, &goal.unit))
        };
        (goal.title.clone(), text, goal.is_progress, RowId::Goal(goal.reference.clone()))
    });
    titled(screen, "Goals", rows.collect(), "Your goals will be here")
}

fn habit_items<'a>(screen: &'a Screen, review: &Review) -> Vec<Item<'a>> {
    let rows = review.habits.iter().map(|habit| {
        let is_kept = habit.done as f64 >= habit.per_week;
        let text = format!("{} of {}", habit.done, habit.per_week);
        (habit.title.clone(), text, is_kept, RowId::Habit(habit.reference.clone()))
    });
    titled(screen, "Habits", rows.collect(), "Your habits will be here")
}

fn titled<'a>(
    screen: &'a Screen,
    title: &str,
    rows: Vec<(String, String, bool, RowId)>,
    empty: &str,
) -> Vec<Item<'a>> {
    let mut items = vec![Item::Heading(title.to_owned())];
    if rows.is_empty() {
        items.push(plain_item(empty.to_owned(), Paper::Muted));
    }
    items.extend(rows.into_iter().map(|(left, right, is_good, id)| {
        let ink = if is_good { Paper::Good } else { Paper::Warn };
        link_item(left, right, ink, Hit::OnReview(OnReview::Visit(Page::Goals, Some(id))), screen)
    }));
    items
}

fn focus_told(review: &Review) -> String {
    format!("{} in {}", short(review.focus.minutes), counted(review.focus.rounds as usize, "round"))
}

fn paint_lists(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, review: &Review) {
    const BETWEEN: i32 = 8;
    let width = (area.width - 2 * BETWEEN) / 3;
    let place = |index: i32| Area::new(area.x + index * (width + BETWEEN), area.y, width, area.height);
    paint_list(canvas, place(0), screen, &goal_items(screen, review));
    paint_list(canvas, place(1), screen, &habit_items(screen, review));
    let mut also = vec![Item::Heading("Also".to_owned())];
    let mut row = |left: &str, right: String, ink: Paper, hit: Hit| {
        also.push(link_item(left.to_owned(), right, ink, hit, screen));
    };
    let (done, total) = review.tasks_done_and_total();
    row("Tasks done", format!("{done} of {total}"), Paper::Text, statistics_of(review));
    if review.focus.minutes > 0 {
        row("Focus", focus_told(review), Paper::Text, statistics_of(review));
    }
    if let Some(change) = review.weight_change {
        row("Weight", weight_told(screen, change), Paper::Text, visit(Page::Health));
    }
    row("Money", money_told(review), Paper::Text, visit(Page::Money));
    if !review.finished.is_empty() {
        row("Finished", review.finished.join(", "), Paper::Good, visit(Page::Library));
    }
    paint_list(canvas, place(2), screen, &also);
}
