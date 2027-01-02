use crate::error::{Error, Refusal, Result};
use iroh::endpoint::{RecvStream, SendStream};
use life_core::clock::Stamp;
use life_core::parcel::{Held, LeftOut, Parcel};
use life_tools::errands::{Carried, Told};
use serde::{Deserialize, Serialize};
use std::net::SocketAddr;
use std::time::Duration;
use tokio::time::timeout;

pub(crate) const LANGUAGE: &[u8] = b"life/sync/1";
pub(crate) const REVISION: u32 = 1;
pub(crate) const MOST_FROM_A_FRIEND: usize = 16 * 1024 * 1024;
const MOST_IN_A_TALK: usize = 1024 * 1024;
const MOST_TOLD: usize = 4 * 1024 * 1024;
const MAY_BE_LONG: [&[u8]; 4] =
    [br#"{"say":"parcel""#, br#"{"say":"sync""#, br#"{"say":"done""#, br#"{"say":"told""#];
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
    Talk {
        carried: Carried,
    },
    Told {
        told: Told,
    },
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

fn too_long() -> Error {
    Error::Broken("a message is too long".to_owned())
}

fn may_be_as_long(bytes: &[u8]) -> bool {
    bytes.len() <= MOST_IN_A_TALK || MAY_BE_LONG.iter().any(|beginning| bytes.starts_with(beginning))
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
            return Err(too_long());
        }
        let mut bytes = vec![0; length];
        recv.read_exact(&mut bytes).await.map_err(Error::broken)?;
        if !may_be_as_long(&bytes) {
            return Err(too_long());
        }
        match serde_json::from_slice(&bytes).map_err(|_| Error::OtherVersion)? {
            Message::Told { .. } if length > MOST_TOLD => Err(too_long()),
            message => Ok(message),
        }
    };
    timeout(patience, hearing).await.map_err(Error::broken)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_message_says_first_what_it_is_or_is_not_read_at_all() {
        let filled = |beginning: &str| format!("{beginning}{}", " ".repeat(MOST_IN_A_TALK + 1)).into_bytes();
        let parcel = Parcel { device: "phone".to_owned(), month: "2027-01".to_owned(), lines: String::new() };
        let messages = [
            Message::Parcel { parcel },
            Message::Sync {
                card: Card { name: String::new(), at: Vec::new(), revision: 1 },
                held: Vec::new(),
            },
            Message::Done(Receipt::default()),
            Message::Told { told: Told::default() },
        ];
        for message in messages {
            assert!(may_be_as_long(&filled(&serde_json::to_string(&message).unwrap())), "{message:?}");
        }
        for hidden in [r#"{"say":"talk","#, r#"{"carried":{"stop":["#, r#" {"say":"parcel""#, ""] {
            assert!(!may_be_as_long(&filled(hidden)), "{hidden}");
        }
        assert!(may_be_as_long(br#"{"say":"talk"}"#));
    }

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
