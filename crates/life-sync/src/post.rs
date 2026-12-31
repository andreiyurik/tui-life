use crate::code::{Code, address};
use crate::error::{Error, Refusal, Result};
use crate::state::{Device, Place, State};
use crate::wire::{Card, LANGUAGE, MOST_FROM_A_FRIEND, MOST_FROM_A_STRANGER, Message, hear, say};
use iroh::endpoint::{Connection, Incoming, RecvStream, SendStream, presets};
use iroh::{Endpoint, EndpointId, RelayMode, SecretKey};
use life_core::Store;
use life_core::clock::is_device_name;
use life_core::parcel::{Held, Taken, bytes_held, held, latest_of, parcels_for, take_in};
use std::collections::BTreeMap;
use std::fs::File;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::time::{Instant, sleep, timeout};

const CONNECTING: Duration = Duration::from_secs(12);
const FINDING_ADDRESSES: Duration = Duration::from_secs(3);
const LOOK_AROUND: Duration = Duration::from_millis(100);
const SAYING_GOODBYE: Duration = Duration::from_secs(5);
const ROUND: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_secs(15 * 60);

#[derive(Clone, Debug)]
pub struct Home {
    pub root: PathBuf,
    pub name: String,
    pub state: State,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    World,
    Nearby,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Met {
    pub name: String,
    pub got: usize,
    pub sent: usize,
    pub clashes: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Paired(String),
    Synced(Met),
    Trouble(String),
}

struct Round {
    bytes: Option<u64>,
    failures: u32,
    next: Instant,
}

pub struct Post {
    home: Home,
    endpoint: Endpoint,
    rounds: Mutex<BTreeMap<EndpointId, Round>>,
    _running: File,
}

impl Post {
    pub async fn open(home: Home, reach: Reach) -> Result<Self> {
        let running = home.state.run()?.ok_or(Error::AlreadyRunning)?;
        home.state.keep_to(&home.root)?;
        let key = home.state.key()?;
        let port = home.state.place()?.map_or(0, |place| place.port);
        let endpoint = match bind(&key, reach, port).await {
            Err(_) if port != 0 => bind(&key, reach, 0).await?,
            bound => bound?,
        };
        let post = Self { home, endpoint, rounds: Mutex::default(), _running: running };
        let _ = timeout(FINDING_ADDRESSES, async {
            while post.addresses().is_empty() {
                sleep(LOOK_AROUND).await;
            }
        })
        .await;
        post.settle()?;
        Ok(post)
    }

    pub async fn close(&self) {
        self.endpoint.close().await;
    }

    pub async fn join(&self, code: &Code) -> Result<Met> {
        let connection = self.connect("the other device", code.id, &code.at).await?;
        let (mut send, mut recv) = connection.open_bi().await.map_err(Error::broken)?;
        say(&mut send, &Message::Pair { secret: code.secret.clone(), card: self.card() }).await?;
        let card = match hear(&mut recv, MOST_FROM_A_STRANGER).await? {
            Message::Welcome { card } => card,
            Message::Refused { why } => {
                return Err(Error::Refused { by: "the other device".to_owned(), why });
            }
            _ => return Err(unexpected()),
        };
        check(&card)?;
        self.home.state.add(code.id, &card.name, &card.at)?;
        self.ask(&connection, &card.name).await
    }

    pub async fn sync_with(&self, device: &Device) -> Result<Met> {
        let connection = self.connect(&device.name, device.id, &device.at).await?;
        self.ask(&connection, &device.name).await
    }

    pub async fn stay(self: &Arc<Self>, news: UnboundedSender<News>) {
        tokio::join!(self.listen(news.clone()), self.pass_on(news));
    }

    async fn listen(self: &Arc<Self>, news: UnboundedSender<News>) {
        while let Some(incoming) = self.endpoint.accept().await {
            let (post, news) = (Arc::clone(self), news.clone());
            tokio::spawn(async move {
                if let Err(error) = post.answer(incoming, &news).await {
                    let _ = news.send(News::Trouble(error.to_string()));
                }
            });
        }
    }

    async fn pass_on(&self, news: UnboundedSender<News>) {
        while !self.endpoint.is_closed() {
            let passed = self.pass_on_once(&news).await;
            if let Err(error) = passed {
                let _ = news.send(News::Trouble(error.to_string()));
            }
            sleep(ROUND).await;
        }
    }

    async fn pass_on_once(&self, news: &UnboundedSender<News>) -> Result<()> {
        self.settle()?;
        for device in self.home.state.devices()? {
            if !self.is_due(device.id)? {
                continue;
            }
            match self.sync_with(&device).await {
                Ok(met) => {
                    let _ = news.send(News::Synced(met));
                }
                Err(error) => {
                    self.wait_longer(device.id);
                    if !matches!(error, Error::NoConnection(_)) {
                        let _ = news.send(News::Trouble(error.to_string()));
                    }
                }
            }
        }
        Ok(())
    }

    fn is_due(&self, id: EndpointId) -> Result<bool> {
        let bytes = bytes_held(&self.home.root)?;
        let rounds = self.rounds.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(rounds.get(&id).is_none_or(|round| round.bytes != Some(bytes) && Instant::now() >= round.next))
    }

    fn wait_longer(&self, id: EndpointId) {
        let mut rounds = self.rounds.lock().unwrap_or_else(PoisonError::into_inner);
        let round = rounds.entry(id).or_insert(Round { bytes: None, failures: 0, next: Instant::now() });
        let pause = ROUND.saturating_mul(1 << round.failures.min(10)).min(LONGEST_PAUSE);
        round.failures += 1;
        round.next = Instant::now() + pause;
    }

    fn met(&self, id: EndpointId, card: &Card, bytes: u64) -> Result<()> {
        self.home.state.saw(id, &card.name, &card.at)?;
        let mut rounds = self.rounds.lock().unwrap_or_else(PoisonError::into_inner);
        rounds.insert(id, Round { bytes: Some(bytes), failures: 0, next: Instant::now() });
        Ok(())
    }

    async fn connect(&self, name: &str, id: EndpointId, at: &[SocketAddr]) -> Result<Connection> {
        let connecting = self.endpoint.connect(address(id, at), LANGUAGE);
        let connection = timeout(CONNECTING, connecting).await.ok().and_then(std::result::Result::ok);
        connection.ok_or_else(|| Error::NoConnection(name.to_owned()))
    }

    async fn ask(&self, connection: &Connection, name: &str) -> Result<Met> {
        let (mut send, mut recv) = connection.open_bi().await.map_err(Error::broken)?;
        let bytes = bytes_held(&self.home.root)?;
        say(&mut send, &self.offer()?).await?;
        let (card, theirs) = match hear(&mut recv, MOST_FROM_A_FRIEND).await? {
            Message::Sync { card, held } => (card, held),
            Message::Refused { why } => return Err(Error::Refused { by: name.to_owned(), why }),
            _ => return Err(unexpected()),
        };
        check(&card)?;
        let (taken, _) = self.take(&mut recv).await?;
        let latest = latest_of(&self.home.root, &self.home.name)?;
        self.give(&mut send, &theirs, taken.added).await?;
        let Message::Done { added, of_a_newer_life } = hear(&mut recv, MOST_FROM_A_FRIEND).await? else {
            return Err(unexpected());
        };
        self.home.state.gave(connection.remote_id(), latest, of_a_newer_life)?;
        connection.close(0u32.into(), b"done");
        self.met(connection.remote_id(), &card, bytes + taken.bytes)?;
        Ok(Met { name: card.name, got: taken.added, sent: added, clashes: taken.clashes })
    }

    async fn answer(&self, incoming: Incoming, news: &UnboundedSender<News>) -> Result<()> {
        let connection = incoming.await.map_err(Error::broken)?;
        let id = connection.remote_id();
        while let Ok((mut send, mut recv)) = connection.accept_bi().await {
            let is_known = self.home.state.device(id)?.is_some();
            let most = if is_known { MOST_FROM_A_FRIEND } else { MOST_FROM_A_STRANGER };
            match hear(&mut recv, most).await? {
                Message::Pair { secret, card } => {
                    check(&card)?;
                    let is_invited = self.home.state.accept_invitation(&secret)?;
                    if !is_known && !is_invited {
                        refuse(&mut send, Refusal::OldCode).await?;
                    } else if card.name == self.home.name {
                        refuse(&mut send, Refusal::SameName).await?;
                    } else {
                        self.home.state.add(id, &card.name, &card.at)?;
                        let _ = news.send(News::Paired(card.name));
                        say(&mut send, &Message::Welcome { card: self.card() }).await?;
                    }
                }
                Message::Sync { card, held } if is_known => {
                    check(&card)?;
                    let bytes = bytes_held(&self.home.root)?;
                    say(&mut send, &self.offer()?).await?;
                    self.give(&mut send, &held, 0).await?;
                    let (taken, sent) = self.take(&mut recv).await?;
                    say(&mut send, &self.done(taken.added)?).await?;
                    let _ = send.finish();
                    let _ = timeout(SAYING_GOODBYE, connection.closed()).await;
                    self.met(id, &card, bytes + taken.bytes)?;
                    let met = Met { name: card.name, got: taken.added, sent, clashes: taken.clashes };
                    let _ = news.send(News::Synced(met));
                }
                _ if is_known => refuse(&mut send, Refusal::Unknown).await?,
                _ => refuse(&mut send, Refusal::Stranger).await?,
            }
            let _ = send.finish();
        }
        Ok(())
    }

    async fn give(&self, send: &mut SendStream, theirs: &[Held], added: usize) -> Result<()> {
        for parcel in parcels_for(&self.home.root, theirs)? {
            say(send, &Message::Parcel { parcel }).await?;
        }
        say(send, &self.done(added)?).await
    }

    fn done(&self, added: usize) -> Result<Message> {
        let of_a_newer_life = Store::open(&self.home.root, &self.home.name)?.lines_of_a_newer_life();
        Ok(Message::Done { added, of_a_newer_life })
    }

    async fn take(&self, recv: &mut RecvStream) -> Result<(Taken, usize)> {
        let mut taken = Taken::default();
        loop {
            match hear(recv, MOST_FROM_A_FRIEND).await? {
                Message::Parcel { parcel } => taken += take_in(&self.home.root, &parcel)?,
                Message::Done { added, .. } => return Ok((taken, added)),
                _ => return Err(unexpected()),
            }
        }
    }

    fn offer(&self) -> Result<Message> {
        Ok(Message::Sync { card: self.card(), held: held(&self.home.root)? })
    }

    fn card(&self) -> Card {
        Card { name: self.home.name.clone(), at: self.addresses() }
    }

    fn addresses(&self) -> Vec<SocketAddr> {
        self.endpoint.addr().ip_addrs().copied().collect()
    }

    fn settle(&self) -> Result<()> {
        let port = self.endpoint.bound_sockets().iter().find(|socket| socket.is_ipv4()).map(SocketAddr::port);
        let place = Place { id: self.endpoint.id(), at: self.addresses(), port: port.unwrap_or_default() };
        if self.home.state.place()?.as_ref() != Some(&place) {
            self.home.state.settle(&place)?;
        }
        Ok(())
    }
}

async fn bind(key: &SecretKey, reach: Reach, port: u16) -> Result<Endpoint> {
    let builder = match reach {
        Reach::World => Endpoint::builder(presets::N0),
        Reach::Nearby => Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled),
    };
    let builder = builder.secret_key(key.clone()).alpns(vec![LANGUAGE.to_vec()]);
    let builder = builder.bind_addr((Ipv4Addr::UNSPECIFIED, port)).map_err(Error::broken)?;
    builder.bind().await.map_err(Error::broken)
}

async fn refuse(send: &mut SendStream, why: Refusal) -> Result<()> {
    say(send, &Message::Refused { why }).await
}

fn check(card: &Card) -> Result<()> {
    is_device_name(&card.name).then_some(()).ok_or_else(unexpected)
}

fn unexpected() -> Error {
    Error::Broken("the other device answered in an unknown way: update Life on both".to_owned())
}
