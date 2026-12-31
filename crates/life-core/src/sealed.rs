use crate::error::{Error, Result};
use serde::de::{DeserializeOwned, IgnoredAny};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

const UNFINISHED: &str = "unfinished";
const GOING: &str = "going";
const FRESH_SEAL: &str = ".seal.new";
const PIECE_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Kind {
    pub form: &'static str,
    pub seal: &'static str,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Print {
    bytes: u64,
    sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Seal<T> {
    form: String,
    name: String,
    is_whole: bool,
    about: Option<T>,
    files: BTreeMap<String, Print>,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sealed<T> {
    pub name: String,
    pub about: T,
    pub bytes: u64,
}

pub(crate) struct Draft {
    kind: Kind,
    name: String,
    place: PathBuf,
    folder: PathBuf,
    files: BTreeMap<String, Print>,
    is_finished: bool,
}

fn hidden(place: &Path, name: &str, state: &str) -> PathBuf {
    place.join(format!(".{name}.{state}"))
}

pub(crate) fn private_folder(folder: &Path) -> Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder).map_err(Error::io(folder))
}

pub(crate) fn remember_on_disk(folder: &Path) -> Result<()> {
    match File::open(folder).and_then(|folder| folder.sync_all()) {
        Err(error) if !matches!(error.kind(), ErrorKind::InvalidInput | ErrorKind::Unsupported) => {
            Err(Error::io(folder)(error))
        }
        _ => Ok(()),
    }
}

fn poured(mut from: impl Read, source: &Path, mut into: impl Write, target: &Path) -> Result<Print> {
    let (mut hash, mut bytes, mut piece) = (Sha256::new(), 0, vec![0; PIECE_BYTES]);
    loop {
        let count = match from.read(&mut piece) {
            Ok(0) => break,
            Ok(count) => count,
            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
            Err(error) => return Err(Error::io(source)(error)),
        };
        hash.update(&piece[..count]);
        into.write_all(&piece[..count]).map_err(Error::io(target))?;
        bytes += count as u64;
    }
    let sha256 = hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(Print { bytes, sha256 })
}

fn private_file(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().create(true).truncate(true).write(true).mode(0o600).open(path)
}

impl Draft {
    pub fn begin(kind: Kind, place: &Path, name: &str) -> Result<Self> {
        let folder = hidden(place, name, UNFINISHED);
        DirBuilder::new().mode(0o700).create(&folder).map_err(Error::io(&folder))?;
        let draft = Self {
            kind,
            name: name.to_owned(),
            place: place.to_owned(),
            folder,
            files: BTreeMap::new(),
            is_finished: false,
        };
        draft.seal::<()>(None)?;
        Ok(draft)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn put(&mut self, relative: &str, from: impl Read, source: &Path) -> Result<()> {
        let path = self.folder.join(relative);
        if let Some(folder) = path.parent() {
            private_folder(folder)?;
        }
        let mut file = private_file(&path).map_err(Error::io(&path))?;
        let print = poured(from, source, &mut file, &path)?;
        file.sync_all().map_err(Error::io(&path))?;
        self.files.insert(relative.to_owned(), print);
        Ok(())
    }

    fn seal<T: Serialize>(&self, about: Option<&T>) -> Result<()> {
        let seal = Seal {
            form: self.kind.form.to_owned(),
            name: self.name.clone(),
            is_whole: about.is_some(),
            about,
            files: self.files.clone(),
        };
        let text = serde_json::to_string_pretty(&seal).map_err(Error::Encode)?;
        let (path, fresh) = (self.folder.join(self.kind.seal), self.folder.join(FRESH_SEAL));
        let mut file = private_file(&fresh).map_err(Error::io(&fresh))?;
        file.write_all(text.as_bytes()).and_then(|()| file.sync_all()).map_err(Error::io(&fresh))?;
        fs::rename(&fresh, &path).map_err(Error::io(&path))?;
        remember_on_disk(&self.folder)
    }

    pub fn finish<T: Serialize + DeserializeOwned>(mut self, about: &T, replaces: bool) -> Result<Sealed<T>> {
        for folder in folders_in(&self.folder)? {
            remember_on_disk(&folder)?;
        }
        self.seal(Some(about))?;
        let sealed = read_back::<T>(self.kind, &self.folder).map_err(|problem| {
            Error::invalid(format!("it could not be read back as it was written: {problem}"))
        })?;
        let folder = self.place.join(&self.name);
        if replaces {
            remove(self.kind, &self.place, &self.name)?;
        }
        fs::rename(&self.folder, &folder).map_err(Error::io(&folder))?;
        self.is_finished = true;
        remember_on_disk(&self.place)?;
        Ok(sealed)
    }
}

impl Drop for Draft {
    fn drop(&mut self) {
        if !self.is_finished {
            let _ = remove_whole(self.kind, &self.folder);
        }
    }
}

fn folders_in(folder: &Path) -> Result<Vec<PathBuf>> {
    let mut folders = Vec::new();
    let mut waiting = vec![folder.to_owned()];
    while let Some(folder) = waiting.pop() {
        for entry in fs::read_dir(&folder).map_err(Error::io(&folder))? {
            let entry = entry.map_err(Error::io(&folder))?;
            if entry.file_type().map_err(Error::io(entry.path()))?.is_dir() {
                waiting.push(entry.path());
            }
        }
        folders.push(folder);
    }
    Ok(folders)
}

fn prints_in(folder: &Path, seal: &str) -> std::result::Result<BTreeMap<String, Print>, String> {
    let told = |error: Error| error.to_string();
    let mut prints = BTreeMap::new();
    for inside in folders_in(folder).map_err(told)? {
        for entry in fs::read_dir(&inside).map_err(|error| told(Error::io(&inside)(error)))? {
            let entry = entry.map_err(|error| told(Error::io(&inside)(error)))?;
            let path = entry.path();
            let file_type = entry.file_type().map_err(|error| told(Error::io(&path)(error)))?;
            let relative = path.strip_prefix(folder).unwrap_or(&path).to_string_lossy().into_owned();
            if file_type.is_dir() || relative == seal {
                continue;
            }
            if !file_type.is_file() {
                return Err(format!("{relative} is not a plain file"));
            }
            let file = File::open(&path).map_err(|error| told(Error::io(&path)(error)))?;
            let print = poured(file, &path, std::io::sink(), &path).map_err(told)?;
            prints.insert(relative, print);
        }
    }
    Ok(prints)
}

fn seal_in<T: DeserializeOwned>(kind: Kind, folder: &Path) -> std::result::Result<Seal<T>, String> {
    if !fs::symlink_metadata(folder).is_ok_and(|folder| folder.is_dir()) {
        return Err("it is not a folder".to_owned());
    }
    let path = folder.join(kind.seal);
    let text = fs::read_to_string(&path).map_err(|error| Error::io(&path)(error).to_string())?;
    let seal: Seal<T> =
        serde_json::from_str(&text).map_err(|_| format!("{} cannot be understood", kind.seal))?;
    (seal.form == kind.form).then_some(seal).ok_or_else(|| format!("{} is of another form", kind.seal))
}

pub(crate) fn has_seal(kind: Kind, folder: &Path) -> bool {
    fs::symlink_metadata(folder.join(kind.seal)).is_ok_and(|seal| seal.is_file())
}

pub(crate) fn told_by_its_seal<T: DeserializeOwned>(
    kind: Kind,
    folder: &Path,
) -> std::result::Result<Sealed<T>, String> {
    let seal = seal_in::<T>(kind, folder)?;
    let bytes = seal.files.values().map(|print| print.bytes).sum();
    match seal.about.filter(|_| seal.is_whole) {
        Some(about) => Ok(Sealed { name: seal.name, about, bytes }),
        None => Err("it was never finished".to_owned()),
    }
}

pub(crate) fn read_back<T: DeserializeOwned>(
    kind: Kind,
    folder: &Path,
) -> std::result::Result<Sealed<T>, String> {
    let sealed = told_by_its_seal(kind, folder)?;
    let known = seal_in::<IgnoredAny>(kind, folder)?.files;
    let found = prints_in(folder, kind.seal)?;
    if let Some(name) = known.keys().find(|name| !found.contains_key(*name)) {
        return Err(format!("{name} is missing"));
    }
    if let Some(name) = found.keys().find(|name| !known.contains_key(*name)) {
        return Err(format!("{name} was not put there by Life"));
    }
    match found.iter().find(|(name, print)| known.get(*name) != Some(print)) {
        Some((name, _)) => Err(format!("{name} is not as Life wrote it")),
        None => Ok(sealed),
    }
}

fn remove_whole(kind: Kind, folder: &Path) -> Result<()> {
    for entry in fs::read_dir(folder).map_err(Error::io(folder))? {
        let entry = entry.map_err(Error::io(folder))?;
        let path = entry.path();
        let is_folder = entry.file_type().map_err(Error::io(&path))?.is_dir();
        match is_folder {
            true => fs::remove_dir_all(&path),
            false if entry.file_name() == kind.seal => continue,
            false => fs::remove_file(&path),
        }
        .map_err(Error::io(&path))?;
    }
    let seal = folder.join(kind.seal);
    fs::remove_file(&seal).map_err(Error::io(&seal))?;
    fs::remove_dir(folder).map_err(Error::io(folder))
}

pub(crate) fn remove(kind: Kind, place: &Path, name: &str) -> Result<()> {
    let (folder, going) = (place.join(name), hidden(place, name, GOING));
    fs::rename(&folder, &going).map_err(Error::io(&folder))?;
    remove_whole(kind, &going)
}

pub(crate) fn clear_unfinished(kind: Kind, place: &Path) {
    let Ok(entries) = fs::read_dir(place) else { return };
    for entry in entries.flatten() {
        let is_own = |seal: Seal<IgnoredAny>| {
            [UNFINISHED, GOING].iter().any(|state| hidden(place, &seal.name, state) == entry.path())
        };
        if seal_in(kind, &entry.path()).is_ok_and(is_own) {
            let _ = remove_whole(kind, &entry.path());
        }
    }
}
