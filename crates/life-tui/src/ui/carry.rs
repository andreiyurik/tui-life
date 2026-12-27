use super::Ui;
use super::tasks::told;
use crate::canvas::Area;
use crate::choices::{Choice, Pick};
use crate::details::Detail;
use crate::keys::Act;
use crate::pages::tasks::shows_every_column;
use crate::screen::{Hit, RowId, Screen};
use crate::tasks::{ARCHIVED, Carried, Carrying, Column, Spot, TaskRow};
use life_core::arrange::GroupKey;
use life_core::filter::Filter;
use opentui::input::Modifiers;

const LINES_A_WHEEL_STEP: i32 = 3;

impl Ui {
    pub(super) fn is_over_columns(&self) -> bool {
        self.is_on_tasks() && !self.is_picking()
    }

    pub(super) fn wheel_column(&self, x: i32, y: i32, by: i32) {
        self.0.screen.update(|screen| {
            if let Some(column) = screen.column_at(x, y) {
                screen.tasks.wheel(column, by * LINES_A_WHEEL_STEP);
            }
        });
    }

    pub(super) fn marks_with(&self, modifiers: Modifiers, hit: Option<&Hit>) -> bool {
        let is_range = modifiers.contains(Modifiers::SHIFT);
        let is_marking = is_range || modifiers.contains(Modifiers::CTRL);
        let (Some(Hit::Row(RowId::Entry(task)) | Hit::Box(task)), true) = (hit, is_marking) else {
            return false;
        };
        if self.is_over_columns() {
            self.0.screen.update(|screen| screen.tasks.mark_with_click(task, is_range));
        }
        self.is_over_columns()
    }

    fn shows_every_column(&self) -> bool {
        let (width, height) = self.0.app.size();
        let across = self.0.chat.place((i32::from(width), i32::from(height)));
        shows_every_column(Screen::inside(Area::new(0, 0, across, i32::from(height))).2)
    }

    pub(super) fn would_slide(&self, id: &RowId) -> bool {
        let is_beside_lists = self.is_on_tasks() && self.column() == Column::Lists;
        is_beside_lists && matches!(id, RowId::Entry(_) | RowId::Group(_)) && !self.shows_every_column()
    }

    pub(super) fn click_on_tasks(&self, id: RowId, was_chosen: bool) {
        self.select(Some(id.clone()));
        match id {
            RowId::Detail(Detail::More) => {}
            RowId::Detail(detail) => self.change_detail(&detail),
            RowId::Group(_) | RowId::Folder(_) => self.perform(Act::Fold),
            RowId::List(_) if !self.shows_every_column() => self.focus_column(Column::Tasks),
            RowId::Entry(_) => {
                let has_marks = self
                    .0
                    .screen
                    .with(|screen| !screen.tasks.marked.is_empty() && !screen.tasks.is_marking());
                if has_marks {
                    self.0.screen.update(|screen| screen.tasks.unmark());
                } else if was_chosen {
                    self.focus_column(Column::Details);
                }
            }
            _ => {}
        }
    }

    pub(super) fn finish_clicked(&self, task: String) {
        let marked = self.0.screen.with(|screen| screen.tasks.marked_in_order());
        let targets = if marked.contains(&task) { marked } else { vec![task] };
        self.finish_tasks(&targets);
    }

    pub(super) fn carry(&self, from: &Hit, over: Option<&Hit>) {
        self.0.screen.update(|screen| {
            if screen.tasks.carrying.is_none() {
                screen.tasks.carrying = lifted(screen, from);
            }
            let Some(carrying) = &screen.tasks.carrying else { return };
            let spot = match over {
                Some(Hit::Drop(spot)) => Some(spot.clone()),
                Some(Hit::Row(id)) => spot_at(screen, &carrying.what, id),
                Some(Hit::Box(task) | Hit::Fold(task)) => {
                    spot_at(screen, &carrying.what, &RowId::Entry(task.clone()))
                }
                _ => None,
            };
            if let Some(carrying) = &mut screen.tasks.carrying {
                carrying.spot = spot;
            }
        });
    }

    pub(super) fn put_down(&self) -> bool {
        let Some(carrying) = self.0.screen.with(|screen| screen.tasks.carrying.clone()) else {
            return false;
        };
        self.0.screen.update(|screen| screen.tasks.carrying = None);
        let Carrying { what, spot, .. } = carrying;
        let Some(spot) = spot else {
            self.say("Nothing moved");
            return true;
        };
        match (what, spot) {
            (Carried::List(list), Spot::On(RowId::Folder(folder))) => self.put_in_folder(&list, &folder),
            (Carried::List(list), Spot::Before(RowId::List(Filter::List(beside)))) => {
                self.commit(self.list_moved(&list, &beside, false));
            }
            (Carried::List(list), Spot::After(RowId::List(Filter::List(beside)))) => {
                self.commit(self.list_moved(&list, &beside, true));
            }
            (Carried::Tasks(tasks), Spot::On(RowId::List(filter))) => self.drop_on_list(&tasks, &filter),
            (Carried::Tasks(tasks), Spot::On(RowId::Group(key))) => self.join_group(&tasks, &key, None),
            (Carried::Tasks(tasks), Spot::Before(id)) => self.drop_at(&tasks, &id, false),
            (Carried::Tasks(tasks), Spot::After(id)) => self.drop_at(&tasks, &id, true),
            _ => {}
        }
        true
    }

    fn drop_at(&self, tasks: &[String], beside: &RowId, is_after: bool) {
        if let RowId::Entry(beside) | RowId::Detail(Detail::Subtask(beside)) = beside {
            self.drop_beside(tasks, beside, is_after);
        }
    }

    pub(super) fn open_menu(&self, hit: Option<Hit>) {
        let id = match hit {
            Some(Hit::Row(id)) => id,
            Some(Hit::Thing(id, day)) => {
                self.0.screen.update(|screen| screen.choose_thing(id.clone(), day));
                id
            }
            Some(Hit::Edge(task, day)) => {
                let id = RowId::Entry(task);
                self.0.screen.update(|screen| screen.choose_thing(id.clone(), day));
                id
            }
            Some(Hit::Box(task) | Hit::Fold(task)) if self.is_on_tasks() || self.is_on_calendar() => {
                RowId::Entry(task)
            }
            _ => return,
        };
        if self.is_picking() {
            return;
        }
        let is_marked = self.0.screen.with(|screen| {
            matches!(&id, RowId::Entry(task) if screen.is_on_tasks() && screen.tasks.marked.contains(task))
        });
        if !is_marked && self.selected().as_ref() != Some(&id) {
            self.select(Some(id.clone()));
        }
        let act = |label: &str, key: &str, act: Act| Choice::new(label, Pick::Act(act)).aside(key);
        let choices = match &id {
            RowId::Entry(_) | RowId::Leftover(_) | RowId::Detail(Detail::Title | Detail::Subtask(_)) => vec![
                act("Done", "Space", Act::Toggle),
                act("Today", "t", Act::Today),
                act("Tomorrow", ">", Act::Tomorrow),
                act("Another day", "m", Act::Move),
                act("Another list", "M", Act::PutInList),
                act("Priority", "p", Act::Priority),
                act("Tags", "#", Act::Tag),
                act("Top task", "!", Act::Star),
                act("Focus on it", "f", Act::Focus),
                act("Drop", "dd", Act::Drop),
            ],
            RowId::Session(_) => vec![act("Correct", "i", Act::Edit), act("Drop", "dd", Act::Drop)],
            RowId::List(Filter::List(_)) => vec![
                act("Rename", "i", Act::Edit),
                act("Color", "p", Act::Priority),
                act("Folder", "M", Act::PutInList),
                act("New section", "A", Act::AddSubtask),
                act("Move up", "K", Act::MoveUp),
                act("Move down", "J", Act::MoveDown),
                act("Archive or delete", "dd", Act::Drop),
            ],
            RowId::Folder(name) if name != ARCHIVED => {
                vec![act("Rename", "i", Act::Edit), act("Take the lists out of it", "dd", Act::Drop)]
            }
            RowId::Group(GroupKey::Section(Some(_))) => vec![
                act("Rename", "i", Act::Edit),
                act("New section", "A", Act::AddSubtask),
                act("Move up", "K", Act::MoveUp),
                act("Move down", "J", Act::MoveDown),
                act("Remove, its tasks stay", "dd", Act::Drop),
            ],
            _ => return,
        };
        let targets = self.targets();
        let title = if targets.len() > 1 { told(&self.entries(&targets)) } else { self.title_of(&id) };
        self.choose(&title, targets, choices, None);
    }
}

fn lifted(screen: &Screen, from: &Hit) -> Option<Carrying> {
    let page = &screen.tasks;
    let (what, title) = match from {
        Hit::Row(RowId::Entry(task)) | Hit::Box(task) => {
            let marked = page.marked_in_order();
            let title = screen.entry(task)?.text.clone();
            if marked.len() > 1 && marked.contains(task) {
                let title = format!("{} tasks", marked.len());
                (Carried::Tasks(marked), title)
            } else {
                (Carried::Tasks(vec![task.clone()]), title)
            }
        }
        Hit::Row(id @ RowId::Detail(Detail::Subtask(task))) => {
            (Carried::Tasks(vec![task.clone()]), screen.title_of(id))
        }
        Hit::Row(id @ RowId::List(Filter::List(list))) => (Carried::List(list.clone()), screen.title_of(id)),
        _ => return None,
    };
    Some(Carrying { what, title, spot: None })
}

fn beside(places: &[RowId], carried: &[RowId], over: &RowId) -> Option<Spot> {
    if carried.contains(over) {
        return None;
    }
    let place = |id: &RowId| places.iter().position(|one| one == id);
    let is_below = carried.iter().filter_map(place).min().is_some_and(|from| Some(from) < place(over));
    Some(if is_below { Spot::After(over.clone()) } else { Spot::Before(over.clone()) })
}

fn spot_at(screen: &Screen, what: &Carried, over: &RowId) -> Option<Spot> {
    let page = &screen.tasks;
    match (what, over) {
        (Carried::List(_), RowId::Folder(name)) if name != ARCHIVED => Some(Spot::On(over.clone())),
        (Carried::List(list), RowId::List(Filter::List(_))) => {
            let places: Vec<RowId> = page.lists.iter().filter_map(|row| row.id()).collect();
            beside(&places, &[RowId::List(Filter::List(list.clone()))], over)
        }
        (Carried::Tasks(_), RowId::List(filter)) => {
            let takes = !matches!(filter, Filter::All | Filter::NextDays);
            takes.then(|| Spot::On(over.clone()))
        }
        (Carried::Tasks(tasks), RowId::Group(key)) => {
            let entry = screen.entry(tasks.first()?)?;
            key.joining(entry, screen.data.today.day).map(|_| Spot::On(over.clone()))
        }
        (Carried::Tasks(tasks), RowId::Entry(_)) => {
            let places: Vec<RowId> = page.rows.iter().filter_map(TaskRow::id).collect();
            let carried: Vec<RowId> = tasks.iter().cloned().map(RowId::Entry).collect();
            beside(&places, &carried, over)
        }
        (Carried::Tasks(tasks), RowId::Detail(Detail::Subtask(over_task))) => {
            let [task] = &tasks[..] else { return None };
            let parent = screen.entry(task)?.parent.as_deref().and_then(|parent| screen.entry(parent))?;
            let ids =
                |entry: &life_core::today::Entry| RowId::Detail(Detail::Subtask(entry.reference.clone()));
            let places: Vec<RowId> = parent.subtasks.iter().map(ids).collect();
            let is_beside = parent.subtasks.iter().any(|subtask| subtask.reference == *over_task);
            is_beside.then(|| beside(&places, &[RowId::Detail(Detail::Subtask(task.clone()))], over))?
        }
        _ => None,
    }
}
