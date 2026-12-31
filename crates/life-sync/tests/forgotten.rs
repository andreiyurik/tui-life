mod side;

use life_sync::{Company, Error, News};
use serde_json::json;
use side::{Device, OldLaptop, Stranger, next};
use std::time::Duration;
use tokio::time::{sleep, timeout};

const A_WHILE: Duration = Duration::from_secs(1);

async fn joined(desktop: &Device) -> Stranger {
    let invited = desktop.invite();
    let stranger = Stranger::holding(&invited.code).await;
    let mut talk = stranger.talk().await;
    talk.say(&stranger.pair(&invited.code)).await;
    assert_eq!(talk.hear().await.unwrap()["say"], "welcome");
    stranger
}

fn assert_is_forgotten(desktop: &Device, texts: &[&str]) {
    assert_eq!(desktop.state().devices().unwrap(), []);
    assert_eq!(desktop.texts(), texts);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pair_begun_before_the_goodbye_does_not_bring_a_forgotten_device_back() {
    let desktop = Device::new("desktop");
    let (_desk, _news) = desktop.stay().await;
    let stranger = joined(&desktop).await;
    let pair = json!({ "say": "pair", "secret": "guess", "card": stranger.card() });
    let mut talk = stranger.talk().await;
    let rest = talk.say_half(&pair).await;
    assert!(desktop.state().forget("phone").unwrap());
    let _ = talk.send(&rest).await;
    let answer = talk.hear().await;
    assert!(answer.is_none_or(|answer| answer["say"] == "refused"));
    sleep(A_WHILE).await;
    assert_is_forgotten(&desktop, &[]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_sync_begun_before_the_goodbye_gives_a_forgotten_device_nothing() {
    let desktop = Device::new("desktop");
    let (_desk, _news) = desktop.stay().await;
    let stranger = joined(&desktop).await;
    let mut talk = stranger.talk().await;
    let rest = talk.say_half(&stranger.sync()).await;
    assert!(desktop.state().forget("phone").unwrap());
    desktop.add("Private");
    let _ = talk.send(&rest).await;
    let answer = talk.hear().await;
    assert!(answer.is_none_or(|answer| answer["say"] == "refused"));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_running_sync_ends_when_the_device_is_forgotten() {
    let desktop = Device::new("desktop");
    let (_desk, mut news) = desktop.stay().await;
    let stranger = joined(&desktop).await;
    assert_eq!(next(&mut news).await, News::Paired("phone".to_owned()));
    let mut talk = stranger.talk().await;
    talk.say(&stranger.sync()).await;
    talk.say(&stranger.parcel("Before")).await;
    desktop.wait_for_text("Before").await;
    assert!(desktop.state().forget("phone").unwrap());
    let _ = talk.send(&side::framed(&stranger.parcel("After"))).await;
    stranger.wait_until_cut_off().await;
    assert_is_forgotten(&desktop, &["Before"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn an_open_connection_of_a_forgotten_device_ends_by_itself() {
    let desktop = Device::new("desktop");
    let (_desk, _news) = desktop.stay().await;
    let stranger = joined(&desktop).await;
    assert!(desktop.state().forget("phone").unwrap());
    stranger.wait_until_cut_off().await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_phone_that_forgets_its_laptop_ends_the_sync_that_runs() {
    let phone = Device::new("phone");
    let laptop = OldLaptop::silent_after_the_welcome().await;
    let hand = phone.post().await;
    let joining = tokio::spawn(async move { hand.join(&laptop.code, Company::One).await });
    while phone.state().devices().unwrap().is_empty() {
        sleep(Duration::from_millis(20)).await;
    }
    phone.state().forget_everyone().unwrap();
    let ended = timeout(Duration::from_secs(3), joining).await.unwrap().unwrap().unwrap().first;
    assert!(matches!(ended, Err(Error::Forgotten(_))), "{ended:?}");
    assert_eq!(phone.state().devices().unwrap(), []);
}
