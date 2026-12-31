use crate::code::Code;
use crate::error::{Error, Result};
use crate::post::{Home, Post, Reach};
use crate::state::{Device, Ending, Standing, State};
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::{Instant, sleep};

const GLANCE: Duration = Duration::from_millis(300);
const FIRST_SYNC_ELSEWHERE: Duration = Duration::from_secs(30);
const LAST_ANSWER: Duration = Duration::from_secs(3);
const PLACE_IN_FILE: &str = "the program that keeps devices in sync has not started yet: try again";

pub fn wait_for<F: Future>(future: F) -> Result<F::Output> {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build();
    Ok(runtime.map_err(Error::broken)?.block_on(future))
}

#[derive(Debug)]
pub enum Step<'a> {
    Code(&'a Code),
    Joined(&'a Device),
}

#[derive(Debug, PartialEq)]
pub enum Invited {
    Synced(Device),
    Joined(Device),
    TriedWrongly,
    SameName,
    Nobody,
}

pub async fn invite(home: Home, reach: Reach, tell: impl FnMut(Step<'_>)) -> Result<Invited> {
    let state = home.state.clone();
    let own = match Post::open(home, reach).await {
        Ok(post) => Some(Arc::new(post)),
        Err(Error::AlreadyRunning) => None,
        Err(error) => return Err(error),
    };
    if let Some(post) = own.clone() {
        let (sender, _) = unbounded_channel();
        tokio::spawn(async move { post.stay(sender).await });
    }
    let invited = await_someone(&state, own.as_deref(), tell).await;
    if let Some(post) = own {
        post.close().await;
    }
    invited
}

async fn await_someone(state: &State, own: Option<&Post>, mut tell: impl FnMut(Step<'_>)) -> Result<Invited> {
    let known = state.devices()?;
    let invitation = state.invite()?.ok_or_else(|| Error::Broken(PLACE_IN_FILE.to_owned()))?;
    tell(Step::Code(&invitation.code));
    let device = loop {
        sleep(GLANCE).await;
        let standing = state.invitation_stands()?;
        let is_new =
            |device: &Device| !known.iter().any(|known| known.id == device.id && known.since == device.since);
        if let Some(device) = state.devices()?.into_iter().find(is_new) {
            break device;
        }
        let ended = match standing {
            Standing::Open => continue,
            Standing::Ended(Ending::TriedWrongly) => Invited::TriedWrongly,
            Standing::Ended(Ending::SameName) => Invited::SameName,
            Standing::Over => Invited::Nobody,
        };
        let end = Instant::now() + LAST_ANSWER;
        while own.is_some_and(Post::is_talking) && Instant::now() < end {
            sleep(GLANCE).await;
        }
        state.end_invitation()?;
        return Ok(ended);
    };
    tell(Step::Joined(&device));
    let joined = Instant::now();
    loop {
        let now = state.devices()?.into_iter().find(|known| known.id == device.id);
        match now {
            Some(now) if now.seen.is_some() => return Ok(Invited::Synced(now)),
            Some(_) if own.map_or(joined.elapsed() < FIRST_SYNC_ELSEWHERE, Post::is_talking) => {}
            _ => return Ok(Invited::Joined(device)),
        }
        sleep(GLANCE).await;
    }
}
