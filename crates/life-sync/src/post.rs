use crate::code::{Code, address};
use crate::error::{Error, Refusal, Result};
use crate::state::{Company, Device, Place, State};
use crate::wire::{
    Card, LANGUAGE, MOST_FROM_A_FRIEND, MOST_FROM_A_STRANGER, Message, PATIENCE, PATIENCE_WITH_A_STRANGER,
    REVISION, Receipt, hear, hear_at_most, say,
};
use iroh::endpoint::{
    ConnectError, ConnectingError, Connection, ConnectionError, Incoming, PortmapperConfig, RecvStream,
    SendStream, TransportErrorCode, VarInt, presets,
};
use iroh::{Endpoint, EndpointId, RelayMode, SecretKey};
use jiff::Timestamp;
use life_core::Store;
use life_core::clock::is_device_name;
use life_core::parcel::{Held, LeftOut, Parcel, Taken, bytes_held, held, latest_of, parcels_for, take_in};
use life_core::store::{BroughtBack, confirm};
use life_tools::errands::shelf::Shelf;
use std::collections::BTreeMap;
use std::fs::File;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::{Notify, Semaphore};
use tokio::time::{Instant, sleep, timeout};

const CONNECTING: Duration = Duration::from_secs(12);
const FINDING_ADDRESSES: Duration = Duration::from_secs(3);
const LOOK_AROUND: Duration = Duration::from_millis(100);
const TRIES_TO_RUN_ALONE: u32 = 5;
const SAYING_GOODBYE: Duration = Duration::from_secs(5);
const ROUND: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_secs(15 * 60);
pub(crate) const GLANCE: Duration = Duration::from_millis(200);
const MOST_STRANGERS: usize = 8;
const NO_COMMON_LANGUAGE: u8 = 120;
const THE_OTHER: &str = "the other device";
const DONE: VarInt = VarInt::from_u32(0);
pub(crate) const FORGOTTEN: VarInt = VarInt::from_u32(1);
const TOO_MANY: VarInt = VarInt::from_u32(2);

#[derive(Clone, Debug)]
pub struct Home {
    pub root: PathBuf,
    pub name: String,
    pub state: State,
    pub(crate) shelf: Option<Shelf>,
    pub(crate) clock: fn() -> Timestamp,
}

impl Home {
    pub fn new(root: impl Into<PathBuf>, name: &str, state: State) -> Self {
        Self { root: root.into(), name: name.to_owned(), state, shelf: None, clock: Timestamp::now }
    }

    pub fn with_clock(self, clock: fn() -> Timestamp) -> Self {
        Self { clock, ..self }
    }

    pub fn with_shelf(self, shelf: Shelf) -> Self {
        Self { shelf: Some(shelf), ..self }
    }

    pub fn forget(&self, name: &str) -> Result<bool> {
        let forgotten = self.state.forget_by_name(name)?;
        if let (Some(id), Some(shelf)) = (forgotten, &self.shelf) {
            shelf.forget(&id.to_string())?;
        }
        Ok(forgotten.is_some())
    }

    fn store(&self) -> Result<Store> {
        Ok(Store::open(&self.root, &self.name)?.with_clock(self.clock))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    World,
    Nearby,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Met {
    pub name: String,
    pub got: usize,
    pub sent: usize,
    pub clashes: usize,
    pub left_here: LeftOut,
    pub left_there: LeftOut,
    pub is_outdated: bool,
    pub brought_back: Option<BroughtBack>,
}

#[derive(Debug)]
pub struct Joined {
    pub name: String,
    pub first: Result<Met>,
}

impl Met {
    fn is_whole(&self) -> bool {
        self.left_here.is_empty() && self.left_there.is_empty() && self.clashes == 0
    }

    fn is_settled(&self) -> bool {
        self.left_here.is_empty() && self.left_there.is_empty() && !self.is_outdated
    }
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

struct Talking<'a>(&'a AtomicUsize);

impl<'a> Talking<'a> {
    fn on(talks: &'a AtomicUsize) -> Self {
        talks.fetch_add(1, Ordering::SeqCst);
        Self(talks)
    }
}

impl Drop for Talking<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct Post {
    pub(crate) home: Home,
    pub(crate) endpoint: Endpoint,
    pub(crate) line: tokio::sync::Mutex<Option<Connection>>,
    rounds: Mutex<BTreeMap<EndpointId, Round>>,
    strangers: Semaphore,
    talks: AtomicUsize,
    _running: File,
}

impl Post {
    pub async fn open(home: Home, reach: Reach) -> Result<Self> {
        let running = run_alone(&home.state).await?;
        home.state.keep_to(&home.root)?;
        if let Some(shelf) = &home.shelf {
            shelf.keep_to(&home.root)?;
        }
        let key = home.state.key()?;
        let port = home.state.place()?.map_or(0, |place| place.port);
        let endpoint = match bind(&key, reach, port).await {
            Err(_) if port != 0 => bind(&key, reach, 0).await?,
            bound => bound?,
        };
        let post = Self {
            home,
            endpoint,
            line: tokio::sync::Mutex::default(),
            rounds: Mutex::default(),
            strangers: Semaphore::new(MOST_STRANGERS),
            talks: AtomicUsize::new(0),
            _running: running,
        };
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

    pub async fn join(&self, code: &Code, company: Company) -> Result<Joined> {
        let connection = self.connect(THE_OTHER, code.id, &code.at).await?;
        let (mut send, mut recv) = connection.open_bi().await.map_err(Error::broken)?;
        say(&mut send, &Message::Pair { secret: code.secret.clone(), card: self.card() }).await?;
        let card = match hear_at_most(&mut recv, MOST_FROM_A_STRANGER, PATIENCE).await? {
            Message::Welcome { card } => card,
            Message::Refused { why } => return Err(Error::Refused { by: THE_OTHER.to_owned(), why }),
            _ => return Err(Error::OtherVersion),
        };
        check(&card)?;
        self.home.state.keep(self.endpoint.id(), code.id, &card, company)?;
        let first = self.meet(&connection, &card.name).await;
        Ok(Joined { name: card.name, first })
    }

    pub async fn sync_with(&self, device: &Device) -> Result<Met> {
        self.still_knows(device.id, &device.name)?;
        let connection = self.connect(&device.name, device.id, &device.at).await?;
        self.still_knows(device.id, &device.name)?;
        self.meet(&connection, &device.name).await
    }

    pub async fn stay(self: &Arc<Self>, news: UnboundedSender<News>) {
        tokio::join!(self.listen(news.clone()), self.pass_on(news));
    }

    async fn listen(self: &Arc<Self>, news: UnboundedSender<News>) {
        while let Some(incoming) = self.endpoint.accept().await {
            let (post, news) = (Arc::clone(self), news.clone());
            tokio::spawn(async move {
                match post.answer(incoming, &news).await {
                    Ok(()) | Err(Error::Forgotten(_)) => {}
                    Err(error) => {
                        let _ = news.send(News::Trouble(error.to_string()));
                    }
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
        self.keep_only_requests_of_known_devices()?;
        for device in self.home.state.devices()? {
            if !self.is_due(device.id)? || !self.home.state.is_known(device.id)? {
                continue;
            }
            match self.sync_with(&device).await {
                Ok(met) => {
                    let _ = news.send(News::Synced(met));
                }
                Err(error) => {
                    self.wait_longer(device.id);
                    if !matches!(error, Error::NoConnection(_) | Error::Forgotten(_)) {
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

    fn met(&self, id: EndpointId, card: &Card, bytes: u64, met: &Met) -> Result<()> {
        self.home.state.saw(id, card, met.is_whole())?;
        let round = match met.is_settled() {
            true => Round { bytes: Some(bytes), failures: 0, next: Instant::now() },
            false => Round { bytes: None, failures: 0, next: Instant::now() + LONGEST_PAUSE },
        };
        self.rounds.lock().unwrap_or_else(PoisonError::into_inner).insert(id, round);
        Ok(())
    }

    pub(crate) fn is_talking(&self) -> bool {
        self.talks.load(Ordering::SeqCst) > 0
    }

    pub(crate) fn still_knows(&self, id: EndpointId, name: &str) -> Result<()> {
        let is_known = self.home.state.is_known(id)?;
        is_known.then_some(()).ok_or_else(|| Error::Forgotten(name.to_owned()))
    }

    pub(crate) async fn forgotten(&self, id: EndpointId) {
        while self.home.state.is_known(id).unwrap_or(true) {
            sleep(GLANCE).await;
        }
    }

    pub(crate) async fn connect(&self, name: &str, id: EndpointId, at: &[SocketAddr]) -> Result<Connection> {
        match timeout(CONNECTING, self.endpoint.connect(address(id, at), LANGUAGE)).await {
            Ok(Ok(connection)) => Ok(connection),
            Ok(Err(error)) if speaks_another_language(&error) => Err(Error::OtherVersion),
            _ => Err(Error::NoConnection(name.to_owned())),
        }
    }

    async fn meet(&self, connection: &Connection, name: &str) -> Result<Met> {
        let id = connection.remote_id();
        let meeting = async {
            let met = self.ask(connection, name).await?;
            match self.bring_lines_back(&met.left_there)? {
                Some(back) => Ok(Met { brought_back: Some(back), ..self.ask(connection, name).await? }),
                None => Ok(met),
            }
        };
        let met = tokio::select! {
            met = meeting => met,
            () = self.forgotten(id) => Err(Error::Forgotten(name.to_owned())),
        };
        let is_forgotten_there = is_forgotten_by_the_other(connection);
        let is_forgotten_here = matches!(met, Err(Error::Forgotten(_)));
        connection.close(if is_forgotten_here { FORGOTTEN } else { DONE }, b"");
        match met {
            Err(_) if is_forgotten_there && !is_forgotten_here => {
                Err(Error::Refused { by: name.to_owned(), why: Refusal::Stranger })
            }
            met => met,
        }
    }

    fn bring_lines_back(&self, left_there: &LeftOut) -> Result<Option<BroughtBack>> {
        if left_there.is_empty() {
            return Ok(None);
        }
        let mut store = self.home.store()?;
        let is_ours = store.devices_of_this_clock().iter().any(|own| left_there.contains_key(own));
        Ok(if is_ours { store.bring_own_lines_back_in_time()? } else { None })
    }

    fn note_what_they_have(&self, card: &Card, receipt: &Receipt) -> Result<()> {
        match receipt.has.as_ref().filter(|_| card.revision >= REVISION) {
            Some(has) => Ok(confirm(&self.home.root, &self.home.name, has)?),
            None => Ok(()),
        }
    }

    async fn ask(&self, connection: &Connection, name: &str) -> Result<Met> {
        let id = connection.remote_id();
        let (mut send, mut recv) = connection.open_bi().await.map_err(Error::broken)?;
        let bytes = bytes_held(&self.home.root)?;
        say(&mut send, &self.offer()?).await?;
        let (card, theirs) = match hear(&mut recv).await? {
            Message::Sync { card, held } => (card, held),
            message => return Err(refusal(message, name)),
        };
        check(&card)?;
        if self.is_name_taken(id, &card)? {
            return Err(Error::Refused { by: card.name, why: Refusal::SameName });
        }
        let (taken, _) = self.take(&mut recv, id, name).await?;
        self.give(&mut send, id, name, &theirs).await?;
        say(&mut send, &Message::Done(self.receipt(&taken, &card)?)).await?;
        let receipt = match hear(&mut recv).await? {
            Message::Done(receipt) => receipt,
            message => return Err(refusal(message, name)),
        };
        self.home.state.gave(id, &card, &receipt)?;
        self.note_what_they_have(&card, &receipt)?;
        let met = met(&card, &taken, &receipt);
        self.met(id, &card, bytes + taken.bytes, &met)?;
        Ok(met)
    }

    async fn answer(&self, incoming: Incoming, news: &UnboundedSender<News>) -> Result<()> {
        let _talking = Talking::on(&self.talks);
        let Ok(connection) = incoming.await else { return Ok(()) };
        let id = connection.remote_id();
        let let_in = Notify::new();
        let _seat = match self.home.state.is_known(id)? {
            true => {
                let_in.notify_one();
                None
            }
            false => match self.strangers.try_acquire() {
                Ok(seat) => Some(seat),
                Err(_) => {
                    connection.close(TOO_MANY, b"");
                    return Ok(());
                }
            },
        };
        let answered = tokio::select! {
            answered = self.answer_all(&connection, id, &let_in, news) => answered,
            () = async { let_in.notified().await; self.forgotten(id).await } => Err(Error::Forgotten(id.fmt_short().to_string())),
        };
        match answered {
            Err(Error::Forgotten(_)) => connection.close(FORGOTTEN, b""),
            Err(Error::Broken(_)) if !self.home.state.is_known(id)? => return Ok(()),
            _ => {}
        }
        answered
    }

    async fn answer_all(
        &self,
        connection: &Connection,
        id: EndpointId,
        let_in: &Notify,
        news: &UnboundedSender<News>,
    ) -> Result<()> {
        loop {
            let (most, patience) = match self.home.state.is_known(id)? {
                true => (MOST_FROM_A_FRIEND, PATIENCE),
                false => (MOST_FROM_A_STRANGER, PATIENCE_WITH_A_STRANGER),
            };
            let Ok(Ok((mut send, mut recv))) = timeout(patience, connection.accept_bi()).await else {
                return Ok(());
            };
            let message = hear_at_most(&mut recv, most, patience).await?;
            let is_known = self.home.state.is_known(id)?;
            match message {
                Message::Pair { secret, card } => {
                    check(&card)?;
                    match self.home.state.admit(id, &secret, &self.home.name, &card)? {
                        Some(why) => refuse(&mut send, why).await?,
                        None => {
                            let_in.notify_one();
                            let _ = news.send(News::Paired(card.name));
                            say(&mut send, &Message::Welcome { card: self.card() }).await?;
                        }
                    }
                }
                Message::Sync { card, held } if is_known => {
                    check(&card)?;
                    if self.is_name_taken(id, &card)? {
                        refuse(&mut send, Refusal::SameName).await?;
                    } else {
                        let met = self.answer_sync(&mut send, &mut recv, id, &card, &held).await;
                        if matches!(met, Err(Error::Life(_) | Error::State { .. })) {
                            refuse(&mut send, Refusal::CannotSave).await?;
                            let _ = send.finish();
                            let _ = timeout(SAYING_GOODBYE, connection.closed()).await;
                        }
                        let _ = news.send(News::Synced(met?));
                    }
                }
                Message::Talk { carried } if is_known => {
                    match self.answer_talk(&mut send, &mut recv, id, carried).await {
                        Err(Error::Broken(_)) | Ok(()) => {}
                        Err(error) => return Err(error),
                    }
                }
                _ if is_known => refuse(&mut send, Refusal::Unknown).await?,
                _ => refuse(&mut send, Refusal::Stranger).await?,
            }
            let _ = send.finish();
        }
    }

    async fn answer_sync(
        &self,
        send: &mut SendStream,
        recv: &mut RecvStream,
        id: EndpointId,
        card: &Card,
        held: &[Held],
    ) -> Result<Met> {
        let bytes = bytes_held(&self.home.root)?;
        say(send, &self.offer()?).await?;
        self.give(send, id, &card.name, held).await?;
        say(send, &Message::Done(Receipt::default())).await?;
        let (taken, theirs) = self.take(recv, id, &card.name).await?;
        let of_a_newer_life = self.home.store()?.lines_of_a_newer_life();
        say(send, &Message::Done(Receipt { of_a_newer_life, ..self.receipt(&taken, card)? })).await?;
        self.note_what_they_have(card, &theirs)?;
        let mut met = met(card, &taken, &theirs);
        met.brought_back = self.bring_lines_back(&met.left_there)?;
        self.met(id, card, bytes + taken.bytes, &met)?;
        Ok(met)
    }

    async fn give(&self, send: &mut SendStream, id: EndpointId, name: &str, theirs: &[Held]) -> Result<()> {
        for parcel in parcels_for(&self.home.root, theirs)? {
            self.still_knows(id, name)?;
            say(send, &Message::Parcel { parcel }).await?;
        }
        Ok(())
    }

    fn receipt(&self, taken: &Taken, card: &Card) -> Result<Receipt> {
        Ok(Receipt {
            added: taken.added,
            of_a_newer_life: 0,
            has: latest_of(&self.home.root, &card.name)?,
            too_far_ahead: taken.too_far_ahead.clone(),
        })
    }

    async fn take(&self, recv: &mut RecvStream, id: EndpointId, name: &str) -> Result<(Taken, Receipt)> {
        let mut taken = Ok(Taken::default());
        loop {
            match hear(recv).await? {
                Message::Parcel { parcel } => {
                    self.still_knows(id, name)?;
                    taken = taken.and_then(|taken| self.take_in(taken, &parcel));
                }
                Message::Done(receipt) => return Ok((taken?, receipt)),
                message => return Err(refusal(message, name)),
            }
        }
    }

    fn take_in(&self, mut taken: Taken, parcel: &Parcel) -> Result<Taken> {
        taken += take_in(&self.home.root, parcel, (self.home.clock)())?;
        Ok(taken)
    }

    fn is_name_taken(&self, id: EndpointId, card: &Card) -> Result<bool> {
        Ok(card.name == self.home.name || self.home.state.is_name_of_another(id, &card.name)?)
    }

    fn offer(&self) -> Result<Message> {
        Ok(Message::Sync { card: self.card(), held: held(&self.home.root)? })
    }

    fn card(&self) -> Card {
        Card { name: self.home.name.clone(), at: self.addresses(), revision: REVISION }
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

pub(crate) fn is_forgotten_by_the_other(connection: &Connection) -> bool {
    matches!(
        connection.close_reason(),
        Some(ConnectionError::ApplicationClosed(closed)) if closed.error_code == FORGOTTEN
    )
}

async fn run_alone(state: &State) -> Result<File> {
    for _ in 0..TRIES_TO_RUN_ALONE {
        if let Some(running) = state.run()? {
            return Ok(running);
        }
        sleep(LOOK_AROUND).await;
    }
    Err(Error::AlreadyRunning)
}

async fn bind(key: &SecretKey, reach: Reach, port: u16) -> Result<Endpoint> {
    let builder = match reach {
        Reach::World => Endpoint::builder(presets::N0),
        Reach::Nearby => Endpoint::builder(presets::Minimal).relay_mode(RelayMode::Disabled),
    };
    let builder = builder.secret_key(key.clone()).alpns(vec![LANGUAGE.to_vec()]);
    let builder = builder.portmapper_config(PortmapperConfig::Disabled);
    let builder = builder.bind_addr((Ipv4Addr::UNSPECIFIED, port)).map_err(Error::broken)?;
    builder.bind().await.map_err(Error::broken)
}

fn speaks_another_language(error: &ConnectError) -> bool {
    let ConnectError::Connecting { source, .. } = error else { return false };
    let ConnectingError::ConnectionError { source: ConnectionError::ConnectionClosed(closed), .. } = source
    else {
        return false;
    };
    closed.error_code == TransportErrorCode::crypto(NO_COMMON_LANGUAGE)
}

pub(crate) async fn refuse(send: &mut SendStream, why: Refusal) -> Result<()> {
    say(send, &Message::Refused { why }).await
}

fn check(card: &Card) -> Result<()> {
    is_device_name(&card.name).then_some(()).ok_or(Error::OtherVersion)
}

pub(crate) fn refusal(message: Message, by: &str) -> Error {
    match message {
        Message::Refused { why } => Error::Refused { by: by.to_owned(), why },
        _ => Error::OtherVersion,
    }
}

fn met(card: &Card, taken: &Taken, theirs: &Receipt) -> Met {
    Met {
        name: card.name.clone(),
        got: taken.added,
        sent: theirs.added,
        clashes: taken.clashes,
        left_here: taken.too_far_ahead.clone(),
        left_there: theirs.too_far_ahead.clone(),
        is_outdated: card.revision < REVISION,
        brought_back: None,
    }
}
