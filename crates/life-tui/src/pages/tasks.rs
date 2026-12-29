mod header;
mod lanes;
pub mod timeline;

pub use lanes::{is_low, lists_told, title_of_list};

use crate::canvas::{Area, Canvas, Ink};
use crate::details::{self, CHANGE, Detail, DetailRow, Look, Measure, Tone};
use crate::goals::color_of;
use crate::keys::Act;
use crate::list;
use crate::panel::card;
use crate::screen::{Hit, RowId, Screen};
use crate::tasks::{Column, ListRow, Spot, TaskRow};
use crate::theme::{Palette, Rgb};
use life_core::arrange::{GroupKey, Span};
use life_core::filter::Filter;
use life_core::matrix::Quarter;
use life_core::money::capitalized;
use life_core::series::days_between;
use life_core::today::{Entry, EntryState, EntryType};
use life_core::views::TasksView;

const THREE_COLUMNS_FROM: i32 = 112;
const TWO_COLUMNS_FROM: i32 = 80;
const LISTS_WIDTH: i32 = 28;
const GAP: i32 = 2;
const SIDE: i32 = 3;
const LABEL: i32 = 10;
const ROOM_FOR_FACTS: i32 = 34;
const SHORT_GOAL: i32 = 10;
const LEAST_TITLE: i32 = 16;
const DROP_LINE: &str = "─";
const EVERY_COLUMN_BESIDE_A_VIEW_FROM: i32 = 180;
const DETAILS_BESIDE_A_VIEW_FROM: i32 = 100;
const DETAILS_WIDTH: i32 = 44;
pub const HEADER: i32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    pub lists: Option<Area>,
    pub tasks: Option<Area>,
    pub details: Option<Area>,
}

pub fn columns(body: Area, active: Column, view: TasksView) -> Columns {
    let part = |x: i32, width: i32| Some(Area::new(x, body.y, width, body.height));
    let whole = |column: Column| part(body.x, body.width).filter(|_| active == column);
    let one_at_a_time = || Columns {
        lists: whole(Column::Lists),
        tasks: whole(Column::Tasks),
        details: whole(Column::Details),
    };
    let lists = part(body.x, LISTS_WIDTH);
    let (beside_lists, rest) = (body.x + LISTS_WIDTH + GAP, body.width - LISTS_WIDTH - GAP);
    if view != TasksView::List {
        let has_all = body.width >= EVERY_COLUMN_BESIDE_A_VIEW_FROM;
        let has_details = has_all || active == Column::Details && body.width >= DETAILS_BESIDE_A_VIEW_FROM;
        let least = if active == Column::Lists { TWO_COLUMNS_FROM } else { THREE_COLUMNS_FROM };
        let has_lists = has_all || !has_details && body.width >= least;
        if !has_details && active == Column::Details || !has_lists && active == Column::Lists {
            return one_at_a_time();
        }
        let (x, room) = if has_lists { (beside_lists, rest) } else { (body.x, body.width) };
        let width = if has_details { room - DETAILS_WIDTH - GAP } else { room };
        return Columns {
            lists: lists.filter(|_| has_lists),
            tasks: part(x, width),
            details: part(x + width + GAP, DETAILS_WIDTH).filter(|_| has_details),
        };
    }
    let halves = |x: i32, width: i32| {
        let tasks = (width - GAP) * 57 / 100;
        (part(x, tasks), part(x + tasks + GAP, width - GAP - tasks))
    };
    if body.width >= THREE_COLUMNS_FROM {
        let (tasks, details) = halves(beside_lists, rest);
        return Columns { lists, tasks, details };
    }
    if body.width >= TWO_COLUMNS_FROM {
        if active == Column::Lists {
            return Columns { lists, tasks: part(beside_lists, rest), details: None };
        }
        let (tasks, details) = halves(body.x, body.width);
        return Columns { lists: None, tasks, details };
    }
    one_at_a_time()
}

pub fn paint(canvas: &mut Canvas<'_, '_>, body: Area, screen: &Screen) {
    let view = screen.tasks.view();
    let Columns { lists, tasks, details } = columns(body, screen.tasks.column, view);
    if let Some(area) = lists {
        let inner = if tasks.is_some() {
            Area::new(area.x + 2, area.y + 1, area.width - 4, area.height - 1)
        } else {
            card(canvas, area);
            Area::new(area.x + SIDE, area.y + 1, area.width - 2 * SIDE, area.height - 2)
        };
        paint_lists(canvas, inner, screen);
        screen.mark(area, Hit::Column(Column::Lists));
    }
    let below = |area: Area| Area::new(area.x, area.y + HEADER, area.width, area.height - HEADER);
    if let Some(area) = tasks {
        let right = details.map_or(area.right(), Area::right);
        let line = Area::new(area.x, area.y, right - area.x, 1);
        header::paint(canvas, line, screen, lists.is_some());
        let area = below(area);
        match view {
            TasksView::List => paint_tasks(canvas, area, screen),
            TasksView::Board => lanes::paint_board(canvas, area, screen),
            TasksView::Matrix => lanes::paint_matrix(canvas, area, screen),
            TasksView::Timeline => timeline::paint(canvas, area, screen),
        }
        screen.mark(area, Hit::Column(Column::Tasks));
    }
    if let Some(area) = details {
        let is_beside = tasks.is_some();
        paint_details(canvas, if is_beside { below(area) } else { area }, screen, is_beside);
    }
}

pub fn paint_row(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, column: Column, is_chosen: bool) {
    if !is_chosen {
        return;
    }
    let palette = canvas.palette;
    let around = Area::new(line.x - 2, line.y, line.width + 4, line.height);
    if screen.column() == column {
        canvas.fill(around, palette.selection);
        for y in around.y..around.bottom() {
            canvas.text(around.x, y, "▎", Ink::new(palette.accent));
        }
    } else {
        canvas.fill(around, palette.selection.mix(palette.raised, 0.55));
    }
}

pub fn paint_ends(canvas: &mut Canvas<'_, '_>, area: Area, offset: i32, total: i32) {
    let muted = Ink::new(canvas.palette.muted);
    if offset > 0 {
        canvas.right(area.right() + 2, area.y, "↑", muted);
    }
    if offset < total - area.height {
        canvas.right(area.right() + 2, area.bottom() - 1, "↓", muted);
    }
}

pub fn mark_of(filter: &Filter, palette: Palette, screen: &Screen) -> (&'static str, Rgb) {
    match filter {
        Filter::Today => ("◆", palette.accent),
        Filter::Tomorrow => ("◇", palette.accent),
        Filter::NextDays => ("»", palette.cool),
        Filter::Inbox => ("▽", palette.muted),
        Filter::All => ("≡", palette.muted),
        Filter::Done => ("■", palette.good),
        Filter::List(_) => match filter.list(&screen.data.tasks) {
            Some(list) if list.is_active() => ("●", palette.of_list(list)),
            _ => ("●", palette.muted),
        },
        Filter::Tag(_) => ("#", palette.muted),
        Filter::Own(_) => match filter.own(&screen.data.tasks) {
            Some(own) => ("○", palette.of_filter(own)),
            None => ("○", palette.muted),
        },
    }
}

fn paint_lists(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let rows = &screen.tasks.lists;
    let chosen = screen.tasks.chosen_in(Column::Lists);
    let at = rows.iter().position(|row| row.id().as_ref() == chosen).map(|at| (at as i32, at as i32 + 1));
    let scroll = &screen.tasks.scrolls[Column::Lists as usize];
    let offset = details::settled(scroll, area.height, rows.len() as i32, at);
    let spot = screen.tasks.carrying.as_ref().and_then(|carrying| carrying.spot.as_ref());
    for (y, row) in (area.y..area.bottom()).zip(rows.iter().skip(offset as usize)) {
        let line = Area::new(area.x, y, area.width, 1);
        let id = row.id();
        let is_target = matches!((spot, &id), (Some(Spot::On(on)), Some(id)) if on == id);
        paint_row(canvas, line, screen, Column::Lists, id.is_some() && id.as_ref() == chosen);
        if is_target {
            canvas.fill(Area::new(line.x - 2, y, line.width + 4, 1), palette.accent.mix(palette.base, 0.55));
        }
        let count = |canvas: &mut Canvas<'_, '_>, count: usize| match count {
            0 => line.right(),
            count => canvas.right(line.right(), y, &count.to_string(), Ink::new(palette.muted)) - 1,
        };
        match row {
            ListRow::Gap => {}
            ListRow::Heading(title) => {
                canvas.text(line.x, y, title, Ink::new(palette.muted));
            }
            ListRow::Folder { name, is_folded, count: inside } => {
                let end = if *is_folded { count(canvas, *inside) } else { line.right() };
                canvas.text(line.x, y, if *is_folded { "▸" } else { "▾" }, Ink::new(palette.muted));
                let name = canvas.fit(name, end - line.x - 3);
                canvas.text(line.x + 2, y, &name, Ink::new(palette.muted).bold());
            }
            ListRow::Choice { filter, title, count: inside, is_inside } => {
                let x = line.x + if *is_inside { 2 } else { 0 };
                let (mark, color) = mark_of(filter, palette, screen);
                let is_shown = screen.tasks.which == *filter;
                let is_broken = filter
                    .own(&screen.data.tasks)
                    .is_some_and(|own| !own.gone(&screen.data.tasks).is_empty());
                let end = if is_broken {
                    canvas.right(line.right(), y, "!", Ink::new(palette.warn).bold()) - 1
                } else {
                    count(canvas, *inside)
                };
                canvas.text(x, y, mark, Ink::new(color));
                let ink = Ink::new(if is_shown { palette.bright } else { palette.text });
                let title = canvas.fit(title.trim_start_matches('#'), end - x - 3);
                canvas.text(x + 2, y, &title, if is_shown { ink.bold() } else { ink });
            }
            ListRow::New => {
                canvas.text(line.x, y, "+", Ink::new(palette.muted));
                let after = canvas.text(line.x + 2, y, "New list", Ink::new(palette.muted));
                let start = canvas.right(line.right(), y, "+ Filter", Ink::new(palette.muted));
                screen.mark(Area::new(line.x - 2, y, after - line.x + 3, 1), Hit::Act(Act::AddList));
                screen.mark(Area::new(start - 1, y, line.right() + 3 - start, 1), Hit::Act(Act::AddFilter));
            }
        }
        if let Some(id) = id {
            screen.mark_row(Area::new(line.x - 2, y, line.width + 4, 1), id);
        }
    }
    paint_ends(canvas, area, offset, rows.len() as i32);
}

fn paint_tasks(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    card(canvas, area);
    let inner = Area::new(area.x + SIDE, area.y + 1, area.width - 2 * SIDE, area.height - 2);
    let mut top = inner.y;
    if screen.tasks.which != Filter::Done {
        canvas.fill(Area::new(inner.x - 1, top, inner.width + 2, 1), palette.raised.mix(palette.text, 0.05));
        canvas.text(inner.x + 2, top, "+ Add a task", Ink::new(palette.muted));
        screen.mark(Area::new(inner.x, top, inner.width, 1), Hit::Act(Act::Add));
        top += 2;
    }
    paint_task_rows(canvas, Area::new(inner.x, top, inner.width, inner.bottom() - top), screen);
}

pub(super) fn nothing_here(screen: &Screen) -> [String; 2] {
    let title = screen.tasks.which.title(&screen.data.tasks);
    let (what, how) = match &screen.tasks.which {
        Filter::Today => ("Nothing left for today.", "Press a to add a task."),
        Filter::Tomorrow => ("Nothing planned for tomorrow.", "Press a to add a task."),
        Filter::NextDays => ("Seven free days.", "Press a to plan something."),
        Filter::Inbox => ("Your Inbox is empty.", "Press a to write down what comes to mind."),
        Filter::All => ("No open tasks at all.", "Press a to add one."),
        Filter::Done => ("Nothing is finished yet.", "What you finish is kept here."),
        Filter::Own(_) => {
            let tasks = &screen.data.tasks;
            let gone = screen.tasks.which.own(tasks).map(|own| own.gone(tasks)).unwrap_or_default();
            if let [first, ..] = &gone[..] {
                let verb = if gone.len() == 1 { "is" } else { "and more are" };
                return [format!("{} {verb} gone.", capitalized(first)), "Press e to change it.".to_owned()];
            }
            ("Nothing fits this filter now.", "Press a to add a task, e to change it.")
        }
        Filter::List(_) | Filter::Tag(_) => {
            return [format!("Nothing to do in {title}."), "Press a to add a task.".to_owned()];
        }
    };
    [what.to_owned(), how.to_owned()]
}

fn paint_drop_line(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, spot: &Spot) {
    let ink = Ink::new(canvas.palette.accent);
    canvas.text(line.x, line.y, &DROP_LINE.repeat(line.width.max(0) as usize), ink);
    screen.mark(line, Hit::Drop(spot.clone()));
}

fn paint_task_rows(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if area.height < 1 {
        return;
    }
    let palette = canvas.palette;
    let page = &screen.tasks;
    let chosen = page.chosen_in(Column::Tasks);
    let has_line = page.carrying.as_ref().is_some_and(|carrying| carrying.is_by_keys);
    let place = page.row_in_sight().map(|at| (at as i32, at as i32 + 1 + i32::from(has_line)));
    let total = page.rows.len() as i32;
    let offset = details::settled(&page.scrolls[Column::Tasks as usize], area.height, total, place);
    let spot = page.carrying.as_ref().and_then(|carrying| carrying.spot.as_ref());
    let mut key =
        page.rows[..(offset as usize).min(page.rows.len())].iter().rev().find_map(|row| match row {
            TaskRow::Group { key, .. } => Some(key),
            _ => None,
        });
    let mut y = area.y;
    for row in page.rows.iter().skip(offset as usize) {
        if y >= area.bottom() {
            break;
        }
        let id = row.id();
        if let (Some(spot @ Spot::Before(target)), Some(id)) = (spot, &id)
            && target == id
        {
            paint_drop_line(canvas, Area::new(area.x, y, area.width, 1), screen, spot);
            y += 1;
        }
        if y >= area.bottom() {
            break;
        }
        let line = Area::new(area.x, y, area.width, 1);
        let is_chosen = id.is_some() && id.as_ref() == chosen;
        let around = Area::new(line.x - 2, y, line.width + 4, 1);
        paint_row(canvas, line, screen, Column::Tasks, is_chosen);
        match row {
            TaskRow::Gap | TaskRow::Days => {}
            TaskRow::Group { key: own, title, count, is_folded } => {
                key = Some(own);
                if matches!((spot, &id), (Some(Spot::On(on)), Some(id)) if on == id) {
                    canvas.fill(around, palette.accent.mix(palette.raised, 0.6));
                }
                paint_group(canvas, line, (own, title, *count, *is_folded));
            }
            TaskRow::Task { reference, is_subtask, is_folded, .. } => {
                let Some(entry) = screen.entry(reference) else { continue };
                let is_marked = page.marked.contains(reference);
                if is_marked && !is_chosen {
                    canvas.fill(around, palette.selection.mix(palette.raised, 0.3));
                }
                let indent = if *is_subtask { 4 } else { 2 };
                if let Some(is_folded) = is_folded {
                    canvas.text(line.x, y, if *is_folded { "▸" } else { "▾" }, Ink::new(palette.muted));
                    screen.mark(Area::new(line.x - 1, y, 2, 1), Hit::Fold(reference.clone()));
                }
                let inner = Area::new(line.x + indent, y, line.width - indent, 1);
                screen.mark(Area::new(inner.x - 1, y, 3, 1), Hit::Box(reference.clone()));
                paint_task(canvas, inner, screen, entry, Shown { key, is_marked, is_subtask: *is_subtask });
            }
        }
        if let Some(id) = &id {
            screen.mark_row(around, id.clone());
        }
        y += 1;
        if let (Some(spot @ Spot::After(target)), Some(id)) = (spot, &id)
            && target == id
            && y < area.bottom()
        {
            paint_drop_line(canvas, Area::new(area.x, y, area.width, 1), screen, spot);
            y += 1;
        }
    }
    paint_ends(canvas, area, offset, total);
    let has_open_tasks = page.rows.iter().any(|row| match row {
        TaskRow::Group { key, count, .. } => *key != GroupKey::Finished && *count > 0,
        TaskRow::Task { .. } => true,
        TaskRow::Gap | TaskRow::Days => false,
    });
    if !has_open_tasks {
        let y = if total > 0 { y + 1 } else { area.y + (area.height / 3).max(1) };
        for (index, text) in nothing_here(screen).iter().enumerate() {
            let y = y + index as i32;
            if y < area.bottom() {
                let color = if index == 0 { palette.text } else { palette.muted };
                let line = Area::new(area.x, y, area.width, 1);
                if index == 0 {
                    canvas.centered(line, y, text, Ink::new(color));
                } else {
                    canvas.hint_centered(line, y, text, Ink::new(color));
                }
            }
        }
    }
}

fn color_of_group(palette: Palette, key: &GroupKey) -> Option<Rgb> {
    Some(match key {
        GroupKey::Span(Span::Earlier) => palette.warn,
        GroupKey::Section(Some(_)) => palette.cool,
        GroupKey::Priority(Some(priority)) => palette.of_priority(*priority),
        GroupKey::Quarter(Some(Quarter::ImportantUrgent)) => palette.alarm,
        GroupKey::Quarter(Some(Quarter::Important)) => palette.warn,
        GroupKey::Quarter(Some(Quarter::Urgent)) => palette.cool,
        _ => return None,
    })
}

fn paint_group(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    (key, title, count, is_folded): (&GroupKey, &str, usize, bool),
) {
    let palette = canvas.palette;
    let color = color_of_group(palette, key).unwrap_or(palette.muted);
    canvas.text(line.x, line.y, if is_folded { "▸" } else { "▾" }, Ink::new(palette.muted));
    let title = canvas.fit(title, line.width - 8);
    let x = canvas.text(line.x + 2, line.y, &title, Ink::new(color).bold());
    if count > 0 {
        canvas.text(x + 2, line.y, &count.to_string(), Ink::new(palette.muted));
    }
}

#[derive(Clone, Copy)]
struct Shown<'a> {
    key: Option<&'a GroupKey>,
    is_marked: bool,
    is_subtask: bool,
}

pub fn box_of(palette: Palette, entry: &Entry, is_marked: bool) -> (&'static str, Ink) {
    let color = entry.priority.map_or(palette.muted, |priority| palette.of_priority(priority));
    match entry.state {
        _ if is_marked => ("▣", Ink::new(palette.accent)),
        EntryState::Done => ("■", Ink::new(palette.good.mix(palette.raised, 0.35))),
        _ if entry.top => ("★", Ink::new(palette.accent)),
        _ if entry.entry_type == EntryType::Event => ("○", Ink::new(palette.cool)),
        _ => ("□", Ink::new(color).bold()),
    }
}

pub fn when_shown(entry: &Entry, screen: &Screen, key: Option<&GroupKey>) -> Option<(String, bool)> {
    let today = screen.data.today.day;
    let time = entry.time.as_ref().map(|time| list::time_text(time, entry.ends_at()));
    let is_open = entry.state == EntryState::Open;
    let is_said = matches!(key, Some(GroupKey::Day(_) | GroupKey::Span(Span::Today | Span::Tomorrow)));
    if is_said || screen.is_on_tasks() && screen.tasks.which == Filter::Tomorrow {
        return time.map(|time| (time, false));
    }
    let Some(day) = entry.day else {
        let first = format!("{}-01", entry.month.as_ref()?).parse::<jiff::civil::Date>().ok()?;
        let format = if first.year() == today.year() { "%B" } else { "%B %Y" };
        return Some((
            first.strftime(format).to_string(),
            is_open && Span::of(entry, today) == Span::Earlier,
        ));
    };
    if let Some(last) = entry.last_day {
        let is_one_month = (day.year(), day.month()) == (last.year(), last.month());
        let first = day.strftime(if is_one_month { "%-d" } else { "%-d %b" });
        return Some((format!("{first}–{}", last.strftime("%-d %b")), is_open && last < today));
    }
    let days = days_between(today, day);
    let named = match days {
        0 => "Today".to_owned(),
        1 => "Tomorrow".to_owned(),
        -1 => "Yesterday".to_owned(),
        2..=6 => day.strftime("%A").to_string(),
        _ if day.year() == today.year() || (0..180).contains(&days) => day.strftime("%-d %b").to_string(),
        _ => day.strftime("%-d %b %Y").to_string(),
    };
    let told = time.map_or_else(|| named.clone(), |time| format!("{named} {time}"));
    Some((told, is_open && days < 0))
}

pub fn day_shown(entry: &Entry, screen: &Screen) -> Option<(String, bool)> {
    let mut brief = entry.clone();
    (brief.time, brief.minutes) = (None, None);
    when_shown(&brief, screen, None)
}

fn shorter_dates(entry: &Entry, screen: &Screen, key: Option<&GroupKey>) -> impl Iterator<Item = String> {
    [entry.time.clone(), None].into_iter().filter_map(move |time| {
        let mut brief = entry.clone();
        (brief.time, brief.minutes) = (time, None);
        when_shown(&brief, screen, key).map(|(when, _)| when)
    })
}

struct RoomLeft {
    left: i32,
    is_wide: bool,
}

impl RoomLeft {
    fn fits(&self, width: i32) -> bool {
        self.is_wide && width + 2 <= self.left
    }

    fn take(&mut self, width: i32) -> bool {
        let fits = self.fits(width);
        if fits {
            self.left -= width + 2;
        }
        fits
    }
}

struct Facts {
    when: Option<(String, Ink)>,
    place: Option<(String, Ink)>,
    notes: Vec<String>,
    tags: String,
    goal: Option<(String, Ink)>,
}

fn facts_of(palette: Palette, screen: &Screen, entry: &Entry, shown: Shown<'_>) -> Facts {
    let muted = Ink::new(palette.muted);
    let is_done = entry.state == EntryState::Done;
    let when = when_shown(entry, screen, shown.key).map(|(when, is_late)| {
        let color = match () {
            () if is_done => palette.muted,
            () if is_late => palette.warn,
            () => palette.cool,
        };
        (when, Ink::new(color))
    });
    let says_list = matches!(shown.key, Some(GroupKey::List(_)))
        || matches!(screen.tasks.which, Filter::List(_) | Filter::Inbox)
        || shown.is_subtask;
    let place = list::place(palette, screen, entry).filter(|_| !says_list);
    let is_said = |tag: &&String| match (&screen.tasks.which, shown.key) {
        (Filter::Tag(own), _) | (_, Some(GroupKey::Tag(Some(own)))) => own == *tag,
        _ => false,
    };
    let tags = entry.tags.iter().filter(|tag| !is_said(tag)).map(|tag| format!("#{tag}"));
    Facts {
        when,
        place: place.map(|(place, ink)| (place, if is_done { muted } else { ink })),
        notes: list::every_note(screen, entry),
        tags: tags.collect::<Vec<_>>().join(" "),
        goal: list::goal_of(palette, screen, entry).filter(|_| !shown.is_subtask),
    }
}

fn ink_of_title(palette: Palette, entry: &Entry) -> Ink {
    match () {
        () if entry.state == EntryState::Done => Ink::new(palette.muted).struck(),
        () if entry.top => Ink::new(palette.bright).bold(),
        () => Ink::new(palette.text),
    }
}

fn paint_task(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, entry: &Entry, shown: Shown<'_>) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let (mark, ink) = box_of(palette, entry, shown.is_marked);
    canvas.text(line.x, line.y, mark, ink);
    let x = line.x + 2;
    let mut end = line.right();
    let facts = facts_of(palette, screen, entry, shown);
    let room_for_when = end - x - 2 - canvas.width_of(&entry.text).min(LEAST_TITLE);
    if let Some((when, ink)) = facts.when
        && let Some(when) = std::iter::once(when)
            .chain(shorter_dates(entry, screen, shown.key))
            .find(|when| canvas.width_of(when) <= room_for_when)
    {
        end = canvas.right(end, line.y, &when, ink) - 2;
    }
    let left = end - x - canvas.width_of(&entry.text);
    let mut room = RoomLeft { left, is_wide: line.width >= ROOM_FOR_FACTS };
    if let Some((place, ink)) = facts.place {
        let place = canvas.fit(&place, line.width / 3);
        if room.take(canvas.width_of(&place)) {
            end = canvas.right(end, line.y, &place, ink) - 2;
        }
    }
    let least = canvas.width_of(facts.goal.as_ref().map_or("", |(goal, _)| goal)).min(SHORT_GOAL);
    let least = if room.fits(least) { least } else { 1 };
    let goal = facts.goal.filter(|_| room.take(least));
    let notes: Vec<String> =
        facts.notes.into_iter().filter(|note| room.take(canvas.width_of(note))).collect();
    if !facts.tags.is_empty() && room.take(canvas.width_of(&facts.tags)) {
        end = canvas.right(end, line.y, &facts.tags, muted) - 2;
    }
    let title = canvas.fit(&entry.text, end - x);
    let mut x = canvas.text(x, line.y, &title, ink_of_title(palette, entry));
    if let Some((goal, ink)) = goal {
        let goal = list::goal_within(canvas, &goal, (room.left + least).min(line.width / 2));
        x = canvas.text(x + 2, line.y, &goal, ink);
    }
    canvas.text(x + 2, line.y, &notes.join("  "), muted);
}

pub struct Placed {
    pub area: Area,
    pub offset: i32,
    pub rows: Vec<DetailRow>,
}

pub fn details_area(area: Area, is_beside: bool) -> Area {
    let top = if is_beside { 1 } else { 3 };
    Area::new(area.x + SIDE, area.y + top, area.width - 2 * SIDE, area.height - top - 1)
}

pub fn placed_details(screen: &Screen, area: Area, entry: &Entry, measure: Measure<'_>) -> Placed {
    let room = details::Room { width: area.width, height: area.height, written: screen.writing.as_ref() };
    let rows = details::rows(screen, entry, room, measure);
    let selected = match screen.detail_at() {
        Some(RowId::Detail(detail)) => details::place_of(&rows, detail),
        _ => None,
    };
    let selected = selected.filter(|_| screen.is_in_details());
    let total = rows.iter().map(|row| row.height).sum();
    let offset = details::settled(screen.details_scroll(), area.height, total, selected);
    Placed { area, offset, rows }
}

impl Placed {
    pub fn place_of(&self, detail: &Detail) -> Option<Area> {
        let (top, bottom) = details::place_of(&self.rows, detail)?;
        let own = Area::new(self.area.x, self.area.y + top - self.offset, self.area.width, bottom - top);
        Some(match detail {
            Detail::Title => Area::new(own.x + 3, own.y, own.width - 3, 1),
            Detail::Subtask(_) | Detail::NewSubtask => Area::new(own.x + 2, own.y, own.width - 2, 1),
            Detail::Notes => own,
            _ => Area::new(own.x + LABEL, own.y, own.width - LABEL, 1),
        })
    }
}

pub fn paint_details(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, is_beside: bool) {
    let palette = canvas.palette;
    card(canvas, area);
    let inner = details_area(area, is_beside);
    if !is_beside {
        let back = format!("‹ {}", screen.place_beside_details());
        let back = canvas.fit(&back, inner.width);
        let end = canvas.text(inner.x, area.y + 1, &back, Ink::new(palette.muted));
        screen.mark(
            Area::new(inner.x, area.y + 1, end - inner.x, 1),
            Hit::Column(screen.column_beside_details()),
        );
    }
    let Some(entry) = screen.shown_task().and_then(|task| screen.entry(task)) else {
        let text = "Choose a task to see it here";
        let y = inner.y + 4 + ((inner.height - 4) / 3).max(0);
        canvas.centered(inner, y, text, Ink::new(palette.muted));
        screen.mark(area, Hit::Column(Column::Tasks));
        return;
    };
    let placed = placed_details(screen, inner, entry, &|text| canvas.width_of(text));
    let spot = screen.tasks.carrying.as_ref().and_then(|carrying| carrying.spot.as_ref());
    let writing = screen.writing.as_ref().map(|(detail, _)| detail);
    let mut y = inner.y - placed.offset;
    for row in &placed.rows {
        let line = Area::new(inner.x, y, inner.width, row.height);
        y = line.bottom();
        if line.bottom() <= inner.y || line.y >= inner.bottom() {
            continue;
        }
        let id = row.id.clone().map(RowId::Detail);
        let is_chosen = id.is_some() && id.as_ref() == screen.selected();
        let is_written = row.id.is_some() && row.id.as_ref() == writing;
        let visible = Area::new(line.x, line.y.max(inner.y), line.width, 0);
        let visible = Area { height: line.bottom().min(inner.bottom()) - visible.y, ..visible };
        if screen.is_in_details() && !is_written {
            paint_row(canvas, visible, screen, Column::Details, is_chosen);
        }
        paint_detail(canvas, line, inner, (screen, entry), row, is_written);
        if let Some(id) = &id {
            for (is_wanted, at, spot) in [
                (matches!(spot, Some(Spot::Before(on)) if on == id), line.y, spot),
                (matches!(spot, Some(Spot::After(on)) if on == id), line.bottom() - 1, spot),
            ] {
                if let Some(spot) = spot.filter(|_| is_wanted) {
                    canvas.text(line.x - 2, at, "▶", Ink::new(palette.accent));
                    screen.mark(Area::new(line.x - 2, at, 1, 1), Hit::Drop(spot.clone()));
                }
            }
            screen
                .mark_row(Area::new(visible.x - 2, visible.y, visible.width + 4, visible.height), id.clone());
        }
    }
    let total = placed.rows.iter().map(|row| row.height).sum();
    paint_ends(canvas, inner, placed.offset, total);
    screen.mark(area, Hit::Column(Column::Details));
}

fn ink_of(tone: Tone, palette: Palette, screen: &Screen, entry: &Entry) -> Ink {
    Ink::new(match tone {
        Tone::Plain => palette.text,
        Tone::Quiet => palette.muted,
        Tone::Planned => palette.cool,
        Tone::Late => palette.warn,
        Tone::InList => {
            let list = entry.list.as_deref().and_then(|list| screen.data.tasks.list(list));
            list.map_or(palette.text, |list| palette.of_list(list))
        }
        Tone::Priority(priority) => palette.of_priority(priority),
        Tone::Goal => {
            let goal = entry.goal.as_deref().and_then(|goal| screen.goal(goal));
            goal.map_or(palette.text, |goal| color_of(palette, goal))
        }
    })
}

fn paint_detail(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    inner: Area,
    (screen, entry): (&Screen, &Entry),
    row: &DetailRow,
    is_written: bool,
) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let is_visible = |y: i32| y >= inner.y && y < inner.bottom();
    match &row.look {
        Look::Gap => {}
        Look::Title(lines) => {
            let (mark, ink) = box_of(palette, entry, false);
            if is_visible(line.y) {
                canvas.text(line.x, line.y, mark, ink);
                screen.mark(Area::new(line.x - 1, line.y, 3, 1), Hit::Box(entry.reference.clone()));
            }
            let is_done = entry.state == EntryState::Done;
            let ink = if is_done { muted.struck() } else { Ink::new(palette.bright).bold() };
            for (y, text) in (line.y..).zip(lines).filter(|(y, _)| is_visible(*y) && !is_written) {
                canvas.text(line.x + 3, y, text.trim_end(), ink);
            }
        }
        Look::Goal(lines) => {
            if is_visible(line.y) {
                canvas.text(line.x, line.y, "Goal", muted);
                let change = canvas.right(line.right(), line.y, CHANGE, muted);
                screen.mark(Area::new(change, line.y, line.right() - change, 1), Hit::Chip(Detail::Goal));
            }
            let (x, ink) = (line.x + LABEL, ink_of(Tone::Goal, palette, screen, entry));
            for (y, text) in (line.y..).zip(lines).filter(|(y, _)| is_visible(*y)) {
                let end = canvas.text(x, y, text.trim_end(), ink);
                if let Some(goal) = &entry.goal {
                    let link = Hit::ShowOnGoals(RowId::Goal(goal.clone()));
                    screen.mark(Area::new(x, y, end - x, 1), link);
                }
            }
        }
        Look::Field { label, value, tone } => {
            canvas.text(line.x, line.y, label, muted);
            if !is_written {
                let value = canvas.fit(value, line.width - LABEL);
                canvas.text(line.x + LABEL, line.y, &value, ink_of(*tone, palette, screen, entry));
            }
        }
        Look::Chips(chips) => {
            for (chip, x, y) in chips {
                let (x, y) = (line.x + x, line.y + y);
                if is_visible(y) {
                    let end = canvas.text(x, y, &format!("+ {}", chip.chip()), muted);
                    screen.mark(Area::new(x, y, end - x, 1), Hit::Chip(chip.clone()));
                }
            }
        }
        Look::Heading { title, aside } => {
            let x = canvas.text(line.x, line.y, title, muted.bold());
            canvas.text(x + 2, line.y, aside, muted);
        }
        Look::Subtask(index) => {
            let Some(subtask) = entry.subtasks.get(*index) else { return };
            let (mark, ink) = box_of(palette, subtask, false);
            canvas.text(line.x, line.y, mark, ink);
            screen.mark(Area::new(line.x - 1, line.y, 3, 1), Hit::Box(subtask.reference.clone()));
            if is_written {
                return;
            }
            let end = match when_shown(subtask, screen, None) {
                Some((when, is_late)) => {
                    let color = if is_late { palette.warn } else { palette.cool };
                    canvas.right(line.right(), line.y, &when, Ink::new(color)) - 2
                }
                None => line.right(),
            };
            let is_done = subtask.state == EntryState::Done;
            let ink = if is_done { muted.struck() } else { Ink::new(palette.text) };
            canvas.text(line.x + 2, line.y, &canvas.fit(&subtask.text, end - line.x - 2), ink);
        }
        Look::NewSubtask => {
            canvas.text(line.x, line.y, "+", muted);
            if !is_written {
                canvas.text(line.x + 2, line.y, "Add a subtask", muted);
            }
        }
        Look::Notes(_) if is_written => {}
        Look::Notes(lines) if lines.is_empty() => {
            canvas.text(
                line.x,
                line.y,
                &canvas.fit("Write anything worth keeping", line.width),
                muted.italic(),
            );
        }
        Look::Notes(lines) => {
            for (y, text) in (line.y..).zip(lines).filter(|(y, _)| is_visible(*y)) {
                canvas.text(line.x, y, text.trim_end(), Ink::new(palette.text));
            }
        }
    }
}
