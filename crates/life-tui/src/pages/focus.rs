use crate::bigtext;
use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{self, Chip, chip};
use crate::focus::{Stage, progress_told};
use crate::keys::Act;
use crate::pages::statistics;
use crate::pixels::{self, Picture};
use crate::screen::{DayRow, Hit, RowId, Screen};
use crate::theme::Rgb;
use jiff::civil::Time;
use life_core::text::length_text;
use life_core::timer::Phase;
use life_core::today::{EntryState, EntryType};

const PAGE_WIDTH: i32 = 96;
const NEXT_COUNT: usize = 3;
const BIG_LINES: usize = 2;
const LINE_HEIGHT: i32 = bigtext::ROWS as i32 + 1;
const TOP: i32 = 3;
const LEAST_HEIGHT_FOR_BIG_LETTERS: i32 = 20;
const LEAST_HEIGHT_FOR_SQUARES: i32 = 16;
const LEAST_HEIGHT_FOR_BLOCKS: i32 = 12;
const BESIDE: i32 = 4;
const LONGEST_LINE: i32 = 52;
const NO_TASK: &str = "No task";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Label,
    Picture,
    Time,
    Progress,
    Marks,
    Title,
    Aside,
    Day,
    Chips,
    Next,
}

#[derive(Clone, Copy, Debug)]
struct Block {
    part: Part,
    height: i32,
    gap: i32,
    weight: u8,
}

const fn block(part: Part, height: i32, gap: i32, weight: u8) -> Block {
    Block { part, height, gap, weight }
}

fn fitting(blocks: &[Block], room: i32) -> Vec<Block> {
    let mut by_weight: Vec<&Block> = blocks.iter().filter(|block| block.height > 0).collect();
    by_weight.sort_by_key(|block| std::cmp::Reverse(block.weight));
    let mut kept = Vec::new();
    let among = |kept: &[Part]| -> Vec<Block> {
        blocks.iter().filter(|block| kept.contains(&block.part)).copied().collect()
    };
    for block in by_weight {
        kept.push(block.part);
        if kept.len() > 1 && height_of(&among(&kept)) > room {
            kept.pop();
        }
    }
    among(&kept)
}

fn height_of(blocks: &[Block]) -> i32 {
    let gaps: i32 = blocks.iter().skip(1).map(|block| block.gap).sum();
    gaps + blocks.iter().map(|block| block.height).sum::<i32>()
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if screen.is_on_statistics() {
        statistics::paint(canvas, area, screen);
        return;
    }
    let width = (area.width - 6).min(PAGE_WIDTH);
    let page = Area::new((area.width - width) / 2, area.y, width, area.height);
    paint_top(canvas, page, screen);
    let stage = screen.focus.stage();
    let is_at_rest = stage == Stage::Rest;
    let next = next_rows(screen);
    let title = title(screen);
    let chips = chips::placed(canvas, chips_of(screen, stage), page.width);
    let time = screen.focus.time_text(screen.rhythm());
    let face = face_of(area, &time);
    let big = bigtext::wrap(&title, page.width as usize, BIG_LINES)
        .filter(|_| is_at_rest && area.height >= LEAST_HEIGHT_FOR_BIG_LETTERS);
    let title_height = big.as_ref().map_or(1, |lines| lines.len() as i32 * LINE_HEIGHT - 1);
    let aside = aside(screen, stage);
    let has_aside = i32::from(aside.is_some());
    let next_height = next.len() as i32;
    let blocks = if is_at_rest {
        vec![
            block(Part::Label, 1, 0, 6),
            block(Part::Title, title_height, 1, 10),
            block(Part::Aside, has_aside, 1, 7),
            block(Part::Day, i32::from(day_progress(screen).is_some()), 1, 4),
            block(Part::Marks, 1, 1, 8),
            block(Part::Chips, chips.len() as i32, 1, 9),
            block(Part::Next, next_height, 1, 5),
        ]
    } else {
        let has_line = i32::from(line_of(screen).is_some());
        let has_marks = i32::from(!screen.focus.is_stopwatch());
        vec![
            block(Part::Label, 1, 0, 6),
            block(Part::Picture, pixels::PICTURE_ROWS, 1, 2),
            block(Part::Time, face.height(), 1, 10),
            block(Part::Progress, has_line, 1, 7),
            block(Part::Marks, has_marks, 1, 5),
            block(Part::Title, 1, 1, 9),
            block(Part::Aside, has_aside, 0, 4),
            block(Part::Chips, chips.len() as i32, 1, 8),
            block(Part::Next, next_height, 1, 1),
        ]
    };
    let is_tight = area.height < LEAST_HEIGHT_FOR_BLOCKS;
    let top = if is_tight { 2 } else { TOP };
    let blocks = fitting(&blocks, page.bottom() - top);
    let height = height_of(&blocks);
    let mut y = (page.y + (page.height - height) / 2).max(top);
    let has_picture = blocks.iter().any(|block| block.part == Part::Picture);
    for (index, Block { part, height, gap, .. }) in blocks.into_iter().enumerate() {
        y += if index == 0 { 0 } else { gap };
        let place = Area::new(page.x, y, page.width, height);
        let palette = canvas.palette;
        match part {
            Part::Label => {
                let color = color_of(canvas, stage);
                canvas.centered(place, y, &spaced(&label(screen, stage)), Ink::new(color).bold());
            }
            Part::Picture => {
                let x = place.x + (place.width - pixels::picture_width()) / 2;
                let is_odd = is_odd_second(screen);
                pixels::paint_picture(canvas, (x, y), picture_of(screen, stage), is_odd, screen.squares);
            }
            Part::Time => paint_time(canvas, place, screen, (stage, face, &time), has_picture),
            Part::Progress => {
                if let Some(share) = line_of(screen) {
                    let width = LONGEST_LINE.min(place.width);
                    let line = Area::new(place.x + (place.width - width) / 2, y, width, 1);
                    canvas.bar(line, share, None, color_of(canvas, stage));
                }
            }
            Part::Marks => paint_marks(canvas, place, screen, stage),
            Part::Title => {
                paint_title(canvas, place, screen, &title, big.clone());
                if !is_at_rest {
                    screen.mark(place, Hit::Act(Act::Focus));
                } else if let Some(id) = screen.selected() {
                    screen.mark_row(place, id.clone());
                }
            }
            Part::Aside => {
                let aside = aside.as_deref().unwrap_or_default();
                let ink = Ink::new(palette.muted).italic();
                if matches!(screen.selected_day_row(), Some(DayRow::Leftover(_))) {
                    canvas.hint_centered(place, y, aside, ink);
                } else {
                    canvas.centered(place, y, aside, ink);
                }
            }
            Part::Day => {
                let width = 40.min(place.width);
                let line = Area::new(place.x + (place.width - width) / 2, y, width, 1);
                canvas.bar(line, day_progress(screen).unwrap_or_default(), None, palette.good);
            }
            Part::Chips => {
                for (row, line) in chips.iter().enumerate() {
                    let start = place.x + (place.width - chips::width_of(canvas, line)) / 2;
                    for (x, chip) in line {
                        chip.paint(canvas, start + x, y + row as i32, screen);
                    }
                }
            }
            Part::Next => {
                for (row, (id, title)) in (y..).zip(&next) {
                    canvas.centered(place, row, title, Ink::new(palette.muted));
                    screen.mark_row(Area::new(place.x, row, place.width, 1), id.clone());
                }
            }
        }
        y += height;
    }
    if y < area.bottom() - 2
        && let Some(event) = next_event(screen)
    {
        canvas.centered(page, area.bottom() - 2, &event, Ink::new(canvas.palette.cool));
    }
}

fn paint_top(canvas: &mut Canvas<'_, '_>, page: Area, screen: &Screen) {
    let palette = canvas.palette;
    let clock = screen.now.strftime("%H:%M").to_string();
    let mut end = canvas.right(page.right(), 1, &clock, Ink::new(palette.muted)) - 3;
    let is_stopwatch = screen.focus.timer.is_stopwatch;
    let other = if is_stopwatch { "rounds" } else { "stopwatch" };
    let mut links = vec![("s", "lengths", Act::Settings)];
    if screen.focus.stage() == Stage::Rest {
        links.push(("v", other, Act::NextView));
    }
    links.push(("Tab", "statistics", Act::NextPane));
    for (key, name, act) in links {
        let start = end - canvas.width_of(key) - 1 - canvas.width_of(name);
        if start < page.x {
            break;
        }
        let after = canvas.text(start, 1, key, Ink::new(palette.accent));
        canvas.text(after + 1, 1, name, Ink::new(palette.muted));
        screen.mark(Area::new(start, 1, end - start, 1), Hit::Act(act));
        end = start - 3;
    }
    let formats = ["%A, %-d %B %Y", "%A, %-d %B", "%a %-d %b"];
    let dates = formats.map(|format| screen.data.today.day.strftime(format).to_string());
    if let Some(date) = dates.iter().find(|date| page.x + canvas.width_of(date) <= end) {
        canvas.text(page.x, 1, date, Ink::new(palette.muted));
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Face {
    Squares,
    Blocks,
    Plain,
}

impl Face {
    fn height(self) -> i32 {
        match self {
            Self::Squares => pixels::DIGIT_ROWS,
            Self::Blocks => bigtext::ROWS as i32,
            Self::Plain => 1,
        }
    }
}

fn face_of(area: Area, time: &str) -> Face {
    let blocks = bigtext::width(time).map_or(i32::MAX, |width| width as i32);
    match () {
        () if area.height >= LEAST_HEIGHT_FOR_SQUARES && pixels::width_of(time) <= area.width - 6 => {
            Face::Squares
        }
        () if area.height >= LEAST_HEIGHT_FOR_BLOCKS && blocks <= area.width - 2 => Face::Blocks,
        () => Face::Plain,
    }
}

fn color_of(canvas: &Canvas<'_, '_>, stage: Stage) -> Rgb {
    let palette = canvas.palette;
    match stage {
        Stage::Paused | Stage::BreakPaused | Stage::Waiting | Stage::Unsure => palette.muted,
        Stage::Break | Stage::BreakOver => palette.cool,
        Stage::Rest | Stage::Work | Stage::RoundOver => palette.accent,
    }
}

fn is_odd_second(screen: &Screen) -> bool {
    let passed = screen.focus.run().map(|run| run.passed(screen.focus.at).as_secs());
    passed.is_some_and(|seconds| seconds % 2 == 1)
}

fn picture_of(screen: &Screen, stage: Stage) -> Picture {
    let run = screen.focus.run();
    match run.map(|run| run.phase) {
        Some(Phase::Break) => Picture::Cup,
        Some(Phase::LongBreak) => Picture::Evening,
        _ => {
            let passed = run.and_then(|run| run.share_passed(screen.focus.at)).unwrap_or_default();
            Picture::Candle { left: 1.0 - passed, is_lit: stage == Stage::Work }
        }
    }
}

fn paint_time(
    canvas: &mut Canvas<'_, '_>,
    place: Area,
    screen: &Screen,
    (stage, face, time): (Stage, Face, &str),
    has_picture: bool,
) {
    let palette = canvas.palette;
    let color = match stage {
        Stage::Paused | Stage::BreakPaused | Stage::Waiting | Stage::Unsure => palette.muted,
        Stage::RoundOver => palette.accent,
        Stage::BreakOver => palette.cool,
        Stage::Rest | Stage::Work | Stage::Break => palette.bright,
    };
    match face {
        Face::Squares => {
            let width = pixels::width_of(time);
            let beside = pixels::SMALL_PICTURE_COLUMNS + BESIDE;
            let has_room = !has_picture && width + beside <= place.width;
            let whole = if has_room { width + beside } else { width };
            let mut x = place.x + (place.width - whole) / 2;
            if has_room {
                let down = place.y + pixels::DIGIT_ROWS - pixels::SMALL_PICTURE_ROWS;
                let picture = picture_of(screen, stage);
                pixels::paint_small_picture(canvas, (x, down), picture, is_odd_second(screen));
                x += beside;
            }
            pixels::paint_digits(canvas, x, place.y, time, color, screen.squares);
        }
        Face::Blocks => {
            for (row, line) in bigtext::render(time).iter().flatten().enumerate() {
                let x = place.x + (place.width - line.chars().count() as i32) / 2;
                canvas.gradient(x, place.y + row as i32, line, color, color);
            }
        }
        Face::Plain => canvas.centered(place, place.y, time, Ink::new(color).bold()),
    }
    screen.mark(place, Hit::Act(Act::Open));
}

fn line_of(screen: &Screen) -> Option<f64> {
    if let Some(share) = screen.focus.run()?.share_passed(screen.focus.at) {
        return Some(share);
    }
    let progress = screen.progress_of(screen.focus.chosen.as_ref()?);
    progress.planned.map(|planned| f64::from(progress.done) / f64::from(planned.max(1)))
}

fn paint_marks(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen, stage: Stage) {
    let palette = canvas.palette;
    let (rhythm, timer, at) = (screen.rhythm(), &screen.focus.timer, screen.focus.at);
    let beside = match screen.focus.run() {
        None if timer.is_stopwatch => "A stopwatch, it counts up".to_owned(),
        None => format!("{} round", length_text(timer.next_round(rhythm))),
        Some(run) => match run.ends_at(at).filter(|_| !stage.is_over()) {
            Some(end) => screen.focus.offset.to_datetime(end).strftime("until %H:%M").to_string(),
            None => String::new(),
        },
    };
    let is_stopwatch = screen.focus.is_stopwatch();
    let count = if is_stopwatch { 0 } else { rhythm.rounds as i32 };
    let done = timer.rounds_done(at) as i32 + i32::from(stage == Stage::RoundOver);
    let marks = (count * 2 - 1).max(0);
    let gap = if beside.is_empty() || marks == 0 { 0 } else { 3 };
    let mut x = place.x + (place.width - marks - gap - canvas.width_of(&beside)) / 2;
    for index in 0..count {
        let is_now = index == done && matches!(stage, Stage::Work | Stage::Paused | Stage::Waiting);
        let (mark, color) = match () {
            () if index < done => ("●", palette.accent),
            () if is_now => ("○", palette.accent),
            () => ("○", palette.muted),
        };
        canvas.text(x, place.y, mark, Ink::new(color));
        x += 2;
    }
    x += if marks == 0 { 0 } else { gap - 1 };
    canvas.text(x, place.y, &beside, Ink::new(palette.muted));
}

fn chips_of(screen: &Screen, stage: Stage) -> Vec<Chip> {
    let act = |key: &str, name: &str, act: Act| chip(key, name, Hit::Act(act));
    let (_, minutes) = screen.focus.timer.next_break(screen.rhythm(), screen.focus.at);
    let a_break = format!("break of {minutes} min");
    let mut chips = vec![act(
        "Enter",
        match stage {
            Stage::Rest => "start",
            Stage::Work | Stage::Break => "pause",
            Stage::Paused | Stage::BreakPaused | Stage::Waiting => "go on",
            Stage::RoundOver => &a_break,
            Stage::BreakOver => "next round",
            Stage::Unsure => "say how long",
        },
        Act::Open,
    )];
    if stage == Stage::Unsure {
        return chips;
    }
    if stage != Stage::Rest {
        chips.push(act("0", "stop", Act::StopTimer));
    }
    if stage == Stage::RoundOver {
        chips.push(act("n", "go on", Act::Skip));
    }
    if matches!(stage, Stage::Break | Stage::BreakPaused) {
        chips.push(act("n", "skip it", Act::Skip));
    }
    if matches!(stage, Stage::Work | Stage::Paused | Stage::Waiting) {
        chips.push(act("b", "break", Act::TakeBreak));
    }
    if !screen.focus.is_stopwatch() {
        chips.push(act("+", "5m", Act::Longer));
        if !stage.is_over() {
            chips.push(act("-", "5m", Act::Shorter));
        }
    }
    chips.push(act("f", if stage == Stage::Rest { "another task" } else { "switch" }, Act::Focus));
    let can_be_finished =
        screen.focus.chosen.as_ref().is_some_and(|id| screen.day_row(id).is_some_and(DayRow::is_open));
    if can_be_finished {
        chips.push(act("Space", "done", Act::Toggle));
    }
    chips
}

fn spaced(text: &str) -> String {
    text.to_uppercase().chars().map(String::from).collect::<Vec<_>>().join(" ")
}

fn all_done(screen: &Screen) -> bool {
    !screen.rows().is_empty()
        && screen.sweep.is_none()
        && !screen.rows().iter().any(|id| screen.day_row(id).is_some_and(|row| row.is_open()))
}

fn title(screen: &Screen) -> String {
    if screen.focus.stage().holds_its_task() {
        return screen.focus.task_title.clone().unwrap_or_else(|| NO_TASK.to_owned());
    }
    match screen.selected_day_row() {
        None if screen.focus.is_without_a_task => NO_TASK.to_owned(),
        _ if all_done(screen) => "All done".to_owned(),
        Some(row) => row.title().to_owned(),
        None => "A free day".to_owned(),
    }
}

fn label(screen: &Screen, stage: Stage) -> String {
    let is_long = screen.focus.run().is_some_and(|run| run.phase == Phase::LongBreak);
    match stage {
        Stage::Rest => label_at_rest(screen),
        Stage::Work if screen.focus.is_stopwatch() => "stopwatch",
        Stage::Work => "focus",
        Stage::Paused => "paused",
        Stage::RoundOver => "the round is over",
        Stage::Waiting => "done, what is next?",
        Stage::Unsure => "how long was it?",
        Stage::Break if is_long => "long break",
        Stage::Break => "break",
        Stage::BreakPaused => "break, paused",
        Stage::BreakOver => "the break is over",
    }
    .to_owned()
}

fn label_at_rest(screen: &Screen) -> &'static str {
    match screen.selected_day_row() {
        None if screen.focus.is_without_a_task => "focus",
        _ if all_done(screen) => "today",
        Some(DayRow::Entry(entry)) if entry.state == EntryState::Done => "done",
        Some(DayRow::Entry(entry)) if entry.entry_type == EntryType::Event => "event",
        Some(DayRow::Entry(entry)) if entry.entry_type == EntryType::Note => "note",
        Some(DayRow::Entry(entry)) if entry.top => "most important",
        Some(DayRow::Entry(_)) => "now",
        Some(DayRow::Leftover(_)) => "left from earlier",
        Some(DayRow::Habit(habit)) if habit.done_today => "habit done",
        Some(DayRow::Habit(_)) => "habit",
        None => "today",
    }
}

fn aside(screen: &Screen, stage: Stage) -> Option<String> {
    if stage.is_break() {
        return screen.focus.chosen.as_ref().map(|_| "Rest your eyes. This one is next".to_owned());
    }
    let progress = progress_told(screen.progress_of(screen.selected()?), screen.rhythm());
    if stage != Stage::Rest {
        return progress;
    }
    match (progress, about(screen)) {
        (Some(progress), Some(about)) => Some(format!("{about}, {progress}")),
        (progress, about) => progress.or(about),
    }
}

fn about(screen: &Screen) -> Option<String> {
    match screen.selected_day_row()? {
        _ if all_done(screen) => Some("Nothing is waiting for you. Enjoy the evening.".to_owned()),
        DayRow::Entry(entry) => match (&entry.time, &entry.goal) {
            (Some(time), _) => Some(format!("at {time}")),
            (None, Some(goal)) => screen.data.today.goal_title(goal).map(|title| format!("for \"{title}\"")),
            (None, None) => None,
        },
        DayRow::Leftover(_) => Some("press t for today, > for tomorrow, dd to let it go".to_owned()),
        DayRow::Habit(habit) => {
            let cue = habit.cue.as_ref().map(|cue| format!("{}, ", cue.to_lowercase())).unwrap_or_default();
            let today = habit.progress_on(screen.data.today.day).map(|amount| format!("{amount} today, "));
            let today = today.unwrap_or_default();
            Some(format!("{cue}{today}{} of {} this week", habit.done_this_week, habit.per_week))
        }
    }
}

fn paint_title(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    title: &str,
    big: Option<Vec<String>>,
) {
    let palette = canvas.palette;
    let finished = match screen.selected_day_row() {
        Some(row) => !row.is_open() || all_done(screen),
        None => false,
    };
    let sweep = screen.selected().and_then(|id| screen.sweep_of(id)).unwrap_or(1.0);
    let (from, to) = if finished {
        (palette.good, palette.bright.mix(palette.good, sweep))
    } else {
        (palette.bright, palette.accent.mix(palette.bright, 0.25))
    };
    let Some(lines) = big else {
        let ink = if title == NO_TASK { Ink::new(palette.muted) } else { Ink::new(from).bold() };
        canvas.centered(area, area.y, title, ink);
        return;
    };
    for (index, line) in lines.iter().enumerate() {
        let Some(rows) = bigtext::render(line) else { continue };
        let x = area.x + (area.width - rows[0].chars().count() as i32) / 2;
        for (row, text) in rows.iter().enumerate() {
            canvas.gradient(x, area.y + index as i32 * LINE_HEIGHT + row as i32, text, from, to);
        }
    }
}

fn day_progress(screen: &Screen) -> Option<f64> {
    let (done, total) = screen.data.today.tasks_done_and_total();
    (total > 0).then(|| done as f64 / total as f64)
}

fn next_rows(screen: &Screen) -> Vec<(RowId, String)> {
    let rows = screen.rows();
    let start = screen.selected().and_then(|id| rows.iter().position(|row| row == id)).map_or(0, |at| at + 1);
    rows.into_iter()
        .skip(start)
        .filter_map(|id| {
            let row = screen.day_row(&id)?;
            row.is_open().then(|| row.title().to_owned()).map(|title| (id, title))
        })
        .take(NEXT_COUNT)
        .collect()
}

fn next_event(screen: &Screen) -> Option<String> {
    let now = screen.now.time();
    let is_open_event = |entry: &&life_core::today::Entry| {
        entry.entry_type == EntryType::Event && entry.state == EntryState::Open
    };
    screen.data.today.entries.iter().filter(is_open_event).find_map(|entry| {
        let time = entry.time.as_deref()?.parse::<Time>().ok().filter(|time| *time > now)?;
        let minutes = now.until(time).ok()?.total(jiff::Unit::Minute).ok()?.ceil() as i64;
        let wait = match (minutes / 60, minutes % 60) {
            (0, minutes) => format!("{minutes} min"),
            (hours, 0) => format!("{hours} h"),
            (hours, minutes) => format!("{hours} h {minutes} min"),
        };
        Some(format!("{} in {wait}", entry.text))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_least_important_parts_leave_first_and_the_rest_keeps_its_order() {
        let blocks = [
            block(Part::Label, 1, 0, 6),
            block(Part::Picture, 9, 1, 2),
            block(Part::Time, 7, 1, 10),
            block(Part::Aside, 0, 0, 4),
            block(Part::Title, 1, 1, 9),
        ];
        let parts = |room| fitting(&blocks, room).iter().map(|block| block.part).collect::<Vec<_>>();
        assert_eq!(parts(21), [Part::Label, Part::Picture, Part::Time, Part::Title]);
        assert_eq!(parts(20), [Part::Label, Part::Time, Part::Title]);
        assert_eq!(parts(9), [Part::Time, Part::Title]);
        assert_eq!(parts(3), [Part::Time]);
        assert_eq!(height_of(&fitting(&blocks, 21)), 21);
    }
}
