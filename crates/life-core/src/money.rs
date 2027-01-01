use crate::clock::Stamp;
use crate::series::{Point, days_between};
use crate::store::{Record, Store};
use crate::text::with_capital;
use jiff::ToSpan;
use jiff::civil::Date;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

pub const NET_WORTH: &str = "net-worth";
pub const UNSORTED: &str = "other";
const HISTORY_DAYS: i64 = 365;
const MONTHS_SHOWN: i32 = 12;
const RECENT_SHOWN: usize = 60;
const DEFAULT_CURRENCY: &str = "USD";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AccountType {
    Bank,
    Cash,
    Card,
    Savings,
    Investment,
    Debt,
}

impl AccountType {
    pub fn is_for_spending(self) -> bool {
        matches!(self, Self::Bank | Self::Cash | Self::Card)
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Bank => "bank",
            Self::Cash => "cash",
            Self::Card => "card",
            Self::Savings => "savings",
            Self::Investment => "investment",
            Self::Debt => "debt",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TransactionType {
    Expense,
    Income,
    Transfer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Every {
    Week,
    Month,
    Year,
}

impl Every {
    pub fn name(self) -> &'static str {
        match self {
            Self::Week => "week",
            Self::Month => "month",
            Self::Year => "year",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct AccountRecord {
    name: String,
    #[serde(rename = "type")]
    account_type: AccountType,
    currency: String,
    state: String,
    title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct BalanceRecord {
    account: String,
    day: Date,
    amount: Decimal,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct RateRecord {
    currency: String,
    to: String,
    day: Date,
    value: Decimal,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct BudgetRecord {
    category: String,
    amount: Decimal,
    currency: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct SettingRecord {
    value: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Transaction {
    #[serde(rename = "ref", default)]
    pub reference: String,
    #[serde(rename = "type")]
    pub transaction_type: TransactionType,
    pub text: String,
    pub amount: Decimal,
    pub currency: String,
    pub day: Date,
    pub category: Option<String>,
    pub account: Option<String>,
    pub to: Option<String>,
    pub received: Option<Decimal>,
}

impl Transaction {
    pub fn category_name(&self) -> &str {
        self.category.as_deref().unwrap_or(UNSORTED)
    }

    pub fn source_key(&self) -> String {
        self.text.trim().to_lowercase()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bill {
    #[serde(rename = "ref", default)]
    pub reference: String,
    pub title: String,
    pub amount: Decimal,
    pub currency: String,
    pub every: Every,
    pub next: Date,
    pub category: Option<String>,
    pub account: Option<String>,
    #[serde(skip_serializing)]
    state: String,
}

impl Bill {
    pub fn after_payment(&self) -> Date {
        self.after_payments(1)
    }

    fn after_payments(&self, count: i32) -> Date {
        self.next.saturating_add(match self.every {
            Every::Week => count.weeks(),
            Every::Month => count.months(),
            Every::Year => count.years(),
        })
    }

    pub fn dates(&self) -> impl Iterator<Item = Date> {
        (0..).map(|count| self.after_payments(count)).take_while(|day| *day < Date::MAX)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    Moves(Decimal),
    Becomes(Decimal),
}

#[derive(Clone, Debug, PartialEq)]
pub struct AccountBook {
    pub name: String,
    pub title: String,
    pub account_type: AccountType,
    pub currency: String,
    pub is_open: bool,
    pub opening: Decimal,
    pub steps: Vec<(Date, Stamp, Step)>,
    pub counted_on: Option<Date>,
    balances: BTreeMap<Date, Decimal>,
    corrections: Vec<(Date, Decimal)>,
}

impl AccountBook {
    fn settle(&mut self) {
        self.steps.sort_by(|left, right| (left.0, &left.1).cmp(&(right.0, &right.1)));
        let mut moved = Decimal::ZERO;
        for (_, _, step) in &self.steps {
            match step {
                Step::Moves(amount) => moved += amount,
                Step::Becomes(amount) => {
                    self.opening = amount - moved;
                    break;
                }
            }
        }
        let mut balance = self.opening;
        for (day, _, step) in &self.steps {
            match step {
                Step::Moves(amount) => balance += amount,
                Step::Becomes(amount) => {
                    if *amount != balance {
                        self.corrections.push((*day, amount - balance));
                    }
                    balance = *amount;
                    self.counted_on = Some(*day);
                }
            }
            self.balances.insert(*day, balance);
        }
    }

    pub fn days_moved(&self) -> impl Iterator<Item = Date> {
        self.balances.keys().copied()
    }

    pub fn balance_on(&self, day: Date) -> Decimal {
        self.balances.range(..=day).next_back().map_or(self.opening, |(_, balance)| *balance)
    }
}

pub struct Book {
    pub currency: String,
    pub accounts: Vec<AccountBook>,
    pub transactions: Vec<(Stamp, Transaction)>,
    pub rates: BTreeMap<(String, String), BTreeMap<Date, Decimal>>,
}

impl Book {
    pub fn of(store: &Store) -> Self {
        let mut rates: BTreeMap<(String, String), BTreeMap<Date, Decimal>> = BTreeMap::new();
        for rate in store.records("rate").filter_map(Record::read::<RateRecord>) {
            rates.entry((rate.currency, rate.to)).or_default().insert(rate.day, rate.value);
        }
        let mut transactions: Vec<(Stamp, Transaction)> = store
            .records("transaction")
            .filter_map(|record| {
                let transaction = record.read::<Transaction>()?;
                Some((
                    record.created.clone(),
                    Transaction { reference: record.reference.clone(), ..transaction },
                ))
            })
            .collect();
        transactions.sort_by(|left, right| (left.1.day, &left.0).cmp(&(right.1.day, &right.0)));

        let mut records: Vec<&Record> = store.records("account").collect();
        records.sort_by(|left, right| left.created.cmp(&right.created));
        let accounts: Vec<AccountBook> = records
            .into_iter()
            .filter_map(Record::read::<AccountRecord>)
            .map(|account| AccountBook {
                title: account.title.unwrap_or_else(|| capitalized(&account.name)),
                name: account.name,
                account_type: account.account_type,
                currency: account.currency,
                is_open: account.state == "open",
                opening: Decimal::ZERO,
                steps: Vec::new(),
                counted_on: None,
                balances: BTreeMap::new(),
                corrections: Vec::new(),
            })
            .collect();
        let currency = store
            .record("setting", "currency")
            .and_then(Record::read::<SettingRecord>)
            .map(|setting| setting.value)
            .or_else(|| accounts.first().map(|account| account.currency.clone()))
            .or_else(|| transactions.last().map(|(_, transaction)| transaction.currency.clone()))
            .unwrap_or_else(|| DEFAULT_CURRENCY.to_owned());
        let mut book = Self { currency, accounts, transactions, rates };
        book.fill_accounts(store);
        book
    }

    fn fill_accounts(&mut self, store: &Store) {
        let mut steps: BTreeMap<String, Vec<(Date, Stamp, Step)>> = BTreeMap::new();
        for record in store.records("balance") {
            let Some(balance) = record.read::<BalanceRecord>() else { continue };
            let is_debt = self
                .account(&balance.account)
                .is_some_and(|account| account.account_type == AccountType::Debt);
            let amount = if is_debt { -balance.amount.abs() } else { balance.amount };
            let step = (balance.day, record.changed.clone(), Step::Becomes(amount));
            steps.entry(balance.account).or_default().push(step);
        }
        for (stamp, transaction) in &self.transactions {
            for (account, amount) in self.moves(transaction) {
                let step = (transaction.day, stamp.clone(), Step::Moves(amount));
                steps.entry(account.to_owned()).or_default().push(step);
            }
        }
        for account in &mut self.accounts {
            account.steps = steps.remove(&account.name).unwrap_or_default();
            account.settle();
        }
    }

    pub fn moves<'a>(&self, transaction: &'a Transaction) -> Vec<(&'a str, Decimal)> {
        let in_currency_of = |name: &str| {
            let account = self.account(name)?;
            self.convert(transaction.amount, &transaction.currency, &account.currency, transaction.day)
        };
        let from = transaction.account.as_deref().and_then(|name| Some((name, in_currency_of(name)?)));
        let to = transaction
            .to
            .as_deref()
            .and_then(|name| Some((name, transaction.received.or_else(|| in_currency_of(name))?)));
        match transaction.transaction_type {
            TransactionType::Income => from.into_iter().collect(),
            TransactionType::Expense => from.map(|(name, amount)| (name, -amount)).into_iter().collect(),
            TransactionType::Transfer => {
                from.map(|(name, amount)| (name, -amount)).into_iter().chain(to).collect()
            }
        }
    }

    pub fn account(&self, name: &str) -> Option<&AccountBook> {
        self.accounts.iter().find(|account| account.name == name)
    }

    pub fn convert(&self, amount: Decimal, from: &str, to: &str, day: Date) -> Option<Decimal> {
        if from == to {
            return Some(amount);
        }
        let rate = |from: &str, to: &str| {
            let values = self.rates.get(&(from.to_owned(), to.to_owned()))?;
            values.range(..=day).next_back().or_else(|| values.first_key_value()).map(|(_, value)| *value)
        };
        rate(from, to)
            .and_then(|rate| amount.checked_mul(rate))
            .or_else(|| rate(to, from).and_then(|rate| amount.checked_div(rate)))
    }

    fn in_main(&self, amount: Decimal, currency: &str, day: Date) -> Option<Decimal> {
        self.convert(amount, currency, &self.currency, day)
    }

    pub fn net_worth_on(&self, day: Date) -> Decimal {
        self.accounts
            .iter()
            .filter(|account| account.is_open)
            .filter_map(|account| self.in_main(account.balance_on(day), &account.currency, day))
            .sum()
    }

    fn first_day(&self) -> Option<Date> {
        self.accounts.iter().filter_map(|account| account.steps.first().map(|step| step.0)).min()
    }

    pub fn is_a_measure(&self, measure: &str) -> bool {
        measure == NET_WORTH || self.account(measure).is_some()
    }

    pub fn values_of(&self, measure: &str, today: Date) -> Option<(String, Vec<Point>)> {
        if measure == NET_WORTH {
            let first = self.first_day()?;
            let points = days(first, today).map(|day| (day, plain(self.net_worth_on(day)))).collect();
            return Some((self.currency.clone(), points));
        }
        let account = self.account(measure)?;
        let points = account.balances.range(..=today).map(|(day, balance)| (*day, plain(*balance))).collect();
        Some((account.currency.clone(), points))
    }
}

fn days(first: Date, last: Date) -> impl Iterator<Item = Date> {
    first.series(1.day()).take_while(move |day| *day <= last)
}

pub fn plain(amount: Decimal) -> f64 {
    amount.to_f64().unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AccountNow {
    #[serde(rename = "ref")]
    pub name: String,
    pub title: String,
    #[serde(rename = "type")]
    pub account_type: AccountType,
    pub currency: String,
    pub balance: Decimal,
    pub in_main_currency: Option<Decimal>,
    pub counted_on: Option<Date>,
    pub month_change: Decimal,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MonthFlow {
    pub month: Date,
    pub income: Decimal,
    pub spent: Decimal,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CategoryNow {
    pub category: String,
    pub spent: Decimal,
    pub budget: Option<Decimal>,
}

impl CategoryNow {
    pub fn is_over(&self) -> bool {
        self.budget.is_some_and(|budget| self.spent > budget)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub name: String,
    pub amount: Decimal,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct River {
    pub income: Decimal,
    pub spent: Decimal,
    pub sources: Vec<Source>,
    pub categories: Vec<CategoryNow>,
    pub payees: BTreeMap<String, Vec<Source>>,
    pub uncounted: BTreeMap<String, Uncounted>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Uncounted {
    pub income: Decimal,
    pub spent: Decimal,
}

impl River {
    pub fn is_dry(&self) -> bool {
        self.income.is_zero() && self.spent.is_zero()
    }

    pub fn stays(&self) -> Decimal {
        (self.income - self.spent).max(Decimal::ZERO)
    }

    pub fn from_accounts(&self) -> Decimal {
        (self.spent - self.income).max(Decimal::ZERO)
    }
}

#[derive(Default)]
struct Sums(BTreeMap<String, Source>);

impl Sums {
    fn add(&mut self, transaction: &Transaction, amount: Decimal) {
        let source = self
            .0
            .entry(transaction.source_key())
            .or_insert_with(|| Source { name: transaction.text.trim().to_owned(), amount: Decimal::ZERO });
        source.amount += amount;
    }

    fn by_amount(self) -> Vec<Source> {
        let mut sources: Vec<Source> = self.0.into_values().collect();
        sources.sort_by(|left, right| (right.amount, &left.name).cmp(&(left.amount, &right.name)));
        sources
    }
}

#[derive(Default)]
struct MonthSums {
    income: Decimal,
    spent: Decimal,
    sources: Sums,
    categories: BTreeMap<String, Decimal>,
    payees: BTreeMap<String, Sums>,
    uncounted: BTreeMap<String, Uncounted>,
}

impl MonthSums {
    fn leave_out(&mut self, transaction: &Transaction) {
        let left_out = self.uncounted.entry(transaction.currency.clone()).or_default();
        let is_income = transaction.transaction_type == TransactionType::Income;
        *(if is_income { &mut left_out.income } else { &mut left_out.spent }) += transaction.amount;
    }

    fn add(&mut self, transaction: &Transaction, amount: Decimal) {
        if transaction.transaction_type == TransactionType::Income {
            self.income += amount;
            self.sources.add(transaction, amount);
        } else {
            self.spent += amount;
            let category = transaction.category_name().to_owned();
            *self.categories.entry(category.clone()).or_default() += amount;
            self.payees.entry(category).or_default().add(transaction, amount);
        }
    }

    fn river(self, budgets: &[(String, Decimal)]) -> River {
        let payees = self.payees.into_iter().map(|(category, sums)| (category, sums.by_amount()));
        River {
            income: self.income,
            spent: self.spent,
            sources: self.sources.by_amount(),
            categories: categories(budgets, self.categories),
            payees: payees.collect(),
            uncounted: self.uncounted,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Money {
    pub currency: String,
    pub net_worth: Decimal,
    pub month_change: Decimal,
    pub accounts: Vec<AccountNow>,
    pub months: Vec<MonthFlow>,
    pub categories: Vec<CategoryNow>,
    pub month_passed: f64,
    pub budget_left_per_day: Option<Decimal>,
    #[serde(skip)]
    pub days_left: i32,
    pub untracked: Decimal,
    pub bills: Vec<Bill>,
    pub recent: Vec<Transaction>,
    pub without_rate: Vec<String>,
    pub oldest_count: Option<Date>,
    #[serde(skip)]
    pub budget_left: Option<Decimal>,
    #[serde(skip)]
    pub history: Vec<Point>,
    #[serde(skip)]
    pub rivers: BTreeMap<Date, River>,
    #[serde(skip)]
    pub years: BTreeMap<i16, River>,
    #[serde(skip)]
    pub first_seen: Vec<String>,
    #[serde(skip)]
    pub transactions: Vec<Transaction>,
}

impl Money {
    pub fn of(store: &Store, book: &Book, today: Date) -> Self {
        let month = today.first_of_month();
        let before = month.yesterday().unwrap_or(month);
        let mut without_rate = BTreeSet::new();
        let accounts: Vec<AccountNow> = book
            .accounts
            .iter()
            .filter(|account| account.is_open)
            .map(|account| {
                let balance = account.balance_on(today);
                let in_main_currency = book.in_main(balance, &account.currency, today);
                if in_main_currency.is_none() {
                    without_rate.insert(account.currency.clone());
                }
                AccountNow {
                    name: account.name.clone(),
                    title: account.title.clone(),
                    account_type: account.account_type,
                    currency: account.currency.clone(),
                    balance,
                    in_main_currency,
                    counted_on: account.counted_on,
                    month_change: balance - account.balance_on(before),
                }
            })
            .collect();
        let mut months: Vec<MonthFlow> = (0..MONTHS_SHOWN)
            .rev()
            .map(|back| MonthFlow {
                month: month.saturating_sub(back.months()),
                income: Decimal::ZERO,
                spent: Decimal::ZERO,
            })
            .collect();
        let mut sums = BTreeMap::from([(month, MonthSums::default())]);
        let mut sums_of_years: BTreeMap<i16, MonthSums> = BTreeMap::new();
        for (_, transaction) in &book.transactions {
            if transaction.transaction_type == TransactionType::Transfer || transaction.day > today {
                continue;
            }
            let of_month = transaction.day.first_of_month();
            let Some(amount) = book.in_main(transaction.amount, &transaction.currency, transaction.day)
            else {
                without_rate.insert(transaction.currency.clone());
                sums.entry(of_month).or_default().leave_out(transaction);
                sums_of_years.entry(of_month.year()).or_default().leave_out(transaction);
                continue;
            };
            let is_income = transaction.transaction_type == TransactionType::Income;
            if let Some(flow) = months.iter_mut().find(|flow| flow.month == of_month) {
                *(if is_income { &mut flow.income } else { &mut flow.spent }) += amount;
            }
            sums.entry(of_month).or_default().add(transaction, amount);
            sums_of_years.entry(of_month.year()).or_default().add(transaction, amount);
        }
        let first_flow = months
            .iter()
            .position(|flow| !flow.income.is_zero() || !flow.spent.is_zero())
            .unwrap_or(months.len() - 1);
        months.drain(..first_flow);

        let budgets = budgets(store, book, today);
        let rivers: BTreeMap<Date, River> =
            sums.into_iter().map(|(month, sums)| (month, sums.river(&budgets))).collect();
        let categories = rivers.get(&month).map(|river| river.categories.clone()).unwrap_or_default();
        let budget_left = left_in_budgets(&categories);
        let days_left = i32::from(today.days_in_month()) - i32::from(today.day()) + 1;
        let month_days = f64::from(today.days_in_month());
        let net_worth = book.net_worth_on(today);
        let history_start = today.saturating_sub(HISTORY_DAYS.days());
        Self {
            currency: book.currency.clone(),
            net_worth,
            month_change: net_worth - book.net_worth_on(before),
            oldest_count: accounts.iter().filter_map(|account| account.counted_on).min(),
            accounts,
            months,
            budget_left_per_day: budget_left.map(|left| left / Decimal::from(days_left)),
            days_left,
            budget_left,
            categories,
            month_passed: f64::from(today.day()) / month_days,
            untracked: untracked(book, month, today),
            bills: bills(store),
            recent: book.transactions.iter().rev().take(RECENT_SHOWN).map(|(_, one)| one.clone()).collect(),
            without_rate: without_rate.into_iter().collect(),
            rivers,
            years: sums_of_years.into_iter().map(|(year, sums)| (year, sums.river(&[]))).collect(),
            first_seen: first_seen(store, book),
            transactions: book.transactions.iter().rev().map(|(_, one)| one.clone()).collect(),
            history: book
                .first_day()
                .map(|first| {
                    days(first.max(history_start), today)
                        .map(|day| (day, plain(book.net_worth_on(day))))
                        .collect()
                })
                .unwrap_or_default(),
        }
    }

    pub fn this_month(&self) -> Option<&MonthFlow> {
        self.months.last()
    }

    pub fn balances_are_old(&self, today: Date) -> Option<i64> {
        self.oldest_count.map(|day| days_between(day, today)).filter(|days| *days > 31)
    }
}

fn first_seen(store: &Store, book: &Book) -> Vec<String> {
    let budgeted = store.records("budget").filter_map(|record| {
        let budget = record.read::<BudgetRecord>()?;
        Some((&record.created, budget.category))
    });
    let is_spent = |one: &&(Stamp, Transaction)| one.1.transaction_type == TransactionType::Expense;
    let spent = book.transactions.iter().filter(is_spent);
    let spent = spent.filter_map(|(created, one)| Some((created, one.category.clone()?)));
    let mut seen: BTreeMap<String, &Stamp> = BTreeMap::new();
    for (created, category) in budgeted.chain(spent) {
        let first = seen.entry(category).or_insert(created);
        *first = created.min(*first);
    }
    let mut seen: Vec<(&Stamp, String)> =
        seen.into_iter().map(|(category, first)| (first, category)).collect();
    seen.sort();
    seen.into_iter().map(|(_, category)| category).filter(|category| category != UNSORTED).collect()
}

fn budgets(store: &Store, book: &Book, today: Date) -> Vec<(String, Decimal)> {
    let budgets = store.records("budget").filter_map(Record::read::<BudgetRecord>);
    budgets
        .filter_map(|budget| Some((budget.category, book.in_main(budget.amount, &budget.currency, today)?)))
        .collect()
}

fn categories(budgets: &[(String, Decimal)], mut spent: BTreeMap<String, Decimal>) -> Vec<CategoryNow> {
    let budgeted = budgets.iter().map(|(category, budget)| CategoryNow {
        budget: Some(*budget),
        spent: spent.remove(category).unwrap_or_default(),
        category: category.clone(),
    });
    let mut categories: Vec<CategoryNow> = budgeted.collect();
    categories.extend(spent.into_iter().map(|(category, spent)| CategoryNow {
        category,
        spent,
        budget: None,
    }));
    categories.sort_by(|left, right| {
        (left.budget.is_none(), right.spent).cmp(&(right.budget.is_none(), left.spent))
    });
    categories
}

fn left_in_budgets(categories: &[CategoryNow]) -> Option<Decimal> {
    let budgeted: Vec<Decimal> =
        categories.iter().filter_map(|category| Some(category.budget? - category.spent)).collect();
    (!budgeted.is_empty()).then(|| budgeted.into_iter().sum::<Decimal>().max(Decimal::ZERO))
}

fn untracked(book: &Book, month: Date, today: Date) -> Decimal {
    let lost: Decimal = book
        .accounts
        .iter()
        .filter(|account| account.account_type.is_for_spending())
        .flat_map(|account| account.corrections.iter().map(move |correction| (account, correction)))
        .filter(|(_, (day, _))| *day >= month && *day <= today)
        .filter_map(|(account, (day, amount))| book.in_main(-amount, &account.currency, *day))
        .sum();
    lost.max(Decimal::ZERO)
}

fn bills(store: &Store) -> Vec<Bill> {
    let mut bills: Vec<Bill> = store
        .records("bill")
        .filter_map(|record| Some(Bill { reference: record.reference.clone(), ..record.read::<Bill>()? }))
        .filter(|bill| bill.state == "active")
        .collect();
    bills.sort_by(|left, right| (left.next, &left.title).cmp(&(right.next, &right.title)));
    bills
}

pub fn capitalized(text: &str) -> String {
    with_capital(&text.replace('-', " "))
}

pub fn parse_amount(text: &str) -> Option<Decimal> {
    let text = text.replace([' ', '\u{a0}'], "");
    let is_dot_before_comma = text.find('.').zip(text.rfind(',')).is_some_and(|(dot, comma)| dot < comma);
    if is_dot_before_comma {
        return text.replace('.', "").replace(',', ".").parse().ok();
    }
    let groups_thousands =
        text.contains(',') && (text.contains('.') || text.split(',').skip(1).all(|group| group.len() == 3));
    let digits = if groups_thousands { text.replace(',', "") } else { text.replace(',', ".") };
    digits.parse().ok()
}

pub fn amount_text(amount: Decimal) -> String {
    let size = amount.abs();
    let digits = if size >= Decimal::ONE_THOUSAND { 0 } else { cents_of(size) };
    grouped(amount, digits)
}

pub fn exact_text(amount: Decimal) -> String {
    grouped(amount, cents_of(amount.abs()))
}

fn cents_of(size: Decimal) -> u32 {
    if size >= Decimal::ONE || size.is_zero() { 2 } else { 6 }
}

fn grouped(amount: Decimal, digits: u32) -> String {
    let size = amount.abs();
    let rounded = size.round_dp(digits).normalize().to_string();
    let (whole, part) = rounded.split_once('.').map_or((rounded.as_str(), ""), |(whole, part)| (whole, part));
    let mut grouped = String::new();
    for (index, digit) in whole.chars().enumerate() {
        if index > 0 && (whole.len() - index).is_multiple_of(3) {
            grouped.push(' ');
        }
        grouped.push(digit);
    }
    let sign = if amount.is_sign_negative() && rounded != "0" { "-" } else { "" };
    match part {
        "" => format!("{sign}{grouped}"),
        _ => format!("{sign}{grouped}.{part:0<2}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(text: &str) -> String {
        amount_text(text.parse().unwrap())
    }

    #[test]
    fn a_comma_is_a_thousands_mark_only_before_three_digits() {
        let parsed = |text: &str| parse_amount(text).unwrap().to_string();
        assert_eq!(parsed("12,000"), "12000");
        assert_eq!(parsed("1,234.56"), "1234.56");
        assert_eq!(parsed("12,50"), "12.50");
        assert_eq!(parsed("1 200,5"), "1200.5");
    }

    #[test]
    fn amounts_are_grouped_and_rounded_by_size() {
        assert_eq!(shown("1234567.89"), "1 234 568");
        assert_eq!(shown("-12430"), "-12 430");
        assert_eq!(shown("4.5"), "4.50");
        assert_eq!(shown("300"), "300");
        assert_eq!(shown("0.00012345"), "0.000123");
        assert_eq!(shown("0"), "0");
        assert_eq!(shown("-0.0000001"), "0");
    }
}
