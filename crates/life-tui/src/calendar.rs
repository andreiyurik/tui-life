use crate::details::Detail;
use crate::page::Page;
use crate::screen::{RowId, Screen};
use crate::tasks::{Column, Scroll};
use crate::timegrid::{Grip, Place, Rows, fitting, later, minutes_a_row, open_hours, stretch_of};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::Snapshot;
use life_core::action::When;
use life_core::calendar::{Plan, PlanKind};
use life_core::capture::Target;
use life_core::filter::Filter;
use life_core::hours::{DAY_LONG, Stretch, UNKNOWN_LENGTH, blocks_on, clock, clock_time, minute_of};
use life_core::series::days_between;
use life_core::tasks::INBOX;
use life_core::text::short_length;
use life_core::today::{Entry, EntryType};
use life_core::views::{CalendarChoices, CalendarView};
use std::cell::Cell;
use std::collections::BTreeSet;

const STEP_BETWEEN_EMPTY_TIMES: u32 = 30;
const AGENDA_DAYS: i64 = 60;
pub(crate) const AGENDA_PERIOD: i64 = 14;
pub const LEAST_DAYS_WIDTH: i32 = 56;
pub const WAITING_WIDTH: i32 = 32;
pub const DETAILS_WIDTH: i32 = 44;
static EMPTY_PLACE: RowId = RowId::Calendar;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Held(Grip),
    Nudged,
    Placing,
    Asking,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Draft {
    pub reference: Option<String>,
    pub title: String,
    pub kind: PlanKind,
    pub list: Option<String>,
    pub had_a_day: bool,
    pub repeats: bool,
    pub before: When,
    pub when: When,
    pub way: Way,
    pub over: Option<Place>,
}

impl Draft {
    pub fn new(day: Date, stretch: Stretch) -> Self {
        let (minute, minutes) = (Some(stretch.from), Some(stretch.minutes()));
        let when = When { day, last_day: None, minute, minutes };
        Self {
            reference: None,
            title: String::new(),
            kind: PlanKind::Task,
            list: None,
            had_a_day: false,
            repeats: false,
            before: when,
            when,
            way: Way::Held(Grip::New(day, stretch)),
            over: None,
        }
    }

    pub fn on_days(day: Date) -> Self {
        let when = When { day, last_day: None, minute: None, minutes: None };
        let way = Way::Held(Grip::NewDays(day));
        Self { before: when, when, way, ..Self::new(day, Stretch::new(0, 1)) }
    }

    pub fn of(entry: &Entry, day: Date, way: Way) -> Self {
        let nowhere = When { day, last_day: None, minute: None, minutes: entry.minutes };
        let before = When::of(entry).unwrap_or(nowhere);
        Self {
            reference: Some(entry.reference.clone()),
            title: entry.text.clone(),
            kind: match entry.entry_type {
                EntryType::Event => PlanKind::Event,
                _ => PlanKind::Task,
            },
            list: entry.list.clone(),
            had_a_day: entry.day.is_some(),
            repeats: entry.is_repeating() || entry.expected,
            before,
            when: before,
            way,
            over: None,
        }
    }

    pub fn is_held(&self) -> bool {
        matches!(self.way, Way::Held(_))
    }

    pub fn is_nudged(&self) -> bool {
        self.way == Way::Nudged
    }

    pub fn is_about(&self, reference: &str) -> bool {
        self.reference.as_deref() == Some(reference)
    }

    pub fn is_different(&self) -> bool {
        self.when != self.before || !self.had_a_day
    }

    pub fn is_on(&self, day: Date) -> bool {
        (self.when.day..=self.when.last_day.unwrap_or(self.when.day)).contains(&day)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum WaitingRow {
    List { filter: Filter, title: String, count: usize, is_folded: bool },
    Task(Box<Entry>),
}

impl WaitingRow {
    pub fn id(&self) -> RowId {
        match self {
            Self::List { filter, .. } => RowId::List(filter.clone()),
            Self::Task(entry) => RowId::Entry(entry.reference.clone()),
        }
    }

    fn is_a_stop(&self) -> bool {
        matches!(self, Self::Task(_) | Self::List { is_folded: true, .. })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stop {
    pub day: Date,
    pub minute: Option<u32>,
    pub thing: Option<RowId>,
}

pub struct CalendarPage {
    pub day: Date,
    pub minute: Option<u32>,
    pub length: Option<u32>,
    pub thing: Option<RowId>,
    pub column: Column,
    pub is_open: bool,
    pub is_night_open: bool,
    pub is_night_open_to_drop: bool,
    pub scrolls: [Cell<Scroll>; 3],
    pub waiting: Vec<WaitingRow>,
    pub folded: BTreeSet<Filter>,
    pub came_from: Option<CalendarView>,
    pub(crate) first: Date,
    today: Date,
    pub(crate) beside: Column,
    entry: Option<Entry>,
    pub(crate) detail_at: RowId,
    pub(crate) waiting_at: Option<RowId>,
    shown: Cell<CalendarView>,
    height: Cell<i32>,
    pub(crate) is_fresh: Cell<bool>,
    is_a_strip: Cell<bool>,
    room: Cell<(i32, i32, i32)>,
}

impl CalendarPage {
    pub fn new(today: Date) -> Self {
        Self {
            day: today,
            minute: None,
            length: None,
            thing: None,
            column: Column::Tasks,
            is_open: false,
            is_night_open: false,
            is_night_open_to_drop: false,
            scrolls: Default::default(),
            waiting: Vec::new(),
            folded: BTreeSet::new(),
            came_from: None,
            first: today,
            today,
            beside: Column::Tasks,
            entry: None,
            detail_at: RowId::Detail(Detail::Title),
            waiting_at: None,
            shown: Cell::default(),
            height: Cell::new(30),
            is_fresh: Cell::new(true),
            is_a_strip: Cell::new(false),
            room: Cell::new((0, 0, 0)),
        }
    }

    pub fn view(&self) -> CalendarView {
        self.shown.get()
    }

    pub fn fits(&self, view: CalendarView) -> bool {
        let (_, width, height) = self.room.get();
        fitting(view, width, height) == view
    }

    pub fn know_the_room(&self, body: i32, width: i32, height: i32) {
        self.room.set((body, width, height));
    }

    fn fits_beside_the_days(&self, width: i32) -> bool {
        self.room.get().0 >= LEAST_DAYS_WIDTH + width
    }

    pub fn show_as(&self, view: CalendarView) {
        self.shown.set(view);
    }

    pub fn set_height(&self, height: i32) {
        self.height.set(height);
    }

    pub fn stand_as_a_strip(&self, is_a_strip: bool) {
        self.is_a_strip.set(is_a_strip);
    }

    pub fn take_fresh(&self) -> bool {
        self.is_fresh.replace(false)
    }

    pub fn selected(&self) -> Option<&RowId> {
        match self.column {
            Column::Lists => self.waiting_at.as_ref(),
            Column::Tasks => Some(self.thing.as_ref().unwrap_or(&EMPTY_PLACE)),
            Column::Details => Some(&self.detail_at),
        }
    }

    pub fn detail_at(&self) -> &RowId {
        &self.detail_at
    }

    pub fn waiting_at(&self) -> Option<&RowId> {
        self.waiting_at.as_ref()
    }

    pub fn beside(&self) -> Column {
        self.beside
    }

    pub fn shown_task(&self) -> Option<&str> {
        let id = if self.beside == Column::Lists { &self.waiting_at } else { &self.thing };
        match id.as_ref()? {
            RowId::Entry(reference) => Some(reference),
            _ => None,
        }
    }

    pub fn entry<'a>(&'a self, data: &'a Snapshot, reference: &str) -> Option<&'a Entry> {
        let kept = self.entry.as_ref().filter(|entry| entry.reference == reference);
        kept.or_else(|| data.entries.iter().find(|entry| entry.reference == reference))
    }

    pub fn enter(&mut self, column: Column) {
        if column == Column::Details {
            self.is_open = self.shown_task().is_some();
            self.column = if self.is_open { column } else { self.column };
        } else {
            let beside = DETAILS_WIDTH + if column == Column::Lists { WAITING_WIDTH } else { 0 };
            self.is_open &= self.fits_beside_the_days(beside);
            self.beside = column;
            self.column = column;
        }
        self.follow(self.column);
    }

    pub fn close_details(&mut self) {
        self.is_open = false;
        self.enter(self.beside);
    }

    pub fn follow(&self, column: Column) {
        let scroll = &self.scrolls[column as usize];
        scroll.set(Scroll { is_free: false, ..scroll.get() });
    }

    pub fn list_of_waiting(&self, task: &str) -> Option<Filter> {
        let is_it = |row: &WaitingRow| matches!(row, WaitingRow::Task(entry) if entry.reference == task);
        let at = self.waiting.iter().position(is_it)?;
        self.waiting[..at].iter().rev().find_map(|row| match row {
            WaitingRow::List { filter, .. } => Some(filter.clone()),
            WaitingRow::Task(_) => None,
        })
    }

    pub fn wheel(&self, column: Column, by: i32) {
        let scroll = &self.scrolls[column as usize];
        scroll.set(Scroll { offset: (scroll.get().offset + by).max(0), is_free: true });
    }

    pub fn choose_detail(&mut self, id: RowId) {
        self.detail_at = id;
        self.enter(Column::Details);
    }

    pub fn step_detail(&mut self, stops: &[Detail], by: isize) {
        let RowId::Detail(now) = &self.detail_at else { return };
        if let Some(stop) = crate::details::stepped(stops, now, by) {
            self.detail_at = RowId::Detail(stop.clone());
            self.follow(Column::Details);
        }
    }

    pub fn first(&self) -> Date {
        self.first
    }

    pub fn month(&self) -> Date {
        self.first.first_of_month()
    }

    pub fn start_at(&mut self, day: Date) {
        self.first = day;
    }

    pub fn look_at(&mut self, day: Date) {
        self.day = day;
        if self.view() == CalendarView::Month {
            self.first = if self.visible_days().contains(&day) { self.first } else { day };
            return;
        }
        let last = later(self.first, self.days_ahead() - 1);
        let far = later(last, 1);
        self.first = match () {
            () if day >= self.first && day <= last => self.first,
            () if day == far => later(self.first, 1),
            () => day,
        };
    }

    fn days_ahead(&self) -> i64 {
        match self.view() {
            CalendarView::ThreeDays => 3,
            CalendarView::Agenda => AGENDA_DAYS,
            _ => 1,
        }
    }

    pub fn visible_days(&self) -> Vec<Date> {
        let from_monday = i64::from(self.day.weekday().to_monday_zero_offset());
        let (first, count) = match self.view() {
            CalendarView::Day => (self.day, 1),
            CalendarView::ThreeDays | CalendarView::Agenda => (self.first, self.days_ahead()),
            CalendarView::Week => (later(self.day, -from_monday), 7),
            CalendarView::Month => {
                let month = self.month();
                let before = i64::from(month.weekday().to_monday_zero_offset());
                let count = before + i64::from(month.days_in_month());
                (later(month, -before), (count + 6) / 7 * 7)
            }
            CalendarView::Year => (self.day.first_of_year(), i64::from(self.day.days_in_year())),
        };
        first.series(1.day()).take(count as usize).collect()
    }

    pub fn shows_hours(&self) -> bool {
        self.view().days_with_hours().is_some()
    }
}

pub fn row_of_plan(plan: &Plan) -> Option<RowId> {
    match plan.kind {
        PlanKind::Event | PlanKind::Task => Some(RowId::Entry(plan.reference.clone())),
        PlanKind::Bill if plan.expected => None,
        PlanKind::Bill => Some(RowId::Bill(plan.reference.clone())),
        PlanKind::Deadline => Some(RowId::Goal(plan.reference.clone())),
        PlanKind::Countdown => Some(RowId::Countdown(plan.reference.clone())),
    }
}

impl Screen {
    pub fn is_on_calendar(&self) -> bool {
        self.page == Page::Calendar && !self.is_focused
    }

    pub fn choices(&self) -> &CalendarChoices {
        self.tasks.views.calendar()
    }

    pub fn chosen_view(&self) -> CalendarView {
        self.choices().view.unwrap_or_default()
    }

    pub fn things_on(&self, day: Date) -> impl Iterator<Item = &Plan> {
        self.data.calendar.on(day).iter().filter(|plan| self.choices().shows(plan))
    }

    pub fn in_order_on(&self, day: Date) -> Vec<&Plan> {
        let mut plans: Vec<&Plan> = self.things_on(day).collect();
        plans.sort_by_key(|plan| {
            let starts = plan.starts();
            (plan.last_day.is_none(), plan.done, starts.is_none(), starts)
        });
        plans
    }

    pub fn all_day_on(&self, day: Date) -> Vec<&Plan> {
        let mut plans: Vec<&Plan> = self.things_on(day).filter(|plan| plan.starts().is_none()).collect();
        plans.sort_by_key(|plan| plan.last_day.map_or((true, plan.first_day), |_| (false, plan.first_day)));
        plans
    }

    pub fn timed_on(&self, day: Date) -> Vec<(&Plan, Stretch)> {
        let mut blocks = blocks_on(&self.data.calendar, day);
        blocks.retain(|(plan, _)| self.choices().shows(plan));
        blocks
    }

    fn open_hours(&self) -> Stretch {
        let page = &self.calendar;
        let days = page.visible_days();
        let taken = days.iter().flat_map(|day| self.timed_on(*day)).map(|(_, stretch)| stretch);
        let drafted = self.draft.as_ref().filter(|draft| !draft.is_held());
        let drafted = drafted.and_then(|draft| stretch_of(draft.when)?.within(Stretch::new(0, DAY_LONG)));
        let chosen = page.minute.filter(|_| page.thing.is_none());
        let chosen = chosen.map(|minute| Stretch::new(minute, minute + 1));
        open_hours(taken.chain(drafted).chain(chosen), page.is_night_open || page.is_night_open_to_drop)
    }

    pub fn hour_rows(&self) -> Rows {
        let height = self.calendar.height.get();
        Rows { step: minutes_a_row(height), open: self.open_hours() }.filling(height)
    }

    pub fn open_the_night_to_drop(&mut self, is_open: bool, minute: u32) {
        let before = self.hour_rows().row_of(minute);
        self.calendar.is_night_open_to_drop = is_open;
        let after = self.hour_rows().row_of(minute);
        self.calendar.wheel(Column::Tasks, after - before);
    }

    fn stops_of_a_day(&self, day: Date) -> Vec<Stop> {
        let place = |minute: Option<u32>| Stop { day, minute, thing: None };
        let named = |plan: &Plan, minute: Option<u32>| {
            row_of_plan(plan).map(|id| Stop { day, minute, thing: Some(id) })
        };
        if !self.calendar.shows_hours() {
            let plans = self.in_order_on(day).into_iter();
            return plans.filter_map(|plan| named(plan, plan.starts())).collect();
        }
        let open = self.hour_rows().open;
        let blocks = self.timed_on(day);
        let is_free = |minute: &u32| {
            *minute >= open.from
                && *minute < open.to
                && !blocks.iter().any(|(_, taken)| taken.from <= *minute && *minute < taken.to)
        };
        let marks = (open.from..open.to).step_by(STEP_BETWEEN_EMPTY_TIMES as usize);
        let ends = blocks.iter().map(|(_, taken)| taken.to);
        let free: BTreeSet<u32> = marks.chain(ends).filter(is_free).collect();
        let mut timed: Vec<Stop> = free.into_iter().map(|minute| place(Some(minute))).collect();
        timed.extend(blocks.iter().filter_map(|(plan, taken)| named(plan, Some(taken.from))));
        timed.sort_by_key(|stop| stop.minute);
        let all_day = self.all_day_on(day).into_iter().filter_map(|plan| named(plan, None));
        std::iter::once(place(None)).chain(all_day).chain(timed).collect()
    }

    fn stand_on(&mut self, stop: Stop) {
        let Stop { day, minute, thing } = stop;
        let is_same = self.calendar.thing == thing;
        self.calendar.look_at(day);
        self.calendar.length = None;
        self.calendar.minute = minute;
        if !is_same {
            self.calendar.detail_at = RowId::Detail(Detail::Title);
            self.calendar.scrolls[Column::Details as usize].set(Scroll::default());
        }
        self.calendar.thing = thing;
        self.keep_the_entry();
        self.calendar.enter(Column::Tasks);
    }

    fn keep_the_entry(&mut self) {
        let is_known = |entry: &Entry, reference: &str| entry.reference == reference;
        let Some(reference) = self.calendar.shown_task().map(str::to_owned) else {
            self.calendar.entry = None;
            return;
        };
        let found = self.data.entry(&reference);
        let kept = self.calendar.entry.take().filter(|entry| is_known(entry, &reference));
        self.calendar.entry = found.or(kept.filter(|_| self.writing.is_some()));
    }

    fn standing(&self) -> Stop {
        let CalendarPage { day, minute, thing, .. } = &self.calendar;
        Stop { day: *day, minute: *minute, thing: thing.clone() }
    }

    pub fn step_in_time(&mut self, by: isize) {
        if self.calendar.column == Column::Lists {
            self.step_waiting(by);
            return;
        }
        match self.calendar.view() {
            CalendarView::Year if self.calendar.is_a_strip.get() => {
                self.go_to_day(self.calendar.day.saturating_add((by as i32).months()));
            }
            CalendarView::Month | CalendarView::Year => self.step_days(7 * by as i64),
            CalendarView::Agenda => self.step_things(by),
            _ => {
                let stops = self.stops_of_a_day(self.calendar.day);
                let now = self.standing();
                let next = match stops.iter().position(|stop| *stop == now) {
                    Some(at) => at.saturating_add_signed(by).min(stops.len() - 1),
                    None if by > 0 => {
                        let below = stops.iter().position(|stop| stop.minute > now.minute);
                        below.unwrap_or(stops.len() - 1)
                    }
                    None => stops.iter().rposition(|stop| stop.minute < now.minute).unwrap_or(0),
                };
                self.stand_on(stops[next].clone());
            }
        }
    }

    pub fn step_to_the_end(&mut self, is_last: bool) {
        if self.calendar.column == Column::Lists {
            self.step_waiting(if is_last { isize::MAX } else { -isize::MAX });
            return;
        }
        let day = self.calendar.day;
        match self.calendar.view() {
            CalendarView::Month | CalendarView::Year => {
                self.go_to_day(if is_last { day.last_of_month() } else { day.first_of_month() });
            }
            CalendarView::Agenda => self.step_things(if is_last { isize::MAX } else { -isize::MAX }),
            _ => {
                let stops = self.stops_of_a_day(day);
                let stop = if is_last { stops.last() } else { stops.first() };
                if let Some(stop) = stop.cloned() {
                    self.stand_on(stop);
                }
            }
        }
    }

    pub fn step_things(&mut self, by: isize) {
        if self.calendar.column == Column::Lists {
            self.step_waiting(by);
            return;
        }
        let days = self.calendar.visible_days();
        let all = days.iter().flat_map(|day| self.stops_of_a_day(*day));
        let things: Vec<Stop> = all.filter(|stop| stop.thing.is_some()).collect();
        let now = self.standing();
        let is_after = |stop: &Stop| (stop.day, stop.minute) >= (now.day, now.minute);
        let next = match things.iter().position(|stop| *stop == now) {
            Some(at) => Some(at.saturating_add_signed(by).min(things.len() - 1)),
            None if by > 0 => things.iter().position(is_after),
            None => things.iter().rposition(|stop| !is_after(stop)),
        };
        if let Some(stop) = next.and_then(|next| things.get(next)).cloned() {
            self.stand_on(stop);
        }
    }

    pub fn step_days(&mut self, by: i64) {
        self.go_to_day(later(self.calendar.day, by));
    }

    pub fn go_to_day(&mut self, day: Date) {
        let minute = self.calendar.minute;
        self.calendar.look_at(day);
        let stop = match self.calendar.view() {
            CalendarView::Month | CalendarView::Year => Stop { day, minute, thing: None },
            CalendarView::Agenda => {
                let first = self.stops_of_a_day(day).into_iter().next();
                first.unwrap_or(Stop { day, minute, thing: None })
            }
            _ => self.stop_near(day, minute),
        };
        self.stand_on(stop);
    }

    fn stop_near(&self, day: Date, minute: Option<u32>) -> Stop {
        let empty = Stop { day, minute, thing: None };
        let Some(minute) = minute else {
            let first = self.stops_of_a_day(day).into_iter().find(|stop| stop.thing.is_some());
            return first.filter(|stop| stop.minute.is_none()).unwrap_or(empty);
        };
        let blocks = self.timed_on(day);
        let here = blocks.iter().find(|(_, taken)| taken.from <= minute && minute < taken.to);
        let named = here.and_then(|(plan, taken)| Some((row_of_plan(plan)?, taken.from)));
        named.map_or(empty, |(id, from)| Stop { day, minute: Some(from), thing: Some(id) })
    }

    pub fn step_period(&mut self, by: i32) {
        let first = self.calendar.first;
        let is_beside_the_month =
            self.calendar.view() == CalendarView::Month && self.calendar.day.month() != first.month();
        let day = if is_beside_the_month { first } else { self.calendar.day };
        let moved = |day: Date| match self.calendar.view() {
            CalendarView::Day => later(day, i64::from(by)),
            CalendarView::ThreeDays => later(day, 3 * i64::from(by)),
            CalendarView::Week => later(day, 7 * i64::from(by)),
            CalendarView::Month => day.saturating_add(by.months()),
            CalendarView::Year => day.saturating_add(by.years()),
            CalendarView::Agenda => later(day, AGENDA_PERIOD * i64::from(by)),
        };
        let (day, first) = (moved(day), moved(first));
        self.calendar.first = first;
        self.go_to_day(if self.calendar.view() == CalendarView::Agenda { first } else { day });
        self.calendar.scrolls[Column::Tasks as usize].set(Scroll::default());
    }

    pub fn go_to_now(&mut self) {
        let today = self.data.today.day;
        self.calendar.first = today;
        let half_hour = minute_of(self.now.time()) / STEP_BETWEEN_EMPTY_TIMES * STEP_BETWEEN_EMPTY_TIMES;
        self.calendar.minute = Some(half_hour);
        self.go_to_day(today);
        self.calendar.is_fresh.set(true);
    }

    pub fn show_view(&mut self, view: CalendarView) {
        let had_hours = self.calendar.shows_hours();
        self.calendar.shown.set(view);
        self.calendar.first = self.calendar.day;
        self.calendar.is_fresh.set(!had_hours);
        if view == CalendarView::Year {
            self.calendar.thing = None;
        }
        self.calendar.scrolls[Column::Tasks as usize].set(Scroll::default());
    }

    pub fn choose_place(&mut self, place: Place) {
        let thing = None;
        match place {
            Place::Time(day, row) => self.stand_on(Stop { day, minute: Some(row.from), thing }),
            Place::AllDay(day) => self.stand_on(Stop { day, minute: None, thing }),
            Place::Day(day) => {
                let minute = self.calendar.minute;
                self.stand_on(Stop { day, minute, thing });
            }
            Place::ToPlan => {}
        }
    }

    pub fn choose_after(&mut self, when: When) {
        let end = stretch_of(when).map(|stretch| stretch.to).filter(|end| *end < DAY_LONG);
        self.calendar.look_at(when.day);
        self.calendar.thing = None;
        self.calendar.length = None;
        self.calendar.minute = end.or(when.minute);
    }

    pub fn follow_draft(&mut self, when: When) {
        if self.is_on_timeline() {
            self.tasks.timeline.look_at(when);
            return;
        }
        self.calendar.look_at(when.day);
        self.calendar.minute = when.minute;
        self.calendar.follow(Column::Tasks);
    }

    pub fn is_to_plan_shown(&self) -> bool {
        let page = &self.calendar;
        let beside = WAITING_WIDTH + if page.is_open { DETAILS_WIDTH } else { 0 };
        self.choices().shows_to_plan && (page.column == Column::Lists || page.fits_beside_the_days(beside))
    }

    pub fn is_shown_beside_the_list(&self) -> bool {
        self.calendar.fits_beside_the_days(WAITING_WIDTH)
    }

    pub fn nearest_row(&self, place: Place) -> Place {
        let Place::Time(day, row) = place else { return place };
        let rows = self.hour_rows();
        let edge = if row.from == 0 { row.to.saturating_sub(1) } else { row.from };
        Place::Time(day, rows.covers(rows.row_of(edge)))
    }

    pub fn choose_minute(&mut self, minute: u32, length: Option<u32>) {
        let day = self.calendar.day;
        self.stand_on(Stop { day, minute: Some(minute), thing: None });
        self.calendar.length = length;
    }

    pub fn choose_thing(&mut self, id: RowId, day: Date) {
        let minute = self.things_on(day).find(|plan| row_of_plan(plan).as_ref() == Some(&id));
        let minute = minute.and_then(Plan::starts);
        let has_hours = self.calendar.shows_hours();
        let minute = if has_hours { minute } else { minute.or(self.calendar.minute) };
        self.stand_on(Stop { day, minute, thing: Some(id) });
    }

    pub fn select_on_calendar(&mut self, id: RowId) {
        match id {
            RowId::Detail(_) => self.calendar.choose_detail(id),
            RowId::List(_) => self.choose_waiting(id),
            RowId::Entry(_) if self.calendar.column == Column::Lists && self.is_waiting(&id) => {
                self.choose_waiting(id);
            }
            RowId::Calendar => {
                self.calendar.thing = None;
                self.calendar.enter(Column::Tasks);
            }
            _ => match self.visible_day_of(&id) {
                Some(day) => self.choose_thing(id, day),
                None if self.is_waiting(&id) => self.choose_waiting(id),
                None => {}
            },
        }
    }

    pub fn visible_day_of(&self, id: &RowId) -> Option<Date> {
        let days = self.calendar.visible_days();
        std::iter::once(self.calendar.day).chain(days).find(|day| self.holds(*day, id))
    }

    fn holds(&self, day: Date, id: &RowId) -> bool {
        let is_it = |plan: &Plan| row_of_plan(plan).as_ref() == Some(id);
        self.things_on(day).any(is_it) || self.timed_on(day).into_iter().any(|(plan, _)| is_it(plan))
    }

    pub fn is_waiting(&self, id: &RowId) -> bool {
        self.choices().shows_to_plan && self.calendar.waiting.iter().any(|row| row.id() == *id)
    }

    pub fn choose_waiting(&mut self, id: RowId) {
        if self.calendar.waiting_at.as_ref() != Some(&id) {
            self.calendar.detail_at = RowId::Detail(Detail::Title);
        }
        self.calendar.waiting_at = Some(id);
        self.calendar.enter(Column::Lists);
        self.keep_the_entry();
    }

    fn step_waiting(&mut self, by: isize) {
        let stops: Vec<RowId> =
            self.calendar.waiting.iter().filter(|row| row.is_a_stop()).map(WaitingRow::id).collect();
        let at = self.calendar.waiting_at.as_ref().and_then(|id| stops.iter().position(|stop| stop == id));
        let next = at.map_or(0, |at| at.saturating_add_signed(by).min(stops.len().saturating_sub(1)));
        if let Some(id) = stops.into_iter().nth(next) {
            self.choose_waiting(id);
        }
    }

    pub fn fold_waiting(&mut self, filter: &Filter) {
        if !self.calendar.folded.remove(filter) {
            self.calendar.folded.insert(filter.clone());
        }
        self.list_what_waits();
    }

    pub fn list_what_waits(&mut self) {
        let before = std::mem::take(&mut self.calendar.waiting);
        let mut rows = Vec::new();
        let (tasks, today) = (&self.data.tasks, self.data.today.day);
        for (list, waiting) in tasks.to_plan(today) {
            let filter = list.map_or(Filter::Inbox, |list| Filter::List(list.reference.clone()));
            let is_folded = self.calendar.folded.contains(&filter);
            rows.push(WaitingRow::List {
                title: list.map_or(INBOX, |list| &list.title).to_owned(),
                count: waiting.len(),
                is_folded,
                filter,
            });
            if !is_folded {
                rows.extend(waiting.into_iter().map(|entry| WaitingRow::Task(Box::new(entry.clone()))));
            }
        }
        let is_there = |id: &RowId| rows.iter().any(|row| row.id() == *id);
        if self.calendar.waiting_at.as_ref().is_none_or(|id| !is_there(id)) {
            let old = self.calendar.waiting_at.as_ref();
            let at = old.and_then(|id| before.iter().position(|row| row.id() == *id)).unwrap_or(0);
            let (above, below) = before.split_at(at.min(before.len()));
            let near = below.iter().chain(above.iter().rev()).filter(|row| row.is_a_stop());
            let near = near.map(WaitingRow::id).find(|id| is_there(id));
            let first = || rows.iter().find(|row| row.is_a_stop()).map(WaitingRow::id);
            self.calendar.waiting_at = near.or_else(first);
        }
        self.calendar.waiting = rows;
    }

    pub fn waiting_count(&self) -> usize {
        let count = |row: &WaitingRow| if let WaitingRow::List { count, .. } = row { *count } else { 0 };
        self.calendar.waiting.iter().map(count).sum()
    }

    pub fn learn_calendar(&mut self) {
        let (known, today) = (self.calendar.today, self.data.today.day);
        if known != today {
            self.calendar.today = today;
            if self.calendar.first == known {
                self.calendar.first = today;
            }
            if self.calendar.day == known && self.calendar.thing.is_none() {
                self.calendar.look_at(today);
            }
        }
        self.list_what_waits();
        if self.draft.is_some() {
            return;
        }
        let day = self.calendar.day;
        let is_there = self.calendar.thing.as_ref().is_none_or(|id| self.holds(day, id));
        if !is_there {
            let moved = self.calendar.thing.as_ref().and_then(|id| self.visible_day_of(id));
            match (moved, self.calendar.thing.clone()) {
                (Some(day), Some(id)) => {
                    let column = self.calendar.column;
                    self.choose_thing(id, day);
                    self.calendar.enter(column);
                }
                _ if self.writing.is_some() => {}
                _ => {
                    self.calendar.thing = None;
                    if self.calendar.beside == Column::Tasks && self.calendar.is_open {
                        self.calendar.close_details();
                    }
                }
            }
        }
        self.keep_the_entry();
        if self.calendar.is_open && self.calendar.shown_task().is_none() && self.writing.is_none() {
            self.calendar.close_details();
        }
    }

    pub fn follow_thing(&mut self, reference: &str) {
        let Some(entry) = self.data.entry(reference) else { return };
        let Some(day) = entry.day else { return };
        let visible = self.calendar.visible_days();
        let day = visible.iter().copied().find(|day| entry.is_on(*day)).unwrap_or(day);
        self.calendar.look_at(day);
        self.choose_thing(RowId::Entry(reference.to_owned()), day);
    }

    pub fn chosen_when(&self) -> When {
        let page = &self.calendar;
        let minute = page.minute.filter(|_| page.shows_hours() && page.thing.is_none());
        When { day: page.day, last_day: None, minute, minutes: page.length.filter(|_| minute.is_some()) }
    }

    pub fn target_on_calendar(&self) -> Target {
        if self.calendar.beside == Column::Lists {
            let list = match self.calendar.waiting_at() {
                Some(RowId::List(filter)) => Some(filter.clone()),
                Some(RowId::Entry(task)) => self.calendar.list_of_waiting(task),
                _ => None,
            };
            let list =
                list.and_then(|filter| if let Filter::List(list) = filter { Some(list) } else { None });
            return Target { list, ..Target::default() };
        }
        let When { day, minute, minutes, .. } = self.chosen_when();
        Target { day: Some(day), time: minute.map(clock), minutes, ..Target::default() }
    }

    pub fn draft_told(&self) -> Option<String> {
        let draft = self.draft.as_ref()?;
        let when = self.place_in_words(draft.when);
        let title = &draft.title;
        Some(match draft.way {
            Way::Held(Grip::New(..) | Grip::NewDays(_)) => format!("Add something on {when}"),
            Way::Held(_) if draft.over == Some(Place::ToPlan) => format!("Take its day away: {title}"),
            Way::Held(_) if draft.over.is_none() && self.is_on_timeline() => {
                format!("Drop it on a day: {title}")
            }
            Way::Held(_) if draft.over.is_none() => format!("Drop it on a time or a day: {title}"),
            Way::Held(Grip::Edge) => {
                let length = short_length(draft.when.minutes.unwrap_or(UNKNOWN_LENGTH));
                format!("Takes {length}, {when}: {title}")
            }
            Way::Held(Grip::FirstDay | Grip::LastDay) => format!("From {when}: {title}"),
            Way::Held(_) => format!("Move to {when}: {title}"),
            Way::Nudged => format!("{when}: {title}"),
            Way::Placing if self.is_on_timeline() => {
                format!("{when}: {title}. h l + - change it, Enter puts it here, Esc cancels")
            }
            Way::Placing => format!("{when}: {title}. hjkl JK move it, Enter puts it here, Esc cancels"),
            Way::Asking => format!("{when}: {title}. Enter this one, e every one, Esc cancels"),
        })
    }

    pub fn hints_on_calendar(&self) -> Vec<(&'static str, &'static str)> {
        let page = &self.calendar;
        let mut hints = vec![("?", "all keys"), ("a", "add")];
        match page.selected() {
            Some(RowId::Detail(_)) => {
                let entry = self.shown_task().and_then(|reference| self.entry(reference));
                hints.extend([("Enter", "change"), ("Space", "done")]);
                if entry.is_some_and(|entry| entry.entry_type == EntryType::Task) {
                    hints.push(("A", "subtask"));
                }
                hints.push(("Esc", "back"));
            }
            _ if page.column == Column::Lists => {
                let has_an_hour = self.chosen_when().minute.is_some();
                let puts = if has_an_hour { "put at the chosen time" } else { "put on the chosen day" };
                hints.extend([("Enter", puts), ("Space", "done"), ("z", "fold"), ("Tab", "calendar")]);
                hints.push(("P", "close"));
            }
            Some(RowId::Calendar) if page.shows_hours() => {
                hints.extend([("hjkl", "choose"), ("J K", "15 min"), ("v", "next view"), ("t", "now")]);
                hints.extend([("P", "to plan"), ("S", "what is shown"), ("gd", "go to a day")]);
            }
            Some(RowId::Calendar) => {
                hints.extend([("hjkl", "choose"), ("Enter", "open"), ("{ }", "things"), ("v", "next view")]);
                hints.extend([("[ ]", "turn"), ("P", "to plan"), ("S", "what is shown")]);
            }
            _ => {
                hints.extend([("Space", "done"), ("Enter", "details"), ("J K", "15 min"), ("+ -", "length")]);
                hints.extend([("w", "carry"), ("m", "day"), ("v", "next view"), ("P", "to plan")]);
            }
        }
        hints
    }

    pub fn place_in_words(&self, when: When) -> String {
        let day = when.day.strftime("%a %-d %b").to_string();
        let to = when.last_day.map(|last| last.strftime(" to %a %-d %b").to_string()).unwrap_or_default();
        let day = format!("{day}{to}");
        match (when.minute, stretch_of(when)) {
            (Some(minute), Some(stretch)) if when.minutes.is_some() => {
                let end = clock_time(stretch.to);
                format!("{day}, {}–{end}", clock(minute))
            }
            (Some(minute), _) => format!("{day}, {}", clock(minute)),
            (None, _) => day,
        }
    }

    pub fn distance_in_words(&self, day: Date) -> String {
        match days_between(self.data.today.day, day) {
            0 => "today".to_owned(),
            1 => "tomorrow".to_owned(),
            -1 => "yesterday".to_owned(),
            days @ 1.. => format!("in {days} days"),
            days => format!("{} days ago", -days),
        }
    }
}
