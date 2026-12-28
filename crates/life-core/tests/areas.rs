use jiff::ToSpan;
use jiff::civil::{Date, date};
use life_core::capture;
use life_core::ledger::hledger_journal;
use life_core::money::Book;
use life_core::need::NeedType;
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
