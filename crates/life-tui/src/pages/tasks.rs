use crate::canvas::{Area, Canvas, Ink};
use crate::details::{self, Detail, DetailRow, Look, Measure, Tone};
use crate::keys::Act;
use crate::list;
use crate::panel::card;
use crate::screen::{Hit, RowId, Screen};
use crate::tasks::{Column, ListRow, Spot, TaskRow};
use crate::theme::{Palette, Rgb};
use life_core::arrange::{GroupKey, Grouping, Sorting, Span};
use life_core::filter::Filter;
use life_core::series::days_between;
use life_core::today::{Entry, EntryState, EntryType};

const THREE_COLUMNS_FROM: i32 = 112;
const TWO_COLUMNS_FROM: i32 = 80;
const LISTS_WIDTH: i32 = 28;
const GAP: i32 = 2;
const SIDE: i32 = 3;
const LABEL: i32 = 10;
const ROOM_FOR_FACTS: i32 = 34;
const LEAST_TITLE: i32 = 16;
const DROP_LINE: &str = "─";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Columns {
    pub lists: Option<Area>,
    pub tasks: Option<Area>,
    pub details: Option<Area>,
}

pub fn columns(body: Area, active: Column) -> Columns {
    let part = |x: i32, width: i32| Some(Area::new(x, body.y, width, body.height));
    let halves = |x: i32, width: i32| {
        let tasks = (width - GAP) * 57 / 100;
        (part(x, tasks), part(x + tasks + GAP, width - GAP - tasks))
    };
    let (beside_lists, rest) = (body.x + LISTS_WIDTH + GAP, body.width - LISTS_WIDTH - GAP);
    let lists = part(body.x, LISTS_WIDTH);
    if shows_every_column(body) {
        let (tasks, details) = halves(beside_lists, rest);
        return Columns { lists, tasks, details };
    }
    if shows_two_columns(body) {
        if active == Column::Lists {
            return Columns { lists, tasks: part(beside_lists, rest), details: None };
        }
        let (tasks, details) = halves(body.x, body.width);
        return Columns { lists: None, tasks, details };
    }
    let whole = |column: Column| part(body.x, body.width).filter(|_| active == column);
    Columns { lists: whole(Column::Lists), tasks: whole(Column::Tasks), details: whole(Column::Details) }
}

pub fn shows_every_column(body: Area) -> bool {
    body.width >= THREE_COLUMNS_FROM
}

pub fn shows_two_columns(body: Area) -> bool {
    body.width >= TWO_COLUMNS_FROM
}

pub fn paint(canvas: &mut Canvas<'_, '_>, body: Area, screen: &Screen) {
    let columns = columns(body, screen.tasks.column);
    if let Some(area) = columns.lists {
        let inner = if columns.tasks.is_some() {
            Area::new(area.x + 2, area.y + 1, area.width - 4, area.height - 1)
        } else {
            card(canvas, area);
            Area::new(area.x + SIDE, area.y + 1, area.width - 2 * SIDE, area.height - 2)
        };
        paint_lists(canvas, inner, screen);
        screen.mark(area, Hit::Column(Column::Lists));
    }
    if let Some(area) = columns.tasks {
        paint_tasks(canvas, area, screen, columns.lists.is_some());
    }
    if let Some(area) = columns.details {
        paint_details(canvas, area, screen, shows_two_columns(body));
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
                let end = count(canvas, *inside);
                canvas.text(x, y, mark, Ink::new(color));
                let ink = Ink::new(if is_shown { palette.bright } else { palette.text });
                let title = canvas.fit(title.trim_start_matches('#'), end - x - 3);
                canvas.text(x + 2, y, &title, if is_shown { ink.bold() } else { ink });
            }
            ListRow::New => {
                canvas.text(line.x, y, "+", Ink::new(palette.muted));
                canvas.text(line.x + 2, y, "New list", Ink::new(palette.muted));
                screen.mark(Area::new(line.x - 2, y, line.width + 4, 1), Hit::Act(Act::AddList));
            }
        }
        if let Some(id) = id {
            screen.mark_row(Area::new(line.x - 2, y, line.width + 4, 1), id);
        }
    }
    paint_ends(canvas, area, offset, rows.len() as i32);
}

fn arranged(screen: &Screen) -> String {
    let arrangement = screen.tasks.arrangement(&screen.data.tasks);
    let sort = arrangement.sort.title().to_lowercase();
    match (arrangement.group, arrangement.sort) {
        (Grouping::None, Sorting::Hand) => sort,
        (Grouping::None, _) => format!("by {sort}"),
        (group, Sorting::Hand) => format!("by {}", group.title().to_lowercase()),
        (group, sorting) if group.title() == sorting.title() => format!("by {sort}"),
        (group, _) => format!("by {}, then {sort}", group.title().to_lowercase()),
    }
}

fn paint_tasks(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, has_lists_beside: bool) {
    let palette = canvas.palette;
    card(canvas, area);
    let page = &screen.tasks;
    let inner = Area::new(area.x + SIDE, area.y + 1, area.width - 2 * SIDE, area.height - 2);
    let mut x = inner.x;
    if !has_lists_beside {
        x = canvas.text(x, inner.y, "‹ ", Ink::new(palette.muted));
    }
    let marked = page.marked_in_order().len();
    let aside = if marked > 0 { format!("{marked} marked") } else { arranged(screen) };
    let ink = Ink::new(if marked > 0 { palette.accent } else { palette.muted });
    let start = canvas.right(inner.right(), inner.y, &aside, ink);
    screen.mark(
        Area::new(start, inner.y, inner.right() - start, 1),
        Hit::Act(if marked > 0 { Act::Close } else { Act::Arrange }),
    );
    let (mark, color) = mark_of(&page.which, palette, screen);
    if matches!(page.which, Filter::List(_)) {
        x = canvas.text(x, inner.y, mark, Ink::new(color)) + 1;
    }
    let color = if page.column == Column::Tasks { palette.accent } else { palette.bright };
    let title = canvas.fit(&page.which.title(&screen.data.tasks), start - x - 2);
    let end = canvas.text(x, inner.y, &title, Ink::new(color).bold());
    screen.mark(Area::new(inner.x, inner.y, end - inner.x, 1), Hit::Column(Column::Lists));
    let mut top = inner.y + 2;
    if page.which != Filter::Done {
        canvas.fill(Area::new(inner.x - 1, top, inner.width + 2, 1), palette.raised.mix(palette.text, 0.05));
        canvas.text(inner.x + 2, top, "+ Add a task", Ink::new(palette.muted));
        screen.mark(Area::new(inner.x, top, inner.width, 1), Hit::Act(Act::Add));
        top += 2;
    }
    paint_task_rows(canvas, Area::new(inner.x, top, inner.width, inner.bottom() - top), screen);
    screen.mark(area, Hit::Column(Column::Tasks));
}

fn nothing_here(screen: &Screen) -> [String; 2] {
    let title = screen.tasks.which.title(&screen.data.tasks);
    let (what, how) = match &screen.tasks.which {
        Filter::Today => ("Nothing left for today.", "Press a to add a task."),
        Filter::Tomorrow => ("Nothing planned for tomorrow.", "Press a to add a task."),
        Filter::NextDays => ("Seven free days.", "Press a to plan something."),
        Filter::Inbox => ("Your Inbox is empty.", "Press a to write down what comes to mind."),
        Filter::All => ("No open tasks at all.", "Press a to add one."),
        Filter::Done => ("Nothing is finished yet.", "What you finish is kept here."),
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
    let place = page.place_of_task().map(|at| (at as i32, at as i32 + 1));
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
            TaskRow::Gap => {}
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
        TaskRow::Gap => false,
    });
    if !has_open_tasks {
        let y = if total > 0 { y + 1 } else { area.y + (area.height / 3).max(1) };
        for (index, text) in nothing_here(screen).iter().enumerate() {
            let y = y + index as i32;
            if y < area.bottom() {
                let color = if index == 0 { palette.text } else { palette.muted };
                canvas.centered(Area::new(area.x, y, area.width, 1), y, text, Ink::new(color));
            }
        }
    }
}

fn paint_group(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    (key, title, count, is_folded): (&GroupKey, &str, usize, bool),
) {
    let palette = canvas.palette;
    let color = match key {
        GroupKey::Span(Span::Earlier) => palette.warn,
        GroupKey::Section(Some(_)) => palette.cool,
        GroupKey::Priority(Some(priority)) => palette.of_priority(*priority),
        _ => palette.muted,
    };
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

struct RoomLeft {
    left: i32,
    is_wide: bool,
}

impl RoomLeft {
    fn take(&mut self, width: i32) -> bool {
        let fits = self.is_wide && width + 2 <= self.left;
        if fits {
            self.left -= width + 2;
        }
        fits
    }
}

fn paint_task(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, entry: &Entry, shown: Shown<'_>) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let is_done = entry.state == EntryState::Done;
    let (mark, ink) = box_of(palette, entry, shown.is_marked);
    canvas.text(line.x, line.y, mark, ink);
    let x = line.x + 2;
    let mut end = line.right();
    if let Some((when, is_late)) = when_shown(entry, screen, shown.key) {
        let color = match () {
            () if is_done => palette.muted,
            () if is_late => palette.warn,
            () => palette.cool,
        };
        if end - canvas.width_of(&when) - 2 >= x + canvas.width_of(&entry.text).min(LEAST_TITLE) {
            end = canvas.right(end, line.y, &when, Ink::new(color)) - 2;
        }
    }
    let left = end - x - canvas.width_of(&entry.text);
    let mut room = RoomLeft { left, is_wide: line.width >= ROOM_FOR_FACTS };
    let says_list = matches!(shown.key, Some(GroupKey::List(_)))
        || matches!(screen.tasks.which, Filter::List(_) | Filter::Inbox)
        || shown.is_subtask;
    let place = list::place(palette, screen, entry).filter(|_| !says_list);
    if let Some((place, ink)) = place {
        let place = canvas.fit(&place, line.width / 3);
        if room.take(canvas.width_of(&place)) {
            end = canvas.right(end, line.y, &place, if is_done { muted } else { ink }) - 2;
        }
    }
    let notes: Vec<String> =
        list::every_note(screen, entry).into_iter().filter(|note| room.take(canvas.width_of(note))).collect();
    let is_said = |tag: &&String| match (&screen.tasks.which, shown.key) {
        (Filter::Tag(own), _) | (_, Some(GroupKey::Tag(Some(own)))) => own == *tag,
        _ => false,
    };
    let tags = entry.tags.iter().filter(|tag| !is_said(tag)).map(|tag| format!("#{tag}"));
    let tags = tags.collect::<Vec<_>>().join(" ");
    if !tags.is_empty() && room.take(canvas.width_of(&tags)) {
        end = canvas.right(end, line.y, &tags, muted) - 2;
    }
    let ink = match () {
        () if is_done => muted.struck(),
        () if entry.top => Ink::new(palette.bright).bold(),
        () => Ink::new(palette.text),
    };
    let x = canvas.text(x, line.y, &canvas.fit(&entry.text, end - x), ink);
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
