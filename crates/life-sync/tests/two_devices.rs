use jiff::civil::{Date, date};
use jiff::{SignedDuration, Timestamp};
use life_core::{Author, Change, Store, Today, fields};
use life_sync::{Code, Error, Home, Met, News, Post, Reach, Refusal, State};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tempfile::TempDir;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::time::timeout;

const TODAY: Date = date(2026, 12, 28);

struct Device {
    folder: TempDir,
    name: &'static str,
}

impl Device {
    fn new(name: &'static str) -> Self {
        Self { folder: TempDir::new().unwrap(), name }
    }

    fn root(&self) -> PathBuf {
        self.folder.path().join("life")
    }

    fn state(&self) -> State {
        State::in_folder(self.folder.path().join("sync"))
    }

    fn add(&self, text: &str) {
        let task =
            Change::create("entry", fields! { "type": "task", "text": text, "state": "open", "day": TODAY });
        Store::open(self.root(), self.name).unwrap().commit(Author::Me, vec![task]).unwrap();
    }

    fn texts(&self) -> Vec<String> {
        let store = Store::open(self.root(), self.name).unwrap();
        assert_eq!(store.issues().len(), store.devices_with_a_clock_ahead().len());
        let mut texts: Vec<String> =
            Today::of(&store, TODAY).entries.into_iter().map(|entry| entry.text).collect();
        texts.sort();
        texts
    }

    async fn post(&self) -> Arc<Post> {
        let home = Home { root: self.root(), name: self.name.to_owned(), state: self.state() };
        Arc::new(Post::open(home, Reach::Nearby).await.unwrap())
    }

    async fn stay(&self) -> (Arc<Post>, UnboundedReceiver<News>) {
        let post = self.post().await;
        let (sender, news) = unbounded_channel();
        let staying = Arc::clone(&post);
        tokio::spawn(async move { staying.stay(sender).await });
        (post, news)
    }

    fn code(&self) -> Code {
        self.state().invite().unwrap().unwrap()
    }
}

async fn next(news: &mut UnboundedReceiver<News>) -> News {
    timeout(Duration::from_secs(20), news.recv()).await.unwrap().unwrap()
}

fn met(name: &str, got: usize, sent: usize) -> Met {
    Met { name: name.to_owned(), got, sent, clashes: 0 }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scanned_code_joins_two_devices_and_both_get_everything() {
    let (desktop, phone) = (Device::new("desktop"), Device::new("phone"));
    desktop.add("Write");
    desktop.add("Read");
    phone.add("Call");
    let (_desk, mut news) = desktop.stay().await;
    let hand = phone.post().await;
    let code: Code = desktop.code().to_string().parse().unwrap();
    assert_eq!(hand.join(&code).await.unwrap(), met("desktop", 2, 1));
    assert_eq!(next(&mut news).await, News::Paired("phone".to_owned()));
    assert_eq!(next(&mut news).await, News::Synced(met("phone", 1, 2)));
    assert_eq!(phone.texts(), ["Call", "Read", "Write"]);
    assert_eq!(desktop.texts(), phone.texts());

    phone.add("Buy milk");
    let known = phone.state().devices().unwrap().remove(0);
    assert_eq!(hand.sync_with(&known).await.unwrap(), met("desktop", 0, 1));
    assert_eq!(hand.sync_with(&known).await.unwrap(), met("desktop", 0, 0));
    assert_eq!(desktop.texts(), ["Buy milk", "Call", "Read", "Write"]);
    assert!(desktop.state().devices().unwrap()[0].seen.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_change_reaches_the_other_device_by_itself() {
    let (desktop, laptop) = (Device::new("desktop"), Device::new("laptop"));
    let (_desk, mut desk_news) = desktop.stay().await;
    let (lap, mut lap_news) = laptop.stay().await;
    lap.join(&desktop.code()).await.unwrap();
    assert_eq!(next(&mut desk_news).await, News::Paired("laptop".to_owned()));
    assert_eq!(next(&mut desk_news).await, News::Synced(met("laptop", 0, 0)));
    desktop.add("Written on the desktop");
    assert_eq!(next(&mut lap_news).await, News::Synced(met("desktop", 1, 0)));
    assert_eq!(laptop.texts(), ["Written on the desktop"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_wrong_codes_and_forgotten_devices_get_nothing() {
    let (desktop, phone) = (Device::new("desktop"), Device::new("phone"));
    desktop.add("Private");
    let (_desk, _news) = desktop.stay().await;
    let hand = phone.post().await;
    let code = desktop.code();
    let old = code.to_string();
    let newer = desktop.code();
    let refused = hand.join(&old.parse().unwrap()).await;
    assert!(matches!(refused, Err(Error::Refused { why: Refusal::OldCode, .. })), "{refused:?}");
    assert_eq!((phone.texts().len(), phone.state().devices().unwrap().len()), (0, 0));

    hand.join(&newer).await.unwrap();
    let known = phone.state().devices().unwrap().remove(0);
    assert!(desktop.state().forget("phone").unwrap());
    desktop.add("After");
    let refused = hand.sync_with(&known).await;
    assert!(matches!(refused, Err(Error::Refused { why: Refusal::Stranger, .. })), "{refused:?}");
    assert_eq!(phone.texts(), ["Private"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn two_devices_of_one_name_are_not_joined() {
    let (desktop, other) = (Device::new("desktop"), Device::new("desktop"));
    let (_desk, _news) = desktop.stay().await;
    let refused = other.post().await.join(&desktop.code()).await;
    assert!(matches!(refused, Err(Error::Refused { why: Refusal::SameName, .. })), "{refused:?}");
    assert_eq!(desktop.state().devices().unwrap(), []);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_third_device_gets_what_the_first_two_shared() {
    let (desktop, phone, laptop) = (Device::new("desktop"), Device::new("phone"), Device::new("laptop"));
    phone.add("From the phone");
    let (_desk, _news) = desktop.stay().await;
    let hand = phone.post().await;
    hand.join(&desktop.code()).await.unwrap();
    hand.close().await;
    laptop.post().await.join(&desktop.code()).await.unwrap();
    assert_eq!(laptop.texts(), ["From the phone"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_program_on_one_device_is_told_that_it_is_not_needed() {
    let desktop = Device::new("desktop");
    let _desk = desktop.post().await;
    let home = Home { root: desktop.root(), name: "desktop".to_owned(), state: desktop.state() };
    assert!(matches!(Post::open(home, Reach::Nearby).await, Err(Error::AlreadyRunning)));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_later_change_wins_also_when_the_clock_of_one_device_is_a_day_ahead() {
    let (desktop, phone) = (Device::new("desktop"), Device::new("phone"));
    let tomorrow = || Timestamp::now() + SignedDuration::from_hours(24);
    let mut ahead = Store::open(desktop.root(), desktop.name).unwrap().with_clock(tomorrow);
    let task = fields! { "type": "task", "text": "First words", "state": "open", "day": TODAY };
    let reference = ahead.commit(Author::Me, vec![Change::create("entry", task)]).unwrap().remove(0);
    let (_desk, _news) = desktop.stay().await;
    let hand = phone.post().await;
    hand.join(&desktop.code()).await.unwrap();
    let later = Change::set("entry", &reference, fields! { "text": "Later words" });
    Store::open(phone.root(), phone.name).unwrap().commit(Author::Me, vec![later]).unwrap();
    let known = phone.state().devices().unwrap().remove(0);
    hand.sync_with(&known).await.unwrap();
    assert_eq!(
        (desktop.texts(), phone.texts()),
        (vec!["Later words".to_owned()], vec!["Later words".to_owned()])
    );
}
