use super::*;
use jiff::Zoned;
use life_agent::answerer::Answerer;
use life_tools::errands::shelf::{Errand, Shelf};
use life_tools::errands::{Asked, Carried, Decision, Stage as Step, new_id};

const PHONE: &str = "phone";

fn shelf(stage: &Stage) -> Shelf {
    Shelf::in_folder(stage.folder.path().join("requests"))
}

fn answers_the_phone(script: Script) -> Stage {
    let stage = Stage::new(150, 44, script);
    let root = stage.folder.path().join("data");
    shelf(&stage).keep_to(&root).unwrap();
    let heard = stage.heard.clone();
    stage.ui.answer_the_phone(Answerer {
        connect: Arc::new(move |_, server| {
            Ok((fake_agent(server, script, heard.clone()), json!({ "cwd": "/" })))
        }),
        shelf: shelf(&stage),
        folder: stage.folder.path().join("state"),
        location: Location { root, device: "desktop".to_owned() },
        program: PathBuf::from("life-tui"),
        clock: || TODAY.at(12, 40, 0, 0).to_zoned(TimeZone::UTC).unwrap(),
    });
    stage
}

fn ask_on_the_phone(stage: &Stage, words: &str) -> String {
    let goes = "goes to Anthropic".to_owned();
    let asked = Asked { id: new_id(), words: words.to_owned(), said_at: Zoned::now(), goes, planned: None };
    let id = asked.id.clone();
    shelf(stage).take(PHONE, &Carried { asked: vec![asked], ..Carried::default() }).unwrap();
    id
}

fn errand(stage: &Stage) -> Errand {
    shelf(stage).all().unwrap().remove(0)
}

fn waits_then_adds(_: &str, voice: &mut Voice) {
    thread::sleep(Duration::from_millis(1500));
    voice.add("Call Anna about the boat");
}

fn pays(_: &str, voice: &mut Voice) {
    voice.add("coffee 4.50 usd #food");
}

#[test]
fn work_for_the_phone_is_seen_and_leaves_the_window_and_the_draft_alone() {
    let stage = answers_the_phone(waits_then_adds);
    stage.press(&["c"]);
    stage.app.type_text("Half a thought");
    ask_on_the_phone(&stage, "Remind me about the boat");
    stage.wait("the sign", || stage.shows("for your phone"));
    stage.wait("the end", || errand(&stage).stage == Step::Done);
    stage.must_show(&["Half a thought"]);
    assert!(!stage.shows("Remind me about the boat"));
    stage.press(&["escape"]);
    stage.wait("the end of the sign", || !stage.shows("for your phone"));
    stage.press(&["c"]);
    stage.must_show(&["Remind me about the boat", "Call Anna about the boat", "Half a thought"]);
}

#[test]
fn what_the_phone_asked_for_is_taken_back_in_the_window_as_a_whole() {
    let stage = answers_the_phone(|_, voice| {
        voice.add("Call Anna about the boat");
        voice.add("Call Boris about the boat");
    });
    let before = stage.count("entry");
    ask_on_the_phone(&stage, "Two calls about the boat");
    stage.wait("the end", || errand(&stage).stage == Step::Done);
    assert_eq!(stage.count("entry"), before + 2);
    stage.press(&["c"]);
    stage.press(&["ctrl+z"]);
    assert_eq!(stage.count("entry"), before);
}

#[test]
fn a_card_of_the_phone_waits_on_the_phone_and_not_in_the_window() {
    let stage = answers_the_phone(pays);
    let before = stage.count("transaction");
    let id = ask_on_the_phone(&stage, "Coffee");
    stage.wait("the card", || errand(&stage).stage == Step::Done);
    assert!(stage.ui.proposal().is_none() && stage.count("transaction") == before);
    stage.press(&["c"]);
    stage.press(&["enter"]);
    assert_eq!(stage.count("transaction"), before);
    stage.press(&["escape"]);
    let card = errand(&stage).cards[0].fingerprint.clone();
    let decisions = vec![Decision { id, card, is_yes: true, saw_whole: true }];
    shelf(&stage).take(PHONE, &Carried { decisions, ..Carried::default() }).unwrap();
    stage.wait("the save", || stage.count("transaction") == before + 1);
    stage.press(&["c"]);
    stage.must_show(&["4.50 USD"]);
}
