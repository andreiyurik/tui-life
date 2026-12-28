use life_core::files::name_of;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

const NOTES: &[&str] = &["md", "canvas", "base"];

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Vault {
    #[serde(skip)]
    pub id: String,
    pub path: PathBuf,
    #[serde(rename = "open", default)]
    is_open: bool,
    #[serde(rename = "ts", default)]
    opened_at: u64,
}

#[derive(Deserialize)]
struct Known {
    #[serde(default)]
    vaults: BTreeMap<String, Vault>,
}

impl Vault {
    pub fn new(id: &str, path: impl Into<PathBuf>) -> Self {
        Self { id: id.to_owned(), path: path.into(), is_open: true, opened_at: 0 }
    }

    pub fn name(&self) -> String {
        name_of(&self.path)
    }

    pub fn link(&self) -> String {
        format!("obsidian://open?vault={}", encoded(&self.id))
    }
}

pub fn vaults(config: &Path) -> Vec<Vault> {
    let text = fs::read_to_string(config.join("obsidian/obsidian.json")).unwrap_or_default();
    let known = serde_json::from_str::<Known>(&text).map(|known| known.vaults).unwrap_or_default();
    let mut vaults: Vec<Vault> = known.into_iter().map(|(id, vault)| Vault { id, ..vault }).collect();
    vaults.sort_by_key(|vault| std::cmp::Reverse((vault.is_open, vault.opened_at)));
    vaults
}

pub fn vault_of<'a>(vaults: &'a [Vault], path: &Path) -> Option<&'a Vault> {
    let holding = vaults.iter().filter(|vault| path.starts_with(&vault.path));
    holding.max_by_key(|vault| vault.path.components().count())
}

pub fn link_to_note(vaults: &[Vault], path: &Path) -> Option<String> {
    let ending = path.extension()?.to_str()?.to_lowercase();
    vault_of(vaults, path).filter(|_| NOTES.contains(&ending.as_str()))?;
    Some(format!("obsidian://open?path={}", encoded(&path.to_string_lossy())))
}

fn encoded(text: &str) -> String {
    let one = |byte: u8| match byte {
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => char::from(byte).to_string(),
        byte => format!("%{byte:02X}"),
    };
    text.bytes().map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_open_vault_comes_first_and_a_note_opens_by_its_path() {
        let config = tempfile::tempdir().unwrap();
        fs::create_dir(config.path().join("obsidian")).unwrap();
        let text = r#"{"vaults": {
            "aa": {"path": "/home/me/Old", "ts": 9},
            "bb": {"path": "/home/me/My life", "ts": 5, "open": true}
        }, "cli": true}"#;
        fs::write(config.path().join("obsidian/obsidian.json"), text).unwrap();
        let vaults = vaults(config.path());
        assert_eq!(vaults[0].name(), "My life");
        assert_eq!(vaults[0].link(), "obsidian://open?vault=bb");
        let link = |path: &str| link_to_note(&vaults, Path::new(path));
        assert_eq!(
            link("/home/me/My life/Блог.md").unwrap(),
            "obsidian://open?path=%2Fhome%2Fme%2FMy%20life%2F%D0%91%D0%BB%D0%BE%D0%B3.md"
        );
        assert_eq!((link("/home/me/My life/a.pdf"), link("/home/me/note.md")), (None, None));
        assert!(super::vaults(Path::new("/nowhere")).is_empty());
    }
}
