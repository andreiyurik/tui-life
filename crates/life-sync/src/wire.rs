use crate::error::{Error, Refusal, Result};
use iroh::endpoint::{RecvStream, SendStream};
use life_core::parcel::{Held, Parcel};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::time::timeout;

pub(crate) const LANGUAGE: &[u8] = b"life/sync/1";
pub(crate) const MOST_FROM_A_FRIEND: usize = 64 * 1024 * 1024;
pub(crate) const MOST_FROM_A_STRANGER: usize = 4 * 1024;
const PATIENCE: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Card {
    pub name: String,
    pub at: Vec<SocketAddr>,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "lowercase")]
pub(crate) enum Message {
    Pair { secret: String, card: Card },
    Welcome { card: Card },
    Sync { card: Card, held: Vec<Held> },
    Parcel { parcel: Parcel },
    Done { added: usize },
    Refused { why: Refusal },
}

pub(crate) async fn say(send: &mut SendStream, message: &Message) -> Result<()> {
    let bytes = serde_json::to_vec(message).map_err(Error::broken)?;
    let length = u32::try_from(bytes.len()).map_err(Error::broken)?;
    let sending = async {
        send.write_all(&length.to_be_bytes()).await?;
        send.write_all(&bytes).await
    };
    timeout(PATIENCE, sending).await.map_err(Error::broken)?.map_err(Error::broken)
}

pub(crate) async fn hear(recv: &mut RecvStream, most: usize) -> Result<Message> {
    let hearing = async {
        let mut length = [0; 4];
        recv.read_exact(&mut length).await.map_err(Error::broken)?;
        let length = usize::try_from(u32::from_be_bytes(length)).map_err(Error::broken)?;
        if length > most {
            return Err(Error::Broken("a message is too long".to_owned()));
        }
        let mut bytes = vec![0; length];
        recv.read_exact(&mut bytes).await.map_err(Error::broken)?;
        serde_json::from_slice(&bytes).map_err(Error::broken)
    };
    timeout(PATIENCE, hearing).await.map_err(Error::broken)?
}
