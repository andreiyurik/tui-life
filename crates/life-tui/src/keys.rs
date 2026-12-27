use crate::page::Page;
use life_core::layout::us_key;
use opentui::input::{KeyCode, KeyEvent};

const RUSSIAN_QUESTION_MARK_KEY: char = ',';

pub fn on_us_layout(key: &KeyEvent) -> KeyEvent {
    let KeyCode::Char(typed) = key.code else { return *key };
    let us = if typed == RUSSIAN_QUESTION_MARK_KEY { Some('?') } else { us_key(typed) };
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
    Add,
    AddSubtask,
    Chat,
    Settings,
    Edit,
    EditAll,
    Star,
    Tomorrow,
    Move,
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

pub struct Shortcut {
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
    Shortcut { act, keys, shown, does }
}

const fn hidden(act: Act, keys: &'static [&'static str]) -> Shortcut {
    Shortcut { act, keys, shown: "", does: "" }
}

pub const SHORTCUTS: &[Shortcut] = &[
    shortcut(Act::Go(Page::Cockpit), &["1"], "1 to 7", "go to a page"),
    hidden(Act::Go(Page::Journal), &["2"]),
    hidden(Act::Go(Page::Goals), &["3"]),
    hidden(Act::Go(Page::Health), &["4"]),
    hidden(Act::Go(Page::Money), &["5"]),
    hidden(Act::Go(Page::Library), &["6"]),
    hidden(Act::Go(Page::Review), &["7"]),
    shortcut(Act::NextPage, &["shift+l"], "H L", "previous and next page"),
    hidden(Act::PreviousPage, &["shift+h"]),
    shortcut(Act::Down, &["j", "down"], "j k", "down and up"),
    hidden(Act::Up, &["k", "up"]),
    shortcut(Act::Right, &["l", "right"], "h l", "panel or Journal day"),
    hidden(Act::Left, &["h", "left"]),
    shortcut(Act::NextPane, &["tab"], "Tab", "next panel"),
    hidden(Act::PreviousPane, &["shift+tab"]),
    shortcut(Act::First, &["gg", "home"], "gg G", "first and last line"),
    hidden(Act::Last, &["shift+g", "end"]),
    shortcut(Act::Month, &["v"], "v", "the whole month"),
    shortcut(Act::PreviousMonth, &["["], "[ ]", "previous and next month"),
    hidden(Act::NextMonth, &["]"]),
    shortcut(Act::GoToDay, &["gd"], "gd", "go to a day"),
    shortcut(Act::Focus, &["f"], "f", "focus on one thing"),
    shortcut(Act::Add, &["a", "o"], "a", "add anything"),
    shortcut(Act::AddSubtask, &["shift+a"], "A", "add a subtask"),
    shortcut(Act::Chat, &["c"], "c", "talk with your assistant"),
    shortcut(Act::Toggle, &["space", "return", "x"], "Space", "done, open or update"),
    shortcut(Act::Edit, &["i"], "i", "edit"),
    shortcut(Act::EditAll, &["e"], "e", "edit every field"),
    shortcut(Act::Drop, &["dd"], "dd", "drop"),
    shortcut(Act::Undo, &["u"], "u", "undo"),
    shortcut(Act::Redo, &["ctrl+r"], "Ctrl+r", "redo"),
    shortcut(Act::Star, &["!"], "!", "make it the top task"),
    shortcut(Act::Tomorrow, &[">"], ">", "move to tomorrow"),
    shortcut(Act::Move, &["m"], "m", "move to another day"),
    shortcut(Act::Today, &["t"], "t", "bring to today"),
    shortcut(Act::Skip, &["n"], "n", "skip a repeating one once"),
    shortcut(Act::ClearLeftovers, &["shift+c"], "C", "drop everything left over"),
    shortcut(Act::Rate, &["r"], "r", "rate a book or film"),
    shortcut(Act::OpenLink, &["gx"], "gx", "open the link"),
    shortcut(Act::Settings, &["s"], "s", "assistant and first setup"),
    shortcut(Act::Help, &["?"], "?", "this help"),
    shortcut(Act::Close, &["escape"], "Esc", "back to the Cockpit"),
    shortcut(Act::Quit, &["q"], "q", "quit"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use opentui::input::Modifiers;

    #[test]
    fn us_shortcut_letters_stay_as_typed() {
        for typed in ('a'..='z').chain('A'..='Z').chain('0'..='9').chain(['!', '>', '?', ' ']) {
            let key = KeyEvent::new(KeyCode::Char(typed), Modifiers::NONE);
            assert_eq!(on_us_layout(&key).code, key.code);
        }
    }
}
