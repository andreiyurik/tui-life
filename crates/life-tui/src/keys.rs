use crate::page::Page;
use life_core::layout::us_key;
use life_core::views::TasksView;
use opentui::input::{KeyCode, KeyEvent};

const RUSSIAN_QUESTION_MARK_KEY: char = ',';
const RUSSIAN_HASH_KEY: char = '№';

pub fn on_us_layout(key: &KeyEvent) -> KeyEvent {
    let KeyCode::Char(typed) = key.code else { return *key };
    let us = match typed {
        RUSSIAN_QUESTION_MARK_KEY => Some('?'),
        RUSSIAN_HASH_KEY => Some('#'),
        typed => us_key(typed),
    };
    us.map_or(*key, |us| KeyEvent { code: KeyCode::Char(us), base_layout: None, ..*key })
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
    Open,
    Add,
    AddList,
    AddSubtask,
    Chat,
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
    Today,
    Drop,
    ClearLeftovers,
    Rate,
    OpenLink,
    Undo,
    Redo,
    Help,
    Close,
    Quit,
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
    Elsewhere,
    InFocus,
    OutsideFocus,
}

impl Where {
    pub fn holds(self, page: Page, is_focused: bool, view: TasksView) -> bool {
        let is_timeline = view == TasksView::Timeline;
        match self {
            Self::Everywhere => true,
            Self::InFocus => is_focused,
            Self::NotOnCalendar if is_focused => true,
            _ if is_focused => false,
            Self::OutsideFocus => true,
            Self::OnTasks => page == Page::Tasks,
            Self::OnTimeline => page == Page::Tasks && is_timeline,
            Self::OnOtherViews => page == Page::Tasks && !is_timeline,
            Self::OnCalendar => page == Page::Calendar,
            Self::NotOnCalendar => page != Page::Calendar,
            Self::NotOnTasks => page != Page::Tasks,
            Self::Elsewhere => !matches!(page, Page::Tasks | Page::Calendar),
        }
    }
}

pub struct Shortcut {
    pub told: Where,
    pub act: Act,
    pub keys: &'static [&'static str],
    pub shown: &'static str,
    pub does: &'static str,
}

const fn shortcut(
    act: Act,
    keys: &'static [&'static str],
    shown: &'static str,
    does: &'static str,
) -> Shortcut {
    Shortcut { told: Where::Everywhere, act, keys, shown, does }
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

const fn on_timeline(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnTimeline, shortcut(act, &[], shown, does))
}

const fn on_other_views(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::OnOtherViews, shortcut(act, &[], shown, does))
}

const fn in_focus(act: Act, shown: &'static str, does: &'static str) -> Shortcut {
    told(Where::InFocus, shortcut(act, &[], shown, does))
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
    in_focus(Act::NextPane, "Tab", "statistics and back"),
    in_focus(Act::PreviousPeriod, "[ ] v", "days in statistics"),
    in_focus(Act::Settings, "s", "lengths of rounds"),
    shortcut(Act::Go(Page::Cockpit), &["1"], "1 to 9", "go to a page"),
    hidden(Act::Go(Page::Tasks), &["2"]),
    hidden(Act::Go(Page::Calendar), &["3"]),
    hidden(Act::Go(Page::Journal), &["4"]),
    hidden(Act::Go(Page::Goals), &["5"]),
    hidden(Act::Go(Page::Health), &["6"]),
    hidden(Act::Go(Page::Money), &["7"]),
    hidden(Act::Go(Page::Library), &["8"]),
    hidden(Act::Go(Page::Review), &["9"]),
    shortcut(Act::NextPage, &["shift+l"], "H L", "previous and next page"),
    hidden(Act::PreviousPage, &["shift+h"]),
    told(Where::NotOnCalendar, shortcut(Act::Down, &["j", "down"], "j k", "down and up")),
    on_calendar(Act::Down, "j k", "things and empty times"),
    hidden(Act::Up, &["k", "up"]),
    told(Where::OnTasks, shortcut(Act::NextGroup, &["}"], "{ }", "previous and next group")),
    on_calendar(Act::NextGroup, "{ }", "previous and next thing"),
    hidden(Act::PreviousGroup, &["{"]),
    outside(shortcut(Act::Right, &["l", "right"], "h l", "column, panel or day")),
    hidden(Act::Left, &["h", "left"]),
    outside(shortcut(Act::NextPane, &["tab"], "Tab", "next panel")),
    hidden(Act::PreviousPane, &["shift+tab"]),
    shortcut(Act::First, &["gg", "home"], "gg G", "first and last line"),
    hidden(Act::Last, &["shift+g", "end"]),
    told(Where::Elsewhere, shortcut(Act::NextView, &["v"], "v", "this day in the Calendar")),
    on_calendar(Act::NextView, "v", "next view: week, month"),
    told(Where::OnTasks, shortcut(Act::NextView, &[], "v", "next view: board, matrix")),
    told(Where::Elsewhere, shortcut(Act::PreviousPeriod, &["["], "[ ]", "previous and next month")),
    on_calendar(Act::PreviousPeriod, "[ ]", "previous and next period"),
    on_timeline(Act::PreviousPeriod, "[ ] gd", "turn, go to a day"),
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
    on_timeline(Act::NoDay, "< P", "no day, tasks to plan"),
    on_other_views(Act::PickUp, "w", "carry it to another place"),
    on_calendar(Act::Fold, "z", "show the night hours"),
    outside(shortcut(Act::Focus, &["f"], "f", "focus, with a timer")),
    shortcut(Act::Add, &["a"], "a", "add anything"),
    told(Where::OnOtherViews, shortcut(Act::AddList, &["o"], "o", "new list, among the lists")),
    shortcut(Act::AddSubtask, &["shift+a"], "A", "add a subtask"),
    shortcut(Act::Chat, &["c"], "c", "talk with your assistant"),
    shortcut(Act::Toggle, &["space", "x"], "Space", "done, open or update"),
    told(Where::OnTasks, shortcut(Act::Open, &["return"], "Enter", "open, or edit in place")),
    shortcut(Act::Edit, &["i"], "i e", "edit, edit every field"),
    hidden(Act::EditAll, &["e"]),
    shortcut(Act::Drop, &["dd"], "dd", "drop"),
    shortcut(Act::Undo, &["u"], "u", "undo"),
    shortcut(Act::Redo, &["ctrl+r"], "Ctrl+r", "redo"),
    shortcut(Act::Tomorrow, &[">"], "> t", "to tomorrow, to today"),
    hidden(Act::Today, &["t"]),
    shortcut(Act::Move, &["m"], "m", "move to another day"),
    shortcut(Act::Star, &["!"], "! p", "top task, priority"),
    hidden(Act::Priority, &["p"]),
    shortcut(Act::PutInList, &["shift+m", "~"], "M #", "another list, tags"),
    hidden(Act::Tag, &["#"]),
    told(Where::OnOtherViews, shortcut(Act::MoveDown, &["shift+j"], "J K", "order by hand")),
    hidden(Act::MoveUp, &["shift+k"]),
    told(Where::OnTasks, shortcut(Act::Mark, &["shift+v"], "V", "mark several tasks")),
    told(Where::OnTasks, shortcut(Act::Fold, &["z"], "z Z", "fold one or all, show done")),
    hidden(Act::FoldAll, &["shift+z"]),
    told(Where::OnTasks, shortcut(Act::Arrange, &["shift+s"], "S", "group and sort, rules")),
    outside(shortcut(Act::Skip, &["n"], "n", "skip a repeating one once")),
    told(Where::Elsewhere, shortcut(Act::ClearLeftovers, &["shift+c"], "C", "drop everything left over")),
    told(Where::Elsewhere, shortcut(Act::Rate, &["r"], "r", "rate a book or film")),
    told(Where::Elsewhere, shortcut(Act::OpenLink, &["gx"], "gx", "open the link")),
    outside(shortcut(Act::Settings, &["s"], "s", "settings")),
    shortcut(Act::Help, &["?"], "?", "this help"),
    shortcut(Act::Close, &["escape"], "Esc", "back"),
    shortcut(Act::Quit, &["q"], "q", "quit"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use opentui::input::Modifiers;

    #[test]
    fn us_shortcut_letters_stay_as_typed() {
        for typed in ('a'..='z')
            .chain('A'..='Z')
            .chain('0'..='9')
            .chain(['!', '>', '<', '+', '-', '?', ' ', '#', '{', '}', '(', ')'])
        {
            let key = KeyEvent::new(KeyCode::Char(typed), Modifiers::NONE);
            assert_eq!(on_us_layout(&key).code, key.code);
        }
    }
}
