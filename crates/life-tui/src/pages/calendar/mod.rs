mod agenda;
mod month;
mod time;
pub mod waiting;
mod year;

use super::tasks::paint_details;
use crate::calendar::{DETAILS_WIDTH, Draft, LEAST_DAYS_WIDTH, WAITING_WIDTH, Way, row_of_plan};
use crate::canvas::{Area, Canvas, Ink};
use crate::keys::Act;
use crate::panel::card;
use crate::screen::{Hit, Screen};
use crate::tasks::Column;
use crate::theme::{Fill, Palette, Rgb, Weight};
use crate::timegrid::{Place, bar_rows, fitting};
use jiff::civil::Date;
use life_core::calendar::{Plan, PlanKind};
use life_core::views::CalendarView;

const GAP: i32 = 2;
const WIDE_DETAILS_WIDTH: i32 = 50;
const ROOM_FOR_WIDE_DETAILS: i32 = 160;
const ROOM_FOR_THREE_DAYS: i32 = 90;
const ROOM_FOR_A_TIME: i32 = 22;
const ROOM_FOR_A_TIME_IN_A_CELL: i32 = 13;
const QUESTION_WIDTH: i32 = 52;
const QUESTION_HEIGHT: i32 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    pub waiting: Option<Area>,
    pub days: Option<Area>,
    pub details: Option<Area>,
}

pub fn parts(body: Area, column: Column, shows_waiting: bool, is_open: bool) -> Parts {
    let details_width = if body.width >= ROOM_FOR_WIDE_DETAILS { WIDE_DETAILS_WIDTH } else { DETAILS_WIDTH };
    let is_waiting_first = shows_waiting && (column == Column::Lists || !is_open);
    let mut room = body.width - LEAST_DAYS_WIDTH;
    let mut takes = |is_wanted: bool, width: i32| {
        let fits = is_wanted && room >= width;
        room -= if fits { width } else { 0 };
        fits
    };
    let has_waiting = is_waiting_first && takes(shows_waiting, WAITING_WIDTH);
    let has_details = takes(is_open, details_width);
    let has_waiting = has_waiting || (!is_waiting_first && takes(shows_waiting, WAITING_WIDTH));
    let whole = Some(body);
    match column {
        Column::Lists if !has_waiting => return Parts { waiting: whole, days: None, details: None },
        Column::Details if !has_details => return Parts { waiting: None, days: None, details: whole },
        _ => {}
    }
    let (mut x, mut right) = (body.x, body.right());
    let part = |x: i32, width: i32| Area::new(x, body.y, width, body.height);
    let waiting = has_waiting.then(|| part(x, WAITING_WIDTH - GAP));
    x += if has_waiting { WAITING_WIDTH } else { 0 };
    let details = has_details.then(|| part(right - details_width + GAP, details_width - GAP));
    right -= if has_details { details_width } else { 0 };
    Parts { waiting, days: Some(part(x, right - x)), details }
}

pub fn parts_of(screen: &Screen, body: Area) -> Parts {
    let page = &screen.calendar;
    parts(body, page.column, screen.choices().shows_to_plan, page.is_open)
}

pub fn paint(canvas: &mut Canvas<'_, '_>, body: Area, screen: &Screen) {
    let parts = parts_of(screen, body);
    if let Some(area) = parts.waiting {
        waiting::paint(canvas, area, screen, parts.days.is_none());
    }
    if let Some(area) = parts.details {
        paint_details(canvas, area, screen, parts.days.is_some());
    }
    if let Some(area) = parts.days {
        paint_days(canvas, area, screen, body.width);
    }
}

fn paint_days(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, width: i32) {
    let usual = if width < ROOM_FOR_THREE_DAYS { CalendarView::Day } else { CalendarView::ThreeDays };
    let wanted = screen.choices().view.unwrap_or(usual);
    let inside = Area::new(area.x, area.y + 1, area.width, area.height - 1);
    let view = fitting(wanted, inside.width, inside.height);
    screen.calendar.show_as(view);
    screen.calendar.know_the_room(width, inside.width, inside.height);
    paint_header(canvas, Area::new(area.x, area.y, area.width, 1), screen, (view, inside));
    match view {
        CalendarView::Day | CalendarView::ThreeDays | CalendarView::Week => {
            time::paint(canvas, inside, screen);
        }
        CalendarView::Month => month::paint(canvas, inside, screen),
        CalendarView::Year => year::paint(canvas, inside, screen),
        CalendarView::Agenda => agenda::paint(canvas, inside, screen),
    }
    screen.mark(area, Hit::Column(Column::Tasks));
}

fn several_days(first: Date, last: Date) -> [String; 2] {
    let year = last.strftime(" %Y").to_string();
    let is_one_month = (first.year(), first.month()) == (last.year(), last.month());
    let (start, short_start) = match is_one_month {
        true => (first.strftime("%-d").to_string(), first.strftime("%-d").to_string()),
        false => (first.strftime("%-d %B ").to_string(), first.strftime("%-d %b ").to_string()),
    };
    let dash = if is_one_month { "–" } else { "– " };
    [
        format!("{start}{dash}{}{year}", last.strftime("%-d %B")),
        format!("{short_start}{dash}{}{year}", last.strftime("%-d %b")),
    ]
}

fn titles(screen: &Screen, view: CalendarView) -> Vec<String> {
    let day = screen.calendar.day;
    let days = screen.calendar.visible_days();
    let (first, last) = (days[0], days[days.len() - 1]);
    match view {
        CalendarView::Day => {
            vec![day.strftime("%A, %-d %B %Y").to_string(), day.strftime("%a %-d %b %Y").to_string()]
        }
        CalendarView::ThreeDays => several_days(first, last).to_vec(),
        CalendarView::Week => {
            let [long, short] = several_days(first, last);
            vec![format!("Week {}, {long}", first.iso_week_date().week()), long, short]
        }
        CalendarView::Month => vec![screen.calendar.month().strftime("%B %Y").to_string()],
        CalendarView::Year => vec![day.strftime("%Y").to_string()],
        CalendarView::Agenda => vec![
            first.strftime("From %A, %-d %B %Y").to_string(),
            first.strftime("From %-d %B %Y").to_string(),
            first.strftime("From %-d %b").to_string(),
        ],
    }
}

fn paint_header(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    screen: &Screen,
    (shown, inside): (CalendarView, Area),
) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let place = |canvas: &mut Canvas<'_, '_>, x: i32, text: &str, ink: Ink, hit: Hit| {
        let end = canvas.text(x, line.y, text, ink);
        screen.mark(Area::new(x, line.y, end - x, 1), hit);
        end
    };
    let names = CalendarView::ALL.map(|view| (view, format!(" {} ", view.name())));
    let whole: i32 = names.iter().map(|(_, name)| canvas.width_of(name)).sum();
    let has_every_name = line.width >= whole + 24;
    let mut end = line.right();
    for (view, name) in names.iter().rev().filter(|(view, _)| has_every_name || *view == shown) {
        end -= canvas.width_of(name);
        let area = Area::new(end, line.y, canvas.width_of(name), 1);
        if *view == shown {
            canvas.fill(area, palette.selection);
        }
        let fits = fitting(*view, inside.width, inside.height) == *view;
        let color = match () {
            () if *view == shown => palette.accent,
            () if fits => palette.muted,
            () => palette.muted.mix(palette.base, 0.45),
        };
        let ink = Ink::new(color);
        canvas.text(end, line.y, name, if *view == shown { ink.bold() } else { ink });
        let hit = if has_every_name { Hit::View(*view) } else { Hit::Act(Act::NextView) };
        screen.mark(area, hit);
    }
    let arrows = Ink::new(palette.text);
    let mut x = place(canvas, line.x, "‹ ", arrows, Hit::Period(-1));
    x = place(canvas, x, "› ", arrows, Hit::Period(1));
    let is_today_shown = screen.calendar.visible_days().contains(&screen.data.today.day);
    let room = end - x - 2;
    let titles = titles(screen, shown);
    let title = titles.iter().find(|title| canvas.width_of(title) <= room).or(titles.last());
    let title = canvas.fit(title.map_or("", String::as_str), room);
    let color = if screen.calendar.column == Column::Tasks { palette.accent } else { palette.bright };
    x = place(canvas, x, &title, Ink::new(color).bold(), Hit::Act(Act::GoToDay));
    if !is_today_shown && x + 8 <= end {
        x = place(canvas, x + 2, "today", muted, Hit::Today);
    }
    let waiting = screen.waiting_count();
    let is_listed = screen.choices().shows_to_plan;
    if waiting > 0 && !is_listed {
        let text = format!("{waiting} to plan");
        if x + 4 + canvas.width_of(&text) <= end {
            x = place(canvas, x + 2, &text, muted, Hit::Act(Act::ToPlan));
        }
    }
    let hidden = screen.choices().hidden.len();
    if hidden > 0 {
        let sign = [format!("◌ {hidden} hidden"), format!("◌ {hidden}")];
        if let Some(sign) = sign.iter().find(|sign| x + 4 + canvas.width_of(sign) <= end) {
            place(canvas, x + 2, sign, Ink::new(palette.warn), Hit::Act(Act::Arrange));
        }
    }
}

pub fn hue(palette: Palette, screen: &Screen, kind: PlanKind, list: Option<&str>) -> Rgb {
    let list = list.and_then(|list| screen.data.tasks.list(list));
    match (list, kind) {
        (Some(list), _) => palette.of_list(list),
        (None, PlanKind::Event) => palette.cool,
        (None, PlanKind::Bill | PlanKind::Deadline) => palette.warn,
        (None, PlanKind::Countdown) => palette.accent,
        (None, PlanKind::Task) => palette.muted,
    }
}

fn is_chosen(screen: &Screen, plan: &Plan) -> bool {
    let is_another_moving = screen.draft.as_ref().is_some_and(|draft| !draft.is_about(&plan.reference));
    screen.calendar.column != Column::Lists
        && !is_another_moving
        && screen.calendar.thing.is_some()
        && screen.calendar.thing == row_of_plan(plan)
}

fn fill_of(palette: Palette, screen: &Screen, plan: &Plan) -> Fill {
    let color = hue(palette, screen, plan.kind, plan.list.as_deref());
    let is_carried = screen.draft.as_ref().is_some_and(|draft| draft.is_about(&plan.reference));
    let weight = match () {
        () if is_carried => Weight::Quiet,
        () if is_chosen(screen, plan) => Weight::Strong,
        () if plan.done => Weight::Quiet,
        () => Weight::Calm,
    };
    palette.fill(color, weight)
}

fn fill_of_draft(palette: Palette, screen: &Screen, draft: &Draft) -> Fill {
    if draft.reference.is_none() {
        return palette.fill(palette.accent, Weight::Calm);
    }
    palette.fill(hue(palette, screen, draft.kind, draft.list.as_deref()), Weight::Strong)
}

fn title_ink(screen: &Screen, plan: &Plan, color: Rgb) -> Ink {
    let ink = Ink::new(color);
    match () {
        () if plan.done => ink.struck(),
        () if plan.top || is_chosen(screen, plan) => ink.bold(),
        () => ink,
    }
}

fn sign_of(plan: &Plan) -> &'static str {
    match plan.kind {
        PlanKind::Bill | PlanKind::Deadline => "▲ ",
        PlanKind::Countdown => "◆ ",
        _ if plan.done => "",
        _ if plan.top => "★ ",
        _ if plan.priority.is_some() => "! ",
        _ => "",
    }
}

fn sign_ink(palette: Palette, plan: &Plan) -> Ink {
    Ink::new(match (plan.kind, plan.priority) {
        (PlanKind::Bill | PlanKind::Deadline, _) if plan.expected => palette.muted,
        (PlanKind::Bill | PlanKind::Deadline, _) => palette.warn,
        (_, Some(priority)) if !plan.top => palette.of_priority(priority),
        _ => palette.accent,
    })
}

#[derive(Clone, Copy)]
struct Columns {
    left: i32,
    width: i32,
    count: i32,
}

impl Columns {
    fn x(self, index: usize) -> i32 {
        self.left + self.width * index as i32 / self.count
    }

    fn across(self, first: usize, last: usize, y: i32, height: i32) -> Area {
        Area::new(self.x(first), y, self.x(last + 1) - 1 - self.x(first), height)
    }

    fn cell(self, index: usize, y: i32, height: i32) -> Area {
        self.across(index, index, y, height)
    }

    fn narrowest(self) -> i32 {
        self.width / self.count
    }
}

struct Bar<'a> {
    plan: &'a Plan,
    first: usize,
    last: usize,
    row: i32,
}

fn bars_on<'a>(days: &[Date], plans_on: impl Fn(Date) -> Vec<&'a Plan>) -> Vec<Bar<'a>> {
    let mut bars: Vec<Bar<'a>> = Vec::new();
    for (index, day) in days.iter().enumerate() {
        for plan in plans_on(*day) {
            let is_same =
                |bar: &&mut Bar<'a>| plan.last_day.is_some() && bar.plan.reference == plan.reference;
            match bars.iter_mut().find(is_same) {
                Some(bar) => bar.last = index,
                None => bars.push(Bar { plan, first: index, last: index, row: 0 }),
            }
        }
    }
    bars.sort_by_key(|bar| (bar.plan.last_day.is_none(), bar.first));
    let spans: Vec<(i32, i32)> = bars.iter().map(|bar| (bar.first as i32, bar.last as i32)).collect();
    for (bar, row) in bars.iter_mut().zip(bar_rows(&spans)) {
        bar.row = row as i32;
    }
    bars
}

fn hidden_on(bars: &[Bar<'_>], index: usize, rows: i32) -> usize {
    bars.iter().filter(|bar| bar.row >= rows && (bar.first..=bar.last).contains(&index)).count()
}

fn paint_bar(
    canvas: &mut Canvas<'_, '_>,
    y: i32,
    screen: &Screen,
    bar: &Bar<'_>,
    (days, columns): (&[Date], Columns),
) {
    let area = columns.across(bar.first, bar.last, y, 1);
    let palette = canvas.palette;
    let plan = bar.plan;
    let fill = fill_of(palette, screen, plan);
    let is_beside_its_like = bar.row % 2 == 1 && !is_chosen(screen, plan);
    canvas.fill(area, if is_beside_its_like { fill.paper.mix(palette.raised, 0.3) } else { fill.paper });
    let edge = Ink::new(fill.edge);
    let starts_before = plan.last_day.is_some() && plan.first_day < days[bar.first];
    let ends_after = plan.last_day.is_some_and(|last| last > days[bar.last]);
    canvas.text(area.x, area.y, if starts_before { "‹" } else { "▎" }, edge);
    let end = if ends_after { canvas.right(area.right(), area.y, "›", edge) } else { area.right() };
    let mut x = area.x + 1;
    if let Some(time) = plan.time.as_ref().filter(|_| !starts_before && area.width >= ROOM_FOR_A_TIME) {
        x = canvas.text(x, area.y, time, Ink::new(fill.aside)) + 1;
    }
    x = canvas.text(x, area.y, sign_of(plan), sign_ink(palette, plan));
    canvas.text(x, area.y, &canvas.fit(&plan.text, end - x), title_ink(screen, plan, fill.ink));
    for (index, day) in days.iter().enumerate().take(bar.last + 1).skip(bar.first) {
        let cell = columns.cell(index, y, 1);
        let width = cell.width + i32::from(index < bar.last);
        mark_plan(screen, Area::new(cell.x, y, width, 1), plan, *day);
    }
}

fn mark_plan(screen: &Screen, area: Area, plan: &Plan, day: Date) {
    if let Some(id) = row_of_plan(plan) {
        screen.mark(area, Hit::Thing(id, day));
    }
}

fn paint_plan_line(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, plan: &Plan, day: Date) {
    let palette = canvas.palette;
    let fill = fill_of(palette, screen, plan);
    let is_bar = is_chosen(screen, plan);
    if is_bar {
        canvas.fill(line, fill.paper);
    }
    canvas.text(line.x, line.y, "▎", Ink::new(fill.edge));
    let mut x = line.x + 1;
    if let Some(time) = plan.time.as_ref().filter(|_| line.width >= ROOM_FOR_A_TIME_IN_A_CELL) {
        let color = if is_bar { fill.aside } else { palette.muted };
        x = canvas.text(x, line.y, time, Ink::new(color)) + 1;
    }
    let sign = sign_of(plan);
    if !sign.is_empty() && x + 4 < line.right() {
        x = canvas.text(x, line.y, sign, sign_ink(palette, plan));
    }
    let is_quiet = plan.done || plan.expected && plan.kind != PlanKind::Event;
    let color = match () {
        () if is_bar => fill.ink,
        () if is_quiet => palette.muted,
        () => palette.text,
    };
    canvas.text(x, line.y, &canvas.fit(&plan.text, line.right() - x), title_ink(screen, plan, color));
    mark_plan(screen, line, plan, day);
}

fn paint_line_of_help(canvas: &mut Canvas<'_, '_>, area: Area, texts: &[&str]) {
    if let Some(text) = texts.iter().find(|text| canvas.width_of(text) <= area.width - 2) {
        canvas.hint_centered(area, area.y, text, Ink::new(canvas.palette.muted));
    }
}

fn is_target(screen: &Screen, day: Date) -> bool {
    let is_new_place = |draft: &Draft| draft.is_on(day) && draft.over != Some(Place::ToPlan);
    let draft = screen.draft.as_ref();
    draft.is_some_and(|draft| is_new_place(draft) && (!draft.is_held() || draft.over.is_some()))
}

pub fn paint_question(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_here = screen.is_on_calendar() || screen.is_on_timeline();
    let draft = screen.draft.as_ref().filter(|_| is_here);
    let Some(draft) = draft.filter(|draft| draft.way == Way::Asking) else { return };
    screen.forget_hits();
    let palette = canvas.palette;
    let (width, height) = (QUESTION_WIDTH.min(area.width), QUESTION_HEIGHT.min(area.height));
    let window = Area::new((area.width - width) / 2, (area.height - height) / 3, width, height);
    canvas.fill(window, palette.base);
    card(canvas, window);
    let inner = Area::new(window.x + 3, window.y + 1, window.width - 6, window.height - 2);
    let title = canvas.fit(&draft.title, inner.width);
    canvas.text(inner.x, inner.y, &title, Ink::new(palette.accent).bold());
    let when = canvas.fit(&screen.place_in_words(draft.when), inner.width);
    canvas.text(inner.x, inner.y + 1, &when, Ink::new(palette.text));
    let mut x = inner.x;
    for (key, does, act) in
        [("Enter", "this one", Act::Toggle), ("e", "every one", Act::EditAll), ("Esc", "cancel", Act::Close)]
    {
        let start = x;
        x = canvas.text(x, inner.y + 3, key, Ink::new(palette.bright)) + 1;
        x = canvas.text(x, inner.y + 3, does, Ink::new(palette.muted));
        screen.mark(Area::new(start, inner.y + 3, x - start, 1), Hit::Act(act));
        x += 3;
    }
    screen.mark(window, Hit::Calendar);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn widths(width: i32, column: Column, shows_waiting: bool, is_open: bool) -> [Option<i32>; 3] {
        let parts = parts(Area::new(0, 0, width, 30), column, shows_waiting, is_open);
        [parts.waiting, parts.days, parts.details].map(|area| area.map(|area| area.width))
    }

    #[test]
    fn columns_stand_beside_the_days_while_there_is_room() {
        assert_eq!(widths(124, Column::Tasks, false, false), [None, Some(124), None]);
        assert_eq!(widths(124, Column::Tasks, true, false), [Some(30), Some(92), None]);
        assert_eq!(widths(124, Column::Details, true, true), [None, Some(80), Some(42)]);
        assert_eq!(widths(124, Column::Lists, true, true), [Some(30), Some(92), None]);
        assert_eq!(widths(174, Column::Tasks, true, true), [Some(30), Some(92), Some(48)]);
    }

    #[test]
    fn a_small_window_shows_one_column_at_a_time() {
        assert_eq!(widths(74, Column::Tasks, true, true), [None, Some(74), None]);
        assert_eq!(widths(74, Column::Lists, true, false), [Some(74), None, None]);
        assert_eq!(widths(74, Column::Details, true, true), [None, None, Some(74)]);
    }

    #[test]
    fn a_period_is_named_shortly() {
        let day = |month: i8, day: i8| Date::new(2026, month, day).unwrap();
        assert_eq!(several_days(day(12, 27), day(12, 29))[0], "27–29 December 2026");
        assert_eq!(several_days(day(11, 30), day(12, 2))[1], "30 Nov – 2 Dec 2026");
    }
}
