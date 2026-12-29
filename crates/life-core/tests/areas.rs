use jiff::ToSpan;
use jiff::civil::{Date, date};
use life_core::capture;
use life_core::ledger::hledger_journal;
use life_core::money::{Book, Money, River, TransactionType};
use life_core::need::NeedType;
use life_core::review::CountedIn;
use life_core::{Author, Change, Snapshot, Store, demo, fields};
use rust_decimal::Decimal;
use std::collections::BTreeMap;
use std::io::Write;
use std::process::{Command, Stdio};
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 27);

struct Life {
    store: Store,
    _folder: TempDir,
}

impl Life {
    fn empty() -> Self {
        let folder = TempDir::new().unwrap();
        Self { store: Store::open(folder.path(), "desktop").unwrap(), _folder: folder }
    }

    fn demo() -> Self {
        let mut life = Self::empty();
        demo::fill(&mut life.store, TODAY).unwrap();
        life
    }

    fn on(&self, day: Date) -> Snapshot {
        Snapshot::of(&self.store, day, day)
    }

    fn now(&self) -> Snapshot {
        self.on(TODAY)
    }

    fn add_on(&mut self, day: Date, lines: &[&str]) {
        for line in lines {
            let known = self.on(day).known;
            let capture = capture::parse(line, day, &known).unwrap();
            self.store.commit(Author::Me, capture.changes).unwrap();
        }
    }

    fn add(&mut self, lines: &[&str]) {
        self.add_on(TODAY, lines);
    }

    fn balance(&self, name: &str) -> Decimal {
        self.now().money.accounts.into_iter().find(|account| account.name == name).unwrap().balance
    }

    fn needs(&self, day: Date) -> Vec<NeedType> {
        self.on(day).needs.into_iter().map(|need| need.need_type).collect()
    }
}

fn amount(text: &str) -> Decimal {
    text.parse().unwrap()
}

#[test]
fn the_demo_data_is_valid_and_fills_every_area() {
    let life = Life::demo();
    assert!(life.store.issues().is_empty());
    let snapshot = life.now();
    assert_eq!(snapshot.money.accounts.len(), 6);
    assert!(snapshot.money.without_rate.is_empty() && snapshot.money.history.len() > 170);
    assert!(snapshot.health.weight.is_some() && snapshot.health.body_fat.is_some());
    assert_eq!(snapshot.today.goals.len(), 3);
    assert!(snapshot.review.is_due && !snapshot.review.earlier.is_empty());
    assert!(snapshot.needs.iter().any(|need| need.need_type == NeedType::Bill));
}

#[test]
fn an_account_follows_transactions_after_it_was_counted() {
    let mut life = Life::empty();
    life.add(&["balance bank 1000 usd", "Lunch 20 usd", "+500 usd Invoice", "balance savings 100 usd"]);
    life.add(&["transfer 200 usd @bank @savings"]);
    assert_eq!((life.balance("bank"), life.balance("savings")), (amount("1280"), amount("300")));
    assert_eq!(life.now().money.net_worth, amount("1580"));
}

#[test]
fn counting_again_shows_what_was_not_written_down() {
    let mut life = Life::empty();
    life.add_on(TODAY.saturating_sub(10.days()), &["balance bank 1000 usd", "Lunch 20 usd"]);
    life.add(&["balance bank 900 usd"]);
    let money = life.now().money;
    assert_eq!((life.balance("bank"), money.untracked), (amount("900"), amount("80")));
}

#[test]
fn an_account_added_later_does_not_look_like_earned_money() {
    let mut life = Life::empty();
    life.add_on(TODAY.saturating_sub(60.days()), &["balance bank 1000 usd"]);
    life.add(&["balance savings 5000 usd"]);
    let money = life.now().money;
    assert_eq!((money.net_worth, money.month_change), (amount("6000"), Decimal::ZERO));
    assert!(money.history.iter().all(|(_, value)| *value == 6000.0));
}

#[test]
fn a_debt_lowers_net_worth_and_paying_it_changes_nothing() {
    let mut life = Life::empty();
    life.add(&["balance bank 1000 usd", "balance loan 400 usd"]);
    assert_eq!(life.now().money.net_worth, amount("600"));
    life.add(&["transfer 100 @bank @loan"]);
    assert_eq!((life.balance("loan"), life.now().money.net_worth), (amount("-300"), amount("600")));
}

#[test]
fn other_currencies_need_a_rate_and_say_so() {
    let mut life = Life::empty();
    life.add(&["balance bank 1000 usd", "balance mono 41000 uah"]);
    assert_eq!(life.now().money.without_rate, ["UAH"]);
    assert_eq!(life.now().money.net_worth, amount("1000"));
    life.add(&["rate usd 41 uah"]);
    let money = life.now().money;
    assert!(money.without_rate.is_empty());
    assert_eq!(money.net_worth.round_dp(6), amount("2000"));
}

#[test]
fn budgets_show_what_is_left_for_each_day() {
    let mut life = Life::empty();
    life.add(&["budget food 300 usd", "Groceries 250 usd #food", "Cinema 12 usd"]);
    let money = life.now().money;
    assert_eq!(money.budget_left_per_day, Some(amount("10")));
    assert_eq!(money.categories.iter().map(|c| c.category.as_str()).collect::<Vec<_>>(), ["food", "other"]);
    life.add(&["Groceries 60 usd"]);
    assert_eq!(life.now().money.budget_left_per_day, Some(Decimal::ZERO));
    assert!(life.needs(TODAY).contains(&NeedType::Budget));
}

#[test]
#[ignore = "needs hledger on the computer"]
fn hledger_reads_the_export_and_finds_the_same_balances() {
    let life = Life::demo();
    let book = Book::of(&life.store);
    let mut hledger = Command::new("hledger")
        .args(["-f-", "balance", "--flat", "--no-total", "-N", "-O", "csv", "type:al"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    hledger.stdin.take().unwrap().write_all(hledger_journal(&book).as_bytes()).unwrap();
    let output = hledger.wait_with_output().unwrap();
    assert!(output.status.success());
    let theirs: BTreeMap<String, Decimal> = String::from_utf8(output.stdout)
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| {
            let (account, balance) = line.trim_matches('"').split_once("\",\"").unwrap();
            let name = account.rsplit(':').next().unwrap().to_owned();
            (name, amount(balance.split(' ').next().unwrap()))
        })
        .collect();
    let ours: BTreeMap<String, Decimal> =
        book.accounts.iter().map(|account| (account.name.clone(), account.balance_on(TODAY))).collect();
    assert_eq!(theirs, ours);
}

#[test]
fn a_goal_can_follow_an_account_without_extra_typing() {
    let mut life = Life::empty();
    life.add(&["balance savings 4000 usd", "goal savings 12000 @2027-06-01", "balance savings 6000"]);
    let goal = life.now().today.goals.remove(0);
    assert!(goal.follows_money);
    assert_eq!((goal.current, goal.progress, goal.unit.as_str()), (6000.0, 0.25, "USD"));
}

#[test]
fn body_fat_is_calculated_from_tape_measures_or_says_what_is_missing() {
    let mut life = Life::empty();
    life.add(&["waist 90"]);
    assert_eq!(life.now().health.body_fat_needs, ["sex male or sex female", "height 180", "neck 38"]);
    life.add(&["sex male", "height 180", "neck 38"]);
    let health = life.now().health;
    assert_eq!((health.body_fat.unwrap().value, health.body_fat_is_calculated), (19.8, true));
    life.add(&["bodyfat 17.5"]);
    let health = life.now().health;
    assert_eq!((health.body_fat.unwrap().value, health.body_fat_is_calculated), (17.5, false));
}

#[test]
fn tape_is_due_after_two_weeks_and_weighing_after_one() {
    let mut life = Life::empty();
    assert!(life.needs(TODAY).is_empty());
    life.add(&["weight 82", "waist 90"]);
    assert!(life.needs(TODAY.saturating_add(6.days())).is_empty());
    assert_eq!(life.needs(TODAY.saturating_add(7.days())), [NeedType::Weigh]);
    assert_eq!(life.needs(TODAY.saturating_add(14.days())), [NeedType::Tape, NeedType::Weigh]);
}

#[test]
fn the_waist_alone_does_not_silence_the_tape_while_other_places_are_older() {
    let mut life = Life::empty();
    let day = |after: i64| TODAY.saturating_add(after.days());
    life.add(&["waist 90", "neck 38", "chest 102"]);
    life.add_on(day(14), &["waist 89"]);
    let need = life.on(day(14)).needs.remove(0);
    assert_eq!(
        (need.need_type, need.text.as_str()),
        (NeedType::Tape, "Measure neck and chest, last 14 days ago")
    );
    life.add_on(day(14), &["neck 38", "chest 101"]);
    assert!(life.needs(day(15)).is_empty());
    assert_eq!(life.on(day(15)).health.tape_due, Some(day(28)));
}

#[test]
fn a_place_that_was_left_out_of_three_rounds_is_not_asked_for_again() {
    let mut life = Life::empty();
    let day = |after: i64| TODAY.saturating_add(after.days());
    life.add(&["waist 90", "thigh 58"]);
    for after in [14, 28] {
        life.add_on(day(after), &["waist 89"]);
        assert_eq!(life.needs(day(after)), [NeedType::Tape], "{after}");
    }
    life.add_on(day(42), &["waist 88"]);
    assert!(life.needs(day(42)).is_empty());
    assert_eq!(life.on(day(42)).health.tape_due, Some(day(56)));
}

#[test]
fn bills_warn_three_days_ahead() {
    let mut life = Life::empty();
    life.add(&["bill Rent 800 usd @2027-01-10"]);
    assert!(life.needs(date(2027, 1, 6)).is_empty());
    assert_eq!(life.needs(date(2027, 1, 7)), [NeedType::Bill]);
    let need = life.on(date(2027, 1, 12)).needs.remove(0);
    assert_eq!(need.text, "Rent was due 2 days ago, 800 USD");
}

#[test]
fn the_review_covers_the_week_and_is_due_until_it_is_written() {
    let mut life = Life::empty();
    let wednesday = date(2026, 12, 23);
    life.add_on(wednesday, &["Write", "Lunch 20 usd", "+500 usd Invoice"]);
    let review = life.now().review;
    assert_eq!((review.week, review.tasks_done_and_total()), (date(2026, 12, 21), (0, 1)));
    assert_eq!((review.spent, review.income, review.is_due), (amount("20"), amount("500"), true));
    let note = fields! { "week": review.week, "focus": "Sleep" };
    life.store.commit(Author::Me, vec![Change::create("review", note)]).unwrap();
    assert!(!life.now().review.is_due);
    assert_eq!(life.on(date(2027, 1, 1)).review.earlier.len(), 1);
}

#[test]
fn a_plan_for_a_month_waits_until_the_month_comes() {
    let mut life = Life::empty();
    life.add(&["Renew the passport @2027-03"]);
    let now = life.now();
    assert_eq!((now.journal.later.len(), now.today.leftovers.len()), (1, 0));
    let march = life.on(date(2027, 3, 1));
    assert_eq!((march.journal.later.len(), march.today.leftovers.len()), (0, 1));
}

fn goal(reference: &str, title: &str, begin: Date) -> Change {
    let fields = fields! {
        "title": title, "measure": reference, "start": 0, "target": 10, "begin": begin,
        "due": date(2027, 6, 1), "state": "active",
    };
    Change::set("goal", reference, fields)
}

fn focus(day: Date, minutes: u32, about: Option<(&str, &str)>) -> Change {
    let mut fields = fields! { "day": day, "minutes": minutes, "round": true };
    if let Some((kind, reference)) = about {
        fields.insert(kind.to_owned(), reference.into());
    }
    Change::create("focus", fields)
}

#[test]
fn time_in_focus_leads_to_goals_through_tasks_subtasks_and_habits() {
    let mut life = Life::empty();
    let monday = date(2026, 12, 21);
    let task = |text: &str, more: life_core::Fields| {
        let mut fields = fields! { "type": "task", "text": text, "state": "open" };
        fields.extend(more);
        fields
    };
    let changes = vec![
        goal("run", "Run", monday),
        goal("save", "Save", monday),
        goal("later", "Later", date(2026, 12, 28)),
        Change::set("entry", "plan", task("Plan", fields! { "goal": "run" })),
        Change::set("entry", "part", task("Part", fields! { "parent": "plan" })),
        Change::set("entry", "gone", task("Gone", fields! { "goal": "run", "state": "dropped" })),
        Change::set(
            "habit",
            "train",
            fields! { "title": "Train", "per_week": 3, "since": monday, "goal": "run", "state": "active" },
        ),
        focus(monday, 30, Some(("entry", "plan"))),
        focus(monday, 20, Some(("entry", "part"))),
        focus(date(2026, 12, 23), 10, Some(("habit", "train"))),
        focus(date(2026, 12, 23), 5, Some(("entry", "gone"))),
        focus(date(2026, 12, 27), 40, None),
        focus(date(2026, 12, 28), 99, None),
    ];
    life.store.commit(Author::Me, changes).unwrap();
    let effort = life.now().review.effort;
    assert_eq!(effort.counted_in, CountedIn::Minutes);
    assert_eq!((effort.on_goals, effort.rest), ([50, 0, 15, 0, 0, 0, 0], [0, 0, 0, 0, 0, 0, 40]));
    assert_eq!(effort.goals_without, ["Save"]);
    let weeks = life.now().weeks;
    assert_eq!((weeks.minutes_on_goals(monday), weeks.most_minutes_on_goals()), (65, 65));
}

#[test]
fn a_week_without_focus_counts_finished_tasks_and_an_earlier_week_has_its_own_numbers() {
    let mut life = Life::empty();
    let earlier = date(2026, 12, 9);
    let done = |goal: Option<&str>| {
        let mut fields = fields! { "type": "task", "text": "Step", "state": "done", "day": earlier };
        if let Some(goal) = goal {
            fields.extend(fields! { "goal": goal });
        }
        Change::create("entry", fields)
    };
    let changes = vec![goal("run", "Run", earlier), done(Some("run")), done(None), done(None)];
    life.store.commit(Author::Me, changes).unwrap();
    life.add_on(earlier, &["Lunch 20 usd", "weight 82"]);
    life.add_on(date(2026, 12, 3), &["weight 83"]);
    let now = life.now();
    let review = now.review_of(date(2026, 12, 7));
    assert_eq!(review.effort.counted_in, CountedIn::Tasks);
    assert_eq!((review.effort.total_on_goals(), review.effort.total_rest()), (1, 2));
    assert_eq!((review.tasks_done_and_total(), review.spent), ((3, 3), amount("20")));
    assert_eq!((review.weight_change, review.is_due), (Some(-1.0), false));
    assert!(now.review.effort.is_empty() && now.review.effort.goals_without.is_empty());
    assert!(now.weeks.is_written(date(2026, 12, 7)) && !now.weeks.is_written(date(2026, 12, 14)));
}

fn river_of(money: &Money, month: Date) -> &River {
    let river = &money.rivers[&month];
    let sources: Decimal = river.sources.iter().map(|source| source.amount).sum();
    let spent: Decimal = river.categories.iter().map(|category| category.spent).sum();
    assert_eq!((sources, spent), (river.income, river.spent));
    assert_eq!(river.income + river.from_accounts(), river.spent + river.stays());
    river
}

#[test]
fn money_of_a_month_flows_from_its_sources_to_its_categories_in_one_currency() {
    let mut life = Life::empty();
    life.add_on(date(2026, 11, 1), &["balance bank 1000 usd", "balance euro 100 eur", "rate eur 1.1 usd"]);
    life.add_on(date(2026, 11, 20), &["+500 usd Old client", "rate eur 1.2 usd"]);
    life.add(&["budget food 300 usd", "+3000 usd Salary", "+100 eur Acme", "+200 usd salary"]);
    life.add(&["Groceries 40 usd #food", "Dinner 50 eur #food", "Taxi 10 usd #car", "Gift 5 uah #gifts"]);
    let money = life.now().money;
    let river = river_of(&money, date(2026, 12, 1));
    let sources: Vec<(&str, Decimal)> =
        river.sources.iter().map(|source| (source.name.as_str(), source.amount)).collect();
    assert_eq!(sources, [("Salary", amount("3200")), ("Acme", amount("120.0"))]);
    let spent: Vec<(&str, Decimal)> =
        river.categories.iter().map(|one| (one.category.as_str(), one.spent)).collect();
    assert_eq!(spent, [("food", amount("100.0")), ("car", amount("10"))]);
    assert_eq!((river.stays(), river.from_accounts()), (amount("3210.0"), Decimal::ZERO));
    assert_eq!(money.without_rate, ["UAH"]);
    assert_eq!(river.categories, money.categories);
    assert_eq!(river_of(&money, date(2026, 11, 1)).income, amount("500"));
    let payees = |category: &str| {
        let payees = river.payees[category].iter();
        payees.map(|payee| (payee.name.clone(), payee.amount)).collect::<Vec<_>>()
    };
    let expected = [("Dinner".to_owned(), amount("60.0")), ("Groceries".to_owned(), amount("40"))];
    assert_eq!(payees("food"), expected);
    assert_eq!(money.first_seen, ["food", "car", "gifts"]);
}

#[test]
fn a_year_is_the_sum_of_its_months_without_budgets_and_categories_keep_their_first_order() {
    let mut life = Life::empty();
    life.add_on(date(2025, 12, 20), &["balance bank 1000 usd", "+90 usd Salary", "Tea 7 usd #tea"]);
    life.add_on(date(2026, 11, 20), &["+500 usd Salary", "Fuel 60 usd #car"]);
    life.add(&["budget food 300 usd", "+700 usd Salary", "Fuel 40 usd #car", "Pens 5 usd"]);
    let money = life.now().money;
    assert_eq!(money.first_seen, ["tea", "car", "food"]);
    let year = &money.years[&2026];
    assert_eq!((year.income, year.spent), (amount("1200"), amount("105")));
    let categories: Vec<(&str, Decimal, Option<Decimal>)> =
        year.categories.iter().map(|one| (one.category.as_str(), one.spent, one.budget)).collect();
    assert_eq!(categories, [("car", amount("100"), None), ("other", amount("5"), None)]);
    assert_eq!(money.years[&2025].income, amount("90"));
}

#[test]
fn a_month_without_income_or_spent_over_it_takes_the_difference_from_the_accounts() {
    let mut life = Life::empty();
    life.add_on(date(2026, 10, 10), &["balance bank 1000 usd"]);
    life.add_on(date(2026, 10, 11), &["Rent 800 usd #home"]);
    life.add_on(date(2026, 11, 11), &["Rent 800 usd #home", "+300 usd Acme"]);
    let money = life.now().money;
    let october = river_of(&money, date(2026, 10, 1));
    assert_eq!((october.stays(), october.from_accounts()), (Decimal::ZERO, amount("800")));
    assert!(october.sources.is_empty() && !october.is_dry());
    let november = river_of(&money, date(2026, 11, 1));
    assert_eq!((november.stays(), november.from_accounts()), (Decimal::ZERO, amount("500")));
    let december = river_of(&money, date(2026, 12, 1));
    assert!(december.is_dry() && december.categories.is_empty());
}

#[test]
fn moving_money_between_accounts_is_neither_income_nor_spending() {
    let life = Life::demo();
    let money = life.now().money;
    assert!(money.transactions.iter().any(|one| one.transaction_type == TransactionType::Transfer));
    for month in &money.months {
        let river = river_of(&money, month.month);
        assert_eq!((river.income, river.spent), (month.income, month.spent));
    }
}

#[test]
fn many_categories_keep_their_own_sums_and_come_by_budget_then_by_size() {
    let mut life = Life::empty();
    life.add(&["balance bank 5000 usd", "budget books 50 usd", "budget trips 90 usd"]);
    let lines: Vec<String> = (1..=11).map(|index| format!("Thing {index}0 usd #kind-{index}")).collect();
    life.add(&lines.iter().map(String::as_str).collect::<Vec<_>>());
    life.add(&["Novel 12 usd #books"]);
    let money = life.now().money;
    let river = river_of(&money, date(2026, 12, 1));
    let names: Vec<&str> = river.categories.iter().map(|one| one.category.as_str()).collect();
    assert_eq!((names.len(), &names[..4]), (13, &["books", "trips", "kind-11", "kind-10"][..]));
    assert_eq!(river.spent, amount("672"));
}

#[test]
fn money_without_a_rate_is_told_beside_the_month_and_the_week() {
    let mut life = Life::empty();
    life.add_on(date(2026, 8, 4), &["Gift 700 uah"]);
    life.add(&["balance bank 1000 usd", "Lunch 5 usd", "Taxi 500 uah", "+90 uah Refund"]);
    let now = life.now();
    let december = &river_of(&now.money, date(2026, 12, 1)).uncounted["UAH"];
    assert_eq!((december.income, december.spent), (amount("90"), amount("500")));
    assert!(river_of(&now.money, date(2026, 8, 1)).uncounted.contains_key("UAH"));
    assert_eq!(now.review.spent, amount("5"));
    assert_eq!(now.review.without_rate, [("UAH".to_owned(), amount("590"))]);
}

#[test]
fn a_task_of_several_days_counts_on_the_day_it_was_finished() {
    let life = Life::empty();
    let today = jiff::Zoned::now().date();
    let ends = today.saturating_add(10.days());
    let mut store = life.store;
    let task = fields! {
        "type": "task", "text": "Paint the house", "state": "done",
        "day": today.saturating_sub(3.days()), "last_day": ends,
    };
    store.commit(Author::Me, vec![Change::create("entry", task)]).unwrap();
    let now = Snapshot::of(&store, today, today);
    assert_eq!(now.review_of(now.weeks.running).tasks_done_and_total(), (1, 1));
}

#[test]
fn targets_and_goals_in_another_unit_are_compared_in_one() {
    let mut life = Life::empty();
    life.add(&["target weight 75 kg", "weight 180 lb"]);
    let weight = life.now().health.weight.unwrap();
    assert_eq!((weight.unit.as_str(), weight.target), ("lb", Some(165.35)));
    let goal = fields! {
        "title": "Weight", "measure": "weight", "unit": "kg", "start": 85, "target": 75,
        "begin": TODAY, "due": date(2027, 6, 1), "state": "active",
    };
    life.store.commit(Author::Me, vec![Change::create("goal", goal)]).unwrap();
    let goal = life.now().today.goals.remove(0);
    assert_eq!((goal.current, goal.unit.as_str()), (81.65, "kg"));
}
