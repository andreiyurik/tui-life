use std::collections::BTreeMap;
use std::env;
use std::fmt;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::{Mutex, PoisonError};

const KEEPER: &str = "secret-tool";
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
    Keyring,
    Memory(Mutex<BTreeMap<String, Secret>>),
}

pub fn variable_for(place: &str) -> Option<&'static str> {
    VARIABLES.iter().find(|(known, _)| *known == place).map(|(_, variable)| *variable)
}

impl Keys {
    pub fn in_memory() -> Self {
        Self::Memory(Mutex::default())
    }

    pub fn saved(&self, place: &str) -> Option<Secret> {
        match self {
            Self::Keyring => {
                let found =
                    keeper("lookup", place).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
                found.status.success().then(|| Secret::new(&String::from_utf8_lossy(&found.stdout)))?
            }
            Self::Memory(keys) => keys.lock().unwrap_or_else(PoisonError::into_inner).get(place).cloned(),
        }
    }

    pub fn find(&self, place: &str) -> Option<Secret> {
        let from_variable = || match self {
            Self::Keyring => Secret::new(&env::var(variable_for(place)?).ok()?),
            Self::Memory(_) => None,
        };
        self.saved(place).or_else(from_variable)
    }

    pub fn save(&self, place: &str, key: Secret) -> Result<(), String> {
        match self {
            Self::Keyring => keep(place, &key).map_err(|problem| {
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

    pub fn forget(&self, place: &str) {
        match self {
            Self::Keyring => {
                let _ = keeper("clear", place).stdin(Stdio::null()).stderr(Stdio::null()).status();
            }
            Self::Memory(keys) => {
                keys.lock().unwrap_or_else(PoisonError::into_inner).remove(place);
            }
        }
    }
}

fn label_for(place: &str) -> String {
    let known = LABELS.iter().find(|(known, _)| *known == place);
    known.map_or_else(|| format!("Life assistant key for {place}"), |(_, label)| (*label).to_owned())
}

fn keeper(action: &str, place: &str) -> Command {
    let mut command = Command::new(KEEPER);
    command.arg(action);
    if action == "store" {
        command.arg(format!("--label={}", label_for(place)));
    }
    command.args(["application", "life", "place", place]);
    command
}

fn keep(place: &str, key: &Secret) -> Result<(), String> {
    let mut child = keeper("store", place)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "this computer has no password storage for it (secret-tool)".to_owned())?;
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
        "" => "the password storage is locked".to_owned(),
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
        keys.forget("api.openai.com");
        assert_eq!(keys.find("api.openai.com"), None);
    }
}
