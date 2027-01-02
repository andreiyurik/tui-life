use crate::code::{Code, fresh_secret};
use crate::error::{Error, Refusal, Result};
use crate::wire::{Card, REVISION, Receipt};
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
const INVITING: &str = ".inviting";
const MOST_WRONG_TRIES: u32 = 5;
pub const CODE_LASTS: SignedDuration = SignedDuration::from_mins(10);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Device {
    pub id: EndpointId,
    pub name: String,
    #[serde(default)]
    joined_as: String,
    pub since: Timestamp,
    pub seen: Option<Timestamp>,
    pub at: Vec<SocketAddr>,
    #[serde(default)]
    pub has: Option<Stamp>,
    #[serde(default)]
    pub of_a_newer_life: usize,
    #[serde(default)]
    pub is_outdated: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Company {
    Many,
    One,
}

pub struct Invitation {
    pub code: Code,
    _open: File,
}

#[derive(Serialize, Deserialize)]
struct Invited {
    secret: String,
    until: Timestamp,
    wrong_tries: u32,
    #[serde(default)]
    ended: Option<Ending>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Ending {
    TriedWrongly,
    SameName,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Standing {
    Open,
    Ended(Ending),
    Over,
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

impl Device {
    fn fresh(id: EndpointId, card: &Card) -> Self {
        Self {
            id,
            name: card.name.clone(),
            joined_as: card.name.clone(),
            since: Timestamp::now(),
            seen: None,
            at: card.at.clone(),
            has: None,
            of_a_newer_life: 0,
            is_outdated: false,
        }
    }

    pub fn joined_as(&self) -> &str {
        if self.joined_as.is_empty() { &self.name } else { &self.joined_as }
    }

    fn is_called(&self, name: &str) -> bool {
        self.name == name || self.joined_as() == name
    }

    fn renew(&mut self, card: &Card) {
        self.joined_as = self.joined_as().to_owned();
        self.name.clone_from(&card.name);
        self.at.clone_from(&card.at);
    }
}

impl State {
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    pub fn devices(&self) -> Result<Vec<Device>> {
        Ok(self.read(DEVICES)?.unwrap_or_default())
    }

    pub(crate) fn is_known(&self, id: EndpointId) -> Result<bool> {
        Ok(self.devices()?.iter().any(|device| device.id == id))
    }

    pub(crate) fn admit(
        &self,
        id: EndpointId,
        secret: &str,
        own: &str,
        card: &Card,
    ) -> Result<Option<Refusal>> {
        let _lock = self.changing()?;
        let mut devices = self.devices()?;
        let known = devices.iter().position(|device| device.id == id);
        let is_invited = self.is_right(secret)?;
        let is_taken = devices.iter().any(|device| {
            device.id != id && device.is_called(&card.name) && !(is_invited && device.name == card.name)
        });
        let refusal = match () {
            () if known.is_none() && !is_invited => Some(Refusal::OldCode),
            () if card.name == own || is_taken => Some(Refusal::SameName),
            () => None,
        };
        if refusal.is_none() {
            match known.filter(|_| !is_invited) {
                Some(place) => devices[place].renew(card),
                None => {
                    devices.retain(|device| device.id != id && device.name != card.name);
                    devices.push(Device::fresh(id, card));
                }
            }
            self.write(DEVICES, &devices)?;
        }
        match refusal {
            Some(Refusal::SameName) if is_invited => self.end_with(Ending::SameName)?,
            _ if is_invited => self.end_invitation()?,
            _ => {}
        }
        Ok(refusal)
    }

    pub(crate) fn keep(&self, own: EndpointId, id: EndpointId, card: &Card, company: Company) -> Result<()> {
        let _lock = self.changing()?;
        let own_key = self.read::<[u8; 32]>(KEY)?.map(|bytes| SecretKey::from_bytes(&bytes).public());
        if own_key != Some(own) {
            return Err(Error::Forgotten(card.name.clone()));
        }
        let mut devices = self.devices()?;
        devices.retain(|device| company == Company::Many && device.id != id && device.name != card.name);
        devices.push(Device::fresh(id, card));
        self.write(DEVICES, &devices)
    }

    pub(crate) fn is_name_of_another(&self, id: EndpointId, name: &str) -> Result<bool> {
        Ok(self.devices()?.iter().any(|device| device.id != id && device.is_called(name)))
    }

    pub(crate) fn saw(&self, id: EndpointId, card: &Card, is_whole: bool) -> Result<()> {
        let _lock = self.changing()?;
        let mut devices = self.devices()?;
        let Some(device) = devices.iter_mut().find(|device| device.id == id) else { return Ok(()) };
        device.renew(card);
        if is_whole {
            device.seen = Some(Timestamp::now());
        }
        self.write(DEVICES, &devices)
    }

    pub(crate) fn gave(&self, id: EndpointId, card: &Card, receipt: &Receipt) -> Result<()> {
        let _lock = self.changing()?;
        let mut devices = self.devices()?;
        let Some(device) = devices.iter_mut().find(|device| device.id == id) else { return Ok(()) };
        device.is_outdated = card.revision < REVISION;
        if !device.is_outdated {
            device.has.clone_from(&receipt.has);
        }
        device.of_a_newer_life = receipt.of_a_newer_life;
        self.write(DEVICES, &devices)
    }

    pub fn forget_everyone(&self) -> Result<()> {
        let _lock = self.changing()?;
        self.write(DEVICES, &Vec::<Device>::new())?;
        self.remove(KEY)
    }

    pub fn forget(&self, name: &str) -> Result<bool> {
        Ok(self.forget_by_name(name)?.is_some())
    }

    pub(crate) fn forget_by_name(&self, name: &str) -> Result<Option<EndpointId>> {
        let _lock = self.changing()?;
        let mut devices = self.devices()?;
        let joined = devices.iter().position(|device| device.joined_as() == name);
        let Some(place) = joined.or_else(|| devices.iter().position(|device| device.name == name)) else {
            return Ok(None);
        };
        let forgotten = devices.remove(place);
        self.write(DEVICES, &devices)?;
        Ok(Some(forgotten.id))
    }

    pub fn invite(&self) -> Result<Option<Invitation>> {
        let Some(place) = self.read::<Place>(PLACE)? else { return Ok(None) };
        let _lock = self.changing()?;
        let open = self.hold(INVITING)?.ok_or(Error::AlreadyInviting)?;
        let secret = fresh_secret();
        let until = Timestamp::now() + CODE_LASTS;
        self.write(INVITATION, &Invited { secret: secret.clone(), until, wrong_tries: 0, ended: None })?;
        Ok(Some(Invitation { code: Code::new(place.id, secret, &place.at), _open: open }))
    }

    pub(crate) fn end_invitation(&self) -> Result<()> {
        self.remove(INVITATION)
    }

    fn remove(&self, name: &str) -> Result<()> {
        let path = self.folder.join(name);
        match fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(Error::state(&path)(error)),
            _ => Ok(()),
        }
    }

    fn end_with(&self, ending: Ending) -> Result<()> {
        match self.read::<Invited>(INVITATION)? {
            Some(invitation) => self.write(INVITATION, &Invited { ended: Some(ending), ..invitation }),
            None => Ok(()),
        }
    }

    pub(crate) fn invitation_stands(&self) -> Result<Standing> {
        let invitation = self.read::<Invited>(INVITATION)?;
        Ok(match invitation {
            Some(Invited { ended: Some(ending), .. }) => Standing::Ended(ending),
            Some(invitation) if Timestamp::now() < invitation.until => Standing::Open,
            _ => Standing::Over,
        })
    }

    fn is_right(&self, secret: &str) -> Result<bool> {
        let Some(mut invitation) = self.read::<Invited>(INVITATION)? else { return Ok(false) };
        if invitation.ended.is_some() {
            return Ok(false);
        }
        let is_shown = self.hold(INVITING)?.is_none() && Timestamp::now() < invitation.until;
        if is_shown && invitation.secret == secret {
            return Ok(true);
        }
        invitation.wrong_tries += 1;
        if !is_shown {
            self.end_invitation()?;
        } else {
            let is_enough = invitation.wrong_tries >= MOST_WRONG_TRIES;
            let ended = is_enough.then_some(Ending::TriedWrongly);
            self.write(INVITATION, &Invited { ended, ..invitation })?;
        }
        Ok(false)
    }

    pub fn is_running(&self) -> Result<bool> {
        Ok(self.folder.join(RUNNING).exists() && self.run()?.is_none())
    }

    pub(crate) fn run(&self) -> Result<Option<File>> {
        self.hold(RUNNING)
    }

    fn hold(&self, name: &str) -> Result<Option<File>> {
        self.create()?;
        let path = self.folder.join(name);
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

    pub fn belongs_to(&self, root: &Path) -> bool {
        self.read::<PathBuf>(ROOT).is_ok_and(|known| known.is_some_and(|known| known == root))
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

    const OWN: &str = "desktop";

    fn card(name: &str) -> Card {
        Card { name: name.to_owned(), at: Vec::new(), revision: REVISION }
    }

    fn someone() -> EndpointId {
        SecretKey::generate().public()
    }

    fn admits(state: &State, id: EndpointId, name: &str, secret: &str) -> bool {
        state.admit(id, secret, OWN, &card(name)).unwrap().is_none()
    }

    fn known(state: &State) -> Vec<EndpointId> {
        state.devices().unwrap().iter().map(|device| device.id).collect()
    }

    fn invited() -> (TempDir, State, Invitation) {
        let folder = TempDir::new().unwrap();
        let state = State::in_folder(folder.path().join("sync"));
        let id = state.key().unwrap().public();
        state.settle(&Place { id, at: Vec::new(), port: 1 }).unwrap();
        let code = state.invite().unwrap().unwrap();
        (folder, state, code)
    }

    #[test]
    fn a_code_works_once() {
        let (_folder, state, invitation) = invited();
        assert!(admits(&state, someone(), "phone", &invitation.code.secret));
        assert!(!admits(&state, someone(), "tablet", &invitation.code.secret));
    }

    #[test]
    fn five_wrong_tries_end_an_invitation() {
        let (_folder, state, invitation) = invited();
        for _ in 0..MOST_WRONG_TRIES {
            assert!(!admits(&state, someone(), "phone", "guess"));
        }
        assert!(!admits(&state, someone(), "phone", &invitation.code.secret));
    }

    #[test]
    fn a_late_code_is_refused() {
        let (_folder, state, invitation) = invited();
        let until = Timestamp::now() - SignedDuration::from_secs(1);
        let late = Invited { secret: invitation.code.secret.clone(), until, wrong_tries: 0, ended: None };
        state.write(INVITATION, &late).unwrap();
        assert!(!admits(&state, someone(), "phone", &invitation.code.secret));
    }

    #[test]
    fn a_code_ends_with_the_program_that_shows_it() {
        let (_folder, state, invitation) = invited();
        assert!(matches!(state.invite(), Err(Error::AlreadyInviting)));
        let secret = invitation.code.secret.clone();
        drop(invitation);
        assert!(!admits(&state, someone(), "phone", &secret));
        assert!(state.invite().unwrap().is_some());
    }

    #[test]
    fn a_known_device_cannot_take_the_name_of_another_without_a_code() {
        let (_folder, state, invitation) = invited();
        let (phone, tablet) = (someone(), someone());
        assert!(admits(&state, phone, "phone", &invitation.code.secret));
        drop(invitation);
        let invitation = state.invite().unwrap().unwrap();
        assert!(admits(&state, tablet, "tablet", &invitation.code.secret));
        assert!(!admits(&state, tablet, "phone", "") && !admits(&state, tablet, OWN, ""));
        assert_eq!(known(&state), [phone, tablet]);
    }

    #[test]
    fn a_join_that_is_forgotten_before_it_ends_leaves_nobody() {
        let (_folder, state, _) = invited();
        let own = state.key().unwrap().public();
        state.keep(own, someone(), &card("laptop"), Company::One).unwrap();
        state.forget_everyone().unwrap();
        let late = state.keep(own, someone(), &card("laptop"), Company::One);
        assert!(matches!(late, Err(Error::Forgotten(_))));
        assert_eq!(known(&state), []);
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
        let (_folder, state, invitation) = invited();
        let id = someone();
        assert!(admits(&state, id, "phone", &invitation.code.secret));
        assert!(state.forget("phone").unwrap());
        state.saw(id, &card("phone"), true).unwrap();
        assert!(!admits(&state, id, "phone", &invitation.code.secret));
        assert_eq!(known(&state), []);
    }

    #[test]
    fn a_device_that_comes_back_with_a_new_key_replaces_its_old_self() {
        let (_folder, state, invitation) = invited();
        let new = someone();
        assert!(admits(&state, someone(), "phone", &invitation.code.secret));
        drop(invitation);
        assert!(admits(&state, new, "phone", &state.invite().unwrap().unwrap().code.secret));
        assert_eq!(known(&state), [new]);
    }

    #[test]
    fn a_device_that_takes_another_name_is_forgotten_by_the_name_it_joined_with() {
        let (_folder, state, invitation) = invited();
        let (phone, other) = (someone(), someone());
        assert!(admits(&state, phone, "phone", &invitation.code.secret));
        drop(invitation);
        state.saw(phone, &card("innocent"), true).unwrap();
        state.saw(phone, &card("another"), true).unwrap();
        assert!(state.is_name_of_another(other, "phone").unwrap());
        let invitation = state.invite().unwrap().unwrap();
        assert!(!admits(&state, other, "phone", &invitation.code.secret));
        assert_eq!(state.invitation_stands().unwrap(), Standing::Ended(Ending::SameName));
        assert_eq!(state.devices().unwrap()[0].joined_as(), "phone");
        assert!(state.forget("phone").unwrap() && known(&state).is_empty());
    }

    #[test]
    fn a_device_stored_before_names_were_kept_is_known_by_the_name_it_had() {
        let (_folder, state, invitation) = invited();
        assert!(admits(&state, someone(), "phone", &invitation.code.secret));
        let mut devices = state.devices().unwrap();
        devices[0].joined_as.clear();
        state.write(DEVICES, &devices).unwrap();
        state.saw(devices[0].id, &card("another"), true).unwrap();
        assert!(state.forget("phone").unwrap());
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
