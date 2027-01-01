use life_core::Result;
use life_core::location::{locked, private_folder, replace_private_file};
use std::fs;
use std::path::{Path, PathBuf};

const LINES: &str = "said.jsonl";
const DRAFT: &str = "draft.txt";
const LOCK: &str = "said.lock";
pub const MOST_LINES: usize = 200;

#[derive(Debug, Default)]
pub struct Typed {
    folder: Option<PathBuf>,
    lines: Vec<String>,
    at: Option<usize>,
    before: String,
}

impl Typed {
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        let folder = folder.into();
        Self { lines: read(&folder), folder: Some(folder), ..Self::default() }
    }

    pub fn add(&mut self, line: &str) -> Result<()> {
        self.leave();
        push(&mut self.lines, line);
        let Some(folder) = &self.folder else { return Ok(()) };
        private_folder(folder)?;
        let _lock = locked(&folder.join(LOCK))?;
        let mut all = read(folder);
        push(&mut all, line);
        let text: String = all.iter().map(|line| format!("{}\n", serde_json::json!(line))).collect();
        replace_private_file(folder, LINES, &text)
    }

    pub fn earlier(&mut self, now: &str) -> Option<String> {
        let at = self.at.unwrap_or(self.lines.len()).checked_sub(1)?;
        if self.at.replace(at).is_none() {
            now.clone_into(&mut self.before);
        }
        self.lines.get(at).cloned()
    }

    pub fn later(&mut self) -> Option<String> {
        let at = self.at? + 1;
        if let Some(line) = self.lines.get(at) {
            self.at = Some(at);
            return Some(line.clone());
        }
        self.at = None;
        Some(std::mem::take(&mut self.before))
    }

    pub fn follow(&mut self, text: &str) {
        if self.at.is_some_and(|at| self.lines.get(at).is_none_or(|line| line != text)) {
            self.leave();
        }
    }

    pub fn leave(&mut self) {
        self.at = None;
        self.before.clear();
    }

    pub fn draft(&self) -> String {
        let path = self.folder.as_ref().map(|folder| folder.join(DRAFT));
        path.and_then(|path| fs::read_to_string(path).ok()).unwrap_or_default()
    }

    pub fn keep_draft(&self, text: &str) -> Result<()> {
        let Some(folder) = &self.folder else { return Ok(()) };
        if text == self.draft() {
            return Ok(());
        }
        private_folder(folder)?;
        replace_private_file(folder, DRAFT, text)
    }
}

fn push(lines: &mut Vec<String>, line: &str) {
    if lines.last().is_none_or(|last| last != line) {
        lines.push(line.to_owned());
    }
    lines.drain(..lines.len().saturating_sub(MOST_LINES));
}

fn read(folder: &Path) -> Vec<String> {
    let bytes = fs::read(folder.join(LINES)).unwrap_or_default();
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = text.lines().filter_map(|line| serde_json::from_str(line).ok()).collect();
    lines.drain(..lines.len().saturating_sub(MOST_LINES));
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    #[test]
    fn the_last_two_hundred_lines_of_two_windows_are_there_again_and_only_for_the_person() {
        let folder = TempDir::new().unwrap();
        let place = folder.path().join("assistant");
        let (mut left, mut right) = (Typed::in_folder(&place), Typed::in_folder(&place));
        for number in 0..150 {
            left.add(&format!("left {number}\nsecond")).unwrap();
            right.add(&format!("right {number}")).unwrap();
            right.add(&format!("right {number}")).unwrap();
        }
        assert_eq!(left.lines.len(), 150);
        let mut next = Typed::in_folder(&place);
        assert_eq!(next.lines.len(), MOST_LINES);
        assert_eq!(next.earlier("").as_deref(), Some("right 149"));
        assert_eq!(next.earlier("").as_deref(), Some("left 149\nsecond"));
        next.keep_draft("half a thought").unwrap();
        for file in [LINES, DRAFT] {
            assert_eq!(fs::metadata(place.join(file)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(Typed::in_folder(&place).draft(), "half a thought");
    }

    #[test]
    fn walking_through_earlier_lines_ends_at_what_was_being_typed() {
        let mut typed = Typed::default();
        assert!(typed.earlier("now").is_none() && typed.later().is_none());
        for line in ["one", "two"] {
            typed.add(line).unwrap();
        }
        let back: Vec<_> = (0..3).map(|_| typed.earlier("now")).collect();
        assert_eq!(back, [Some("two".to_owned()), Some("one".to_owned()), None]);
        assert_eq!(
            [typed.later(), typed.later(), typed.later()],
            [Some("two".to_owned()), Some("now".to_owned()), None]
        );
    }
}
