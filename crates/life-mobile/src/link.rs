use crate::life::THIS;
use crate::panel::count;
use jiff::Timestamp;
use life_sync::{Code, Company, Device, Error, Home, OpenPost, Post, Reach, Refusal, State, ago};
use life_tools::errands::pocket::Pocket;
use std::collections::BTreeSet;
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::thread;
use std::time::{Duration, Instant};

const LET_OTHERS_IN: Duration = Duration::from_millis(50);
const UNTIL_THE_ONE_BEFORE_IS_CLOSED: Duration = Duration::from_secs(20);

#[derive(Clone, Debug, PartialEq, uniffi::Error)]
pub enum LinkError {
    NotACode,
    OldCode,
    SameName,
    Forgotten,
    NotReachable,
    OtherVersion,
    LaptopCannotSave,
    WrongDates { devices: String },
    TwoOfOneName { left_out: i32 },
    Broken { reason: String },
}

impl fmt::Display for LinkError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{self:?}")
    }
}

impl std::error::Error for LinkError {}

impl From<Error> for LinkError {
    fn from(error: Error) -> Self {
        match error {
            Error::NotACode => Self::NotACode,
            Error::NoConnection(_) | Error::Broken(_) => Self::NotReachable,
            Error::Refused { why: Refusal::OldCode, .. } => Self::OldCode,
            Error::Refused { why: Refusal::SameName, .. } => Self::SameName,
            Error::Refused { why: Refusal::Stranger, .. } | Error::Forgotten(_) => Self::Forgotten,
            Error::Refused { why: Refusal::Unknown, .. } | Error::OtherVersion => Self::OtherVersion,
            Error::Refused { why: Refusal::CannotSave, .. } => Self::LaptopCannotSave,
            Error::Life(_)
            | Error::State { .. }
            | Error::AlreadyRunning
            | Error::AlreadyInviting
            | Error::OtherFolder(_) => Self::Broken { reason: error.to_string() },
        }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Laptop {
    pub name: String,
    pub seen: Option<String>,
    pub has: Option<String>,
    pub lines_it_cannot_read: i32,
    pub name_of_this_phone: String,
}

impl Laptop {
    fn of(device: Device, this: String) -> Self {
        Self {
            name: device.name,
            seen: device.seen.map(|seen| ago(seen, Timestamp::now())),
            has: device.has.map(|stamp| stamp.to_string()),
            lines_it_cannot_read: count(device.of_a_newer_life),
            name_of_this_phone: this,
        }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Met {
    pub got: i32,
    pub sent: i32,
    pub clock: Option<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Joined {
    pub trouble: Option<LinkError>,
    pub clock: Option<String>,
}

fn unless_left_here<Told>(told: life_sync::Result<Told>) -> Result<Option<Told>, LinkError> {
    match told {
        Ok(told) => Ok(Some(told)),
        Err(Error::Forgotten(_)) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn clock_of(met: &life_sync::Met) -> Option<String> {
    met.brought_back.as_ref().map(|back| back.told(THIS))
}

impl Met {
    fn of(met: &life_sync::Met) -> Result<Self, LinkError> {
        let wrong: BTreeSet<&str> =
            met.left_here.keys().chain(met.left_there.keys()).map(String::as_str).collect();
        if !wrong.is_empty() {
            let devices = wrong.into_iter().collect::<Vec<_>>().join(" and ");
            return Err(LinkError::WrongDates { devices });
        }
        match () {
            () if met.is_outdated => Err(LinkError::OtherVersion),
            () if met.clashes > 0 => Err(LinkError::TwoOfOneName { left_out: count(met.clashes) }),
            () => Ok(Self { got: count(met.got), sent: count(met.sent), clock: clock_of(met) }),
        }
    }
}

#[derive(uniffi::Object)]
pub struct Link {
    home: Home,
    reach: Reach,
    pub(crate) pocket: Pocket,
    one_at_a_time: Mutex<()>,
    shared: Mutex<Weak<OpenPost>>,
}

impl Link {
    pub fn reaching(reach: Reach, folder: String, device: String, state: String) -> Arc<Self> {
        let state = PathBuf::from(state);
        let pocket = Pocket::in_folder(state.join("errands"));
        let home = Home::new(folder, &device, State::in_folder(state.join("sync")));
        Arc::new(Self { home, reach, pocket, one_at_a_time: Mutex::default(), shared: Mutex::default() })
    }

    pub(crate) fn device(&self) -> Result<Option<Device>, LinkError> {
        Ok(self.home.state.devices()?.into_iter().next())
    }

    fn talk<Told>(
        &self,
        talk: impl AsyncFnOnce(&Post) -> life_sync::Result<Told>,
    ) -> life_sync::Result<Told> {
        let _turn = self.one_at_a_time.lock().unwrap_or_else(PoisonError::into_inner);
        self.post()?.wait_for(talk)
    }

    pub(crate) fn post(&self) -> life_sync::Result<Arc<OpenPost>> {
        let began = Instant::now();
        loop {
            match self.post_if_the_one_before_is_closed() {
                Err(Error::AlreadyRunning) if began.elapsed() < UNTIL_THE_ONE_BEFORE_IS_CLOSED => {
                    thread::sleep(LET_OTHERS_IN);
                }
                opened => return opened,
            }
        }
    }

    fn post_if_the_one_before_is_closed(&self) -> life_sync::Result<Arc<OpenPost>> {
        let mut shared = self.shared.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(open) = shared.upgrade() {
            return Ok(open);
        }
        let open = Arc::new(OpenPost::open(self.home.clone(), self.reach)?);
        *shared = Arc::downgrade(&open);
        Ok(open)
    }
}

#[uniffi::export]
impl Link {
    #[uniffi::constructor]
    pub fn of(folder: String, device: String, state: String) -> Arc<Self> {
        Self::reaching(Reach::World, folder, device, state)
    }

    pub fn laptop(&self) -> Result<Option<Laptop>, LinkError> {
        Ok(self.device()?.map(|device| Laptop::of(device, self.home.name.clone())))
    }

    pub fn join(&self, code: String) -> Result<Option<Joined>, LinkError> {
        let code: Code = code.parse()?;
        let joined = unless_left_here(self.talk(async |post| post.join(&code, Company::One).await))?;
        let Some(joined) = joined else { return Ok(None) };
        self.pocket.lose_what_was_never_answered().map_err(Error::from)?;
        Ok(match unless_left_here(joined.first) {
            Ok(None) => None,
            Ok(Some(met)) => Some(Joined { trouble: Met::of(&met).err(), clock: clock_of(&met) }),
            Err(trouble) => Some(Joined { trouble: Some(trouble), clock: None }),
        })
    }

    pub fn sync(&self) -> Result<Option<Met>, LinkError> {
        let Some(device) = self.device()? else { return Ok(None) };
        let met = unless_left_here(self.talk(async |post| post.sync_with(&device).await))?;
        met.map(|met| Met::of(&met)).transpose()
    }

    pub fn forget(&self) -> Result<(), LinkError> {
        self.home.state.forget_everyone()?;
        *self.shared.lock().unwrap_or_else(PoisonError::into_inner) = Weak::new();
        Ok(())
    }
}

#[uniffi::export]
pub fn is_a_code(text: String) -> bool {
    text.parse::<Code>().is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use life_sync::LeftOut;

    fn refused(met: life_sync::Met) -> LinkError {
        Met::of(&met).unwrap_err()
    }

    #[test]
    fn a_line_that_is_still_closing_is_waited_for_and_never_told_as_a_trouble() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
        let link = || Link::reaching(Reach::Nearby, path("life"), "phone".to_owned(), path("state"));
        let before = link().post().unwrap();
        let closing = thread::spawn(move || {
            thread::sleep(Duration::from_millis(1500));
            drop(before);
        });
        assert!(link().post().is_ok());
        closing.join().unwrap();
    }

    #[test]
    fn a_laptop_is_forgotten_at_once_while_another_line_is_still_waited_for() {
        let folder = tempfile::tempdir().unwrap();
        let path = |name: &str| folder.path().join(name).to_str().unwrap().to_owned();
        let link = || Link::reaching(Reach::Nearby, path("life"), "phone".to_owned(), path("state"));
        let before = link().post().unwrap();
        let waiting = link();
        let opening = {
            let waiting = waiting.clone();
            thread::spawn(move || waiting.post().is_ok())
        };
        thread::sleep(Duration::from_millis(300));
        let began = Instant::now();
        waiting.forget().unwrap();
        assert!(began.elapsed() < Duration::from_secs(3), "{:?}", began.elapsed());
        drop(before);
        assert!(opening.join().unwrap());
    }

    #[test]
    fn an_exchange_that_left_something_out_is_not_told_as_in_sync() {
        let met = life_sync::Met::default();
        assert_eq!(Met::of(&met), Ok(Met { got: 0, sent: 0, clock: None }));
        assert_eq!(refused(life_sync::Met { is_outdated: true, ..met.clone() }), LinkError::OtherVersion);
        assert_eq!(
            refused(life_sync::Met { clashes: 2, ..met.clone() }),
            LinkError::TwoOfOneName { left_out: 2 }
        );
        let ahead = |name: &str| LeftOut::from([(name.to_owned(), 1)]);
        assert_eq!(
            refused(life_sync::Met { left_here: ahead("desktop"), left_there: ahead("phone"), ..met }),
            LinkError::WrongDates { devices: "desktop and phone".to_owned() }
        );
    }
}
