use crate::canvas::{Area, Canvas, Ink};
use crate::screen::{RowId, Screen};
use life_core::series::days_between;
use life_core::today::{Entry, EntryState, EntryType, HabitToday};

const SCROLL_MARGIN: i32 = 2;

pub type Paint<'a> = Box<dyn Fn(&mut Canvas<'_, '_>, Area) + 'a>;

pub enum Item<'a> {
    Gap,
    Heading(String),
    Row { id: RowId, height: i32, paint: Paint<'a> },
}

impl<'a> Item<'a> {
    pub fn row(id: RowId, paint: impl Fn(&mut Canvas<'_, '_>, Area) + 'a) -> Self {
        Self::Row { id, height: 1, paint: Box::new(paint) }
    }

    pub fn tall(id: RowId, height: i32, paint: impl Fn(&mut Canvas<'_, '_>, Area) + 'a) -> Self {
        Self::Row { id, height, paint: Box::new(paint) }
    }

    fn height(&self) -> i32 {
        match self {
            Self::Gap | Self::Heading(_) => 1,
            Self::Row { height, .. } => *height,
        }
    }
}

pub fn height(items: &[Item<'_>]) -> i32 {
    items.iter().map(Item::height).sum()
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, items: &[Item<'_>]) {
    if area.height < 1 {
        return;
    }
    let mut selected_end = 0;
    let mut total = 0;
    for item in items {
        total += item.height();
        if matches!(item, Item::Row { id, .. } if screen.is_selected(id)) {
            selected_end = total;
        }
    }
    let furthest = (total - area.height).max(0);
    let offset = (selected_end - area.height + SCROLL_MARGIN).clamp(0, furthest);
    let mut y = area.y - offset;
    for item in items {
        let line = Area::new(area.x, y, area.width, item.height());
        y = line.bottom();
        if line.y < area.y || line.bottom() > area.bottom() {
            continue;
        }
        match item {
            Item::Gap => {}
            Item::Heading(text) => {
                canvas.text(line.x, line.y, &canvas.fit(text, line.width), Ink::new(canvas.palette.muted));
            }
            Item::Row { id, paint, .. } => {
                let around = Area::new(line.x - 2, line.y, line.width + 4, line.height);
                if screen.is_selected(id) {
                    canvas.fill(around, canvas.palette.selection);
                    for row in around.y..around.bottom() {
                        canvas.text(around.x, row, "▎", Ink::new(canvas.palette.accent));
                    }
                }
                paint(canvas, line);
                screen.mark_row(around, id.clone());
            }
        }
    }
    let muted = Ink::new(canvas.palette.muted);
    if offset > 0 {
        canvas.right(area.right() + 2, area.y, "↑", muted);
    }
    if offset < furthest {
        canvas.right(area.right() + 2, area.bottom() - 1, "↓", muted);
    }
}

pub fn entry_items<'a>(screen: &'a Screen, entries: &'a [Entry], empty: &str) -> Vec<Item<'a>> {
    let mut items = Vec::new();
    let mut last_type = None;
    for entry in entries {
        if last_type.is_some_and(|last| last != entry.entry_type) {
            items.push(Item::Gap);
        }
        last_type = Some(entry.entry_type);
        items.push(Item::row(RowId::Entry(entry.reference.clone()), move |canvas, line| {
            paint_entry(canvas, line, screen, entry);
        }));
    }
    if items.is_empty() {
        items.push(Item::Heading(empty.to_owned()));
    }
    items
}

pub fn leftover_items(screen: &Screen) -> Vec<Item<'_>> {
    let leftovers = &screen.data.today.leftovers;
    if leftovers.is_empty() {
        return Vec::new();
    }
    let mut items =
        vec![Item::Gap, Item::Heading("Left from earlier: t today, > tomorrow, dd drop".to_owned())];
    items.extend(leftovers.iter().map(|entry| {
        Item::row(RowId::Leftover(entry.reference.clone()), move |canvas, line| {
            paint_leftover(canvas, line, screen, entry);
        })
    }));
    items
}

pub fn habit_items(screen: &Screen) -> impl Iterator<Item = Item<'_>> {
    screen.data.today.habits.iter().map(|habit| {
        Item::row(RowId::Habit(habit.reference.clone()), move |canvas, line| paint_habit(canvas, line, habit))
    })
}

fn paint_entry(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, entry: &Entry) {
    let palette = canvas.palette;
    let sweep = screen.sweep_of(&RowId::Entry(entry.reference.clone()));
    let done = entry.state == EntryState::Done;
    let (mark, mark_ink) = match entry.entry_type {
        _ if done => ("×", Ink::new(palette.good)),
        EntryType::Event => ("○", Ink::new(palette.cool)),
        EntryType::Note => ("–", Ink::new(palette.muted)),
        EntryType::Task if entry.top => ("★", Ink::new(palette.accent)),
        EntryType::Task => ("•", Ink::new(palette.bright).bold()),
    };
    canvas.text(line.x, line.y, mark, mark_ink);
    let mut x = line.x + 3;
    if let Some(time) = &entry.time {
        let ink = Ink::new(if done { palette.muted } else { palette.cool });
        x = canvas.text(x, line.y, time, ink) + 2;
    }
    let aside = match (&entry.goal, entry.moves) {
        (_, moves) if moves >= 2 && !done => Some((format!("moved {moves} times"), Ink::new(palette.warn))),
        (Some(goal), _) => screen
            .data
            .today
            .goal_title(goal)
            .map(|title| (title.to_owned(), Ink::new(palette.muted).italic())),
        _ => None,
    };
    let mut end = line.right();
    if let Some((text, ink)) = aside
        && line.width >= 48
    {
        end = canvas.right(end, line.y, &canvas.fit(&text, line.width / 3), ink) - 2;
    }
    let open_ink = match entry.entry_type {
        EntryType::Note => Ink::new(palette.text).italic(),
        _ if entry.top => Ink::new(palette.bright).bold(),
        _ => Ink::new(palette.text),
    };
    let done_ink = Ink::new(palette.muted).struck();
    let text = canvas.fit(&entry.text, end - x);
    let crossed = if done { sweep.unwrap_or(1.0) } else { 0.0 };
    let split = (text.chars().count() as f32 * crossed).round() as usize;
    let (before, after): (String, String) =
        (text.chars().take(split).collect(), text.chars().skip(split).collect());
    let x = canvas.text(x, line.y, &before, done_ink);
    canvas.text(x, line.y, &after, open_ink);
}

fn paint_leftover(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, entry: &Entry) {
    let muted = Ink::new(canvas.palette.muted);
    canvas.text(line.x, line.y, "•", muted);
    let age = match entry.day.map(|day| days_between(day, screen.data.today.day)) {
        None => "planned for this month".to_owned(),
        Some(1) => "yesterday".to_owned(),
        Some(days) => format!("{days} days ago"),
    };
    let end = canvas.right(line.right(), line.y, &age, muted) - 2;
    canvas.text(line.x + 3, line.y, &canvas.fit(&entry.text, end - line.x - 3), muted);
}

pub fn paint_habit(canvas: &mut Canvas<'_, '_>, line: Area, habit: &HabitToday) {
    let palette = canvas.palette;
    let (mark, ink) =
        if habit.done_today { ("■", Ink::new(palette.good)) } else { ("□", Ink::new(palette.muted)) };
    canvas.text(line.x, line.y, mark, ink);
    let strength = format!("{:>3.0}%", habit.strength * 100.0);
    let count = format!("{}/{}", habit.done_this_week, habit.per_week);
    let mut end = canvas.right(line.right(), line.y, &strength, Ink::new(palette.text)) - 2;
    end = canvas.right(end, line.y, &count, Ink::new(palette.muted)) - 2;
    let shown = if line.width >= 64 { habit.recent.len() } else { 7 };
    for (back, done) in habit.recent.iter().rev().take(shown).enumerate() {
        let age = back as f32 / habit.recent.len() as f32;
        let color = if *done { palette.good.mix(palette.raised, age * 0.45) } else { palette.faint };
        end = canvas.right(end, line.y, if *done { "■" } else { "·" }, Ink::new(color)) - 1;
    }
    let ink = Ink::new(if habit.done_today { palette.muted } else { palette.text });
    let x = canvas.text(line.x + 3, line.y, &canvas.fit(&habit.title, end - line.x - 4), ink) + 2;
    if let Some(cue) = &habit.cue {
        let room = end - x - 1;
        if canvas.width_of(cue) <= room {
            canvas.text(x, line.y, &cue.to_lowercase(), Ink::new(palette.muted).italic());
        }
    }
}
