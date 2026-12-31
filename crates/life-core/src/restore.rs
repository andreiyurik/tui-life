use crate::backup::{
    COPY, Copy, Made, Origin, Unusable, Why, copies_in, entries_of, is_part_of_life, make, place_in,
    refuse_inside,
};
use crate::error::{Error, Result};
use crate::files::from_home as told;
use crate::parcel::{place_of, take_in, whole_logs};
use crate::sealed::has_seal;
use crate::store::{Differences, Store, log_paths};
use jiff::{Timestamp, Zoned};
use std::fs::{self, File, Permissions};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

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

    pub fn is_of_other_data_than(&self, origin: Origin<'_>) -> bool {
        matches!(self, Self::Checked(copy) if !copy.is_of(origin))
    }

    fn rights_of(&self, relative: &Path) -> Option<u32> {
        match self {
            Self::Checked(copy) => copy.about.rights.get(relative.to_str()?).copied(),
            Self::ByHand(_) => None,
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
    pub of_a_newer_life_and_stays: usize,
    pub of_a_newer_life_and_goes: usize,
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

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Written {
    pub changes_added: usize,
    pub files_put_back: Vec<String>,
    pub has_gone_back: bool,
}

#[derive(Debug)]
pub struct Stopped {
    pub why: Error,
    pub aside: Option<Box<Copy>>,
    pub written: Option<Written>,
}

fn looks_like_data(folder: &Path) -> bool {
    folder.join("events").is_dir()
}

fn newest_in(place: &Path, origin: Origin<'_>, is_named: bool) -> Result<Option<Found>> {
    let (mut copies, mut passed_over) = copies_in(place)?;
    copies.retain(|copy| copy.about.why == Why::Asked);
    match copies.iter().any(|copy| copy.is_of(origin)) {
        true => copies.retain(|copy| copy.is_of(origin)),
        false => {
            if let Some(newest) = copies.first().filter(|_| !is_named) {
                return Err(Error::invalid(format!(
                    "there is no copy of {} on \"{}\" yet, only of other data: {}, of {} on \"{}\". \
                     To go back to that one, name it: life restore {}",
                    told(origin.root),
                    origin.device,
                    newest.name(),
                    told(Path::new(&newest.about.from)),
                    newest.about.device,
                    newest.name()
                )));
            }
        }
    }
    for copy in copies {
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

fn is_one_plain_name(named: &Path) -> bool {
    let mut parts = named.components();
    matches!((parts.next(), parts.next()), (Some(Component::Normal(name)), None) if name == named.as_os_str())
}

pub fn find(usual_place: &Path, named: Option<&Path>, origin: Origin<'_>) -> Result<Found> {
    let Some(named) = named else {
        let nothing = || Error::invalid("there is no copy yet. life backup makes one");
        return newest_in(usual_place, origin, false)?.ok_or_else(nothing);
    };
    let beside_the_others = usual_place.join(named);
    let is_beside_the_others = is_one_plain_name(named) && beside_the_others.is_dir();
    let folder = if is_beside_the_others { beside_the_others } else { named.to_owned() };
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
        let folder = fs::canonicalize(&folder).map_err(Error::io(&folder))?;
        return Ok(Found { source: Source::ByHand(folder), passed_over: Vec::new() });
    }
    if !folder.is_dir() {
        let named = told(named);
        return Err(Error::invalid(format!("there is no copy {named}. To see them: life backup list")));
    }
    newest_in(&place_in(&folder)?, origin, true)?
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
    let files = files_to_bring(source, origin.root)?;
    let (foreseen, way) = now.foreseen(&copy);
    Ok(Outlook {
        differences: now.differences_to(&foreseen),
        changes_missing_here: now.lacks_changes_of(&copy),
        changes_made_since: way.steps(),
        files: files.into_iter().map(|file| file.relative.to_string_lossy().into_owned()).collect(),
        damaged_in_the_copy: copy.damaged_lines(),
        of_a_newer_life_and_stays: way.not_understood_and_stays,
        of_a_newer_life_and_goes: way.not_understood_and_goes,
        had_data: now.event_count() > 0,
    })
}

pub fn perform(
    origin: Origin<'_>,
    source: &Source,
    place: &Path,
    now: &Zoned,
) -> std::result::Result<Restored, Stopped> {
    let untouched = |why| Stopped { why, aside: None, written: None };
    let root = origin.root;
    outlook(origin, source).map_err(untouched)?;
    refuse_inside(place, root).map_err(untouched)?;
    let is_anything_there = root.is_dir() && !entries_of(root).map_err(untouched)?.is_empty();
    let aside = is_anything_there.then(|| make(origin, place, Why::BeforeRestore, now)).transpose();
    let aside = aside.map_err(untouched)?;
    let copy_aside = aside.as_ref().map(|made| made.copy.clone());
    let mut written = None;
    let (files_left_alone, changes_left_alone) =
        bring_back(origin, source, copy_aside.as_ref(), &mut written).map_err(|why| Stopped {
            why,
            aside: copy_aside.map(Box::new),
            written,
        })?;
    Ok(Restored { aside, files_left_alone, changes_left_alone })
}

fn bring_back(
    origin: Origin<'_>,
    source: &Source,
    aside: Option<&Copy>,
    written: &mut Option<Written>,
) -> Result<(Vec<String>, usize)> {
    let (root, data) = (origin.root, source.data());
    let copy = Store::open(&data, origin.device)?;
    let before = Store::open(aside.map_or_else(|| data.clone(), Copy::data), origin.device)?;
    let logs = whole_logs(&data)?;
    let written = written.insert(Written::default());
    let events = root.join("events");
    fs::create_dir_all(&events).map_err(Error::io(&events))?;
    let nothing_is_too_far_ahead = Timestamp::MAX;
    let mut changes_left_alone = 0;
    for log in logs {
        let taken = take_in(root, &log, nothing_is_too_far_ahead)?;
        changes_left_alone += taken.clashes;
        written.changes_added += taken.added;
    }
    let mut left_alone = Vec::new();
    for file in files_to_bring(source, root)? {
        let is_put_back = file.is_brought_into(root)?;
        let files = if is_put_back { &mut written.files_put_back } else { &mut left_alone };
        files.push(file.relative.to_string_lossy().into_owned());
    }
    let mut store = Store::open(root, origin.device)?;
    store.go_back_to(&copy, &before)?;
    written.has_gone_back = true;
    let is_as_in_the_copy =
        store.lacks_changes_of(&copy) == 0 && store.way_back_to(&copy, &before).is_walked();
    match is_as_in_the_copy {
        true => Ok((left_alone, changes_left_alone)),
        false => Err(Error::invalid("the data was read again and is not as in the copy")),
    }
}

struct FileOfTheCopy {
    path: PathBuf,
    relative: PathBuf,
    rights: Option<u32>,
}

fn files_to_bring(source: &Source, root: &Path) -> Result<Vec<FileOfTheCopy>> {
    let data = source.data();
    let logs = log_paths(&data)?;
    let is_taken_line_by_line = |path: &PathBuf| logs.contains(path) && place_of(path).is_some();
    let mut files = Vec::new();
    let mut folders = vec![data.clone()];
    while let Some(folder) = folders.pop() {
        for path in entries_of(&folder)? {
            let is_link = fs::symlink_metadata(&path).is_ok_and(|path| path.is_symlink());
            let relative = path.strip_prefix(&data).unwrap_or(&path).to_owned();
            let here = root.join(&relative);
            if path.is_dir() && !is_link {
                folders.push(path);
            } else if path.is_file()
                && !is_taken_line_by_line(&path)
                && !path.file_name().is_some_and(|name| name == ".lock")
                && (fs::symlink_metadata(&here).is_err()
                    || (!is_part_of_life(&relative) && !have_same_bytes(&path, &here)))
            {
                let present = fs::metadata(&here).map(|here| here.permissions().mode()).ok();
                let rights = present.or_else(|| source.rights_of(&relative));
                files.push(FileOfTheCopy { path, relative, rights });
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
        let set_rights = || match self.rights {
            Some(rights) => fs::set_permissions(&fresh, Permissions::from_mode(rights)),
            None => Ok(()),
        };
        let copied = fs::copy(&self.path, &fresh)
            .and_then(|_| File::open(&fresh)?.sync_all())
            .and_then(|()| set_rights())
            .and_then(|()| fs::rename(&fresh, &target));
        copied.map_err(Error::io(&target))?;
        Ok(true)
    }
}
