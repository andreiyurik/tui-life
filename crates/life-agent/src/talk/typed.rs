use super::repeat::Returned;
use life_core::Result;
use life_core::location::{locked, private_folder, replace_private_file};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const LINES: &str = "said.jsonl";
const DRAFT: &str = "draft.txt";
const RETURNED: &str = "returned.json";
const LOCK: &str = "said.lock";
pub const MOST_LINES: usize = 200;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Draft {
    pub text: String,
    pub returned: Option<Returned>,
}

impl From<String> for Draft {
    fn from(text: String) -> Self {
        Self { text, returned: None }
    }
}

#[derive(Debug, Default)]
pub struct Typed {
    folder: Option<PathBuf>,
    lines: Vec<String>,
    at: Option<usize>,
    before: Draft,
    draft_of_this_window: Draft,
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

    pub fn earlier(&mut self, now: Draft) -> Option<Draft> {
        let at = self.at.unwrap_or(self.lines.len()).checked_sub(1)?;
        if self.at.replace(at).is_none() {
            self.before = now;
        }
        self.lines.get(at).cloned().map(Draft::from)
    }

    pub fn later(&mut self) -> Option<Draft> {
        let at = self.at? + 1;
        if let Some(line) = self.lines.get(at) {
            self.at = Some(at);
            return Some(Draft::from(line.clone()));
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
        self.before = Draft::default();
    }

    fn draft_on_the_disk(&self) -> String {
        let path = self.folder.as_ref().map(|folder| folder.join(DRAFT));
        path.and_then(|path| fs::read_to_string(path).ok()).unwrap_or_default()
    }

    fn returned_on_the_disk(&self, text: &str) -> Option<Returned> {
        let bytes = fs::read(self.folder.as_ref()?.join(RETURNED)).ok()?;
        let draft: Draft = serde_json::from_slice(&bytes).ok()?;
        draft.returned.filter(|_| draft.text == text)
    }

    pub fn take_up_the_draft(&mut self) -> Draft {
        let text = self.draft_on_the_disk();
        let returned = self.returned_on_the_disk(&text);
        self.draft_of_this_window = Draft { text, returned };
        self.draft_of_this_window.clone()
    }

    pub fn keep_draft(&mut self, draft: Draft) -> Result<()> {
        let Some(folder) = &self.folder else { return Ok(()) };
        if draft == self.draft_of_this_window {
            return Ok(());
        }
        let on_the_disk = self.draft_on_the_disk();
        let is_anothers = on_the_disk != self.draft_of_this_window.text;
        if !(draft.text.is_empty() && is_anothers) {
            private_folder(folder)?;
            keep_what_was_returned(folder, &draft)?;
            if draft.text != on_the_disk {
                replace_private_file(folder, DRAFT, &draft.text)?;
            }
        }
        self.draft_of_this_window = draft;
        Ok(())
    }
}

fn keep_what_was_returned(folder: &Path, draft: &Draft) -> Result<()> {
    if draft.returned.is_none() && !folder.join(RETURNED).exists() {
        return Ok(());
    }
    replace_private_file(folder, RETURNED, &serde_json::json!(draft).to_string())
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

    fn plain(text: &str) -> Draft {
        Draft::from(text.to_owned())
    }

    #[test]
    fn what_was_returned_lives_only_with_its_own_draft() {
        let folder = TempDir::new().unwrap();
        let back = |text: &str| Draft {
            returned: Some(Returned::new(vec![text.to_owned()], vec!["one".to_owned()])),
            ..plain(text)
        };
        let again = || Typed::in_folder(folder.path()).take_up_the_draft();
        let mut typed = Typed::in_folder(folder.path());
        typed.keep_draft(back("Pack")).unwrap();
        assert_eq!(again(), back("Pack"));
        typed.keep_draft(plain("Pack")).unwrap();
        assert_eq!(again(), plain("Pack"), "the same words without what was returned");
        typed.keep_draft(back("Pack")).unwrap();
        typed.keep_draft(plain("")).unwrap();
        typed.keep_draft(plain("Pack")).unwrap();
        assert_eq!(again(), plain("Pack"));
        typed.keep_draft(back("Pack")).unwrap();
        fs::write(folder.path().join(DRAFT), "Another window").unwrap();
        assert_eq!(again(), plain("Another window"));
    }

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
        assert_eq!(next.earlier(plain("")), Some(plain("right 149")));
        assert_eq!(next.earlier(plain("")), Some(plain("left 149\nsecond")));
        next.keep_draft(plain("half a thought")).unwrap();
        for file in [LINES, DRAFT] {
            assert_eq!(fs::metadata(place.join(file)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        assert_eq!(Typed::in_folder(&place).take_up_the_draft(), plain("half a thought"));
    }

    #[test]
    fn a_window_that_changed_nothing_leaves_the_newer_draft_of_another() {
        let folder = TempDir::new().unwrap();
        Typed::in_folder(folder.path()).keep_draft(plain("old")).unwrap();
        let (mut left, mut right) = (Typed::in_folder(folder.path()), Typed::in_folder(folder.path()));
        assert_eq!([left.take_up_the_draft(), right.take_up_the_draft()], [plain("old"), plain("old")]);
        left.keep_draft(plain("a long thought")).unwrap();
        right.keep_draft(plain("old")).unwrap();
        assert_eq!(right.draft_on_the_disk(), "a long thought");
        right.keep_draft(plain("")).unwrap();
        assert_eq!(right.draft_on_the_disk(), "a long thought", "what another wrote is not emptied");
        right.keep_draft(plain("typed later")).unwrap();
        assert_eq!(left.draft_on_the_disk(), "typed later");
    }

    #[test]
    fn walking_through_earlier_lines_ends_at_what_was_being_typed() {
        let mut typed = Typed::default();
        let now = Draft {
            returned: Some(Returned::new(vec!["now".to_owned()], vec!["one".to_owned()])),
            ..plain("now")
        };
        assert!(typed.earlier(now.clone()).is_none() && typed.later().is_none());
        for line in ["one", "two"] {
            typed.add(line).unwrap();
        }
        let back: Vec<_> = (0..3).map(|_| typed.earlier(now.clone())).collect();
        assert_eq!(back, [Some(plain("two")), Some(plain("one")), None]);
        assert_eq!([typed.later(), typed.later(), typed.later()], [Some(plain("two")), Some(now), None]);
    }
}
