use crate::files::text_of_path;
use std::env;
use std::fmt;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Error {
    Io { path: PathBuf, source: std::io::Error },
    Gone(PathBuf),
    NoFolder(PathBuf),
    Invalid(Vec<String>),
    Encode(serde_json::Error),
    DeviceName(String),
}

pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn invalid(problem: impl Into<String>) -> Self {
        Self::Invalid(vec![problem.into()])
    }

    pub fn not_saved(&self) -> String {
        match self {
            Self::Invalid(_) => self.to_string(),
            _ => format!("Not saved: {self}"),
        }
    }

    pub(crate) fn io(path: impl Into<PathBuf>) -> impl FnOnce(std::io::Error) -> Self {
        let path = path.into();
        move |source| Self::Io { path, source }
    }
}

fn told(path: &Path) -> String {
    env::home_dir().map_or_else(|| path.display().to_string(), |home| text_of_path(path, &home))
}

fn reason(source: &std::io::Error) -> String {
    match source.kind() {
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => "the disk is full".to_owned(),
        ErrorKind::FileTooLarge => "the file cannot grow".to_owned(),
        ErrorKind::ReadOnlyFilesystem => "the disk is read-only".to_owned(),
        ErrorKind::PermissionDenied => "no permission".to_owned(),
        ErrorKind::NotFound => "not found".to_owned(),
        _ => source.to_string(),
    }
}

impl fmt::Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => write!(formatter, "{} ({})", reason(source), told(path)),
            Self::NoFolder(folder) => write!(
                formatter,
                "there is no Life folder at {}. If it was moved or its disk is away, put it back; on a new computer open Life and add something first",
                told(folder)
            ),
            Self::Gone(folder) => write!(formatter, "the folder is gone, put it back ({})", told(folder)),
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
            Self::Gone(_) | Self::NoFolder(_) | Self::Invalid(_) | Self::DeviceName(_) => None,
        }
    }
}
