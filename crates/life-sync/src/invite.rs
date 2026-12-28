use crate::code::Code;
use crate::error::{Error, Result};
use crate::post::{Home, Post, Reach};
use crate::state::{CODE_LASTS, Device};
use jiff::Timestamp;
use std::future::Future;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc::unbounded_channel;
use tokio::time::sleep;

const GLANCE: Duration = Duration::from_millis(300);
const PLACE_IN_FILE: &str = "the program that keeps devices in sync has not started yet: try again";

pub fn wait_for<F: Future>(future: F) -> Result<F::Output> {
    let runtime = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build();
    Ok(runtime.map_err(Error::broken)?.block_on(future))
}

pub async fn invite(home: Home, reach: Reach, show: impl FnOnce(&Code)) -> Result<Option<Device>> {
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
    let (start, known) = (Timestamp::now(), state.devices()?);
    let code = state.invite()?.ok_or_else(|| Error::Broken(PLACE_IN_FILE.to_owned()))?;
    show(&code);
    let mut joined = None;
    while joined.is_none() && Timestamp::now() < start + CODE_LASTS {
        sleep(GLANCE).await;
        let is_used = !state.is_invitation_open()?;
        joined = state.devices()?.into_iter().find(|device| {
            let is_new = !known.iter().any(|known| known.id == device.id);
            device.seen.is_some_and(|seen| seen >= start) && (is_new || is_used)
        });
    }
    state.end_invitation()?;
    if let Some(post) = own {
        post.close().await;
    }
    Ok(joined)
}
