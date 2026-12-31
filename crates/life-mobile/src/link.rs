use crate::panel::count;
use jiff::Timestamp;
use life_sync::{Code, Device, Error, Home, Post, Reach, Refusal, State, ago, wait_for};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

#[derive(Debug, PartialEq, uniffi::Error)]
pub enum LinkError {
    NotACode,
    OldCode,
    SameName,
    Forgotten,
    NotReachable,
    OtherVersion,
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
            Error::Refused { why: Refusal::Stranger, .. } => Self::Forgotten,
            Error::Refused { why: Refusal::Unknown, .. } => Self::OtherVersion,
            Error::Life(_) | Error::State { .. } | Error::AlreadyRunning | Error::OtherFolder(_) => {
                Self::Broken { reason: error.to_string() }
            }
        }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Laptop {
    pub name: String,
    pub seen: Option<String>,
    pub has: Option<String>,
    pub lines_it_cannot_read: i32,
}

impl Laptop {
    fn of(device: Device) -> Self {
        Self {
            name: device.name,
            seen: device.seen.map(|seen| ago(seen, Timestamp::now())),
            has: device.has.map(|stamp| stamp.to_string()),
            lines_it_cannot_read: count(device.of_a_newer_life),
        }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Met {
    pub got: i32,
    pub sent: i32,
}

impl Met {
    fn of(met: &life_sync::Met) -> Self {
        Self { got: count(met.got), sent: count(met.sent) }
    }
}

#[derive(uniffi::Object)]
pub struct Link {
    home: Home,
    reach: Reach,
    one_at_a_time: Mutex<()>,
}

impl Link {
    pub fn reaching(reach: Reach, folder: String, device: String, state: String) -> Arc<Self> {
        let state = State::in_folder(PathBuf::from(state).join("sync"));
        let home = Home { root: folder.into(), name: device, state };
        Arc::new(Self { home, reach, one_at_a_time: Mutex::default() })
    }

    fn device(&self) -> Result<Option<Device>, LinkError> {
        Ok(self.home.state.devices()?.into_iter().next())
    }

    fn talk<Told>(
        &self,
        talk: impl AsyncFnOnce(&Post) -> life_sync::Result<Told>,
    ) -> Result<Told, LinkError> {
        let _turn = self.one_at_a_time.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(wait_for(async {
            let post = Post::open(self.home.clone(), self.reach).await?;
            let told = talk(&post).await;
            post.close().await;
            told
        })??)
    }
}

#[uniffi::export]
impl Link {
    #[uniffi::constructor]
    pub fn of(folder: String, device: String, state: String) -> Arc<Self> {
        Self::reaching(Reach::World, folder, device, state)
    }

    pub fn laptop(&self) -> Result<Option<Laptop>, LinkError> {
        Ok(self.device()?.map(Laptop::of))
    }

    pub fn join(&self, code: String) -> Result<Met, LinkError> {
        let code: Code = code.parse()?;
        self.talk(async |post| post.join(&code).await).map(|met| Met::of(&met))
    }

    pub fn sync(&self) -> Result<Option<Met>, LinkError> {
        let Some(device) = self.device()? else { return Ok(None) };
        self.talk(async |post| post.sync_with(&device).await).map(|met| Some(Met::of(&met)))
    }

    pub fn forget(&self) -> Result<(), LinkError> {
        Ok(self.home.state.forget_everyone()?)
    }
}

#[uniffi::export]
pub fn is_a_code(text: String) -> bool {
    text.parse::<Code>().is_ok()
}
