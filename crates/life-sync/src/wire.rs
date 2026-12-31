use crate::error::{Error, Refusal, Result};
use iroh::endpoint::{RecvStream, SendStream};
use life_core::clock::Stamp;
use life_core::parcel::{Held, LeftOut, Parcel};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::time::timeout;

pub(crate) const LANGUAGE: &[u8] = b"life/sync/1";
pub(crate) const REVISION: u32 = 1;
pub(crate) const MOST_FROM_A_FRIEND: usize = 16 * 1024 * 1024;
pub(crate) const MOST_FROM_A_STRANGER: usize = 4 * 1024;
pub(crate) const PATIENCE: Duration = Duration::from_secs(30);
pub(crate) const PATIENCE_WITH_A_STRANGER: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Card {
    pub name: String,
    pub at: Vec<SocketAddr>,
    #[serde(default)]
    pub revision: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Receipt {
    pub added: usize,
    pub of_a_newer_life: usize,
    pub has: Option<Stamp>,
    pub too_far_ahead: LeftOut,
}

#[derive(Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "say", rename_all = "lowercase")]
pub(crate) enum Message {
    Pair {
        secret: String,
        card: Card,
    },
    Welcome {
        card: Card,
    },
    Sync {
        card: Card,
        held: Vec<Held>,
    },
    Parcel {
        parcel: Parcel,
    },
    Done(Receipt),
    Refused {
        why: Refusal,
    },
    #[serde(other)]
    Unknown,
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

pub(crate) async fn hear(recv: &mut RecvStream) -> Result<Message> {
    hear_at_most(recv, MOST_FROM_A_FRIEND, PATIENCE).await
}

pub(crate) async fn hear_at_most(recv: &mut RecvStream, most: usize, patience: Duration) -> Result<Message> {
    let hearing = async {
        let mut length = [0; 4];
        recv.read_exact(&mut length).await.map_err(Error::broken)?;
        let length = usize::try_from(u32::from_be_bytes(length)).map_err(Error::broken)?;
        if length > most {
            return Err(Error::Broken("a message is too long".to_owned()));
        }
        let mut bytes = vec![0; length];
        recv.read_exact(&mut bytes).await.map_err(Error::broken)?;
        serde_json::from_slice(&bytes).map_err(|_| Error::OtherVersion)
    };
    timeout(patience, hearing).await.map_err(Error::broken)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_of_a_newer_life_are_heard_as_unknown_and_not_as_a_broken_line() {
        let request: Message = serde_json::from_str(r#"{"say":"request","text":"Move it"}"#).unwrap();
        assert_eq!(request, Message::Unknown);
        let refused: Message = serde_json::from_str(r#"{"say":"refused","why":"asleep"}"#).unwrap();
        assert_eq!(refused, Message::Refused { why: Refusal::Unknown });
        let done: Message = serde_json::from_str(r#"{"say":"done","added":2}"#).unwrap();
        assert_eq!(done, Message::Done(Receipt { added: 2, ..Receipt::default() }));
    }
}
