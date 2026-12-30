use crate::bigtext;
use crate::canvas::{Area, Canvas, Ink};
use crate::chips::{Chip, chip, placed};
use crate::cockpit::{Closing, OnCockpit};
use crate::goals::{color_of, time_left_told};
use crate::keys::Act;
use crate::list::Item;
use crate::mountains::OnBigGoal;
use crate::panel::{big_number, wrapped};
use crate::range::hue_of;
use crate::screen::{Hit, RowId, Screen};
use life_core::big_goal::BigGoal;
use life_core::goal::GoalNow;
use life_core::one_thing::{Candidate, Reason};
use life_core::series::days_between;
use life_core::text::{short_length, value_text};
use life_core::today::{Entry, EntryState};

const CLOSED: &str = "The day is closed. Rest well";
const MOST_BIG_LINES: usize = 2;
const MOST_BIG_LINES_IN_A_TALL_PLACE: i32 = 4;
const ROWS_ABOVE_A_TITLE: i32 = 2;
const ROWS_OF_CHIPS: i32 = 2;
const ROOM_FOR_EVERY_CHIP: i32 = 58;
const LONGEST_BAR: i32 = 40;
const BIG_ROWS: i32 = 4;
const ROWS_FREE_ABOVE: i32 = 1;
const ROWS_FREE_BELOW: i32 = 2;

struct Page<'s> {
    area: Area,
    y: i32,
    is_large: bool,
    rows_below_the_title: i32,
    is_dense: bool,
    screen: &'s Screen,
}

impl Page<'_> {
    fn gap(&mut self) {
        self.y += 1;
    }

    fn has_row(&self) -> bool {
        self.y < self.area.bottom()
    }

    fn most_big_lines(&self) -> usize {
        let lines = (self.area.height - ROWS_ABOVE_A_TITLE - self.rows_below_the_title) / BIG_ROWS;
        lines.clamp(1, MOST_BIG_LINES_IN_A_TALL_PLACE) as usize
    }

    fn stretch_for(&mut self, title: &str) {
        let width = self.area.width as usize;
        let area = self.area;
        let stretched = Area::new(
            area.x,
            area.y - ROWS_FREE_ABOVE,
            area.width,
            area.height + ROWS_FREE_ABOVE + ROWS_FREE_BELOW,
        );
        let rows = ROWS_ABOVE_A_TITLE + self.rows_below_the_title - 1;
        let lines = ((stretched.height - rows) / BIG_ROWS).max(0) as usize;
        let is_needed = self.is_large && bigtext::wrap(title, width, self.most_big_lines()).is_none();
        if is_needed && bigtext::wrap(title, width, lines).is_some() {
            self.area = stretched;
            self.y = stretched.y;
            self.rows_below_the_title -= 1;
            self.is_dense = true;
        }
    }

    fn label(&mut self, canvas: &mut Canvas<'_, '_>, text: &str, aside: &str) {
        let palette = canvas.palette;
        let text = canvas.fit(text, self.area.width);
        let end = canvas.text(self.area.x, self.y, &text, Ink::new(palette.accent).bold());
        if end + 2 + canvas.width_of(aside) <= self.area.right() {
            canvas.right(self.area.right(), self.y, aside, Ink::new(palette.muted));
        }
        self.y += 1;
    }

    fn title(&mut self, canvas: &mut Canvas<'_, '_>, text: &str, id: &RowId, is_done: bool) {
        let palette = canvas.palette;
        let (area, start) = (self.area, self.y);
        let big = if self.is_large && !is_done {
            evenly_wrapped(text, area.width as usize, self.most_big_lines())
        } else {
            None
        };
        if let Some(lines) = big {
            self.gap();
            for line in lines {
                let to = palette.bright.mix(palette.accent, 0.55);
                big_number(canvas, area.x, self.y, &line, palette.bright, to);
                self.y += BIG_ROWS;
            }
        } else {
            if self.is_large {
                self.gap();
            }
            let ink = Ink::new(if is_done { palette.muted } else { palette.bright });
            let ink = if is_done { ink.struck() } else { ink.bold() };
            let text = if is_done { format!("×  {text}") } else { text.to_owned() };
            let mut lines = wrapped(canvas, &text, area.width);
            if lines.len() > MOST_BIG_LINES {
                let rest = lines.split_off(MOST_BIG_LINES - 1).join(" ");
                lines.push(canvas.fit(&rest, area.width));
            }
            for line in lines {
                canvas.text(area.x, self.y, &line, ink);
                self.y += 1;
            }
            if self.is_large {
                self.gap();
            }
        }
        let height = (self.y.min(area.bottom()) - start).max(1);
        self.screen.mark(Area::new(area.x, start, area.width, height), Hit::Row(id.clone()));
    }

    fn goal(&mut self, canvas: &mut Canvas<'_, '_>, goal: &GoalNow) {
        let palette = canvas.palette;
        let color = color_of(palette, goal);
        let time = time_left_told(goal.days_left);
        let steps = format!("{} of {}", value_text(goal.current, ""), value_text(goal.target, &goal.unit));
        let long = if goal.start < goal.target { format!("{steps}, {time}") } else { time.clone() };
        let title = format!("→ {}", goal.title);
        let room = self.area.width - canvas.width_of(&title) - 2;
        let aside = [long, time].into_iter().find(|aside| canvas.width_of(aside) <= room);
        let end = canvas.text(self.area.x, self.y, &canvas.fit(&title, self.area.width), Ink::new(color));
        if let Some(aside) = aside {
            canvas.text(end + 2, self.y, &aside, Ink::new(palette.muted));
        }
        let place = Area::new(self.area.x, self.y, self.area.width, 1);
        self.screen.mark(place, Hit::OnCockpit(OnCockpit::Goal(goal.reference.clone())));
        self.y += 1;
    }

    fn big_goal(&mut self, canvas: &mut Canvas<'_, '_>, goal: &BigGoal) {
        let palette = canvas.palette;
        let (title, width) = (format!("▲ {}", goal.title), self.area.width);
        let ink = Ink::new(hue_of(palette, goal.hue));
        let end = canvas.text(self.area.x, self.y, &canvas.fit(&title, width), ink);
        let told = goal.number_told().unwrap_or_default();
        if end + 2 + canvas.width_of(&told) <= self.area.right() {
            canvas.text(end + 2, self.y, &told, Ink::new(palette.muted));
        }
        let look = Hit::OnBigGoal(OnBigGoal::Look, goal.reference.clone());
        self.screen.mark(Area::new(self.area.x, self.y, width, 1), look);
        self.y += 1;
    }

    fn progress(&mut self, canvas: &mut Canvas<'_, '_>, entry: &Entry) {
        let palette = canvas.palette;
        let time = self.screen.progress_on(entry);
        let (share, told) =
            match (time.planned.filter(|planned| *planned > 0), entry.subtasks_done_and_total()) {
                (Some(planned), (parts, all)) => {
                    let told = format!("{} of {}", short_length(time.done), short_length(planned));
                    let told = match all {
                        1.. if self.is_large => format!("{told}, {parts} of {all} parts"),
                        _ => told,
                    };
                    (f64::from(time.done) / f64::from(planned), told)
                }
                (None, (done, total @ 1..)) => {
                    (done as f64 / total as f64, format!("{done} of {total} parts"))
                }
                (None, _) if time.done > 0 => {
                    let told = format!("{} of focus so far", short_length(time.done));
                    canvas.text(self.area.x, self.y, &told, Ink::new(palette.muted));
                    self.y += 1;
                    return;
                }
                (None, _) => return,
            };
        let width = (self.area.width - canvas.width_of(&told) - 2).min(LONGEST_BAR);
        canvas.bar(Area::new(self.area.x, self.y, width, 1), share, None, palette.good);
        canvas.text(self.area.x + width + 2, self.y, &told, Ink::new(palette.muted));
        self.y += 1;
    }

    fn chips(&mut self, canvas: &mut Canvas<'_, '_>, chips: Vec<Chip>) {
        for row in placed(canvas, chips, self.area.width) {
            if !self.has_row() {
                break;
            }
            for (x, chip) in row {
                if x + chip.width(canvas) <= self.area.width {
                    chip.paint(canvas, self.area.x + x, self.y, self.screen);
                }
            }
            self.y += 1;
        }
    }

    fn candidates(&mut self, canvas: &mut Canvas<'_, '_>, candidates: &[Candidate], kept_free: i32) {
        let rows = candidates.len() as i32;
        let room = self.area.bottom() - self.y - kept_free;
        let gap = i32::from(self.is_large && room >= rows * 3);
        let id = |candidate: &Candidate| RowId::Candidate(candidate.task.reference.clone());
        let told = candidates.iter().position(|one| self.screen.is_selected(&id(one))).unwrap_or(0);
        for (at, candidate) in candidates.iter().enumerate() {
            let height = if room >= rows * 2 || at == told { 2 } else { 1 };
            if self.y + height + kept_free > self.area.bottom() {
                break;
            }
            let place = Area::new(self.area.x, self.y, self.area.width, height);
            paint_candidate(canvas, place, self.screen, candidate);
            self.y += height + gap;
        }
    }
}

fn evenly_wrapped(text: &str, width: usize, most_lines: usize) -> Option<Vec<String>> {
    let widest = bigtext::wrap(text, width, most_lines)?;
    let narrower = (1..width).rev().map_while(|limit| bigtext::wrap(text, limit, widest.len()));
    Some(narrower.last().unwrap_or(widest))
}

fn paint_candidate(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen, candidate: &Candidate) {
    let palette = canvas.palette;
    let task = &candidate.task;
    let id = RowId::Candidate(task.reference.clone());
    let is_chosen = screen.is_selected(&id);
    let around = Area::new(place.x - 2, place.y, place.width + 2, place.height);
    let paper = if is_chosen { palette.selection } else { palette.base };
    if is_chosen {
        canvas.fill(around, paper);
        for row in around.y..around.bottom() {
            canvas.text(around.x, row, "▎", Ink::new(palette.accent));
        }
    }
    let before = canvas.legible_on(Some(paper));
    canvas.text(place.x, place.y, "☆", Ink::new(palette.accent));
    let room = place.width - 4;
    canvas.text(place.x + 3, place.y, &canvas.fit(&task.text, room), Ink::new(palette.bright).bold());
    if place.height > 1 {
        let is_late = matches!(candidate.reason, Reason::Late(_) | Reason::StepOfALateGoal);
        let ink = Ink::new(if is_late { palette.warn } else { palette.muted });
        canvas.text(
            place.x + 3,
            place.y + 1,
            &canvas.fit(&candidate.told(&screen.data, screen.day_to_choose_for()), room),
            ink,
        );
    }
    canvas.legible_on(before);
    screen.mark(around, Hit::OnCockpit(OnCockpit::Choose(task.reference.clone())));
}

fn question(screen: &Screen) -> &'static str {
    if screen.is_closing() { "What is tomorrow's one thing?" } else { "What is the one thing today?" }
}

pub fn title_of_the_list(screen: &Screen) -> String {
    match screen.closing() {
        _ if screen.cockpit.shows_the_one_thing.get() => "Today".to_owned(),
        Some(Closing::Things(count)) => format!("Close the day: {count} left"),
        Some(Closing::Closed) => CLOSED.to_owned(),
        None if screen.is_day_closed() => CLOSED.to_owned(),
        _ if screen.is_offering() && !screen.candidates().is_empty() => question(screen).to_owned(),
        _ => "Today".to_owned(),
    }
}

pub fn items(screen: &Screen) -> Vec<Item<'_>> {
    if screen.cockpit.shows_the_one_thing.get() || !screen.is_offering() {
        return Vec::new();
    }
    let row = |candidate: Candidate| {
        Item::row(RowId::Candidate(candidate.task.reference.clone()), move |canvas, line| {
            paint_candidate(canvas, line, screen, &candidate);
        })
    };
    let mut items: Vec<Item<'_>> = screen.candidates().into_iter().map(row).collect();
    if !items.is_empty() {
        items.extend([Item::Gap, Item::Heading("Today".to_owned())]);
    }
    items
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, is_large: bool) {
    let mut page =
        Page { area, y: area.y, is_large, rows_below_the_title: ROWS_OF_CHIPS, is_dense: false, screen };
    match screen.closing() {
        Some(Closing::Things(count)) => paint_thing_left(canvas, &mut page, count),
        Some(Closing::Choosing) => paint_question(canvas, &mut page),
        Some(Closing::Closed) => paint_closed(canvas, &mut page),
        None if screen.is_day_closed() => paint_closed(canvas, &mut page),
        None => match screen.main_thing().filter(|_| !screen.is_offering()) {
            Some(entry) => paint_main(canvas, &mut page, entry),
            None => paint_question(canvas, &mut page),
        },
    }
}

fn close_chip(screen: &Screen) -> Option<Chip> {
    screen.can_close_the_day().then(|| chip("E", "Close the day", Hit::Key(Act::CloseDay)))
}

fn keep_chip(screen: &Screen) -> Option<Chip> {
    screen.is_replacing().then(|| chip("Esc", "keep it", Hit::Key(Act::Close)))
}

fn paint_main(canvas: &mut Canvas<'_, '_>, page: &mut Page<'_>, entry: &Entry) {
    let screen = page.screen;
    let id = RowId::Entry(entry.reference.clone());
    let is_done = entry.state == EntryState::Done;
    let goal = entry.goal.as_deref().and_then(|goal| screen.goal(goal));
    let time = screen.progress_on(entry);
    let has_progress = time.planned.is_some() || time.done > 0 || !entry.subtasks.is_empty();
    let big_goal = screen.data.big_goals.of_task(entry).filter(|_| goal.is_none() || page.is_large);
    page.rows_below_the_title +=
        i32::from(goal.is_some()) + i32::from(big_goal.is_some()) + if has_progress { 2 } else { 0 };
    if !is_done {
        page.stretch_for(&entry.text);
    }
    page.label(canvas, if is_done { "The one thing is done" } else { "The one thing today" }, "");
    page.title(canvas, &entry.text, &id, is_done);
    if let Some(goal) = goal {
        page.goal(canvas, goal);
    }
    if let Some(goal) = big_goal {
        page.big_goal(canvas, goal);
    }
    let is_chosen = screen.is_selected(&id);
    let key = |key: &'static str| if is_chosen { key } else { "" };
    let mut chips = Vec::new();
    if !is_done {
        if !page.is_dense && (page.is_large || page.y + 3 <= page.area.bottom()) {
            page.gap();
        }
        page.progress(canvas, entry);
        chips.push(chip(key("f"), "focus", Hit::OnCockpit(OnCockpit::Focus)).first());
        chips.push(chip(key("Space"), "done", Hit::OnCockpit(OnCockpit::Done)));
    }
    if page.y + 2 <= page.area.bottom() {
        page.gap();
    }
    let another =
        chip(if is_done { "" } else { key("!") }, "another one", Hit::OnCockpit(OnCockpit::Another));
    chips.push(another);
    match close_chip(screen) {
        Some(close) if page.area.width >= ROOM_FOR_EVERY_CHIP => chips.push(close),
        Some(close) => {
            chips.pop();
            if !is_done {
                chips.remove(0);
            }
            chips.push(close);
        }
        None => {}
    }
    page.chips(canvas, chips);
}

fn paint_question(canvas: &mut Canvas<'_, '_>, page: &mut Page<'_>) {
    let screen = page.screen;
    page.label(canvas, question(screen), "");
    page.gap();
    let candidates = screen.candidates();
    let is_closing = screen.is_closing();
    if candidates.is_empty() {
        let text = match () {
            () if is_closing => "Nothing is waiting for tomorrow.",
            () if screen.has_a_project_to_ask_about() => "No task is left for today.",
            () => "Nothing is waiting for you.",
        };
        canvas.text(page.area.x, page.y, &canvas.fit(text, page.area.width), Ink::new(canvas.palette.text));
        page.y += 2;
        let mut chips = vec![chip("a", "type it", Hit::Key(Act::Add)).first()];
        if is_closing {
            chips.push(chip("Esc", "back", Hit::Key(Act::Close)));
        } else if let Some(goal) = screen.goal_without_a_step() {
            let does = Hit::OnCockpit(OnCockpit::StepTo(goal.reference.clone()));
            let named = chip("", format!("first step to {}", goal.title), does.clone());
            let room = page.area.width - chips[0].width(canvas) - 2;
            let is_short = named.width(canvas) <= room;
            chips.push(if is_short { named } else { chip("", "first step to a goal", does) });
        }
        chips.extend(keep_chip(screen));
        chips.extend(close_chip(screen));
        page.chips(canvas, chips);
        return;
    }
    page.candidates(canvas, &candidates, 1);
    if page.y + 2 <= page.area.bottom() && page.is_large {
        page.gap();
    }
    let is_on_one = matches!(screen.selected(), Some(RowId::Candidate(_)));
    let mut chips = Vec::new();
    if is_on_one {
        chips.push(chip("!", "choose", Hit::Key(Act::Star)).first());
    }
    chips.extend(keep_chip(screen));
    if is_closing {
        chips.push(chip("Esc", "not now", Hit::Key(Act::Close)));
    } else {
        chips.extend(close_chip(screen));
    }
    if page.is_large || chips.len() < 2 {
        chips.push(chip("a", "type it", Hit::Key(Act::Add)));
    }
    page.chips(canvas, chips);
}

fn paint_thing_left(canvas: &mut Canvas<'_, '_>, page: &mut Page<'_>, count: usize) {
    let screen = page.screen;
    page.label(canvas, "Close the day", &format!("{count} left"));
    let Some(id) = screen.selected() else { return };
    let Some(entry) = screen.entry_named_by(id).and_then(|reference| screen.entry(reference)) else { return };
    page.rows_below_the_title = 3;
    page.title(canvas, &entry.text, id, false);
    let goal = entry.goal.as_deref().and_then(|goal| screen.goal(goal));
    match goal {
        Some(goal) => page.goal(canvas, goal),
        None => {
            let planned = entry.final_day().map(|day| days_between(day, screen.data.today.day));
            let when = match planned {
                Some(1) => "from yesterday".to_owned(),
                Some(days @ 2..) => format!("from {days} days ago"),
                _ => "planned for today".to_owned(),
            };
            canvas.text(page.area.x, page.y, &when, Ink::new(canvas.palette.muted));
            page.y += 1;
        }
    }
    page.gap();
    let last = if entry.is_repeating() {
        chip("n", "skip once", Hit::Key(Act::Skip))
    } else {
        chip("dd", "drop", Hit::Key(Act::Drop))
    };
    let chips = vec![
        chip(">", "tomorrow", Hit::Key(Act::Tomorrow)).first(),
        chip("Space", "done", Hit::Key(Act::Toggle)),
        chip("m", "other day", Hit::Key(Act::Move)),
        last,
        chip("Esc", "later", Hit::Key(Act::Close)),
    ];
    page.chips(canvas, chips);
}

fn paint_closed(canvas: &mut Canvas<'_, '_>, page: &mut Page<'_>) {
    let screen = page.screen;
    page.label(canvas, CLOSED, "");
    page.gap();
    if let Some(entry) = screen.is_tomorrow_chosen() {
        canvas.text(page.area.x, page.y, "Tomorrow", Ink::new(canvas.palette.muted));
        page.y += 1;
        let text = canvas.fit(&format!("★ {}", entry.text), page.area.width);
        canvas.text(page.area.x, page.y, &text, Ink::new(canvas.palette.bright).bold());
        page.y += 1;
        if let Some(goal) = entry.goal.as_deref().and_then(|goal| screen.goal(goal)) {
            page.goal(canvas, goal);
        }
    }
    if screen.is_tomorrow_chosen().is_none() {
        page.chips(canvas, vec![chip("E", "choose tomorrow's one thing", Hit::Key(Act::CloseDay)).first()]);
    }
}
