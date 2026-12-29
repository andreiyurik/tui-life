use super::window::chip;
use super::{Typing, Ui};
use crate::board::{Carried, OnBoard, Place, Way};
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{Hit, RowId, Screen, counted};
use crate::typing_window::{Tone, Understood};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::capture::{Capture, CaptureKind};
use life_core::project::{
    DAYS_TO_WAIT, OFF, PROJECT, Project, Stage, move_to_stage, put_to_wait, reason_and_day,
    take_off_the_board,
};
use life_core::views::ProjectsView;
use life_core::{Change, fields};

const ROWS_SCROLLED: i32 = 10;
const ROWS_A_WHEEL_STEP: i32 = 3;
const NOT_ON_THE_BOARD: &str = "It is not on the board. > puts it there";
const HOW_TO_WAIT: &str = "Like: their answer fri. Enter saves it, Esc changes nothing";

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Wait {
    list: String,
    title: String,
    made_before: Vec<Change>,
}

impl Wait {
    fn makes_a_project(&self) -> bool {
        !self.made_before.is_empty()
    }
}

fn is_about_the_stage(change: &Change) -> bool {
    matches!(change, Change::Set { kind, .. } if kind == PROJECT)
}

impl Ui {
    pub(super) fn is_on_board(&self) -> bool {
        self.0.screen.with(Screen::is_on_board)
    }

    pub(super) fn show_projects_view(&self, view: ProjectsView) {
        if self.0.screen.with(|screen| screen.data.projects.all.is_empty()) {
            self.say("Make a project first: press a and type project Blog");
            return;
        }
        self.0.screen.update(|screen| screen.turn_projects(view));
        self.remember_views();
        self.follow_files();
    }

    pub(super) fn show_next_projects_view(&self) {
        self.show_projects_view(self.0.screen.with(|screen| screen.tasks.views.projects().next()));
    }

    pub(super) fn show_on_board(&self, list: String) {
        self.go(Page::Projects);
        if !self.is_on_board() {
            self.show_projects_view(ProjectsView::Board);
        }
        self.select(Some(RowId::Project(list)));
    }

    pub(super) fn act_on_board(&self, act: Act) -> bool {
        if self.0.screen.with(|screen| screen.board.carried.is_some()) {
            self.carry_project_by_keys(act);
            return true;
        }
        if self.0.screen.with(|screen| screen.board.is_reading) && self.act_on_brief(act) {
            return true;
        }
        let way = match act {
            Act::Left => Way::Left,
            Act::Right => Way::Right,
            Act::Up => Way::Up,
            Act::Down => Way::Down,
            Act::First => Way::First,
            Act::Last => Way::Last,
            Act::NextPane | Act::PreviousPane => {
                self.go_between_cards_and_lists();
                return true;
            }
            Act::Tomorrow => {
                self.move_card(1);
                return true;
            }
            Act::NoDay => {
                self.move_card(-1);
                return true;
            }
            Act::Finish => {
                self.finish_project();
                return true;
            }
            Act::PickUp => {
                self.pick_up_card();
                return true;
            }
            Act::Toggle => {
                self.read_brief(true);
                return true;
            }
            Act::Open | Act::ShowInList => {
                self.open_tasks_of_card();
                return true;
            }
            Act::Move => {
                self.choose_day_to_ask();
                return true;
            }
            Act::EditAll => {
                self.edit_project();
                return true;
            }
            Act::Fold => {
                self.turn_older();
                return true;
            }
            Act::MoveDown | Act::MoveUp => {
                self.say("J K scroll the page of a project, and Space opens it");
                return true;
            }
            Act::Focus => return self.lacks_a_step_to_focus_on(),
            _ => return false,
        };
        self.select(self.0.screen.with(|screen| screen.step_on_board(way)));
        true
    }

    fn act_on_brief(&self, act: Act) -> bool {
        match act {
            Act::MoveDown => self.scroll_brief(ROWS_SCROLLED),
            Act::MoveUp => self.scroll_brief(-ROWS_SCROLLED),
            Act::Toggle | Act::Close => self.read_brief(false),
            _ => return false,
        }
        true
    }

    fn read_brief(&self, is_reading: bool) {
        if !is_reading {
            self.0.history.borrow_mut().returns();
        }
        self.0.screen.update(|screen| {
            screen.board.is_reading = is_reading;
            screen.board.scrolled.set(0);
        });
    }

    fn scroll_brief(&self, by: i32) {
        self.0.screen.update(|screen| {
            let scrolled = &screen.board.scrolled;
            scrolled.set((scrolled.get() + by).max(0));
        });
    }

    fn go_between_cards_and_lists(&self) {
        let next = self.0.screen.with(|screen| match screen.project()?.state {
            Some(_) => screen.panes_on_board().pop()?.into_iter().next(),
            None => {
                let (cards, _) = screen.cards_in(screen.shown_stage());
                cards.first().map(|card| RowId::Project(card.list.clone()))
            }
        });
        self.select(next);
    }

    fn turn_older(&self) {
        if !self.0.screen.with(Screen::has_older) {
            self.say("z shows older finished projects once there are more of them");
            return;
        }
        self.0.screen.update(|screen| screen.board.shows_older ^= true);
    }

    fn lacks_a_step_to_focus_on(&self) -> bool {
        let without = self.project().filter(|project| project.next_step.is_none());
        if let Some(project) = &without {
            self.say(&format!("{} has no next step yet, a adds one", project.title));
        }
        without.is_some()
    }

    fn open_tasks_of_card(&self) {
        let from = self.standing();
        self.show_tasks_of_project();
        self.remember_where_from(from);
    }

    fn move_card(&self, by: isize) {
        let Some(project) = self.project() else { return };
        match Place::of(project.state).beside(by) {
            Some(place) => self.put_project_at(&project, place),
            None if by > 0 => self.say("This is the last column"),
            None => self.say(NOT_ON_THE_BOARD),
        }
    }

    fn finish_project(&self) {
        let Some(project) = self.project() else { return };
        match project.state {
            None => self.say(NOT_ON_THE_BOARD),
            Some(Stage::Done) => self.say(&format!("{} is finished already", project.title)),
            Some(_) => self.put_project_in(&project, Stage::Done),
        }
    }

    fn put_project_at(&self, project: &Project, place: Place) {
        match place {
            Place::In(stage) => self.put_project_in(project, stage),
            Place::OtherLists => self.take_project_off(project),
        }
    }

    fn take_project_off(&self, project: &Project) {
        let change = take_off_the_board(&self.0.store.borrow(), &project.list);
        if self.commit(vec![change]).is_some() {
            self.select(Some(RowId::Project(project.list.clone())));
            self.say(&format!("Back to Other lists: {}. Press u to undo", project.title));
        }
    }

    fn put_project_in(&self, project: &Project, stage: Stage) {
        if stage == Stage::Waiting {
            self.ask_what_it_waits_for(Wait {
                list: project.list.clone(),
                title: project.title.clone(),
                made_before: Vec::new(),
            });
            return;
        }
        let change = move_to_stage(&self.0.store.borrow(), &project.list, stage);
        if self.commit(vec![change]).is_some() {
            self.select(Some(RowId::Project(project.list.clone())));
            let still_open = match project.open_tasks {
                open if open > 0 && stage == Stage::Done => {
                    let stay = if open == 1 { "stays" } else { "stay" };
                    format!(", {} {stay} open", counted(open, "task"))
                }
                _ => String::new(),
            };
            let (stage, title) = (stage.title(), &project.title);
            self.say(&format!("Moved to {stage}: {title}{still_open}. Press u to undo"));
        }
    }

    fn ask_what_it_waits_for(&self, wait: Wait) {
        self.open_capture(Typing::Waiting(wait), "");
    }

    fn day_to_ask(&self, typed: Option<Date>) -> Date {
        typed.unwrap_or_else(|| self.today().saturating_add(DAYS_TO_WAIT.days()))
    }

    pub(super) fn read_wait(&self, text: &str) -> (Vec<Understood>, String) {
        let (reason, day) = reason_and_day(text, self.today());
        let what = match reason.as_str() {
            "" => chip("◇ what or whom?", Tone::Quiet),
            reason => chip(format!("◆ waits for {reason}"), Tone::Kind),
        };
        let tone = if day.is_some() { Tone::Told } else { Tone::Quiet };
        let asks = self.day_to_ask(day).strftime("ask again on %a %-d %b").to_string();
        (vec![what, chip(asks, tone)], HOW_TO_WAIT.to_owned())
    }

    pub(super) fn told_wait(&self, text: &str) -> String {
        let (reason, day) = reason_and_day(text, self.today());
        if reason.is_empty() {
            return HOW_TO_WAIT.to_owned();
        }
        let day = self.day_to_ask(day).strftime("%a %-d %b");
        format!("waits for {reason}, ask again on {day}. Enter saves it, Esc changes nothing")
    }

    pub(super) fn lacks_a_reason(&self, text: &str) -> bool {
        matches!(&*self.0.typing.borrow(), Typing::Waiting(_))
            && reason_and_day(text, self.today()).0.is_empty()
    }

    pub(super) fn save_wait(&self, wait: Wait, text: &str) {
        let (reason, day) = reason_and_day(text, self.today());
        let day = self.day_to_ask(day);
        let mut changes = wait.made_before;
        changes.push(put_to_wait(&wait.list, &reason, day));
        if self.commit(changes).is_some() {
            self.select(Some(RowId::Project(wait.list)));
            let day = day.strftime("%a %-d %b");
            self.say(&format!("{} waits for {reason}, ask again on {day}. Press u to undo", wait.title));
        }
    }

    pub(super) fn leave_wait(&self, wait: &Wait) {
        if wait.makes_a_project() {
            self.say(&format!("{} is not added", wait.title));
        }
    }

    pub(super) fn add_project_in(&self, stage: Stage, understood: Option<Capture>, text: &str) {
        let Some(capture) = understood.filter(|capture| capture.kind == CaptureKind::Project) else {
            self.0.is_unsaved.set(true);
            self.complain("Not saved. Type project and its name, like project Website");
            return;
        };
        let list = capture.changes.iter().find_map(|change| match change {
            Change::Set { kind, reference, .. } if kind == "list" => reference.clone(),
            _ => None,
        });
        let Some(list) = list.filter(|_| stage == Stage::Waiting) else {
            self.add(Some(capture), text);
            return;
        };
        let title = capture.summary.split(", files in ").next().unwrap_or_default().to_owned();
        let made_before = capture.changes.into_iter().filter(|change| !is_about_the_stage(change)).collect();
        self.ask_what_it_waits_for(Wait { list, title, made_before });
    }

    pub(super) fn do_on_board(&self, what: OnBoard) {
        match what {
            OnBoard::Turn(view) => {
                if self.0.screen.with(|screen| screen.tasks.views.projects()) != view {
                    self.show_projects_view(view);
                }
            }
            OnBoard::New(stage) => self.open_capture(Typing::ProjectIn(stage), "project "),
            OnBoard::Name(stage) => {
                let first = self.0.screen.with(|screen| {
                    screen.cards_in(stage).0.first().map(|card| RowId::Project(card.list.clone()))
                });
                if first.is_none() {
                    self.say(&format!("Nothing is in {} yet", stage.title()));
                }
                self.select(first);
            }
            OnBoard::AskOn(list) => {
                self.select(Some(RowId::Project(list)));
                self.choose_day_to_ask();
            }
            OnBoard::Older => self.turn_older(),
            OnBoard::Column(_) | OnBoard::Others | OnBoard::Brief => {}
        }
    }

    fn choose_day_to_ask(&self) {
        let Some(project) = self.project() else { return };
        if project.state == Some(Stage::Waiting) {
            self.show_picker_for_a_project(&project);
        } else {
            self.say("Only a waiting project has a day to ask again. > moves it to the next stage");
        }
    }

    pub(super) fn ask_again_on(&self, list: &str, day: Date) {
        let title = self.title_of(&RowId::Project(list.to_owned()));
        let reason = self.0.screen.with(|screen| screen.data.projects.get(list)?.waiting_for.clone());
        let change = match reason {
            Some(reason) => put_to_wait(list, &reason, day),
            None => Change::set(PROJECT, list, fields! { "ask_on": day }),
        };
        if self.commit(vec![change]).is_some() {
            let day = day.strftime("%a %-d %b");
            self.say(&format!("{title}: ask again on {day}. Press u to undo"));
        }
    }

    fn edit_project(&self) {
        let Some(project) = self.project() else { return };
        let known = self.0.store.borrow().record(PROJECT, &project.list).map(|record| record.fields.clone());
        let mut shown = known.unwrap_or_default();
        shown.insert("list".to_owned(), project.list.as_str().into());
        shown.insert("state".to_owned(), project.state.map_or(OFF, Stage::name).into());
        if project.state != Some(Stage::Waiting) {
            shown.retain(|name, _| !["waiting_for", "ask_on"].contains(&name.as_str()));
        }
        self.open_form_with(PROJECT, Some(project.list), Some(shown));
    }

    pub(super) fn with_its_stage(&self, mut changes: Vec<Change>) -> Vec<Change> {
        if let Some(Change::Set { kind, reference: Some(list), fields }) = changes.last_mut()
            && kind == PROJECT
            && self.0.store.borrow().record(PROJECT, list).is_none()
        {
            fields.entry("list").or_insert_with(|| list.clone().into());
            let stage = self.0.screen.with(|screen| screen.stage_of(list));
            fields.entry("state").or_insert_with(|| stage.map_or(OFF, Stage::name).into());
        }
        changes
    }

    fn pick_up_card(&self) {
        let Some(project) = self.project() else { return };
        self.0.screen.update(|screen| {
            screen.message = None;
            screen.board.is_reading = false;
            screen.board.carried = Some(Carried {
                list: project.list,
                title: project.title,
                over: Some(Place::of(project.state)),
                is_by_keys: true,
            });
        });
    }

    fn carry_project_by_keys(&self, act: Act) {
        let by = match act {
            Act::Left | Act::NoDay => -1,
            Act::Right | Act::Tomorrow => 1,
            Act::Toggle | Act::Open | Act::PickUp => {
                self.put_down_project();
                return;
            }
            Act::Close | Act::Quit | Act::Undo => {
                self.0.screen.update(|screen| screen.board.carried = None);
                self.say("Nothing moved");
                return;
            }
            _ => return,
        };
        self.0.screen.update(|screen| {
            if let Some(carried) = &mut screen.board.carried {
                carried.over = carried.over.and_then(|over| over.beside(by)).or(carried.over);
            }
        });
    }

    pub(super) fn carry_project(&self, from: &Hit, over: Option<&Hit>) {
        self.0.screen.update(|screen| {
            let place = match over {
                Some(Hit::OnBoard(OnBoard::Column(stage) | OnBoard::Name(stage) | OnBoard::New(stage))) => {
                    Some(Place::In(*stage))
                }
                Some(Hit::OnBoard(OnBoard::AskOn(list)) | Hit::Row(RowId::Project(list))) => {
                    Some(Place::of(screen.stage_of(list)))
                }
                Some(Hit::OnBoard(OnBoard::Others)) => Some(Place::OtherLists),
                Some(Hit::OnBoard(OnBoard::Older)) => Some(Place::In(Stage::Done)),
                _ => None,
            };
            if screen.board.carried.is_none() {
                let (Hit::Row(RowId::Project(list)) | Hit::OnBoard(OnBoard::AskOn(list))) = from else {
                    return;
                };
                let title = screen.title_of(&RowId::Project(list.clone()));
                screen.message = None;
                screen.board.carried =
                    Some(Carried { list: list.clone(), title, over: None, is_by_keys: false });
            }
            if let Some(carried) = &mut screen.board.carried {
                carried.over = place;
            }
        });
    }

    pub(super) fn put_down_project(&self) -> bool {
        let Some(carried) = self.0.screen.update(|screen| screen.board.carried.take()) else { return false };
        let project = self.0.screen.with(|screen| screen.data.projects.get(&carried.list).cloned());
        match (project, carried.over) {
            (Some(project), Some(over)) if Place::of(project.state) != over => {
                self.put_project_at(&project, over);
            }
            _ => self.say("Nothing moved"),
        }
        true
    }

    pub(super) fn wheel_on_board(&self, x: i32, y: i32, by: i32) {
        self.0.screen.update(|screen| {
            if screen.board.is_reading {
                let scrolled = &screen.board.scrolled;
                scrolled.set((scrolled.get() + by * ROWS_A_WHEEL_STEP).max(0));
            } else {
                screen.board.shelves.wheel((x, y), by as isize);
            }
        });
    }
}
