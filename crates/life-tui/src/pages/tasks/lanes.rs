use super::{
    Shown, box_of, color_of_group, facts_of, ink_of_title, nothing_here, paint_drop_line, paint_ends,
    paint_task,
};
use crate::canvas::{Area, Canvas, Ink};
use crate::details::wrap;
use crate::keys::Act;
use crate::lanes::{Lane, takes_new};
use crate::panel::card;
use crate::screen::{Hit, RowId, Screen};
use crate::tasks::{Carried, Carrying, Column, Spot, TaskRow, TasksPage};
use life_core::arrange::GroupKey;
use life_core::filter::Filter;
use life_core::matrix::{INBOX_NAME, Rule};
use life_core::tasks::INBOX;
use life_core::today::Entry;

const LEAST_LANE: i32 = 26;
const WIDE_LANE: i32 = 34;
const MOST_LANE: i32 = 46;
const GAP: i32 = 2;
const MOST_TITLE_LINES: usize = 2;
const NEW_LANE: &str = "+ New column";
const LOW: i32 = 26;
const NARROW: i32 = 56;
const FOLDED_FIELD: i32 = 3;
const ROOM_FOR_A_RULE: i32 = 8;
const LEFT_OUT: usize = 4;

pub fn is_low(area: Area) -> bool {
    area.height < LOW
}

fn in_sight(page: &TasksPage, lanes: &[Lane]) -> Option<(usize, Option<usize>)> {
    let place = page.row_in_sight()?;
    let lane = lanes.iter().rposition(|lane| lane.at <= place)?;
    Some((lane, place.checked_sub(lanes[lane].tasks.start)))
}

fn spot(page: &TasksPage) -> Option<&Spot> {
    page.carrying.as_ref().and_then(|carrying| carrying.spot.as_ref())
}

fn is_carried(page: &TasksPage, task: &str) -> bool {
    let what = page.carrying.as_ref().map(|carrying| &carrying.what);
    matches!(what, Some(Carried::Tasks(tasks)) if tasks.iter().any(|one| one == task))
}

struct Card {
    title: Vec<String>,
    facts: Vec<(String, Ink)>,
}

impl Card {
    fn of(canvas: &Canvas<'_, '_>, screen: &Screen, entry: &Entry, key: &GroupKey, width: i32) -> Self {
        let room = width - 4;
        let palette = canvas.palette;
        let lines = wrap(&entry.text, room, &|text| canvas.width_of(text));
        let mut title: Vec<String> = lines.iter().take(MOST_TITLE_LINES).cloned().collect();
        if lines.len() > MOST_TITLE_LINES
            && let Some(last) = title.last_mut()
        {
            *last = canvas.fit(&lines[MOST_TITLE_LINES - 1..].concat(), room);
        }
        let shown = Shown { key: Some(key), is_marked: false, is_subtask: false };
        let muted = Ink::new(palette.muted);
        let all = facts_of(palette, screen, entry, shown);
        let notes = all.notes.into_iter().map(|note| (note, muted));
        let tags = Some((all.tags, muted)).filter(|(tags, _)| !tags.is_empty());
        let mut left = room;
        let mut facts: Vec<(String, Ink)> = Vec::new();
        for (text, ink) in all.when.into_iter().chain(notes).chain(all.place).chain(all.goal).chain(tags) {
            let text = if facts.is_empty() { canvas.fit(&text, room) } else { text };
            let width = canvas.width_of(&text);
            if width <= left {
                facts.push((text, ink));
                left -= width + 2;
            }
        }
        Self { title, facts }
    }

    fn height(&self) -> i32 {
        self.title.len() as i32 + i32::from(!self.facts.is_empty())
    }
}

fn paint_card(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    entry: &Entry,
    card: &Card,
    is_chosen: bool,
) {
    let palette = canvas.palette;
    let page = &screen.tasks;
    let is_marked = page.marked.contains(&entry.reference);
    let is_active = page.column == Column::Tasks;
    let is_lifted = is_carried(page, &entry.reference);
    let paper = match () {
        () if is_lifted => palette.base.mix(palette.raised, 0.5),
        () if is_chosen && is_active => palette.selection,
        () if is_chosen || is_marked => palette.selection.mix(palette.raised, 0.45),
        () => palette.raised,
    };
    canvas.fill(area, paper);
    if is_chosen && is_active {
        for y in area.y..area.bottom() {
            canvas.text(area.x, y, "▎", Ink::new(palette.accent));
        }
    }
    let (mark, ink) = box_of(palette, entry, is_marked);
    canvas.text(area.x + 1, area.y, mark, ink);
    if page.carrying.is_none() {
        screen.mark(Area::new(area.x, area.y, 3, 1), Hit::Box(entry.reference.clone()));
    }
    let ink = if is_lifted { Ink::new(palette.muted) } else { ink_of_title(palette, entry) };
    for (y, line) in (area.y..).zip(&card.title) {
        canvas.text(area.x + 3, y, line.trim_end(), ink);
    }
    let mut x = area.x + 3;
    for (text, ink) in &card.facts {
        x = canvas.text(x, area.bottom() - 1, text, if is_lifted { Ink::new(palette.muted) } else { *ink })
            + 2;
    }
}

fn nothing_in(page: &TasksPage, lane: &Lane) -> &'static str {
    let is_chosen = page.task_at == Some(RowId::Group(lane.key.clone()));
    if is_chosen && takes_new(&lane.key) { "Nothing here. Press a to add" } else { "Nothing here" }
}

fn paint_lane_title(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, lane: &Lane) -> i32 {
    let palette = canvas.palette;
    let page = &screen.tasks;
    let is_chosen = page.task_at == Some(RowId::Group(lane.key.clone()));
    if is_chosen {
        let is_active = page.column == Column::Tasks;
        let quiet = palette.selection.mix(palette.raised, 0.55);
        canvas.fill(line, if is_active { palette.selection } else { quiet });
        if is_active {
            canvas.text(line.x, line.y, "▎", Ink::new(palette.accent));
        }
    }
    let mut end = line.right() - 1;
    let sign = match () {
        () if lane.key.is_usually_folded() => Some(("×", Hit::Act(Act::Fold))),
        () if takes_new(&lane.key) => Some(("+", Hit::AddTo(lane.key.clone()))),
        () => None,
    };
    if let Some((sign, hit)) = sign {
        end = canvas.right(end, line.y, sign, Ink::new(palette.muted)) - 1;
        if page.carrying.is_none() {
            screen.mark(Area::new(end, line.y, 3, 1), hit);
        }
    }
    let count = if lane.count > 0 { lane.count.to_string() } else { String::new() };
    let title = canvas.fit(&lane.title, end - line.x - 3 - canvas.width_of(&count));
    let color = color_of_group(palette, &lane.key).unwrap_or(palette.bright);
    let x = canvas.text(line.x + 1, line.y, &title, Ink::new(color).bold());
    canvas.text(x + 1, line.y, &count, Ink::new(palette.muted)) + 1
}

fn entry_at<'a>(screen: &'a Screen, lane: &Lane, card: usize) -> Option<&'a Entry> {
    screen.entry(screen.tasks.rows.get(lane.tasks.start + card)?.task()?)
}

fn paint_cards(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, lane: &Lane, chosen: Option<usize>) {
    let palette = canvas.palette;
    let page = &screen.tasks;
    let card_at = |card: usize| {
        let entry = entry_at(screen, lane, card)?;
        Some((entry, Card::of(canvas, screen, entry, &lane.key, area.width)))
    };
    let height_of = |card: usize| card_at(card).map_or(1, |(_, card)| card.height() + 1);
    let first = page.shelves.settled(&lane.key, lane.tasks.len(), chosen, area.height, height_of);
    let mut cards = Vec::new();
    let mut y = area.y;
    for index in first..lane.tasks.len() {
        let Some((entry, card)) = card_at(index) else { continue };
        let own = Area::new(area.x, y, area.width, card.height());
        if own.bottom() > area.bottom() {
            break;
        }
        y = own.bottom() + 1;
        cards.push((own, entry, card));
    }
    let carries_tasks = matches!(&page.carrying, Some(Carrying { what: Carried::Tasks(_), .. }));
    let halves = carries_tasks && page.is_by_hand(&screen.data) && lane.key != GroupKey::Finished;
    let line_at = |canvas: &mut Canvas<'_, '_>, y: i32| {
        canvas.text(area.x, y, &"━".repeat(area.width.max(0) as usize), Ink::new(palette.accent));
    };
    for (own, entry, card) in &cards {
        let id = RowId::Entry(entry.reference.clone());
        paint_card(canvas, *own, screen, entry, card, page.task_at.as_ref() == Some(&id));
        match spot(page) {
            Some(Spot::Before(target)) if *target == id => line_at(canvas, own.y - 1),
            Some(Spot::After(target)) if *target == id => line_at(canvas, own.bottom()),
            _ => {}
        }
        if halves && !is_carried(page, &entry.reference) {
            let upper = (own.height + 1) / 2;
            screen.mark(Area::new(own.x, own.y, own.width, upper), Hit::Drop(Spot::Before(id.clone())));
            let lower = Area::new(own.x, own.y + upper, own.width, own.height + 1 - upper);
            screen.mark(lower, Hit::Drop(Spot::After(id.clone())));
        } else {
            screen.mark_row(*own, id);
        }
    }
    let muted = Ink::new(palette.muted);
    if first > 0 {
        canvas.right(area.right(), area.y - 1, &format!("↑ {first}"), muted);
    }
    let below = lane.tasks.len() - first - cards.len();
    if below > 0 {
        canvas.right(area.right(), area.bottom() - 1, &format!("↓ {below}"), muted);
    }
}

fn paint_drop_side(canvas: &mut Canvas<'_, '_>, area: Area, page: &TasksPage, lane: &Lane) {
    let is_section =
        page.carrying.as_ref().is_some_and(|carrying| matches!(carrying.what, Carried::Section(_)));
    let id = RowId::Group(lane.key.clone());
    let x = match spot(page) {
        Some(Spot::Before(target)) if is_section && *target == id => area.x - 1,
        Some(Spot::After(target)) if is_section && *target == id => area.right(),
        _ => return,
    };
    for y in area.y..area.bottom() {
        canvas.text(x, y, "┃", Ink::new(canvas.palette.accent));
    }
}

fn paint_nothing(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, colors_from: i32) {
    for (y, text) in (area.y..area.bottom()).zip(nothing_here(screen)) {
        let color = if y == colors_from { canvas.palette.text } else { canvas.palette.muted };
        if y == colors_from {
            canvas.centered(area, y, &text, Ink::new(color));
        } else {
            canvas.hint_centered(area, y, &text, Ink::new(color));
        }
    }
}

pub fn paint_board(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let page = &screen.tasks;
    let lanes = page.lanes();
    let shelves = &page.shelves;
    shelves.shown.borrow_mut().clear();
    if lanes.is_empty() {
        let middle = Area::new(area.x, area.y + area.height / 3, area.width, 2);
        paint_nothing(canvas, middle, screen, middle.y);
        return;
    }
    let count = ((area.width + GAP) / (LEAST_LANE + GAP)).clamp(1, lanes.len() as i32);
    let wide = |room: i32| (room + GAP) / count - GAP;
    let takes_lanes = matches!(page.which, Filter::List(_));
    let beside_new = wide(area.width - canvas.width_of(NEW_LANE) - 2 * GAP);
    let has_room_for_new = takes_lanes && count == lanes.len() as i32 && beside_new >= WIDE_LANE;
    let width = if has_room_for_new { beside_new } else { wide(area.width) }.clamp(1, MOST_LANE);
    let seen = in_sight(page, &lanes);
    let count = count as usize;
    let mut first = shelves.first_lane.get().min(lanes.len() - count);
    if let Some((at, _)) = seen.filter(|_| shelves.follows()) {
        first = first.min(at).max((at + 1).saturating_sub(count));
    }
    shelves.first_lane.set(first);
    let muted = Ink::new(palette.muted);
    if first > 0 {
        let end = canvas.text(area.x + 1, area.y, &format!("‹ {first} more"), muted);
        screen.mark(Area::new(area.x, area.y, end - area.x + 1, 1), Hit::Side(-1));
    }
    let after = lanes.len() - first - count;
    let mut end = area.right() - 1;
    if after > 0 {
        let start = canvas.right(end, area.y, &format!("{after} more ›"), muted);
        screen.mark(Area::new(start - 1, area.y, end - start + 2, 1), Hit::Side(1));
        end = start - 3;
    }
    if takes_lanes && !has_room_for_new {
        let start = canvas.right(end, area.y, NEW_LANE, muted);
        screen.mark(Area::new(start - 1, area.y, end - start + 2, 1), Hit::NewSection);
    }
    let mut x = area.x;
    for (index, lane) in lanes.iter().enumerate().skip(first).take(count) {
        let own = Area::new(x, area.y + 1, width, area.height - 1);
        x = own.right() + GAP;
        let id = RowId::Group(lane.key.clone());
        if matches!(spot(page), Some(Spot::On(on)) if *on == id) {
            canvas.fill(own, palette.base.mix(palette.accent, 0.18));
        }
        paint_lane_title(canvas, Area::new(own.x, own.y, own.width, 1), screen, lane);
        let cards = Area::new(own.x, own.y + 2, own.width, own.height - 2);
        let chosen = seen.filter(|(at, _)| *at == index).and_then(|(_, card)| card);
        paint_cards(canvas, cards, screen, lane, chosen);
        if lane.tasks.is_empty() && spot(page).is_none() {
            let told = canvas.fit(nothing_in(page, lane), cards.width - 1);
            canvas.hint(cards.x + 1, cards.y, &told, muted);
        }
        paint_drop_side(canvas, own, page, lane);
        screen.mark_row(own, id);
        shelves.shown.borrow_mut().push((lane.key.clone(), own));
    }
    if has_room_for_new {
        let end = canvas.text(x + 1, area.y + 1, NEW_LANE, muted);
        screen.mark(Area::new(x, area.y + 1, end - x + 1, 1), Hit::NewSection);
    }
}

fn paint_lines(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, lane: &Lane, chosen: Option<usize>) {
    let palette = canvas.palette;
    let page = &screen.tasks;
    let first = page.shelves.settled(&lane.key, lane.tasks.len(), chosen, area.height, |_| 1);
    let mut y = area.y;
    for row in &page.rows[lane.tasks.start + first..lane.tasks.end] {
        let TaskRow::Task { reference, .. } = row else { continue };
        let Some(entry) = screen.entry(reference) else { continue };
        let id = RowId::Entry(reference.clone());
        if let Some(spot @ Spot::Before(target)) = spot(page)
            && *target == id
            && y < area.bottom()
        {
            paint_drop_line(canvas, Area::new(area.x, y, area.width, 1), screen, spot);
            y += 1;
        }
        if y >= area.bottom() {
            break;
        }
        let line = Area::new(area.x, y, area.width, 1);
        let around = Area::new(line.x - 2, y, line.width + 4, 1);
        let is_marked = page.marked.contains(reference);
        let is_chosen = page.task_at.as_ref() == Some(&id);
        if is_marked && !is_chosen {
            canvas.fill(around, palette.selection.mix(palette.raised, 0.3));
        }
        super::paint_row(canvas, line, screen, Column::Tasks, is_chosen);
        screen.mark(Area::new(line.x - 1, y, 3, 1), Hit::Box(reference.clone()));
        paint_task(canvas, line, screen, entry, Shown { key: Some(&lane.key), is_marked, is_subtask: false });
        screen.mark_row(around, id.clone());
        y += 1;
        if let Some(spot @ Spot::After(target)) = spot(page)
            && *target == id
            && y < area.bottom()
        {
            paint_drop_line(canvas, Area::new(area.x, y, area.width, 1), screen, spot);
            y += 1;
        }
    }
    paint_ends(canvas, area, first as i32, lane.tasks.len() as i32);
}

pub fn title_of_list(screen: &Screen, list: Option<&str>) -> String {
    let list = list.filter(|list| *list != INBOX_NAME);
    let known = list.map(|list| screen.data.tasks.list(list).map_or(list, |list| &list.title));
    known.unwrap_or(INBOX).to_owned()
}

pub fn lists_told(screen: &Screen, rule: &Rule) -> Vec<String> {
    rule.lists.iter().map(|list| title_of_list(screen, Some(list))).collect()
}

fn rule_told(screen: &Screen, key: &GroupKey) -> Option<String> {
    let tasks = &screen.data.tasks;
    let GroupKey::Quarter(quarter) = key else { return None };
    let Some(quarter) = quarter else {
        return Some("No rule holds them. S on a field changes its rule".to_owned());
    };
    let rule = tasks.matrix.rule(*quarter);
    let mut told = vec![rule.levels_told(), rule.date.told()];
    told.extend(lists_told(screen, rule));
    told.extend(rule.tags.iter().map(|tag| format!("#{tag}")));
    Some(told.join(", "))
}

fn paint_field(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, lane: &Lane, chosen: Option<usize>) {
    let palette = canvas.palette;
    card(canvas, area);
    let id = RowId::Group(lane.key.clone());
    if matches!(spot(&screen.tasks), Some(Spot::On(on)) if *on == id) {
        let inside = Area::new(area.x, area.y + 1, area.width, area.height - 2);
        canvas.fill(inside, palette.raised.mix(palette.accent, 0.18));
    }
    let title = Area::new(area.x + 1, area.y + 1, area.width - 2, 1);
    paint_lane_title(canvas, title, screen, lane);
    screen.mark_row(title, id.clone());
    let mut inner = Area::new(area.x + 3, area.y + 2, area.width - 6, area.height - 3);
    if area.height >= ROOM_FOR_A_RULE + FOLDED_FIELD
        && let Some(rule) = rule_told(screen, &lane.key)
    {
        let ink = Ink::new(palette.muted);
        let end = canvas.text(title.x + 1, inner.y, &canvas.fit(&rule, title.width - 2), ink);
        screen.mark(Area::new(title.x, inner.y, end - title.x, 1), Hit::Rules(lane.key.clone()));
        inner = Area::new(inner.x, inner.y + 2, inner.width, inner.height - 2);
    }
    if inner.height > 0 {
        if lane.tasks.is_empty() {
            let told = canvas.fit(nothing_in(&screen.tasks, lane), title.width - 1);
            canvas.hint(title.x + 1, inner.y, &told, Ink::new(palette.muted));
        }
        paint_lines(canvas, inner, screen, lane, chosen);
    }
    screen.mark_row(area, id);
    screen.tasks.shelves.shown.borrow_mut().push((lane.key.clone(), area));
}

pub fn paint_matrix(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let page = &screen.tasks;
    let lanes = page.lanes();
    page.shelves.shown.borrow_mut().clear();
    let seen = in_sight(page, &lanes);
    let at = seen.map_or(0, |(at, _)| at);
    let card_of = |lane: usize| seen.filter(|(at, _)| *at == lane).and_then(|(_, card)| card);
    let mut paint = |lane: usize, place: Area| {
        if let Some(found) = lanes.get(lane) {
            paint_field(canvas, place, screen, found, card_of(lane));
        }
    };
    if area.width < NARROW {
        let folded = FOLDED_FIELD * (lanes.len() as i32 - 1);
        let mut y = area.y;
        for lane in 0..lanes.len() {
            let height = if lane == at { area.height - folded } else { FOLDED_FIELD };
            paint(lane, Area::new(area.x, y, area.width, height));
            y += height;
        }
        return;
    }
    let left_out = if lanes.len() > LEFT_OUT { (area.height / 4).max(6) } else { 0 };
    let height = area.height - left_out;
    let larger = if is_low(area) { height * 3 / 5 } else { (height + 1) / 2 };
    let is_upper_larger = !is_low(area) || at < 2;
    let upper = if is_upper_larger { larger } else { height - larger };
    let left = (area.width - GAP) / 2;
    let right = area.width - GAP - left;
    let places = [
        Area::new(area.x, area.y, left, upper),
        Area::new(area.x + left + GAP, area.y, right, upper),
        Area::new(area.x, area.y + upper, left, height - upper),
        Area::new(area.x + left + GAP, area.y + upper, right, height - upper),
        Area::new(area.x, area.y + height, area.width, left_out),
    ];
    for (lane, place) in places.into_iter().enumerate() {
        paint(lane, place);
    }
}
