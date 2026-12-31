mod side;

use iroh::EndpointId;
use jiff::{SignedDuration, Timestamp};
use life_core::{Author, Change, fields};
use life_sync::{
    BroughtBack, Code, Company, Error, Invited, LeftOut, Met, News, Post, Reach, Refusal, State, Step, invite,
};
use serde_json::json;
use side::{Device, OldLaptop, Stranger, days, next, task};
use std::time::Duration;
use tokio::time::{sleep, timeout};

fn met(name: &str, got: usize, sent: usize) -> Met {
    Met { name: name.to_owned(), got, sent, ..Met::default() }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_scanned_code_joins_two_devices_and_both_get_everything() {
    let (desktop, phone) = (Device::new("desktop"), Device::new("phone"));
    desktop.add("Write");
    desktop.add("Read");
    phone.add("Call");
    let (_desk, mut news) = desktop.stay().await;
    let hand = phone.post().await;
    let invited = desktop.invite();
    let code: Code = invited.code.to_string().parse().unwrap();
    assert_eq!(hand.join(&code, Company::Many).await.unwrap().first.unwrap(), met("desktop", 2, 1));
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
    lap.join(&desktop.invite().code, Company::Many).await.unwrap();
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
    let old = desktop.invite().code;
    let refused = hand.join(&old, Company::Many).await;
    assert!(matches!(refused, Err(Error::Refused { why: Refusal::OldCode, .. })), "{refused:?}");
    assert_eq!((phone.texts().len(), phone.state().devices().unwrap().len()), (0, 0));

    hand.join(&desktop.invite().code, Company::Many).await.unwrap();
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
    let refused = other.post().await.join(&desktop.invite().code, Company::Many).await;
    assert!(matches!(refused, Err(Error::Refused { why: Refusal::SameName, .. })), "{refused:?}");
    assert_eq!(desktop.state().devices().unwrap(), []);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_third_device_gets_what_the_first_two_shared() {
    let (desktop, phone, laptop) = (Device::new("desktop"), Device::new("phone"), Device::new("laptop"));
    phone.add("From the phone");
    let (_desk, _news) = desktop.stay().await;
    let hand = phone.post().await;
    hand.join(&desktop.invite().code, Company::Many).await.unwrap();
    hand.close().await;
    laptop.post().await.join(&desktop.invite().code, Company::Many).await.unwrap();
    assert_eq!(laptop.texts(), ["From the phone"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_second_program_on_one_device_is_told_that_it_is_not_needed() {
    let desktop = Device::new("desktop");
    let _desk = desktop.post().await;
    assert!(matches!(Post::open(desktop.home(), Reach::Nearby).await, Err(Error::AlreadyRunning)));
}

#[tokio::test(flavor = "multi_thread")]
async fn the_later_change_wins_also_when_the_clock_of_one_device_is_a_day_ahead() {
    let (desktop, phone) = (Device::new("desktop"), Device::new("phone"));
    let tomorrow = || Timestamp::now() + SignedDuration::from_hours(24);
    let mut ahead = desktop.store().with_clock(tomorrow);
    let reference = ahead.commit(Author::Me, vec![task("First words")]).unwrap().remove(0);
    let (_desk, _news) = desktop.stay().await;
    let hand = phone.post().await;
    hand.join(&desktop.invite().code, Company::Many).await.unwrap();
    let later = Change::set("entry", &reference, fields! { "text": "Later words" });
    phone.store().commit(Author::Me, vec![later]).unwrap();
    let known = phone.state().devices().unwrap().remove(0);
    hand.sync_with(&known).await.unwrap();
    assert_eq!(
        (desktop.texts(), phone.texts()),
        (vec!["Later words".to_owned()], vec!["Later words".to_owned()])
    );
}

fn two_years_ahead() -> Timestamp {
    Timestamp::now() + days(730)
}

fn left_out(name: &str, count: usize) -> LeftOut {
    LeftOut::from([(name.to_owned(), count)])
}

#[tokio::test(flavor = "multi_thread")]
async fn a_clock_that_is_two_years_ahead_is_told_and_its_lines_wait_with_their_writer() {
    let (desktop, phone) = (Device::new("desktop"), Device::new("phone"));
    let (_desk, _news) = desktop.stay().await;
    phone.store().with_clock(two_years_ahead).commit(Author::Me, vec![task("From the future")]).unwrap();
    let wrong = phone.home().with_clock(two_years_ahead);
    let hand = Post::open(wrong, Reach::Nearby).await.unwrap();
    let told = hand.join(&desktop.invite().code, Company::One).await.unwrap().first.unwrap();
    assert_eq!((told.sent, told.left_there), (0, left_out("phone", 1)));
    assert_eq!(desktop.texts().len(), 0);
    hand.close().await;
    drop(hand);

    let known = phone.state().devices().unwrap().remove(0);
    assert_eq!((&known.has, known.seen), (&None, None));
    let hand = phone.post().await;
    let brought_back = Some(BroughtBack { changes: 1, days_ahead: 730 });
    assert_eq!(hand.sync_with(&known).await.unwrap(), Met { brought_back, ..met("desktop", 0, 1) });
    assert_eq!(
        (desktop.texts(), phone.texts()),
        (vec!["From the future".into()], vec!["From the future".into()])
    );
    desktop.add("Later");
    let latest = desktop.store().saved_by_day().into_keys().next_back().unwrap();
    assert!(latest <= Timestamp::now().to_zoned(jiff::tz::TimeZone::system()).date());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hostile_line_from_the_end_of_time_stays_outside() {
    let desktop = Device::new("desktop");
    let (_desk, _news) = desktop.stay().await;
    let invited = desktop.invite();
    let stranger = Stranger::holding(&invited.code).await;
    let mut talk = stranger.talk().await;
    talk.say(&stranger.pair(&invited.code)).await;
    talk.hear().await.unwrap();
    let mut talk = stranger.talk().await;
    talk.say(&stranger.sync()).await;
    talk.say(&stranger.parcel_written("Never", Timestamp::now() + days(30_000), u32::MAX)).await;
    talk.say(&stranger.parcel_written("Now", Timestamp::now(), u32::MAX)).await;
    talk.say(&json!({ "say": "done", "added": 0 })).await;
    desktop.wait_for_text("Now").await;
    desktop.add("First");
    desktop.add("Second");
    assert_eq!(desktop.texts(), ["First", "Now", "Second"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_new_laptop_takes_the_place_of_the_old_one_only_after_it_let_the_phone_in() {
    let (old, new, phone) = (Device::new("old"), Device::new("new"), Device::new("phone"));
    let ((_old, _), (_new, _)) = (old.stay().await, new.stay().await);
    let hand = phone.post().await;
    let names = || -> Vec<String> {
        phone.state().devices().unwrap().into_iter().map(|device| device.name).collect()
    };
    hand.join(&old.invite().code, Company::One).await.unwrap();
    let late = new.invite().code;
    assert!(hand.join(&late, Company::One).await.is_err());
    assert_eq!(names(), ["old"]);
    hand.join(&new.invite().code, Company::One).await.unwrap();
    assert_eq!(names(), ["new"]);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_laptop_of_before_is_told_as_outdated_and_what_it_got_still_waits() {
    let phone = Device::new("phone");
    phone.add("Call");
    let laptop = OldLaptop::stays().await;
    let told = phone.post().await.join(&laptop.code, Company::One).await.unwrap().first.unwrap();
    assert!(told.is_outdated);
    let known = phone.state().devices().unwrap().remove(0);
    assert!(known.is_outdated && known.has.is_none() && known.seen.is_some());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_laptop_that_speaks_another_language_is_told_as_another_version() {
    let phone = Device::new("phone");
    let laptop = OldLaptop::speaking(b"life/sync/2").await;
    let told = phone.post().await.join(&laptop.code, Company::One).await;
    assert!(matches!(told, Err(Error::OtherVersion)), "{told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_laptop_that_cannot_save_says_so() {
    let (desktop, phone) = (Device::new("desktop"), Device::new("phone"));
    let (_desk, _news) = desktop.stay().await;
    let hand = phone.post().await;
    hand.join(&desktop.invite().code, Company::One).await.unwrap();
    phone.add("Call");
    std::fs::create_dir_all(desktop.root().join("events")).unwrap();
    std::fs::write(desktop.root().join("events/phone"), "in the way").unwrap();
    let told = hand.sync_with(&phone.state().devices().unwrap()[0]).await;
    assert!(matches!(told, Err(Error::Refused { why: Refusal::CannotSave, .. })), "{told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_cannot_take_all_the_places() {
    let (desktop, phone) = (Device::new("desktop"), Device::new("phone"));
    let (_desk, _news) = desktop.stay().await;
    let code = desktop.invite().code;
    let mut crowd = Vec::new();
    for _ in 0..8 {
        crowd.push(Stranger::holding(&code).await);
    }
    let late = Stranger::holding(&code).await;
    late.wait_until_cut_off().await;
    sleep(Duration::from_secs(11)).await;
    phone.post().await.join(&desktop.invite().code, Company::One).await.unwrap();
}

fn stored(state: &State) -> Vec<EndpointId> {
    state.devices().unwrap().into_iter().map(|device| device.id).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_joined_and_left_before_its_first_sync_is_told() {
    let desktop = Device::new("desktop");
    let (shown, mut codes) = tokio::sync::mpsc::unbounded_channel();
    let inviting = tokio::spawn(invite(desktop.home(), Reach::Nearby, move |step| match step {
        Step::Code(code) => shown.send(code.clone()).unwrap(),
        Step::Joined(device) => assert_eq!(device.name, "phone"),
    }));
    let code = codes.recv().await.unwrap();
    let stranger = Stranger::holding(&code).await;
    let mut talk = stranger.talk().await;
    talk.say(&stranger.pair(&code)).await;
    talk.hear().await.unwrap();
    drop((talk, stranger));
    let told = inviting.await.unwrap().unwrap();
    assert!(matches!(&told, Invited::Joined(device) if stored(&desktop.state()) == [device.id]), "{told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn five_wrong_tries_are_told_and_end_the_waiting() {
    let desktop = Device::new("desktop");
    let (shown, mut codes) = tokio::sync::mpsc::unbounded_channel();
    let inviting = tokio::spawn(invite(desktop.home(), Reach::Nearby, move |step| {
        if let Step::Code(code) = step {
            shown.send(code.clone()).unwrap();
        }
    }));
    let stranger = Stranger::holding(&codes.recv().await.unwrap()).await;
    for _ in 0..5 {
        let mut talk = stranger.talk().await;
        talk.say(&json!({ "say": "pair", "secret": "guess", "card": stranger.card() })).await;
        assert_eq!(talk.hear().await.unwrap()["why"], "oldcode");
    }
    assert_eq!(inviting.await.unwrap().unwrap(), Invited::TriedWrongly);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_right_code_with_a_name_in_use_is_not_told_as_wrong_tries() {
    let desktop = Device::new("desktop");
    let (shown, mut codes) = tokio::sync::mpsc::unbounded_channel();
    let inviting = tokio::spawn(invite(desktop.home(), Reach::Nearby, move |step| {
        if let Step::Code(code) = step {
            shown.send(code.clone()).unwrap();
        }
    }));
    let other = Device::new("desktop");
    let refused = other.post().await.join(&codes.recv().await.unwrap(), Company::Many).await;
    assert!(matches!(refused, Err(Error::Refused { why: Refusal::SameName, .. })), "{refused:?}");
    assert_eq!(inviting.await.unwrap().unwrap(), Invited::SameName);
}

#[tokio::test(flavor = "multi_thread")]
async fn data_that_was_left_out_is_not_told_as_all_there() {
    let (desktop, phone) = (Device::new("desktop"), Device::new("phone"));
    phone.store().with_clock(two_years_ahead).commit(Author::Me, vec![task("From the future")]).unwrap();
    let (shown, mut codes) = tokio::sync::mpsc::unbounded_channel();
    let inviting = tokio::spawn(invite(desktop.home(), Reach::Nearby, move |step| {
        if let Step::Code(code) = step {
            shown.send(code.clone()).unwrap();
        }
    }));
    let wrong = phone.home().with_clock(two_years_ahead);
    let hand = Post::open(wrong, Reach::Nearby).await.unwrap();
    hand.join(&codes.recv().await.unwrap(), Company::One).await.unwrap().first.unwrap();
    hand.close().await;
    let told = inviting.await.unwrap().unwrap();
    assert!(matches!(told, Invited::Joined(_)), "{told:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_calls_itself_otherwise_at_every_sync_is_still_forgotten() {
    let desktop = Device::new("desktop");
    let (_desk, _news) = desktop.stay().await;
    let invited = desktop.invite();
    let mut stranger = Stranger::holding(&invited.code).await;
    let mut talk = stranger.talk().await;
    talk.say(&stranger.pair(&invited.code)).await;
    talk.hear().await.unwrap();
    for name in ["innocent", "another"] {
        stranger.name = name;
        let mut talk = stranger.talk().await;
        talk.say(&stranger.sync()).await;
        talk.say(&json!({ "say": "done", "added": 0 })).await;
        while talk.hear().await.unwrap()["say"] != "done" {}
        while desktop.state().devices().unwrap()[0].name != name {
            sleep(Duration::from_millis(20)).await;
        }
    }
    assert!(desktop.state().forget("phone").unwrap());
    stranger.wait_until_cut_off().await;
    assert_eq!(desktop.state().devices().unwrap(), []);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_failed_knock_of_an_unknown_device_is_no_trouble() {
    let (laptop, other) = (Device::new("laptop"), Device::new("other"));
    let (_post, mut news) = laptop.stay().await;
    let _elsewhere = other.post().await;
    let (code, code_of_other) = (laptop.invite().code.clone(), other.invite().code.clone());
    assert!(Stranger::knocking(&code, &code_of_other).await.is_none());
    let stranger = Stranger::holding(&code).await;
    stranger.talk().await.send(b"half a word").await.unwrap();
    drop(stranger);
    let told = timeout(Duration::from_secs(3), news.recv()).await;
    assert!(told.is_err(), "{told:?}");
}
