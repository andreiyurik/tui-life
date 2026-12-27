use crate::page::Page;
use life_core::layout::us_key;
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
    Month,
    PreviousMonth,
    NextMonth,
    GoToDay,
    Focus,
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
    Elsewhere,
}

impl Where {
    pub fn holds(self, page: Page) -> bool {
        match self {
            Self::Everywhere => true,
            Self::OnTasks => page == Page::Tasks,
            Self::Elsewhere => page != Page::Tasks,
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

const fn on_tasks(shortcut: Shortcut) -> Shortcut {
    Shortcut { told: Where::OnTasks, ..shortcut }
}

const fn elsewhere(shortcut: Shortcut) -> Shortcut {
    Shortcut { told: Where::Elsewhere, ..shortcut }
}

pub const SHORTCUTS: &[Shortcut] = &[
    shortcut(Act::Go(Page::Cockpit), &["1"], "1 to 8", "go to a page"),
    hidden(Act::Go(Page::Tasks), &["2"]),
    hidden(Act::Go(Page::Journal), &["3"]),
    hidden(Act::Go(Page::Goals), &["4"]),
    hidden(Act::Go(Page::Health), &["5"]),
    hidden(Act::Go(Page::Money), &["6"]),
    hidden(Act::Go(Page::Library), &["7"]),
    hidden(Act::Go(Page::Review), &["8"]),
    shortcut(Act::NextPage, &["shift+l"], "H L", "previous and next page"),
    hidden(Act::PreviousPage, &["shift+h"]),
    shortcut(Act::Down, &["j", "down"], "j k", "down and up"),
    hidden(Act::Up, &["k", "up"]),
    on_tasks(shortcut(Act::NextGroup, &["}"], "{ }", "previous and next group")),
    hidden(Act::PreviousGroup, &["{"]),
    shortcut(Act::Right, &["l", "right"], "h l", "column, panel or day"),
    hidden(Act::Left, &["h", "left"]),
    shortcut(Act::NextPane, &["tab"], "Tab", "next panel"),
    hidden(Act::PreviousPane, &["shift+tab"]),
    shortcut(Act::First, &["gg", "home"], "gg G", "first and last line"),
    hidden(Act::Last, &["shift+g", "end"]),
    elsewhere(shortcut(Act::Month, &["v"], "v", "the whole month")),
    elsewhere(shortcut(Act::PreviousMonth, &["["], "[ ]", "previous and next month")),
    hidden(Act::NextMonth, &["]"]),
    elsewhere(shortcut(Act::GoToDay, &["gd"], "gd", "go to a day")),
    elsewhere(shortcut(Act::ShowInList, &["gl"], "gl", "show the task in its list")),
    shortcut(Act::Focus, &["f"], "f", "focus on one thing"),
    shortcut(Act::Add, &["a"], "a", "add anything"),
    on_tasks(shortcut(Act::AddList, &["o"], "o", "new list, among the lists")),
    shortcut(Act::AddSubtask, &["shift+a"], "A", "add a subtask"),
    shortcut(Act::Chat, &["c"], "c", "talk with your assistant"),
    shortcut(Act::Toggle, &["space", "x"], "Space", "done, open or update"),
    on_tasks(shortcut(Act::Open, &["return"], "Enter", "open, or edit in place")),
    shortcut(Act::Edit, &["i"], "i", "edit"),
    shortcut(Act::EditAll, &["e"], "e", "edit every field"),
    shortcut(Act::Drop, &["dd"], "dd", "drop"),
    shortcut(Act::Undo, &["u"], "u", "undo"),
    shortcut(Act::Redo, &["ctrl+r"], "Ctrl+r", "redo"),
    shortcut(Act::Star, &["!"], "!", "make it the top task"),
    shortcut(Act::Tomorrow, &[">"], ">", "move to tomorrow"),
    shortcut(Act::Move, &["m"], "m", "move to another day"),
    shortcut(Act::Today, &["t"], "t", "bring to today"),
    shortcut(Act::PutInList, &["shift+m", "~"], "M", "move to another list"),
    shortcut(Act::Priority, &["p"], "p", "priority"),
    shortcut(Act::Tag, &["#"], "#", "tags"),
    on_tasks(shortcut(Act::MoveDown, &["shift+j"], "J K", "order by hand")),
    hidden(Act::MoveUp, &["shift+k"]),
    on_tasks(shortcut(Act::Mark, &["shift+v"], "V", "mark several tasks")),
    on_tasks(shortcut(Act::Fold, &["z"], "z Z", "fold one, fold all")),
    hidden(Act::FoldAll, &["shift+z"]),
    on_tasks(shortcut(Act::Arrange, &["shift+s"], "S", "group and sort")),
    shortcut(Act::Skip, &["n"], "n", "skip a repeating one once"),
    elsewhere(shortcut(Act::ClearLeftovers, &["shift+c"], "C", "drop everything left over")),
    elsewhere(shortcut(Act::Rate, &["r"], "r", "rate a book or film")),
    elsewhere(shortcut(Act::OpenLink, &["gx"], "gx", "open the link")),
    shortcut(Act::Settings, &["s"], "s", "assistant and first setup"),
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
        for typed in ('a'..='z').chain('A'..='Z').chain('0'..='9').chain(['!', '>', '?', ' ', '#', '{', '}'])
        {
            let key = KeyEvent::new(KeyCode::Char(typed), Modifiers::NONE);
            assert_eq!(on_us_layout(&key).code, key.code);
        }
    }
}
