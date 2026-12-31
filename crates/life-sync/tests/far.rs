mod side;

use iroh::TransportAddr;
use life_sync::{Post, Reach};
use serde_json::json;
use side::{Device, Stranger};
use std::sync::Arc;
use tokio::sync::mpsc::unbounded_channel;

async fn stays_in_the_world(desktop: &Device) -> Arc<Post> {
    let post = Arc::new(Post::open(desktop.home(), Reach::World).await.unwrap());
    let staying = Arc::clone(&post);
    let (sender, _) = unbounded_channel();
    tokio::spawn(async move { staying.stay(sender).await });
    post
}

async fn joins_and_gives_a_line(desktop: &Device, stranger: &Stranger, code: &life_sync::Code) {
    let mut talk = stranger.talk().await;
    talk.say(&stranger.pair(code)).await;
    assert_eq!(talk.hear().await.unwrap()["say"], "welcome");
    let mut talk = stranger.talk().await;
    talk.say(&stranger.sync()).await;
    talk.say(&stranger.parcel("Written far away")).await;
    talk.say(&json!({ "say": "done", "added": 0 })).await;
    desktop.wait_for_text("Written far away").await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "talks to the servers of iroh"]
async fn a_device_that_can_use_only_a_relay_joins_and_syncs() {
    let desktop = Device::new("desktop");
    let post = stays_in_the_world(&desktop).await;
    let invited = desktop.invite();
    let stranger = Stranger::on_a_relay_only(&invited.code).await;
    joins_and_gives_a_line(&desktop, &stranger, &invited.code).await;
    let ways = stranger.ways();
    assert!(!ways.is_empty() && ways.iter().all(TransportAddr::is_relay), "{ways:?}");
    println!("{ways:?}");
    post.close().await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "talks to the servers of iroh"]
async fn a_device_in_the_same_network_joins_and_syncs_without_a_relay() {
    let desktop = Device::new("desktop");
    let post = stays_in_the_world(&desktop).await;
    let invited = desktop.invite();
    let stranger = Stranger::holding(&invited.code).await;
    joins_and_gives_a_line(&desktop, &stranger, &invited.code).await;
    let ways = stranger.ways();
    assert!(!ways.is_empty() && ways.iter().all(TransportAddr::is_ip), "{ways:?}");
    println!("{}", ways.len());
    post.close().await;
}
