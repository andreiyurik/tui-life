use crate::canvas::Area;
use crate::keys::Act;
use crate::lanes::Shelves;
use crate::screen::{RowId, Screen};
use jiff::civil::Date;
use life_core::need::NeedType;
use life_core::project::{MOST_ACTIVE, Project, Stage};
use life_core::series::days_between;
use life_core::today::Entry;
use life_core::views::ProjectsView;
use std::cell::Cell;

const LEAST_COLUMN: i32 = 26;
const MOST_COLUMN: i32 = 46;
const GAP: i32 = 4;
const ROWS_OVER_CARDS: i32 = 2;
const DONE_AT_FIRST: usize = 5;
const NEEDS_A_YEAR_AFTER_DAYS: i64 = 300;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Left,
    Right,
    Up,
    Down,
    First,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    OtherLists,
    In(Stage),
}

impl Place {
    pub fn of(stage: Option<Stage>) -> Self {
        stage.map_or(Self::OtherLists, Self::In)
    }

    pub fn beside(self, by: isize) -> Option<Self> {
        match self {
            Self::OtherLists => (by > 0).then_some(Self::In(Stage::Idea)),
            Self::In(Stage::Idea) if by < 0 => Some(Self::OtherLists),
            Self::In(stage) => stage.beside(by).map(Self::In),
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::OtherLists => "Other lists",
            Self::In(stage) => stage.title(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnBoard {
    Turn(ProjectsView),
    Column(Stage),
    Name(Stage),
    New(Stage),
    AskOn(String),
    Others,
    Older,
    Brief,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carried {
    pub list: String,
    pub title: String,
    pub over: Option<Place>,
    pub is_by_keys: bool,
}

#[derive(Default)]
pub struct BoardPage {
    pub shelves: Shelves<Stage>,
    pub carried: Option<Carried>,
    pub is_reading: bool,
    pub scrolled: Cell<i32>,
    pub shows_older: bool,
    last: Option<Stage>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    pub stage: Stage,
    pub title: Area,
    pub cards: Area,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Board {
    pub header: Area,
    pub is_wide: bool,
    pub columns: Vec<Column>,
    pub others: Option<Area>,
}

impl Column {
    pub fn whole(&self) -> Area {
        let top = self.title.y.min(self.cards.y);
        Area::new(self.cards.x, top, self.cards.width, self.cards.bottom() - top)
    }
}

impl Board {
    pub fn of(body: Area, screen: &Screen) -> Self {
        let stages = Stage::ALL.len() as i32;
        let has_others = !screen.data.projects.in_stage(None).is_empty();
        let end = body.bottom() - if has_others { 2 } else { 0 };
        let header = Area { height: 1, ..body };
        let is_wide = body.width >= stages * LEAST_COLUMN + (stages - 1) * GAP;
        let top = body.y + 2;
        let columns = if is_wide {
            let width = ((body.width + GAP) / stages - GAP).min(MOST_COLUMN);
            let place = |(at, stage): (usize, Stage)| {
                let x = body.x + at as i32 * (width + GAP);
                let cards = Area::new(x, top + ROWS_OVER_CARDS, width, end - top - ROWS_OVER_CARDS);
                Column { stage, title: Area::new(x, top, width, 1), cards }
            };
            Stage::ALL.into_iter().enumerate().map(place).collect()
        } else {
            let top = top + i32::from(screen.too_many_active().is_some());
            let cards = Area::new(body.x, top, body.width, end - top);
            vec![Column { stage: screen.shown_stage(), title: header, cards }]
        };
        let others = has_others.then(|| Area::new(body.x, body.bottom() - 1, body.width, 1));
        Self { header, is_wide, columns, others }
    }
}

fn row_of(project: &Project) -> RowId {
    RowId::Project(project.list.clone())
}

pub fn date_told(day: Date, today: Date) -> String {
    match days_between(today, day) {
        0 => "Today".to_owned(),
        1 => "Tomorrow".to_owned(),
        ..0 => format!("late, {}", day.strftime("%-d %b")),
        far if far > NEEDS_A_YEAR_AFTER_DAYS => day.strftime("%-d %b %Y").to_string(),
        _ => day.strftime("%a %-d %b").to_string(),
    }
}

impl Screen {
    pub fn is_on_board(&self) -> bool {
        self.is_on_projects()
            && self.tasks.views.projects() == ProjectsView::Board
            && !self.data.projects.all.is_empty()
    }

    pub fn turn_projects(&mut self, view: ProjectsView) {
        self.tasks.views.show_projects(view);
        self.board.carried = None;
        self.board.is_reading = false;
        self.projects.look_closer(false);
        let chosen = self.project().map(row_of);
        let chosen = chosen.filter(|_| self.is_on_projects());
        self.choose_something();
        if let Some(chosen) = chosen.filter(|chosen| self.rows().contains(chosen)) {
            self.choose_row(chosen);
        }
    }

    pub fn stage_of(&self, list: &str) -> Option<Stage> {
        self.data.projects.get(list)?.state
    }

    pub fn learn_shown_stage(&mut self, list: &str) {
        self.board.shelves.follow();
        self.board.scrolled.set(0);
        self.board.last = self.stage_of(list).or(self.board.last);
    }

    pub fn has_cards(&self) -> bool {
        self.data.projects.all.iter().any(|project| project.state.is_some())
    }

    pub fn shown_stage(&self) -> Stage {
        let has_cards = |stage: &Stage| self.data.projects.all.iter().any(|one| one.state == Some(*stage));
        let own = self.project().and_then(|project| project.state);
        own.or(self.board.last.filter(has_cards))
            .or_else(|| [Stage::Active].into_iter().chain(Stage::ALL).find(has_cards))
            .unwrap_or(Stage::Active)
    }

    pub fn cards_in(&self, stage: Stage) -> (Vec<&Project>, usize) {
        let mut cards = self.data.projects.in_stage(Some(stage));
        if stage != Stage::Done || self.board.shows_older {
            return (cards, 0);
        }
        let chosen = self.project().and_then(|chosen| cards.iter().position(|card| card.list == chosen.list));
        let shown = DONE_AT_FIRST.max(chosen.map_or(0, |at| at + 1)).min(cards.len());
        let older = cards.len() - shown;
        cards.truncate(shown);
        (cards, older)
    }

    pub fn has_older(&self) -> bool {
        self.data.projects.in_stage(Some(Stage::Done)).len() > DONE_AT_FIRST
    }

    pub fn panes_on_board(&self) -> Vec<Vec<RowId>> {
        let cards = Stage::ALL.into_iter().flat_map(|stage| self.cards_in(stage).0).map(row_of);
        vec![cards.collect(), self.data.projects.in_stage(None).into_iter().map(row_of).collect()]
    }

    pub fn first_on_board(&self) -> Option<RowId> {
        let first = |stage| self.data.projects.in_stage(stage).first().copied().map(row_of);
        let stages = [Stage::Active].into_iter().chain(Stage::ALL).map(Some);
        stages.chain([None]).find_map(first)
    }

    pub fn step_on_board(&self, way: Way) -> Option<RowId> {
        let own = self.project()?;
        let others = self.data.projects.in_stage(None);
        let Some(stage) = own.state else {
            let at = others.iter().position(|other| other.list == own.list)?;
            return match way {
                Way::Left => others.get(at.checked_sub(1)?).copied().map(row_of),
                Way::Right => others.get(at + 1).copied().map(row_of),
                Way::First => others.first().copied().map(row_of),
                Way::Last => others.last().copied().map(row_of),
                Way::Up => self.cards_in(self.shown_stage()).0.last().copied().map(row_of),
                Way::Down => None,
            };
        };
        let (cards, _) = self.cards_in(stage);
        let at = cards.iter().position(|card| card.list == own.list)?;
        let beside = |by: isize| {
            let mut next = stage;
            while let Some(found) = next.beside(by) {
                let (cards, _) = self.cards_in(found);
                if let Some(last) = cards.len().checked_sub(1) {
                    return Some(row_of(cards[at.min(last)]));
                }
                next = found;
            }
            None
        };
        match way {
            Way::Left => beside(-1),
            Way::Right => beside(1),
            Way::Up => cards.get(at.checked_sub(1)?).copied().map(row_of),
            Way::Down => cards.get(at + 1).or(others.first()).copied().map(row_of),
            Way::First => cards.first().copied().map(row_of),
            Way::Last => cards.last().copied().map(row_of),
        }
    }

    pub fn near_on_board(&self, place: Option<usize>) -> Option<RowId> {
        let rows = self.rows();
        rows.get(place?.min(rows.len().checked_sub(1)?)).cloned()
    }

    pub fn next_step_of(&self, project: &Project) -> Option<&Entry> {
        self.entry(project.next_step.as_deref()?)
    }

    pub fn too_many_active(&self) -> Option<String> {
        let active = self.data.projects.in_stage(Some(Stage::Active)).len();
        (active > MOST_ACTIVE).then(|| format!("{active} active. Could one of them wait?"))
    }

    pub fn move_on_board(&self, act: Act) -> Option<&'static str> {
        let stage = self.project()?.state;
        Some(match (act, stage) {
            (Act::Tomorrow, None) => "put it on the board",
            (Act::NoDay, Some(Stage::Idea)) => "off the board",
            (Act::NoDay, Some(_)) => "stage before",
            (Act::Tomorrow, Some(Stage::Waiting)) => "finished",
            (Act::Tomorrow, Some(stage)) if stage.beside(1).is_some() => "next stage",
            (Act::Finish, Some(Stage::Idea | Stage::Active)) => "finished",
            _ => return None,
        })
    }

    pub fn works_on_board(&self, act: Act) -> Option<bool> {
        let project = self.project().filter(|_| self.is_on_board())?;
        Some(match act {
            Act::Tomorrow | Act::NoDay | Act::Finish => self.move_on_board(act).is_some(),
            Act::PickUp | Act::ShowInList | Act::EditAll => true,
            Act::Move => project.state == Some(Stage::Waiting),
            Act::Fold => self.has_older(),
            Act::Focus => project.next_step.is_some(),
            _ => return None,
        })
    }

    pub fn has_a_project_to_ask_about(&self) -> bool {
        self.data.needs.iter().any(|need| need.need_type == NeedType::Ask)
    }

    pub fn needs_a_look(&self, project: &Project) -> bool {
        let today = self.data.today.day;
        match project.state {
            Some(Stage::Idea | Stage::Active) => {
                project.is_quiet() || project.nearest_date.is_some_and(|day| day < today)
            }
            Some(Stage::Waiting) => project.ask_on.is_some_and(|day| day <= today),
            Some(Stage::Done) | None => false,
        }
    }

    pub fn has_something_to_look_at(&self, stage: Stage) -> bool {
        self.data.projects.in_stage(Some(stage)).into_iter().any(|project| self.needs_a_look(project))
    }

    pub fn carried_project_told(&self) -> Option<String> {
        let Carried { list, title, over, is_by_keys } = self.board.carried.as_ref()?;
        let over = over.filter(|over| *over != Place::of(self.stage_of(list)));
        Some(match over {
            Some(place) if *is_by_keys => {
                format!("Move to {}: {title}. Enter puts it here, Esc cancels", place.title())
            }
            Some(place) => format!("Move to {}: {title}", place.title()),
            None if *is_by_keys => format!("Carry {title}: h l move it, Enter puts it there, Esc cancels"),
            None => format!("Drop it in another column: {title}"),
        })
    }

    pub fn hints_on_board(&self) -> Vec<(&'static str, &'static str)> {
        if self.board.is_reading {
            return vec![
                ("J K", "scroll"),
                ("j k", "another project"),
                ("Enter", "its tasks"),
                ("Esc", "close"),
            ];
        }
        let mut hints = vec![("?", "all keys")];
        let Some(project) = self.project() else { return hints };
        let Some(stage) = project.state else {
            let more = [
                ("Enter", "tasks"),
                ("Space", "look closer"),
                ("v", "desk"),
                (">", "put it on the board"),
                ("a", "add"),
                ("h l", "another list"),
            ];
            hints.extend(more);
            return hints;
        };
        hints.extend([("Enter", "tasks"), ("Space", "look closer"), ("v", "desk")]);
        let is_last_step = stage == Stage::Waiting;
        let next = if is_last_step { "finished" } else { "next stage" };
        hints.extend(stage.beside(1).map(|_| (">", next)));
        hints.push(("<", if stage == Stage::Idea { "off the board" } else { "before" }));
        hints.extend(matches!(stage, Stage::Idea | Stage::Active).then_some(("D", "finished")));
        hints.push(("a", "add a step"));
        if stage == Stage::Waiting {
            hints.push(("m", "day to ask"));
        }
        hints.extend([("w", "carry"), ("e", "edit"), ("f", "Monk mode"), ("u", "undo")]);
        hints
    }
}
