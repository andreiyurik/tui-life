use super::{Typing, Ui};
use crate::calendar::{LEAST_DAYS_WIDTH, WAITING_WIDTH};
use crate::keys::Act;
use crate::lanes::{Way, takes_new};
use crate::screen::{Hit, RowId};
use crate::tasks::Column;
use life_core::arrange::GroupKey;
use life_core::filter::Filter;
use life_core::views::TasksView;

impl Ui {
    fn tasks_view(&self) -> TasksView {
        self.0.screen.with(|screen| screen.tasks.view())
    }

    pub(super) fn show_next_tasks_view(&self) {
        self.show_tasks_view(self.tasks_view().next());
    }

    pub(super) fn show_tasks_view(&self, view: TasksView) {
        if self.0.screen.with(|screen| screen.tasks.which == Filter::Done) {
            self.say("Finished tasks are always shown as a list");
            return;
        }
        self.settle_nudges();
        let room = crate::pages::tasks::columns(self.body(), Column::Tasks, view).tasks;
        let has_room_to_plan = room.is_some_and(|room| room.width >= LEAST_DAYS_WIDTH + WAITING_WIDTH);
        self.0.screen.update(|screen| {
            screen.draft = None;
            screen.tasks.carrying = None;
            screen.tasks.turn_to(view, has_room_to_plan, &screen.data);
            screen.choose_a_detail();
        });
        self.remember_views();
    }

    pub(super) fn act_on_view(&self, act: Act) -> bool {
        if act == Act::NextView {
            self.show_next_tasks_view();
            return true;
        }
        let (view, column) = (self.tasks_view(), self.column());
        match (view, column) {
            (TasksView::Timeline, _) if act == Act::ToPlan => self.turn_waiting(),
            (_, Column::Lists) => return false,
            (TasksView::Timeline, _) => return self.act_on_timeline(act),
            _ if act == Act::PickUp => self.pick_up_task(),
            (TasksView::Board | TasksView::Matrix, Column::Tasks) => return self.act_on_lanes(act),
            _ => return false,
        }
        true
    }

    fn act_on_lanes(&self, act: Act) -> bool {
        let view = self.tasks_view();
        let selected = self.selected();
        let title = if let Some(RowId::Group(key)) = &selected { Some(key) } else { None };
        let go = |way: Way| self.0.screen.update(|screen| screen.tasks.step_among_lanes(way));
        match act {
            Act::Down => _ = go(Way::Down),
            Act::Up => _ = go(Way::Up),
            Act::First => _ = go(Way::First),
            Act::Last => _ = go(Way::Last),
            Act::Right => _ = go(Way::Right),
            Act::Left => {
                if !go(Way::Left) {
                    self.focus_column(Column::Lists);
                }
            }
            Act::Open | Act::Toggle if title.is_some_and(takes_new) => self.open_capture(Typing::New, ""),
            Act::Open | Act::Toggle if title.is_some() => self.say("New tasks do not start here"),
            Act::EditAll if matches!(title, Some(GroupKey::Quarter(_))) => self.choose_rule(),
            Act::Arrange if view == TasksView::Matrix => self.choose_rule(),
            Act::AddSubtask if title.is_some() && view == TasksView::Matrix => {
                self.say("The matrix has four fields. S changes a rule");
            }
            Act::Fold | Act::FoldAll => self.turn_what_is_hidden(),
            Act::Drop if title.is_some_and(|key| !matches!(key, GroupKey::Section(Some(_)))) => {
                self.say(match view {
                    TasksView::Matrix => "A field stays. S changes its rule",
                    _ => "Only a section can be removed. S groups in another way",
                });
            }
            _ => return false,
        }
        true
    }

    pub(super) fn turn_what_is_hidden(&self) {
        let is_there = self.0.screen.update(|screen| {
            let page = &mut screen.tasks;
            let key = match page.view() {
                TasksView::Matrix => GroupKey::Quarter(None),
                _ => GroupKey::Finished,
            };
            let which = page.which.clone();
            let is_folded = page.views.is_group_folded(&which, &key);
            let is_there = page.hidden.is_some() || !is_folded;
            page.views.fold_group(&which, &key, !(is_folded && is_there));
            page.arrange(&screen.data);
            if is_folded && is_there {
                page.select(RowId::Group(key), &screen.data);
            }
            page.follow(Column::Tasks);
            is_there
        });
        if !is_there {
            self.say(match self.tasks_view() {
                TasksView::Matrix => "Every task is in a field",
                _ => "Nothing is finished here yet",
            });
        }
        self.remember_views();
    }

    pub(super) fn add_to(&self, key: GroupKey) {
        self.select(Some(RowId::Group(key)));
        self.open_capture(Typing::New, "");
    }

    pub(super) fn turn_side(&self, by: isize) {
        self.0.screen.update(|screen| {
            let lanes = screen.tasks.lanes().len();
            screen.tasks.shelves.turn(by, lanes);
        });
    }

    pub(super) fn scroll_while_carrying(&self, x: i32, y: i32, hit: Option<&Hit>) {
        let side = match hit {
            Some(Hit::Side(by)) => Some(*by),
            _ => None,
        };
        let by = self.0.screen.with(|screen| screen.tasks.shelves.edge_at(x, y));
        if side.is_none() && by.is_none() || self.is_soon_after_a_wheel() {
            return;
        }
        if let Some(by) = side {
            self.turn_side(by);
        } else if let Some(by) = by {
            self.0.screen.update(|screen| screen.tasks.shelves.wheel((x, y), by));
        }
    }
}
