use crate::backup::{
    COPY, Copy, Made, Origin, Unusable, Why, copies_in, entries_of, is_part_of_life, make, place_in,
    refuse_inside, told,
};
use crate::error::{Error, Result};
use crate::parcel::{place_of, take_in, whole_logs};
use crate::sealed::has_seal;
use crate::store::{Differences, Store, log_paths};
use jiff::{Timestamp, Zoned};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

const FRESH: &str = ".restored.new";

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Checked(Copy),
    ByHand(PathBuf),
}

impl Source {
    pub fn data(&self) -> PathBuf {
        match self {
            Self::Checked(copy) => copy.data(),
            Self::ByHand(folder) => folder.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub source: Source,
    pub passed_over: Vec<Unusable>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outlook {
    pub differences: Differences,
    pub changes_missing_here: usize,
    pub changes_made_since: usize,
    pub files: Vec<String>,
    pub damaged_in_the_copy: usize,
    pub of_a_newer_life: usize,
    pub had_data: bool,
}

impl Outlook {
    pub fn is_nothing_to_do(&self) -> bool {
        self.changes_missing_here + self.changes_made_since + self.files.len() == 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Restored {
    pub aside: Option<Made>,
    pub files_left_alone: Vec<String>,
    pub changes_left_alone: usize,
}

#[derive(Debug)]
pub struct Stopped {
    pub why: Error,
    pub aside: Option<Box<Copy>>,
}

fn looks_like_data(folder: &Path) -> bool {
    folder.join("events").is_dir()
}

fn newest_in(place: &Path) -> Result<Option<Found>> {
    let (copies, mut passed_over) = copies_in(place)?;
    for copy in copies.into_iter().filter(|copy| copy.about.why == Why::Asked) {
        match Copy::checked(&copy.folder) {
            Ok(copy) => return Ok(Some(Found { source: Source::Checked(copy), passed_over })),
            Err(problem) => passed_over.push(problem),
        }
    }
    match passed_over.first() {
        Some(Unusable { folder, problem }) => {
            Err(Error::invalid(format!("no copy in {} is whole. {}: {problem}", told(place), told(folder))))
        }
        None => Ok(None),
    }
}

pub fn find(usual_place: &Path, named: Option<&Path>) -> Result<Found> {
    let Some(named) = named else {
        let nothing = || Error::invalid("there is no copy yet. life backup makes one");
        return newest_in(usual_place)?.ok_or_else(nothing);
    };
    let beside_the_others = usual_place.join(named);
    let folder = if beside_the_others.is_dir() { beside_the_others } else { named.to_owned() };
    if has_seal(COPY, &folder) {
        let folder = fs::canonicalize(&folder).map_err(Error::io(&folder))?;
        return match Copy::checked(&folder) {
            Ok(copy) => Ok(Found { source: Source::Checked(copy), passed_over: Vec::new() }),
            Err(Unusable { problem, .. }) => Err(Error::invalid(format!(
                "this copy is not whole: {problem}. Nothing was changed. Look for another one: life backup list. \
                 To use what can still be read of it: life restore {}",
                told(&folder.join(crate::backup::DATA))
            ))),
        };
    }
    if looks_like_data(&folder) {
        return Ok(Found { source: Source::ByHand(folder), passed_over: Vec::new() });
    }
    if !folder.is_dir() {
        let named = told(named);
        return Err(Error::invalid(format!("there is no copy {named}. To see them: life backup list")));
    }
    newest_in(&place_in(&folder)?)?
        .ok_or_else(|| Error::invalid(format!("there is no copy of Life in {}", told(&folder))))
}

fn refuse_a_place_that_is_away(root: &Path) -> Result<()> {
    if root.is_dir() {
        return Ok(());
    }
    let is_a_link = fs::symlink_metadata(root).is_ok();
    match root.parent().is_some_and(Path::is_dir) && !is_a_link {
        true => Ok(()),
        false => Err(Error::NoFolder(root.to_owned())),
    }
}

fn refuse_itself(data: &Path, root: &Path) -> Result<()> {
    let (Ok(data), Ok(root)) = (fs::canonicalize(data), fs::canonicalize(root)) else { return Ok(()) };
    match data.starts_with(&root) || root.starts_with(&data) {
        true => Err(Error::invalid(format!("{} is the data of Life itself, not a copy", told(&data)))),
        false => Ok(()),
    }
}

pub fn outlook(origin: Origin<'_>, source: &Source) -> Result<Outlook> {
    refuse_a_place_that_is_away(origin.root)?;
    refuse_itself(&source.data(), origin.root)?;
    let copy = Store::open(source.data(), origin.device)?;
    let now = Store::open(origin.root, origin.device)?;
    if copy.event_count() == 0 {
        return Err(Error::invalid("nothing in this copy can be read. Nothing was changed"));
    }
    let files = files_to_bring(&source.data(), origin.root)?;
    Ok(Outlook {
        differences: now.differences_to(&copy),
        changes_missing_here: now.lacks_changes_of(&copy),
        changes_made_since: now.way_back_to(&copy, &now).len(),
        files: files.into_iter().map(|file| file.relative.to_string_lossy().into_owned()).collect(),
        damaged_in_the_copy: copy.damaged_lines(),
        of_a_newer_life: now.lines_of_a_newer_life(),
        had_data: now.event_count() > 0,
    })
}

pub fn perform(
    origin: Origin<'_>,
    source: &Source,
    place: &Path,
    now: &Zoned,
) -> std::result::Result<Restored, Stopped> {
    let untouched = |why| Stopped { why, aside: None };
    let root = origin.root;
    outlook(origin, source).map_err(untouched)?;
    refuse_inside(place, root).map_err(untouched)?;
    let is_anything_there = root.is_dir() && !entries_of(root).map_err(untouched)?.is_empty();
    let aside = is_anything_there.then(|| make(origin, place, Why::BeforeRestore, now)).transpose();
    let aside = aside.map_err(untouched)?;
    let copy_aside = aside.as_ref().map(|made| made.copy.clone());
    let (files_left_alone, changes_left_alone) = bring_back(origin, source, copy_aside.as_ref())
        .map_err(|why| Stopped { why, aside: copy_aside.map(Box::new) })?;
    Ok(Restored { aside, files_left_alone, changes_left_alone })
}

fn bring_back(origin: Origin<'_>, source: &Source, aside: Option<&Copy>) -> Result<(Vec<String>, usize)> {
    let (root, data) = (origin.root, source.data());
    let copy = Store::open(&data, origin.device)?;
    let events = root.join("events");
    fs::create_dir_all(&events).map_err(Error::io(&events))?;
    let nothing_is_too_far_ahead = Timestamp::MAX;
    let mut changes_left_alone = 0;
    for log in whole_logs(&data)? {
        changes_left_alone += take_in(root, &log, nothing_is_too_far_ahead)?.clashes;
    }
    let mut left_alone = Vec::new();
    for file in files_to_bring(&data, root)? {
        if !file.is_brought_into(root)? {
            left_alone.push(file.relative.to_string_lossy().into_owned());
        }
    }
    let before = Store::open(aside.map_or(data, Copy::data), origin.device)?;
    let mut store = Store::open(root, origin.device)?;
    store.go_back_to(&copy, &before)?;
    let is_as_in_the_copy =
        store.lacks_changes_of(&copy) == 0 && store.way_back_to(&copy, &before).is_empty();
    match is_as_in_the_copy {
        true => Ok((left_alone, changes_left_alone)),
        false => Err(Error::invalid("the data was read again and is not as in the copy")),
    }
}

struct FileOfTheCopy {
    path: PathBuf,
    relative: PathBuf,
}

fn files_to_bring(data: &Path, root: &Path) -> Result<Vec<FileOfTheCopy>> {
    let logs = log_paths(data)?;
    let is_taken_line_by_line = |path: &PathBuf| logs.contains(path) && place_of(path).is_some();
    let mut files = Vec::new();
    let mut folders = vec![data.to_owned()];
    while let Some(folder) = folders.pop() {
        for path in entries_of(&folder)? {
            let is_link = fs::symlink_metadata(&path).is_ok_and(|path| path.is_symlink());
            let relative = path.strip_prefix(data).unwrap_or(&path).to_owned();
            let here = root.join(&relative);
            if path.is_dir() && !is_link {
                folders.push(path);
            } else if path.is_file()
                && !is_taken_line_by_line(&path)
                && !path.file_name().is_some_and(|name| name == ".lock")
                && (fs::symlink_metadata(&here).is_err()
                    || (!is_part_of_life(&relative) && !have_same_bytes(&path, &here)))
            {
                files.push(FileOfTheCopy { path, relative });
            }
        }
    }
    Ok(files)
}

fn have_same_bytes(one: &Path, other: &Path) -> bool {
    let length = |path: &Path| fs::metadata(path).map(|file| file.len()).ok();
    length(one) == length(other) && fs::read(one).ok() == fs::read(other).ok()
}

impl FileOfTheCopy {
    fn is_brought_into(&self, root: &Path) -> Result<bool> {
        let target = root.join(&self.relative);
        let folder = target.parent().unwrap_or(root);
        let nearest = folder.ancestors().find_map(|folder| fs::canonicalize(folder).ok());
        let root = fs::canonicalize(root).map_err(Error::io(root))?;
        let is_inside = nearest.is_some_and(|nearest| nearest.is_dir() && nearest.starts_with(&root));
        let is_in_the_way = fs::symlink_metadata(&target).is_ok_and(|target| !target.is_file());
        if is_in_the_way || !(is_inside || is_part_of_life(&self.relative)) {
            return Ok(false);
        }
        fs::create_dir_all(folder).map_err(Error::io(folder))?;
        let fresh = folder.join(FRESH);
        let copied = fs::copy(&self.path, &fresh)
            .and_then(|_| File::open(&fresh)?.sync_all())
            .and_then(|()| fs::rename(&fresh, &target));
        copied.map_err(Error::io(&target))?;
        Ok(true)
    }
}
