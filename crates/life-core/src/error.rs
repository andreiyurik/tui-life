use std::fmt;
use std::path::PathBuf;

#[derive(Debug)]
pub enum Error {
    Io { path: PathBuf, source: std::io::Error },
    Invalid(Vec<String>),
    Encode(serde_json::Error),
    DeviceName(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn invalid(problem: impl Into<String>) -> Self {
        Self::Invalid(vec![problem.into()])
    }

    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(formatter, "{}: {source}", path.display()),
            Self::Invalid(problems) => formatter.write_str(&problems.join("; ")),
            Self::Encode(source) => write!(formatter, "could not encode the change: {source}"),
            Self::DeviceName(name) => {
                write!(formatter, "\"{name}\" is not a device name: use lowercase letters, digits and dashes")
            }
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Encode(source) => Some(source),
            Self::Invalid(_) | Self::DeviceName(_) => None,
        }
    }
}
