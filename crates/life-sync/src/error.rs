use serde::{Deserialize, Serialize};
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Refusal {
    Stranger,
    OldCode,
    SameName,
    CannotSave,
    #[serde(other)]
    Unknown,
}

#[derive(Debug)]
pub enum Error {
    Life(life_core::Error),
    State { path: PathBuf, source: std::io::Error },
    NotACode,
    AlreadyRunning,
    AlreadyInviting,
    OtherFolder(PathBuf),
    NoConnection(String),
    Forgotten(String),
    OtherVersion,
    Refused { by: String, why: Refusal },
    Broken(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub(crate) fn state(path: &Path) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.to_owned();
        move |source| Self::State { path, source }
    }

    pub(crate) fn broken(error: impl fmt::Display) -> Self {
        Self::Broken(error.to_string())
    }
}

impl From<life_core::Error> for Error {
    fn from(error: life_core::Error) -> Self {
        Self::Life(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Life(source) => source.fmt(formatter),
            Self::State { path, source } => write!(formatter, "{}: {source}", path.display()),
            Self::NotACode => formatter.write_str("this is not a code of a Life device"),
            Self::AlreadyRunning => formatter.write_str("another Life program already keeps devices in sync"),
            Self::AlreadyInviting => {
                formatter.write_str("another window already shows a code: use that one or close it")
            }
            Self::Forgotten(name) => write!(formatter, "{name} is forgotten here: connect it again"),
            Self::OtherVersion => {
                formatter.write_str("the other device runs another version of Life: update both")
            }
            Self::OtherFolder(root) => {
                write!(formatter, "your devices are connected to the data in {}", root.display())
            }
            Self::NoConnection(name) => write!(formatter, "{name} does not answer: is it on and online?"),
            Self::Refused { by, why: Refusal::Stranger } => {
                write!(formatter, "{by} does not know this device: connect them again")
            }
            Self::Refused { by, why: Refusal::OldCode } => {
                write!(formatter, "{by} no longer takes this code: show a new one")
            }
            Self::Refused { by, why: Refusal::SameName } => {
                write!(formatter, "two devices use one name: rename this device or {by}")
            }
            Self::Refused { by, why: Refusal::CannotSave } => {
                write!(formatter, "{by} cannot save what it gets: is its disk full?")
            }
            Self::Refused { by, why: Refusal::Unknown } => {
                write!(formatter, "{by} runs another version of Life: update both")
            }
            Self::Broken(problem) => write!(formatter, "the connection broke: {problem}"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Life(source) => Some(source),
            Self::State { source, .. } => Some(source),
            _ => None,
        }
    }
}
