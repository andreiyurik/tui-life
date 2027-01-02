use crate::bigtext;
use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{self, Chip, chip};
use crate::focus::{Stage, progress_lines};
use crate::keys::Act;
use crate::list::nested;
use crate::pages::statistics;
use crate::panel::wrapped;
use crate::screen::{DayRow, Hit, RowId, Screen};
use crate::sun::{self, Light, Sign, Sun};
use crate::theme::Rgb;
use jiff::civil::Time;
use life_core::text::length_text;
use life_core::timer::Phase;
use life_core::today::{EntryState, EntryType};

const PAGE_WIDTH: i32 = 96;
const TOP: i32 = 3;
const MARGIN: i32 = 3;
const LEAST_HEIGHT_FOR_BIG_DIGITS: i32 = 12;
const LEAST_ROWS_ABOVE_THE_WORDS: i32 = 20;
const LEAST_WORDS_BESIDE: i32 = 26;
const MOST_WORDS_BESIDE: i32 = 50;
const BESIDE: i32 = 4;
const USUAL_WORDS: i32 = 6;
const MOST_WORDS_BELOW: i32 = 9;
const COLUMN_HEIGHT: i32 = 14;
const HEIGHT_FOR_AIRY_CHIPS: i32 = 14;
const LAST_CHIP: i32 = 9;
const MOST_TITLE_LINES: usize = 3;
const MOST_ASIDE_LINES: usize = 4;
const SOON: i64 = 180;
const SECONDS_A_TURN: i64 = 3600;
const NAME: &str = "Monk mode";
const WHAT_IT_IS: &str = "One task and a timer. It does not silence your phone or laptop.";
const WHAT_IT_IS_IN_SHORT: &str = "Monk mode silences nothing.";
const UNDER_THE_NAME: i32 = 2;
const WIDTHS_OF_WHAT_IT_IS: [i32; 4] = [64, 50, 34, 22];
const CLEAR_OF_THE_SUN: i32 = 3;
const NO_TASK: &str = "No task";
const STAR: &str = "★ ";
const STEP: &str = "◦ ";
const KEYS_FOR_A_LEFTOVER: &str = "t today, > tomorrow, dd let it go";
const BETWEEN_STEPS: i32 = 3;
const MOST_STEPS_BESIDE: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    Time,
    Title,
    Aside,
    Steps,
    Marks,
    Event,
    Chips,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    Above(i32),
    Beside(i32),
    Nowhere,
}

fn even(rows: i32) -> i32 {
    rows.min(sun::MOST_ROWS) / 2 * 2
}

fn place_of_sun(width: i32, room: i32, rows_of_chips: i32) -> Place {
    let above = even((room - USUAL_WORDS - rows_of_chips - 2).min(width / 2));
    let beside = even(room.min((width - BESIDE - LEAST_WORDS_BESIDE) / 2));
    match () {
        () if above >= LEAST_ROWS_ABOVE_THE_WORDS => Place::Above(above),
        () if beside.max(above) < sun::LEAST_ROWS => Place::Nowhere,
        () if beside >= above => Place::Beside(beside),
        () => Place::Above(above),
    }
}

struct StepShown {
    x: i32,
    text: String,
    id: Option<RowId>,
}

struct Words {
    title: Vec<String>,
    aside: Vec<String>,
    steps: Vec<Vec<StepShown>>,
    event: Option<String>,
    chips: Vec<Vec<(i32, Chip)>>,
    chip_step: i32,
    is_centered: bool,
}

impl Words {
    fn within(canvas: &Canvas<'_, '_>, screen: &Screen, width: i32, is_centered: bool) -> Self {
        let stage = screen.focus.stage();
        let mut title = wrapped(canvas, &title(screen, stage), width);
        if title.len() > MOST_TITLE_LINES {
            let rest = title.split_off(MOST_TITLE_LINES - 1).join(" ");
            title.push(canvas.fit(&rest, width));
        }
        let asides = asides(screen, stage);
        let in_one_line = asides.join(", ");
        let mut aside = match canvas.width_of(&in_one_line) <= width {
            true if in_one_line.is_empty() => Vec::new(),
            true => vec![in_one_line],
            false => asides.iter().flat_map(|aside| wrapped(canvas, aside, width)).collect(),
        };
        aside.truncate(MOST_ASIDE_LINES);
        let chips = chips::placed(canvas, chips_of(screen, stage, is_centered), width);
        let event = next_event(screen).filter(|event| canvas.width_of(event) <= width);
        let steps = steps_shown(canvas, screen, stage, width, is_centered);
        Self { title, aside, steps, event, chips, chip_step: 1, is_centered }
    }

    fn blocks(&self, time: i32) -> Vec<Block> {
        let chips = self.rows_of_chips();
        let event = i32::from(self.event.is_some() && !self.is_centered);
        vec![
            block(Part::Time, time, 0, 10),
            block(Part::Title, self.title.len() as i32, i32::from(time > 0), 9),
            block(Part::Aside, self.aside.len() as i32, 0, 5),
            block(Part::Steps, self.steps.len() as i32, 0, 1),
            block(Part::Marks, 1, 1, 6),
            block(Part::Event, event, 1, 2),
            block(Part::Chips, chips, if self.is_centered { 1 } else { 2 }, 8),
        ]
    }

    fn rows_of_chips(&self) -> i32 {
        (self.chips.len() as i32 - 1) * self.chip_step + 1
    }

    fn write(&self, canvas: &mut Canvas<'_, '_>, area: Area, y: i32, text: &str, ink: Ink) -> i32 {
        let text = canvas.fit(text, area.width);
        let free = if self.is_centered { (area.width - canvas.width_of(&text)) / 2 } else { 0 };
        if text == KEYS_FOR_A_LEFTOVER {
            canvas.hint(area.x + free, y, &text, ink);
        } else {
            canvas.text(area.x + free, y, &text, ink);
        }
        area.x + free
    }

    fn paint(&self, canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, blocks: &[Block]) {
        let stage = screen.focus.stage();
        let palette = canvas.palette;
        let mut y = area.y;
        for (index, Block { part, height, gap, .. }) in blocks.iter().enumerate() {
            y += if index == 0 { 0 } else { *gap };
            match part {
                Part::Time => paint_time(canvas, Area::new(area.x, y, area.width, *height), screen, stage),
                Part::Title => {
                    let ink = Ink::new(title_color(canvas, screen, stage)).bold();
                    for (row, line) in (y..).zip(&self.title) {
                        let start = self.write(canvas, area, row, line, ink);
                        if line.starts_with(STAR) {
                            canvas.text(start, row, STAR.trim_end(), Ink::new(palette.accent).bold());
                        }
                        screen.mark(Area::new(start, row, canvas.width_of(line), 1), Hit::Act(Act::Focus));
                    }
                }
                Part::Aside => {
                    for (row, line) in (y..).zip(&self.aside) {
                        self.write(canvas, area, row, line, Ink::new(palette.muted).italic());
                    }
                }
                Part::Steps => {
                    for (row, line) in (y..).zip(&self.steps) {
                        let taken = line.last().map_or(0, |step| step.x + canvas.width_of(&step.text));
                        let start = area.x + if self.is_centered { (area.width - taken) / 2 } else { 0 };
                        for step in line {
                            let after = canvas.text(start + step.x, row, &step.text, Ink::new(palette.text));
                            if let Some(id) = &step.id {
                                let place = Area::new(start + step.x, row, after - start - step.x, 1);
                                screen.mark_row(place, id.clone());
                            }
                        }
                    }
                }
                Part::Marks => paint_marks(canvas, Area::new(area.x, y, area.width, 1), screen, self),
                Part::Event => {
                    if let Some(event) = &self.event {
                        self.write(canvas, area, y, event, Ink::new(palette.cool));
                    }
                }
                Part::Chips => {
                    let y = area.bottom() - height;
                    for (row, line) in self.chips.iter().enumerate() {
                        let free = area.width - chips::width_of(canvas, line);
                        let start = area.x + if self.is_centered { free / 2 } else { 0 };
                        for (x, chip) in line {
                            chip.paint(canvas, start + x, y + row as i32 * self.chip_step, screen);
                        }
                    }
                }
            }
            y += height;
        }
    }
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if screen.is_on_statistics() {
        statistics::paint(canvas, area, screen);
        return;
    }
    let width = area.width - 2 * MARGIN;
    let page_width = width.min(PAGE_WIDTH);
    let page = Area::new((area.width - page_width) / 2, area.y, page_width, area.height);
    let stage = screen.focus.stage();
    let time = screen.focus.time_text(screen.rhythm());
    let sun = sun_of(screen, stage, &time);
    let room = area.bottom() - TOP;
    let words = Words::within(canvas, screen, page.width, true);
    let chips = words.rows_of_chips();
    match place_of_sun(width, room, chips) {
        Place::Above(rows) => {
            paint_top(canvas, page, screen);
            let height = (room - rows - 1).min(MOST_WORDS_BELOW + chips - 1);
            let y = TOP + (room - rows - 1 - height) / 2;
            paint_sun(canvas, (area.width / 2 - rows, y), rows, &sun, screen);
            let is_clear = |row: i32, width: i32| {
                page.x + width + CLEAR_OF_THE_SUN <= area.width / 2 - half_of_sun(rows, row - y)
            };
            tell_what_it_is(canvas, page, screen, is_clear);
            let below = Area::new(page.x, y + rows + 1, page.width, height);
            words.paint(canvas, below, screen, &fitting(&words.blocks(0), below.height));
        }
        Place::Beside(rows) => {
            let beside = (width - 2 * rows - BESIDE).min(MOST_WORDS_BESIDE);
            let whole = 2 * rows + BESIDE + beside;
            let x = (area.width - whole) / 2;
            paint_top(canvas, Area::new(x, area.y, whole, area.height), screen);
            let y = TOP + (room - rows) / 2;
            paint_sun(canvas, (x, y), rows, &sun, screen);
            let down = ((rows - COLUMN_HEIGHT) / 2).max(0);
            let height = (area.bottom() - y - down).min(COLUMN_HEIGHT + 1);
            let column = Area::new(x + 2 * rows + BESIDE, y + down, beside, height);
            let over_the_words = Area::new(column.x, 0, beside, area.height);
            let is_clear = |row: i32, width: i32| width <= beside && row + 1 < column.y;
            tell_what_it_is(canvas, over_the_words, screen, is_clear);
            let mut words = Words::within(canvas, screen, beside, false);
            words.chip_step = if height >= HEIGHT_FOR_AIRY_CHIPS { 2 } else { 1 };
            words.paint(canvas, column, screen, &fitting(&words.blocks(0), column.height));
        }
        Place::Nowhere => {
            paint_top(canvas, page, screen);
            let has_big_digits = area.height >= LEAST_HEIGHT_FOR_BIG_DIGITS
                && bigtext::width(&time).is_some_and(|width| width as i32 <= page.width);
            let time = if has_big_digits { bigtext::ROWS as i32 } else { 1 };
            let top = if area.height < LEAST_HEIGHT_FOR_BIG_DIGITS { 2 } else { TOP };
            tell_what_it_is(canvas, page, screen, |row, width| row < top && width <= page.width);
            let blocks = fitting(&words.blocks(time), area.bottom() - top);
            let height = height_of(&blocks);
            let y = top + (area.bottom() - top - height) / 2;
            words.paint(canvas, Area::new(page.x, y, page.width, area.bottom() - y), screen, &blocks);
        }
    }
}

fn half_of_sun(rows: i32, row: i32) -> i32 {
    let radius = rows as f32;
    let from_the_middle = (row.clamp(0, rows - 1) as f32 + 0.5) * 2.0 - radius;
    (radius * radius - from_the_middle * from_the_middle).sqrt().ceil() as i32
}

fn tell_what_it_is(
    canvas: &mut Canvas<'_, '_>,
    place: Area,
    screen: &Screen,
    is_clear: impl Fn(i32, i32) -> bool,
) {
    if screen.focus.stage() != Stage::Rest {
        return;
    }
    let in_full = WIDTHS_OF_WHAT_IT_IS.map(|width| wrapped(canvas, WHAT_IT_IS, width));
    let told = in_full
        .into_iter()
        .chain([vec![WHAT_IT_IS_IN_SHORT.to_owned()]])
        .find(|lines| (UNDER_THE_NAME..).zip(lines).all(|(row, line)| is_clear(row, canvas.width_of(line))));
    for (row, line) in (UNDER_THE_NAME..).zip(told.iter().flatten()) {
        canvas.text(place.x, row, line, Ink::new(canvas.palette.muted));
    }
}

fn paint_sun(canvas: &mut Canvas<'_, '_>, (x, y): (i32, i32), rows: i32, sun: &Sun<'_>, screen: &Screen) {
    for row in sun.paint(canvas, x, y, rows) {
        screen.mark(row, Hit::Sun);
    }
}

fn sun_of<'a>(screen: &Screen, stage: Stage, time: &'a str) -> Sun<'a> {
    let is_stopwatch = screen.focus.is_stopwatch();
    let level = match screen.focus.run() {
        None => f32::from(u8::from(!is_stopwatch)),
        Some(run) => match run.share_passed(screen.focus.at) {
            Some(share) => 1.0 - share as f32,
            None => {
                let passed = run.passed(screen.focus.at).as_secs();
                (passed % SECONDS_A_TURN) as f32 / SECONDS_A_TURN as f32
            }
        },
    };
    let is_paused = matches!(stage, Stage::Paused | Stage::BreakPaused | Stage::Waiting);
    Sun {
        level,
        light: if stage.is_break() { Light::Cool } else { Light::Warm },
        is_dimmed: is_paused || stage == Stage::Unsure,
        sign: match () {
            () if is_paused => Some(Sign::Paused),
            () if is_stopwatch => Some(Sign::Rising),
            () => None,
        },
        time,
    }
}

fn paint_top(canvas: &mut Canvas<'_, '_>, page: Area, screen: &Screen) {
    let palette = canvas.palette;
    let clock = screen.now.strftime("%H:%M").to_string();
    let mut end = canvas.right(page.right(), 1, &clock, Ink::new(palette.bright).bold()) - 3;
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
    if page.x + canvas.width_of(NAME) > end {
        return;
    }
    let start = canvas.text(page.x, 1, NAME, Ink::new(palette.bright).bold()) + 3;
    let formats = ["%A, %-d %B %Y", "%A, %-d %B", "%a %-d %b"];
    let dates = formats.map(|format| screen.data.today.day.strftime(format).to_string());
    if let Some(date) = dates.iter().find(|date| start + canvas.width_of(date) <= end) {
        canvas.text(start, 1, date, Ink::new(palette.muted));
    }
}

fn color_of(canvas: &Canvas<'_, '_>, stage: Stage) -> Rgb {
    let palette = canvas.palette;
    match stage {
        Stage::Paused | Stage::BreakPaused | Stage::Waiting | Stage::Unsure => palette.muted,
        Stage::Break | Stage::BreakOver => palette.cool,
        Stage::Rest | Stage::Work | Stage::RoundOver => palette.warn,
    }
}

fn title_color(canvas: &Canvas<'_, '_>, screen: &Screen, stage: Stage) -> Rgb {
    let palette = canvas.palette;
    match stage {
        Stage::RoundOver | Stage::BreakOver => return color_of(canvas, stage),
        Stage::Rest | Stage::Work | Stage::Paused => {}
        _ => return palette.bright,
    }
    let is_finished = screen.selected_day_row().is_some_and(|row| !row.is_open())
        || (stage == Stage::Rest && all_done(screen));
    let sweep = screen.selected().and_then(|id| screen.sweep_of(id)).unwrap_or(1.0);
    if is_finished { palette.bright.mix(palette.good, sweep) } else { palette.bright }
}

fn paint_time(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen, stage: Stage) {
    let time = screen.focus.time_text(screen.rhythm());
    let color = color_of(canvas, stage);
    let lines = bigtext::render(&time).filter(|_| place.height > 1);
    let width = lines.as_ref().map_or(canvas.width_of(&time), |lines| lines[0].chars().count() as i32);
    let x = place.x + (place.width - width) / 2;
    match lines {
        Some(lines) => {
            for (row, line) in (place.y..).zip(&lines) {
                canvas.gradient(x, row, line, color, color);
            }
        }
        None => canvas.centered(place, place.y, &time, Ink::new(color).bold()),
    }
    screen.mark(Area::new(x, place.y, width, place.height), Hit::Sun);
}

fn told_beside_marks(screen: &Screen, stage: Stage) -> String {
    let (rhythm, timer, at) = (screen.rhythm(), &screen.focus.timer, screen.focus.at);
    match (stage, screen.focus.run()) {
        (Stage::Paused | Stage::BreakPaused, _) => "paused".to_owned(),
        (Stage::RoundOver, _) => {
            format!("then a break of {} min", timer.next_break(rhythm, at).1)
        }
        (Stage::BreakOver | Stage::Unsure, _) => String::new(),
        _ if screen.focus.is_stopwatch() => "stopwatch, counts up".to_owned(),
        (_, None) => format!("{} round", length_text(timer.next_round(rhythm))),
        (_, Some(run)) => run.ends_at(at).map_or_else(String::new, |end| {
            screen.focus.offset.to_datetime(end).strftime("until %H:%M").to_string()
        }),
    }
}

fn paint_marks(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen, words: &Words) {
    const GAP: i32 = 3;
    let palette = canvas.palette;
    let stage = screen.focus.stage();
    let is_stopwatch = screen.focus.is_stopwatch();
    let count = if is_stopwatch { 0 } else { screen.rhythm().rounds as i32 };
    let done = screen.focus.timer.rounds_done(screen.focus.at) as i32 + i32::from(stage == Stage::RoundOver);
    let light = if stage.is_break() { palette.cool } else { palette.warn };
    let told = told_beside_marks(screen, stage);
    let marks = (count * 2 - 1).max(0);
    let with_told = marks + canvas.width_of(&told) + if marks == 0 || told.is_empty() { 0 } else { GAP };
    let event = words.event.as_deref().filter(|_| words.is_centered);
    let event = event.filter(|event| with_told + GAP + canvas.width_of(event) <= place.width);
    let whole = with_told + event.map_or(0, |event| GAP + canvas.width_of(event));
    let mut x = place.x + if words.is_centered { (place.width - whole) / 2 } else { 0 };
    for index in 0..count.min((place.width + 1) / 2) {
        let is_now = index == done && matches!(stage, Stage::Work | Stage::Paused | Stage::Waiting);
        let mark = if index < done { "●" } else { "○" };
        let color = if index < done || is_now { light } else { palette.muted };
        canvas.text(x + index * 2, place.y, mark, Ink::new(color));
    }
    x += if marks == 0 { 0 } else { marks + GAP };
    let ink = if told == "paused" { Ink::new(palette.bright).bold() } else { Ink::new(palette.muted) };
    let told = canvas.fit(&told, place.right() - x);
    x = canvas.text(x, place.y, &told, ink) + if told.is_empty() { 0 } else { GAP };
    if let Some(event) = event {
        canvas.text(x, place.y, event, Ink::new(palette.cool));
    }
}

fn chips_of(screen: &Screen, stage: Stage, is_centered: bool) -> Vec<Chip> {
    let act = |key: &str, name: &str, act: Act| chip(key, name, Hit::Act(act));
    let enter = act(
        "Enter",
        match stage {
            Stage::Rest => "start",
            Stage::Work | Stage::Break => "pause",
            Stage::Paused | Stage::BreakPaused | Stage::Waiting => "go on",
            Stage::RoundOver => "break",
            Stage::BreakOver => "begin",
            Stage::Unsure => "say how long",
        },
        Act::Open,
    );
    if stage == Stage::Unsure {
        return vec![enter];
    }
    let runs = stage != Stage::Rest;
    let is_open =
        screen.focus.chosen.as_ref().is_some_and(|id| screen.day_row(id).is_some_and(DayRow::is_open));
    let stop = act("0", "stop", Act::StopTimer).absent_unless(runs);
    let done = act("Space", "done", Act::Toggle).quiet_unless(is_open && !screen.is_only_offered());
    let another = act("f", "another task", Act::Focus);
    let rest = match stage {
        Stage::RoundOver => act("n", "go on", Act::Skip),
        Stage::Break | Stage::BreakPaused => act("n", "skip", Act::Skip),
        _ => act("b", "break", Act::TakeBreak).absent_unless(runs && stage != Stage::BreakOver),
    };
    let rest = rest.at_least(LAST_CHIP);
    let lengths = [act("+", "5m", Act::Longer), act("-", "5m", Act::Shorter).quiet_unless(!stage.is_over())];
    let lengths = lengths.into_iter().filter(|_| !screen.focus.is_stopwatch());
    if is_centered {
        [stop, enter].into_iter().chain(lengths).chain([another, done, rest]).collect()
    } else {
        [enter, done, another].into_iter().chain(lengths).chain([stop, rest]).collect()
    }
}

fn steps_shown(
    canvas: &Canvas<'_, '_>,
    screen: &Screen,
    stage: Stage,
    width: i32,
    is_centered: bool,
) -> Vec<Vec<StepShown>> {
    let Some(DayRow::Entry(entry) | DayRow::Leftover(entry)) =
        screen.selected_day_row().filter(|_| matches!(stage, Stage::Rest | Stage::Work | Stage::Paused))
    else {
        return Vec::new();
    };
    let open: Vec<_> = nested(entry).filter(|step| step.state == EntryState::Open).collect();
    let more = |left: usize| StepShown { x: 0, text: format!("and {left} more"), id: None };
    let most = if is_centered { open.len() } else { MOST_STEPS_BESIDE };
    let mut shown: Vec<StepShown> = open
        .iter()
        .take(most)
        .map(|step| StepShown {
            x: 0,
            text: canvas.fit(&format!("{STEP}{}", step.text), width),
            id: Some(RowId::Entry(step.reference.clone())),
        })
        .collect();
    if !is_centered {
        if open.len() > shown.len() {
            shown.push(more(open.len() - shown.len()));
        }
        return shown.into_iter().map(|step| vec![step]).collect();
    }
    let taken = |steps: &[StepShown]| {
        steps.iter().map(|step| canvas.width_of(&step.text) + BETWEEN_STEPS).sum::<i32>() - BETWEEN_STEPS
    };
    while taken(&shown) > width && !shown.is_empty() {
        let named = shown.iter().filter(|step| step.id.is_some()).count();
        shown.truncate(named - 1);
        shown.push(more(open.len() + 1 - named));
        if named == 1 {
            shown.clear();
        }
    }
    let mut x = 0;
    for step in &mut shown {
        step.x = x;
        x += canvas.width_of(&step.text) + BETWEEN_STEPS;
    }
    if shown.is_empty() { Vec::new() } else { vec![shown] }
}

fn all_done(screen: &Screen) -> bool {
    screen.has_things_for_focus()
        && screen.sweep.is_none()
        && !screen.rows().iter().any(|id| screen.day_row(id).is_some_and(|row| row.is_open()))
}

fn title(screen: &Screen, stage: Stage) -> String {
    let is_long = screen.focus.run().is_some_and(|run| run.phase == Phase::LongBreak);
    match stage {
        Stage::Break | Stage::BreakPaused if is_long => "Long break".to_owned(),
        Stage::Break | Stage::BreakPaused => "Break".to_owned(),
        Stage::BreakOver => "The break is over".to_owned(),
        Stage::RoundOver => "The round is over".to_owned(),
        Stage::Waiting if all_done(screen) => "All done".to_owned(),
        Stage::Waiting => "Done, what is next?".to_owned(),
        Stage::Unsure => "How long was it?".to_owned(),
        Stage::Work | Stage::Paused => {
            starred(screen, screen.focus.task_title.clone().unwrap_or_else(|| NO_TASK.to_owned()))
        }
        Stage::Rest => match screen.selected_day_row() {
            None if screen.focus.is_without_a_task => NO_TASK.to_owned(),
            _ if all_done(screen) => "All done".to_owned(),
            Some(row) => starred(screen, row.title().to_owned()),
            None => "A free day".to_owned(),
        },
    }
}

fn starred(screen: &Screen, title: String) -> String {
    let is_main = matches!(screen.selected_day_row(), Some(DayRow::Entry(entry)) if entry.top);
    if is_main { format!("{STAR}{title}") } else { title }
}

fn asides(screen: &Screen, stage: Stage) -> Vec<String> {
    let chosen = || screen.focus.chosen.as_ref().map(|id| screen.title_of(id));
    let with_progress = |first: Option<String>| -> Vec<String> {
        let progress = screen.selected().map(|id| progress_lines(screen.progress_of(id), screen.rhythm()));
        first.into_iter().chain(progress.into_iter().flatten()).collect()
    };
    match stage {
        Stage::Break | Stage::BreakPaused | Stage::BreakOver => {
            chosen().map(|title| format!("then {title}")).into_iter().collect()
        }
        Stage::Waiting => with_progress(chosen()),
        Stage::RoundOver | Stage::Unsure => with_progress(screen.focus.task_title.clone()),
        Stage::Work | Stage::Paused => with_progress(about(screen)),
        Stage::Rest if all_done(screen) && screen.has_a_project_to_ask_about() => {
            vec!["No task is left for today. Projects shows who to ask again".to_owned()]
        }
        Stage::Rest if all_done(screen) => {
            vec!["Nothing is waiting for you. Enjoy the rest of the day".to_owned()]
        }
        Stage::Rest if matches!(screen.selected_day_row(), Some(DayRow::Leftover(_))) => {
            let mut told = with_progress(Some("left from earlier".to_owned()));
            told.push(KEYS_FOR_A_LEFTOVER.to_owned());
            told
        }
        Stage::Rest => with_progress(about(screen)),
    }
}

fn about(screen: &Screen) -> Option<String> {
    match screen.selected_day_row()? {
        DayRow::Entry(entry) if entry.state == EntryState::Done => Some("done".to_owned()),
        DayRow::Entry(entry) => match (&entry.time, &entry.goal) {
            (Some(time), _) => Some(format!("at {time}")),
            (None, Some(goal)) => screen.data.today.goal_title(goal).map(|title| format!("for {title}")),
            (None, None) => None,
        },
        DayRow::Leftover(_) => None,
        DayRow::Habit(habit) => {
            let cue = habit.cue.as_ref().map(|cue| format!("{}, ", cue.to_lowercase())).unwrap_or_default();
            let today = habit.progress_on(screen.data.today.day).map(|amount| format!("{amount} today, "));
            let today = today.unwrap_or_default();
            Some(format!("{cue}{today}{} of {} this week", habit.done_this_week, habit.per_week))
        }
    }
}

fn next_event(screen: &Screen) -> Option<String> {
    let now = screen.now.time();
    let is_open_event = |entry: &&life_core::today::Entry| {
        entry.entry_type == EntryType::Event && entry.state == EntryState::Open
    };
    screen.data.today.entries.iter().filter(is_open_event).find_map(|entry| {
        let time = entry.time.as_deref()?.parse::<Time>().ok().filter(|time| *time > now)?;
        let minutes = now.until(time).ok()?.total(jiff::Unit::Minute).ok()?.ceil() as i64;
        if minutes > SOON {
            return None;
        }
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
            block(Part::Time, 3, 0, 10),
            block(Part::Title, 1, 1, 9),
            block(Part::Aside, 0, 0, 5),
            block(Part::Marks, 1, 1, 6),
            block(Part::Chips, 2, 1, 8),
        ];
        let parts = |room| fitting(&blocks, room).iter().map(|block| block.part).collect::<Vec<_>>();
        assert_eq!(parts(10), [Part::Time, Part::Title, Part::Marks, Part::Chips]);
        assert_eq!(parts(9), [Part::Time, Part::Title, Part::Chips]);
        assert_eq!(parts(5), [Part::Time, Part::Title]);
        assert_eq!(parts(3), [Part::Time]);
        assert_eq!(height_of(&fitting(&blocks, 10)), 10);
    }

    #[test]
    fn the_sun_stands_above_the_words_in_a_large_window_and_beside_them_in_a_small_one() {
        let place = |width: i32, height: i32| place_of_sun(width - 2 * MARGIN, height - 2 - TOP, 1);
        assert_eq!(place(130, 40), Place::Above(26));
        assert_eq!(place(200, 55), Place::Above(40));
        assert_eq!(place(300, 80), Place::Above(44));
        assert_eq!(place(80, 24), Place::Beside(18));
        assert_eq!(place(118, 30), Place::Beside(24));
        assert_eq!(place(40, 60), Place::Above(16));
        assert_eq!(place(40, 12), Place::Nowhere);
    }
}
