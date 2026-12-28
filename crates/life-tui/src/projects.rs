use crate::managers::Manager;
use crate::page::Page;
use crate::screen::{RowId, Screen};
use jiff::Timestamp;
use life_core::files::{FileNow, FileType, Found, look_into, path_from_text, text_of_path};
use life_core::filter::Filter;
use life_core::project::{Attachment, Project};
use life_core::today::{Entry, EntryType};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

const FILES_AT_FIRST: usize = 8;
const TASKS_AT_FIRST: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceNow {
    Missing,
    File,
    Folder { files: usize, latest: Option<Timestamp> },
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Contents {
    pub paths: Vec<String>,
    pub is_cut: bool,
    places: BTreeMap<String, PlaceNow>,
    groups: BTreeMap<FileType, Vec<FileNow>>,
}

impl Contents {
    pub fn read(paths: Vec<String>, home: &Path) -> Self {
        let mut contents = Self::default();
        let mut known: HashSet<PathBuf> = HashSet::new();
        for path in &paths {
            let found = look_into(&path_from_text(path, home));
            let place = match &found {
                Found::Missing => PlaceNow::Missing,
                Found::File(_) => PlaceNow::File,
                Found::Folder { files, is_cut } => {
                    contents.is_cut |= is_cut;
                    PlaceNow::Folder { files: files.len(), latest: files.first().map(|file| file.changed) }
                }
            };
            contents.places.insert(path.clone(), place);
            for file in found.files().iter().filter(|file| known.insert(file.path.clone())) {
                contents.groups.entry(file.file_type).or_default().push(file.clone());
            }
        }
        for files in contents.groups.values_mut() {
            files.sort_by(|one, other| {
                (Reverse(one.changed), &one.path).cmp(&(Reverse(other.changed), &other.path))
            });
        }
        contents.paths = paths;
        contents
    }

    pub fn place(&self, path: &str) -> Option<PlaceNow> {
        self.places.get(path).copied()
    }

    pub fn of(&self, file_type: FileType) -> &[FileNow] {
        self.groups.get(&file_type).map_or(&[], Vec::as_slice)
    }

    pub fn total(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }

    pub fn file(&self, path: &Path) -> Option<&FileNow> {
        self.of(FileType::of(path)).iter().find(|file| file.path == path)
    }

    pub fn latest(&self, most: usize) -> Vec<&FileNow> {
        let mut latest: Vec<&FileNow> =
            self.groups.values().flat_map(|files| files.iter().take(most)).collect();
        latest.sort_by_key(|file| Reverse(file.changed));
        latest.truncate(most);
        latest
    }
}

#[derive(Clone, Debug, Default)]
pub struct ProjectsPage {
    pub home: PathBuf,
    pub manager: Option<Manager>,
    which: Option<String>,
    contents: BTreeMap<String, Contents>,
    fresh: BTreeSet<String>,
    unfolded: BTreeSet<FileType>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Gap,
    Heading { title: &'static str, count: usize },
    Row(RowId),
}

impl ProjectsPage {
    pub fn choose(&mut self, list: &str) {
        if self.which.as_deref() != Some(list) {
            self.which = Some(list.to_owned());
            self.unfolded.clear();
        }
    }

    pub fn fold(&mut self, file_type: FileType) {
        if !self.unfolded.remove(&file_type) {
            self.unfolded.insert(file_type);
        }
    }

    pub fn is_unfolded(&self, file_type: FileType) -> bool {
        self.unfolded.contains(&file_type)
    }

    pub fn grow_stale(&mut self) {
        self.fresh.clear();
    }

    pub fn put(&mut self, list: String, contents: Contents) {
        self.fresh.insert(list.clone());
        self.contents.insert(list, contents);
    }

    pub fn path_of(&self, attachment: &Attachment) -> PathBuf {
        path_from_text(&attachment.path, &self.home)
    }

    pub fn text_of(&self, path: &Path) -> String {
        text_of_path(path, &self.home)
    }
}

fn paths_of(project: &Project) -> Vec<String> {
    project.attachments.iter().map(|attachment| attachment.path.clone()).collect()
}

impl Screen {
    pub fn is_on_projects(&self) -> bool {
        self.page == Page::Projects && !self.is_focused
    }

    pub fn project(&self) -> Option<&Project> {
        let projects = &self.data.projects;
        let chosen = self.projects.which.as_ref().and_then(|list| projects.get(list));
        chosen.or(projects.all.first())
    }

    pub fn contents(&self) -> Option<&Contents> {
        self.projects.contents.get(&self.project()?.list)
    }

    pub fn wants_a_look(&self) -> Option<(String, Vec<String>)> {
        let project = self.project().filter(|project| self.is_on_projects() && project.has_files())?;
        let paths = paths_of(project);
        let is_known = self.projects.fresh.contains(&project.list)
            && self.contents().is_some_and(|contents| contents.paths == paths);
        (!is_known).then(|| (project.list.clone(), paths))
    }

    pub fn attachment(&self, reference: &str) -> Option<&Attachment> {
        self.data.projects.holding(reference).map(|(_, attachment)| attachment)
    }

    pub fn attachment_of(&self, path: &Path) -> Option<&Attachment> {
        let attachments = &self.project()?.attachments;
        attachments.iter().find(|attachment| self.projects.path_of(attachment) == path)
    }

    pub fn file(&self, path: &Path) -> Option<&FileNow> {
        self.contents()?.file(path)
    }

    pub fn tasks_of(&self, list: &str) -> Vec<&Entry> {
        let is_own = |entry: &&Entry| {
            entry.list.as_deref() == Some(list) && entry.entry_type == EntryType::Task && entry.is_open_task()
        };
        let mut tasks: Vec<&Entry> = self.data.tasks.open.iter().filter(is_own).collect();
        tasks.sort_by_key(|task| {
            let priority = task.priority.map_or(u8::MAX, |priority| priority as u8);
            (task.day.is_none(), task.day, priority, task.order.clone())
        });
        tasks
    }

    pub fn project_rows(&self) -> Vec<RowId> {
        self.data.projects.all.iter().map(|project| RowId::Project(project.list.clone())).collect()
    }

    pub fn project_lines(&self) -> Vec<Line> {
        let Some(project) = self.project() else { return Vec::new() };
        let mut lines = Vec::new();
        let mut group = |title: &'static str, count: usize, rows: Vec<RowId>| {
            if !rows.is_empty() {
                if !lines.is_empty() {
                    lines.push(Line::Gap);
                }
                lines.push(Line::Heading { title, count });
                lines.extend(rows.into_iter().map(Line::Row));
            }
        };
        let tasks = self.tasks_of(&project.list);
        let first = tasks.iter().take(TASKS_AT_FIRST).map(|task| RowId::Entry(task.reference.clone()));
        let more = (tasks.len() > TASKS_AT_FIRST).then(|| RowId::List(Filter::List(project.list.clone())));
        group("To do", tasks.len(), first.chain(more).collect());
        let contents = self.contents();
        let is_a_file = |attachment: &&Attachment| {
            contents.and_then(|contents| contents.place(&attachment.path)) == Some(PlaceNow::File)
        };
        let folders: Vec<RowId> = project
            .attachments
            .iter()
            .filter(|attachment| !is_a_file(attachment))
            .map(|attachment| RowId::Attachment(attachment.reference.clone()))
            .collect();
        group("Folders", folders.len(), folders);
        for file_type in FileType::ALL {
            let files = contents.map_or(&[][..], |contents| contents.of(file_type));
            let at_first = if file_type == FileType::Other { 0 } else { FILES_AT_FIRST };
            let is_long = files.len() > at_first;
            let is_whole =
                self.projects.is_unfolded(file_type) || files.len() == at_first + 1 && at_first > 0;
            let shown = files.iter().take(if is_whole { files.len() } else { at_first });
            let rows = shown.map(|file| RowId::File(file.path.clone()));
            let turns = is_long && (!is_whole || self.projects.is_unfolded(file_type));
            let more = turns.then_some(RowId::MoreFiles(file_type));
            group(file_type.title(), files.len(), rows.chain(more).collect());
        }
        lines
    }

    pub fn rows_of_project(&self) -> Vec<RowId> {
        let row = |line| match line {
            Line::Row(id) => Some(id),
            Line::Gap | Line::Heading { .. } => None,
        };
        self.project_lines().into_iter().filter_map(row).collect()
    }

    pub fn hidden_files(&self, file_type: FileType) -> usize {
        let files = self.contents().map_or(0, |contents| contents.of(file_type).len());
        let at_first = if file_type == FileType::Other { 0 } else { FILES_AT_FIRST };
        files.saturating_sub(at_first)
    }

    pub fn hidden_tasks(&self) -> usize {
        let tasks = self.project().map_or(0, |project| self.tasks_of(&project.list).len());
        tasks.saturating_sub(TASKS_AT_FIRST)
    }

    pub fn is_among_projects(&self) -> bool {
        matches!(self.selected(), None | Some(RowId::Project(_)))
    }

    pub fn put_contents(&mut self, list: String, contents: Contents) {
        let before = self.rows();
        let place = self.selected().and_then(|selected| before.iter().position(|row| row == selected));
        self.projects.put(list, contents);
        if self.is_on_projects() {
            self.stand_near(place);
        }
    }

    pub fn space_does_on_projects(&self, id: &RowId) -> Option<&'static str> {
        Some(match id {
            RowId::Project(_) => "go in",
            RowId::File(_) | RowId::Attachment(_) => "open",
            RowId::MoreFiles(file_type) if self.projects.is_unfolded(*file_type) => "show fewer",
            RowId::MoreFiles(_) | RowId::List(_) => "show all",
            _ => return None,
        })
    }

    pub fn hints_on_projects(&self) -> Vec<(&'static str, &'static str)> {
        let mut hints = vec![("?", "all keys"), ("a", "add")];
        match self.selected() {
            None => return hints,
            Some(RowId::Project(_)) => hints.extend([("Enter", "go in"), ("+", "attach")]),
            Some(RowId::Entry(_)) => {
                hints.extend([("Space", "done"), (">", "tomorrow"), ("f", "focus"), ("h", "projects")]);
                return hints;
            }
            Some(id) => {
                let does = self.space_does_on_projects(id).unwrap_or("open");
                hints.extend([("Enter", does), ("+", "attach")]);
            }
        }
        hints.push(("y", self.projects.manager.map_or("its folder", |manager| manager.name)));
        hints.extend([("o", "Obsidian"), ("gl", "its tasks")]);
        match self.selected() {
            Some(RowId::Project(_)) => {
                hints.extend([("i", "rename"), ("p", "color"), ("dd", "archive or delete")]);
            }
            Some(RowId::Attachment(_)) => hints.extend([("dd", "take off"), ("h", "projects")]),
            _ => hints.push(("h", "projects")),
        }
        hints
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn a_file_in_two_attached_places_is_counted_once() {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join("Blog/photos")).unwrap();
        for name in ["Blog/plan.csv", "Blog/photos/a.jpg", "Blog/photos/b.jpg", "other.csv"] {
            fs::write(home.path().join(name), "x").unwrap();
        }
        let paths = ["~/Blog", "~/Blog/photos", "~/other.csv", "~/gone"].map(str::to_owned).to_vec();
        let contents = Contents::read(paths, home.path());
        assert_eq!((contents.total(), contents.of(FileType::Photo).len()), (4, 2));
        assert_eq!(contents.of(FileType::Table).len(), 2);
        let files = |path: &str| match contents.place(path) {
            Some(PlaceNow::Folder { files, .. }) => Some(files),
            _ => None,
        };
        assert_eq!((files("~/Blog"), files("~/Blog/photos")), (Some(3), Some(2)));
        assert_eq!(contents.place("~/other.csv"), Some(PlaceNow::File));
        assert_eq!(contents.place("~/gone"), Some(PlaceNow::Missing));
        assert_eq!(contents.latest(3).len(), 3);
        assert!(contents.file(&home.path().join("other.csv")).is_some());
    }
}
