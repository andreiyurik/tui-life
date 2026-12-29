use crate::canvas::Area;
use crate::screen::{RowId, Screen};
use crate::tasks::{Scroll, TaskRow, TasksPage};
use crate::timegrid::later;
use jiff::civil::Date;
use life_core::action::When;
use life_core::arrange::{GroupKey, Span};
use life_core::capture::Target;
use life_core::series::days_between;
use life_core::timeline::{Scale, Window};
use life_core::views::TasksView;
use std::cell::Cell;

pub struct Timeline {
    pub day: Date,
    pub last_day: Date,
    pub waiting: Cell<Scroll>,
    pub area: Cell<Area>,
    pub has_room_to_plan: Cell<bool>,
    pub pointed_row: Cell<Option<i32>>,
    pub(crate) first: Cell<Option<Date>>,
    window: Cell<Window>,
    today: Date,
}

impl Timeline {
    pub fn new(today: Date) -> Self {
        Self {
            day: today,
            last_day: today,
            waiting: Cell::default(),
            area: Cell::new(Area::new(0, 0, 0, 0)),
            has_room_to_plan: Cell::new(false),
            pointed_row: Cell::new(None),
            first: Cell::new(None),
            window: Cell::new(Window { first: today, width: 1, scale: Scale::default() }),
            today,
        }
    }

    pub fn learn(&mut self, today: Date) {
        if self.day == self.today {
            self.stand_on(today, later(today, self.length() - 1));
        }
        self.today = today;
    }

    pub fn window(&self) -> Window {
        let painted = self.window.get();
        Window { first: self.first_day(painted.scale), ..painted }
    }

    fn first_day(&self, scale: Scale) -> Date {
        self.first.get().unwrap_or(later(self.today, -scale.days_before_today()))
    }

    pub fn fill(&self, area: Area, scale: Scale) -> Window {
        let window = Window { first: self.first_day(scale), width: area.width, scale };
        self.window.set(window);
        self.area.set(area);
        window
    }

    pub fn length(&self) -> i64 {
        days_between(self.day, self.last_day) + 1
    }

    pub fn when(&self) -> When {
        let last_day = Some(self.last_day).filter(|last| *last > self.day);
        When { day: self.day, last_day, minute: None, minutes: None }
    }

    pub fn stand_on(&mut self, day: Date, last_day: Date) {
        self.day = day;
        self.last_day = last_day.max(day);
        self.pointed_row.set(None);
    }

    pub fn start_at(&self, first: Date) {
        self.first.set(Some(first));
    }

    pub fn follow(&self) {
        self.waiting.set(Scroll { is_free: false, ..self.waiting.get() });
    }

    pub fn wheel_waiting(&self, by: i32) {
        let offset = (self.waiting.get().offset + by).max(0);
        self.waiting.set(Scroll { offset, is_free: true });
    }

    pub fn look_at(&self, when: When) {
        let window = self.window();
        let seen = window.showing(when.day, when.last_day.unwrap_or(when.day));
        if seen != window {
            self.start_at(seen.first);
        }
    }

    pub fn step_period(&mut self, by: i64) {
        let window = self.window();
        let days = window.days();
        let step = by * if days >= 14 { days / 7 * 7 - 7 } else { (days - 1).max(1) };
        self.start_at(later(window.first, step));
        self.stand_on(later(self.day, step), later(self.last_day, step));
    }

    pub fn go_to(&mut self, day: Date) {
        self.stand_on(day, day);
        let window = self.window();
        if day == self.today {
            self.first.set(None);
        } else if window.showing(day, day) != window {
            self.start_at(later(day, -window.scale.days_before_today()));
        }
    }

    pub fn rescale(&self, scale: Scale) {
        let window = self.window();
        let shift = window.scale.days_before_today() - scale.days_before_today();
        self.first.set(self.first.get().map(|first| later(first, shift)));
        self.window.set(Window { scale, ..window });
    }
}

impl TasksPage {
    pub fn waiting_from(&self) -> usize {
        let is_to_plan =
            |row: &TaskRow| matches!(row, TaskRow::Group { key: GroupKey::Span(Span::Someday), .. });
        let is_there = self.view() == TasksView::Timeline && self.views.timeline().shows_to_plan;
        let at = is_there.then(|| self.rows.iter().rposition(is_to_plan)).flatten();
        at.unwrap_or(self.rows.len())
    }

    pub fn is_among_waiting(&self) -> bool {
        self.place_of_task().is_some_and(|at| at >= self.waiting_from())
    }

    pub fn waiting_fits(&self) -> bool {
        self.timeline.has_room_to_plan.get()
    }

    pub fn is_on_days(&self) -> bool {
        self.view() == TasksView::Timeline && self.task_at == Some(RowId::Calendar)
    }
}

impl Screen {
    pub fn is_on_timeline(&self) -> bool {
        self.is_on_tasks() && self.tasks.view() == TasksView::Timeline
    }

    pub fn next_to_plan(&self) -> Option<RowId> {
        let page = &self.tasks;
        let is_planning = self.is_on_timeline() && page.waiting_fits() && page.is_among_waiting();
        let at = page.place_of_task().filter(|_| is_planning)?;
        let is_there = |at: &usize| *at > page.waiting_from();
        let beside = [Some(at + 1), at.checked_sub(1).filter(is_there)];
        beside.into_iter().flatten().find_map(|at| page.rows.get(at)?.id())
    }

    pub fn target_on_timeline(&self, usual: Target) -> Target {
        let page = &self.tasks;
        let today = self.data.today.day;
        let base = Target { day: None, ..usual };
        if page.is_among_waiting() {
            return base;
        }
        if page.is_on_days() {
            let When { day, last_day, .. } = page.timeline.when();
            return Target { day: Some(day), last_day, ..base };
        }
        let joined = match page.chosen_group() {
            Some(key) => key.target(base, &self.data.tasks, today),
            None => base,
        };
        let own = page.shown_task().and_then(|task| self.entry(task)?.day).filter(|day| *day >= today);
        Target { day: joined.day.or(own).or(Some(today)), month: None, ..joined }
    }
}
