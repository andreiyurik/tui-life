use crate::desk::Zone;
use crate::managers::Manager;
use crate::page::Page;
use crate::preview::{Preview, can_be_shown};
use crate::screen::{RowId, Screen};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use life_core::files::{FileNow, FileType, Found, look_into, path_from_text, text_of_path};
use life_core::goal::GoalNow;
use life_core::project::{Attachment, Project};
use life_core::today::{Entry, EntryType};
use life_core::versions::{Family, families};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

const FILES_AT_FIRST: usize = 200;
const MOST_PILES: usize = 3;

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
    families: BTreeMap<FileType, Vec<Family>>,
    by_change: Vec<(FileType, usize)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Version {
    Newest { older: usize },
    Older,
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
        contents.paths = paths;
        contents.in_order()
    }

    fn in_order(mut self) -> Self {
        for (file_type, files) in &mut self.groups {
            files.sort_by(|one, other| {
                (Reverse(one.changed), &one.path).cmp(&(Reverse(other.changed), &other.path))
            });
            self.families.insert(*file_type, families(files));
        }
        let places = self.families.iter().filter(|(file_type, _)| **file_type != FileType::Other);
        let places = places.flat_map(|(file_type, all)| (0..all.len()).map(|at| (*file_type, at)));
        let mut by_change: Vec<(FileType, usize)> = places.collect();
        let changed = |(file_type, at): &(FileType, usize)| {
            self.of(*file_type)[self.families(*file_type)[*at].newest].changed
        };
        by_change.sort_by_key(|place| Reverse(changed(place)));
        self.by_change = by_change;
        self
    }

    fn together<'a>(all: impl Iterator<Item = &'a Self>) -> Self {
        let mut together = Self::default();
        let mut known: HashSet<&Path> = HashSet::new();
        for contents in all {
            together.is_cut |= contents.is_cut;
            for (file_type, files) in &contents.groups {
                let new = files.iter().filter(|file| known.insert(&file.path)).cloned();
                together.groups.entry(*file_type).or_default().extend(new);
            }
        }
        together.in_order()
    }

    pub fn families(&self, file_type: FileType) -> &[Family] {
        self.families.get(&file_type).map_or(&[], Vec::as_slice)
    }

    fn family(&self, path: &Path) -> Option<(&[FileNow], &Family, Version)> {
        let files = self.of(FileType::of(path));
        let is_it = |at: &usize| files[*at].path == path;
        self.families(FileType::of(path)).iter().find_map(|family| {
            if is_it(&family.newest) {
                Some((files, family, Version::Newest { older: family.older.len() }))
            } else {
                family.older.iter().any(is_it).then_some((files, family, Version::Older))
            }
        })
    }

    pub fn version(&self, path: &Path) -> Version {
        self.family(path).map_or(Version::Newest { older: 0 }, |(.., version)| version)
    }

    pub fn newest_of(&self, path: &Path) -> Option<&FileNow> {
        self.family(path).map(|(files, family, _)| &files[family.newest])
    }

    pub fn newest(&self) -> impl Iterator<Item = &FileNow> {
        self.families.iter().flat_map(|(file_type, families)| {
            let files = self.of(*file_type);
            families.iter().map(|family| &files[family.newest])
        })
    }

    pub fn place(&self, path: &str) -> Option<PlaceNow> {
        self.places.get(path).copied()
    }

    pub fn of(&self, file_type: FileType) -> &[FileNow] {
        self.groups.get(&file_type).map_or(&[], Vec::as_slice)
    }

    pub fn is_nowhere(&self) -> bool {
        !self.places.is_empty() && self.places.values().all(|place| *place == PlaceNow::Missing)
    }

    pub fn total(&self) -> usize {
        self.groups.values().map(Vec::len).sum()
    }

    pub fn file(&self, path: &Path) -> Option<&FileNow> {
        self.of(FileType::of(path)).iter().find(|file| file.path == path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Chosen {
    Project(String),
    All(FileType),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Previewed {
    pub path: PathBuf,
    pub changed: Timestamp,
    pub shown: Preview,
}

#[derive(Clone, Debug, Default)]
pub struct ProjectsPage {
    pub home: PathBuf,
    pub manager: Option<Manager>,
    pub preview: Option<Previewed>,
    pub is_large: bool,
    pub scrolled: (usize, usize),
    chosen: Option<Chosen>,
    contents: BTreeMap<String, Contents>,
    everything: Contents,
    fresh: BTreeSet<String>,
    unfolded: BTreeSet<FileType>,
    with_versions: BTreeSet<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    Gap,
    Heading(String),
    Row(RowId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Section {
    pub title: String,
    pub rows: Vec<RowId>,
}

fn put_group(lines: &mut Vec<Line>, title: &str, rows: Vec<RowId>) {
    if rows.is_empty() {
        return;
    }
    if !lines.is_empty() {
        lines.push(Line::Gap);
    }
    lines.push(Line::Heading(title.into()));
    lines.extend(rows.into_iter().map(Line::Row));
}

pub fn rows_in(lines: Vec<Line>) -> Vec<RowId> {
    let row = |line| match line {
        Line::Row(id) => Some(id),
        Line::Gap | Line::Heading(_) => None,
    };
    lines.into_iter().filter_map(row).collect()
}

impl ProjectsPage {
    fn turn_to(&mut self, chosen: Chosen) {
        if self.chosen.as_ref() != Some(&chosen) {
            self.chosen = Some(chosen);
            self.unfolded.clear();
            self.with_versions.clear();
        }
    }

    pub fn choose(&mut self, list: &str) {
        self.turn_to(Chosen::Project(list.to_owned()));
    }

    pub fn choose_all(&mut self, file_type: FileType) {
        self.turn_to(Chosen::All(file_type));
    }

    pub fn fold(&mut self, file_type: FileType) {
        if !self.unfolded.remove(&file_type) {
            self.unfolded.insert(file_type);
        }
    }

    pub fn is_unfolded(&self, file_type: FileType) -> bool {
        self.unfolded.contains(&file_type)
    }

    pub fn shows_versions_of(&self, newest: &Path) -> bool {
        self.with_versions.contains(newest)
    }

    pub fn grow_stale(&mut self) {
        self.fresh.clear();
    }

    pub fn put(&mut self, list: String, contents: Contents) {
        self.fresh.insert(list.clone());
        self.contents.insert(list, contents);
        self.gather();
    }

    fn gather(&mut self) {
        self.everything = Contents::together(self.contents.values());
    }

    pub fn keep_only(&mut self, projects: &[Project]) {
        let before = self.contents.len();
        self.contents
            .retain(|list, _| projects.iter().any(|project| project.list == *list && project.has_files()));
        if self.contents.len() != before {
            self.gather();
        }
    }

    pub fn everything(&self) -> &Contents {
        &self.everything
    }

    pub fn path_of(&self, attachment: &Attachment) -> PathBuf {
        path_from_text(&attachment.path, &self.home)
    }

    pub fn text_of(&self, path: &Path) -> String {
        text_of_path(path, &self.home)
    }

    pub fn look_closer(&mut self, is_large: bool) {
        self.is_large = is_large;
        self.scrolled = (0, 0);
    }
}

fn paths_of(project: &Project) -> Vec<String> {
    project.attachments.iter().map(|attachment| attachment.path.clone()).collect()
}

impl Screen {
    pub fn is_on_projects(&self) -> bool {
        self.page == Page::Projects && !self.is_focused
    }

    pub fn collection(&self) -> Option<FileType> {
        match self.projects.chosen {
            Some(Chosen::All(file_type)) => self.pile_with(file_type),
            _ => None,
        }
    }

    fn pile_with(&self, file_type: FileType) -> Option<FileType> {
        let piles = self.collections();
        let holds = |pile: &FileType| self.kinds_in(*pile).contains(&file_type);
        piles
            .iter()
            .find(|pile| **pile == file_type)
            .or_else(|| piles.iter().find(|pile| holds(pile)))
            .copied()
    }

    pub fn project(&self) -> Option<&Project> {
        let projects = &self.data.projects;
        match &self.projects.chosen {
            Some(Chosen::All(_)) if self.collection().is_some() => None,
            Some(Chosen::Project(list)) => projects.get(list).or(projects.all.first()),
            _ => projects.all.first(),
        }
    }

    pub fn chosen_row(&self) -> Option<RowId> {
        let project = || self.project().map(|project| RowId::Project(project.list.clone()));
        self.collection().map(RowId::Collection).or_else(project)
    }

    pub fn contents(&self) -> Option<&Contents> {
        match self.collection() {
            Some(_) => Some(&self.projects.everything),
            None => self.projects.contents.get(&self.project()?.list),
        }
    }

    pub fn wants_a_look(&self) -> Option<(String, Vec<String>)> {
        let unseen = |project: &Project| {
            let paths = paths_of(project);
            let known = self.projects.contents.get(&project.list);
            let is_known = self.projects.fresh.contains(&project.list)
                && known.is_some_and(|contents| contents.paths == paths);
            (project.has_files() && !is_known).then(|| (project.list.clone(), paths))
        };
        self.project().and_then(unseen).or_else(|| self.data.projects.all.iter().find_map(unseen))
    }

    pub fn project_with(&self, path: &Path) -> Option<&Project> {
        let holds = |attachment: &Attachment| path.starts_with(self.projects.path_of(attachment));
        self.data.projects.all.iter().find(|project| project.attachments.iter().any(holds))
    }

    pub fn show_file(&mut self, path: &Path) {
        let Some(list) = self.project_with(path).map(|project| project.list.clone()) else { return };
        self.projects.choose(&list);
        let row = RowId::File(path.to_owned());
        if !self.rows_of_project().contains(&row) {
            self.projects.unfolded.insert(FileType::Other);
        }
        self.choose_row(row);
    }

    pub fn wants_a_preview(&self) -> Option<(PathBuf, Timestamp)> {
        let Some(RowId::File(path)) = self.selected().filter(|_| self.is_on_projects()) else { return None };
        let file = self.file(path).filter(|file| can_be_shown(&file.path))?;
        let is_known = self
            .projects
            .preview
            .as_ref()
            .is_some_and(|known| (&known.path, known.changed) == (&file.path, file.changed));
        (!is_known).then(|| (file.path.clone(), file.changed))
    }

    pub fn preview_of(&self, path: &Path) -> Option<&Preview> {
        self.projects.preview.as_ref().filter(|known| known.path == path).map(|known| &known.shown)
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

    fn kinds_by_count(&self) -> Vec<FileType> {
        let everything = &self.projects.everything;
        let is_there =
            |file_type: &FileType| *file_type != FileType::Other && !everything.of(*file_type).is_empty();
        let mut kinds: Vec<FileType> = FileType::ALL.into_iter().filter(is_there).collect();
        kinds.sort_by_key(|file_type| Reverse(everything.of(*file_type).len()));
        kinds
    }

    pub fn collections(&self) -> Vec<FileType> {
        let kinds = self.kinds_by_count();
        let own = if kinds.len() > MOST_PILES { &kinds[..MOST_PILES - 1] } else { &kinds[..] };
        let is_joined = own.len() < kinds.len();
        let has_a_pile =
            |file_type: &FileType| own.contains(file_type) || (is_joined && *file_type == FileType::Other);
        FileType::ALL.into_iter().filter(has_a_pile).collect()
    }

    pub fn kinds_in(&self, pile: FileType) -> Vec<FileType> {
        if pile != FileType::Other {
            return vec![pile];
        }
        let piles = self.collections();
        self.kinds_by_count().into_iter().filter(|file_type| !piles.contains(file_type)).collect()
    }

    pub fn files_in(&self, pile: FileType) -> impl Iterator<Item = &FileNow> {
        self.kinds_in(pile).into_iter().flat_map(|file_type| self.projects.everything.of(file_type))
    }

    pub fn side_lines(&self) -> Vec<Line> {
        let row = |project: &Project| RowId::Project(project.list.clone());
        let (with, without): (Vec<&Project>, Vec<&Project>) =
            self.data.projects.all.iter().partition(|project| project.has_files());
        let mut lines = Vec::new();
        put_group(&mut lines, "Projects", with.into_iter().map(row).collect());
        put_group(&mut lines, "Lists without files", without.into_iter().map(row).collect());
        let collections = self.collections().into_iter().map(RowId::Collection).collect();
        put_group(&mut lines, "From all projects", collections);
        lines
    }

    pub fn project_rows(&self) -> Vec<RowId> {
        rows_in(self.side_lines())
    }

    fn rows_of_family(&self, files: &[FileNow], family: &Family) -> Vec<RowId> {
        let newest = &files[family.newest].path;
        let older = family.older.iter().filter(|_| self.projects.shows_versions_of(newest));
        let paths = std::iter::once(newest).chain(older.map(|at| &files[*at].path));
        paths.map(|path| RowId::File(path.clone())).collect()
    }

    fn collected(&self, file_type: FileType) -> Vec<Section> {
        let contents = &self.projects.everything;
        let kinds = self.kinds_in(file_type);
        let families: Vec<(&[FileNow], &Family)> = contents
            .by_change
            .iter()
            .filter(|(kind, _)| kinds.contains(kind))
            .map(|(kind, at)| (contents.of(*kind), &contents.families(*kind)[*at]))
            .collect();
        let shown = if self.projects.is_unfolded(file_type) { families.len() } else { FILES_AT_FIRST };
        let zone = TimeZone::system();
        let month = |(files, family): &(&[FileNow], &Family)| {
            files[family.newest].changed.to_zoned(zone.clone()).date().first_of_month()
        };
        let mut sections = Vec::new();
        let mut before = 0;
        while let Some(first) = families.get(before).filter(|_| before < shown) {
            let this = month(first);
            let group: Vec<&(&[FileNow], &Family)> =
                families[before..].iter().take_while(|one| month(one) == this).collect();
            let count: usize = group.iter().map(|(_, family)| 1 + family.older.len()).sum();
            let seen = group.iter().take(shown - before);
            let rows = seen.flat_map(|(files, family)| self.rows_of_family(files, family)).collect();
            sections.push(Section { title: format!("{}  {count}", this.strftime("%B %Y")), rows });
            before += group.len();
        }
        if let Some(last) = sections.last_mut().filter(|_| families.len() > FILES_AT_FIRST) {
            last.rows.push(RowId::MoreFiles(file_type));
        }
        sections
    }

    pub fn goals_of_project(&self) -> Vec<&GoalNow> {
        let Some(project) = self.project() else { return Vec::new() };
        let tasks = self.tasks_of(&project.list);
        let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
        for goal in tasks.iter().filter_map(|task| task.goal.as_deref()) {
            *counts.entry(goal).or_default() += 1;
        }
        let open = self.data.today.goals.iter();
        let mut goals: Vec<&GoalNow> =
            open.filter(|goal| counts.contains_key(goal.reference.as_str())).collect();
        goals.sort_by_key(|goal| Reverse(counts[goal.reference.as_str()]));
        goals
    }

    pub fn note_rows(&self) -> Vec<RowId> {
        let Some(project) = self.project() else { return Vec::new() };
        let goals = self.goals_of_project().into_iter().map(|goal| RowId::Goal(goal.reference.clone()));
        let tasks = self.tasks_of(&project.list).into_iter();
        tasks.map(|task| RowId::Entry(task.reference.clone())).chain(goals).collect()
    }

    pub fn lines_of_the_note(&self) -> i32 {
        let rows = self.note_rows();
        let has_goals = matches!(rows.last(), Some(RowId::Goal(_)));
        rows.len() as i32 + i32::from(has_goals)
    }

    pub fn sections(&self) -> Vec<Section> {
        if let Some(file_type) = self.collection() {
            return self.collected(file_type);
        }
        let Some(project) = self.project() else { return Vec::new() };
        let contents = self.contents();
        let is_a_file = |attachment: &&Attachment| {
            contents.and_then(|contents| contents.place(&attachment.path)) == Some(PlaceNow::File)
        };
        let mut rows: Vec<RowId> = project
            .attachments
            .iter()
            .filter(|attachment| !is_a_file(attachment))
            .map(|attachment| RowId::Attachment(attachment.reference.clone()))
            .collect();
        if let Some(contents) = contents {
            let is_unfolded = self.projects.is_unfolded(FileType::Other);
            let shown = if is_unfolded { usize::MAX } else { FILES_AT_FIRST };
            for (file_type, at) in contents.by_change.iter().take(shown) {
                let family = &contents.families(*file_type)[*at];
                rows.extend(self.rows_of_family(contents.of(*file_type), family));
            }
            if is_unfolded {
                let others = contents.of(FileType::Other);
                let families = contents.families(FileType::Other).iter();
                rows.extend(families.flat_map(|family| self.rows_of_family(others, family)));
            }
            if self.hidden_files(FileType::Other) > 0 {
                rows.push(RowId::MoreFiles(FileType::Other));
            }
        }
        vec![Section { title: String::new(), rows }]
    }

    pub fn rows_of_project(&self) -> Vec<RowId> {
        let things = self.sections().into_iter().flat_map(|section| section.rows);
        self.note_rows().into_iter().chain(things).collect()
    }

    pub fn hidden_files(&self, file_type: FileType) -> usize {
        let Some(contents) = self.contents() else { return 0 };
        if self.collection().is_some() {
            let kinds = self.kinds_in(file_type);
            let count = contents.by_change.iter().filter(|(kind, _)| kinds.contains(kind)).count();
            return count.saturating_sub(FILES_AT_FIRST);
        }
        let others = contents.families(file_type).len();
        contents.by_change.len().saturating_sub(FILES_AT_FIRST) + others
    }

    pub fn turn_versions(&mut self) -> bool {
        let Some(RowId::File(path)) = self.selected().cloned() else { return false };
        let Some(newest) = self.contents().and_then(|contents| contents.newest_of(&path)) else {
            return false;
        };
        let newest = newest.path.clone();
        let has_older = self
            .contents()
            .is_some_and(|contents| matches!(contents.version(&newest), Version::Newest { older: 1.. }));
        if has_older {
            if !self.projects.with_versions.remove(&newest) {
                self.projects.with_versions.insert(newest.clone());
            }
            self.choose_row(RowId::File(newest));
        }
        has_older
    }

    pub fn is_among_projects(&self) -> bool {
        matches!(self.selected(), None | Some(RowId::Project(_) | RowId::Collection(_)))
    }

    pub fn near_on_the_desk(&self, place: Option<usize>) -> Option<RowId> {
        let gone = self.selected().filter(|_| self.is_on_projects())?;
        let is_alike = |row: &&RowId| match gone {
            RowId::Entry(_) => matches!(row, RowId::Entry(_)),
            _ => Zone::of(row) == Zone::of(gone),
        };
        let rows = self.rows_of_project();
        let before = self.rows().len() - rows.len();
        let (above, below) = rows.split_at(place?.saturating_sub(before).min(rows.len()));
        let near = below.iter().find(is_alike).or_else(|| above.iter().rfind(is_alike));
        near.cloned().or_else(|| self.chosen_row())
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
            RowId::Project(_) | RowId::Collection(_) => "go in",
            RowId::File(_) if self.projects.is_large => "close",
            RowId::File(_) => "look closer",
            RowId::Attachment(_) => "open",
            RowId::MoreFiles(file_type) if self.projects.is_unfolded(*file_type) => "show fewer",
            RowId::MoreFiles(_) => "show all",
            _ => return None,
        })
    }

    pub fn hints_on_projects(&self) -> Vec<(&'static str, &'static str)> {
        let manager = self.projects.manager.map_or("its folder", |manager| manager.opens());
        if self.shows_a_large_preview() {
            let mut hints = vec![("j k", "next file")];
            match self.selected_preview() {
                Some(Preview::Sheet(_)) => hints.extend([("J K", "scroll"), ("h l", "columns")]),
                Some(Preview::Text(_)) => hints.push(("J K", "scroll")),
                _ => {}
            }
            hints.extend([("Space", "close"), ("Enter", "open"), ("y", manager)]);
            return hints;
        }
        let mut hints = vec![("?", "all keys"), ("a", "add")];
        let chosen = self.selected();
        match chosen {
            None => return hints,
            Some(RowId::Project(_)) => {
                let has = |zone: Zone| self.rows_of_project().iter().any(|row| Zone::of(row) == zone);
                hints[1] = ("a", "add a task");
                hints.push(("Enter", "go in"));
                if has(Zone::Things) {
                    hints.push(("Tab", "files"));
                } else if has(Zone::Note) {
                    hints.push(("Tab", "tasks"));
                }
                hints.push(("+", "attach"));
            }
            Some(RowId::Goal(_)) => {
                hints.extend([("Enter", "open the goal"), ("Esc", "folders")]);
                return hints;
            }
            Some(RowId::Collection(_)) => {
                hints.extend([("Enter", "go in"), ("o", "Obsidian")]);
                return hints;
            }
            Some(RowId::Entry(_)) => {
                hints.extend([("Space", "done"), (">", "tomorrow"), ("f", "focus"), ("Esc", "folders")]);
                return hints;
            }
            Some(RowId::File(path)) => {
                hints.extend([("Space", "look closer"), ("Enter", "open")]);
                let version = self.contents().map(|contents| contents.version(path));
                match version {
                    Some(Version::Newest { older: 1.. }) => hints.push(("z", "older versions")),
                    Some(Version::Older) => hints.push(("z", "fold versions")),
                    _ => {}
                }
            }
            Some(id) => {
                let does = self.space_does_on_projects(id).unwrap_or("open");
                hints.extend([("Enter", does), ("+", "attach")]);
            }
        }
        hints.push(("y", manager));
        hints.push(("o", "Obsidian"));
        if self.collection().is_none() {
            hints.push(("gl", "its tasks"));
        }
        match chosen {
            Some(RowId::Project(_)) => {
                hints.extend([("i", "rename"), ("p", "color"), ("dd", "archive or delete")]);
            }
            Some(RowId::Attachment(_)) => hints.extend([("dd", "take off"), ("Esc", "folders")]),
            _ => hints.push(("Esc", "folders")),
        }
        hints
    }

    pub fn selected_preview(&self) -> Option<&Preview> {
        match self.selected() {
            Some(RowId::File(path)) => self.preview_of(path),
            _ => None,
        }
    }

    pub fn shows_a_large_preview(&self) -> bool {
        self.projects.is_large && self.is_on_projects() && matches!(self.selected(), Some(RowId::File(_)))
    }

    pub fn large_file(&self) -> Option<&FileNow> {
        match self.selected() {
            Some(RowId::File(path)) if self.shows_a_large_preview() => self.file(path),
            _ => None,
        }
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
        assert!(contents.file(&home.path().join("other.csv")).is_some());
    }
}
