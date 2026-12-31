use crate::phone::{Phone, TODAY, moment_in};
use jiff::civil::date;
use life_mobile::{LightKind, StreamKind, drawings};

#[test]
fn the_day_tells_what_is_left_what_is_next_and_when_the_light_is_golden() {
    let phone = Phone::new();
    phone.keep_state();
    phone.add("18:00-20:00 Dinner with parents");
    let now = phone.now(14, 20);
    assert_eq!((now.left.as_str(), now.told.as_str()), ("9h 40m", "left, 7h40m of it free"));
    let next = &now.next[0];
    assert_eq!(
        (next.time.as_str(), next.title.as_str(), next.told.as_str()),
        ("18:00", "Dinner with parents", "in 3h40m")
    );
    assert_eq!((now.events.len(), now.is_evening, now.is_sun_up), (1, false, true));
    assert!(now.bands.first().unwrap().from == 0.0 && now.bands.last().unwrap().to == 1.0);
    assert!(now.bands.windows(2).all(|pair| pair[0].to == pair[1].from));
    assert!(now.bands.iter().any(|band| band.light == LightKind::Golden && !band.is_past));
    assert!(now.golden.unwrap().starts_with("about "));
    assert!(phone.now(15, 40).golden.unwrap().starts_with("until "));
    assert!(phone.now(22, 0).golden.unwrap().starts_with("tomorrow"));
    assert_eq!(now.place.map(|place| (place.name, place.is_a_guess)), Some(("London".to_owned(), true)));
}

#[test]
fn before_six_the_day_is_ahead_and_the_evening_is_known() {
    let phone = Phone::new();
    assert_eq!(phone.now(3, 0).told, "ahead, from 6 in the morning");
    assert_eq!(phone.now(9, 0).question, "What is the one thing today?");
    let evening = phone.now(22, 30);
    assert!(evening.is_evening);
    assert_eq!(
        (evening.told.as_str(), evening.question.as_str()),
        ("left, the rest can wait", "What is the one thing now?")
    );
}

#[test]
fn without_a_known_place_the_day_has_no_light_and_still_works() {
    let phone = Phone::new();
    phone.keep_state();
    let now = phone.life.now(moment_in("Etc/Unknown", 14, 20)).unwrap();
    assert!(now.bands.is_empty() && now.golden.is_none() && now.place.is_none());
    assert_eq!(now.left, "9h 40m");
    assert!(phone.day(TODAY).golden.is_some());
}

#[test]
fn an_old_name_of_the_zone_finds_its_city() {
    let phone = Phone::new();
    phone.keep_state();
    let place = phone.life.now(moment_in("Europe/Kiev", 9, 0)).unwrap().place.unwrap();
    assert_eq!(place.name, "Kyiv");
}

#[test]
fn a_typed_city_is_kept_after_a_restart() {
    let phone = Phone::new();
    phone.keep_state();
    let found = phone.life.find_places("syd".to_owned());
    assert_eq!((found[0].name.as_str(), found[0].aside.as_str()), ("Sydney", "Australia"));
    assert!(phone.life.choose_place("Atlantis".to_owned()).is_err());
    assert_eq!(phone.life.choose_place("Sydney".to_owned()).unwrap().text, "Sun times for Sydney");
    phone.keep_state();
    let place = phone.now(12, 0).place.unwrap();
    assert_eq!((place.name.as_str(), place.is_a_guess), ("Sydney", false));
}

#[test]
fn the_one_thing_is_offered_chosen_and_replaced_as_one_change() {
    let phone = Phone::new();
    for text in ["Write the plan", "Call Anna", "Buy bread", "Read a chapter"] {
        phone.add(text);
    }
    phone.add_on("Old promise", date(2026, 12, 24));
    let home = phone.panel().home;
    assert!(home.one.is_none());
    assert_eq!(home.offers.len(), 3);
    let shown = home.offers.iter().map(|offer| &offer.text).chain(home.others.iter().map(|one| &one.text));
    assert_eq!(shown.count(), 5);

    let first = home.offers[0].clone();
    assert_eq!(
        phone.life.choose_one_thing(first.reference.clone(), TODAY).unwrap().text,
        format!("The one thing: {}", first.text)
    );
    let home = phone.panel().home;
    assert_eq!(home.one.unwrap().reference, first.reference);
    assert!(home.offers.iter().all(|offer| offer.reference != first.reference));
    assert_eq!(home.others.len(), 4);

    let second = home.offers[0].clone();
    phone.life.choose_one_thing(second.reference.clone(), TODAY).unwrap();
    assert_eq!(phone.panel().home.one.unwrap().reference, second.reference);
    phone.undo();
    assert_eq!(phone.panel().home.one.unwrap().reference, first.reference);
}

#[test]
fn a_late_task_says_so_and_a_task_shows_the_goal_it_leads_to() {
    let phone = Phone::with_samples();
    let home = phone.panel().home;
    let lines: Vec<_> = home.one.into_iter().chain(home.others).collect();
    assert!(lines.iter().any(|line| line.late.as_deref().is_some_and(|late| late.starts_with("from "))));
    assert!(lines.iter().filter_map(|line| line.leads_to.as_ref()).any(|goal| goal.sign.is_some()));
}

#[test]
fn a_habit_with_an_amount_grows_by_its_portion() {
    let phone = Phone::with_samples();
    let water = || phone.panel().home.habits.iter().find(|habit| habit.title == "Water").unwrap().clone();
    assert_eq!((water().progress.as_deref(), water().share), (Some("3/8 glasses"), 0.375));
    assert_eq!(phone.life.press_habit(water().reference, false, TODAY).unwrap().text, "Water: 4/8 glasses");
    assert_eq!(water().share, 0.5);
    phone.undo();
    assert_eq!(water().progress.as_deref(), Some("3/8 glasses"));
}

#[test]
fn a_plain_habit_turns_on_and_off() {
    let phone = Phone::with_samples();
    let habit = || phone.panel().home.habits[0].clone();
    assert_eq!(phone.life.press_habit(habit().reference, false, TODAY).unwrap().text, "Done: Train");
    assert_eq!((habit().done_today, habit().share), (true, 1.0));
    assert_eq!(phone.life.press_habit(habit().reference, true, TODAY).unwrap().text, "Not done: Train");
    assert!(!habit().done_today);
}

#[test]
fn money_says_what_is_left_and_the_river_loses_nothing() {
    let phone = Phone::with_samples();
    let money = phone.panel().money;
    assert_eq!((money.month.as_str(), money.figure.title.as_str()), ("December", "Left this month"));
    assert!(money.figure.told.starts_with("left for 5 days, "), "{}", money.figure.told);
    let sum = |streams: &[life_mobile::Stream]| streams.iter().map(|one| one.share).sum::<f64>();
    assert!((sum(&money.sources) - 1.0).abs() < 1e-9 && (sum(&money.branches) - 1.0).abs() < 1e-9);
    assert!(money.branches.iter().any(|one| one.budget.is_some()));
}

#[test]
fn money_without_a_budget_or_income_shows_what_was_spent() {
    let phone = Phone::new();
    assert!(!phone.panel().money.has_moved);
    phone.add("coffee 4.50 usd");
    let money = phone.panel().money;
    assert_eq!((money.figure.title.as_str(), money.figure.value.as_str()), ("Spent this month", "4.50 USD"));
    assert_eq!(money.sources[0].kind, StreamKind::FromAccounts);
    assert_eq!((money.branches.len(), money.branches[0].kind), (1, StreamKind::Spending));
}

#[test]
fn health_tells_the_way_to_the_target_and_the_range_of_the_ruler() {
    let phone = Phone::with_samples();
    let health = phone.panel().health;
    let weight = health.measures.iter().find(|measure| measure.name == "weight").unwrap();
    assert_eq!(weight.value, format!("{} {}", weight.number, weight.unit));
    assert_eq!(weight.target_number.clone().map(|target| target + " kg"), weight.target);
    assert!(weight.to_go.as_deref().is_some_and(|told| told.ends_with(" to go")));
    let field = health.fields.iter().find(|field| field.name == "weight").unwrap();
    let last = field.last_value.unwrap();
    assert!(field.least < last && last < field.most);
    assert!(!health.facts.is_empty() && health.facts.iter().all(|fact| !fact.value.is_empty()));
    assert!(health.facts.iter().all(|fact| !["Weight", "Waist"].contains(&fact.title.as_str())));
}

#[test]
fn goals_show_their_state_and_a_milestone_turns_there_and_back() {
    let phone = Phone::with_samples();
    let goals = phone.panel().goals.big;
    assert!(goals.iter().any(|goal| goal.step.is_some()) && goals.iter().any(|goal| goal.is_still));
    let can_turn = |one: &&life_mobile::MilestoneLine| !one.is_done && !one.is_passed_by_itself;
    let goal = goals
        .iter()
        .find(|goal| goal.number.is_none() && goal.milestones.iter().any(|one| can_turn(&one)))
        .unwrap();
    let milestone = goal.milestones.iter().find(can_turn).unwrap().clone();
    let mark = |is_done| {
        let (goal, milestone) = (goal.reference.clone(), milestone.reference.clone());
        phone.life.mark_milestone(goal, milestone, is_done, TODAY).unwrap()
    };
    assert_eq!(mark(true).text, format!("Passed: {}", milestone.title));
    let now = phone.panel().goals.big.into_iter().find(|one| one.reference == goal.reference).unwrap();
    assert!(now.share > goal.share);
    assert_eq!(mark(true).text, format!("Already done: {}", milestone.title));
    assert_eq!(mark(false).text, format!("Open again: {}", milestone.title));
}

#[test]
fn a_step_added_to_a_goal_becomes_its_next_step() {
    let phone = Phone::new();
    phone.keep_state();
    phone.life.answer_birth(life_mobile::BirthQuestion::What, "Open a bakery".to_owned(), TODAY).unwrap();
    let goal = phone.life.begin_big_goal(TODAY).unwrap().goal;
    assert_eq!(phone.panel().goals.big[0].without_a_step, "No next step");
    let said = phone.life.add_step(goal.clone(), "Visit three owners".to_owned(), TODAY).unwrap();
    assert_eq!(said.text, "Next step: Visit three owners, without a date");
    let step = phone.panel().goals.big[0].step.clone().unwrap();
    assert_eq!(step.text, "Visit three owners");
    assert!(phone.life.add_step(goal, "  ".to_owned(), TODAY).is_err());
    phone.life.mark_entry(step.reference, true, TODAY).unwrap();
    assert!(phone.panel().goals.big[0].step.is_none());
}

#[test]
fn every_sign_and_mountain_can_be_drawn() {
    let drawings = drawings();
    let signs = drawings.signs;
    assert_eq!(signs.len(), 30);
    assert!(signs.iter().all(|sign| sign.rows.iter().all(|row| row.len() == sign.rows[0].len())));
    let shapes: Vec<String> = drawings.mountains.into_iter().map(|form| form.shape).collect();
    assert_eq!(shapes, ["fuji", "horn", "shoulders", "twin", "dome", "alp"]);
}
