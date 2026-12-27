use super::{Typing, Ui};
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{Drag, Hit, Picker, RowId};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::Change;
use life_core::action::on_day;
use opentui::prelude::*;
use std::time::Duration;

const WHEEL_PAUSE: Duration = Duration::from_millis(90);

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Press {
    x: i32,
    y: i32,
    hit: Hit,
    was_chosen: bool,
}

fn entry_of(hit: &Hit) -> Option<&str> {
    match hit {
        Hit::Row(RowId::Entry(reference) | RowId::Leftover(reference)) | Hit::Plan(reference, _) => {
            Some(reference)
        }
        _ => None,
    }
}

fn day_of(hit: &Hit) -> Option<Date> {
    match hit {
        Hit::Day(day) | Hit::Plan(_, day) => Some(*day),
        _ => None,
    }
}

impl Ui {
    pub(super) fn point(&self, event: &MouseEvent) {
        let (x, y) = (i32::from(event.x), i32::from(event.y));
        let hit = self.0.screen.with(|screen| screen.hit(x, y));
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => self.press_on(x, y, hit),
            MouseEventKind::Drag(MouseButton::Left) => self.drag_over(x, y, hit.as_ref()),
            MouseEventKind::Up(MouseButton::Left) => self.release_on(hit.as_ref()),
            MouseEventKind::Moved => self.hover(hit.as_ref().and_then(day_of)),
            MouseEventKind::ScrollUp => self.wheel(hit.as_ref(), -1),
            MouseEventKind::ScrollDown => self.wheel(hit.as_ref(), 1),
            _ => {}
        }
    }

    fn hover(&self, day: Option<Date>) {
        if self.0.screen.with(|screen| screen.hovered_day != day) {
            self.0.screen.update(|screen| screen.hovered_day = day);
        }
    }

    pub(super) fn forget_pointer(&self) {
        if self.0.screen.with(|screen| screen.drag.is_none()) {
            self.hover(None);
        }
    }

    fn wheel(&self, hit: Option<&Hit>, by: i32) {
        let is_calendar =
            matches!(hit, Some(Hit::Day(_) | Hit::Plan(..) | Hit::Month(_) | Hit::Today | Hit::Calendar));
        let now = self.0.app.now();
        let is_soon = self.0.wheeled_at.get().is_some_and(|last| now.duration_since(last) < WHEEL_PAUSE);
        if is_calendar && !is_soon {
            self.0.wheeled_at.set(Some(now));
            self.browse(by);
        }
    }

    fn press_on(&self, x: i32, y: i32, hit: Option<Hit>) {
        let Some(hit) = hit else {
            self.close_picker();
            return;
        };
        let was_chosen = match &hit {
            Hit::Row(id) => self.selected().as_ref() == Some(id),
            Hit::Day(day) | Hit::Plan(_, day) => {
                self.selected() == Some(RowId::Calendar) && self.shown_day() == *day
            }
            _ => false,
        };
        match &hit {
            Hit::Page(page) => self.go(*page),
            Hit::Row(id) => self.select(Some(id.clone())),
            Hit::Month(by) => self.browse(*by),
            Hit::Today if self.is_picking() => self.pick(self.today()),
            Hit::Today => self.open_day(self.today()),
            Hit::Day(day) if self.is_picking() => self.pick(*day),
            Hit::Day(day) | Hit::Plan(_, day) => {
                self.select(Some(RowId::Calendar));
                self.show_day(*day);
            }
            Hit::Calendar => {
                if !self.is_picking() {
                    self.select(Some(RowId::Calendar));
                }
            }
        }
        *self.0.press.borrow_mut() = Some(Press { x, y, hit, was_chosen });
    }

    fn drag_over(&self, x: i32, y: i32, hit: Option<&Hit>) {
        let started = self.0.press.borrow().clone();
        let Some(press) = started else { return };
        if self.0.screen.with(|screen| screen.drag.is_none()) {
            let Some(reference) = entry_of(&press.hit) else { return };
            if hit == Some(&press.hit) || (press.x, press.y) == (x, y) || self.is_picking() {
                return;
            }
            let title = self.0.store.borrow().record("entry", reference).and_then(|record| {
                record.fields.get("text").and_then(|text| text.as_str()).map(str::to_owned)
            });
            let Some(title) = title else { return };
            let reference = reference.to_owned();
            if !self.0.screen.with(|screen| screen.shows_calendar()) {
                self.open_picker_for(reference.clone(), title.clone());
            }
            self.0.screen.update(|screen| screen.drag = Some(Drag { reference, title }));
        }
        self.hover(hit.and_then(day_of));
    }

    fn release_on(&self, hit: Option<&Hit>) {
        let Some(press) = self.0.press.borrow_mut().take() else { return };
        let drag = self.0.screen.with(|screen| screen.drag.clone());
        if let Some(drag) = drag {
            self.0.screen.update(|screen| {
                screen.drag = None;
                screen.hovered_day = None;
            });
            if let Some(day) = hit.and_then(day_of) {
                self.close_picker();
                self.move_entry(&drag.reference, &drag.title, day);
            }
            return;
        }
        if hit != Some(&press.hit) {
            return;
        }
        match press.hit {
            Hit::Day(day) if self.is_picking() => {
                self.pick(day);
                self.confirm_picker();
            }
            Hit::Row(_) if press.was_chosen => self.toggle(),
            Hit::Day(_) if press.was_chosen => self.click_chosen_day(None),
            Hit::Plan(reference, _) if press.was_chosen => self.click_chosen_day(Some(&reference)),
            _ => {}
        }
    }

    fn is_picking(&self) -> bool {
        self.0.screen.with(|screen| screen.picker.is_some())
    }

    pub(super) fn shown_day(&self) -> Date {
        self.0.screen.with(|screen| screen.data.journal.day)
    }

    pub(super) fn browse(&self, months: i32) {
        self.0.screen.update(|screen| {
            let month = screen.shown_month().saturating_add(months.months());
            screen.browsed_month = Some(month);
        });
    }

    pub(super) fn open_day(&self, day: Date) {
        self.go(Page::Journal);
        self.show_day(day);
    }

    pub(super) fn enter_day(&self) {
        if self.is_month_view() {
            self.leave_month_view();
            return;
        }
        match self.0.screen.with(|screen| screen.first_open()) {
            Some(first) => self.select(Some(first)),
            None => self.open_capture(Typing::New, ""),
        }
    }

    fn click_chosen_day(&self, plan: Option<&str>) {
        if !self.is_month_view() {
            self.open_capture(Typing::New, "");
            return;
        }
        self.leave_month_view();
        if let Some(reference) = plan {
            self.select(Some(RowId::Entry(reference.to_owned())));
        }
    }

    fn is_month_view(&self) -> bool {
        self.0.screen.with(|screen| screen.is_month_view)
    }

    fn leave_month_view(&self) {
        self.0.screen.update(|screen| {
            screen.is_month_view = false;
            screen.browsed_month = None;
            screen.leave_calendar();
        });
        self.reveal();
    }

    pub(super) fn toggle_month(&self) {
        if self.is_on_journal() && self.is_month_view() {
            self.leave_month_view();
            return;
        }
        self.go(Page::Journal);
        self.0.screen.update(|screen| {
            screen.is_month_view = true;
            screen.browsed_month = None;
            screen.select(RowId::Calendar);
        });
        self.reveal();
    }

    pub(super) fn step_month(&self, by: i32) {
        if self.is_on_journal() {
            self.show_day(self.shown_day().saturating_add(by.months()));
        }
    }

    pub(super) fn is_on_journal(&self) -> bool {
        self.0.screen.with(|screen| screen.page == Page::Journal && !screen.is_focused)
    }

    pub(super) fn open_picker(&self) {
        let Some(reference) = self.entry_reference() else { return };
        let title = self.selected().map(|id| self.title_of(&id)).unwrap_or_default();
        self.open_picker_for(reference, title);
    }

    fn open_picker_for(&self, reference: String, title: String) {
        let planned = self.0.store.borrow().record("entry", &reference).and_then(|record| {
            record.fields.get("day").and_then(|day| day.as_str()).and_then(|day| day.parse::<Date>().ok())
        });
        let today = self.today();
        let day = planned.unwrap_or(today).max(today);
        self.0.screen.update(|screen| {
            screen.browsed_month = None;
            screen.hovered_day = None;
            screen.picker = Some(Picker { reference, title, day });
        });
    }

    pub(super) fn close_picker(&self) {
        if self.is_picking() {
            self.0.screen.update(|screen| {
                screen.picker = None;
                screen.browsed_month = None;
            });
        }
    }

    fn pick(&self, day: Date) {
        self.0.screen.update(|screen| {
            screen.browsed_month = None;
            if let Some(picker) = &mut screen.picker {
                picker.day = day;
            }
        });
    }

    fn confirm_picker(&self) {
        let picker = self.0.screen.with(|screen| screen.picker.clone());
        self.close_picker();
        if let Some(Picker { reference, title, day }) = picker {
            self.move_entry(&reference, &title, day);
        }
    }

    pub(super) fn steer_picker(&self, act: Act) -> bool {
        let Some(day) = self.0.screen.with(|screen| screen.picker.as_ref().map(|picker| picker.day)) else {
            return false;
        };
        match act {
            Act::Left => self.pick(day.saturating_sub(1.day())),
            Act::Right => self.pick(day.saturating_add(1.day())),
            Act::Up => self.pick(day.saturating_sub(1.week())),
            Act::Down => self.pick(day.saturating_add(1.week())),
            Act::First => self.pick(day.first_of_month()),
            Act::Last => self.pick(day.last_of_month()),
            Act::PreviousMonth => self.pick(day.saturating_sub(1.month())),
            Act::NextMonth => self.pick(day.saturating_add(1.month())),
            Act::Today => self.pick(self.today()),
            Act::Tomorrow => self.pick(self.today().saturating_add(1.day())),
            Act::Toggle => self.confirm_picker(),
            Act::Close | Act::Quit | Act::Move => self.close_picker(),
            _ => {}
        }
        true
    }

    fn move_entry(&self, reference: &str, title: &str, day: Date) {
        let is_there = self.0.store.borrow().record("entry", reference).is_some_and(|record| {
            record.fields.get("day").and_then(|planned| planned.as_str()) == Some(&day.to_string())
        });
        let when =
            if day == self.today() { "today".to_owned() } else { day.strftime("%A, %-d %B").to_string() };
        if is_there {
            self.say(&format!("{title} is already planned for {when}"));
        } else if self.commit(vec![Change::set("entry", reference, on_day(day))]).is_some() {
            self.say(&format!("Moved to {when}: {title}. Press u to undo"));
        }
    }
}
