use crate::clock::{device_name_from, is_device_name};
use crate::error::{Error, Result};
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::env;
use std::fs::{self, DirBuilder, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

pub(crate) const ONLY_FOR_THIS_PERSON: u32 = 0o600;
const OTHERS_MAY_LOOK_IN: u32 = 0o055;
const OTHERS_MAY_PASS: u32 = 0o011;

pub fn own_folder(variable: &str, usual: &str) -> PathBuf {
    env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(usual))
        .join("life")
}

pub fn state_folder() -> PathBuf {
    own_folder("XDG_STATE_HOME", ".local/state")
}

pub fn locked(path: &Path) -> Result<File> {
    let mut options = OpenOptions::new();
    let options = options.create(true).truncate(false).write(true).mode(ONLY_FOR_THIS_PERSON);
    let file = options.open(path).map_err(Error::io(path))?;
    file.lock().map_err(Error::io(path))?;
    Ok(file)
}

pub fn private_folder(folder: &Path) -> Result<()> {
    DirBuilder::new().recursive(true).mode(0o700).create(folder).map_err(Error::io(folder))
}

pub(crate) fn private_file(path: &Path) -> std::io::Result<File> {
    OpenOptions::new().create(true).truncate(true).write(true).mode(ONLY_FOR_THIS_PERSON).open(path)
}

pub fn replace_private_file(folder: &Path, name: &str, text: &str) -> Result<()> {
    let (path, fresh) = (folder.join(name), folder.join(format!(".{name}.new")));
    let written = private_file(&fresh).and_then(|mut file| file.write_all(text.as_bytes()));
    written.and_then(|()| fs::rename(&fresh, &path)).map_err(Error::io(&path))
}

pub fn read_private<T: DeserializeOwned>(path: &Path) -> Result<Option<T>> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|error| Error::io(path)(std::io::Error::new(ErrorKind::InvalidData, error))),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Error::io(path)(error)),
    }
}

pub fn write_private(folder: &Path, name: &str, value: &impl Serialize) -> Result<()> {
    let text = serde_json::to_vec(value).map_err(Error::Encode)?;
    let (path, fresh) = (folder.join(name), folder.join(format!(".{name}.new")));
    let written = private_file(&fresh).and_then(|mut file| {
        file.write_all(&text)?;
        file.sync_data()
    });
    written.and_then(|()| fs::rename(&fresh, &path)).map_err(Error::io(&path))
}

pub fn remove_if_there(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(Error::io(path)(error)),
        _ => Ok(()),
    }
}

pub(crate) fn replace_file(folder: &Path, name: &str, text: &str) -> Result<()> {
    let (path, fresh) = (folder.join(name), folder.join(format!(".{name}.new")));
    let written = private_file(&fresh).and_then(|mut file| {
        if let Ok(present) = fs::metadata(&path) {
            file.set_permissions(present.permissions())?;
        }
        file.write_all(text.as_bytes())
    });
    written.and_then(|()| fs::rename(&fresh, &path)).map_err(Error::io(&path))
}

pub fn may_others_look_in(folder: &Path) -> bool {
    let Ok(folder) = fs::canonicalize(folder) else { return false };
    let rights = |path: &Path| fs::metadata(path).map_or(0, |path| path.permissions().mode());
    rights(&folder) & OTHERS_MAY_LOOK_IN != 0
        && folder.ancestors().all(|above| rights(above) & OTHERS_MAY_PASS != 0)
}

#[derive(Clone, Debug)]
pub struct Location {
    pub root: PathBuf,
    pub device: String,
}

impl Location {
    pub fn from_environment() -> Result<Self> {
        let home = env::var_os("HOME").map(PathBuf::from).ok_or_else(|| Error::invalid("HOME is not set"))?;
        let root = env::var_os("LIFE_DIR").map_or_else(|| home.join("life"), PathBuf::from);
        let device = match env::var("LIFE_DEVICE") {
            Ok(name) if is_device_name(&name) => name,
            Ok(name) => return Err(Error::DeviceName(name)),
            Err(_) => fs::read_to_string("/etc/hostname")
                .ok()
                .and_then(|name| device_name_from(&name))
                .unwrap_or_else(|| "desktop".to_owned()),
        };
        Ok(Self { root, device })
    }
}
