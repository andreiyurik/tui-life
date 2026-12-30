use super::*;
use crate::capture::{CaptureKind, parse, refusal};
use crate::lists::drop_list;
use crate::{Author, Snapshot};
use jiff::civil::date;

const TODAY: Date = date(2026, 12, 29);

struct Home {
    _folder: tempfile::TempDir,
    store: Store,
}

impl Home {
    fn new() -> Self {
        let folder = tempfile::tempdir().unwrap();
        let store = Store::open(folder.path(), "desktop").unwrap();
        Self { _folder: folder, store }
    }

    fn with(changes: Vec<Change>) -> Self {
        let mut home = Self::new();
        home.save(changes);
        home
    }

    fn save(&mut self, changes: Vec<Change>) {
        self.store.commit(Author::Me, changes).unwrap();
    }

    fn on(&self, day: Date) -> Snapshot {
        Snapshot::of(&self.store, day, day)
    }

    fn goal(&self, name: &str) -> BigGoal {
        self.goal_on(name, self.store.records(BIG_GOAL).next().unwrap().changed.day().unwrap())
    }

    fn goal_on(&self, name: &str, day: Date) -> BigGoal {
        self.on(day).big_goals.get(name).unwrap().clone()
    }

    fn type_in(&mut self, line: &str) -> crate::capture::Capture {
        let capture = parse(line, TODAY, &self.on(TODAY).known).unwrap();
        self.save(capture.changes.clone());
        capture
    }
}

fn goal(name: &str, more: Fields) -> Change {
    let mut fields = fields! { "title": name, "state": "active", "begin": date(2026, 1, 1) };
    fields.extend(more);
    Change::set(BIG_GOAL, name, fields)
}

fn list(name: &str) -> Change {
    Change::set("list", name, fields! { "title": name, "state": "active" })
}

fn stage(list: &str, state: &str) -> Change {
    Change::set("project", list, fields! { "list": list, "state": state })
}

fn task(name: &str, more: Fields) -> Change {
    let mut fields = fields! { "type": "task", "text": name, "state": "open" };
    fields.extend(more);
    Change::set("entry", name, fields)
}

fn focus(name: &str, day: Date, more: Fields) -> Change {
    let mut fields = fields! { "day": day, "minutes": 60 };
    fields.extend(more);
    Change::set("focus", name, fields)
}

fn milestone(name: &str, state: &str) -> Change {
    Change::set(MILESTONE, name, fields! { "big_goal": "japan", "title": name, "state": state })
}

fn value(day: Date, value: f64) -> Change {
    Change::create("measure", fields! { "name": "subscribers", "day": day, "value": value })
}

#[test]
fn a_big_goal_needs_only_a_name() {
    let mut home = Home::new();
    let capture = home.type_in("big goal Ride across all Japan");
    assert_eq!(capture.kind, CaptureKind::BigGoal);
    let goal = home.goal_on("ride-across-all-japan", TODAY);
    assert_eq!((goal.title.as_str(), goal.way, goal.share), ("Ride across all Japan", Way::Open, None));
    assert_eq!((goal.sign.as_str(), goal.next.clone()), ("globe", Next::Missing));
    assert_eq!(refusal("big goal", TODAY, &home.on(TODAY).known).unwrap(), crate::capture::BIG_GOAL_WANTED);
    let told = refusal("goal Ride across all Japan", TODAY, &home.on(TODAY).known).unwrap();
    assert!(told.ends_with("big goal Ride across all Japan"), "{told}");
}

#[test]
fn done_when_decides_between_money_a_number_and_milestones() {
    let read = |typed: &str| Plan::read(typed, TODAY);
    let house = read("Buy a house 60 000 usd by 2031");
    let aim = Aim { amount: 60_000.0, unit: "USD".into(), is_money: true };
    assert_eq!((house.title.as_str(), house.aim.clone()), ("Buy a house", Some(aim)));
    let channel = read("100 000 subscribers on YouTube by 2029");
    assert_eq!(channel.title, "100 000 subscribers on YouTube");
    assert_eq!(channel.measure(&crate::capture::Known::default()).as_deref(), Some("subscribers"));
    assert_eq!(read("Save $1500").aim.unwrap().amount, 1500.0);
    assert_eq!(read("Reach 100k followers").aim.unwrap().amount, 100_000.0);
    let mut plan = read("Speak Spanish freely");
    assert_eq!(plan.aim, None);
    plan.finish_line("I pass the B2 exam");
    assert_eq!((plan.aim.clone(), plan.done_when.as_deref()), (None, Some("I pass the B2 exam")));
    plan.finish_line("2000 words");
    assert_eq!(plan.aim.unwrap().unit, "words");
}

#[test]
fn a_year_is_its_last_day_and_is_told_as_a_year() {
    for (typed, day, told) in [
        ("2031", date(2031, 12, 31), "by 2031"),
        ("by Sep 2028", date(2028, 9, 30), "by Sep 2028"),
        ("2028-02", date(2028, 2, 29), "by Feb 2028"),
        ("до сентября 2028", date(2028, 9, 30), "by Sep 2028"),
        ("сентябрь 2028", date(2028, 9, 30), "by Sep 2028"),
        ("may", date(2027, 5, 31), "by May 2027"),
        ("2028-09-14", date(2028, 9, 14), "by 14 Sep 2028"),
        ("14 Sep 2028", date(2028, 9, 14), "by 14 Sep 2028"),
        ("summer 2029", date(2029, 8, 31), "by Aug 2029"),
        ("by the end of summer 2029", date(2029, 8, 31), "by Aug 2029"),
        ("летом 2028", date(2028, 8, 31), "by Aug 2028"),
        ("winter 2028", date(2029, 2, 28), "by Feb 2029"),
        ("next spring", date(2027, 5, 31), "by May 2027"),
        ("end of 2029", date(2029, 12, 31), "by 2029"),
        ("к концу 2029 года", date(2029, 12, 31), "by 2029"),
        ("end of the year", date(2026, 12, 31), "by 2026"),
        ("end of next year", date(2027, 12, 31), "by 2027"),
        ("early 2029", date(2029, 3, 31), "by Mar 2029"),
        ("middle of 2029", date(2029, 6, 30), "by Jun 2029"),
        ("Q3 2029", date(2029, 9, 30), "by Sep 2029"),
        ("in 3 years", date(2029, 12, 29), "by 29 Dec 2029"),
        ("in a year", date(2027, 12, 29), "by 29 Dec 2027"),
        ("через 3 года", date(2029, 12, 29), "by 29 Dec 2029"),
        ("18 months", date(2028, 6, 29), "by 29 Jun 2028"),
        ("09.2028", date(2028, 9, 30), "by Sep 2028"),
        ("2028 sep", date(2028, 9, 30), "by Sep 2028"),
    ] {
        let read = by_from_text(typed, TODAY);
        assert_eq!(read, Some(day), "{typed}");
        assert_eq!(by_told(day), told);
    }
    for wrong in
        ["", "2020", "soon", "Sep 2020", "march on", "sumer 2029", "end of soon", "0 years", "2029 2030"]
    {
        assert_eq!(by_from_text(wrong, TODAY), None, "{wrong}");
    }
}

fn savings(name: &str) -> [Change; 2] {
    let account =
        fields! { "name": name, "title": name, "type": "savings", "currency": "USD", "state": "open" };
    let balance = fields! { "account": name, "day": date(2026, 12, 1), "amount": "14000" };
    [Change::create("account", account), Change::create("balance", balance)]
}

#[test]
fn one_savings_account_in_the_currency_is_taken_and_several_are_asked() {
    let mut home = Home::with(savings("fund").to_vec());
    home.type_in("big goal Buy a house 60000 usd by 2031");
    let goal = home.goal_on("buy-a-house", TODAY);
    assert_eq!((goal.way, goal.accounts.clone()), (Way::Money, vec!["fund".to_owned()]));
    assert_eq!(goal.number_told().unwrap(), "14 000 of 60 000 USD");
    assert_eq!(goal.private(), Some(Private::Money));
    home.save(savings("other").to_vec());
    home.type_in("big goal Buy a boat 9000 usd");
    let boat = home.goal_on("buy-a-boat", TODAY);
    assert_eq!((boat.way, boat.measure.as_deref()), (Way::Number, Some("buy-a-boat")));
    assert_eq!(boat.private(), Some(Private::Money));
    assert_ne!(boat.shape, goal.shape);
    assert_ne!(boat.hue, goal.hue);
}

#[test]
fn a_growing_number_counts_from_zero_and_a_debt_from_its_start() {
    let more = fields! { "measure": "subscribers", "target": 60_000, "unit": "subscribers" };
    let home = Home::with(vec![goal("tube", more), value(date(2026, 12, 1), 14_000.0)]);
    let tube = home.goal_on("tube", TODAY);
    assert!((tube.share.unwrap() - 0.2333).abs() < 0.001);
    let debt = fields! { "measure": "debt", "start": 5000, "target": 0, "unit": "USD" };
    let left = Change::create("measure", fields! { "name": "debt", "day": date(2026, 12, 1), "value": 4000 });
    let home = Home::with(vec![goal("debt", debt), left]);
    assert!((home.goal_on("debt", TODAY).share.unwrap() - 0.2).abs() < 0.001);
}

#[test]
fn a_number_as_a_milestone_closes_by_itself() {
    let more = fields! { "measure": "subscribers", "target": 100_000, "unit": "subscribers" };
    let mut home = Home::with(vec![goal("japan", more)]);
    home.save(milestones_from_text("1 000, 10,000, name and logo by Mar 2027", "japan", None, TODAY));
    home.save(vec![value(date(2026, 12, 1), 900.0), value(date(2026, 12, 20), 1_240.0)]);
    let goal = home.goal_on("japan", TODAY);
    let told: Vec<(&str, bool)> =
        goal.milestones.iter().map(|milestone| (milestone.title.as_str(), milestone.is_done)).collect();
    assert_eq!(told, [("1 000", true), ("10 000", false), ("Name and logo", false)]);
    assert_eq!(goal.milestones[0].done_on, Some(date(2026, 12, 20)));
    assert_eq!(goal.milestones[2].by, Some(date(2027, 3, 31)));
}

#[test]
fn a_far_number_shows_the_way_to_its_next_milestone() {
    let more = fields! { "measure": "subscribers", "target": 100_000, "unit": "subscribers" };
    let mut home = Home::with(vec![goal("japan", more), value(date(2026, 12, 20), 1_240.0)]);
    assert_eq!(home.goal_on("japan", TODAY).near_hill(), None);
    home.save(milestones_from_text("50 000, 10 000", "japan", None, TODAY));
    let goal = home.goal_on("japan", TODAY);
    let (near, share) = goal.near_hill().unwrap();
    assert_eq!((near.title.as_str(), (share * 1000.0).round()), ("10 000", 124.0));
    home.save(vec![value(date(2026, 12, 21), 40_000.0)]);
    assert_eq!(home.goal_on("japan", TODAY).near_hill(), None, "the mountain itself is no longer bare");
}

#[test]
fn a_finished_task_focus_a_milestone_and_more_money_are_moves() {
    let base = || {
        let mut home = Home::with(vec![goal("japan", fields! {}), list("trip")]);
        home.save(vec![tie(Tied::List("trip"), "japan"), task("ferry", fields! { "list": "trip" })]);
        home
    };
    let mut home = base();
    let today = home.goal("japan").today;
    let later = today.saturating_add(40.days());
    assert!(home.goal_on("japan", later).last_move.is_none());
    home.save(vec![Change::set("entry", "ferry", fields! { "state": "done", "day": today })]);
    assert_eq!(home.goal_on("japan", later).last_move, Some(today));
    let mut home = base();
    home.save(vec![focus("one", today, fields! { "entry": "ferry" })]);
    let goal = home.goal_on("japan", later);
    assert_eq!((goal.last_move, goal.minutes_in_all), (Some(today), 60));
    let mut home = base();
    home.save(vec![milestone("licence", "open")]);
    assert_eq!(home.goal_on("japan", later).last_move, None);
    home.save(vec![finish_milestone(&home.goal_on("japan", later).milestones[0], true)]);
    assert_eq!(home.goal_on("japan", later).last_move, Some(today));
}

#[test]
fn less_money_and_edited_words_are_no_move() {
    let mut home = Home::with(savings("fund").to_vec());
    home.type_in("big goal Buy a house 60000 usd");
    let balance = |day: Date, amount: &str| {
        Change::create("balance", fields! { "account": "fund", "day": day, "amount": amount })
    };
    home.save(vec![balance(date(2026, 12, 10), "15000"), balance(date(2026, 12, 20), "9000")]);
    let goal = home.goal_on("buy-a-house", TODAY);
    assert_eq!(goal.last_move, Some(date(2026, 12, 10)));
    home.save(vec![Change::set(BIG_GOAL, "buy-a-house", fields! { "why": "A garden" })]);
    assert_eq!(home.goal_on("buy-a-house", TODAY).last_move, Some(date(2026, 12, 10)));
}

#[test]
fn a_still_goal_tells_the_day_of_its_last_move_and_no_blame() {
    let list_and_tie =
        vec![goal("japan", fields! {}), list("trip"), task("ferry", fields! { "list": "trip" })];
    let mut home = Home::with(list_and_tie);
    home.save(vec![tie(Tied::List("trip"), "japan")]);
    home.save(vec![focus("one", date(2026, 11, 24), fields! { "entry": "ferry" })]);
    let still = home.goal_on("japan", TODAY);
    assert!(still.is_still());
    assert_eq!(still.told_state(), "still since 24 Nov");
    home.save(vec![focus("two", TODAY, fields! { "entry": "ferry", "minutes": 5 })]);
    let moved = home.goal_on("japan", TODAY);
    assert_eq!((moved.is_still(), moved.told_state().as_str()), (false, "moved today"));
}

#[test]
fn milestones_have_no_pace() {
    let home = Home::with(vec![goal("japan", fields! {}), milestone("a", "done"), milestone("b", "open")]);
    let goal = home.goal_on("japan", TODAY);
    assert_eq!((goal.per_week, goal.reaches_on, goal.share), (None, None, Some(0.5)));
    assert_eq!(goal.number_told().unwrap(), "1 of 2 milestones");
}

#[test]
fn the_next_step_comes_from_active_projects_only() {
    let mut home = Home::with(vec![goal("japan", fields! {}), list("trip"), list("bike"), list("other")]);
    home.save(vec![tie(Tied::List("trip"), "japan"), tie(Tied::List("bike"), "japan")]);
    home.save(vec![stage("trip", "idea"), stage("bike", "active")]);
    home.save(vec![task("dream", fields! { "list": "trip" }), task("else", fields! { "list": "other" })]);
    assert_eq!(home.goal_on("japan", TODAY).next, Next::Missing);
    home.save(vec![task("service", fields! { "list": "bike" })]);
    let step = Next::Step { entry: "service".into(), list: Some("bike".into()) };
    assert_eq!(home.goal_on("japan", TODAY).next, step);
    let waits = fields! { "state": "waiting", "waiting_for": "the bank", "ask_on": date(2027, 1, 8) };
    home.save(vec![Change::set("project", "bike", waits)]);
    let asked = Next::Waits {
        list: "bike".into(),
        waiting_for: Some("the bank".into()),
        ask_on: Some(date(2027, 1, 8)),
    };
    assert_eq!(home.goal_on("japan", TODAY).next, asked);
}

#[test]
fn a_task_with_its_own_goal_leads_where_that_goal_leads() {
    let small = fields! {
        "title": "Weight", "measure": "weight", "start": 84, "target": 78, "begin": date(2026, 12, 1),
        "due": date(2027, 6, 1), "state": "active",
    };
    let mut home = Home::with(vec![goal("japan", fields! {}), goal("run", fields! {}), list("trip")]);
    home.save(vec![Change::set("goal", "weight", small)]);
    home.save(vec![tie(Tied::List("trip"), "japan"), tie(Tied::Goal("weight"), "run")]);
    home.save(vec![task("jog", fields! { "list": "trip", "goal": "weight" })]);
    let now = home.on(TODAY);
    assert_eq!(now.big_goals.of_task(now.tasks.find("jog").unwrap()).unwrap().reference, "run");
}

#[test]
fn a_project_leads_to_one_big_goal_on_two_devices() {
    let folder = tempfile::tempdir().unwrap();
    let mut desktop = Store::open(folder.path(), "desktop").unwrap();
    let mut laptop = Store::open(folder.path(), "laptop").unwrap();
    let first = vec![goal("japan", fields! {}), goal("run", fields! {}), list("trip")];
    desktop.commit(Author::Me, first).unwrap();
    desktop.commit(Author::Me, vec![tie(Tied::List("trip"), "japan")]).unwrap();
    laptop.commit(Author::Me, vec![tie(Tied::List("trip"), "run")]).unwrap();
    desktop.refresh().unwrap();
    assert_eq!(desktop.records(TIE).count(), 1);
    assert_eq!(Leads::of(&desktop).of_tied(Tied::List("trip")), Some("run"));
}

#[test]
fn a_step_for_a_goal_without_a_project_makes_and_ties_a_list_in_one_undo() {
    let mut home = Home::with(vec![goal("japan", fields! {})]);
    let now = home.on(TODAY);
    let (list, mut changes) = now.big_goals.all[0].place_for_a_step(&now).unwrap();
    changes.push(task("ferry", fields! { "list": list }));
    home.save(changes);
    let step = Next::Step { entry: "ferry".into(), list: Some("japan".into()) };
    assert_eq!(home.goal_on("japan", TODAY).next, step);
    home.store.undo(Author::Me).unwrap();
    let now = home.on(TODAY);
    assert!(now.tasks.lists.is_empty() && now.tasks.open.is_empty() && now.big_goals.leads.is_empty());
}

#[test]
fn a_dropped_list_takes_its_tie_along_and_undo_brings_both_back() {
    let mut home = Home::with(vec![goal("japan", fields! {}), list("trip")]);
    home.save(vec![tie(Tied::List("trip"), "japan")]);
    home.save(drop_list(&home.store, "trip"));
    assert_eq!(home.store.records(TIE).count(), 0);
    home.store.undo(Author::Me).unwrap();
    assert_eq!(home.goal_on("japan", TODAY).lists, ["trip"]);
}

#[test]
fn letting_a_goal_go_keeps_its_projects_and_tasks() {
    let mut home = Home::with(vec![goal("japan", fields! {}), list("trip"), milestone("a", "done")]);
    home.save(vec![tie(Tied::List("trip"), "japan"), task("ferry", fields! { "list": "trip" })]);
    home.save(vec![put_in_state(&home.goal_on("japan", TODAY), State::Dropped, TODAY)]);
    let now = home.on(TODAY);
    assert!(now.big_goals.all.is_empty() && now.big_goals.leads.is_empty());
    assert_eq!((now.tasks.lists.len(), now.tasks.open.len()), (1, 1));
    let undone = home.store.undo(Author::Me).unwrap().unwrap();
    assert_eq!((undone.kind.as_str(), undone.text.as_str()), (BIG_GOAL, "japan"));
    let back = home.goal_on("japan", TODAY);
    assert_eq!((back.lists.len(), back.milestones.len()), (1, 1));
}

#[test]
fn a_goal_that_waits_comes_back_with_the_next_quarter() {
    assert_eq!(first_day_of_the_next_quarter(TODAY), date(2027, 1, 1));
    assert_eq!(first_day_of_the_next_quarter(date(2027, 1, 1)), date(2027, 4, 1));
    let mut home = Home::with(vec![goal("japan", fields! {})]);
    let day = date(2027, 2, 3);
    home.save(vec![put_in_state(&home.goal_on("japan", day), State::Waiting, day)]);
    assert_eq!(home.goal_on("japan", day).told_state(), "waits until April");
    home.save(vec![put_in_state(&home.goal_on("japan", day), State::Active, day)]);
    assert_eq!(home.goal_on("japan", day).ask_on, None);
}

#[test]
fn a_reached_goal_tells_its_days_hours_and_steps() {
    let mut home = Home::with(vec![goal("japan", fields! {}), list("trip")]);
    home.save(vec![tie(Tied::List("trip"), "japan")]);
    let done = fields! { "list": "trip", "state": "done", "day": date(2026, 12, 1) };
    home.save(vec![task("ferry", done), focus("one", date(2026, 12, 1), fields! { "entry": "ferry" })]);
    home.save(vec![put_in_state(&home.goal_on("japan", TODAY), State::Reached, TODAY)]);
    let now = home.on(date(2030, 1, 1));
    let goal = now.big_goals.reached()[0].clone();
    assert_eq!((goal.steps_done, goal.minutes_in_all, goal.share), (1, 60, Some(1.0)));
    assert_eq!(goal.days_it_took(), days_between(goal.begin, goal.since.unwrap()));
    assert!(now.big_goals.ahead().is_empty());
}

#[test]
fn the_sign_comes_from_sure_words_then_money_then_weak_words_and_else_a_flag() {
    for (title, is_counted_in_money, sign) in [
        ("Speak Spanish freely", false, "speech"),
        ("Be calm", false, "flag"),
        ("Brunch every month", false, "flag"),
        ("Стать пилотом", false, "plane"),
        ("Купить дом", true, "house"),
        ("Проехать всю Японию на мотоцикле", false, "motorcycle"),
        ("Проехать всю Японию", false, "globe"),
        ("Проехать 5000 км на велосипеде", false, "bicycle"),
        ("Проехать всю Японию на машине", false, "globe"),
        ("Ride across all Japan", false, "globe"),
        ("Ride a motorcycle to Iceland", false, "motorcycle"),
        ("Bike across France", false, "bicycle"),
        ("Get ready for winter", false, "flag"),
        ("Read 50 books", false, "book"),
        ("Be already free", false, "flag"),
        ("Buy a house 60000 usd", true, "house"),
        ("Save 100 000 USD", true, "bag"),
        ("Emergency fund 10000 usd", true, "bag"),
        ("Купить дом", false, "house"),
        ("Домашние дела", false, "flag"),
        ("Накопить миллион", false, "bag"),
        ("Накопить на квартиру", false, "bag"),
        ("Заработать на квартиру", false, "house"),
        ("100000 подписчиков на ютюб", false, "play"),
        ("100 000 on YouTube", false, "play"),
        ("Прочистить канализацию", false, "flag"),
        ("Move to Singapore", false, "house"),
        ("Stay single", false, "flag"),
        ("Visit every planet museum", false, "flag"),
        ("Plan the year", false, "flag"),
        ("Run my own business", false, "briefcase"),
        ("Run 10 km", false, "race"),
        ("Run a half marathon", false, "race"),
        ("Переехать в деревню", false, "house"),
        ("Посадить сад", false, "tree"),
        ("Машинное обучение", false, "flag"),
        ("Романтический ужин", false, "flag"),
        ("Написать роман", false, "book"),
        ("Write an app", false, "rocket"),
        ("Запустить свой продукт", false, "rocket"),
        ("Открыть кафе", false, "shop"),
        ("Выучить испанский", false, "speech"),
        ("Speak Spanish freely", false, "speech"),
        ("Золотая осень", false, "flag"),
        ("Golden years", false, "flag"),
        ("Стать чемпионом", false, "trophy"),
        ("Window cleaning", false, "flag"),
        ("Carry on", false, "flag"),
        ("Care for parents", false, "family"),
        ("Бросить курить", false, "heart"),
        ("Поднять 100 кг", false, "dumbbell"),
        ("Персональная фотовыставка", false, "flag"),
        ("Выставка моих фото", false, "camera"),
        ("Keyboard skills", false, "flag"),
        ("Мирный договор", false, "flag"),
        ("Весной на море", false, "sail"),
        ("Own shop in town", false, "shop"),
    ] {
        assert_eq!(sign_for(title, is_counted_in_money), sign, "{title}");
    }
}

#[test]
fn a_new_goal_gets_a_shape_and_a_colour_no_goal_in_front_has() {
    let mut home = Home::new();
    for title in ["One", "Two", "Three", "Four", "Five", "Six"] {
        home.type_in(&format!("big goal {title}"));
    }
    let now = home.on(TODAY);
    let looks: BTreeSet<(String, usize)> =
        now.big_goals.all.iter().map(|goal| (goal.shape.clone(), goal.hue)).collect();
    let shapes: BTreeSet<&str> = looks.iter().map(|(shape, _)| shape.as_str()).collect();
    assert_eq!((looks.len(), shapes.len()), (6, 6));
}

#[test]
fn a_goal_keeps_its_look_when_others_come_and_go() {
    let mut home = Home::with(vec![goal("japan", fields! {}), goal("run", fields! {})]);
    let look = |goal: BigGoal| (goal.shape, goal.hue, goal.sign);
    let before = look(home.goal_on("run", TODAY));
    home.save(vec![put_in_state(&home.goal_on("japan", TODAY), State::Dropped, TODAY)]);
    home.type_in("big goal Another one");
    assert_eq!(look(home.goal_on("run", TODAY)), before);
}

#[test]
fn a_big_goal_with_an_unclear_measure_is_refused() {
    let home = Home::with(vec![list("trip")]);
    for wrong in [
        goal("a", fields! { "measure": "km" }),
        goal("a", fields! { "target": 10 }),
        goal("a", fields! { "accounts": ["fund"], "target": 10 }),
        goal("a", fields! { "by": date(2025, 1, 1) }),
        goal("a", fields! { "sign": "balloon" }),
        Change::create(TIE, fields! { "big_goal": "a", "list": "trip" }),
    ] {
        assert!(home.store.validate(std::slice::from_ref(&wrong)).is_err(), "{wrong:?}");
    }
}

#[test]
fn old_kinds_have_no_new_field_for_big_goals() {
    for kind in ["entry", "list", "project", "goal", "habit", "focus", "review", "attachment"] {
        for name in ["big_goal", "tie", "link", "links", "url"] {
            assert!(!crate::schema::has_field(kind, name), "{kind}.{name}");
        }
    }
}

#[test]
fn hours_in_a_project_that_leads_to_a_big_goal_count_as_goal_time() {
    let mut home = Home::with(vec![goal("japan", fields! {}), list("trip"), list("other")]);
    home.save(vec![task("ferry", fields! { "list": "trip" }), task("else", fields! { "list": "other" })]);
    let one = focus("one", TODAY, fields! { "entry": "ferry" });
    home.save(vec![one, focus("two", TODAY, fields! { "entry": "else", "minutes": 30 })]);
    let effort = |home: &Home| home.on(TODAY).review_of(crate::review::monday_of(TODAY)).effort;
    let without = effort(&home);
    assert_eq!((without.total_on_goals(), without.total_rest()), (0, 90));
    assert!(!serde_json::to_string(&without).unwrap().contains("by_big_goal"));
    home.save(vec![tie(Tied::List("trip"), "japan")]);
    let with = effort(&home);
    assert_eq!((with.total_on_goals(), with.total_rest()), (60, 30));
    assert_eq!(with.by_big_goal, [("japan".to_owned(), 60)]);
}

#[test]
fn a_search_finds_a_big_goal_its_milestones_and_its_links() {
    let mut home =
        Home::with(vec![goal("japan", fields! { "why": "Since school" }), milestone("Sapporo", "open")]);
    let link = crate::link::add(&home.store, Owner::BigGoal("japan"), "https://ferry.example/book").unwrap();
    home.save(link);
    let now = home.on(TODAY);
    let index = crate::find::Index::of(&home.store, &now);
    for (typed, sort) in
        [("japan", "big goal"), ("school", "big goal"), ("sapporo", "milestone"), ("ferry", "big goal")]
    {
        let (_, matches) = index.find(typed, 5);
        assert!(matches.best.iter().any(|(_, thing)| thing.sort == sort), "{typed}");
    }
}

fn refused(home: &Home, line: &str) -> String {
    let known = home.on(TODAY).known;
    assert!(parse(line, TODAY, &known).is_none(), "{line}");
    refusal(line, TODAY, &known).unwrap()
}

#[test]
fn must_2_two_goals_in_km_have_two_numbers_and_a_line_for_both_is_asked_about() {
    let mut home = Home::new();
    home.type_in("big goal Run 1000 km by 2030");
    home.type_in("km 100");
    home.type_in("big goal Ride 5000 km by 2031");
    let current = |home: &Home, name: &str| home.goal_on(name, TODAY).current;
    assert_eq!((current(&home, "run-1000-km"), current(&home, "ride-5000-km")), (Some(100.0), Some(0.0)));
    let told = refused(&home, "km 700");
    assert!(told.contains("Ride 5000 km, Run 1000 km") && told.contains("ride-km 700 or km 700"), "{told}");
    home.type_in("ride-km 700");
    assert_eq!((current(&home, "run-1000-km"), current(&home, "ride-5000-km")), (Some(100.0), Some(700.0)));
    let goal = home.goal_on("run-1000-km", TODAY);
    home.save(vec![put_in_state(&goal, State::Reached, TODAY)]);
    home.type_in("km 900");
    assert_eq!((current(&home, "run-1000-km"), current(&home, "ride-5000-km")), (Some(100.0), Some(900.0)));
}

#[test]
fn must_2_two_goals_added_in_one_command_have_two_numbers() {
    let home = Home::new();
    let lines = ["big goal Run 1000 km by 2030", "big goal Ride 5000 km by 2031"];
    let read = crate::capture::parse_lines(lines, TODAY, home.on(TODAY).known);
    let names: Vec<Value> = read
        .captures
        .iter()
        .filter_map(|capture| match &capture.changes[0] {
            Change::Set { fields, .. } => fields.get("measure").cloned(),
            Change::Drop { .. } => None,
        })
        .collect();
    assert_eq!(names, ["km", "ride-km"]);
}

#[test]
fn must_2_a_measure_that_was_there_is_never_taken_over() {
    let mut home = Home::new();
    let pages = fields! { "name": "pages", "day": date(2026, 12, 1), "value": 40 };
    home.save(vec![Change::create("measure", pages)]);
    for (line, name, measure) in [
        ("big goal Read 5000 pages", "read-5000-pages", "read-pages"),
        ("big goal Walk 1000000 steps", "walk-1000000-steps", "walk-steps"),
        ("big goal Lift 200 kg", "lift-200-kg", "kg"),
        ("big goal Do 100 focus", "do-100-focus", "do-focus"),
        ("big goal Pages 900 pages", "pages-900-pages", "pages-pages"),
    ] {
        home.type_in(line);
        let goal = home.goal_on(name, TODAY);
        assert_eq!((goal.measure.as_deref(), goal.current), (Some(measure), Some(0.0)), "{line}");
    }
    home.type_in("pages 50");
    assert_eq!(home.goal_on("read-5000-pages", TODAY).current, Some(0.0));
}

#[test]
fn must_2_the_number_of_a_goal_let_go_is_not_taken_by_a_new_one() {
    let mut home = Home::new();
    home.type_in("big goal Run 1000 km");
    let goal = home.goal_on("run-1000-km", TODAY);
    home.save(vec![put_in_state(&goal, State::Dropped, TODAY)]);
    home.type_in("big goal Ride 5000 km");
    home.type_in("km 700");
    assert_eq!(home.goal_on("ride-5000-km", TODAY).current, Some(700.0));
    let let_go = home.on(TODAY).big_goals.let_go;
    assert_eq!(let_go.iter().map(|goal| goal.title.as_str()).collect::<Vec<_>>(), ["Run 1000 km"]);
    home.save(vec![take_up_again(&let_go[0])]);
    assert_eq!(home.goal_on("run-1000-km", TODAY).current, Some(0.0));
}

#[test]
fn must_3_a_title_gives_a_number_only_when_it_is_sure() {
    let read = |typed: &str| Plan::read(typed, TODAY);
    let aim = |typed: &str| read(typed).aim.map(|aim| (aim.amount, aim.unit));
    for (typed, amount, unit) in [
        ("100 000 subscribers on YouTube", 100_000.0, "subscribers"),
        ("Save 60 000 USD", 60_000.0, "USD"),
        ("Save 60000 dollars", 60_000.0, "USD"),
        ("Climb 7 summits", 7.0, "summits"),
        ("Run 1 500 km by 2029", 1500.0, "km"),
    ] {
        assert_eq!(aim(typed), Some((amount, unit.to_owned())), "{typed}");
    }
    for typed in [
        "Buy a 3 room flat",
        "3 room flat in Kyiv",
        "Launch version 2 of the app",
        "Be number 1 in sales",
        "Speak Spanish in 6 months",
        "Move to Berlin 2028 spring",
        "Buy a flat with 3 rooms",
        "Drive Route 66",
        "Write 1984 again and again",
        "Save 9999999999999999 USD",
    ] {
        assert_eq!(aim(typed), None, "{typed}");
        assert_eq!(read(typed).title, typed);
    }
    assert_eq!(read("Save 60 000 USD").title, "Save 60 000 USD");
}

#[test]
fn must_3_done_when_decides_and_the_title_only_offers() {
    let mut plan = Plan::read("Buy a house 60 000 usd", TODAY);
    plan.finish_line("");
    assert_eq!((plan.title.as_str(), plan.told_aim().as_deref()), ("Buy a house", Some("60 000 USD")));
    plan.finish_line("The keys of a 3 room flat are in my hand");
    assert_eq!((plan.title.as_str(), plan.aim.clone()), ("Buy a house 60 000 usd", None));
    plan.finish_line("I have 70 000 usd on the account");
    assert_eq!(plan.told_aim().as_deref(), Some("70 000 USD"));
    plan.finish_line("no number");
    assert_eq!((plan.aim, plan.done_when), (None, None));
}

#[test]
fn a_day_that_is_not_understood_is_told() {
    let home = Home::new();
    for (typed, told) in [
        ("sumer 2029", "The day \"sumer 2029\" is not clear"),
        ("2020", "\"2020\" is over already"),
        ("2190", "\"2190\" is too far away"),
    ] {
        assert!(unclear_day(typed, TODAY).unwrap().starts_with(told), "{typed}");
    }
    assert_eq!(unclear_day("", TODAY), None);
    let capture = parse("big goal Buy a house by sumer 2029", TODAY, &home.on(TODAY).known).unwrap();
    assert!(capture.notes[0].contains("sumer 2029"), "{:?}", capture.notes);
    for fine in ["big goal Stand by me", "big goal Be led by 2 friends", "big goal Buy a house by 2029"] {
        assert!(parse(fine, TODAY, &home.on(TODAY).known).unwrap().notes.is_empty(), "{fine}");
    }
}

#[test]
fn milestones_that_are_round_numbers_stay_apart() {
    let titles = |typed: &str| {
        let changes = milestones_from_text(typed, "japan", None, TODAY);
        let title = |change: &Change| match change {
            Change::Set { fields, .. } => fields["title"].as_str().unwrap().to_owned(),
            Change::Drop { .. } => String::new(),
        };
        changes.iter().map(title).collect::<Vec<_>>()
    };
    assert_eq!(titles("10, 100, 500"), ["10", "100", "500"]);
    assert_eq!(titles("10,000, 25,000"), ["10 000", "25 000"]);
}

#[test]
fn an_account_that_cannot_be_counted_is_named_and_the_others_still_count() {
    let mut home = Home::with(savings("mono").into());
    let house = fields! { "target": 60_000, "unit": "USD", "accounts": ["mono", "euros"] };
    let unknown = home.store.commit(Author::Me, vec![goal("house", house.clone())]).unwrap_err().to_string();
    assert!(unknown.contains("there is no account \"euros\""), "{unknown}");
    let euros =
        fields! { "name": "euros", "title": "Euros", "type": "savings", "currency": "EUR", "state": "open" };
    let balance = fields! { "account": "euros", "day": date(2026, 12, 1), "amount": "1000" };
    home.save(vec![
        Change::create("account", euros),
        Change::create("balance", balance),
        goal("house", house),
    ]);
    let house = home.goal_on("house", TODAY);
    assert_eq!(house.current, Some(14_000.0));
    assert_eq!(
        house.not_counted.as_deref(),
        Some("Euros is not counted: type the rate, like rate eur 1.08 usd")
    );
    home.type_in("rate eur 1.5 usd");
    let house = home.goal_on("house", TODAY);
    assert_eq!((house.current, house.not_counted), (Some(15_500.0), None));
}

#[test]
fn a_new_goal_with_an_old_name_begins_anew() {
    let mut home = Home::new();
    home.type_in("big goal Run 1000 km");
    home.save(vec![Change::drop(BIG_GOAL, "run-1000-km")]);
    home.type_in("big goal Run 1000 km");
    let all = home.on(TODAY).big_goals.all;
    assert_eq!(all.iter().map(|goal| goal.reference.as_str()).collect::<Vec<_>>(), ["run-1000-km-2"]);
}

#[test]
fn a_number_that_is_too_big_is_refused_and_an_equal_start_gives_a_share() {
    let mut home = Home::new();
    let huge = fields! { "target": 1e300, "measure": "stars" };
    assert!(home.store.commit(Author::Me, vec![goal("stars", huge)]).is_err());
    assert_eq!((share_between(5.0, 7.0, 7.0), share_between(7.0, 7.0, 7.0)), (0.0, 1.0));
}

#[test]
fn a_step_is_always_a_task() {
    let home = Home::with(savings("mono").into());
    let step = crate::capture::Target { is_a_step: true, ..Default::default() };
    for typed in [
        "book a hotel @fri",
        "find out what 3 rooms cost",
        "coffee 4 usd",
        "km 5",
        "weight 80 kg",
        "goal Speak Spanish",
        "habit Read 20 min",
        "decision: one page first",
        "project Studio",
        "list Work",
        "8:00 call Anna",
        "since Monday",
        "big goal Buy a house",
        "balance mono 12000 usd",
        "born 1990-05-31",
    ] {
        let known = home.on(TODAY).known;
        let capture = crate::capture::parse_into(typed, &step, TODAY, &known).expect(typed);
        assert_eq!((capture.kind, capture.changes.len()), (CaptureKind::Task, 1), "{typed}");
        let Change::Set { kind, fields, .. } = &capture.changes[0] else { panic!("{typed}") };
        assert_eq!((kind.as_str(), &fields["type"]), ("entry", &Value::from("task")), "{typed}");
        home.store.validate(&capture.changes).expect(typed);
    }
}

#[test]
fn req_sign_001_a_sign_of_a_newer_life_stays_and_only_a_change_of_the_sign_is_refused() {
    let sign = |sign: &str| Change::set(BIG_GOAL, "house", fields! { "sign": sign });
    let mut home = Home::new();
    home.type_in("big goal House by 2030");
    let folder = home._folder.path().to_owned();
    let log = std::fs::read_dir(folder.join("events/desktop"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| path.extension().is_some_and(|extension| extension == "jsonl"))
        .unwrap();
    let written = std::fs::read_to_string(&log).unwrap();
    std::fs::write(&log, written.replace("\"sign\":\"house\"", "\"sign\":\"hot-air-balloon\"")).unwrap();
    home.store = Store::open(&folder, "desktop").unwrap();
    let kept = |home: &Home| home.store.record(BIG_GOAL, "house").unwrap().fields["sign"].clone();
    assert_eq!((home.goal("house").sign.as_str(), kept(&home)), ("house", "hot-air-balloon".into()));

    home.save(vec![Change::set(BIG_GOAL, "house", fields! { "why": "A door of my own" })]);
    assert_eq!(kept(&home), "hot-air-balloon");
    let refused = home.store.commit(Author::Me, vec![sign("balloon")]).unwrap_err().to_string();
    assert!(refused.contains("big_goal.sign must be one of flag, motorcycle"), "{refused}");
    home.save(vec![sign("key")]);
    assert_eq!(home.goal("house").sign, "key");
}

#[test]
fn req_sign_002_a_goal_in_a_currency_gets_the_bag_and_a_chosen_sign_wins() {
    let sign = |text: &str| Plan::read(text, TODAY).sign().to_owned();
    assert_eq!(sign("Emergency fund 10000 usd"), "bag");
    assert_eq!(sign("Buy a house 60000 usd"), "house");
    assert_eq!(sign("Reach 5000 readers"), "flag");
    let mut chosen = Plan::read("Buy a house", TODAY);
    chosen.chosen_sign = Some("crown".to_owned());
    let Some(Change::Set { fields, .. }) = chosen.change(&Home::new().on(TODAY).known, TODAY) else {
        panic!("a goal with a name is made");
    };
    assert_eq!(fields["sign"], "crown");
}

#[test]
fn req_birth_001_a_goal_its_list_its_tie_and_the_first_step_are_one_change() {
    let make = |home: &mut Home, title: &str, tied: Option<Tied<'_>>| {
        let now = home.on(TODAY);
        let step = parse("Write to three owners", TODAY, &now.known).unwrap().changes;
        let plan = Plan::read(title, TODAY);
        home.save(plan.changes(&now, tied, step).unwrap());
    };
    let mut home = Home::new();
    make(&mut home, "Open a bakery", None);
    let goal = home.goal("open-a-bakery");
    assert_eq!(goal.lists, ["open-a-bakery"]);
    assert!(matches!(goal.next, Next::Step { .. }), "{:?}", goal.next);
    home.store.undo(Author::Me).unwrap();
    let after = home.on(TODAY);
    assert!(after.big_goals.ahead().is_empty() && after.tasks.lists.is_empty());

    home.type_in("project Rent");
    make(&mut home, "Open a shop", Some(Tied::List("rent")));
    assert_eq!(home.goal("open-a-shop").lists, ["rent"]);
    assert_eq!(home.on(TODAY).tasks.lists.len(), 1);
}

fn draft(answers: &[(Question, &str)]) -> Draft {
    let mut draft = Draft::default();
    answers.iter().for_each(|(question, text)| draft.answer(*question, text));
    draft
}

#[test]
fn req_birth_030_a_first_step_always_leads_to_its_goal() {
    for (typed, text) in [
        ("#errands", "#errands"),
        ("Buy glue ~errands", "Buy glue ~errands"),
        ("Buy glue ~home/kitchen", "Buy glue ~home/kitchen"),
        ("Run a lap #run", "Run a lap #run"),
        ("Buy glue #errands", "Buy glue"),
        ("Call Anna @fri", "Call Anna"),
        ("~", "~"),
    ] {
        let mut home = Home::new();
        home.save(vec![goal("sea", fields! {})]);
        let run = fields! {
            "title": "Run", "measure": "km", "start": 0, "target": 10, "begin": TODAY,
            "due": TODAY.saturating_add(200.days()), "state": "active",
        };
        home.save(vec![Change::set("goal", "run", run), tie(Tied::Goal("run"), "sea")]);
        home.type_in("task to sort ~errands");
        let changes =
            draft(&[(Question::What, "Boat"), (Question::FirstStep, typed)]).changes(&home.on(TODAY));
        home.save(changes.expect(typed));
        let now = home.on(TODAY);
        let step = now.tasks.open.iter().find(|task| task.text == text).expect(typed);
        assert_eq!(now.big_goals.leads.of_task(step), Some("boat"), "{typed}");
    }
}

#[test]
fn req_birth_031_a_step_without_words_is_told_and_never_dropped() {
    let now = Home::new().on(TODAY);
    let unclear = draft(&[(Question::What, "Boat"), (Question::FirstStep, "@fri")]);
    assert!(unclear.unclear_step(&now.known, TODAY).is_some());
    assert_eq!(unclear.changes(&now), None);
    let empty = draft(&[(Question::What, "Boat")]);
    assert_eq!(empty.unclear_step(&now.known, TODAY), None);
    assert!(empty.changes(&now).is_some());
}

#[test]
fn req_birth_032_not_sure_takes_away_the_day_of_the_name() {
    let now = Home::new().on(TODAY);
    let unsure = draft(&[(Question::What, "Ride Japan by 2030"), (Question::ByWhen, NO_DAY)]);
    assert_eq!((unsure.plan(&now.known, TODAY).by, unsure.unclear_day(TODAY)), (None, None));
    let silent = draft(&[(Question::What, "Ride Japan by 2030")]);
    assert!(silent.plan(&now.known, TODAY).by.is_some());
}

#[test]
fn req_birth_033_a_new_goal_never_takes_a_project_of_another_goal() {
    let mut home = Home::with(vec![goal("sea", fields! {})]);
    home.type_in("project Boat");
    home.save(vec![tie(Tied::List("boat"), "sea")]);
    for reference in ["boat", "boat-2"] {
        let new = draft(&[(Question::What, "Boat"), (Question::FirstStep, "Paint it")]);
        let changes = new.changes(&home.on(TODAY)).unwrap();
        home.save(changes);
        assert!(matches!(home.goal(reference).next, Next::Step { .. }), "{reference}");
    }
    assert_eq!(home.goal("sea").lists, ["boat"]);
    let titles: Vec<String> = home.on(TODAY).tasks.lists.iter().map(|list| list.title.clone()).collect();
    assert_eq!(titles.len(), 3, "{titles:?}");
}
