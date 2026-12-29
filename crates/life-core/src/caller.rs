use crate::exchange::AREAS;
use std::fmt::Write as _;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Caller {
    Command,
    Tool,
}

fn is_plain(letter: char) -> bool {
    letter.is_alphanumeric() || " -_./~:".contains(letter)
}

impl Caller {
    pub fn show(self, area: &str, which: &str) -> String {
        match self {
            Self::Command if which.is_empty() => format!("life show {area}"),
            Self::Command if which.chars().all(is_plain) => format!("life show {area} {which}"),
            Self::Command => format!("life show {area} \"{which}\""),
            Self::Tool if which.is_empty() => format!("show area={area}"),
            Self::Tool => format!("show area={area} which=\"{which}\""),
        }
    }

    pub fn context(self, is_large: bool, with: &[&str]) -> String {
        let mut told = match self {
            Self::Command => "life context".to_owned(),
            Self::Tool => "context".to_owned(),
        };
        if is_large {
            told += if self == Self::Command { " large" } else { " size=\"large\"" };
        }
        match self {
            _ if with.is_empty() => {}
            Self::Command => with.iter().for_each(|part| told += &format!(" {part}")),
            Self::Tool => {
                let _ = write!(told, " with={}", serde_json::json!(with));
            }
        }
        told
    }

    pub fn find(self) -> &'static str {
        match self {
            Self::Command => "life find <words>",
            Self::Tool => "find words=\"...\"",
        }
    }

    pub fn waiting(self, reference: &str) -> String {
        match self {
            Self::Command => format!("life waiting {reference}"),
            Self::Tool if reference.is_empty() => "waiting".to_owned(),
            Self::Tool => format!("waiting ref={reference}"),
        }
    }

    pub fn undo(self, word: &str) -> String {
        match self {
            Self::Command => format!("life undo {word} --llm"),
            Self::Tool => format!("undo change={word}"),
        }
    }

    pub fn record(self, kind: &str, reference: &str) -> String {
        match self {
            Self::Command if AREAS.contains(&reference) => format!("life show {kind} {reference}"),
            Self::Command => format!("life show {reference}"),
            Self::Tool => format!("show ref={reference}"),
        }
    }

    pub fn guide(self, topic: &str) -> String {
        match self {
            Self::Command => format!("life guide {topic}"),
            Self::Tool => format!("guide topic={topic}"),
        }
    }
}
