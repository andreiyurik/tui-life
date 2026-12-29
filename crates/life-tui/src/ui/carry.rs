use super::Ui;
use super::tasks::told;
use crate::board::OnBoard;
use crate::canvas::Area;
use crate::choices::{Choice, Pick};
use crate::details::Detail;
use crate::keys::Act;
use crate::lanes::Way;
use crate::pages::tasks::{Columns, columns, is_low};
use crate::screen::{Hit, RowId, Screen};
use crate::tasks::{ARCHIVED, Carried, Carrying, Column, Spot, TaskRow};
use crate::timegrid::Place;
use life_core::arrange::GroupKey;
use life_core::filter::Filter;
use life_core::money::capitalized;
use life_core::project::Stage;
use life_core::views::TasksView;
use opentui::input::Modifiers;
use std::cmp::Ordering;

pub(super) const LINES_A_WHEEL_STEP: i32 = 3;

fn act(label: &str, key: &str, act: Act) -> Choice {
    Choice::new(label, Pick::Act(act)).aside(key)
}

impl Ui {
    pub(super) fn is_over_columns(&self) -> bool {
        self.is_on_tasks() && !self.is_picking()
    }

    pub(super) fn wheel_column(&self, x: i32, y: i32, by: i32) {
        self.0.screen.update(|screen| {
            let page = &screen.tasks;
            match screen.column_at(x, y) {
                Some(Column::Tasks) if page.has_lanes() => page.shelves.wheel((x, y), by as isize),
                Some(Column::Tasks) if screen.place_at(x, y) == Some(Place::ToPlan) => {
                    page.timeline.wheel_waiting(by * LINES_A_WHEEL_STEP);
                }
                Some(column) => page.wheel(column, by * LINES_A_WHEEL_STEP),
                None => {}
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

    pub(super) fn body(&self) -> Area {
        let (width, height) = self.0.app.size();
        let across = self.0.chat.place((i32::from(width), i32::from(height)));
        Screen::inside(Area::new(0, 0, across, i32::from(height))).2
    }

    pub(super) fn columns_beside(&self, column: Column) -> Columns {
        columns(self.body(), column, self.0.screen.with(|screen| screen.tasks.view()))
    }

    pub(super) fn would_slide(&self, id: &RowId) -> bool {
        if !self.is_on_tasks() || !matches!(id, RowId::Entry(_) | RowId::Group(_)) {
            return false;
        }
        let now = self.columns_beside(self.column()).tasks;
        let then = self.columns_beside(Column::Tasks).tasks;
        let is_matrix = self.0.screen.with(|screen| screen.tasks.view() == TasksView::Matrix);
        now != then || is_matrix && then.is_some_and(is_low)
    }

    pub(super) fn click_on_tasks(&self, id: RowId, was_chosen: bool) {
        self.select(Some(id.clone()));
        match id {
            RowId::Detail(Detail::More) => {}
            RowId::Detail(detail) => self.change_detail(&detail),
            RowId::Group(_) if self.0.screen.with(|screen| screen.tasks.has_lanes()) => {}
            RowId::Group(_) | RowId::Folder(_) => self.perform(Act::Fold),
            RowId::List(_) if self.columns_beside(Column::Tasks).lists.is_none() => {
                self.focus_column(Column::Tasks);
            }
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
                screen.message = None;
            }
            let Some(carrying) = &screen.tasks.carrying else { return };
            let spot = match over {
                Some(Hit::Drop(spot)) => {
                    spot_in_lanes(screen, &carrying.what, spot).unwrap_or(Some(spot.clone()))
                }
                Some(Hit::Row(id)) => spot_at(screen, &carrying.what, id),
                Some(Hit::Box(task) | Hit::Fold(task)) => {
                    spot_at(screen, &carrying.what, &RowId::Entry(task.clone()))
                }
                Some(Hit::Rules(key)) => spot_at(screen, &carrying.what, &RowId::Group(key.clone())),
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
        let has_lanes = self.0.screen.with(|screen| screen.tasks.has_lanes());
        let Carrying { what, spot, .. } = carrying;
        let Some(spot) = spot else {
            self.say("Nothing moved");
            return true;
        };
        let first = match &what {
            Carried::Tasks(tasks) => tasks.first().cloned().map(RowId::Entry),
            Carried::Section(section) => Some(RowId::Group(GroupKey::Section(Some(section.clone())))),
            Carried::List(_) | Carried::Filter(_) => None,
        };
        match (what, spot) {
            (Carried::Section(section), Spot::Before(RowId::Group(GroupKey::Section(Some(beside))))) => {
                self.put_section_beside(&section, &beside, false);
            }
            (Carried::Section(section), Spot::After(RowId::Group(GroupKey::Section(Some(beside))))) => {
                self.put_section_beside(&section, &beside, true);
            }
            (Carried::Tasks(tasks), Spot::On(RowId::Group(GroupKey::Finished))) => {
                self.finish_tasks(&tasks);
                return true;
            }
            (Carried::List(list), Spot::On(RowId::Folder(folder))) => self.put_in_folder(&list, &folder),
            (Carried::List(list), Spot::Before(RowId::List(Filter::List(beside)))) => {
                self.commit(self.list_moved(&list, &beside, false));
            }
            (Carried::List(list), Spot::After(RowId::List(Filter::List(beside)))) => {
                self.commit(self.list_moved(&list, &beside, true));
            }
            (Carried::Filter(own), Spot::Before(RowId::List(Filter::Own(beside)))) => {
                self.commit(self.filter_moved(&own, &beside, false));
            }
            (Carried::Filter(own), Spot::After(RowId::List(Filter::Own(beside)))) => {
                self.commit(self.filter_moved(&own, &beside, true));
            }
            (Carried::Tasks(tasks), Spot::On(RowId::List(filter))) => self.drop_on_list(&tasks, &filter),
            (Carried::Tasks(tasks), Spot::On(RowId::Group(key))) => self.join_group(&tasks, &key, None),
            (Carried::Tasks(tasks), Spot::Before(id)) => self.drop_at(&tasks, &id, false),
            (Carried::Tasks(tasks), Spot::After(id)) => self.drop_at(&tasks, &id, true),
            _ => {}
        }
        if has_lanes && self.column() == Column::Tasks {
            self.select(first.filter(|id| self.shows(id)));
        }
        true
    }

    pub(super) fn pick_up_task(&self) {
        let targets = self.targets();
        let Some(first) = targets.first() else {
            self.say("Choose a task first, then w carries it. J and K move a column");
            return;
        };
        let title = match targets.len() {
            1 => self.title_of_entry(first),
            count => format!("{count} tasks"),
        };
        let what = Carried::Tasks(targets);
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.tasks.enter(Column::Tasks);
            screen.tasks.carrying = Some(Carrying { what, title, spot: None, is_by_keys: true });
        });
    }

    pub(super) fn carry_task_with_keys(&self, act: Act) {
        let way = match act {
            Act::Down | Act::MoveDown => Way::Down,
            Act::Up | Act::MoveUp => Way::Up,
            Act::Left | Act::PreviousGroup => Way::Left,
            Act::Right | Act::NextGroup => Way::Right,
            Act::First => Way::First,
            Act::Last => Way::Last,
            Act::Toggle | Act::Open | Act::PickUp => {
                self.put_down();
                return;
            }
            Act::Close | Act::Quit | Act::Undo => {
                self.0.screen.update(|screen| screen.tasks.carrying = None);
                self.say("Nothing moved");
                return;
            }
            _ => return,
        };
        self.0.screen.update(|screen| {
            let page = &mut screen.tasks;
            let Some(Carrying { what: Carried::Tasks(tasks), spot, .. }) = &page.carrying else { return };
            let next = page.carried_to(&screen.data, tasks, spot.as_ref(), way);
            if let Some(next) = next
                && let Some(carrying) = &mut page.carrying
            {
                carrying.spot = next;
            }
            page.follow(Column::Tasks);
        });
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
            Some(Hit::Box(task)) => self.row_of_task(&task),
            Some(Hit::FirstDay(task) | Hit::LastDay(task)) => RowId::Entry(task),
            Some(Hit::AddTo(key) | Hit::Rules(key)) => RowId::Group(key),
            Some(Hit::OnBoard(OnBoard::AskOn(list))) => RowId::Project(list),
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
        let is_on_board = self.is_on_tasks() && self.0.screen.with(|screen| screen.tasks.has_lanes());
        let [earlier, later] =
            if is_on_board { ["Move left", "Move right"] } else { ["Move up", "Move down"] };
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
            RowId::Project(list) if self.is_on_board() => {
                let stage = self.0.screen.with(|screen| screen.stage_of(list));
                let moves = self.0.screen.with(|screen| {
                    [(Act::Tomorrow, ">"), (Act::NoDay, "<"), (Act::Finish, "D")].map(|(act, key)| {
                        screen.move_on_board(act).map(|does| self::act(&capitalized(does), key, act))
                    })
                });
                let mut choices: Vec<Choice> = moves.into_iter().flatten().collect();
                if stage == Some(Stage::Waiting) {
                    choices.push(act("Another day to ask again", "m", Act::Move));
                }
                choices.extend([
                    act("Its tasks", "Enter", Act::Open),
                    act("Look closer", "Space", Act::Toggle),
                    act("Add a step", "a", Act::Add),
                    act("Focus on its next step", "f", Act::Focus),
                    act("Stage, purpose, waiting for", "e", Act::EditAll),
                    act("Rename", "i", Act::Edit),
                    act("Archive or delete", "dd", Act::Drop),
                ]);
                choices
            }
            RowId::BigGoal(goal) => self.menu_of_a_big_goal(goal),
            RowId::Milestone(_) => vec![
                act("Done, or open again", "Space", Act::Toggle),
                act("Change", "i", Act::Edit),
                act("Move up", "K", Act::MoveUp),
                act("Move down", "J", Act::MoveDown),
                act("Drop", "dd", Act::Drop),
            ],
            RowId::Project(_) | RowId::Goal(_) if self.0.screen.with(Screen::is_on_mountains) => vec![
                act("Open", "Enter", Act::Open),
                act("Tie to another big goal", "b", Act::TakeBreak),
                act("Untie", "dd", Act::Drop),
            ],
            RowId::Goal(_) => vec![
                act("Change", "i", Act::Edit),
                act("Tie to a big goal", "b", Act::TakeBreak),
                act("Drop", "dd", Act::Drop),
            ],
            RowId::Session(_) => vec![act("Correct", "i", Act::Edit), act("Drop", "dd", Act::Drop)],
            RowId::List(Filter::List(_)) => vec![
                act("Rename", "i", Act::Edit),
                act("Color", "p", Act::Priority),
                act("Folder", "M", Act::PutInList),
                act("New section", "A", Act::AddSubtask),
                act("Tie to a big goal", "b", Act::TakeBreak),
                act("Links", "gx", Act::OpenLink),
                act("Move up", "K", Act::MoveUp),
                act("Move down", "J", Act::MoveDown),
                act("Archive or delete", "dd", Act::Drop),
            ],
            RowId::List(Filter::Own(_)) => vec![
                act("Change what it asks for", "e", Act::EditAll),
                act("Rename", "i", Act::Edit),
                act("Color", "p", Act::Priority),
                act("Move up", "K", Act::MoveUp),
                act("Move down", "J", Act::MoveDown),
                act("Remove, its tasks stay", "dd", Act::Drop),
            ],
            RowId::List(_) => vec![
                act("Show or hide it", "dd", Act::Drop),
                act("New list", "o", Act::AddList),
                act("New filter", "O", Act::AddFilter),
            ],
            RowId::Folder(name) if name != ARCHIVED => {
                vec![act("Rename", "i", Act::Edit), act("Take the lists out of it", "dd", Act::Drop)]
            }
            RowId::Group(GroupKey::Section(Some(_))) => vec![
                act("Rename", "i", Act::Edit),
                act("New section", "A", Act::AddSubtask),
                act(earlier, "K", Act::MoveUp),
                act(later, "J", Act::MoveDown),
                act("Remove, its tasks stay", "dd", Act::Drop),
            ],
            RowId::Group(GroupKey::Quarter(Some(_))) => {
                vec![act("Change its rule", "S", Act::Arrange), act("Rename", "i", Act::Edit)]
            }
            _ => return,
        };
        let targets = self.targets();
        let title = if targets.len() > 1 { told(&self.entries(&targets)) } else { self.title_of(&id) };
        self.choose(&title, targets, choices, None);
    }
}

fn spot_in_lanes(screen: &Screen, what: &Carried, over: &Spot) -> Option<Option<Spot>> {
    let page = &screen.tasks;
    if !page.has_lanes() {
        return None;
    }
    match (what, over) {
        (
            _,
            Spot::On(RowId::List(_) | RowId::Folder(_) | RowId::Detail(_))
            | Spot::Before(RowId::List(_) | RowId::Detail(_))
            | Spot::After(RowId::List(_) | RowId::Detail(_)),
        ) => None,
        (Carried::Tasks(tasks), over) => Some(page.spot_over(&screen.data, tasks, over)),
        (Carried::Section(own), Spot::On(id) | Spot::Before(id) | Spot::After(id)) => {
            let lanes = page.lanes();
            let place = |wanted: &GroupKey| lanes.iter().position(|lane| lane.key == *wanted);
            let over = page.key_above(id).filter(|key| matches!(key, GroupKey::Section(Some(_))))?;
            let from = place(&GroupKey::Section(Some(own.clone())));
            let id = RowId::Group(over.clone());
            Some(match place(over).cmp(&from) {
                Ordering::Less => Some(Spot::Before(id)),
                Ordering::Equal => None,
                Ordering::Greater => Some(Spot::After(id)),
            })
        }
        (Carried::List(_) | Carried::Filter(_), _) => Some(None),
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
        Hit::Row(id @ RowId::List(Filter::Own(own))) => (Carried::Filter(own.clone()), screen.title_of(id)),
        Hit::Row(RowId::Group(GroupKey::Section(Some(section)))) if page.view() == TasksView::Board => {
            (Carried::Section(section.clone()), section.clone())
        }
        _ => return None,
    };
    Some(Carrying { what, title, spot: None, is_by_keys: false })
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
    if let Some(spot) = spot_in_lanes(screen, what, &Spot::On(over.clone())) {
        return spot;
    }
    match (what, over) {
        (Carried::List(_), RowId::Folder(name)) if name != ARCHIVED => Some(Spot::On(over.clone())),
        (Carried::List(list), RowId::List(Filter::List(_))) => {
            let places: Vec<RowId> = page.lists.iter().filter_map(|row| row.id()).collect();
            beside(&places, &[RowId::List(Filter::List(list.clone()))], over)
        }
        (Carried::Filter(own), RowId::List(Filter::Own(_))) => {
            let places: Vec<RowId> = page.lists.iter().filter_map(|row| row.id()).collect();
            beside(&places, &[RowId::List(Filter::Own(own.clone()))], over)
        }
        (Carried::Tasks(_), RowId::List(filter)) => {
            let takes = !matches!(filter, Filter::All | Filter::NextDays);
            takes.then(|| Spot::On(over.clone()))
        }
        (Carried::Tasks(tasks), RowId::Group(key)) => {
            let entry = screen.entry(tasks.first()?)?;
            key.joining(entry, &screen.data.tasks, screen.data.today.day).map(|_| Spot::On(over.clone()))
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
