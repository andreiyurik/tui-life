use crate::phone::{Phone, TODAY, open};
use life_mobile::{Birth, BirthQuestion, LifeError};

fn answered(phone: &Phone, question: BirthQuestion, text: &str) -> Birth {
    phone.life.answer_birth(question, text.to_owned(), TODAY).unwrap()
}

fn goes_on(phone: &Phone) -> BirthQuestion {
    phone.life.go_on_with_birth(TODAY).unwrap().at
}

fn reason(error: LifeError) -> String {
    error.to_string()
}

#[test]
fn a_big_goal_is_born_with_four_questions_and_undone_as_one() {
    let phone = Phone::new();
    phone.keep_state();
    let birth = phone.life.birth(TODAY).unwrap();
    assert_eq!(
        (birth.at, birth.number, birth.questions, birth.has_a_name),
        (BirthQuestion::What, 0, 4, false)
    );
    assert_eq!(answered(&phone, BirthQuestion::What, "Open a bakery").sign, "shop");
    assert_eq!(goes_on(&phone), BirthQuestion::ByWhen);
    let offer = phone.life.birth(TODAY).unwrap().day_offers[1].clone();
    assert_eq!(offer.title, "3 years");
    assert_eq!(answered(&phone, BirthQuestion::ByWhen, &offer.answer).by.as_deref(), Some("by 2029"));
    assert_eq!(goes_on(&phone), BirthQuestion::Why);
    answered(&phone, BirthQuestion::Why, "Мой запах утра");
    assert_eq!(goes_on(&phone), BirthQuestion::FirstStep);
    answered(&phone, BirthQuestion::FirstStep, "Write to three owners");
    let born = phone.life.begin_big_goal(TODAY).unwrap();
    let goal = phone.panel().goals.big[0].clone();
    assert_eq!((goal.reference, goal.why.as_deref()), (born.goal, Some("Мой запах утра")));
    assert_eq!(goal.step.unwrap().text, "Write to three owners");
    assert_eq!(phone.life.birth(TODAY).unwrap().what, "");
    assert_eq!(phone.life.undo(Some(born.change)).unwrap().text.split(':').next(), Some("Undone"));
    assert!(phone.panel().goals.big.is_empty() && phone.panel().home.others.is_empty());
}

#[test]
fn a_name_that_says_the_day_skips_that_question_and_back_shows_it() {
    let phone = Phone::new();
    phone.keep_state();
    let birth = answered(&phone, BirthQuestion::What, "Save 60000 usd by 2031");
    assert_eq!((birth.sign.as_str(), birth.by.as_deref()), ("bag", Some("by 2031")));
    assert_eq!(goes_on(&phone), BirthQuestion::Why);
    assert_eq!(phone.life.go_back_in_birth(TODAY).unwrap().at, BirthQuestion::ByWhen);
    assert_eq!(phone.life.go_back_in_birth(TODAY).unwrap().at, BirthQuestion::What);
    assert_eq!(phone.life.go_back_in_birth(TODAY).unwrap().at, BirthQuestion::What);
}

#[test]
fn an_answer_that_is_not_understood_is_refused_where_it_was_asked() {
    let phone = Phone::new();
    phone.keep_state();
    assert_eq!(
        reason(phone.life.go_on_with_birth(TODAY).unwrap_err()),
        "A name with a letter or a digit is enough"
    );
    answered(&phone, BirthQuestion::What, "Open a bakery");
    answered(&phone, BirthQuestion::ByWhen, "when it rains");
    assert!(phone.life.begin_big_goal(TODAY).is_err());
    assert_eq!(phone.life.birth(TODAY).unwrap().at, BirthQuestion::ByWhen);
    assert!(phone.panel().is_empty);
}

#[test]
fn a_draft_and_its_sign_live_through_a_restart_outside_the_data() {
    let phone = Phone::new();
    phone.keep_state();
    answered(&phone, BirthQuestion::What, "Open a bakery");
    phone.life.choose_sign("heart".to_owned(), TODAY).unwrap();
    phone.life.keep_birth().unwrap();
    let again = open(&phone.folder, "phone-test");
    again.keep_state_in(phone.state().to_str().unwrap().to_owned(), String::new(), String::new());
    let birth = again.birth(TODAY).unwrap();
    assert_eq!((birth.what.as_str(), birth.sign.as_str()), ("Open a bakery", "heart"));
    assert!(!phone.folder.path().join("events").exists());
}
