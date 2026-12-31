use crate::canvas::{Area, Canvas, Ink};
use crate::goals::color_of;
use crate::habits::{OnHabit, Shelf, mark_of};
use crate::pages::tasks::day_shown;
use crate::screen::{Hit, RowId, Screen};
use crate::theme::{Palette, Rgb};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::habit::{Beside, HabitDay, PartOfDay};
use life_core::series::days_between;
use life_core::text::short_length;
use life_core::today::{Entry, EntryState, EntryType, HabitToday};

const SCROLL_MARGIN: i32 = 2;
const ROOM_FOR_FACTS: i32 = 48;
const LEAST_GOAL: i32 = 8;
const LEAST_BESIDE_A_GOAL: i32 = 14;
const INDENT: i32 = 3;
const LEAST_TITLE: i32 = 10;
const ROOM_FOR_DAYS: i32 = 40;

pub type Paint<'a> = Box<dyn Fn(&mut Canvas<'_, '_>, Area) + 'a>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ListPlace {
    x: i32,
    y: i32,
    day: Date,
}

impl ListPlace {
    pub fn of(area: Area, screen: &Screen) -> Self {
        Self { x: area.x, y: area.y, day: screen.data.journal.day }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scrolled {
    offset: i32,
    furthest: i32,
    selected: Option<RowId>,
    is_free: bool,
}

impl Scrolled {
    fn settled(
        before: Option<Self>,
        selected: Option<&RowId>,
        chosen: Option<(i32, i32)>,
        (height, furthest): (i32, i32),
    ) -> Self {
        let is_new = before.is_none();
        let before = before.unwrap_or_default();
        let is_free = before.is_free && before.selected.as_ref() == selected;
        let margin = SCROLL_MARGIN.min((height - 1).max(0) / 2);
        let offset = before.offset.min(furthest);
        let offset = match chosen.filter(|_| !is_free) {
            Some((_, end)) if is_new || end > offset + height => end - height + margin,
            Some((start, _)) if start < offset => start - margin,
            _ => offset,
        };
        Self { offset: offset.clamp(0, furthest), furthest, selected: selected.cloned(), is_free }
    }

    fn showing(self, (start, end): (i32, i32), height: i32, total: i32) -> Self {
        let furthest = (total - height).max(0);
        let offset = self.offset.max(end - height).min(start).clamp(0, furthest);
        Self { offset, furthest, is_free: true, ..self }
    }

    pub fn rows_below(&self) -> i32 {
        self.furthest - self.offset
    }

    pub fn offset(&self) -> i32 {
        self.offset
    }

    pub fn turn(&mut self, by: i32) {
        self.offset = (self.offset + by).clamp(0, self.furthest);
        self.is_free = true;
    }
}

pub enum Item<'a> {
    Gap,
    Heading(String),
    Named(String),
    Row { id: RowId, height: i32, paint: Paint<'a> },
    Block { height: i32, paint: Paint<'a> },
}

impl<'a> Item<'a> {
    pub fn row(id: RowId, paint: impl Fn(&mut Canvas<'_, '_>, Area) + 'a) -> Self {
        Self::Row { id, height: 1, paint: Box::new(paint) }
    }

    pub fn tall(id: RowId, height: i32, paint: impl Fn(&mut Canvas<'_, '_>, Area) + 'a) -> Self {
        Self::Row { id, height, paint: Box::new(paint) }
    }

    pub fn block(height: i32, paint: impl Fn(&mut Canvas<'_, '_>, Area) + 'a) -> Self {
        Self::Block { height, paint: Box::new(paint) }
    }

    fn height(&self) -> i32 {
        match self {
            Self::Gap | Self::Heading(_) | Self::Named(_) => 1,
            Self::Row { height, .. } | Self::Block { height, .. } => *height,
        }
    }
}

pub fn bring_into_view(screen: &Screen, area: Area, block: (i32, i32), total: i32) -> i32 {
    let own = ListPlace::of(area, screen);
    let before = screen.scrolled(own).unwrap_or_default();
    let scrolled = Scrolled { selected: screen.selected().cloned(), ..before };
    let scrolled = scrolled.showing(block, area.height, total);
    let offset = scrolled.offset;
    screen.keep_scrolled(own, scrolled);
    offset
}

pub fn height(items: &[Item<'_>]) -> i32 {
    items.iter().map(Item::height).sum()
}

fn chosen_part(items: &[Item<'_>], is_chosen: impl Fn(&RowId) -> bool) -> (Option<(i32, i32)>, i32) {
    let mut chosen = None;
    let mut total = 0;
    for item in items {
        let start = total;
        total += item.height();
        if matches!(item, Item::Row { id, .. } if is_chosen(id)) {
            chosen = Some((start, total));
        }
    }
    (chosen, total)
}

fn placed(screen: &Screen, area: Area, chosen: Option<(i32, i32)>, total: i32) -> Scrolled {
    let furthest = (total - area.height).max(0);
    let before = screen.scrolled(ListPlace::of(area, screen));
    Scrolled::settled(before, screen.selected(), chosen, (area.height, furthest))
}

pub fn offset_in(screen: &Screen, area: Area, items: &[Item<'_>]) -> i32 {
    let (chosen, total) = chosen_part(items, |id| screen.is_selected(id));
    placed(screen, area, chosen, total).offset
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, items: &[Item<'_>]) {
    paint_with_place(canvas, area, screen, items, None);
}

pub fn paint_with_place(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    items: &[Item<'_>],
    place: Option<&RowId>,
) {
    if area.height < 1 {
        return;
    }
    let is_chosen = |id: &RowId| screen.is_selected(id) || place == Some(id);
    let (chosen, total) = chosen_part(items, is_chosen);
    let offset = settle(screen, area, chosen, total);
    let mut y = area.y - offset;
    for item in items {
        let line = Area::new(area.x, y, area.width, item.height());
        y = line.bottom();
        if line.y < area.y || line.bottom() > area.bottom() {
            continue;
        }
        match item {
            Item::Gap => {}
            Item::Block { paint, .. } => paint(canvas, line),
            Item::Heading(text) => {
                canvas.hint(line.x, line.y, &canvas.fit(text, line.width), Ink::new(canvas.palette.muted));
            }
            Item::Named(text) => {
                canvas.text(line.x, line.y, &canvas.fit(text, line.width), Ink::new(canvas.palette.muted));
            }
            Item::Row { id, paint, .. } => {
                let around = Area::new(line.x - 2, line.y, line.width + 4, line.height);
                let palette = canvas.palette;
                let mut paper = None;
                if screen.is_selected(id) {
                    paper = Some(palette.selection);
                    canvas.fill(around, canvas.palette.selection);
                    for row in around.y..around.bottom() {
                        canvas.text(around.x, row, "▎", Ink::new(canvas.palette.accent));
                    }
                } else if is_chosen(id) {
                    let quiet = palette.selection.mix(palette.raised, 0.55);
                    canvas.fill(around, quiet);
                    paper = Some(quiet);
                }
                let before = canvas.legible_on(paper);
                if paper.is_none() {
                    canvas.legible_on(before);
                }
                paint(canvas, line);
                canvas.legible_on(before);
                screen.mark_row(around, id.clone());
            }
        }
    }
    frame(canvas, screen, area, total);
}

pub fn settle(screen: &Screen, area: Area, chosen: Option<(i32, i32)>, total: i32) -> i32 {
    let own = ListPlace::of(area, screen);
    let scrolled = placed(screen, area, chosen, total);
    let (offset, furthest) = (scrolled.offset, scrolled.furthest);
    screen.keep_scrolled(own, scrolled);
    let page = (area.height - SCROLL_MARGIN).max(1);
    for (is_shown, y, by) in [(offset > 0, area.y, -page), (offset < furthest, area.bottom() - 1, page)] {
        if is_shown {
            screen.mark(Area::new(area.right(), y, 2, 1), Hit::Turn(own, by));
        }
    }
    offset
}

pub fn frame(canvas: &mut Canvas<'_, '_>, screen: &Screen, area: Area, total: i32) {
    let own = ListPlace::of(area, screen);
    let offset = screen.scrolled(own).unwrap_or_default().offset;
    let muted = Ink::new(canvas.palette.muted);
    if offset > 0 {
        canvas.right(area.right() + 2, area.y, "↑", muted);
    }
    if offset < (total - area.height).max(0) {
        canvas.right(area.right() + 2, area.bottom() - 1, "↓", muted);
    }
    screen.mark(Area::new(area.x - 2, area.y, area.width + 4, area.height), Hit::List(own));
}

pub fn entry_items<'a>(screen: &'a Screen, entries: &'a [Entry], empty: &str) -> Vec<Item<'a>> {
    let mut items = Vec::new();
    let mut last_type = None;
    for entry in entries.iter().filter(|entry| screen.is_listed_here(entry)) {
        if last_type.is_some_and(|last| last != entry.entry_type) && !screen.is_on_cockpit() {
            items.push(Item::Gap);
        }
        last_type = Some(entry.entry_type);
        items.push(Item::row(RowId::Entry(entry.reference.clone()), move |canvas, line| {
            paint_entry(canvas, line, screen, entry);
        }));
        items.extend(nested(entry).filter(|_| !screen.is_on_cockpit()).map(|subtask| {
            Item::row(RowId::Entry(subtask.reference.clone()), move |canvas, line| {
                paint_subtask(canvas, line, screen, subtask);
            })
        }));
    }
    if items.is_empty() {
        items.push(Item::Heading(empty.to_owned()));
    }
    items
}

pub fn nested(entry: &Entry) -> impl Iterator<Item = &Entry> {
    let is_open = entry.state == EntryState::Open;
    entry.subtasks.iter().filter(move |subtask| is_open && !subtask.stands_alone())
}

pub fn leftover_items(screen: &Screen) -> Vec<Item<'_>> {
    let leftovers = &screen.data.today.leftovers;
    if leftovers.is_empty() {
        return Vec::new();
    }
    let is_chosen = matches!(screen.selected(), Some(RowId::Leftover(_)));
    let keys = if is_chosen { ": t today, > tomorrow, dd drop" } else { "" };
    let mut items = vec![Item::Gap, Item::Heading(format!("Left from earlier{keys}"))];
    items.extend(leftovers.iter().map(|entry| {
        Item::row(RowId::Leftover(entry.reference.clone()), move |canvas, line| {
            paint_leftover(canvas, line, screen, entry);
        })
    }));
    items
}

fn habit_days_shown(screen: &Screen, habit: &HabitToday, width: i32) -> usize {
    match width {
        _ if screen.is_on_cockpit() && width < ROOM_FOR_DAYS => 0,
        ROOM_FOR_FACTS.. if screen.is_on_journal() => habit.recent.len(),
        64.. => habit.recent.len(),
        _ => 7,
    }
}

pub fn habit_heading(screen: &Screen) -> Option<Item<'_>> {
    let habit = screen.data.today.habits.first()?;
    Some(Item::block(1, move |canvas, line| {
        let palette = canvas.palette;
        canvas.text(line.x, line.y, "Habits", Ink::new(palette.muted));
        let mut end = line.right() - canvas.width_of(&habit_count(habit)) - 2;
        for back in 0..habit_days_shown(screen, habit, line.width) {
            let day = habit.seen_on.saturating_sub((back as i64).days());
            let letter = &day.strftime("%a").to_string()[..1];
            let ink = if back == 0 { Ink::new(palette.accent).bold() } else { Ink::new(palette.muted) };
            end = canvas.right(end, line.y, letter, ink) - 1;
        }
    }))
}

fn habit_count(habit: &HabitToday) -> String {
    format!("{}/{}", habit.done_this_week, habit.per_week)
}

pub fn habit_items(screen: &Screen) -> Vec<Item<'_>> {
    let mut items = Vec::new();
    for habit in &screen.data.today.habits {
        if let Some(part) = screen.starts_a_part(habit) {
            if !items.is_empty() {
                items.push(Item::Gap);
            }
            items.push(Item::Heading(PartOfDay::title(part).to_owned()));
        }
        items.push(Item::row(RowId::Habit(habit.reference.clone()), move |canvas, line| {
            paint_habit(canvas, line, screen, habit);
        }));
    }
    items
}

pub fn resting_items(screen: &Screen) -> Vec<Item<'_>> {
    let resting = &screen.data.today.resting;
    if resting.is_empty() {
        return Vec::new();
    }
    let is_open = screen.habits.is_open(Shelf::Habits);
    let mut items = vec![Item::Gap, shelf_item(Shelf::Habits, format!("{} at rest", resting.len()), is_open)];
    let shown = resting.iter().filter(|_| is_open);
    items.extend(shown.map(|habit| {
        Item::row(RowId::Habit(habit.reference.clone()), move |canvas, line| {
            let muted = Ink::new(canvas.palette.muted);
            let end = canvas.right(line.right(), line.y, habit.state.name(), muted) - 2;
            canvas.text(line.x + 3, line.y, &canvas.fit(&habit.title, end - line.x - 3), muted);
        })
    }));
    items
}

pub fn shelf_item(shelf: Shelf, text: String, is_open: bool) -> Item<'static> {
    Item::row(RowId::Shelf(shelf), move |canvas, line| {
        let muted = Ink::new(canvas.palette.muted);
        canvas.text(line.x, line.y, if is_open { "▾" } else { "▸" }, muted);
        canvas.text(line.x + 3, line.y, &canvas.fit(&text, line.width - 3), muted);
    })
}

fn mark_box(screen: &Screen, line: Area, entry: &Entry) {
    screen.mark(Area::new(line.x - 1, line.y, 3, 1), Hit::Box(entry.reference.clone()));
}

pub fn paint_entry(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, entry: &Entry) {
    let palette = canvas.palette;
    let sweep = screen.sweep_of(&RowId::Entry(entry.reference.clone()));
    let done = entry.state == EntryState::Done;
    let is_over = screen.is_over_already(entry);
    let (mark, mark_ink) = match entry.entry_type {
        _ if done => ("×", Ink::new(palette.good)),
        EntryType::Event if entry.expected || is_over => ("○", Ink::new(palette.muted)),
        EntryType::Task if entry.expected => ("•", Ink::new(palette.muted)),
        EntryType::Event => ("○", Ink::new(palette.cool)),
        EntryType::Note => ("–", Ink::new(palette.muted)),
        EntryType::Task if entry.top => ("★", Ink::new(palette.accent)),
        EntryType::Task => match entry.priority {
            Some(priority) => ("!", Ink::new(palette.of_priority(priority)).bold()),
            None => ("•", Ink::new(palette.bright).bold()),
        },
    };
    canvas.text(line.x, line.y, mark, mark_ink);
    if entry.entry_type != EntryType::Note {
        mark_box(screen, line, entry);
    }
    let mut x = line.x + INDENT;
    if let Some(time) = &entry.time {
        let ink = Ink::new(if done || entry.expected || is_over { palette.muted } else { palette.cool });
        let end = entry.ends_at().filter(|_| !screen.is_on_the_goals_page() && !screen.is_on_cockpit());
        x = canvas.text(x, line.y, &time_text(time, end), ink) + 2;
    }
    let mut end = line.right();
    let has_room = line.width >= ROOM_FOR_FACTS;
    let notes = if has_room || !screen.is_on_the_goals_page() { notes(screen, entry) } else { String::new() };
    if line.width >= ROOM_FOR_FACTS || screen.is_on_the_goals_page() {
        let title = x + canvas.width_of(&entry.text);
        let wanted = title + canvas.width_of(&notes) + 4;
        let least = match screen.is_on_cockpit() {
            true => (title + 2).min(line.right() - line.width / 3),
            false => wanted.min(line.right() - line.width / 3),
        };
        for (at, (text, ink)) in facts(canvas.palette, screen, entry, done).into_iter().enumerate() {
            let room = match screen.is_on_cockpit() {
                true if at == 0 => (end - title - 2).clamp(line.width / 3, line.width * 3 / 5),
                _ => line.width / 3,
            };
            let text = canvas.fit(&text, room);
            let is_aside = at > 0 && (screen.is_on_the_goals_page() || screen.is_on_cockpit());
            let least = if is_aside { wanted } else { least };
            if end - canvas.width_of(&text) < least {
                break;
            }
            end = canvas.right(end, line.y, &text, ink) - 2;
        }
    }
    let width_of_title = canvas.width_of(&entry.text);
    let is_too_long = |notes: &str, end: i32| width_of_title + notes.chars().count() as i32 + 2 > end - x;
    let notes = if (screen.is_on_cockpit() || screen.is_on_projects()) && is_too_long(&notes, end) {
        String::new()
    } else {
        notes
    };
    let goal = goal_of(palette, screen, entry)
        .filter(|_| screen.is_on_projects() && end - x >= LEAST_BESIDE_A_GOAL)
        .map(|(goal, ink)| {
            let left = end - x - canvas.width_of(&entry.text) - 2;
            let goal = goal_within(canvas, &goal, left.min(line.width / 2));
            end = canvas.right(end, line.y, &goal, ink) - 2;
            goal
        });
    let notes = if goal.is_some() && is_too_long(&notes, end) { String::new() } else { notes };
    let room_for_text = end - x - if notes.is_empty() { 0 } else { canvas.width_of(&notes) + 2 };
    let open_ink = match entry.entry_type {
        EntryType::Note => Ink::new(palette.text).italic(),
        _ if entry.expected || is_over => Ink::new(palette.muted),
        _ if entry.top => Ink::new(palette.bright).bold(),
        _ => Ink::new(palette.text),
    };
    let done_ink = Ink::new(palette.muted).struck();
    let text = canvas.fit(&entry.text, room_for_text);
    let crossed = if done { sweep.unwrap_or(1.0) } else { 0.0 };
    let split = (text.chars().count() as f32 * crossed).round() as usize;
    let (before, after): (String, String) =
        (text.chars().take(split).collect(), text.chars().skip(split).collect());
    let x = canvas.text(x, line.y, &before, done_ink);
    let x = canvas.text(x, line.y, &after, open_ink);
    canvas.text(x + 2, line.y, &notes, Ink::new(palette.muted));
}

pub fn time_text(start: &str, end: Option<String>) -> String {
    end.map_or_else(|| start.to_owned(), |end| format!("{start}–{end}"))
}

pub const REPEATS: &str = "↻";

fn notes(screen: &Screen, entry: &Entry) -> String {
    let last = entry
        .last_day
        .filter(|_| !screen.is_on_the_goals_page())
        .map(|last| last.strftime("to %a %-d %b").to_string());
    last.into_iter().chain(every_note(screen, entry)).collect::<Vec<_>>().join("  ")
}

pub fn every_note(screen: &Screen, entry: &Entry) -> Vec<String> {
    let mut notes = Vec::new();
    if let (done, total @ 1..) = entry.subtasks_done_and_total() {
        notes.push(format!("{done}/{total}"));
    }
    if entry.time.is_none() {
        notes.extend(length_note(screen, entry));
    }
    if entry.details.is_some() {
        notes.push("≡".to_owned());
    }
    if entry.comes_from_a_series() {
        notes.push(REPEATS.to_owned());
    }
    match entry.snooze.filter(|moment| *moment > screen.now) {
        Some(moment) if moment.date() == screen.now.date() => {
            notes.push(moment.strftime("♪ %H:%M").to_string());
        }
        Some(moment) => notes.push(moment.strftime("♪ %a %H:%M").to_string()),
        None if !entry.remind.is_empty() && entry.state == EntryState::Open => notes.push("♪".to_owned()),
        None => {}
    }
    notes
}

fn length_note(screen: &Screen, entry: &Entry) -> Option<String> {
    let planned = short_length(entry.minutes?);
    let done = screen.progress_on(entry).done;
    let is_open = entry.state == EntryState::Open;
    Some(if done > 0 && is_open { format!("{}/{planned}", short_length(done)) } else { planned })
}

pub fn place(palette: Palette, screen: &Screen, entry: &Entry) -> Option<(String, Ink)> {
    if let Some(parent) = entry.parent.as_deref() {
        return Some((format!("‹ {}", screen.entry(parent)?.text), Ink::new(palette.muted)));
    }
    let list = screen.data.tasks.list(entry.list.as_deref()?)?;
    Some((list.title.clone(), Ink::new(palette.of_list(list))))
}

pub fn goal_within(canvas: &Canvas<'_, '_>, goal: &str, width: i32) -> String {
    if width < LEAST_GOAL { "→".to_owned() } else { canvas.fit(goal, width) }
}

pub fn goal_of(palette: Palette, screen: &Screen, entry: &Entry) -> Option<(String, Ink)> {
    let reference = entry.goal.as_deref()?;
    let title = screen.data.today.goal_title(reference)?;
    let color = match screen.goal(reference) {
        _ if entry.state == EntryState::Done => palette.muted,
        Some(goal) => color_of(palette, goal),
        None => palette.good,
    };
    Some((format!("→ {title}"), Ink::new(color)))
}

fn facts(palette: Palette, screen: &Screen, entry: &Entry, done: bool) -> Vec<(String, Ink)> {
    let muted = Ink::new(palette.muted);
    let mut facts = Vec::new();
    if screen.is_on_the_goals_page() {
        facts.push(day_of_step(palette, screen, entry));
        facts.extend(place(palette, screen, entry));
        return facts;
    }
    let moved = entry.moved_often_told().filter(|_| !done);
    facts.extend(moved.map(|moved| (moved, Ink::new(palette.warn))));
    let is_under_its_task = entry.parent.is_some() && !entry.has_date();
    let is_under_its_project = screen.is_on_projects() && entry.parent.is_none();
    let place = place(palette, screen, entry).filter(|_| !is_under_its_task && !is_under_its_project);
    facts.extend(place.map(|(place, ink)| (place, if done { muted } else { ink })));
    if !entry.tags.is_empty() {
        let tags = entry.tags.iter().map(|tag| format!("#{tag}")).collect::<Vec<_>>().join(" ");
        facts.push((tags, muted));
    }
    if let Some((goal, ink)) = goal_of(palette, screen, entry).filter(|_| !screen.is_on_projects()) {
        let is_first = screen.is_on_cockpit();
        let ink = if is_first && entry.top && !done { ink } else { muted };
        facts.insert(if is_first { 0 } else { facts.len() }, (goal, ink));
    }
    facts
}

fn day_of_step(palette: Palette, screen: &Screen, step: &Entry) -> (String, Ink) {
    let is_today = step.day == Some(screen.data.today.day);
    match day_shown(step, screen) {
        None => ("no day".to_owned(), Ink::new(palette.muted)),
        Some((day, _)) if step.state == EntryState::Done => (day, Ink::new(palette.muted)),
        Some((day, true)) => (day, Ink::new(palette.warn)),
        Some((day, _)) => (day, Ink::new(if is_today { palette.accent } else { palette.muted })),
    }
}

fn paint_subtask(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, subtask: &Entry) {
    let inner = Area::new(line.x + INDENT, line.y, line.width - INDENT, 1);
    if subtask.state == EntryState::Open && subtask.priority.is_none() && !subtask.top {
        let palette = canvas.palette;
        canvas.text(inner.x, inner.y, "◦", Ink::new(palette.muted));
        mark_box(screen, inner, subtask);
        let notes = notes(screen, subtask);
        let x = inner.x + INDENT;
        let room = inner.right() - x - canvas.width_of(&notes) - 2;
        let x = canvas.text(x, inner.y, &canvas.fit(&subtask.text, room), Ink::new(palette.text));
        canvas.text(x + 2, inner.y, &notes, Ink::new(palette.muted));
    } else {
        paint_entry(canvas, inner, screen, subtask);
    }
}

fn paint_leftover(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, entry: &Entry) {
    let muted = Ink::new(canvas.palette.muted);
    canvas.text(line.x, line.y, "•", muted);
    mark_box(screen, line, entry);
    let age = match entry.final_day().map(|day| days_between(day, screen.data.today.day)) {
        None => "planned for this month".to_owned(),
        Some(1) => "yesterday".to_owned(),
        Some(days) => format!("{days} days ago"),
    };
    let end = canvas.right(line.right(), line.y, &age, muted) - 2;
    let repeats = if entry.comes_from_a_series() { REPEATS } else { "" };
    let room = end - line.x - 3 - if repeats.is_empty() { 0 } else { 3 };
    let x = canvas.text(line.x + 3, line.y, &canvas.fit(&entry.text, room), muted);
    canvas.text(x + 2, line.y, repeats, muted);
}

fn progress_that_fits(canvas: &Canvas<'_, '_>, habit: &HabitToday, room: i32) -> Option<String> {
    let whole = habit.progress_on(habit.seen_on)?;
    let short = whole.split_whitespace().next().unwrap_or_default().to_owned();
    let title = canvas.width_of(&habit.title);
    let fits = |text: &String, title: i32| title + 2 + canvas.width_of(text) <= room;
    if fits(&whole, title) {
        return Some(whole);
    }
    Some(short).filter(|short| fits(short, title.min(LEAST_TITLE)))
}

pub fn mark_today(habit: &HabitToday, palette: Palette) -> (&'static str, Rgb) {
    mark_on(habit.on(habit.seen_on), palette)
}

pub fn mark_on(day: HabitDay, palette: Palette) -> (&'static str, Rgb) {
    match () {
        () if day.is_done() => ("■", palette.good),
        () if day.is_partly_done() => ("▣", palette.good),
        () => ("□", palette.muted),
    }
}

fn paint_habit(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, habit: &HabitToday) {
    let palette = canvas.palette;
    let today = habit.on(habit.seen_on);
    let (mark, color) = mark_today(habit, palette);
    canvas.text(line.x, line.y, mark, Ink::new(color));
    let id = RowId::Habit(habit.reference.clone());
    screen.mark(Area::new(line.x - 1, line.y, 3, 1), Hit::OnHabit(OnHabit::Press, id.clone()));
    let strength = format!("{:>3.0}%", habit.strength * 100.0);
    let count = habit_count(habit);
    let is_tight = screen.is_on_cockpit() && line.width < ROOM_FOR_DAYS;
    let mut end = line.right();
    if !is_tight && !screen.is_on_journal() {
        end = canvas.right(end, line.y, &strength, Ink::new(palette.text)) - 2;
    }
    let has_progress = is_tight && habit.progress_on(habit.seen_on).is_some();
    if !has_progress {
        end = canvas.right(end, line.y, &count, Ink::new(palette.muted)) - 2;
    }
    let shown = habit_days_shown(screen, habit, line.width);
    let recent: Vec<HabitDay> = habit.recent_days().collect();
    for (back, day) in recent.iter().rev().take(shown).enumerate() {
        let age = back as f32 / recent.len() as f32;
        let color = match () {
            () if day.is_done() => palette.good.mix(palette.raised, age * 0.45),
            () if day.is_partly_done() => palette.good.mix(palette.raised, 0.35 + age * 0.3),
            () => palette.faint,
        };
        end = canvas.right(end, line.y, mark_of(*day), Ink::new(color)) - 1;
        if screen.is_on_goals() {
            let date = habit.seen_on.saturating_sub((back as i64).days());
            let day = RowId::HabitDay(habit.reference.clone(), date);
            screen.mark(Area::new(end, line.y, 2, 1), Hit::Row(day));
        }
    }
    let progress = progress_that_fits(canvas, habit, end - line.x - 4);
    let taken = progress.as_ref().map_or(0, |progress| canvas.width_of(progress) + 2);
    let ink = Ink::new(if habit.done_today { palette.muted } else { palette.text });
    let title = canvas.fit(&habit.title, end - line.x - 4 - taken);
    let mut x = canvas.text(line.x + 3, line.y, &title, ink) + 2;
    if let Some(progress) = progress {
        let color = if today.is_partly_done() { palette.good } else { palette.muted };
        let after = canvas.text(x, line.y, &progress, Ink::new(color));
        screen.mark(Area::new(x, line.y, after - x, 1), Hit::OnHabit(OnHabit::Type, id.clone()));
        x = after + 2;
    }
    if let Some(cue) = &habit.cue {
        let room = end - x - 1;
        if canvas.width_of(cue) <= room {
            canvas.text(x, line.y, &cue.to_lowercase(), Ink::new(palette.muted).italic());
        }
    }
    let spot = screen.habits.moving.as_ref().and_then(|moving| moving.spot.as_ref());
    if let Some((_, beside)) = spot.filter(|(target, _)| *target == habit.reference) {
        let sign = if *beside == Beside::Above { "▲" } else { "▼" };
        canvas.text(line.x - 2, line.y, sign, Ink::new(palette.accent));
    }
}
