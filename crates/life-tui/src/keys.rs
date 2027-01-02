use crate::page::Page;
use life_core::layout::us_key;
use life_core::views::{GoalsView, ProjectsView, TasksView};
use opentui::input::{KeyCode, KeyEvent, Modifiers};
use std::ops::Range;

const RUSSIAN_QUESTION_MARK_KEY: char = ',';
const RUSSIAN_HASH_KEY: char = '№';
const RUSSIAN_SLASH_KEY: char = '.';
const LETTERS_IN_KOI8_ORDER: &str = "юабцдефгхийклмнопярстужвьызшэщчъ";
const FIRST_LETTER_AS_FOOT_TELLS_IT_TO_TMUX: u32 = 0x6c0;

pub fn on_us_layout(key: &KeyEvent) -> KeyEvent {
    let KeyCode::Char(typed) = key.code else { return *key };
    let is_with_ctrl = key.modifiers.contains(Modifiers::CTRL);
    let typed = letter_from_foot_through_tmux(typed).filter(|_| is_with_ctrl).unwrap_or(typed);
    let us = match typed {
        RUSSIAN_QUESTION_MARK_KEY => Some('?'),
        RUSSIAN_HASH_KEY => Some('#'),
        RUSSIAN_SLASH_KEY => Some('/'),
        typed => us_key(typed),
    };
    us.map_or(*key, |us| KeyEvent { code: KeyCode::Char(us), base_layout: None, ..*key })
}

fn letter_from_foot_through_tmux(told: char) -> Option<char> {
    let at = u32::from(told).checked_sub(FIRST_LETTER_AS_FOOT_TELLS_IT_TO_TMUX)?;
    LETTERS_IN_KOI8_ORDER.chars().nth(at as usize)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Down,
    Up,
    First,
    Last,
    Left,
    Right,
    NextPane,
    PreviousPane,
    Go(Page),
    NextPage,
    PreviousPage,
    NextView,
    PreviousPeriod,
    NextPeriod,
    GoToDay,
    Focus,
    StopTimer,
    TakeBreak,
    Toggle,
    Fill,
    Open,
    Add,
    AddList,
    AddFilter,
    AddSubtask,
    Ask,
    Waiting,
    Settings,
    Edit,
    EditAll,
    Star,
    Tomorrow,
    Move,
    PutInList,
    Priority,
    Tag,
    MoveDown,
    MoveUp,
    Longer,
    Shorter,
    PickUp,
    NoDay,
    ToPlan,
    Closer,
    Farther,
    Mark,
    Fold,
    FoldAll,
    NextGroup,
    PreviousGroup,
    Arrange,
    ShowInList,
    Skip,
    Finish,
    Today,
    Drop,
    ClearLeftovers,
    CloseDay,
    Rate,
    Target,
    OpenLink,
    OpenFolder,
    Undo,
    Redo,
    Find,
    Help,
    Close,
    Back,
    Forward,
    Quit,
}

impl Act {
    pub fn is_a_step(self) -> bool {
        matches!(
            self,
            Self::Down
                | Self::Up
                | Self::First
                | Self::Last
                | Self::Left
                | Self::Right
                | Self::NextPane
                | Self::PreviousPane
                | Self::NextPage
                | Self::PreviousPage
                | Self::NextGroup
                | Self::PreviousGroup
                | Self::PreviousPeriod
                | Self::NextPeriod
                | Self::MoveDown
                | Self::MoveUp
                | Self::Longer
                | Self::Shorter
                | Self::Closer
                | Self::Farther
                | Self::Find
                | Self::Close
                | Self::Back
                | Self::Forward
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Where {
    Everywhere,
    OnTasks,
    OnTimeline,
    OnOtherViews,
    OnCalendar,
    NotOnCalendar,
    NotOnTasks,
    BesidePanes,
    OnHealth,
    OnReview,
    OnMoney,
    OnProjects,
    OnDesk,
    OnBoard,
    OnLibrary,
    OnGoals,
    OnMountains,
    OnGoalsPage,
    OnCockpit,
    Elsewhere,
    WithHabits,
    BesideVoxtype,
    InFocus,
    OutsideFocus,
}

impl Where {
    pub fn holds(
        self,
        page: Page,
        is_focused: bool,
        view: TasksView,
        projects: ProjectsView,
        goals: GoalsView,
    ) -> bool {
        let is_mountains = page == Page::Goals && goals == GoalsView::Mountains;
        let is_timeline = view == TasksView::Timeline;
        match self {
            Self::Everywhere => true,
            Self::InFocus => is_focused,
            Self::NotOnCalendar if is_focused => true,
            _ if is_focused => false,
            Self::OutsideFocus => true,
            Self::BesideVoxtype => false,
            Self::OnTasks => page == Page::Tasks,
            Self::OnTimeline => page == Page::Tasks && is_timeline,
            Self::OnOtherViews => page == Page::Tasks && !is_timeline,
            Self::OnCalendar => page == Page::Calendar,
            Self::NotOnCalendar => page != Page::Calendar,
            Self::NotOnTasks => page != Page::Tasks,
            Self::BesidePanes => {
                !matches!(page, Page::Library | Page::Health | Page::Goals | Page::Review | Page::Projects)
            }
            Self::OnHealth => page == Page::Health,
            Self::OnReview => page == Page::Review,
            Self::OnMoney => page == Page::Money,
            Self::OnProjects => page == Page::Projects,
            Self::OnDesk => page == Page::Projects && projects == ProjectsView::Desk,
            Self::OnBoard => page == Page::Projects && projects == ProjectsView::Board,
            Self::OnLibrary => page == Page::Library,
            Self::OnGoals => page == Page::Goals && !is_mountains,
            Self::OnMountains => is_mountains,
            Self::OnGoalsPage => page == Page::Goals,
            Self::OnCockpit => page == Page::Cockpit,
            Self::Elsewhere => {
                !is_mountains
                    && !matches!(
                        page,
                        Page::Tasks | Page::Calendar | Page::Health | Page::Review | Page::Projects
                    )
            }
            Self::WithHabits => !is_mountains && matches!(page, Page::Cockpit | Page::Journal | Page::Goals),
        }
    }
}

pub struct Shortcut {
    pub told: Where,
    pub act: Act,
    pub keys: &'static [&'static str],
    pub shown: &'static str,
    pub does: &'static str,
    pub is_told_with_next: bool,
}

const fn shortcut(
    act: Act,
    keys: &'static [&'static str],
    shown: &'static str,
    does: &'static str,
) -> Shortcut {
    Shortcut { told: Where::Everywhere, act, keys, shown, does, is_told_with_next: false }
}

const fn hidden(act: Act, keys: &'static [&'static str]) -> Shortcut {
    shortcut(act, keys, "", "")
}

const fn told(told: Where, shortcut: Shortcut) -> Shortcut {
    Shortcut { told, ..shortcut }
}

const fn on_calendar(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnCalendar, shortcut(act, &[], shown, does))
}

const fn with_habits(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::WithHabits, shortcut(act, &[], shown, does))
}

const fn on_timeline(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnTimeline, shortcut(act, &[], shown, does))
}

const fn on_other_views(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnOtherViews, shortcut(act, &[], shown, does))
}

const fn on_projects(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnProjects, shortcut(act, &[], shown, does))
}

const fn on_desk(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnDesk, shortcut(act, &[], shown, does))
}

const fn on_board(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnBoard, shortcut(act, &[], shown, does))
}

const fn on_library(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnLibrary, shortcut(act, &[], shown, does))
}

const fn on_goals(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnGoals, shortcut(act, &[], shown, does))
}

const fn on_mountains(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnMountains, shortcut(act, &[], shown, does))
}

const fn on_health(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnHealth, shortcut(act, &[], shown, does))
}

const fn on_review(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnReview, shortcut(act, &[], shown, does))
}

const fn in_focus(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::InFocus, shortcut(act, &[], shown, does))
}

const fn with_next(shortcut: Shortcut) -> Shortcut {
    Shortcut { is_told_with_next: true, ..shortcut }
}

const fn outside(shortcut: Shortcut) -> Shortcut {
    told(Where::OutsideFocus, shortcut)
}

pub const SHORTCUTS: &[Shortcut] = &[
    in_focus(Act::Open, "Enter", "start, pause, go on"),
    told(Where::InFocus, shortcut(Act::StopTimer, &["0"], "0", "stop and save the time")),
    told(Where::InFocus, shortcut(Act::TakeBreak, &["b"], "b", "take a break")),
    in_focus(Act::Skip, "n", "skip the break"),
    in_focus(Act::Longer, "+ -", "5 minutes more or less"),
    in_focus(Act::Focus, "f", "another task or habit"),
    in_focus(Act::NextView, "v", "rounds or a stopwatch"),
    in_focus(Act::NextPane, "Tab", "statistics, Monk mode"),
    in_focus(Act::PreviousPeriod, "[ ] v S", "their period and sorting"),
    in_focus(Act::Settings, "s", "lengths of rounds"),
    shortcut(Act::Go(Page::Cockpit), &["1"], "1 to 0", "go to a page"),
    hidden(Act::Go(Page::Tasks), &["2"]),
    hidden(Act::Go(Page::Calendar), &["3"]),
    hidden(Act::Go(Page::Journal), &["4"]),
    hidden(Act::Go(Page::Goals), &["5"]),
    hidden(Act::Go(Page::Health), &["6"]),
    hidden(Act::Go(Page::Money), &["7"]),
    hidden(Act::Go(Page::Library), &["8"]),
    hidden(Act::Go(Page::Review), &["9"]),
    on_desk(Act::Open, "Enter", "open, or into the project"),
    on_board(Act::Open, "Enter", "its tasks"),
    on_board(Act::Add, "a", "step, decision: or fact:"),
    on_board(Act::Tomorrow, ">", "to the next stage"),
    on_board(Act::NoDay, "<", "stage before, or off"),
    told(Where::OnBoard, shortcut(Act::Finish, &["shift+d"], "D", "finished, to Done")),
    on_board(Act::PickUp, "w", "carry it to another column"),
    on_board(Act::Move, "m", "another day to ask again"),
    on_board(Act::EditAll, "e", "stage, purpose, waits for"),
    on_board(Act::Focus, "f", "Monk mode on its next step"),
    on_projects(Act::Longer, "+", "attach a folder or a file"),
    with_next(on_projects(Act::Toggle, "Space", "look closer")),
    on_desk(Act::Fold, "z", "older versions"),
    on_board(Act::Fold, "z", "finished ones from before"),
    on_projects(Act::MoveDown, "J K", "scroll a closer look"),
    with_next(told(Where::OnProjects, shortcut(Act::OpenFolder, &["y"], "y", "its folder"))),
    on_projects(Act::AddList, "o", "Obsidian"),
    on_projects(Act::TakeBreak, "b", "tie it to a big goal"),
    on_projects(Act::OpenLink, "gx", "open or add a link"),
    with_next(on_projects(Act::ShowInList, "gl", "its tasks")),
    on_projects(Act::Arrange, "S", "file manager"),
    on_library(Act::Open, "Enter", "every field of it"),
    on_library(Act::AddList, "o", "add to this shelf"),
    on_library(Act::PickUp, "w", "why, or what to remember"),
    on_library(Act::NoDay, "<", "back to now, to want"),
    told(Where::OnMoney, shortcut(Act::PickUp, &[], "w", "net worth by month")),
    told(Where::OnMoney, shortcut(Act::OpenFolder, &[], "y", "the whole year, or a month")),
    told(Where::OnMoney, shortcut(Act::Today, &[], "t", "back to this month")),
    on_review(Act::Open, "Enter", "write the answers"),
    on_review(Act::Right, "hjkl", "another week"),
    on_review(Act::TakeBreak, "b", "birth date, for the grid"),
    on_review(Act::AddList, "o", "last answer as a task"),
    on_review(Act::AddFilter, "O", "big goals that stand still"),
    on_review(Act::NextPane, "Tab", "next question"),
    on_review(Act::MoveDown, "J K", "scroll the week"),
    on_review(Act::Today, "t", "back to this week"),
    on_review(Act::GoToDay, "gd", "go to a week"),
    told(Where::OnCockpit, shortcut(Act::CloseDay, &["shift+e"], "E", "close the day")),
    told(Where::OnCockpit, shortcut(Act::Fold, &[], "z", "sunrise and golden hour")),
    on_mountains(Act::Right, "h l", "the goal beside"),
    on_mountains(Act::Open, "Enter", "into the goal, Esc back up"),
    on_mountains(Act::Toggle, "Space", "new number, or done"),
    on_mountains(Act::AddList, "o", "add the next step"),
    on_mountains(Act::AddSubtask, "A", "add milestones"),
    on_mountains(Act::AddFilter, "O", "new big goal"),
    on_mountains(Act::Fill, "X", "clear a goal half written"),
    on_mountains(Act::TakeBreak, "b", "tie a project, or untie"),
    on_mountains(Act::PickUp, "w", "let it wait, or go on"),
    on_mountains(Act::Finish, "D", "reached"),
    on_mountains(Act::Fold, "z", "the peaks you reached"),
    on_mountains(Act::MoveDown, "J K", "order by hand"),
    on_mountains(Act::ShowInList, "gl", "its project"),
    on_mountains(Act::Drop, "dd", "let it go"),
    told(Where::OnGoalsPage, shortcut(Act::NextView, &[], "v", "big goals, or small ones")),
    on_goals(Act::AddFilter, "O", "a big goal"),
    on_goals(Act::TakeBreak, "b", "tie it to a big goal"),
    on_goals(Act::Right, "h l", "back, its steps or days"),
    on_goals(Act::AddList, "o", "add the next step"),
    on_goals(Act::Fold, "z", "show or hide old ones"),
    on_health(Act::Right, "h l", "the place beside, history"),
    on_health(Act::AddList, "o", "measure all, one by one"),
    told(Where::OnHealth, shortcut(Act::Target, &["shift+t"], "T", "set a target")),
    told(Where::OnHealth, shortcut(Act::Arrange, &[], "S", "shape: neck, chest, arm")),
    told(Where::OnHealth, shortcut(Act::AddFilter, &[], "O", "add a measure to follow")),
    on_health(Act::Fold, "z", "hide it, or show it again"),
    on_health(Act::Rate, "r", "fetch from Garmin now"),
    on_health(Act::NextView, "v", "today in the Calendar"),
    shortcut(Act::NextPage, &["shift+l"], "H L", "previous and next page"),
    hidden(Act::PreviousPage, &["shift+h"]),
    told(Where::NotOnCalendar, shortcut(Act::Down, &["j", "down"], "j k", "down and up")),
    on_calendar(Act::Down, "j k", "things and empty times"),
    hidden(Act::Up, &["k", "up"]),
    told(Where::OnTasks, shortcut(Act::NextGroup, &["}"], "{ }", "previous and next group")),
    on_calendar(Act::NextGroup, "{ }", "previous and next thing"),
    hidden(Act::PreviousGroup, &["{"]),
    told(Where::BesidePanes, shortcut(Act::Right, &["l", "right"], "h l", "column, panel or day")),
    on_library(Act::Right, "h l", "the thing beside"),
    on_desk(Act::Right, "h l", "the folder or file beside"),
    on_board(Act::Right, "h l", "the column beside"),
    hidden(Act::Left, &["h", "left"]),
    outside(shortcut(Act::NextPane, &["tab"], "Tab", "next panel")),
    hidden(Act::PreviousPane, &["shift+tab"]),
    shortcut(Act::First, &["gg", "home"], "gg G", "first and last line"),
    hidden(Act::Last, &["shift+g", "end"]),
    told(Where::Elsewhere, shortcut(Act::NextView, &["v"], "v", "this day in the Calendar")),
    told(Where::OnReview, shortcut(Act::NextView, &[], "v", "statistics of this week")),
    on_calendar(Act::NextView, "v", "next view: week, month"),
    on_desk(Act::NextView, "v", "kanban of projects"),
    on_board(Act::NextView, "v", "desk with files"),
    told(Where::OnTasks, shortcut(Act::NextView, &[], "v", "next view: kanban, matrix")),
    told(Where::Elsewhere, shortcut(Act::PreviousPeriod, &["["], "[ ]", "previous and next month")),
    on_calendar(Act::PreviousPeriod, "[ ]", "previous and next period"),
    with_next(on_timeline(Act::PreviousPeriod, "[ ]", "turn")),
    on_timeline(Act::GoToDay, "gd", "go to a day"),
    told(Where::OnTimeline, shortcut(Act::Farther, &[")"], "( )", "days, weeks, months")),
    hidden(Act::Closer, &["("]),
    hidden(Act::NextPeriod, &["]"]),
    told(Where::NotOnTasks, shortcut(Act::GoToDay, &["gd"], "gd", "go to a day")),
    told(Where::Elsewhere, shortcut(Act::ShowInList, &["gl"], "gl", "show the task in its list")),
    on_calendar(Act::Open, "Enter", "details, or into a day"),
    on_calendar(Act::MoveDown, "J K", "later, earlier by 15 min"),
    told(Where::OnCalendar, shortcut(Act::Longer, &["+", "="], "+ -", "longer, shorter")),
    hidden(Act::Shorter, &["-"]),
    told(Where::OnCalendar, shortcut(Act::PickUp, &["w"], "w", "carry it to another time")),
    told(Where::OnCalendar, shortcut(Act::NoDay, &["<"], "<", "take its day away")),
    told(Where::OnCalendar, shortcut(Act::ToPlan, &["shift+p"], "P", "tasks to plan")),
    on_calendar(Act::Arrange, "S", "what is shown"),
    on_timeline(Act::MoveDown, "J K", "a day later, earlier"),
    on_timeline(Act::Longer, "+ -", "a day longer, shorter"),
    on_timeline(Act::PickUp, "w", "carry it to another day"),
    with_next(on_timeline(Act::NoDay, "<", "no day")),
    on_timeline(Act::ToPlan, "P", "tasks to plan"),
    on_other_views(Act::PickUp, "w", "carry it to another place"),
    on_calendar(Act::Fold, "z", "show the night hours"),
    outside(shortcut(Act::Focus, &["f"], "f", "Monk mode, with a timer")),
    shortcut(Act::Add, &["a"], "a", "add anything"),
    told(Where::BesideVoxtype, shortcut(Act::Add, &[], "a Space", "speak instead of typing")),
    with_next(told(Where::OnOtherViews, shortcut(Act::AddList, &["o"], "o", "new list"))),
    told(Where::OnOtherViews, shortcut(Act::AddFilter, &["shift+o"], "O", "new filter")),
    shortcut(Act::AddSubtask, &["shift+a"], "A", "add a subtask"),
    shortcut(Act::Ask, &["c", "ctrl+l", "f7"], "c ^L F7", "ask your assistant"),
    shortcut(Act::Waiting, &["ga"], "ga", "answer waiting changes"),
    shortcut(Act::Toggle, &["space", "x"], "Space", "done, open or update"),
    told(Where::OnTasks, shortcut(Act::Open, &["return"], "Enter", "open, or edit in place")),
    with_next(with_habits(Act::Longer, "+", "one more")),
    with_next(with_habits(Act::Shorter, "-", "less")),
    told(Where::WithHabits, shortcut(Act::Fill, &["shift+x"], "X", "all of it")),
    with_habits(Act::Open, "Enter", "type an amount"),
    with_habits(Act::MoveDown, "J K", "order habits by hand"),
    with_next(shortcut(Act::Edit, &["i"], "i", "edit")),
    shortcut(Act::EditAll, &["e"], "e", "edit every field"),
    shortcut(Act::Drop, &["dd"], "dd", "drop"),
    shortcut(Act::Undo, &["u"], "u", "undo"),
    shortcut(Act::Redo, &["ctrl+r"], "Ctrl+r", "redo"),
    with_next(shortcut(Act::Tomorrow, &[">"], ">", "to tomorrow")),
    shortcut(Act::Today, &["t"], "t", "to today"),
    shortcut(Act::Move, &["m"], "m", "move to another day"),
    with_next(shortcut(Act::Star, &["!"], "!", "main task")),
    shortcut(Act::Priority, &["p"], "p", "priority"),
    with_next(shortcut(Act::PutInList, &["shift+m", "~"], "M", "another list")),
    shortcut(Act::Tag, &["#"], "#", "tags"),
    told(Where::OnOtherViews, shortcut(Act::MoveDown, &["shift+j"], "J K", "order by hand")),
    hidden(Act::MoveUp, &["shift+k"]),
    told(Where::OnTasks, shortcut(Act::Mark, &["shift+v"], "V", "mark several tasks")),
    with_next(told(Where::OnTasks, shortcut(Act::Fold, &["z"], "z", "fold, show done"))),
    told(Where::OnTasks, shortcut(Act::FoldAll, &["shift+z"], "Z", "fold all")),
    told(Where::OnTasks, shortcut(Act::Arrange, &["shift+s"], "S", "group and sort, rules")),
    outside(shortcut(Act::Skip, &["n"], "n", "skip a repeating one once")),
    told(Where::Elsewhere, shortcut(Act::ClearLeftovers, &["shift+c"], "C", "drop everything left over")),
    told(Where::Elsewhere, shortcut(Act::Rate, &["r"], "r", "rate a book or film")),
    told(Where::Elsewhere, shortcut(Act::OpenLink, &["gx"], "gx", "open the link")),
    outside(shortcut(Act::Settings, &["s"], "s", "settings")),
    with_next(shortcut(Act::Find, &["/"], "/", "find anything")),
    shortcut(Act::Find, &["ctrl+k"], "^k", "any command"),
    shortcut(Act::Help, &["?"], "?", "all keys"),
    shortcut(Act::Close, &["escape"], "Esc", "back"),
    shortcut(Act::Back, &["ctrl+o", "alt+left"], "Alt+← →", "go back and forward"),
    hidden(Act::Forward, &["ctrl+i", "alt+right"]),
    shortcut(Act::Quit, &["q"], "q", "quit"),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asking {
    Send,
    Take,
    TakeTheOtherName,
    Leave,
    Stop,
    TakeBack,
    DoAgain,
    ShowSteps,
    TakeFromTheQueue,
    Up,
    Down,
    Earlier,
    Later,
    Find,
    Speak,
}

pub const KEYS_OF_THE_WINDOW: &[(Asking, &[&str])] = &[
    (Asking::Send, &["return"]),
    (Asking::Take, &["tab"]),
    (Asking::TakeTheOtherName, &["ctrl+t"]),
    (Asking::Leave, &["escape"]),
    (Asking::Stop, &["ctrl+c"]),
    (Asking::TakeBack, &["ctrl+z"]),
    (Asking::DoAgain, &["ctrl+y"]),
    (Asking::ShowSteps, &["ctrl+o"]),
    (Asking::TakeFromTheQueue, &["ctrl+x"]),
    (Asking::Up, &["up", "ctrl+p"]),
    (Asking::Down, &["down", "ctrl+n"]),
    (Asking::Earlier, &["pageup"]),
    (Asking::Later, &["pagedown"]),
    (Asking::Find, &["ctrl+k"]),
    (Asking::Speak, &["ctrl+d"]),
];

pub fn key_of_the_window(key: &KeyEvent) -> Option<Asking> {
    let us = on_us_layout(key);
    let found = KEYS_OF_THE_WINDOW.iter().find(|(_, keys)| keys.iter().any(|name| us.matches(*name)));
    found.map(|(asking, _)| *asking)
}

pub const KEY_TO_DISCARD: &str = "Ctrl+R";

pub fn discards_the_note(key: &KeyEvent) -> bool {
    on_us_layout(key).matches("ctrl+r")
}

pub fn turns_the_window(key: &KeyEvent) -> bool {
    let us = on_us_layout(key);
    let mut keys = SHORTCUTS.iter().filter(|shortcut| shortcut.act == Act::Ask).flat_map(|one| one.keys);
    keys.any(|name| name.len() > 1 && us.matches(*name))
}

pub const WIDTH_OF_KEYS: usize = 8;
pub const WIDTH_OF_HELP: usize = 27;

pub struct HelpLine {
    pub shown: String,
    pub does: String,
    pub act: Option<Act>,
}

fn act_of_a_line(shortcut: &Shortcut) -> Option<Act> {
    match shortcut.act {
        Act::Go(_) => None,
        Act::PreviousPeriod => Some(Act::NextPeriod),
        act => Some(act),
    }
}

pub fn help_lines(is_told: impl Fn(Where) -> bool) -> Vec<HelpLine> {
    let mut lines: Vec<HelpLine> = Vec::new();
    let mut joins = false;
    for shortcut in SHORTCUTS.iter().filter(|shortcut| !shortcut.shown.is_empty() && is_told(shortcut.told)) {
        if lines.iter().any(|line| line.shown == shortcut.shown) {
            joins = false;
            continue;
        }
        let fits = |line: &&mut HelpLine| {
            let width = |parts: [&str; 2], between: usize| {
                parts.map(|part| part.chars().count()).iter().sum::<usize>() + between
            };
            width([&line.shown, shortcut.shown], 1) < WIDTH_OF_KEYS
                && width([&line.does, shortcut.does], 2) <= WIDTH_OF_HELP
        };
        match lines.last_mut().filter(|_| joins).filter(fits) {
            Some(line) => {
                line.shown = format!("{} {}", line.shown, shortcut.shown);
                line.does = format!("{}, {}", line.does, shortcut.does);
            }
            None => lines.push(HelpLine {
                shown: shortcut.shown.to_owned(),
                does: shortcut.does.to_owned(),
                act: act_of_a_line(shortcut),
            }),
        }
        joins = shortcut.is_told_with_next;
    }
    lines
}

fn binding_of(shown: &str) -> String {
    let mut letters = shown.chars();
    match (shown, letters.next(), letters.next()) {
        ("Enter", ..) => "return".to_owned(),
        ("Esc", ..) => "escape".to_owned(),
        ("Space" | "Tab", ..) => shown.to_lowercase(),
        (_, Some(letter), None) if letter.is_ascii_uppercase() => {
            format!("shift+{}", letter.to_ascii_lowercase())
        }
        _ => shown.to_owned(),
    }
}

pub fn act_of(shown: &str) -> Option<Act> {
    let is_a_plain_word =
        shown == "up" || (shown.len() > 2 && shown.chars().all(|letter| letter.is_lowercase()));
    if is_a_plain_word {
        return None;
    }
    let binding = binding_of(shown);
    SHORTCUTS.iter().find(|shortcut| shortcut.keys.contains(&binding.as_str())).map(|shortcut| shortcut.act)
}

pub fn keys_shown(shown: &str) -> Vec<(usize, &str, Act)> {
    if let Some(act) = act_of(shown) {
        return vec![(0, shown, act)];
    }
    let one_by_one = shown.char_indices().filter(|(_, letter)| *letter != ' ');
    one_by_one
        .filter_map(|(at, letter)| {
            let key = &shown[at..at + letter.len_utf8()];
            Some((at, key, act_of(key)?))
        })
        .collect()
}

pub fn act_of_words(keys: &[(usize, &str, Act)]) -> Option<Act> {
    let forward = |act: &Act| matches!(act, Act::Right | Act::NextPeriod | Act::Farther | Act::NextGroup);
    let acts = || keys.iter().map(|(_, _, act)| *act);
    acts().find(forward).or_else(|| acts().next())
}

pub fn keys_in_words(text: &str) -> Vec<(Range<usize>, Act)> {
    let words: Vec<(usize, &str)> =
        text.split_whitespace().map(|word| (word.as_ptr() as usize - text.as_ptr() as usize, word)).collect();
    let is_end = |word: &str| word.ends_with([',', '.', ';']);
    let mut found: Vec<(Range<usize>, Act)> = Vec::new();
    for (index, (at, word)) in words.iter().enumerate() {
        let press = index.checked_sub(1).map(|before| words[before]);
        let press = press.filter(|(_, before)| before.eq_ignore_ascii_case("press"));
        let bare = if word.len() > 1 { word.trim_end_matches([':', ',', '.']) } else { word };
        let next = words.get(index + 1).map(|(_, next)| *next);
        let is_alone = match bare {
            "a" => next == Some("to"),
            "i" | "x" | "-" => false,
            _ => !bare.starts_with(|letter: char| letter.is_ascii_digit()),
        };
        let Some(act) = act_of(bare).filter(|_| press.is_some() || is_alone) else { continue };
        let start = press.map_or(*at, |(before, _)| before);
        if let Some((last, _)) = found.last_mut().filter(|(last, _)| last.end > start) {
            last.end = text[..start].trim_end().len();
        }
        let closing = words[index..].iter().find(|(_, word)| is_end(word)).or(words.last());
        let end = closing.map_or(text.len(), |(at, word)| at + word.trim_end_matches([',', '.', ';']).len());
        found.push((start..end, act));
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_about_keys_name_what_a_click_on_them_does() {
        let told = |text: &'static str| -> Vec<(&str, Act)> {
            keys_in_words(text).into_iter().map(|(place, act)| (&text[place], act)).collect()
        };
        assert_eq!(told("Nothing here. Press a to add"), [("Press a to add", Act::Add)]);
        assert_eq!(told("Space: write, 5 minutes"), [("Space: write", Act::Toggle)]);
        assert_eq!(told("Done: Call Anna, u to undo"), [("u to undo", Act::Undo)]);
        assert_eq!(
            told("t today, > tomorrow, dd drop"),
            [("t today", Act::Today), ("> tomorrow", Act::Tomorrow), ("dd drop", Act::Drop)]
        );
        assert_eq!(
            told("Press f on a task and Enter to begin, or a to write down time that has passed"),
            [
                ("Press f on a task and", Act::Focus),
                ("Enter to begin", Act::Open),
                ("a to write down time that has passed", Act::Add)
            ]
        );
        assert_eq!(told("If it is 8:00, I learn 5 words a day"), []);
    }

    #[test]
    fn a_pair_of_keys_is_two_buttons() {
        let acts = |shown| keys_shown(shown).into_iter().map(|(_, _, act)| act).collect::<Vec<_>>();
        assert_eq!(acts("h l"), [Act::Left, Act::Right]);
        assert_eq!(acts("hjkl"), [Act::Left, Act::Down, Act::Up, Act::Right]);
        assert_eq!(acts("gd"), [Act::GoToDay]);
        assert_eq!(acts("J K"), [Act::MoveDown, Act::MoveUp]);
        assert_eq!(act_of_words(&keys_shown("[ ]")), Some(Act::NextPeriod));
        assert_eq!(act_of_words(&keys_shown("+ -")), Some(Act::Longer));
    }
    use opentui::input::Modifiers;

    #[test]
    fn us_shortcut_letters_stay_as_typed() {
        for typed in ('a'..='z')
            .chain('A'..='Z')
            .chain('0'..='9')
            .chain(['!', '>', '<', '+', '-', '?', ' ', '#', '{', '}', '(', ')', '/'])
        {
            let key = KeyEvent::new(KeyCode::Char(typed), Modifiers::NONE);
            assert_eq!(on_us_layout(&key).code, key.code);
        }
    }

    #[test]
    fn two_keys_that_belong_together_are_told_in_one_line() {
        let lines = help_lines(|told| {
            told.holds(Page::Tasks, false, TasksView::List, ProjectsView::Desk, GoalsView::Goals)
        });
        let line = |shown: &str| lines.iter().find(|line| line.shown == shown).map(|line| line.does.as_str());
        assert_eq!(line("> t"), Some("to tomorrow, to today"));
        assert_eq!(line("M #"), Some("another list, tags"));
        assert_eq!(line("/ ^k"), Some("find anything, any command"));
        assert_eq!(line("m"), Some("move to another day"));
    }
}
