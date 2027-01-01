use crate::error::{Error, Result};
use crate::files::from_home as told;
use crate::location::private_folder;
use crate::location::{locked, own_folder};
use crate::parcel::changes_held;
use crate::sealed::{self, Draft, Kind, Sealed};
use crate::store::Store;
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan, Zoned};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs::{self, File};
use std::io::ErrorKind;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};

pub(crate) const COPY: Kind = Kind { form: "life.copy/1", seal: "life-copy.json" };
pub(crate) const DATA: &str = "data";
const FOLDER_ELSEWHERE: &str = "life-backups";
const HOW_TO_USE: &str = "A copy of the data of Life. To go back to it: life restore <this folder>";
const PARTS_OF_LIFE: [&str; 2] = ["events", "waiting"];
const FILES_OF_CHANGES: [&str; 3] = ["jsonl", "ahead", "damaged"];
const OWN_RIGHTS: u32 = 0o777;
const RIGHTS_IN_A_COPY: u32 = 0o600;
const DEEPEST_LINK: usize = 3;
const DAYS: usize = 7;
const WEEKS: usize = 4;
const MONTHS: usize = 12;
const HOURS_WHEN_ALL_STAY: i64 = 48;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Why {
    Asked,
    BeforeRestore,
}

impl Why {
    fn start_of_a_name(self) -> &'static str {
        match self {
            Self::Asked => "life",
            Self::BeforeRestore => "before-restore",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct About {
    how_to_use: String,
    pub made: Timestamp,
    pub why: Why,
    pub from: String,
    pub device: String,
    pub changes: usize,
    pub damaged: usize,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub(crate) rights: BTreeMap<String, u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    pub folder: PathBuf,
    pub about: About,
    pub bytes: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Unusable {
    pub folder: PathBuf,
    pub problem: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lost {
    pub changes: usize,
    pub still_in: Copy,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Made {
    pub copy: Copy,
    pub not_copied: Vec<String>,
    pub lost: Option<Lost>,
    pub removed: usize,
}

impl Made {
    pub fn is_sound(&self) -> bool {
        self.copy.about.damaged == 0 && self.lost.is_none()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Origin<'a> {
    pub root: &'a Path,
    pub device: &'a str,
    pub settings: &'a [PathBuf],
}

impl Origin<'_> {
    fn real_root(&self) -> PathBuf {
        let beside = || Some(fs::canonicalize(self.root.parent()?).ok()?.join(self.root.file_name()?));
        let absolute = || std::path::absolute(self.root).unwrap_or_else(|_| self.root.to_owned());
        fs::canonicalize(self.root).ok().or_else(beside).unwrap_or_else(absolute)
    }
}

impl Copy {
    pub fn is_of(&self, origin: Origin<'_>) -> bool {
        self.about.device == origin.device && self.about.from == origin.real_root().to_string_lossy()
    }

    pub fn data(&self) -> PathBuf {
        self.folder.join(DATA)
    }

    pub fn name(&self) -> String {
        name_of(&self.folder)
    }

    fn of(folder: &Path, sealed: Sealed<About>) -> std::result::Result<Self, Unusable> {
        let unusable = |problem: String| Unusable { folder: folder.to_owned(), problem };
        if sealed.name != name_of(folder) {
            return Err(unusable(format!("it was made under another name, {}", sealed.name)));
        }
        Ok(Self { folder: folder.to_owned(), about: sealed.about, bytes: sealed.bytes })
    }

    pub fn checked(folder: &Path) -> std::result::Result<Self, Unusable> {
        sealed::read_back(COPY, folder)
            .map_err(|problem| Unusable { folder: folder.to_owned(), problem })
            .and_then(|sealed| Self::of(folder, sealed))
    }

    fn unchecked(folder: &Path) -> std::result::Result<Self, Unusable> {
        sealed::told_by_its_seal(COPY, folder)
            .map_err(|problem| Unusable { folder: folder.to_owned(), problem })
            .and_then(|sealed| Self::of(folder, sealed))
    }
}

pub(crate) fn name_of(folder: &Path) -> String {
    folder.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

pub fn usual_place() -> PathBuf {
    own_folder("XDG_DATA_HOME", ".local/share").join("backups")
}

pub fn place_in(folder: &Path) -> Result<PathBuf> {
    if !folder.is_dir() {
        let folder = told(folder);
        return Err(Error::invalid(format!("there is no folder {folder}. Is its disk connected?")));
    }
    let folder = fs::canonicalize(folder).map_err(Error::io(folder))?;
    if let Some(copy) = folder.ancestors().find(|folder| sealed::has_seal(COPY, folder)) {
        let copy = told(copy);
        return Err(Error::invalid(format!("{copy} is itself a copy. Name the folder of a disk")));
    }
    Ok(if name_of(&folder) == FOLDER_ELSEWHERE { folder } else { folder.join(FOLDER_ELSEWHERE) })
}

pub fn copies_in(place: &Path) -> Result<(Vec<Copy>, Vec<Unusable>)> {
    let entries = match fs::read_dir(place) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Default::default()),
        Err(error) => return Err(Error::io(place)(error)),
    };
    let (mut copies, mut unusable) = (Vec::new(), Vec::new());
    for entry in entries {
        let folder = entry.map_err(Error::io(place))?.path();
        if !name_of(&folder).starts_with('.') && sealed::has_seal(COPY, &folder) {
            match Copy::unchecked(&folder) {
                Ok(copy) => copies.push(copy),
                Err(problem) => unusable.push(problem),
            }
        }
    }
    copies.sort_by_key(|copy| std::cmp::Reverse((copy.about.made, copy.name())));
    Ok((copies, unusable))
}

pub fn make(origin: Origin<'_>, place: &Path, why: Why, now: &Zoned) -> Result<Made> {
    if !origin.root.is_dir() {
        return Err(Error::NoFolder(origin.root.to_owned()));
    }
    let root = fs::canonicalize(origin.root).map_err(Error::io(origin.root))?;
    refuse_inside(place, &root)?;
    private_folder(place)?;
    let _lock = locked(&place.join(".lock"))?;
    sealed::clear_unfinished(COPY, place);
    let mut draft = Draft::begin(COPY, place, &free_name(place, why, now))?;
    let mut pouring = Pouring {
        root: &root,
        settings: canonical(origin.settings),
        not_copied: Vec::new(),
        rights: BTreeMap::new(),
    };
    pouring.pour_into(&mut draft)?;
    let data = draft.folder().join(DATA);
    private_folder(&data)?;
    let copied = Store::open(&data, origin.device)?;
    let about = About {
        how_to_use: HOW_TO_USE.to_owned(),
        made: now.timestamp(),
        why,
        from: root.to_string_lossy().into_owned(),
        device: origin.device.to_owned(),
        changes: changes_held(&data)?,
        damaged: copied.damaged_lines(),
        rights: pouring.rights,
    };
    if why == Why::Asked && about.changes == 0 && about.damaged == 0 {
        return Err(Error::invalid(format!("there is nothing in {} yet", told(&root))));
    }
    let sealed = draft.finish(&about, false)?;
    let folder = place.join(&sealed.name);
    let copy = Copy { folder, about: sealed.about, bytes: sealed.bytes };
    let mut made = Made { copy, not_copied: pouring.not_copied, lost: None, removed: 0 };
    if why == Why::Asked {
        let older = older_copies(place, &made.copy, origin)?;
        let held = lines_held(&made.copy.data())?;
        made.lost = lost_since_the_last_copy(&older, &held)?;
        if made.is_sound() {
            made.removed = thin(place, &older, &made.copy, &held, now);
        }
    }
    Ok(made)
}

pub(crate) fn refuse_inside(place: &Path, root: &Path) -> Result<()> {
    let existing = place.ancestors().find_map(|folder| fs::canonicalize(folder).ok());
    match existing.is_some_and(|folder| folder.starts_with(root)) {
        true => Err(Error::invalid(format!(
            "{} is inside the data of Life itself. Name a folder outside {}",
            told(place),
            told(root)
        ))),
        false => Ok(()),
    }
}

fn canonical(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths.iter().filter_map(|path| fs::canonicalize(path).ok()).collect()
}

fn free_name(place: &Path, why: Why, now: &Zoned) -> String {
    let name = format!("{}-{}", why.start_of_a_name(), now.strftime("%Y-%m-%d-%H%M%S"));
    let others = (2..).map(|count| format!("{name}-{count}"));
    let mut names = std::iter::once(name.clone()).chain(others);
    names.find(|name| fs::symlink_metadata(place.join(name)).is_err()).unwrap_or(name)
}

fn older_copies(place: &Path, newest: &Copy, origin: Origin<'_>) -> Result<Vec<Copy>> {
    let (copies, _) = copies_in(place)?;
    let is_older =
        |other: &Copy| other.is_of(origin) && other.about.why == Why::Asked && other.folder != newest.folder;
    Ok(copies.into_iter().filter(is_older).collect())
}

type Lines = HashSet<Vec<u8>>;

fn lines_held(data: &Path) -> Result<Lines> {
    let mut lines = Lines::new();
    for device in entries_of(&data.join(PARTS_OF_LIFE[0]))?.into_iter().filter(|folder| folder.is_dir()) {
        for log in entries_of(&device)? {
            let extension = log.extension().and_then(|extension| extension.to_str());
            if extension.is_some_and(|extension| FILES_OF_CHANGES.contains(&extension)) {
                let bytes = fs::read(&log).map_err(Error::io(&log))?;
                let whole = bytes.split(|byte| *byte == b'\n').map(<[u8]>::trim_ascii);
                lines.extend(whole.filter(|line| !line.is_empty()).map(<[u8]>::to_vec));
            }
        }
    }
    Ok(lines)
}

fn lost_since_the_last_copy(older: &[Copy], held: &Lines) -> Result<Option<Lost>> {
    let Some(last) = older.iter().find(|copy| Copy::checked(&copy.folder).is_ok()) else {
        return Ok(None);
    };
    let changes = lines_held(&last.data())?.difference(held).count();
    Ok((changes > 0).then(|| Lost { changes, still_in: last.clone() }))
}

#[derive(Default)]
struct Kept {
    days: BTreeSet<Date>,
    weeks: BTreeSet<Date>,
    months: BTreeSet<Date>,
}

impl Kept {
    fn has_a_place_for(&self, day: Date) -> bool {
        let is_free =
            |known: &BTreeSet<Date>, one: Date, most: usize| known.len() < most && !known.contains(&one);
        is_free(&self.days, day, DAYS)
            || is_free(&self.weeks, crate::review::monday_of(day), WEEKS)
            || is_free(&self.months, day.first_of_month(), MONTHS)
    }

    fn keep(&mut self, day: Date) {
        let slots = [
            (&mut self.days, day, DAYS),
            (&mut self.weeks, crate::review::monday_of(day), WEEKS),
            (&mut self.months, day.first_of_month(), MONTHS),
        ];
        for (known, one, most) in slots {
            if known.len() < most {
                known.insert(one);
            }
        }
    }
}

fn thin(place: &Path, older: &[Copy], newest: &Copy, held: &Lines, now: &Zoned) -> usize {
    let all_stay_after =
        now.timestamp().saturating_sub(HOURS_WHEN_ALL_STAY.hours()).unwrap_or(Timestamp::MIN);
    let zone: &TimeZone = now.time_zone();
    let day_of = |copy: &Copy| copy.about.made.to_zoned(zone.clone()).date();
    let mut kept = Kept::default();
    kept.keep(day_of(newest));
    let mut removed = 0;
    for copy in older {
        if copy.about.damaged > 0 || Copy::checked(&copy.folder).is_err() {
            continue;
        }
        let day = day_of(copy);
        if copy.about.made > all_stay_after || kept.has_a_place_for(day) {
            kept.keep(day);
        } else if lines_held(&copy.data()).is_ok_and(|lines| lines.is_subset(held)) {
            removed += usize::from(sealed::remove(COPY, place, &copy.name()).is_ok());
        }
    }
    removed
}

struct Pouring<'a> {
    root: &'a Path,
    settings: Vec<PathBuf>,
    not_copied: Vec<String>,
    rights: BTreeMap<String, u32>,
}

fn is_a_tool_of_writing(name: &str) -> bool {
    name == ".lock" || name.ends_with(".fresh") || (name.starts_with('.') && name.ends_with(".new"))
}

pub(crate) fn is_part_of_life(relative: &Path) -> bool {
    PARTS_OF_LIFE.iter().any(|part| relative.starts_with(part))
}

impl Pouring<'_> {
    fn pour_into(&mut self, draft: &mut Draft) -> Result<()> {
        let mut folders = Vec::new();
        for entry in entries_of(&self.root.join(PARTS_OF_LIFE[0]))? {
            folders.extend(entry.is_dir().then_some(entry));
        }
        folders.push(self.root.join(PARTS_OF_LIFE[1]));
        for folder in folders.iter().filter(|folder| folder.is_dir()) {
            let _lock = locked_if_it_can_be(folder)?;
            self.pour(folder, &[], draft)?;
        }
        self.pour(self.root, &folders, draft)
    }

    fn pour(&mut self, folder: &Path, poured_already: &[PathBuf], draft: &mut Draft) -> Result<()> {
        for path in entries_of(folder)? {
            if poured_already.contains(&path) {
                continue;
            }
            let relative = path.strip_prefix(self.root).unwrap_or(&path);
            let is_of_life = is_part_of_life(relative);
            let Some(name) = relative.to_str() else {
                self.not_copied.push(format!("{} (its name cannot be read)", relative.display()));
                continue;
            };
            if is_of_life && is_a_tool_of_writing(&name_of(&path)) {
                continue;
            }
            if fs::canonicalize(&path).is_ok_and(|path| self.settings.contains(&path)) {
                self.not_copied.push(format!("{name} (settings and keys of this computer)"));
                continue;
            }
            let is_link = fs::symlink_metadata(&path).is_ok_and(|path| path.is_symlink());
            if is_link && !(is_of_life && relative.components().count() <= DEEPEST_LINK) {
                self.not_copied.push(format!("{name} (a link to another place)"));
                continue;
            }
            match fs::metadata(&path) {
                Ok(what) if what.is_dir() => self.pour(&path, poured_already, draft)?,
                Ok(what) if what.is_file() => match File::open(&path) {
                    Ok(file) => {
                        draft.put(&format!("{DATA}/{name}"), file, &path)?;
                        let rights = what.permissions().mode() & OWN_RIGHTS;
                        if rights != RIGHTS_IN_A_COPY {
                            self.rights.insert(name.to_owned(), rights);
                        }
                    }
                    Err(error) if error.kind() == ErrorKind::NotFound => {}
                    Err(error) => return Err(Error::io(&path)(error)),
                },
                Ok(_) => self.not_copied.push(format!("{name} (not a file)")),
                Err(error) if error.kind() == ErrorKind::NotFound && !is_link => {}
                Err(error) => return Err(Error::io(&path)(error)),
            }
        }
        Ok(())
    }
}

pub(crate) fn entries_of(folder: &Path) -> Result<Vec<PathBuf>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(Error::io(folder)(error)),
    };
    let paths: std::io::Result<Vec<PathBuf>> = entries.map(|entry| Ok(entry?.path())).collect();
    let mut paths = paths.map_err(Error::io(folder))?;
    paths.sort();
    Ok(paths)
}

fn locked_if_it_can_be(folder: &Path) -> Result<Option<File>> {
    match locked(&folder.join(".lock")) {
        Ok(lock) => Ok(Some(lock)),
        Err(Error::Io { source, .. })
            if matches!(source.kind(), ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem) =>
        {
            Ok(None)
        }
        Err(error) => Err(error),
    }
}
