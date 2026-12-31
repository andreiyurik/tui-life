use crate::code::{Code, fresh_secret};
use crate::error::{Error, Result};
use iroh::{EndpointId, SecretKey};
use jiff::{SignedDuration, Timestamp, Unit};
use life_core::clock::Stamp;
use life_core::location::locked;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{ErrorKind, Write};
use std::net::SocketAddr;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

const KEY: &str = "key.json";
const DEVICES: &str = "devices.json";
const INVITATION: &str = "invitation.json";
const PLACE: &str = "place.json";
const ROOT: &str = "folder.json";
const RUNNING: &str = ".running";
const CHANGING: &str = ".changing";
const MOST_WRONG_TRIES: u32 = 5;
pub const CODE_LASTS: SignedDuration = SignedDuration::from_mins(10);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: EndpointId,
    pub name: String,
    pub since: Timestamp,
    pub seen: Option<Timestamp>,
    pub at: Vec<SocketAddr>,
    #[serde(default)]
    pub has: Option<Stamp>,
    #[serde(default)]
    pub of_a_newer_life: usize,
}

#[derive(Serialize, Deserialize)]
struct Invitation {
    secret: String,
    until: Timestamp,
    wrong_tries: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Place {
    pub id: EndpointId,
    pub at: Vec<SocketAddr>,
    pub port: u16,
}

#[derive(Clone, Debug)]
pub struct State {
    folder: PathBuf,
}

impl State {
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    pub fn devices(&self) -> Result<Vec<Device>> {
        Ok(self.read(DEVICES)?.unwrap_or_default())
    }

    pub(crate) fn device(&self, id: EndpointId) -> Result<Option<Device>> {
        Ok(self.devices()?.into_iter().find(|device| device.id == id))
    }

    pub(crate) fn add(&self, id: EndpointId, name: &str, at: &[SocketAddr]) -> Result<()> {
        let _lock = self.changing()?;
        let mut devices = self.devices()?;
        devices.retain(|device| device.id != id && device.name != name);
        devices.push(Device {
            id,
            name: name.to_owned(),
            since: Timestamp::now(),
            seen: None,
            at: at.to_vec(),
            has: None,
            of_a_newer_life: 0,
        });
        self.write(DEVICES, &devices)
    }

    pub(crate) fn saw(&self, id: EndpointId, name: &str, at: &[SocketAddr]) -> Result<()> {
        let _lock = self.changing()?;
        let mut devices = self.devices()?;
        let Some(device) = devices.iter_mut().find(|device| device.id == id) else { return Ok(()) };
        device.name = name.to_owned();
        device.seen = Some(Timestamp::now());
        device.at = at.to_vec();
        self.write(DEVICES, &devices)
    }

    pub(crate) fn gave(&self, id: EndpointId, has: Option<Stamp>, of_a_newer_life: usize) -> Result<()> {
        let _lock = self.changing()?;
        let mut devices = self.devices()?;
        let Some(device) = devices.iter_mut().find(|device| device.id == id) else { return Ok(()) };
        device.has = has;
        device.of_a_newer_life = of_a_newer_life;
        self.write(DEVICES, &devices)
    }

    pub fn forget_everyone(&self) -> Result<()> {
        let _lock = self.changing()?;
        self.write(DEVICES, &Vec::<Device>::new())?;
        self.remove(KEY)
    }

    pub fn forget(&self, name: &str) -> Result<bool> {
        let _lock = self.changing()?;
        let mut devices = self.devices()?;
        let before = devices.len();
        devices.retain(|device| device.name != name);
        let is_known = devices.len() != before;
        if is_known {
            self.write(DEVICES, &devices)?;
        }
        Ok(is_known)
    }

    pub fn invite(&self) -> Result<Option<Code>> {
        let Some(place) = self.read::<Place>(PLACE)? else { return Ok(None) };
        let _lock = self.changing()?;
        let secret = fresh_secret();
        let until = Timestamp::now() + CODE_LASTS;
        self.write(INVITATION, &Invitation { secret: secret.clone(), until, wrong_tries: 0 })?;
        Ok(Some(Code::new(place.id, secret, &place.at)))
    }

    pub fn end_invitation(&self) -> Result<()> {
        self.remove(INVITATION)
    }

    fn remove(&self, name: &str) -> Result<()> {
        let path = self.folder.join(name);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(Error::state(&path)(error)),
            _ => Ok(()),
        }
    }

    pub(crate) fn is_invitation_open(&self) -> Result<bool> {
        let invitation = self.read::<Invitation>(INVITATION)?;
        Ok(invitation.is_some_and(|invitation| Timestamp::now() < invitation.until))
    }

    pub(crate) fn accept_invitation(&self, secret: &str) -> Result<bool> {
        let _lock = self.changing()?;
        let Some(mut invitation) = self.read::<Invitation>(INVITATION)? else { return Ok(false) };
        let is_right = invitation.secret == secret && Timestamp::now() < invitation.until;
        invitation.wrong_tries += 1;
        if is_right || invitation.wrong_tries >= MOST_WRONG_TRIES || Timestamp::now() >= invitation.until {
            self.end_invitation()?;
        } else {
            self.write(INVITATION, &invitation)?;
        }
        Ok(is_right)
    }

    pub fn is_running(&self) -> Result<bool> {
        Ok(self.folder.join(RUNNING).exists() && self.run()?.is_none())
    }

    pub(crate) fn run(&self) -> Result<Option<File>> {
        self.create()?;
        let path = self.folder.join(RUNNING);
        let file = private().truncate(false).open(&path).map_err(Error::state(&path))?;
        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(error)) => Err(Error::state(&path)(error)),
        }
    }

    pub(crate) fn keep_to(&self, root: &Path) -> Result<()> {
        let _lock = self.changing()?;
        let root = std::path::absolute(root).map_err(Error::state(root))?;
        match self.read::<PathBuf>(ROOT)? {
            Some(known) if known != root => Err(Error::OtherFolder(known)),
            Some(_) => Ok(()),
            None => self.write(ROOT, &root),
        }
    }

    pub(crate) fn key(&self) -> Result<SecretKey> {
        let _lock = self.changing()?;
        if let Some(bytes) = self.read::<[u8; 32]>(KEY)? {
            return Ok(SecretKey::from_bytes(&bytes));
        }
        let key = SecretKey::generate();
        self.write(KEY, &key.to_bytes())?;
        Ok(key)
    }

    pub(crate) fn place(&self) -> Result<Option<Place>> {
        self.read(PLACE)
    }

    pub(crate) fn settle(&self, place: &Place) -> Result<()> {
        let _lock = self.changing()?;
        self.write(PLACE, place)
    }

    fn create(&self) -> Result<()> {
        fs::create_dir_all(&self.folder).map_err(Error::state(&self.folder))
    }

    fn changing(&self) -> Result<File> {
        self.create()?;
        Ok(locked(&self.folder.join(CHANGING))?)
    }

    fn read<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let path = self.folder.join(name);
        match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|error| Error::state(&path)(std::io::Error::new(ErrorKind::InvalidData, error))),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
            Err(error) => Err(Error::state(&path)(error)),
        }
    }

    fn write(&self, name: &str, value: &impl Serialize) -> Result<()> {
        let (path, fresh) = (self.folder.join(name), self.folder.join(format!(".{name}.new")));
        let text = serde_json::to_vec_pretty(value).map_err(Error::broken)?;
        write_private(&fresh, &text).and_then(|()| fs::rename(&fresh, &path)).map_err(Error::state(&path))
    }
}

pub fn ago(moment: Timestamp, now: Timestamp) -> String {
    let minutes = now.since(moment).ok().and_then(|span| span.total(Unit::Minute).ok()).unwrap_or(0.0);
    match minutes {
        ..1.0 => "just now".to_owned(),
        ..60.0 => format!("{minutes:.0} min ago"),
        ..1440.0 => format!("{:.0} h ago", minutes / 60.0),
        _ => format!("{:.0} days ago", minutes / 1440.0),
    }
}

fn private() -> OpenOptions {
    let mut options = OpenOptions::new();
    options.create(true).write(true).mode(0o600);
    options
}

fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = private().truncate(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_data()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tempfile::TempDir;

    fn invited() -> (TempDir, State, Code) {
        let folder = TempDir::new().unwrap();
        let state = State::in_folder(folder.path().join("sync"));
        let id = state.key().unwrap().public();
        state.settle(&Place { id, at: Vec::new(), port: 1 }).unwrap();
        let code = state.invite().unwrap().unwrap();
        (folder, state, code)
    }

    #[test]
    fn a_code_works_once() {
        let (_folder, state, code) = invited();
        assert!(state.accept_invitation(&code.secret).unwrap());
        assert!(!state.accept_invitation(&code.secret).unwrap());
    }

    #[test]
    fn five_wrong_tries_end_an_invitation() {
        let (_folder, state, code) = invited();
        for _ in 0..MOST_WRONG_TRIES {
            assert!(!state.accept_invitation("guess").unwrap());
        }
        assert!(!state.accept_invitation(&code.secret).unwrap());
    }

    #[test]
    fn a_late_code_is_refused() {
        let (_folder, state, code) = invited();
        let until = Timestamp::now() - SignedDuration::from_secs(1);
        let late = Invitation { secret: code.secret.clone(), until, wrong_tries: 0 };
        state.write(INVITATION, &late).unwrap();
        assert!(!state.accept_invitation(&code.secret).unwrap());
    }

    #[test]
    fn the_key_stays_the_same_and_only_its_owner_can_read_it() {
        let (folder, state, _) = invited();
        assert_eq!(state.key().unwrap().to_bytes(), state.key().unwrap().to_bytes());
        for name in [KEY, INVITATION] {
            let mode = fs::metadata(folder.path().join("sync").join(name)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "{name}");
        }
    }

    #[test]
    fn a_device_forgotten_during_a_sync_stays_forgotten() {
        let (_folder, state, _) = invited();
        let id = SecretKey::generate().public();
        state.add(id, "phone", &[]).unwrap();
        assert!(state.forget("phone").unwrap());
        state.saw(id, "phone", &[]).unwrap();
        assert_eq!(state.devices().unwrap(), []);
    }

    #[test]
    fn a_device_that_comes_back_with_a_new_key_replaces_its_old_self() {
        let (_folder, state, _) = invited();
        let (old, new) = (SecretKey::generate().public(), SecretKey::generate().public());
        state.add(old, "phone", &[]).unwrap();
        state.add(new, "phone", &[]).unwrap();
        let devices = state.devices().unwrap();
        assert_eq!(devices.iter().map(|device| device.id).collect::<Vec<_>>(), [new]);
    }

    #[test]
    fn devices_stay_with_one_data_folder() {
        let (folder, state, _) = invited();
        state.keep_to(&folder.path().join("life")).unwrap();
        state.keep_to(&folder.path().join("life")).unwrap();
        assert!(matches!(state.keep_to(&folder.path().join("sample")), Err(Error::OtherFolder(_))));
    }

    #[test]
    fn only_one_program_runs_at_a_time() {
        let (_folder, state, _) = invited();
        assert!(!state.is_running().unwrap());
        let running = state.run().unwrap();
        assert!(running.is_some() && state.is_running().unwrap());
        drop(running);
        assert!(!state.is_running().unwrap());
    }
}
