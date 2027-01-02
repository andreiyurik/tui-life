use super::goals::sign_of;
use super::stacked;
use crate::canvas::{Area, Canvas, Ink, Mosaic};
use crate::details::wrap;
use crate::keys::Act;
use crate::list::{self, Item, ListPlace};
use crate::mountains::OnBigGoal;
use crate::page::Page;
use crate::range::hue_of;
use crate::screen::{Hit, RowId, Screen, counted};
use crate::theme::{Palette, Rgb};
use crate::weeks::{
    Life, LifeGrid, MOST_STILL_ASKED, OnReview, Steps, WEEKS_A_YEAR, WeekOfLife, YearGrid, weeks_of_year,
    year_of,
};
use jiff::civil::Date;
use life_core::big_goal::BigGoal;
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
const HEADER_OF_A_LIFE: i32 = 2;
const WIDEST_PANE: i32 = 76;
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

impl Sides {
    fn of(area: Area, screen: &Screen) -> Self {
        if area.width < TWO_PARTS_FROM || area.height < LEAST_HEIGHT_OF_A_GRID {
            return Self { grid: None, pane: area, below: None, is_framed: false };
        }
        let is_framed = area.width >= FRAMED_FROM;
        let has_lists_below = is_framed && area.height >= HIGH_ENOUGH_FOR_LISTS_BELOW;
        let below = if has_lists_below { LISTS_BELOW + 1 } else { 0 };
        let wanted = |height: i32| wanted_grid(screen, area.width - PANE - 6, height - HEADER_OF_A_LIFE);
        let highest = match wanted(area.height - below) {
            (_, rows) if rows > HIGHEST_PANE => rows + HEADER_OF_A_LIFE + 2,
            _ => HIGHEST_PANE,
        };
        let height = if has_lists_below { (area.height - below).min(highest) } else { area.height };
        let [upper, lower] = stacked(area, [height, area.height]);
        let (columns, _) = wanted(height);
        let left = if is_framed {
            columns.max(NARROW_GRID).min(area.width - PANE - 6)
        } else {
            (area.width - PANE - 3).min(NARROW_GRID)
        };
        let gap = if is_framed { 2 } else { 3 };
        let width = (upper.width - left - gap).min(WIDEST_PANE);
        Self {
            grid: Some(Area { width: left, ..upper }),
            pane: Area { x: upper.right() - width, width, ..upper },
            below: has_lists_below.then_some(Area::new(lower.x, lower.y + 1, lower.width, lower.height - 1)),
            is_framed,
        }
    }

    fn inside(&self) -> Area {
        let pane = self.pane;
        match self.grid {
            None => Area { width: pane.width - 2, ..pane },
            Some(_) if self.is_framed => pane.inset(3, 1),
            Some(_) => Area { width: pane.width - 1, ..pane },
        }
    }
}

fn wanted_grid(screen: &Screen, width: i32, height: i32) -> (i32, i32) {
    match Life::of(&screen.data.weeks) {
        Some(life) => {
            let grid = LifeGrid::within(life.years, width, height).filter(|grid| grid.is_whole);
            grid.map_or((width.min(87), 0), |grid| (grid.columns(), grid.rows()))
        }
        None => (YearGrid::within(i32::MAX, height).map_or(0, YearGrid::width).max(87), 0),
    }
}

struct Spot {
    x: i32,
    y: i32,
    covered: Vec<(i32, i32)>,
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let before = canvas.legible_on(Some(canvas.palette.base));
    screen.review.lists.borrow_mut().clear();
    let review = screen.shown_review();
    let sides = Sides::of(area, screen);
    let spot = sides.grid.and_then(|grid| match Life::of(&screen.data.weeks) {
        Some(life) => paint_life(canvas, grid, screen, life),
        None => paint_year(canvas, grid, screen),
    });
    if spot.is_none() {
        screen.review.steps.set(Steps::ByWeek);
    }
    paint_edge(canvas, &sides, spot);
    paint_pane(canvas, &sides, screen, &review);
    if let Some(below) = sides.below.filter(|_| screen.is_written_week(review.week)) {
        paint_lists(canvas, below, screen, &review);
    }
    canvas.legible_on(before);
}

fn paint_edge(canvas: &mut Canvas<'_, '_>, sides: &Sides, spot: Option<Spot>) {
    let palette = canvas.palette;
    let faint = Ink::new(palette.faint);
    let pane = sides.pane;
    let Some(grid) = sides.grid else { return };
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
    if let Some(Spot { x, y, covered }) = spot {
        let line = Ink::new(tone_of_shown(palette));
        let is_free = |x: &i32| !covered.iter().any(|(from, to)| (*from..*to).contains(x));
        for x in (x..edge).filter(is_free) {
            canvas.text(x, y, "─", line);
        }
        canvas.text(edge, y, "┤", line);
    }
}

fn tone_of_shown(palette: Palette) -> Rgb {
    palette.warn
}

fn tone_of_records(palette: Palette) -> Rgb {
    palette.base.mix(palette.text, 0.36)
}

fn tone_of_goals(palette: Palette, share: f32) -> Rgb {
    if share > 0.0 { palette.base.mix(palette.good, 0.30 + 0.62 * share) } else { tone_of_records(palette) }
}

struct Legend {
    parts: Vec<(Vec<Rgb>, &'static str)>,
}

impl Legend {
    fn of(palette: Palette, has_a_life: bool) -> Self {
        let mut parts = vec![
            (vec![tone_of_goals(palette, 0.1), tone_of_goals(palette, 1.0)], "time on goals"),
            (vec![tone_of_records(palette)], "other"),
        ];
        if has_a_life {
            parts.push((vec![tone_of_life(palette, true, false)], "lived"));
        }
        parts.push((vec![palette.bright], "now"));
        Self { parts }
    }

    fn width(&self, canvas: &Canvas<'_, '_>) -> i32 {
        let part = |(colors, words): &(Vec<Rgb>, &str)| colors.len() as i32 + 3 + canvas.width_of(words);
        self.parts.iter().map(part).sum::<i32>() - 2
    }

    fn paint(&self, canvas: &mut Canvas<'_, '_>, mut x: i32, y: i32) {
        for (colors, words) in &self.parts {
            for color in colors {
                canvas.cell(x, y, '■', *color, canvas.palette.base);
                x += 1;
            }
            x = canvas.text(x + 1, y, words, Ink::new(canvas.palette.muted)) + 2;
        }
    }
}

fn tone_of_life(palette: Palette, is_lived: bool, is_odd: bool) -> Rgb {
    match (is_lived, palette.is_dark()) {
        (true, true) => palette.base.mix(palette.accent, if is_odd { 0.30 } else { 0.42 }),
        (true, false) => palette.base.mix(palette.accent, if is_odd { 0.26 } else { 0.38 }),
        (false, _) => palette.base.mix(palette.text, if is_odd { 0.06 } else { 0.12 }),
    }
}

fn share_of(screen: &Screen, week: Date) -> f32 {
    let weeks = &screen.data.weeks;
    weeks.minutes_on_goals(week) as f32 / weeks.most_minutes_on_goals().max(1) as f32
}

type Written = BTreeMap<WeekOfLife, (Date, f32)>;

fn written_in(screen: &Screen, life: Life) -> Written {
    let weeks = &screen.data.weeks;
    let share = |week: Date| share_of(screen, week);
    weeks.written().map(|week| (life.cell_of(week), (week, share(week)))).collect()
}

fn paint_life(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, life: Life) -> Option<Spot> {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let has_legend = area.height >= 14;
    let room = area.height - HEADER_OF_A_LIFE - if has_legend { 2 } else { 0 };
    let grid = LifeGrid::within(life.years, area.width, area.height - HEADER_OF_A_LIFE)
        .filter(|grid| grid.is_whole)
        .or_else(|| LifeGrid::within(life.years, area.width, room))?;
    screen.review.steps.set(Steps::DownTheYears);
    let now = screen.data.weeks.running;
    let measure = format!("a measure of {} years", life.years);
    let width = grid.columns().max(40).min(area.width);
    let title = "Your life in weeks";
    let end = canvas.text(area.x, area.y, &canvas.fit(title, width), Ink::new(palette.text).bold());
    let measured_to = (area.x + width).max(end + 2 + canvas.width_of(&measure));
    if measured_to <= area.right() {
        canvas.right(measured_to, area.y, &measure, muted);
    }
    let legend = Legend::of(palette, true);
    let is_beside =
        grid.is_whole && end + canvas.width_of(&measure) + legend.width(canvas) + 4 <= area.x + width;
    if is_beside {
        legend.paint(canvas, end + 2, area.y);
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
    if !is_beside && below < area.bottom() {
        legend.paint(canvas, area.x, below);
    }
    Some(Spot {
        x: area.x + grid.column_of(shown.year) + grid.scale,
        y: top + grid.row_of(shown.week),
        covered: Vec::new(),
    })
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
                _ if at == shown => tone_of_shown(palette),
                Some((_, share)) => tone_of_goals(palette, *share),
                None => tone_of_life(palette, at < now, (year + week) % 2 == 1),
            };
            let halves = (week * grid.scale, (week + 1) * grid.scale);
            mosaic.fill((grid.column_of(year), grid.scale), halves, color);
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
                Some(share) => tone_of_goals(palette, share).mix(palette.base, 0.6),
                None if is_lived => on(palette.accent, 0.24),
                None => on(palette.text, 0.06),
            };
            let (character, ink) = match best {
                _ if inside.contains(&now) => ('■', palette.bright),
                _ if inside.contains(&shown) => ('■', tone_of_shown(palette)),
                Some(share) => ('⣿', tone_of_goals(palette, share)),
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
                _ if inside.contains(&now) => screen.data.weeks.running,
                Some(first) => {
                    let chosen = *latest_written().unwrap_or(first);
                    written.get(&chosen).map_or_else(|| life.week_at(chosen), |(week, _)| *week)
                }
                None => continue,
            };
            screen.mark_row(Area::new(area.x + column, area.y + row, grid.scale, 1), RowId::Review(week));
        }
    }
}

fn paint_year(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) -> Option<Spot> {
    const ROWS_AROUND: i32 = 4;
    let palette = canvas.palette;
    let grid = YearGrid::within(area.width, area.height - ROWS_AROUND)?;
    screen.review.steps.set(Steps::AlongTheYear);
    let (now, shown) = (screen.data.weeks.running, screen.shown_week());
    let year = year_of(shown);
    let muted = Ink::new(palette.muted);
    canvas.text(area.x, area.y, &format!("The weeks of {year}"), Ink::new(palette.text).bold());
    let free = area.height - ROWS_AROUND - grid.height();
    let top = area.y + 1 + i32::from(free > 0);
    let mut spot: Option<Spot> = None;
    let mut named = None;
    for (index, week) in weeks_of_year(year).iter().enumerate() {
        let (x, y) = grid.place_of(index as i32);
        let square = Area::new(area.x + x, top + y, grid.square.0, grid.square.1);
        let month = week.saturating_add(jiff::Span::new().days(3)).strftime("%b").to_string();
        if grid.has_names && named.as_ref() != Some(&month) {
            canvas.text(square.x, square.y - 1, &month, muted);
        }
        named = Some(month);
        let color = match () {
            () if *week == now => palette.bright,
            () if *week > now => palette.base.mix(palette.text, 0.09),
            () if screen.data.weeks.is_written(*week) => tone_of_goals(palette, share_of(screen, *week)),
            () => palette.base.mix(palette.text, 0.16),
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
        if let Some(spot) = spot.as_mut().filter(|spot| (square.y..square.bottom()).contains(&spot.y)) {
            spot.covered.push((square.x, square.right()));
        }
        if *week == shown {
            paint_frame(canvas, square, tone_of_shown(palette), color);
            let y = square.y + square.height / 2;
            spot = Some(Spot { x: square.right(), y, covered: Vec::new() });
        }
    }
    let legend = (top + grid.height() + i32::from(free > 1)).min(area.bottom() - 2);
    Legend::of(palette, false).paint(canvas, area.x, legend);
    let button = (legend + 1 + i32::from(free > 2)).min(area.bottom() - 1);
    paint_birth_date_button(canvas, Area::new(area.x, button, area.width, 1), screen);
    spot
}

fn paint_frame(canvas: &mut Canvas<'_, '_>, square: Area, frame: Rgb, inside: Rgb) {
    let (last_x, last_y) = (square.right() - 1, square.bottom() - 1);
    for y in square.y..=last_y {
        for x in square.x..=last_x {
            let edge = match (x == square.x, x == last_x, y == square.y, y == last_y) {
                (true, _, true, true) => '▌',
                (_, true, true, true) => '▐',
                (true, _, true, _) => '▛',
                (_, true, true, _) => '▜',
                (true, _, _, true) => '▙',
                (_, true, _, true) => '▟',
                (true, ..) => '▌',
                (_, true, ..) => '▐',
                (_, _, true, _) => '▀',
                (_, _, _, true) => '▄',
                _ => continue,
            };
            canvas.cell(x, y, edge, frame, inside);
        }
    }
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

type Measure<'a> = &'a dyn Fn(&str) -> i32;

struct Pane<'a> {
    items: Vec<Item<'a>>,
    questions: Vec<(i32, i32)>,
    bars: i32,
}

fn list_of(sides: &Sides) -> Area {
    let inside = sides.inside();
    Area { y: inside.y + 1, height: inside.height - 1, ..inside }
}

fn typed_rows(screen: &Screen, width: i32, measure: Measure<'_>) -> Option<(usize, i32)> {
    let answering = screen.review.answering.as_ref()?;
    let text = &answering.text;
    let rows =
        wrap(text, width - 1, measure).len() as i32 + i32::from(text.is_empty() || text.ends_with('\n'));
    Some((answering.question, rows))
}

pub fn answer_field(screen: &Screen, area: Area, measure: Measure<'_>) -> Option<Area> {
    let place = list_of(&Sides::of(area, screen));
    let (question, rows) = typed_rows(screen, place.width, measure)?;
    let review = screen.shown_review();
    let top = place.y + 1 + bring_into_view(screen, &review, area, measure, question);
    Some(Area::new(place.x, top, place.width, rows.min(place.bottom() - top)))
}

pub fn show_question(screen: &Screen, area: Area, measure: Measure<'_>, question: usize) {
    bring_into_view(screen, &screen.shown_review(), area, measure, question);
}

fn bring_into_view(
    screen: &Screen,
    review: &Review,
    area: Area,
    measure: Measure<'_>,
    question: usize,
) -> i32 {
    let sides = Sides::of(area, screen);
    let place = list_of(&sides);
    let pane = pane_of(measure, place, screen, review, sides.below.is_none());
    let Some(block) = pane.questions.get(question).copied() else { return 0 };
    block.0 - list::bring_into_view(screen, place, block, list::height(&pane.items))
}

fn paint_pane(canvas: &mut Canvas<'_, '_>, sides: &Sides, screen: &Screen, review: &Review) {
    paint_title(canvas, Area { height: 1, ..sides.inside() }, screen, review);
    let place = list_of(sides);
    let pane = pane_of(&|text| canvas.width_of(text), place, screen, review, sides.below.is_none());
    if screen.review.answering.is_none() {
        screen.review.bars.set(pane.bars);
    }
    paint_list(canvas, place, screen, &pane.items);
}

fn pane_of<'a>(
    measure: Measure<'_>,
    area: Area,
    screen: &'a Screen,
    review: &'a Review,
    has_lists: bool,
) -> Pane<'a> {
    let mut items = vec![Item::Gap];
    if !screen.is_written_week(review.week) {
        let is_ahead = review.week > screen.data.weeks.running;
        let text = if is_ahead { "This week is still ahead" } else { "Nothing was written that week" };
        items.extend(told_in_lines(measure, text, area.width, Paper::Muted));
        return Pane { items, questions: Vec::new(), bars: 0 };
    }
    let mut effort = effort_items(measure, area.width, screen, review);
    let (goals, asked_goals) = big_goal_items(screen, review);
    let questions = question_items(measure, area.width, screen, review);
    let below = if has_lists { ROWS_LEFT_FOR_THE_SUMMARY } else { 0 };
    let asked: i32 = questions.iter().map(|question| list::height(std::slice::from_ref(question))).sum();
    let (gaps, names_of_days) = (5, 1);
    let around = asked + gaps + names_of_days + below;
    if !goals.is_empty() && list::height(&effort) + list::height(&goals) + around < area.height {
        effort.push(Item::Gap);
    }
    let first_goal = effort.len();
    effort.extend(goals);
    let taken = list::height(&effort) + around;
    let bars = match &screen.review.answering {
        Some(_) => screen.review.bars.get(),
        None if review.effort.is_empty() => 0,
        None => Some((area.height - taken).min(MOST_ROWS_OF_COLUMNS))
            .filter(|rows| *rows >= LEAST_ROWS_OF_COLUMNS)
            .unwrap_or_default(),
    };
    if bars > 0 {
        items.push(Item::block(bars + 1, |canvas, area| paint_columns(canvas, area, &review.effort)));
        items.push(Item::Gap);
    }
    let above = list::height(&items);
    let place_of = |at: usize| {
        let [top, end] = [at, at + 1].map(|to| above + list::height(&effort[..first_goal + to]));
        (top, end)
    };
    let places_of_goals: Vec<(i32, i32)> = asked_goals.into_iter().map(place_of).collect();
    items.extend(effort);
    let mut places = Vec::new();
    for question in questions {
        items.push(Item::Gap);
        let top = list::height(&items);
        items.push(question);
        places.push((top, list::height(&items)));
    }
    places.extend(places_of_goals);
    if has_lists {
        items.push(Item::Gap);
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
    Pane { items, questions: places, bars }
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

fn told_in_lines(measure: Measure<'_>, text: &str, width: i32, ink: Paper) -> Vec<Item<'static>> {
    let lines = wrap(text, width, measure).into_iter();
    lines.map(|line| plain_item(line.trim_end().to_owned(), ink)).collect()
}

fn link_item<'a>(left: String, right: String, ink: Paper, hit: Hit, screen: &'a Screen) -> Item<'a> {
    Item::block(1, move |canvas, line| {
        let palette = canvas.palette;
        let own = canvas.width_of(&left).min(line.width / 2);
        let right = canvas.fit(&right, line.width - own - 2);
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

fn paint_title(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, review: &Review) {
    let palette = canvas.palette;
    let mut title = life_core::text::days_told(review.week, review.last_day);
    if review.last_day.year() != screen.data.today.day.year() {
        title = format!("{title} {}", review.last_day.year());
    }
    let number = match Life::of(&screen.data.weeks) {
        Some(life) => format!("week {}", amount_text(life.number_of(review.week).into())),
        None => format!("week {}", review.week.iso_week_date().week()),
    };
    let end = canvas.text(line.x, line.y, &canvas.fit(&title, line.width), Ink::new(palette.bright).bold());
    if end + 1 + canvas.width_of(&number) <= line.right() {
        canvas.right(line.right(), line.y, &number, Ink::new(palette.muted));
    }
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

fn without_told(effort: &Effort, has_goals: bool, is_running: bool) -> Option<String> {
    let what = match effort.counted_in {
        CountedIn::Minutes => "time",
        CountedIn::Tasks => "a finished task",
    };
    let without = if is_running { "Waiting for" } else { "Without" };
    match &effort.goals_without[..] {
        [] if has_goals => Some(format!(
            "Every goal had {}",
            if effort.counted_in == CountedIn::Minutes { "time" } else { "a task" }
        )),
        [] => None,
        [one] => Some(format!("{without} {what}: {one}")),
        [first @ .., last] => Some(format!("{without} {what}: {} and {last}", first.join(", "))),
    }
}

fn effort_items<'a>(measure: Measure<'_>, width: i32, screen: &Screen, review: &'a Review) -> Vec<Item<'a>> {
    let effort = &review.effort;
    if effort.is_empty() {
        let text = if screen.is_long_ago(review.week) {
            "No time in Monk mode that week"
        } else {
            "Time in Monk mode will be here, on goals and the rest"
        };
        return told_in_lines(measure, text, width, Paper::Muted);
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
        items.push(plain_item("Tasks done, no Monk mode".to_owned(), Paper::Muted));
    }
    let is_running = review.last_day >= screen.data.today.day;
    let without = without_told(effort, !review.goals.is_empty(), is_running).unwrap_or_default();
    items.extend(told_in_lines(measure, &without, width, Paper::Text));
    items
}

fn asked_about<'a>(goal: &'a BigGoal, told: String, screen: &'a Screen) -> Item<'a> {
    Item::block(2, move |canvas, line| paint_asked_about(canvas, line, goal, &told, screen))
}

fn paint_asked_about(canvas: &mut Canvas<'_, '_>, line: Area, goal: &BigGoal, told: &str, screen: &Screen) {
    let palette = canvas.palette;
    let title = canvas.fit(&format!("{} {}", sign_of(goal), goal.title), line.width);
    canvas.text(line.x, line.y, &title, Ink::new(palette.text));
    canvas.text(line.x + 2, line.y + 1, &canvas.fit(told, line.width - 2), Ink::new(palette.muted));
    let place = Area { height: 2, ..line };
    screen.mark(place, Hit::OnBigGoal(OnBigGoal::Look, goal.reference.clone()));
}

fn question_about<'a>(goal: &'a BigGoal, screen: &'a Screen) -> Item<'a> {
    let is_chosen = screen.goal_asked_about().is_some_and(|chosen| chosen.reference == goal.reference);
    Item::block(3, move |canvas, area| {
        let palette = canvas.palette;
        let before = canvas.legible_on(Some(if is_chosen { palette.selection } else { palette.base }));
        if is_chosen {
            let around = Area::new(area.x - 1, area.y, area.width + 2, area.height);
            canvas.fill(around, palette.selection);
            for y in around.y..around.bottom() {
                canvas.text(around.x, y, "▏", Ink::new(palette.accent));
            }
        }
        paint_asked_about(canvas, area, goal, &goal.told_state(), screen);
        let answers =
            [("o", "a step", Act::AddList), ("w", "wait", Act::PickUp), ("dd", "let go", Act::Drop)];
        let widths = answers.map(|(key, words, _)| canvas.width_of(key) + 1 + canvas.width_of(words));
        let is_narrow = widths.iter().sum::<i32>() + 8 > area.width;
        let mut x = area.x + if is_narrow { 0 } else { 2 };
        for (key, words, act) in answers {
            let after = canvas.text(x, area.y + 2, key, Ink::new(palette.muted)) + 1;
            let end = canvas.text(after, area.y + 2, words, Ink::new(palette.accent));
            let does = Hit::OnBigGoal(OnBigGoal::There(act), goal.reference.clone());
            screen.mark(Area::new(x, area.y + 2, end - x, 1), does);
            x = end + if is_narrow { 2 } else { 3 };
        }
        canvas.legible_on(before);
    })
}

fn big_goal_items<'a>(screen: &'a Screen, review: &'a Review) -> (Vec<Item<'a>>, Vec<usize>) {
    let goals = &screen.data.big_goals;
    let amount = |amount: u32| match review.effort.counted_in {
        CountedIn::Minutes => short(amount),
        CountedIn::Tasks => counted(amount as usize, "task"),
    };
    let look = |goal: &BigGoal| Hit::OnBigGoal(OnBigGoal::Look, goal.reference.clone());
    let mut items = Vec::new();
    let mut had_time: Vec<(&BigGoal, u32)> = review
        .effort
        .by_big_goal
        .iter()
        .filter_map(|(goal, spent)| Some((goals.get(goal)?, *spent)))
        .collect();
    had_time.sort_by_key(|(_, spent)| std::cmp::Reverse(*spent));
    let most = had_time.first().map_or(1, |(_, spent)| *spent).max(1);
    for (goal, spent) in had_time {
        let told = amount(spent);
        items.push(Item::block(1, move |canvas, line| {
            let palette = canvas.palette;
            let end = canvas.right(line.right(), line.y, &told, Ink::new(palette.text)) - 1;
            let widest = line.width / 4;
            let bar = ((spent * widest as u32).div_ceil(most) as i32).max(1);
            let ink = Ink::new(hue_of(palette, goal.hue));
            canvas.text(end - widest, line.y, &"▀".repeat(bar as usize), ink);
            let title = canvas.fit(
                &format!("{} {}", sign_of(goal), goal.title),
                line.width - widest - (line.right() - end) - 2,
            );
            canvas.text(line.x, line.y, &title, Ink::new(palette.text));
            screen.mark(line, look(goal));
        }));
    }
    if !screen.asks_about_goals(review.week) {
        return (items, Vec::new());
    }
    let still = screen.goals_asked_about();
    let asked = (items.len()..items.len() + still.len()).collect();
    items.extend(still.iter().map(|goal| question_about(goal, screen)));
    let is_told = |goal: &&BigGoal| still.iter().any(|still| still.reference == goal.reference);
    for goal in goals.with_an_old_number().filter(|goal| !is_told(goal)).take(MOST_STILL_ASKED) {
        let day = goal.points.last().map(|(day, _)| day.strftime("number from %-d %b").to_string());
        items.push(asked_about(goal, day.unwrap_or("no number yet".into()), screen));
    }
    let is_new_quarter = (review.last_day.month() - 1) % 3 == 0 && review.last_day.day() <= 7;
    if is_new_quarter && !goals.ahead().is_empty() {
        let hit = visit(Page::Goals);
        items.push(link_item(
            "A new quarter".into(),
            "which stand in front?".into(),
            Paper::Text,
            hit,
            screen,
        ));
    }
    (items, asked)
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
    measure: Measure<'_>,
    width: i32,
    screen: &'a Screen,
    review: &'a Review,
) -> Vec<Item<'a>> {
    let mut items: Vec<Item<'a>> = Vec::new();
    let next = screen.question(review);
    let questions = screen.questions(review.week);
    let typed = typed_rows(screen, width, measure);
    for (index, (question, answer)) in questions.into_iter().zip(Screen::answers_of(review)).enumerate() {
        let is_next = next == Some(index);
        let is_chosen = screen.review.question == Some(index);
        let lines = answer.map(|answer| wrap(answer, width - 1, measure));
        let lines = match typed {
            Some((typed, rows)) if typed == index => Some(vec![String::new(); rows as usize]),
            _ => lines,
        };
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
                None if is_next => {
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
    let counted = match (review.income.is_zero(), review.spent.is_zero()) {
        (true, true) => None,
        (true, false) => Some(format!("{spent} {currency} out")),
        (false, true) => Some(format!("{income} {currency} in")),
        (false, false) => Some(format!("{income} in, {spent} {currency} out")),
    };
    let without = review.without_rate.iter();
    let without =
        without.map(|(currency, amount)| format!("{} {currency} without a rate", amount_text(*amount)));
    let told: Vec<String> = counted.into_iter().chain(without).collect();
    if told.is_empty() { "nothing written".to_owned() } else { told.join(", ") }
}

fn tasks_told(review: &Review) -> String {
    match review.tasks_done_and_total() {
        (_, 0) => "none".to_owned(),
        (done, total) => format!("{done} of {total}"),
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
    row("Tasks", tasks_told(review), Paper::Text, statistics_of(review));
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
    titled(screen, "Goals", rows.collect(), empty_told(screen.data.today.goals.is_empty(), "goals"))
}

fn habit_items<'a>(screen: &'a Screen, review: &Review) -> Vec<Item<'a>> {
    let rows = review.habits.iter().map(|habit| {
        let is_kept = habit.done as f64 >= habit.per_week;
        let text = format!("{} of {}", habit.done, habit.per_week);
        (habit.title.clone(), text, is_kept, RowId::Habit(habit.reference.clone()))
    });
    titled(screen, "Habits", rows.collect(), empty_told(screen.data.today.habits.is_empty(), "habits"))
}

fn empty_told(is_new: bool, what: &str) -> String {
    if is_new { format!("Your {what} will be here") } else { format!("No {what} yet that week") }
}

fn titled<'a>(
    screen: &'a Screen,
    title: &str,
    rows: Vec<(String, String, bool, RowId)>,
    empty: String,
) -> Vec<Item<'a>> {
    let mut items = vec![Item::Heading(title.to_owned())];
    if rows.is_empty() {
        items.push(plain_item(empty, Paper::Muted));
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
    row("Tasks done", tasks_told(review), Paper::Text, statistics_of(review));
    if review.focus.minutes > 0 {
        row("Monk mode", focus_told(review), Paper::Text, statistics_of(review));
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
