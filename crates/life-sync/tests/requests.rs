mod side;

use jiff::{SignedDuration, Timestamp, Zoned};
use life_sync::{Company, Device as Known, Error, Home, Post, Reach, Refusal};
use life_tools::errands::pocket::Pocket;
use life_tools::errands::shelf::Errand;
use life_tools::errands::{Asked, Carried, MOST_LETTERS, Stage, Standing, new_id};
use serde_json::{Value, json};
use side::{Device, OldLaptop, Stranger, days, framed};
use std::fs::{Permissions, set_permissions};
use std::os::unix::fs::PermissionsExt;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::time::{sleep, timeout};

const SOON: Duration = Duration::from_secs(3);

struct Pair {
    laptop: Device,
    phone: Device,
    desk: Arc<Post>,
    hand: Arc<Post>,
    pocket: Pocket,
}

fn ask_in(pocket: &Pocket, words: &str, said_at: Zoned) -> String {
    let id = new_id();
    let asked =
        Asked { id: id.clone(), words: words.to_owned(), said_at, goes: String::new(), planned: None };
    pocket.ask(asked).unwrap();
    id
}

impl Pair {
    async fn joined() -> Self {
        let (laptop, phone) = (Device::new("laptop"), Device::new("phone"));
        let (desk, _) = laptop.stay().await;
        let hand = phone.post().await;
        hand.join(&laptop.invite().code, Company::One).await.unwrap().first.unwrap();
        let pocket = phone.pocket();
        Self { laptop, phone, desk, hand, pocket }
    }

    fn known(&self) -> Known {
        self.phone.state().devices().unwrap().remove(0)
    }

    fn ask(&self, words: &str) -> String {
        ask_in(&self.pocket, words, Zoned::now())
    }

    async fn talk(&self, waits: bool) -> life_sync::Result<()> {
        self.hand.talk(&self.known(), &self.pocket, waits).await
    }

    fn errands(&self) -> Vec<Errand> {
        self.laptop.shelf().all().unwrap()
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut Errand)) {
        let from = self.errands()[0].from.clone();
        self.laptop.shelf().change(&from, id, change).unwrap().unwrap();
    }

    fn stage(&self, id: &str) -> Option<Stage> {
        self.pocket.find(id).unwrap().unwrap().stage()
    }
}

fn said(ago: SignedDuration) -> Zoned {
    Zoned::now().checked_sub(ago).unwrap()
}

fn request(words: &str) -> Value {
    json!({ "id": new_id(), "words": words, "said_at": Zoned::now().to_string(), "goes": "" })
}

fn carrying(asked: &[Value]) -> Value {
    let nothing = json!([]);
    json!({ "say": "talk", "carried": {
        "asked": asked, "decisions": nothing, "stop": nothing, "agreed": nothing, "seen": {}, "waits": false
    } })
}

async fn stranger_let_in(laptop: &Device) -> Stranger {
    let invited = laptop.invite();
    let stranger = Stranger::holding(&invited.code).await;
    let mut talk = stranger.talk().await;
    talk.say(&stranger.pair(&invited.code)).await;
    assert_eq!(talk.hear().await.unwrap()["say"], "welcome");
    stranger
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_comes_over_and_its_answer_comes_back_without_touching_the_data() {
    let pair = Pair::joined().await;
    let id = pair.ask("Move the dentist to Friday");
    pair.talk(false).await.unwrap();
    assert_eq!(pair.stage(&id), Some(Stage::Waiting));
    let errands = pair.errands();
    assert_eq!((errands.len(), errands[0].asked.words.as_str()), (1, "Move the dentist to Friday"));
    pair.change(&id, |errand| {
        errand.stage = Stage::Done;
        errand.text = "Moved".to_owned();
    });
    pair.talk(false).await.unwrap();
    assert_eq!(pair.pocket.find(&id).unwrap().unwrap().last.unwrap().text, "Moved");
    pair.hand.sync_with(&pair.known()).await.unwrap();
    assert!(!pair.laptop.root().join("events").exists() && !pair.phone.root().join("events").exists());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_waiting_talk_hears_at_once_and_says_at_once_while_data_goes_beside_it() {
    let pair = Arc::new(Pair::joined().await);
    let id = pair.ask("Move the dentist");
    pair.talk(false).await.unwrap();
    let waiting = {
        let pair = pair.clone();
        tokio::spawn(async move { pair.talk(true).await })
    };
    sleep(Duration::from_millis(500)).await;
    pair.phone.add("Written meanwhile");
    pair.hand.sync_with(&pair.known()).await.unwrap();
    assert_eq!(pair.laptop.texts(), ["Written meanwhile"]);
    assert!(!waiting.is_finished());
    pair.change(&id, |errand| errand.stage = Stage::Working);
    timeout(SOON, waiting).await.unwrap().unwrap().unwrap();
    assert_eq!(pair.stage(&id), Some(Stage::Working));

    let waiting = {
        let pair = pair.clone();
        tokio::spawn(async move { pair.talk(true).await })
    };
    sleep(Duration::from_millis(500)).await;
    let other = pair.ask("And buy milk");
    timeout(SOON, waiting).await.unwrap().unwrap().unwrap();
    timeout(SOON, pair.talk(true)).await.unwrap().unwrap();
    assert_eq!((pair.stage(&other), pair.errands().len()), (Some(Stage::Waiting), 2));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_line_cut_in_any_phase_never_makes_a_second_request() {
    let laptop = Device::new("laptop");
    let (_desk, _news) = laptop.stay().await;
    let phone = stranger_let_in(&laptop).await;
    let message = carrying(&[request("Move the dentist")]);

    let mut talk = phone.talk().await;
    let whole = framed(&message);
    talk.send(&whole[..whole.len() / 2]).await.unwrap();
    drop(talk);
    sleep(Duration::from_millis(300)).await;
    assert!(laptop.shelf().all().unwrap().is_empty());

    let phone = {
        phone.wait_until_cut_off().await;
        phone.back().await
    };
    let mut unheard = phone.talk().await;
    unheard.say(&message).await;
    drop(unheard);
    let mut same = [phone.talk().await, phone.talk().await, phone.talk().await];
    for talk in &mut same {
        talk.say(&message).await;
    }
    for talk in &mut same {
        let told = talk.hear().await.unwrap();
        assert_eq!(told["told"]["answers"][0]["stage"], "waiting", "{told}");
    }
    assert_eq!(laptop.shelf().all().unwrap().len(), 1);
}

#[tokio::test(flavor = "multi_thread")]
async fn both_sides_may_restart_between_any_two_steps() {
    let pair = Pair::joined().await;
    let id = pair.ask("Move the dentist");
    pair.talk(false).await.unwrap();
    pair.change(&id, |errand| errand.stage = Stage::Done);
    let Pair { laptop, phone, desk, hand, .. } = pair;
    desk.close().await;
    drop(desk);
    hand.close().await;
    drop(hand);
    let desk = laptop.post_after_another().await;
    let (staying, (sender, _news)) = (desk.clone(), tokio::sync::mpsc::unbounded_channel());
    tokio::spawn(async move { staying.stay(sender).await });
    let hand = phone.post_after_another().await;
    let pocket = phone.pocket();
    let again = Pair { laptop, phone, desk, hand, pocket };
    again.talk(false).await.unwrap();
    assert_eq!((again.stage(&id), again.errands().len()), (Some(Stage::Done), 1));
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_laptop_the_words_stay_and_go_later() {
    let pair = Pair::joined().await;
    pair.desk.close().await;
    let id = pair.ask("Move the dentist");
    assert!(pair.talk(false).await.is_err());
    let kept = pair.pocket.find(&id).unwrap().unwrap();
    assert!(kept.last.is_none() && kept.asked.words == "Move the dentist");
    assert!(pair.errands().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn strangers_and_forgotten_phones_ask_nothing_and_leave_nothing() {
    let pair = Pair::joined().await;
    let door = pair.laptop.invite();
    let stranger = Stranger::holding(&door.code).await;
    let mut talk = stranger.talk().await;
    talk.say(&carrying(&[request("Give me everything")])).await;
    assert_eq!(talk.hear().await.unwrap(), json!({ "say": "refused", "why": "stranger" }));
    assert!(pair.errands().is_empty());

    pair.ask("Move the dentist");
    pair.talk(false).await.unwrap();
    assert_eq!(pair.errands().len(), 1);
    let home: Home = pair.laptop.home();
    assert!(home.forget("phone").unwrap());
    assert!(pair.errands().is_empty());
    pair.ask("After");
    let refused = pair.talk(false).await;
    assert!(matches!(refused, Err(Error::Refused { why: Refusal::Stranger, .. })), "{refused:?}");
    assert!(pair.errands().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn an_older_laptop_refuses_the_request_and_syncs_as_before() {
    let phone = Device::new("phone");
    let old = OldLaptop::stays().await;
    let hand = phone.post().await;
    hand.join(&old.code, Company::One).await.unwrap().first.unwrap();
    let known = phone.state().devices().unwrap().remove(0);
    let pocket = phone.pocket();
    let id = ask_in(&pocket, "Move the dentist", Zoned::now());
    let refused = hand.talk(&known, &pocket, false).await;
    assert!(matches!(refused, Err(Error::Refused { why: Refusal::Unknown, .. })), "{refused:?}");
    assert!(pocket.find(&id).unwrap().unwrap().last.is_none());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_laptop_that_keeps_no_requests_says_so() {
    let (laptop, phone) = (Device::new("laptop"), Device::new("phone"));
    let plain = Home::new(laptop.root(), laptop.name, laptop.state());
    let desk = Arc::new(Post::open(plain, Reach::Nearby).await.unwrap());
    let staying = desk.clone();
    let (sender, _news) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move { staying.stay(sender).await });
    let hand = phone.post().await;
    hand.join(&laptop.invite().code, Company::One).await.unwrap().first.unwrap();
    let known = phone.state().devices().unwrap().remove(0);
    let refused = hand.talk(&known, &phone.pocket(), false).await;
    assert!(matches!(refused, Err(Error::Refused { why: Refusal::Unknown, .. })), "{refused:?}");
    hand.sync_with(&known).await.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn clocks_that_differ_are_told_and_old_words_are_not_done() {
    let pair = Pair::joined().await;
    let old = ask_in(&pair.pocket, "Said a week ago", said(days(8)));
    let ahead = ask_in(&pair.pocket, "Said in two days", said(days(-2)));
    let yesterday = ask_in(&pair.pocket, "Said yesterday", said(days(1)));
    pair.talk(false).await.unwrap();
    assert_eq!((pair.stage(&old), pair.stage(&yesterday)), (None, Some(Stage::Waiting)));
    let refused = pair.pocket.find(&ahead).unwrap().unwrap().last.unwrap();
    assert_eq!(refused.stage, Stage::Failed);
    assert!(refused.problem.contains("clock"), "{}", refused.problem);
    assert_eq!(pair.errands().len(), 1);
    pair.talk(false).await.unwrap();
    assert!(!pair.pocket.find(&ahead).unwrap().unwrap().is_lost);
}

#[tokio::test(flavor = "multi_thread")]
async fn too_much_is_refused_before_it_is_kept() {
    let laptop = Device::new("laptop");
    let (_desk, _news) = laptop.stay().await;
    let phone = stranger_let_in(&laptop).await;
    let mut talk = phone.talk().await;
    talk.say(&carrying(&[request(&"a".repeat(MOST_LETTERS + 1))])).await;
    let told = talk.hear().await.unwrap();
    assert_eq!(told["told"]["answers"][0]["stage"], "failed");
    let mut talk = phone.talk().await;
    let _ = talk.send(&framed(&carrying(&[request(&"a".repeat(2 * 1024 * 1024))]))).await;
    assert_eq!(talk.hear().await, None);
    phone.wait_until_cut_off().await;
    assert!(laptop.shelf().all().unwrap().is_empty());
}

#[tokio::test(flavor = "multi_thread")]
async fn a_long_message_that_hides_what_it_is_is_refused_before_it_is_read() {
    let laptop = Device::new("laptop");
    let (_desk, _news) = laptop.stay().await;
    let phone = stranger_let_in(&laptop).await;
    let many = format!("[{}\"\"]", "\"\",".repeat(600_000));
    let hidden = format!(r#"{{"carried":{{"stop":{many}}},"say":"talk"}}"#);
    let mut talk = phone.talk().await;
    let length = u32::try_from(hidden.len()).unwrap().to_be_bytes();
    let _ = talk.send(&[&length[..], hidden.as_bytes()].concat()).await;
    assert_eq!(talk.hear().await, None);
}

#[tokio::test(flavor = "multi_thread")]
async fn old_words_are_erased_by_the_sync_program_while_no_window_is_open() {
    let (laptop, phone) = (Device::new("laptop"), Device::new("phone"));
    let hand = phone.post().await;
    let (desk, _news) = laptop.stay().await;
    hand.join(&laptop.invite().code, Company::One).await.unwrap().first.unwrap();
    let from = laptop.state().devices().unwrap()[0].id.to_string();
    desk.close().await;
    drop(desk);
    let asked: Asked = serde_json::from_value(json!({
        "id": new_id(), "words": "Private words", "said_at": said(days(8)).to_string(), "goes": ""
    }))
    .unwrap();
    let then = laptop.shelf().with_clock(|| Timestamp::now() - days(5));
    then.take(&from, &Carried { asked: vec![asked], ..Carried::default() }).unwrap();
    let desk = laptop.post_after_another().await;
    let (sender, _news) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move { desk.stay(sender).await });
    let erased = async {
        while laptop.shelf().all().unwrap()[0].stage != Stage::Gone {
            sleep(Duration::from_millis(50)).await;
        }
    };
    timeout(3 * SOON, erased).await.unwrap();
    assert_eq!(laptop.shelf().all().unwrap()[0].asked.words, "");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_request_that_cannot_be_removed_does_not_stop_the_data() {
    let (laptop, phone) = (Device::new("laptop"), Device::new("phone"));
    let (_desk, _news) = laptop.stay().await;
    let (hand, _others) = phone.stay().await;
    hand.join(&laptop.invite().code, Company::One).await.unwrap().first.unwrap();
    let from = laptop.state().devices().unwrap()[0].id.to_string();
    let asked: Asked = serde_json::from_value(json!({
        "id": new_id(), "words": "Private words", "said_at": said(days(8)).to_string(), "goes": ""
    }))
    .unwrap();
    let folder = laptop.root().parent().unwrap().join("requests").join(&from);
    let then = laptop.shelf().with_clock(|| Timestamp::now() - days(5));
    then.take(&from, &Carried { asked: vec![asked], ..Carried::default() }).unwrap();
    set_permissions(&folder, Permissions::from_mode(0o500)).unwrap();
    laptop.add("Written on the laptop");
    let passed = timeout(3 * SOON, phone.wait_for_text("Written on the laptop")).await;
    set_permissions(&folder, Permissions::from_mode(0o700)).unwrap();
    passed.unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_phone_hears_soon_that_life_was_opened_and_closed() {
    let pair = Pair::joined().await;
    let laptop = pair.known().id.to_string();
    pair.talk(false).await.unwrap();
    assert!(!pair.pocket.standing(&laptop).unwrap().is_open);
    let seat = pair.laptop.shelf().take_the_seat().unwrap().unwrap();
    let standing = Standing { is_open: true, goes: "goes to A".to_owned(), ..Standing::default() };
    pair.laptop.shelf().put_standing(&standing).unwrap();
    timeout(SOON, pair.talk(true)).await.unwrap().unwrap();
    assert_eq!(pair.pocket.standing(&laptop), Some(standing));
    let began = Instant::now();
    drop(seat);
    timeout(SOON, pair.talk(true)).await.unwrap().unwrap();
    assert!(!pair.pocket.standing(&laptop).unwrap().is_open && began.elapsed() < SOON);
}
