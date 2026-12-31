use jiff::Timestamp;
use std::cmp::Reverse;
use std::collections::VecDeque;
use std::fs::{self, DirEntry, Metadata};
use std::path::{Path, PathBuf};

const MOST_FILES: usize = 20_000;
const DEEPEST: usize = 8;
const BUILT_OR_FETCHED: &[&str] = &[
    "node_modules",
    "target",
    "vendor",
    "dist",
    "build",
    "venv",
    "__pycache__",
    "Pods",
    "DerivedData",
    "bower_components",
];

const TABLES: &[&str] = &["xlsx", "xls", "xlsm", "xlsb", "ods", "csv", "tsv", "numbers"];
const PHOTOS: &[&str] = &[
    "jpg", "jpeg", "png", "webp", "gif", "heic", "heif", "avif", "svg", "bmp", "tif", "tiff", "raw", "dng",
    "cr2", "cr3", "nef", "arw", "psd", "xcf", "kra", "fig",
];
const DOCUMENTS: &[&str] = &[
    "pdf", "doc", "docx", "odt", "rtf", "txt", "md", "ppt", "pptx", "odp", "key", "pages", "epub", "fb2",
    "djvu", "drawio", "canvas",
];
const VIDEOS: &[&str] = &["mp4", "mov", "mkv", "webm", "avi", "m4v"];
const SOUNDS: &[&str] = &["mp3", "wav", "flac", "ogg", "opus", "m4a", "aac"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileType {
    Table,
    Photo,
    Document,
    Video,
    Sound,
    Other,
}

impl FileType {
    pub const ALL: [Self; 6] =
        [Self::Table, Self::Photo, Self::Document, Self::Video, Self::Sound, Self::Other];

    pub fn of(path: &Path) -> Self {
        let ending = path.extension().and_then(|ending| ending.to_str()).unwrap_or_default().to_lowercase();
        let known = [
            (TABLES, Self::Table),
            (PHOTOS, Self::Photo),
            (DOCUMENTS, Self::Document),
            (VIDEOS, Self::Video),
            (SOUNDS, Self::Sound),
        ];
        let found = known.iter().find(|(endings, _)| endings.contains(&ending.as_str()));
        found.map_or(Self::Other, |(_, file_type)| *file_type)
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Table => "Tables",
            Self::Photo => "Photos",
            Self::Document => "Documents",
            Self::Video => "Videos",
            Self::Sound => "Sounds",
            Self::Other => "Other files",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Table => "table",
            Self::Photo => "photo",
            Self::Document => "document",
            Self::Video => "video",
            Self::Sound => "sound",
            Self::Other => "file",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileNow {
    pub path: PathBuf,
    pub file_type: FileType,
    pub size: u64,
    pub changed: Timestamp,
}

impl FileNow {
    fn read(path: PathBuf, about: &Metadata) -> Self {
        let changed = about.modified().ok().and_then(|time| Timestamp::try_from(time).ok());
        Self {
            file_type: FileType::of(&path),
            size: about.len(),
            changed: changed.unwrap_or(Timestamp::UNIX_EPOCH),
            path,
        }
    }

    pub fn name(&self) -> String {
        name_of(&self.path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    Missing,
    File(FileNow),
    Folder { files: Vec<FileNow>, is_cut: bool },
}

impl Found {
    pub fn files(&self) -> &[FileNow] {
        match self {
            Self::Missing => &[],
            Self::File(file) => std::slice::from_ref(file),
            Self::Folder { files, .. } => files,
        }
    }
}

pub fn name_of(path: &Path) -> String {
    path.file_name().map_or_else(|| path.display().to_string(), |name| name.to_string_lossy().into_owned())
}

fn is_hidden(name: &str) -> bool {
    name.starts_with('.') || name.starts_with("~$")
}

fn is_worth_entering(name: &str) -> bool {
    !is_hidden(name) && !BUILT_OR_FETCHED.contains(&name)
}

fn inside(folder: &Path) -> Vec<(DirEntry, String)> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let named = |entry: DirEntry| {
        let name = entry.file_name().to_string_lossy().into_owned();
        (!is_hidden(&name)).then_some((entry, name))
    };
    entries.flatten().filter_map(named).collect()
}

pub fn look_into(path: &Path) -> Found {
    let Ok(about) = fs::metadata(path) else { return Found::Missing };
    if !about.is_dir() {
        return Found::File(FileNow::read(path.to_owned(), &about));
    }
    let mut files = Vec::new();
    let mut folders = VecDeque::from([(path.to_owned(), 1)]);
    let mut is_cut = false;
    while let Some((folder, depth)) = folders.pop_front() {
        for (entry, name) in inside(&folder) {
            let Ok(sort) = entry.file_type() else { continue };
            if sort.is_dir() {
                if depth < DEEPEST && is_worth_entering(&name) {
                    folders.push_back((entry.path(), depth + 1));
                }
                continue;
            }
            let path = entry.path();
            let Ok(about) = fs::metadata(&path) else { continue };
            if about.is_file() {
                files.push(FileNow::read(path, &about));
            }
        }
        if files.len() >= MOST_FILES {
            files.truncate(MOST_FILES);
            is_cut = true;
            break;
        }
    }
    files.sort_by(|one, other| (Reverse(one.changed), &one.path).cmp(&(Reverse(other.changed), &other.path)));
    Found::Folder { files, is_cut }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub path: PathBuf,
    pub is_folder: bool,
    depth: usize,
    searched: String,
}

const DEEPEST_PLACE: usize = 5;
const DEEPEST_IN_CODE: usize = 2;
const MOST_PLACES: usize = 60_000;

impl Place {
    fn new(path: PathBuf, is_folder: bool, depth: usize, home: &Path) -> Self {
        let searched = path.strip_prefix(home).unwrap_or(&path).to_string_lossy().to_lowercase();
        Self { path, is_folder, depth, searched }
    }

    fn worth(&self, words: &[String]) -> Option<(usize, bool, usize)> {
        let name = self.searched.rsplit('/').next().unwrap_or_default();
        let is_found = words.iter().all(|word| self.searched.contains(word.as_str()))
            && words.iter().any(|word| name.contains(word.as_str()));
        let first = words.first().filter(|_| is_found)?;
        let in_name = words.iter().all(|word| name.contains(word.as_str()));
        let step = match () {
            () if name.starts_with(first.as_str()) && in_name => 0,
            () if in_name => 1,
            () => 2,
        };
        Some((step, !self.is_folder, self.depth))
    }
}

pub fn places_in(home: &Path) -> Vec<Place> {
    let mut places = Vec::new();
    let mut folders = VecDeque::from([(home.to_owned(), 1, DEEPEST_PLACE)]);
    while let Some((folder, depth, deepest)) = folders.pop_front() {
        let is_code = deepest < DEEPEST_PLACE || depth > 1 && folder.join(".git").exists();
        let deepest = if is_code { deepest.min(depth + DEEPEST_IN_CODE - 1) } else { deepest };
        for (entry, name) in inside(&folder) {
            let Ok(sort) = entry.file_type() else { continue };
            let path = entry.path();
            if sort.is_dir() && is_worth_entering(&name) {
                if depth < deepest {
                    folders.push_back((path.clone(), depth + 1, deepest));
                }
                places.push(Place::new(path, true, depth, home));
            } else if sort.is_file() && !is_code && FileType::of(&path) != FileType::Other {
                places.push(Place::new(path, false, depth, home));
            }
        }
        if places.len() >= MOST_PLACES {
            break;
        }
    }
    places
}

pub fn best_places<'a>(places: &'a [Place], typed: &str, most: usize) -> Vec<&'a Place> {
    let words: Vec<String> = typed.to_lowercase().split_whitespace().map(str::to_owned).collect();
    let mut found: Vec<_> =
        places.iter().filter_map(|place| Some((place.worth(&words)?, &place.path, place))).collect();
    found.sort_unstable_by(|(one, path, _), (other, other_path, _)| (one, path).cmp(&(other, other_path)));
    found.into_iter().take(most).map(|(.., place)| place).collect()
}

pub fn typed_places(typed: &str, home: &Path, most: usize) -> Vec<(PathBuf, bool)> {
    let whole = path_from_text(typed, home);
    let (folder, start) = if typed.ends_with('/') || typed == "~" {
        (whole.as_path(), String::new())
    } else {
        (whole.parent().unwrap_or(&whole), name_of(&whole).to_lowercase())
    };
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut found: Vec<(PathBuf, bool)> = entries
        .flatten()
        .filter(|entry| {
            let name = entry.file_name().to_string_lossy().to_lowercase();
            name.starts_with(&start) && (start.starts_with('.') || !is_hidden(&name))
        })
        .map(|entry| (entry.path(), entry.path().is_dir()))
        .collect();
    found.sort_by(|one, other| (!one.1, &one.0).cmp(&(!other.1, &other.0)));
    found.truncate(most);
    if typed.ends_with('/') && folder.is_dir() && folder != Path::new("/") {
        found.insert(0, (folder.to_owned(), true));
    }
    found
}

pub fn is_a_path(text: &str) -> bool {
    text == "~" || text.starts_with("~/") || text.starts_with('/')
}

pub fn path_from_text(text: &str, home: &Path) -> PathBuf {
    let path = match text.strip_prefix('~') {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => PathBuf::from(text),
    };
    path.components().collect()
}

pub fn text_of_path(path: &Path, home: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rest) if rest.as_os_str().is_empty() => "~".to_owned(),
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.display().to_string(),
    }
}

pub fn from_home(path: &Path) -> String {
    std::env::home_dir().map_or_else(|| path.display().to_string(), |home| text_of_path(path, &home))
}

pub fn size_told(bytes: u64) -> String {
    let size = bytes as f64;
    match bytes {
        0..1_000 => format!("{bytes} B"),
        1_000..1_000_000 => format!("{:.0} KB", size / 1e3),
        1_000_000..1_000_000_000 => format!("{:.1} MB", size / 1e6),
        _ => format!("{:.1} GB", size / 1e9),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn write(root: &Path, name: &str, days_ago: u64) {
        let path = root.join(name);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, "text").unwrap();
        let changed = SystemTime::UNIX_EPOCH + Duration::from_secs((20_000 - days_ago) * 86_400);
        fs::File::options().write(true).open(&path).unwrap().set_modified(changed).unwrap();
    }

    fn names(found: &Found, file_type: FileType) -> Vec<String> {
        found.files().iter().filter(|file| file.file_type == file_type).map(FileNow::name).collect()
    }

    #[test]
    fn files_are_sorted_by_what_they_are_and_the_newest_come_first() {
        let folder = tempfile::tempdir().unwrap();
        for (name, days_ago) in [
            ("План.XLSX", 9),
            ("prices.csv", 2),
            ("photos/deep/salon.jpg", 1),
            ("offer.pdf", 3),
            ("notes", 4),
            (".hidden/secret.pdf", 1),
            ("~$План.xlsx", 1),
            ("node_modules/pkg/readme.md", 1),
        ] {
            write(folder.path(), name, days_ago);
        }
        let found = look_into(folder.path());
        assert_eq!(names(&found, FileType::Table), ["prices.csv", "План.XLSX"]);
        assert_eq!(names(&found, FileType::Photo), ["salon.jpg"]);
        assert_eq!(names(&found, FileType::Document), ["offer.pdf"]);
        assert_eq!(names(&found, FileType::Other), ["notes"]);
        assert!(matches!(look_into(&folder.path().join("prices.csv")), Found::File(_)));
        assert_eq!(look_into(&folder.path().join("gone")), Found::Missing);
    }

    #[test]
    fn a_folder_that_leads_back_to_itself_is_read_once() {
        let folder = tempfile::tempdir().unwrap();
        write(folder.path(), "a.pdf", 1);
        std::os::unix::fs::symlink(folder.path(), folder.path().join("again")).unwrap();
        assert_eq!(look_into(folder.path()).files().len(), 1);
    }

    #[test]
    fn places_are_found_by_name_and_folders_come_before_files() {
        let home = tempfile::tempdir().unwrap();
        for name in [
            "Documents/effectivo-assets/logo.png",
            "Documents/effectivo.pdf",
            "effectivo-site/.git/config",
            "effectivo-site/src/deep/deeper/page.md",
            "Documents/old/my effectivo notes.txt",
        ] {
            write(home.path(), name, 1);
        }
        let places = places_in(home.path());
        let found = |typed: &str| -> Vec<String> {
            let best = best_places(&places, typed, 9);
            best.iter().map(|place| text_of_path(&place.path, home.path())).collect()
        };
        assert_eq!(
            found("Effectivo")[..4],
            [
                "~/effectivo-site",
                "~/Documents/effectivo-assets",
                "~/Documents/effectivo.pdf",
                "~/Documents/old/my effectivo notes.txt",
            ]
        );
        assert_eq!(found("doc logo"), ["~/Documents/effectivo-assets/logo.png"]);
        assert!(found("page").is_empty(), "the inside of a code project is left out");
    }

    #[test]
    fn a_typed_path_is_completed_and_written_from_home() {
        let home = tempfile::tempdir().unwrap();
        write(home.path(), "Blog/Photos/a.jpg", 1);
        write(home.path(), "Blog/post.md", 1);
        let found = |typed: &str| -> Vec<String> {
            let found = typed_places(typed, home.path(), 9);
            found.iter().map(|(path, _)| text_of_path(path, home.path())).collect()
        };
        assert_eq!(found("~/bl"), ["~/Blog"]);
        assert_eq!(found("~/Blog/"), ["~/Blog", "~/Blog/Photos", "~/Blog/post.md"]);
        assert!(found("~/nothing/here").is_empty());
        assert_eq!(path_from_text("~/Blog/", home.path()), home.path().join("Blog"));
        assert_eq!(text_of_path(Path::new("/data/photos"), home.path()), "/data/photos");
        assert_eq!([size_told(80), size_told(35_652), size_told(2_400_000)], ["80 B", "36 KB", "2.4 MB"]);
    }
}
