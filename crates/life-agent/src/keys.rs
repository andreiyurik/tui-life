use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

const KEEPER: &str = "secret-tool";
const NO_KEEPER: &str = "this computer has no password storage for it (secret-tool)";
const LOCKED: &str = "the password storage is locked";
const STORAGE_SERVICE: &str = "org.freedesktop.secrets";
const LABELS: &[(&str, &str)] = &[("personal.connectapi.garmin.com", "Life key for Garmin Connect")];
const VARIABLES: &[(&str, &str)] = &[
    ("api.anthropic.com", "ANTHROPIC_API_KEY"),
    ("api.openai.com", "OPENAI_API_KEY"),
    ("openrouter.ai", "OPENROUTER_API_KEY"),
];

#[derive(Clone, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(typed: &str) -> Option<Self> {
        let key: String = typed.split_whitespace().collect();
        (!key.is_empty()).then_some(Self(key))
    }

    pub fn reveal(&self) -> &str {
        &self.0
    }

    pub fn hint(&self) -> String {
        let count = self.0.chars().count();
        let shown = if count >= 12 { 4 } else { 0 };
        format!("••••••••{}", self.0.chars().skip(count - shown).collect::<String>())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Secret")
    }
}

pub enum Keys {
    Keeper(PathBuf),
    Memory(Mutex<BTreeMap<String, Secret>>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forgotten {
    Gone,
    NotSeen,
}

pub fn variable_for(place: &str) -> Option<&'static str> {
    VARIABLES.iter().find(|(known, _)| *known == place).map(|(_, variable)| *variable)
}

impl Keys {
    pub fn keyring() -> Self {
        Self::Keeper(KEEPER.into())
    }

    pub fn in_memory() -> Self {
        Self::Memory(Mutex::default())
    }

    pub fn saved(&self, place: &str) -> Option<Secret> {
        match self {
            Self::Keeper(program) => {
                let mut asked = keeper(program, "lookup", place);
                let found = asked.stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
                found.status.success().then(|| Secret::new(&String::from_utf8_lossy(&found.stdout)))?
            }
            Self::Memory(keys) => keys.lock().unwrap_or_else(PoisonError::into_inner).get(place).cloned(),
        }
    }

    pub fn find(&self, place: &str) -> Option<Secret> {
        let from_variable = || match self {
            Self::Keeper(_) => Secret::new(&env::var(variable_for(place)?).ok()?),
            Self::Memory(_) => None,
        };
        self.saved(place).or_else(from_variable)
    }

    pub fn save(&self, place: &str, key: Secret) -> Result<(), String> {
        match self {
            Self::Keeper(program) => keep(program, place, &key).map_err(|problem| {
                let instead = variable_for(place).map_or_else(String::new, |variable| {
                    format!(" You can set {variable} in your shell instead.")
                });
                format!("The key was not saved: {problem}.{instead}")
            }),
            Self::Memory(keys) => {
                keys.lock().unwrap_or_else(PoisonError::into_inner).insert(place.to_owned(), key);
                Ok(())
            }
        }
    }

    pub fn forget(&self, place: &str) -> Result<Forgotten, String> {
        let was_seen = self.saved(place).is_some();
        match self {
            Self::Keeper(program) => clear(program, place).map_err(not_deleted)?,
            Self::Memory(keys) => {
                keys.lock().unwrap_or_else(PoisonError::into_inner).remove(place);
            }
        }
        match was_seen {
            true if self.saved(place).is_some() => Err(not_deleted(LOCKED.to_owned())),
            true => Ok(Forgotten::Gone),
            false => Ok(Forgotten::NotSeen),
        }
    }

    pub fn forget_the_shown(&self, place: &str) -> Result<(), String> {
        if self.forget(place)? == Forgotten::Gone {
            return Ok(());
        }
        let variable = variable_for(place).filter(|_| self.find(place).is_some());
        Err(variable.map_or_else(
            || not_deleted("the password storage does not show it, it may be locked".to_owned()),
            |variable| format!("This key comes from {variable} in your shell. Remove it there."),
        ))
    }
}

fn label_for(place: &str) -> String {
    let known = LABELS.iter().find(|(known, _)| *known == place);
    known.map_or_else(|| format!("Life assistant key for {place}"), |(_, label)| (*label).to_owned())
}

fn not_deleted(problem: String) -> String {
    format!("The key was not deleted: {problem}. Unlock the password storage and try again.")
}

fn keeper(program: &Path, action: &str, place: &str) -> Command {
    let mut command = Command::new(program);
    command.arg(action);
    if action == "store" {
        command.arg(format!("--label={}", label_for(place)));
    }
    command.args(["application", "life", "place", place]);
    command
}

fn clear(program: &Path, place: &str) -> Result<(), String> {
    let cleared = keeper(program, "clear", place).stdin(Stdio::null()).stdout(Stdio::null()).output();
    let cleared = cleared.map_err(|_| NO_KEEPER.to_owned())?;
    match cleared.status.success() {
        true => Ok(()),
        false => Err(reason(&String::from_utf8_lossy(&cleared.stderr))),
    }
}

fn keep(program: &Path, place: &str, key: &Secret) -> Result<(), String> {
    let mut child = keeper(program, "store", place)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| NO_KEEPER.to_owned())?;
    let written = child.stdin.take().map(|mut input| input.write_all(key.reveal().as_bytes()));
    let done = child.wait_with_output().map_err(|error| error.to_string())?;
    if done.status.success() && matches!(written, Some(Ok(()))) {
        return Ok(());
    }
    Err(reason(&String::from_utf8_lossy(&done.stderr)))
}

fn reason(complaint: &str) -> String {
    let complaint = complaint.trim();
    let complaint =
        complaint.strip_prefix(KEEPER).map_or(complaint, |rest| rest.trim_start_matches([':', ' ']));
    match complaint {
        "" => LOCKED.to_owned(),
        _ if complaint.contains(STORAGE_SERVICE) => {
            "no password storage is running on this computer".to_owned()
        }
        _ => complaint.trim_end_matches('.').to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_save_is_explained_in_plain_words() {
        let missing =
            "secret-tool: Error calling StartServiceByName for org.freedesktop.secrets: Timeout was reached";
        assert_eq!(reason(missing), "no password storage is running on this computer");
        assert_eq!(reason("secret-tool: Cannot create an item.\n"), "Cannot create an item");
        assert_eq!(reason(""), "the password storage is locked");
    }

    #[test]
    fn a_key_never_shows_itself_whole() {
        let key = Secret::new(" sk-test-1234567890abcd\n").unwrap();
        assert_eq!(key.reveal(), "sk-test-1234567890abcd");
        assert_eq!(key.hint(), "••••••••abcd");
        assert_eq!(format!("{key:?}"), "Secret");
        assert_eq!(Secret::new("short").unwrap().hint(), "••••••••");
        assert_eq!(Secret::new("  "), None);
    }

    #[test]
    fn the_password_storage_names_what_a_key_is_for() {
        assert_eq!(label_for(crate::garmin::PLACE), "Life key for Garmin Connect");
        assert_eq!(label_for("api.openai.com"), "Life assistant key for api.openai.com");
    }

    #[test]
    fn keys_of_different_places_stay_apart() {
        let keys = Keys::in_memory();
        keys.save("api.openai.com", Secret::new("one").unwrap()).unwrap();
        assert_eq!(keys.find("openrouter.ai"), None);
        assert_eq!(keys.find("api.openai.com").unwrap().reveal(), "one");
        assert_eq!(keys.forget("api.openai.com"), Ok(Forgotten::Gone));
        assert_eq!(keys.find("api.openai.com"), None);
        assert_eq!(keys.forget("api.openai.com"), Ok(Forgotten::NotSeen));
    }

    #[test]
    fn a_key_that_stays_is_never_told_as_gone() {
        let keys = Keys::Keeper(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/stub-secret-tool").into());
        let told = |place: &str| keys.forget(place).unwrap_err();
        assert!(told("silently.kept").contains("not deleted: the password storage is locked"));
        assert!(told("loudly.kept").contains("not deleted: Cannot delete"));
        assert_eq!(keys.forget("unseen"), Ok(Forgotten::NotSeen));
        assert!(keys.forget_the_shown("unseen").unwrap_err().contains("it may be locked"));
        let missing = Keys::Keeper("/no/such/keeper".into());
        assert!(missing.forget("silently.kept").unwrap_err().contains("no password storage"));
    }
}
