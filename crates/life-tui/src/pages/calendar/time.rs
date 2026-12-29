use super::{
    Columns, bars_on, fill_of, fill_of_draft, hidden_on, is_chosen, is_target, mark_plan, paint_bar,
    paint_line_of_help, sign_ink, sign_of, title_ink,
};
use crate::calendar::{Draft, Way, row_of_plan};
use crate::canvas::{Area, Canvas, Ink, Mosaic};
use crate::details::{settled, wrap};
use crate::keys::Act;
use crate::list::REPEATS;
use crate::panel::card;
use crate::screen::{Hit, RowId, Screen};
use crate::tasks::{Column, Scroll};
use crate::theme::{Fill, Rgb};
use crate::timegrid::{Drawn, HOURS_WIDTH, Place, Rows, SIDE, lanes, stretch_of};
use jiff::civil::{Date, Weekday};
use life_core::action::When;
use life_core::calendar::Plan;
use life_core::hours::{DAY_LONG, Stretch, UNKNOWN_LENGTH, clock, minute_of};

const HEIGHT_FOR_A_CARD: i32 = 28;
const ROOM_FOR_WHOLE_NAMES: i32 = 22;
const MOST_ALL_DAY_ROWS: i32 = 4;
const WIDTH_OF_THE_HANDLE: i32 = 3;
const LEAST_ROWS_WITH_A_HANDLE_LINE: i32 = 3;

struct Frame {
    days: Vec<Date>,
    columns: Columns,
}

impl Frame {
    fn x(&self, index: usize) -> i32 {
        self.columns.x(index) - 1
    }

    fn inside(&self, index: usize, y: i32, height: i32) -> Area {
        self.columns.cell(index, y, height)
    }
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let days = screen.calendar.visible_days();
    let mut inner = Area::new(area.x + SIDE, area.y, area.width - 2 * SIDE, area.height);
    if area.height >= HEIGHT_FOR_A_CARD {
        card(canvas, area);
        inner = inner.inset(0, 1);
    } else {
        canvas.fill(area, canvas.palette.raised);
    }
    let columns = Columns {
        left: inner.x + HOURS_WIDTH + 1,
        width: inner.width - HOURS_WIDTH,
        count: days.len() as i32,
    };
    let frame = Frame { days, columns };
    paint_names(canvas, inner, screen, &frame);
    let rows =
        paint_all_day(canvas, Area::new(inner.x, inner.y + 1, inner.width, inner.height - 1), screen, &frame);
    let top = inner.y + 1 + rows;
    paint_hours(canvas, Area::new(inner.x, top, inner.width, inner.bottom() - top), screen, &frame);
}

fn paint_names(canvas: &mut Canvas<'_, '_>, inner: Area, screen: &Screen, frame: &Frame) {
    let palette = canvas.palette;
    let today = screen.data.today.day;
    for (index, day) in frame.days.iter().enumerate() {
        let cell = frame.inside(index, inner.y, 1);
        if is_target(screen, *day) {
            canvas.fill(cell, palette.raised.mix(palette.accent, 0.15));
        }
        let is_wide = frame.columns.narrowest() >= ROOM_FOR_WHOLE_NAMES;
        let name = day.strftime(if is_wide { "%A" } else { "%a" }).to_string();
        let is_today = *day == today;
        let color = if is_today { palette.accent } else { palette.muted };
        let x = canvas.text(cell.x + 1, cell.y, &name, Ink::new(color)) + 1;
        let number = format!(" {} ", day.day());
        if is_today {
            canvas.fill(Area::new(x, cell.y, canvas.width_of(&number), 1), palette.accent);
            canvas.text(x, cell.y, &number, Ink::new(palette.on(palette.accent)).bold());
        } else {
            let color = if *day == screen.calendar.day { palette.bright } else { palette.text };
            canvas.text(x - 1, cell.y, &number, Ink::new(color).bold());
        }
        if frame.days.len() == 1 {
            let told = screen.distance_in_words(*day);
            canvas.text(x + canvas.width_of(&number) + 1, cell.y, &told, Ink::new(palette.muted));
        }
        screen.mark(cell, Hit::Place(Place::Day(*day)));
    }
}

fn paint_all_day(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, frame: &Frame) -> i32 {
    let palette = canvas.palette;
    let bars = bars_on(&frame.days, |day| screen.all_day_on(day));
    let needed = bars.iter().map(|bar| bar.row + 1).max().unwrap_or(1);
    let usual = if frame.days.len() == 1 { area.height / 2 } else { MOST_ALL_DAY_ROWS.min(area.height / 4) };
    let is_cut = bars.iter().any(|bar| bar.row >= usual && is_chosen(screen, bar.plan));
    let rows = needed.min(if is_cut { area.height / 2 } else { usual }.max(1));
    let paper = palette.raised.mix(palette.base, 0.4);
    canvas.fill(Area::new(area.x - SIDE, area.y, area.width + 2 * SIDE, rows), paper);
    canvas.text(area.x, area.y, "all day", Ink::new(palette.muted));
    for (index, day) in frame.days.iter().enumerate() {
        let hidden = hidden_on(&bars, index, rows);
        if hidden > 0 {
            let cell = frame.inside(index, area.y + rows - 1, 1);
            let text = format!(" +{hidden} ");
            let start = cell.right() - canvas.width_of(&text);
            let chip = Area::new(start, cell.y, cell.right() - start, 1);
            screen.mark(chip, Hit::More(*day));
        }
    }
    for bar in bars.iter().filter(|bar| bar.row < rows) {
        paint_bar(canvas, area.y + bar.row, screen, bar, (&frame.days, frame.columns));
    }
    for (index, day) in frame.days.iter().enumerate() {
        let cell = frame.inside(index, area.y, rows);
        let hidden = hidden_on(&bars, index, rows);
        let is_taken = bars.iter().any(|bar| bar.row == rows - 1 && (bar.first..=bar.last).contains(&index));
        paint_all_day_choice(canvas, cell, screen, *day, is_taken);
        if hidden > 0 {
            let text = format!(" +{hidden} ");
            let start = cell.right() - canvas.width_of(&text);
            canvas.fill(Area::new(start, cell.bottom() - 1, cell.right() - start, 1), paper);
            canvas.text(start, cell.bottom() - 1, &text, Ink::new(palette.accent).bold());
        }
        screen.mark(cell, Hit::Place(Place::AllDay(*day)));
    }
    rows
}

fn paint_all_day_choice(canvas: &mut Canvas<'_, '_>, cell: Area, screen: &Screen, day: Date, is_taken: bool) {
    let palette = canvas.palette;
    let page = &screen.calendar;
    let line = Area::new(cell.x, cell.bottom() - 1, cell.width, 1);
    let draft = screen.draft.as_ref().filter(|draft| draft.is_on(day) && draft.when.minute.is_none());
    let is_shown = |draft: &&Draft| !draft.is_held() || draft.over.is_some_and(|over| over != Place::ToPlan);
    if let Some(draft) = draft.filter(is_shown) {
        let fill = fill_of_draft(palette, screen, draft);
        canvas.fill(line, fill.paper);
        canvas.text(line.x, line.y, "▎", Ink::new(palette.accent));
        let title = canvas.fit(&draft.title, line.width - 1);
        canvas.text(line.x + 1, line.y, &title, Ink::new(fill.ink).bold());
        return;
    }
    let is_chosen =
        page.thing.is_none() && page.minute.is_none() && page.day == day && screen.draft.is_none();
    if is_chosen {
        let is_active = page.column == Column::Tasks;
        let paper = palette.selection.mix(palette.raised, if is_active { 0.0 } else { 0.5 });
        let place = if is_taken { Area::new(line.right() - 3, line.y, 3, 1) } else { line };
        screen.chosen_place.set(Some(line));
        canvas.fill(place, paper);
        canvas.text(place.x + 1, place.y, "+", Ink::new(palette.accent).bold());
    }
}

struct Block<'a> {
    plan: &'a Plan,
    stretch: Stretch,
    drawn: Drawn,
    x: i32,
    width: i32,
    paper: Rgb,
}

fn blocks_of<'a>(
    canvas: &Canvas<'_, '_>,
    screen: &'a Screen,
    frame: &Frame,
    index: usize,
    rows: Rows,
) -> Vec<Block<'a>> {
    let day = frame.days[index];
    let nudged = screen.draft.as_ref().filter(|draft| draft.way == Way::Nudged);
    let is_nudged = |plan: &Plan| nudged.is_some_and(|draft| draft.is_about(&plan.reference));
    let mut things = screen.timed_on(day);
    things.retain(|(plan, _)| !is_nudged(plan));
    if let Some(draft) = nudged.filter(|draft| draft.when.day == day)
        && let Some(stretch) = stretch_of(draft.when)
        && let Some(plan) = screen.things_on(draft.before.day).find(|plan| is_nudged(plan))
    {
        things.push((plan, Stretch::new(stretch.from, stretch.to.min(DAY_LONG))));
        things.sort_by_key(|(_, stretch)| (stretch.from, std::cmp::Reverse(stretch.to)));
    }
    let drawn: Vec<Drawn> = things.iter().map(|(_, stretch)| rows.drawn(*stretch)).collect();
    let lanes = lanes(&drawn.iter().map(|drawn| (drawn.top, drawn.bottom)).collect::<Vec<_>>());
    let mut blocks: Vec<Block<'a>> = Vec::new();
    for (((plan, stretch), drawn), lane) in things.into_iter().zip(drawn).zip(lanes) {
        let column = frame.inside(index, 0, 1);
        let (x, width) = lane.within(column.width);
        let x = column.x + x;
        let mut paper = fill_of(canvas.palette, screen, plan).paper;
        let touches = blocks
            .iter()
            .any(|other| other.drawn.bottom == drawn.top && other.paper == paper && other.x == x);
        if touches {
            paper = paper.mix(canvas.palette.raised, 0.3);
        }
        blocks.push(Block { plan, stretch, drawn, x, width, paper });
    }
    blocks
}

fn paint_hours(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, frame: &Frame) {
    if area.height < 1 {
        return;
    }
    let palette = canvas.palette;
    let page = &screen.calendar;
    page.set_height(area.height);
    let rows = screen.hour_rows();
    let offset = scrolled(screen, frame, rows, area.height);
    let mut mosaic = Mosaic::new(area.width, rows.count(), palette.raised);
    let blocks: Vec<Vec<Block<'_>>> =
        (0..frame.days.len()).map(|index| blocks_of(canvas, screen, frame, index, rows)).collect();
    let everything = (0, 2 * rows.count());
    for (index, day) in frame.days.iter().enumerate() {
        let across = (frame.x(index) - area.x, frame.x(index + 1) - frame.x(index));
        let paper = match day.weekday() {
            _ if *day == screen.data.today.day => palette.raised.mix(palette.text, 0.025),
            Weekday::Saturday | Weekday::Sunday => palette.raised.mix(palette.base, 0.3),
            _ => palette.raised,
        };
        mosaic.fill(across, everything, paper);
        for block in &blocks[index] {
            let across = (block.x - area.x, block.width);
            mosaic.fill(across, (block.drawn.top, block.drawn.bottom), block.paper);
        }
    }
    let choice = choice(screen, frame, rows);
    if let Some((index, drawn)) = choice {
        let is_active = page.column == Column::Tasks;
        let paper = palette.selection.mix(palette.raised, if is_active { 0.0 } else { 0.55 });
        let cell = frame.inside(index, 0, 1);
        mosaic.fill((cell.x - area.x, cell.width), (drawn.top, drawn.bottom), paper);
    }
    let ghosts = ghosts(screen, frame, rows);
    for (index, drawn, draft) in &ghosts {
        let paper = fill_of_draft(palette, screen, draft).paper;
        let cell = frame.inside(*index, 0, 1);
        mosaic.fill((cell.x - area.x, cell.width), (drawn.top, drawn.bottom), paper);
    }
    mosaic.paint(canvas, area, offset);
    let visible = |row: i32| (row >= offset && row < offset + area.height).then(|| area.y + row - offset);
    paint_scale(canvas, area, screen, frame, rows, offset);
    let held = ghosts.iter().map(|(index, drawn, _)| (*index, *drawn)).next();
    if let Some((index, drawn)) = held.or(choice) {
        let first = drawn.top.div_euclid(2).max(offset);
        let end = (drawn.bottom + 1).div_euclid(2).min(offset + area.height);
        if first < end {
            let cell = frame.inside(index, area.y + first - offset, end - first);
            screen.chosen_place.set(Some(cell));
        }
    }
    for (index, day) in frame.days.iter().enumerate() {
        for block in &blocks[index] {
            let is_covered = ghosts.iter().any(|(at, ghost, _)| {
                *at == index && ghost.top < block.drawn.bottom && block.drawn.top < ghost.bottom
            });
            paint_block(canvas, screen, block, *day, &visible, is_covered);
        }
    }
    if let Some((index, drawn)) = choice.filter(|_| ghosts.is_empty())
        && let Some(y) = visible(drawn.text)
    {
        let cell = frame.inside(index, y, 1);
        let told = time_told(screen.chosen_when());
        canvas.text(
            cell.x + 1,
            y,
            &canvas.fit(&format!("+ {told}"), cell.width - 1),
            Ink::new(palette.accent).bold(),
        );
    }
    for (index, drawn, draft) in &ghosts {
        paint_ghost(canvas, frame, *index, *drawn, draft, (fill_of_draft(palette, screen, draft), &visible));
    }
    let is_under_a_ghost = |index: usize, row: i32| {
        ghosts.iter().any(|(at, drawn, _)| *at == index && (drawn.text..=drawn.last).contains(&row))
    };
    paint_now(canvas, area, screen, frame, rows, (&visible, &is_under_a_ghost));
    mark_hours(area, screen, frame, rows, offset);
    let has_things = blocks.iter().any(|blocks| !blocks.is_empty());
    if !has_things && screen.draft.is_none() && area.height >= 6 {
        let line = Area::new(frame.x(0), area.bottom() - 2, area.right() - frame.x(0), 1);
        paint_line_of_help(
            canvas,
            line,
            &[
                "Drag over an empty time to plan something, or choose one and press a",
                "Drag over an empty time, or press a, to plan",
                "Press a to plan something",
            ],
        );
    }
}

fn scrolled(screen: &Screen, frame: &Frame, rows: Rows, height: i32) -> i32 {
    let page = &screen.calendar;
    let scroll = &page.scrolls[Column::Tasks as usize];
    let today = screen.data.today.day;
    if page.take_fresh() {
        let from = if frame.days.contains(&today) { minute_of(screen.now.time()) } else { rows.open.from };
        let offset = (rows.row_of(from) - height / 3).max(0);
        scroll.set(Scroll { offset, is_free: false });
    }
    let drafted = screen.draft.as_ref().filter(|draft| !draft.is_held()).map(|draft| stretch_of(draft.when));
    let chosen = || {
        let from = page.minute?;
        let is_it = |plan: &Plan| page.thing.is_some() && page.thing == row_of_plan(plan);
        let block = screen.timed_on(page.day).into_iter().find(|(plan, _)| is_it(plan));
        Some(block.map_or(Stretch::new(from, from + 1), |(_, stretch)| stretch))
    };
    let at = drafted.unwrap_or_else(chosen).map(|stretch| {
        let (first, last) = (rows.row_of(stretch.from), rows.row_of(stretch.to.saturating_sub(1)));
        (first, last.max(first).min(first + height / 2) + 1)
    });
    settled(scroll, height, rows.count(), at)
}

fn choice(screen: &Screen, frame: &Frame, rows: Rows) -> Option<(usize, Drawn)> {
    let page = &screen.calendar;
    let from = page.minute.filter(|_| page.thing.is_none() && screen.draft.is_none())?;
    let index = frame.days.iter().position(|day| *day == page.day)?;
    let to = (from + page.length.unwrap_or(UNKNOWN_LENGTH)).min(DAY_LONG);
    Some((index, rows.drawn(Stretch::new(from, to))))
}

fn ghosts<'a>(screen: &'a Screen, frame: &Frame, rows: Rows) -> Vec<(usize, Drawn, &'a Draft)> {
    let Some(draft) = screen.draft.as_ref().filter(|draft| draft.way != Way::Nudged) else {
        return Vec::new();
    };
    if draft.is_held() && matches!(draft.over, None | Some(Place::ToPlan)) {
        return Vec::new();
    }
    let Some(stretch) = stretch_of(draft.when) else { return Vec::new() };
    let whole = Stretch::new(0, DAY_LONG);
    let after = Stretch::new(0, stretch.to.saturating_sub(DAY_LONG));
    let index = |day: Date| frame.days.iter().position(|one| *one == day);
    let own = index(draft.when.day).zip(stretch.within(whole));
    let next = draft.when.day.tomorrow().ok().and_then(index).zip(after.within(whole));
    [own, next].into_iter().flatten().map(|(index, stretch)| (index, rows.drawn(stretch), draft)).collect()
}

type Visible<'a> = &'a dyn Fn(i32) -> Option<i32>;

fn paint_ghost(
    canvas: &mut Canvas<'_, '_>,
    frame: &Frame,
    index: usize,
    drawn: Drawn,
    draft: &Draft,
    (fill, visible): (Fill, Visible<'_>),
) {
    let ink = Ink::new(fill.ink);
    let edge = Ink::new(canvas.palette.accent);
    let cell = frame.inside(index, 0, 1);
    let time = time_told(draft.when);
    let mut lines = vec![(time, ink.bold())];
    if !draft.title.is_empty() {
        lines.push((draft.title.clone(), ink));
    }
    if drawn.last == drawn.text {
        let joined = lines.iter().map(|(text, _)| text.as_str()).collect::<Vec<_>>().join("  ");
        lines = vec![(joined, ink.bold())];
    }
    for row in drawn.text..=drawn.last {
        let Some(y) = visible(row) else { continue };
        canvas.text(cell.x, y, "▎", edge);
        if let Some((text, ink)) = lines.get((row - drawn.text) as usize) {
            canvas.text(cell.x + 1, y, &canvas.fit(text, cell.width - 1), *ink);
        }
    }
}

pub fn time_told(when: When) -> String {
    match (when.minute, stretch_of(when)) {
        (Some(_), Some(stretch)) if when.minutes.is_some() => {
            format!("{}–{}", clock(stretch.from), life_core::hours::clock_time(stretch.to))
        }
        (Some(minute), _) => clock(minute),
        _ => "all day".to_owned(),
    }
}

fn paint_scale(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    frame: &Frame,
    rows: Rows,
    offset: i32,
) {
    let palette = canvas.palette;
    let faint = Ink::new(palette.raised.mix(palette.text, 0.1));
    let muted = Ink::new(palette.muted);
    let end = frame.x(frame.days.len());
    for y in area.y..area.bottom().min(area.y + rows.count() - offset) {
        let row = offset + y - area.y;
        let covers = rows.covers(row);
        if rows.is_folded(row) {
            let label = format!("{:02}–{:02}", covers.from / 60, covers.to / 60);
            canvas.text(area.x + 2, y, &label, muted);
            canvas.text(frame.x(0), y, &"╌".repeat((end - frame.x(0)).max(0) as usize), faint);
            let line = Area::new(area.x, y, end - area.x, 1);
            screen.mark(line, Hit::Act(Act::Fold));
            continue;
        }
        if covers.from.is_multiple_of(60) {
            canvas.text(area.x + 2, y, &clock(covers.from), muted);
        }
        for index in 0..frame.days.len() {
            canvas.text(frame.x(index), y, "│", faint);
        }
    }
    if screen.choices().shows_focus {
        paint_focus(canvas, area, screen, frame, rows, offset);
    }
    mark_scale(screen, area, frame, rows, offset);
    if offset > 0 {
        canvas.text(area.x, area.y, "↑", muted);
    }
    if offset + area.height < rows.count() {
        canvas.text(area.x, area.bottom() - 1, "↓", muted);
    }
}

fn mark_scale(screen: &Screen, area: Area, frame: &Frame, rows: Rows, offset: i32) {
    let page = (area.height - 2).max(1);
    if offset > 0 {
        screen.mark(Area::new(area.x, area.y, 2, 1), Hit::Hours(-page));
    }
    if offset + area.height < rows.count() {
        screen.mark(Area::new(area.x, area.bottom() - 1, 2, 1), Hit::Hours(page));
    }
    for y in area.y..area.bottom().min(area.y + rows.count() - offset) {
        let row = offset + y - area.y;
        if !rows.is_folded(row) {
            let hour = Area::new(area.x, y, frame.x(0) - area.x, 1);
            screen.mark(hour, Hit::Place(Place::Time(screen.calendar.day, rows.covers(row))));
        }
    }
}

fn paint_focus(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    frame: &Frame,
    rows: Rows,
    offset: i32,
) {
    let ink = Ink::new(canvas.palette.accent);
    for (index, day) in frame.days.iter().enumerate() {
        let marks: Vec<(i32, i32)> =
            screen.data.focus.marks_on(*day).into_iter().map(|mark| rows.drawn(mark).exact).collect();
        let covers = |half: i32| marks.iter().any(|(top, bottom)| (*top..*bottom).contains(&half));
        for y in area.y..area.bottom().min(area.y + rows.count() - offset) {
            let row = offset + y - area.y;
            let mark = match (covers(2 * row), covers(2 * row + 1)) {
                _ if rows.is_folded(row) => continue,
                (true, true) => "┃",
                (true, false) => "╿",
                (false, true) => "╽",
                (false, false) => continue,
            };
            canvas.text(frame.x(index), y, mark, ink);
        }
    }
}

fn paint_now(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    frame: &Frame,
    rows: Rows,
    (visible, is_covered): (Visible<'_>, &dyn Fn(usize, i32) -> bool),
) {
    let now = minute_of(screen.now.time());
    let row = rows.row_of(now);
    let Some(index) = frame.days.iter().position(|day| *day == screen.data.today.day) else { return };
    let Some(y) = visible(row).filter(|_| !rows.is_folded(row)) else { return };
    let ink = Ink::new(canvas.palette.accent);
    canvas.fill(Area::new(area.x, y, HOURS_WIDTH, 1), canvas.palette.raised);
    canvas.text(area.x + 2, y, &clock(now), ink.bold());
    let part = 3 * (now - rows.covers(row).from) / rows.step;
    let line = ["▔", "─", "▁"][part.min(2) as usize];
    let cell = frame.inside(index, y, 1);
    let taken = |x: i32| matches!(screen.hit(x, y), Some(Hit::Thing(..) | Hit::Edge(..)));
    let is_chosen = screen.calendar.day == screen.data.today.day
        && screen.calendar.thing.is_none()
        && screen.draft.is_none()
        && screen.calendar.minute.is_some_and(|minute| rows.row_of(minute) == row);
    canvas.text(cell.x - 1, y, "▸", ink);
    if is_covered(index, row) {
        return;
    }
    let told = 4 + canvas.width_of(&time_told(screen.chosen_when()));
    let from = if is_chosen { cell.x + told } else { cell.x };
    for x in from..cell.right() {
        if !taken(x) {
            canvas.text(x, y, line, ink);
        }
    }
}

fn mark_hours(area: Area, screen: &Screen, frame: &Frame, rows: Rows, offset: i32) {
    for y in area.y..area.bottom().min(area.y + rows.count() - offset) {
        let covers = rows.covers(offset + y - area.y);
        for (index, day) in frame.days.iter().enumerate() {
            let cell = Area::new(frame.x(index), y, frame.x(index + 1) - frame.x(index), 1);
            screen.mark(cell, Hit::Place(Place::Time(*day, covers)));
        }
    }
}

fn paint_block(
    canvas: &mut Canvas<'_, '_>,
    screen: &Screen,
    block: &Block<'_>,
    day: Date,
    visible: Visible<'_>,
    is_covered: bool,
) {
    let palette = canvas.palette;
    let Block { plan, stretch, drawn, x, width, .. } = *block;
    let fill = fill_of(palette, screen, plan);
    let is_chosen = is_chosen(screen, plan);
    let count = drawn.last - drawn.text + 1;
    if !is_covered {
        let edge = match drawn.exact {
            _ if count > 1 => "▎",
            (top, bottom) if bottom - top > 1 => "▎",
            (top, _) if top % 2 == 0 => "▘",
            _ => "▖",
        };
        for y in (drawn.text..=drawn.last).filter_map(visible) {
            canvas.text(x, y, edge, Ink::new(if is_chosen { palette.accent } else { fill.edge }));
        }
        paint_words(canvas, screen, block, visible);
    }
    let handle_width =
        if count >= LEAST_ROWS_WITH_A_HANDLE_LINE { width } else { WIDTH_OF_THE_HANDLE.min(width) };
    let ends_here = stretch.to < DAY_LONG || plan.minutes.is_none();
    if let Some(y) = visible(drawn.last)
        && let Some(reference) = row_of_plan(plan)
    {
        if is_chosen && !is_covered && width > 2 * WIDTH_OF_THE_HANDLE {
            canvas.right(x + width - 1, y, "↕", Ink::new(fill.ink));
        }
        if let (RowId::Entry(reference), true) = (reference, ends_here) {
            let handle = Area::new(x + width - handle_width, y, handle_width, 1);
            screen.mark(handle, Hit::Edge(reference, day));
        }
    }
    let (first, last) = (drawn.top.div_euclid(2), (drawn.bottom + 1).div_euclid(2));
    let shown: Vec<i32> = (first..last).filter_map(visible).collect();
    if let (true, Some(top)) = (is_chosen, shown.first()) {
        screen.chosen_place.set(Some(Area::new(x, *top, width, shown.len() as i32)));
    }
    for y in (first..last).filter_map(visible) {
        mark_plan(screen, Area::new(x, y, width, 1), plan, day);
    }
}

fn paint_words(canvas: &mut Canvas<'_, '_>, screen: &Screen, block: &Block<'_>, visible: Visible<'_>) {
    let palette = canvas.palette;
    let Block { plan, drawn, x, width, .. } = *block;
    let fill = fill_of(palette, screen, plan);
    let (x, room) = (x + 1, width - 2);
    let Some(first) = (drawn.text..=drawn.last).find(|row| visible(*row).is_some()) else { return };
    let count = drawn.last - first + 1;
    let draft = screen.draft.as_ref().filter(|draft| draft.is_about(&plan.reference));
    let when = draft.filter(|draft| draft.way == Way::Nudged).map_or(
        When { day: plan.first_day, last_day: None, minute: plan.starts(), minutes: plan.minutes },
        |draft| draft.when,
    );
    let time = time_told(when);
    let repeats = if plan.repeats { format!(" {REPEATS}") } else { String::new() };
    let sign = sign_of(plan);
    let title = format!("{sign}{}", plan.text);
    let ink = title_ink(screen, plan, fill.ink);
    let aside = Ink::new(fill.aside);
    let is_chosen = is_chosen(screen, plan);
    let room = if is_chosen && count == 1 && room > 8 { room - 2 } else { room };
    if count == 1 {
        let Some(y) = visible(first) else { return };
        let title = canvas.fit(&title, room);
        let end = paint_title(canvas, (x, y), &title, sign, plan, ink) + 1;
        for text in [&time, &format!("{time}{repeats}")].into_iter().rev() {
            if end + canvas.width_of(text) <= x + room {
                canvas.text(end, y, text, aside);
                break;
            }
        }
        return;
    }
    let mut lines = wrap(&title, room.max(1), &|text| canvas.width_of(text));
    let most = (count - 1).max(1) as usize;
    if lines.len() > most {
        let rest = lines.split_off(most - 1).concat();
        lines.push(canvas.fit(&rest, room));
    }
    for (row, text) in (first..).zip(&lines) {
        if let Some(y) = visible(row) {
            let sign = if row == first { sign } else { "" };
            paint_title(canvas, (x, y), text.trim_end(), sign, plan, ink);
        }
    }
    let below = first + lines.len() as i32;
    if let Some(y) = visible(below).filter(|_| below <= drawn.last) {
        let room = if is_chosen && below == drawn.last { room - 2 } else { room };
        let start = when.minute.map(clock).unwrap_or_default();
        let texts = [format!("{time}{repeats}"), time, start];
        if let Some(text) = texts.iter().find(|text| canvas.width_of(text) <= room) {
            canvas.text(x, y, text, aside);
        }
    }
}

fn paint_title(
    canvas: &mut Canvas<'_, '_>,
    (x, y): (i32, i32),
    text: &str,
    sign: &str,
    plan: &Plan,
    ink: Ink,
) -> i32 {
    let end = canvas.text(x, y, text, ink);
    if !sign.is_empty() && text.starts_with(sign) {
        canvas.text(x, y, sign.trim_end(), sign_ink(canvas.palette, plan));
    }
    end
}
