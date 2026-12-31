use crate::phone::{Phone, TODAY};
use jiff::{ToSpan, Zoned};
use life_core::big_goal::time_told;
use life_mobile::{BigGoalLine, BirthQuestion, StepBack, drawings};

const PRODUCT: &str = "Live from my own product";
const PRODUCT_BEGAN_DAYS_AGO: i32 = 200;

fn goal(phone: &Phone, title: &str) -> BigGoalLine {
    phone.panel().goals.big.into_iter().find(|goal| goal.title == title).unwrap()
}

fn begun(phone: &Phone, title: &str) -> String {
    phone.life.answer_birth(BirthQuestion::What, title.to_owned(), TODAY).unwrap();
    phone.life.begin_big_goal(TODAY).unwrap().goal
}

#[test]
fn a_goal_with_every_milestone_passed_asks_for_the_top_and_becomes_a_peak() {
    let phone = Phone::with_samples();
    let before = goal(&phone, PRODUCT);
    assert_eq!(before.at_the_top, None);
    for milestone in before.milestones.iter().filter(|milestone| !milestone.is_done) {
        let (goal, milestone) = (before.reference.clone(), milestone.reference.clone());
        phone.life.mark_milestone(goal, milestone, true, TODAY).unwrap();
    }
    let ready = goal(&phone, PRODUCT);
    assert_eq!(ready.at_the_top.as_deref(), Some("Every milestone is passed. Is this the top?"));
    assert!(ready.step.is_some(), "the next step stays");

    let said = phone.life.reach_big_goal(ready.reference.clone(), TODAY).unwrap();
    assert_eq!(said.text, format!("Reached: {PRODUCT}"));
    assert!(matches!(said.back, StepBack::Undo { .. }));
    let goals = phone.panel().goals;
    assert!(goals.big.iter().all(|goal| goal.reference != ready.reference));
    let [peak] = goals.peaks.as_slice() else { panic!("{:?}", goals.peaks) };
    let took = (Zoned::now().date() - TODAY.saturating_sub(PRODUCT_BEGAN_DAYS_AGO.days())).get_days();
    let after = format!(", after {}", time_told(took.into()));
    assert!(peak.when.starts_with("Reached on ") && peak.when.ends_with(&after), "{}", peak.when);
    assert!(peak.sums.ends_with("5 milestones"), "{}", peak.sums);
    assert_eq!(peak.why.as_deref(), Some("I choose what I work on"));

    let again = phone.life.reach_big_goal(ready.reference.clone(), TODAY).unwrap();
    assert_eq!(again.back, StepBack::Nothing);
    phone.undo();
    assert_eq!(goal(&phone, PRODUCT), ready);
}

#[test]
fn a_goal_without_milestones_is_reached_too() {
    let phone = Phone::new();
    let sail = begun(&phone, "Sail");
    assert_eq!(goal(&phone, "Sail").at_the_top, None);
    phone.life.reach_big_goal(sail, TODAY).unwrap();
    let goals = phone.panel().goals;
    assert_eq!((goals.big.len(), goals.peaks.len()), (0, 1));
    assert_eq!((goals.peaks[0].sums.as_str(), &goals.peaks[0].why), ("", &None));
}

#[test]
fn a_number_that_is_reached_tells_so_on_its_goal() {
    let phone = Phone::with_samples();
    assert_eq!(goal(&phone, "Ride across all Japan").at_the_top, None);
    phone.add("prefectures 47");
    assert_eq!(goal(&phone, "Ride across all Japan").at_the_top.as_deref(), Some("The top is reached"));
}

#[test]
fn the_fifth_peak_brings_northern_lights() {
    let phone = Phone::new();
    for (at, title) in ["Sail", "Paint", "Sing", "Dive", "Fly"].into_iter().enumerate() {
        phone.life.reach_big_goal(begun(&phone, title), TODAY).unwrap();
        assert_eq!(phone.panel().goals.have_northern_lights, at == 4, "{title}");
    }
}

#[test]
fn everything_for_the_fireworks_can_be_drawn() {
    let drawings = drawings();
    assert_eq!((drawings.climber.len(), drawings.cheer.len(), drawings.burst.len()), (2, 2, 70));
    assert!(drawings.signs.iter().all(|sign| sign.outline.len() > 15));
}
