use super::small_month::{STRIP_HEIGHT, paint_month, paint_strip};
use crate::canvas::{Area, Canvas, Ink};
use crate::habits::OnHabit;
use crate::list::{self, Item, ListPlace, mark_on, mark_today};
use crate::notebook::{Notebook, Sheet, paint_ribbon};
use crate::panel::big_number;
use crate::screen::{Hit, RowId, Screen};
use jiff::civil::Date;
use life_core::calendar::{Plan, PlanKind};
use life_core::series::days_between;
use life_core::today::{Entry, EntryState, EntryType, HabitToday};

const TWO_PAGES_FROM: i32 = 108;
const LEAST_HEIGHT_FOR_TWO_PAGES: i32 = 15;
const LEAST_HEIGHT_FOR_A_BIG_DATE: i32 = 12;
const LEAST_HEIGHT_FOR_STRIP: i32 = 14;
const LEAST_HEIGHT_FOR_STRIP_BELOW: i32 = 18;
const LEAST_HEIGHT_FOR_HABITS: i32 = 17;
const LEAST_HEIGHT_FOR_TALL_WEEKS: i32 = 28;
const WIDTH_FOR_STRIP_BESIDE: i32 = 62;
const STRIP_WIDTH: i32 = 28;
const STRIP_FROM: i32 = 35;
const MOST_TASKS_AS_MARKS: usize = 12;
const PROGRESS_WIDTH: i32 = 12;
const DAY_COLUMN: i32 = 12;
const LEAST_ROWS_FOR_LATER: i32 = 4;
const DAYS_WITH_A_CLEAR_YEAR: i64 = 300;
const BETWEEN_HABITS: i32 = 3;
const ROWS_OVER_HABITS: i32 = 2;
const NOTHING_TODAY: &str = "Nothing planned yet. Press a to add the first thing.";
const NOTHING_ON_THIS_DAY: &str = "Nothing on this day. Press a to add.";
const SHORT_NOTHING: &str = "Press a to add the first thing";

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let has_two_pages = area.width >= TWO_PAGES_FROM && area.height >= LEAST_HEIGHT_FOR_TWO_PAGES;
    let book = if has_two_pages { Notebook::with_two_pages(area) } else { Notebook::with_one_page(area) };
    book.paint(canvas, |canvas| {
        let list_top = paint_day(canvas, book, screen);
        if let Some(sheet) = book.ahead {
            paint_ahead(canvas, sheet, screen);
        }
        if list_top - area.y > 3 {
            let rows = if screen.is_on_today() { 3 } else { list_top - 1 - area.y };
            let ribbon = book.ribbon(rows);
            paint_ribbon(canvas, ribbon);
            screen.mark(ribbon, Hit::Today);
        }
    });
}

struct Contents<'a> {
    items: Vec<Item<'a>>,
    sections: Vec<(&'static str, i32)>,
}

impl<'a> Contents<'a> {
    fn begin(&mut self, name: &'static str) {
        self.sections.push((name, list::height(&self.items)));
    }

    fn of(screen: &'a Screen, width: i32, has_side: bool) -> Self {
        let (today, journal) = (&screen.data.today, &screen.data.journal);
        let is_on_today = screen.is_on_today();
        let (entries, empty) = if is_on_today {
            (&today.entries, NOTHING_TODAY)
        } else {
            (&journal.entries, NOTHING_ON_THIS_DAY)
        };
        let empty = if width < empty.len() as i32 { SHORT_NOTHING } else { empty };
        let mut contents = Self { items: list::entry_items(screen, entries, empty), sections: Vec::new() };
        contents.items.extend(due_items(screen));
        if is_on_today && !today.leftovers.is_empty() {
            contents.begin("Left from earlier");
            contents.items.extend(list::leftover_items(screen));
        }
        if is_on_today && !today.habits.is_empty() {
            contents.begin("Habits");
            contents.items.push(Item::Gap);
            contents.items.extend(list::habit_heading(screen));
            contents.items.extend(list::habit_items(screen));
        }
        let past = screen.habits_of_the_past_day();
        if !past.is_empty() {
            contents.begin("Habits");
            contents.items.extend([Item::Gap, Item::Heading("Habits".to_owned())]);
            contents.items.extend(past.into_iter().map(|habit| past_habit_item(screen, habit)));
        }
        if !has_side && !screen.later().is_empty() {
            contents.begin("Later");
            contents.items.extend([Item::Gap, Item::Heading("Later".to_owned())]);
            contents.items.extend(later_items(screen));
        }
        contents
    }

    fn shows_habits(&self, offset: i32, height: i32) -> bool {
        let mut starts =
            self.sections.iter().skip_while(|(name, _)| *name != "Habits").map(|(_, start)| *start);
        let Some(start) = starts.next() else { return false };
        let end = starts.next().unwrap_or(list::height(&self.items));
        start + ROWS_OVER_HABITS < offset + height && offset < end
    }

    fn below(&self, last_row: i32) -> Vec<&'static str> {
        self.sections.iter().filter(|(_, start)| *start >= last_row).map(|(name, _)| *name).collect()
    }
}

fn paint_day(canvas: &mut Canvas<'_, '_>, book: Notebook, screen: &Screen) -> i32 {
    let page = book.day.text();
    let has_side = book.ahead.is_some();
    let has_big_date = page.height >= LEAST_HEIGHT_FOR_A_BIG_DATE;
    let is_strip_beside = page.width >= WIDTH_FOR_STRIP_BESIDE;
    let least = if is_strip_beside { LEAST_HEIGHT_FOR_STRIP } else { LEAST_HEIGHT_FOR_STRIP_BELOW };
    let has_strip = !has_side && page.height >= least;
    let mut top = page.y;
    if has_big_date {
        let room = if has_strip && is_strip_beside { STRIP_FROM - 3 } else { page.width - 2 };
        paint_date(canvas, Area::new(page.x, page.y + 1, room, 3), screen);
        top = page.y + if has_side { 6 } else { 5 };
        if has_strip && is_strip_beside {
            paint_strip(
                canvas,
                Area::new(page.x + STRIP_FROM, page.y + 1, STRIP_WIDTH, STRIP_HEIGHT),
                screen,
            );
        } else if has_strip {
            paint_strip(canvas, Area::new(page.x, top, page.width, STRIP_HEIGHT), screen);
            top += STRIP_HEIGHT + 1;
        }
    } else {
        paint_date_in_a_line(canvas, Area::new(page.x, page.y, page.width, 1), screen);
        top += 1;
    }
    let has_number = page.height >= LEAST_HEIGHT_FOR_STRIP;
    let has_habits = !has_side
        && page.height >= LEAST_HEIGHT_FOR_HABITS
        && screen.is_on_today()
        && !screen.data.today.habits.is_empty();
    let number = page.bottom() - 2;
    let contents = Contents::of(screen, page.width, has_side);
    let whole = if has_number { number - 1 } else { page.bottom() };
    let list = Area::new(page.x, top, page.width, whole - top);
    let offset = list::offset_in(screen, list, &contents.items);
    let has_habits = has_habits && !contents.shows_habits(offset, list.height);
    let list = Area { height: list.height - i32::from(has_habits), ..list };
    list::paint(canvas, list, screen, &contents.items);
    let used = list::height(&contents.items);
    if used < list.height {
        let free = Area::new(list.x, list.y + used, list.width, list.height - used);
        screen.mark(free, Hit::AddHere);
    }
    if has_habits {
        paint_habit_line(canvas, Area::new(page.x, number - 1, page.width, 1), screen);
    }
    if has_number {
        let day = screen.data.journal.day;
        let told = format!("{} of {}", day.day_of_year(), day.days_in_year());
        let after = canvas.text(page.x, number, &told, Ink::new(canvas.palette.muted)) + 2;
        paint_what_is_below(
            canvas,
            Area::new(after, number, page.right() - after, 1),
            screen,
            list,
            &contents,
            has_habits,
        );
    }
    top
}

fn past_habit_item<'a>(screen: &'a Screen, habit: &'a HabitToday) -> Item<'a> {
    let day = screen.data.journal.day;
    let id = RowId::HabitDay(habit.reference.clone(), day);
    Item::row(id.clone(), move |canvas, line| {
        let palette = canvas.palette;
        let on_day = habit.on(day);
        let (mark, color) = mark_on(on_day, palette);
        canvas.text(line.x, line.y, mark, Ink::new(color));
        screen.mark(Area::new(line.x - 1, line.y, 3, 1), Hit::OnHabit(OnHabit::Press, id.clone()));
        let mut end = line.right();
        if let Some(progress) = habit.progress_on(day) {
            let start = canvas.right(end, line.y, &progress, Ink::new(palette.muted));
            screen.mark(Area::new(start, line.y, end - start, 1), Hit::OnHabit(OnHabit::Type, id.clone()));
            end = start - 2;
        }
        let ink = Ink::new(if on_day.is_done() { palette.muted } else { palette.text });
        canvas.text(line.x + 3, line.y, &canvas.fit(&habit.title, end - line.x - 3), ink);
    })
}

fn paint_what_is_below(
    canvas: &mut Canvas<'_, '_>,
    place: Area,
    screen: &Screen,
    list: Area,
    contents: &Contents<'_>,
    has_habit_line: bool,
) {
    let own = ListPlace::of(list, screen);
    let offset = screen.scrolled(own).map_or(0, |scrolled| scrolled.offset());
    let mut names = contents.below(offset + list.height);
    if has_habit_line {
        names.retain(|name| *name != "Habits");
    }
    while !names.is_empty() {
        let text = format!("{} ↓", names.join(", "));
        if canvas.width_of(&text) <= place.width {
            let start = canvas.right(place.right(), place.y, &text, Ink::new(canvas.palette.muted));
            let page = (list.height - 2).max(1);
            screen.mark(Area::new(start, place.y, place.right() - start, 1), Hit::Turn(own, page));
            return;
        }
        names.pop();
    }
}

fn paint_date(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen) {
    let palette = canvas.palette;
    let day = screen.data.journal.day;
    let color = if screen.is_on_today() { palette.accent } else { palette.cool };
    let number = day.day().to_string();
    let x = big_number(canvas, place.x, place.y, &number, color, color.mix(palette.bright, 0.35)) + 3;
    let ink = Ink::new(palette.bright).bold();
    let after = canvas.text(x, place.y, &day.strftime("%A").to_string(), ink) + 2;
    let distance = distance(screen);
    if after + canvas.width_of(&distance) <= place.right() {
        canvas.text(after, place.y, &distance, Ink::new(palette.muted));
    }
    let month = format!("{}, week {}", day.strftime("%B %Y"), day.iso_week_date().week());
    let month = canvas.fit(&month, place.right() - x);
    canvas.text(x, place.y + 1, &month, Ink::new(palette.muted));
    paint_progress(canvas, Area::new(x, place.y + 2, place.right() - x, 1), screen);
}

fn paint_date_in_a_line(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen) {
    let palette = canvas.palette;
    let day = screen.data.journal.day;
    let name = day.strftime("%A %-d %B").to_string();
    let color = if screen.is_on_today() { palette.accent } else { palette.cool };
    let after = canvas.text(place.x, place.y, &canvas.fit(&name, place.width), Ink::new(color).bold()) + 2;
    let distance = distance(screen);
    if after + canvas.width_of(&distance) <= place.right() {
        canvas.right(place.right(), place.y, &distance, Ink::new(palette.muted));
    }
}

fn distance(screen: &Screen) -> String {
    match days_between(screen.data.today.day, screen.data.journal.day) {
        0 => String::new(),
        1 => "tomorrow".to_owned(),
        -1 => "yesterday".to_owned(),
        days @ 1.. => format!("in {days} days"),
        days => format!("{} days ago", -days),
    }
}

fn paint_progress(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen) {
    let palette = canvas.palette;
    let is_planned = |entry: &&Entry| entry.entry_type == EntryType::Task && !entry.expected;
    let tasks: Vec<&Entry> = screen.data.journal.entries.iter().filter(is_planned).collect();
    let done = tasks.iter().filter(|entry| entry.state == EntryState::Done).count();
    if tasks.is_empty() {
        return;
    }
    let label = format!("{done} of {} done", tasks.len());
    let x = canvas.text(place.x, place.y, &label, Ink::new(palette.muted)) + 2;
    let room = place.right() - x;
    if tasks.len() <= MOST_TASKS_AS_MARKS && tasks.len() as i32 * 2 - 1 <= room {
        for at in 0..tasks.len() {
            let (mark, color) = if at < done { ("×", palette.good) } else { ("•", palette.muted) };
            canvas.text(x + at as i32 * 2, place.y, mark, Ink::new(color));
        }
    } else if room >= PROGRESS_WIDTH {
        let share = done as f64 / tasks.len() as f64;
        canvas.bar(Area::new(x, place.y, PROGRESS_WIDTH, 1), share, None, palette.good);
    }
}

fn short_name(habit: &HabitToday) -> &str {
    habit.title.split_whitespace().next().unwrap_or(&habit.title)
}

fn paint_habit_line(canvas: &mut Canvas<'_, '_>, place: Area, screen: &Screen) {
    let palette = canvas.palette;
    let habits = &screen.data.today.habits;
    let start = canvas.text(place.x, place.y, "Habits", Ink::new(palette.muted)) + 2;
    let whole: Vec<String> = habits.iter().map(|habit| habit.title.clone()).collect();
    let short: Vec<String> = habits.iter().map(|habit| short_name(habit).to_owned()).collect();
    let taken = |canvas: &Canvas<'_, '_>, names: &[String]| {
        names.iter().map(|name| canvas.width_of(name) + 2 + BETWEEN_HABITS).sum::<i32>() - BETWEEN_HABITS
    };
    let names = if start + taken(canvas, &whole) <= place.right() { whole } else { short };
    let mut x = start;
    for (at, (habit, name)) in habits.iter().zip(&names).enumerate() {
        let left = habits.len() - at;
        let more = if left > 1 { BETWEEN_HABITS + 1 + left.to_string().len() as i32 } else { 0 };
        if x + 2 + canvas.width_of(name) + more > place.right() {
            let end = canvas.text(x, place.y, &format!("+{left}"), Ink::new(palette.muted));
            screen.mark_row(Area::new(x, place.y, end - x, 1), RowId::Habit(habit.reference.clone()));
            return;
        }
        let (mark, color) = mark_today(habit, palette);
        canvas.text(x, place.y, mark, Ink::new(color));
        let ink = Ink::new(if habit.done_today { palette.muted } else { palette.text });
        let end = canvas.text(x + 2, place.y, name, ink);
        let id = RowId::Habit(habit.reference.clone());
        screen.mark(Area::new(x, place.y, 2, 1), Hit::OnHabit(OnHabit::Press, id.clone()));
        screen.mark_row(Area::new(x + 2, place.y, end - x - 2, 1), id);
        x = end + BETWEEN_HABITS;
    }
}

fn paint_ahead(canvas: &mut Canvas<'_, '_>, sheet: Sheet, screen: &Screen) {
    let page = sheet.text();
    let is_tall = page.height >= LEAST_HEIGHT_FOR_TALL_WEEKS;
    let month = Area::new(page.x, page.y + 1, page.width, page.height - 2);
    let end = paint_month(canvas, month, screen, is_tall);
    let y = end + if is_tall { 2 } else { 1 };
    let later = Area::new(page.x, y, page.width, page.bottom() - 1 - y);
    if later.height >= LEAST_ROWS_FOR_LATER {
        paint_later(canvas, later, screen, is_tall);
    }
}

fn due_items(screen: &Screen) -> Vec<Item<'_>> {
    let mut items = Vec::new();
    for (countdown, label) in screen.data.countdowns.on(screen.data.journal.day) {
        if items.is_empty() {
            items.push(Item::Gap);
        }
        items.push(Item::row(RowId::Countdown(countdown.reference.clone()), move |canvas, line| {
            let palette = canvas.palette;
            canvas.text(line.x, line.y, "◆", Ink::new(palette.accent));
            let text = canvas.fit(&label, line.width - 3);
            canvas.text(line.x + 3, line.y, &text, Ink::new(palette.bright));
        }));
    }
    for plan in screen.data.calendar.due_on(screen.data.journal.day) {
        if items.is_empty() {
            items.push(Item::Gap);
        }
        if plan.expected {
            items.push(Item::Named(format!("▲  {}, expected", plan.text)));
            continue;
        }
        items.push(Item::row(due_row(plan), move |canvas, line| {
            let palette = canvas.palette;
            canvas.text(line.x, line.y, "▲", Ink::new(palette.warn));
            let aside = if plan.kind == PlanKind::Bill { "payment" } else { "goal deadline" };
            let end = canvas.right(line.right(), line.y, aside, Ink::new(palette.muted)) - 2;
            let text = canvas.fit(&plan.text, end - line.x - 3);
            canvas.text(line.x + 3, line.y, &text, Ink::new(palette.text));
        }));
    }
    items
}

pub fn due_row(plan: &Plan) -> RowId {
    match plan.kind {
        PlanKind::Bill => RowId::Bill(plan.reference.clone()),
        _ => RowId::Goal(plan.reference.clone()),
    }
}

fn paint_later_entry(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, entry: &Entry) {
    let palette = canvas.palette;
    let (mark, color) = match (entry.entry_type, entry.priority) {
        (EntryType::Event, _) => ("○", palette.cool),
        (EntryType::Note, _) => ("–", palette.muted),
        (_, Some(priority)) => ("!", palette.of_priority(priority)),
        _ => ("•", palette.bright),
    };
    canvas.text(line.x, line.y, mark, Ink::new(color));
    let mut x = line.x + 3;
    if let Some(time) = &entry.time {
        x = canvas.text(x, line.y, time, Ink::new(palette.cool)) + 2;
    }
    let mut end = line.right();
    if let Some((place, ink)) = list::place(palette, screen, entry)
        && x + canvas.width_of(&entry.text) + canvas.width_of(&place) + 2 <= end
    {
        end = canvas.right(end, line.y, &place, ink) - 2;
    }
    let repeats = if entry.comes_from_a_series() { list::REPEATS } else { "" };
    let room = end - x - if repeats.is_empty() { 0 } else { 3 };
    let x = canvas.text(x, line.y, &canvas.fit(&entry.text, room), Ink::new(palette.text));
    canvas.text(x + 2, line.y, repeats, Ink::new(palette.muted));
}

fn later_items(screen: &Screen) -> Vec<Item<'_>> {
    let today = screen.data.today.day;
    let mut items = Vec::new();
    let mut last_heading = String::new();
    for entry in screen.later() {
        let heading = later_heading(entry, today);
        if heading != last_heading {
            if !items.is_empty() {
                items.push(Item::Gap);
            }
            items.push(Item::Heading(heading.clone()));
            last_heading = heading;
        }
        items.push(Item::row(RowId::Entry(entry.reference.clone()), move |canvas, line| {
            paint_later_entry(canvas, line, screen, entry);
        }));
    }
    items
}

fn later_rows(screen: &Screen, top: i32) -> Vec<Item<'_>> {
    let today = screen.data.today.day;
    let mut last_name = String::new();
    let mut rows = Vec::new();
    for entry in screen.later() {
        let name = short_heading(entry, today);
        let is_first = name != last_name;
        last_name.clone_from(&name);
        rows.push(Item::row(RowId::Entry(entry.reference.clone()), move |canvas, line| {
            if is_first || line.y == top {
                canvas.text(line.x, line.y, &name, Ink::new(canvas.palette.muted));
            }
            let rest = Area::new(line.x + DAY_COLUMN, line.y, line.width - DAY_COLUMN, 1);
            paint_later_entry(canvas, rest, screen, entry);
        }));
    }
    rows
}

fn short_heading(entry: &Entry, today: Date) -> String {
    match (entry.day, &entry.month) {
        (Some(day), _) if days_between(today, day) > DAYS_WITH_A_CLEAR_YEAR => {
            day.strftime("%-d %b %Y").to_string()
        }
        (Some(day), _) if days_between(today, day) > 6 => day.strftime("%-d %b").to_string(),
        (Some(_), _) => later_heading(entry, today),
        (None, None) => "no date".to_owned(),
        (None, Some(month)) => Some(month)
            .and_then(|month| format!("{month}-01").parse::<Date>().ok())
            .map(|day| day.strftime("in %b %Y").to_string())
            .unwrap_or_default(),
    }
}

fn later_heading(entry: &Entry, today: Date) -> String {
    match (entry.day, &entry.month) {
        (Some(day), _) => match days_between(today, day) {
            1 => "Tomorrow".to_owned(),
            2..=6 => day.strftime("%A").to_string(),
            _ if day.year() == today.year() => day.strftime("%-d %B").to_string(),
            _ => day.strftime("%-d %B %Y").to_string(),
        },
        (None, None) => "Without a date".to_owned(),
        (None, Some(month)) => Some(month)
            .and_then(|month| format!("{month}-01").parse::<Date>().ok())
            .map(|day| day.strftime("Some day in %B %Y").to_string())
            .unwrap_or_default(),
    }
}

fn paint_later(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, has_air: bool) {
    let palette = canvas.palette;
    let later = screen.later();
    let is_active = screen.is_pane_active(
        |id| matches!(id, RowId::Entry(reference) if later.iter().any(|entry| entry.reference == *reference)),
    );
    let ink = Ink::new(if is_active { palette.accent } else { palette.bright }).bold();
    canvas.text(area.x, area.y, "Later", ink);
    let down = if has_air { 2 } else { 1 };
    let list = Area::new(area.x, area.y + down, area.width, area.height - down);
    if later.is_empty() {
        let text = canvas.fit("Press a: Renew the passport @2027-03", list.width);
        canvas.hint(list.x, list.y, &text, Ink::new(palette.muted));
        return;
    }
    list::paint(canvas, list, screen, &later_rows(screen, list.y));
    let own = ListPlace::of(list, screen);
    let below = screen.scrolled(own).map_or(0, |scrolled| scrolled.rows_below());
    if below > 0 {
        let start = canvas.right(area.right(), area.y, &format!("{below} more"), Ink::new(palette.muted));
        let page = (list.height - 2).max(1);
        screen.mark(Area::new(start, area.y, area.right() - start, 1), Hit::Turn(own, page));
    }
}
