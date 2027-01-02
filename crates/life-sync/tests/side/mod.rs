#![allow(dead_code)]

use iroh::endpoint::{Connection, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointAddr, EndpointId, RelayMode, TransportAddr};
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp, Zoned};
use life_core::{Author, Change, Store, Today, fields};
use life_sync::{Code, Home, Invitation, News, Post, Reach, State};
use life_tools::errands::pocket::Pocket;
use life_tools::errands::shelf::Shelf;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::{Arc, LazyLock};
use std::time::Duration;
use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::{sleep, timeout};

const PATIENCE: Duration = Duration::from_secs(20);
const LANGUAGE: &[u8] = b"life/sync/1";

static DAY: LazyLock<Date> = LazyLock::new(|| Zoned::now().date());

pub fn today() -> Date {
    *DAY
}

pub fn task(text: &str) -> Change {
    Change::create("entry", fields! { "type": "task", "text": text, "state": "open", "day": today() })
}

pub async fn next(news: &mut UnboundedReceiver<News>) -> News {
    timeout(PATIENCE, news.recv()).await.unwrap().unwrap()
}

pub struct Device {
    folder: TempDir,
    pub name: &'static str,
}

impl Device {
    pub fn new(name: &'static str) -> Self {
        Self { folder: TempDir::new().unwrap(), name }
    }

    pub fn root(&self) -> PathBuf {
        self.folder.path().join("life")
    }

    pub fn state(&self) -> State {
        State::in_folder(self.folder.path().join("sync"))
    }

    pub fn home(&self) -> Home {
        Home::new(self.root(), self.name, self.state()).with_shelf(self.shelf())
    }

    pub fn shelf(&self) -> Shelf {
        Shelf::in_folder(self.folder.path().join("requests"))
    }

    pub fn pocket(&self) -> Pocket {
        Pocket::in_folder(self.folder.path().join("errands"))
    }

    pub fn store(&self) -> Store {
        Store::open(self.root(), self.name).unwrap()
    }

    pub fn add(&self, text: &str) {
        self.store().commit(Author::Me, vec![task(text)]).unwrap();
    }

    pub fn texts(&self) -> Vec<String> {
        let store = self.store();
        assert_eq!(store.issues().len(), store.devices_with_a_clock_ahead().len());
        let entries = Today::of(&store, today()).entries;
        let mut texts: Vec<String> = entries.into_iter().map(|entry| entry.text).collect();
        texts.sort();
        texts
    }

    pub async fn wait_for_text(&self, text: &str) {
        let is_there = async {
            while !self.texts().iter().any(|known| known == text) {
                sleep(Duration::from_millis(20)).await;
            }
        };
        timeout(PATIENCE, is_there).await.unwrap();
    }

    pub async fn post(&self) -> Arc<Post> {
        Arc::new(Post::open(self.home(), Reach::Nearby).await.unwrap())
    }

    pub async fn post_after_another(&self) -> Arc<Post> {
        let opening = async {
            loop {
                match Post::open(self.home(), Reach::Nearby).await {
                    Ok(post) => return Arc::new(post),
                    Err(_) => sleep(Duration::from_millis(100)).await,
                }
            }
        };
        timeout(PATIENCE, opening).await.unwrap()
    }

    pub async fn stay(&self) -> (Arc<Post>, UnboundedReceiver<News>) {
        let post = self.post().await;
        let (sender, news) = unbounded_channel();
        let staying = Arc::clone(&post);
        tokio::spawn(async move { staying.stay(sender).await });
        (post, news)
    }

    pub fn invite(&self) -> Invitation {
        self.state().invite().unwrap().unwrap()
    }
}

pub fn framed(message: &Value) -> Vec<u8> {
    let bytes = serde_json::to_vec(message).unwrap();
    [&u32::try_from(bytes.len()).unwrap().to_be_bytes()[..], &bytes].concat()
}

fn part_of(code: &Code, index: usize) -> String {
    let text = code.to_string();
    text.strip_prefix("LIFE:").unwrap().split('/').nth(index).unwrap().to_owned()
}

pub struct Stranger {
    pub name: &'static str,
    connection: Connection,
    laptop: EndpointAddr,
    endpoint: Endpoint,
}

impl Stranger {
    pub async fn holding(code: &Code) -> Self {
        Self::knocking(code, code).await.unwrap()
    }

    pub async fn knocking(door: &Code, wanted: &Code) -> Option<Self> {
        let id = EndpointId::from_z32(&part_of(wanted, 0).to_ascii_lowercase()).unwrap();
        let text = door.to_string();
        let parts = text.strip_prefix("LIFE:").unwrap().split('/');
        let at = parts.skip(2).map(|part| TransportAddr::Ip(part.parse().unwrap()));
        let endpoint = Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled);
        Self::reaching(endpoint.bind().await.unwrap(), EndpointAddr::from_parts(id, at)).await
    }

    pub async fn on_a_relay_only(code: &Code) -> Self {
        let id = EndpointId::from_z32(&part_of(code, 0).to_ascii_lowercase()).unwrap();
        let far = Endpoint::builder(presets::N0).clear_ip_transports().bind().await.unwrap();
        let reaching = async {
            loop {
                match Self::reaching(far.clone(), EndpointAddr::new(id)).await {
                    Some(stranger) => return stranger,
                    None => sleep(Duration::from_secs(1)).await,
                }
            }
        };
        timeout(3 * PATIENCE, reaching).await.unwrap()
    }

    async fn reaching(endpoint: Endpoint, laptop: EndpointAddr) -> Option<Self> {
        let connection = endpoint.connect(laptop.clone(), LANGUAGE).await.ok()?;
        Some(Self { name: "phone", connection, laptop, endpoint })
    }

    pub async fn back(&self) -> Self {
        Self::reaching(self.endpoint.clone(), self.laptop.clone()).await.unwrap()
    }

    pub fn ways(&self) -> Vec<TransportAddr> {
        self.connection.paths().iter().map(|path| path.remote_addr().clone()).collect()
    }

    pub fn card(&self) -> Value {
        json!({ "name": self.name, "at": [], "revision": 1 })
    }

    pub fn pair(&self, code: &Code) -> Value {
        json!({ "say": "pair", "secret": part_of(code, 1), "card": self.card() })
    }

    pub fn sync(&self) -> Value {
        json!({ "say": "sync", "card": self.card(), "held": [] })
    }

    pub fn parcel(&self, text: &str) -> Value {
        self.parcel_written(text, Timestamp::now(), 0)
    }

    pub fn parcel_written(&self, text: &str, at: Timestamp, count: u32) -> Value {
        let line = json!({
            "id": format!("{at:.3}/{count}/{}", self.name), "by": "me", "do": "set", "kind": "entry",
            "ref": text, "fields": { "type": "task", "text": text, "state": "open", "day": today() }
        });
        let month = at.strftime("%Y-%m").to_string();
        let parcel = json!({ "device": self.name, "month": month, "lines": format!("{line}\n") });
        json!({ "say": "parcel", "parcel": parcel })
    }

    pub async fn talk(&self) -> Talk {
        let (send, recv) = self.connection.open_bi().await.unwrap();
        Talk { send, recv }
    }

    pub async fn wait_until_cut_off(&self) {
        timeout(Duration::from_secs(5), self.connection.closed()).await.unwrap();
    }
}

pub struct Talk {
    send: SendStream,
    recv: RecvStream,
}

impl Talk {
    pub async fn say(&mut self, message: &Value) {
        self.send(&framed(message)).await.unwrap();
    }

    pub async fn say_half(&mut self, message: &Value) -> Vec<u8> {
        let mut bytes = framed(message);
        let rest = bytes.split_off(bytes.len() / 2);
        self.send(&bytes).await.unwrap();
        sleep(Duration::from_millis(500)).await;
        rest
    }

    pub async fn send(&mut self, bytes: &[u8]) -> Result<(), iroh::endpoint::WriteError> {
        self.send.write_all(bytes).await
    }

    pub async fn hear(&mut self) -> Option<Value> {
        let hearing = async {
            let mut length = [0; 4];
            self.recv.read_exact(&mut length).await.ok()?;
            let mut bytes = vec![0; u32::from_be_bytes(length) as usize];
            self.recv.read_exact(&mut bytes).await.ok()?;
            serde_json::from_slice(&bytes).ok()
        };
        timeout(PATIENCE, hearing).await.unwrap()
    }
}

pub fn days(count: i64) -> SignedDuration {
    SignedDuration::from_hours(24 * count)
}

pub struct OldLaptop {
    pub code: Code,
    _endpoint: Endpoint,
}

impl OldLaptop {
    pub async fn stays() -> Self {
        Self::of(LANGUAGE, true).await
    }

    pub async fn speaking(language: &[u8]) -> Self {
        Self::of(language, true).await
    }

    pub async fn silent_after_the_welcome() -> Self {
        Self::of(LANGUAGE, false).await
    }

    async fn of(language: &[u8], is_answering: bool) -> Self {
        let endpoint = Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled);
        let endpoint = endpoint.alpns(vec![language.to_vec()]).bind().await.unwrap();
        let port = endpoint.bound_sockets().iter().find(|socket| socket.is_ipv4()).unwrap().port();
        let code = format!("LIFE:{}/{}/127.0.0.1:{port}", endpoint.id().to_z32(), "0".repeat(32));
        let staying = endpoint.clone();
        tokio::spawn(async move {
            while let Some(incoming) = staying.accept().await {
                let Ok(connection) = incoming.await else { return };
                while let Ok((send, recv)) = connection.accept_bi().await {
                    answer_as_before(Talk { send, recv }, is_answering).await;
                }
            }
        });
        Self { code: code.parse().unwrap(), _endpoint: endpoint }
    }
}

async fn answer_as_before(mut talk: Talk, is_answering: bool) {
    let card = json!({ "name": "laptop", "at": [] });
    match talk.hear().await.unwrap()["say"].as_str().unwrap() {
        "pair" => return talk.say(&json!({ "say": "welcome", "card": card })).await,
        "talk" => return talk.say(&json!({ "say": "refused", "why": "unknown" })).await,
        _ => {}
    }
    if !is_answering {
        return sleep(PATIENCE).await;
    }
    talk.say(&json!({ "say": "sync", "card": card, "held": [] })).await;
    talk.say(&json!({ "say": "done", "added": 0 })).await;
    while talk.hear().await.unwrap()["say"] != "done" {}
    talk.say(&json!({ "say": "done", "added": 0 })).await;
}
