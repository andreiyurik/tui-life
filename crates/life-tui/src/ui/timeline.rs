use super::calendar::{Nudge, nudged_by_days};
use super::pointer::Press;
use super::{Typing, Ui};
use crate::calendar::{Draft, Way};
use crate::keys::Act;
use crate::screen::{Hit, RowId, Screen, counted};
use crate::tasks::{Column, TaskRow};
use crate::timegrid::{Grip, Place, later};
use jiff::civil::Date;
use life_core::Change;
use life_core::action::{self, When};
use life_core::arrange::{GroupKey, Span};
use life_core::timeline::Scale;
use life_core::today::Entry;

const ONLY_WITH_A_DAY: &str = "It has no day yet. Press Enter to put it on the chosen day";

impl Ui {
    pub(super) fn act_on_timeline(&self, act: Act) -> bool {
        let column = self.column();
        let selected = self.selected();
        let is_on_days = selected == Some(RowId::Calendar);
        let is_among_waiting = self.0.screen.with(|screen| screen.tasks.is_among_waiting());
        let step = if act == Act::Right { 1 } else { -1 };
        match act {
            Act::Left | Act::Right if is_on_days => self.move_the_empty_days(Nudge::Start(step)),
            Act::Left if is_among_waiting && column == Column::Tasks => self.leave_the_waiting(),
            Act::MoveDown => self.nudge_days(Nudge::Start(1)),
            Act::MoveUp => self.nudge_days(Nudge::Start(-1)),
            Act::Longer => self.nudge_days(Nudge::Length(1)),
            Act::Shorter => self.nudge_days(Nudge::Length(-1)),
            Act::PreviousPeriod => self.turn_days(-1),
            Act::NextPeriod => self.turn_days(1),
            Act::Closer => self.step_scale(-1),
            Act::Farther => self.step_scale(1),
            Act::PickUp => self.pick_up_on_timeline(),
            Act::NoDay => {
                if let Some(reference) = self.entry_reference() {
                    self.take_its_day(&reference);
                }
            }
            Act::Today if is_on_days => self.go_on_timeline(self.today()),
            Act::Open | Act::Toggle if is_on_days => self.open_capture(Typing::New, ""),
            Act::Open if is_among_waiting && column == Column::Tasks => self.plan_the_chosen_one(),
            _ => return false,
        }
        true
    }

    fn move_the_empty_days(&self, nudge: Nudge) {
        self.0.screen.update(|screen| {
            let timeline = &mut screen.tasks.timeline;
            if let Ok(when) = nudged_by_days(timeline.when(), nudge, false) {
                timeline.stand_on(when.day, when.last_day.unwrap_or(when.day));
                timeline.look_at(when);
            }
        });
    }

    pub(super) fn turn_days(&self, by: i64) {
        self.0.screen.update(|screen| screen.tasks.timeline.step_period(by));
    }

    fn leave_the_waiting(&self) {
        self.0.screen.update(|screen| {
            let page = &screen.tasks;
            let first = page.rows[..page.waiting_from()].iter().find_map(TaskRow::task);
            let id = first.map_or(RowId::Calendar, |task| RowId::Entry(task.to_owned()));
            screen.select(id);
        });
    }

    pub(super) fn go_on_timeline(&self, day: Date) {
        self.jump();
        self.0.screen.update(|screen| {
            screen.tasks.timeline.go_to(day);
            screen.select(RowId::Calendar);
        });
    }

    fn step_scale(&self, by: isize) {
        let now = self.0.screen.with(|screen| screen.tasks.views.timeline().scale);
        match now.stepped(by) {
            Some(scale) => self.show_scale(scale),
            None => self.say(if by > 0 { "Months are the farthest" } else { "Days are the closest" }),
        }
    }

    pub(super) fn show_scale(&self, scale: Scale) {
        self.0.screen.update(|screen| {
            screen.tasks.timeline.rescale(scale);
            screen.tasks.views.timeline_mut().scale = scale;
        });
        self.remember_views();
    }

    pub(super) fn turn_waiting(&self) {
        self.settle_nudges();
        self.0.screen.update(|screen| {
            let page = &mut screen.tasks;
            let is_shown = page.views.timeline().shows_to_plan;
            let is_in_sight = page.waiting_fits() || page.is_among_waiting();
            let shows = !(is_shown && is_in_sight);
            page.views.timeline_mut().shows_to_plan = shows;
            page.arrange(&screen.data);
            page.enter(Column::Tasks);
            if shows {
                let first = page.rows.get(page.waiting_from() + 1).and_then(TaskRow::id);
                let id = first.unwrap_or(RowId::Group(GroupKey::Span(Span::Someday)));
                page.choose_task(id);
            }
            screen.choose_a_detail();
        });
        self.remember_views();
    }

    fn nudge_days(&self, nudge: Nudge) {
        let selected = self.selected();
        if selected == Some(RowId::Calendar) {
            self.move_the_empty_days(nudge);
            return;
        }
        let targets = self.targets();
        if targets.len() > 1 {
            self.nudge_several(&targets, nudge);
            return;
        }
        let shown = self.0.screen.with(|screen| screen.shown_task().map(str::to_owned));
        let Some(entry) = shown.and_then(|task| self.entry_now(&task)) else {
            self.say("Choose a task or a day first");
            return;
        };
        let Some(own) = When::of(&entry) else {
            self.say(ONLY_WITH_A_DAY);
            return;
        };
        let draft = self.draft().unwrap_or_else(|| Draft::of(&entry, own.day, Way::Nudged));
        match nudged_by_days(draft.when, nudge, draft.repeats) {
            Ok(when) => {
                self.0.screen.update(|screen| {
                    screen.message = None;
                    screen.draft = Some(draft);
                });
                self.redraft(Way::Nudged, when);
                self.settle_after_a_pause();
            }
            Err(why) => self.say(why),
        }
    }

    fn nudge_several(&self, targets: &[String], nudge: Nudge) {
        let today = self.today();
        let moved = |entry: &Entry| -> Vec<Change> {
            let own = When::of(entry);
            let when = own.and_then(|own| nudged_by_days(own, nudge, entry.is_repeating()).ok());
            when.map(|when| action::put_this_one(entry, when, today)).unwrap_or_default()
        };
        let entries = self.entries(targets);
        let changes: Vec<Change> = entries.iter().flat_map(moved).collect();
        if changes.is_empty() {
            self.say("Nothing moved");
        } else if self.commit(changes).is_some() {
            let how = match nudge {
                Nudge::Start(1..) => "a day later",
                Nudge::Start(_) => "a day earlier",
                Nudge::Length(1..) => "a day longer",
                Nudge::Length(_) => "a day shorter",
            };
            self.say(&format!("{} {how}. Press u to undo", counted(entries.len(), "task")));
        }
    }

    fn pick_up_on_timeline(&self) {
        if self.targets().len() > 1 {
            self.say("w carries one task. J K + - change all that are marked");
            return;
        }
        self.pick_up();
    }

    pub(super) fn start_placing_on_timeline(&self, entry: &Entry) {
        self.0.screen.update(|screen| {
            let page = &mut screen.tasks;
            let draft = Draft::of(entry, page.timeline.day, Way::Placing);
            page.timeline.pointed_row.set(None);
            let when = draft.when;
            if entry.day.is_none() && !page.waiting_fits() {
                page.choose_task(RowId::Calendar);
            }
            page.enter(Column::Tasks);
            screen.message = None;
            screen.draft = Some(draft);
            screen.follow_draft(when);
        });
    }

    fn plan_the_chosen_one(&self) {
        let Some(entry) = self.entry_reference().and_then(|reference| self.entry_now(&reference)) else {
            return;
        };
        let is_beside = self.0.screen.with(|screen| screen.tasks.waiting_fits());
        self.start_placing(&entry);
        if is_beside {
            let when = self.0.screen.with(|screen| screen.tasks.timeline.when());
            let when = When { minutes: entry.minutes, ..when };
            self.redraft(Way::Placing, when);
            self.settle();
        }
    }

    pub(super) fn follow_on_timeline(
        &self,
        moved: &str,
        references: &[String],
        next: Option<RowId>,
        when: When,
    ) {
        self.0.screen.update(|screen| {
            screen.tasks.timeline.look_at(when);
            let own = RowId::Entry(moved.to_owned());
            let new = references.iter().map(|new| RowId::Entry(new.clone()));
            let found = next.into_iter().chain([own]).chain(new).find(|id| screen.tasks.shows(id));
            if let Some(id) = found.filter(|_| !screen.is_in_details()) {
                screen.select(id);
            }
        });
    }

    pub(super) fn add_on_days(&self, when: When) {
        self.0.screen.update(|screen| {
            let timeline = &mut screen.tasks.timeline;
            let row = timeline.pointed_row.get();
            timeline.stand_on(when.day, when.last_day.unwrap_or(when.day));
            timeline.pointed_row.set(row);
            screen.select(RowId::Calendar);
        });
        self.open_capture(Typing::New, "");
    }

    pub(super) fn press_on_timeline(&self, hit: &Hit, y: i32) -> bool {
        self.settle_nudges();
        let Hit::Place(Place::Day(day)) = hit else { return false };
        self.0.screen.update(|screen| {
            let page = &mut screen.tasks;
            let was_chosen = page.is_on_days() && page.timeline.day == *day && page.timeline.length() == 1;
            page.timeline.stand_on(*day, *day);
            page.timeline.pointed_row.set(Some(y));
            screen.select(RowId::Calendar);
            was_chosen
        })
    }

    pub(super) fn drag_on_timeline(&self, press: &Press, x: i32, y: i32, hit: Option<&Hit>) {
        if (press.x, press.y) == (x, y) {
            return;
        }
        let is_over_lists = matches!(
            self.0.screen.with(|screen| screen.column_at(x, y)),
            Some(Column::Lists | Column::Details)
        );
        let is_a_task = matches!(press.hit, Hit::Row(RowId::Entry(_)) | Hit::Box(_));
        if is_over_lists && is_a_task || matches!(press.hit, Hit::Row(RowId::List(_) | RowId::Detail(_))) {
            self.0.screen.update(|screen| screen.draft = None);
            self.carry(&press.hit, hit);
            return;
        }
        self.0.screen.update(|screen| {
            screen.tasks.carrying = None;
            if !matches!(press.hit, Hit::Place(_)) {
                screen.tasks.timeline.pointed_row.set(Some(y));
            }
            if screen.draft.is_none() {
                screen.draft = lifted(screen, press);
                screen.message = None;
            }
            let over = screen.place_at(x, y);
            if let Some(draft) = &mut screen.draft
                && let Way::Held(grip) = draft.way
            {
                draft.over = over;
                draft.when = over.map_or(draft.before, |over| grip.dragged(draft.before, over));
            }
        });
        self.turn_at_the_edge(press.x, x);
    }

    fn turn_at_the_edge(&self, from: i32, x: i32) {
        let by = self.0.screen.with(|screen| {
            let area = screen.tasks.timeline.area.get();
            let is_held = screen.draft.as_ref().is_some_and(Draft::is_held);
            match () {
                () if !is_held || !(area.x - 3..area.right() + 3).contains(&x) => 0,
                () if x <= area.x => -1,
                () if x >= area.right() - 1 && from < area.right() => 1,
                () => 0,
            }
        });
        if by != 0 && !self.is_soon_after_a_wheel() {
            self.0.screen.update(|screen| {
                let timeline = &screen.tasks.timeline;
                timeline.start_at(later(timeline.window().first, by));
            });
        }
    }
}

fn lifted(screen: &Screen, press: &Press) -> Option<Draft> {
    let (reference, grip) = match &press.hit {
        Hit::Row(RowId::Entry(task)) | Hit::Box(task) => (task, None),
        Hit::FirstDay(task) => (task, Some(Grip::FirstDay)),
        Hit::LastDay(task) => (task, Some(Grip::LastDay)),
        Hit::Place(Place::Day(day)) => return Some(Draft::on_days(*day)),
        _ => return None,
    };
    let entry = screen.entry(reference)?;
    let when = When::of(entry);
    let grip = grip.unwrap_or_else(|| Grip::by_day(press.place, when));
    Some(Draft::of(entry, screen.tasks.timeline.day, Way::Held(grip)))
}
