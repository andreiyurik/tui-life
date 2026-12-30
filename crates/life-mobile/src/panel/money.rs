use super::count;
use jiff::civil::Date;
use life_core::Snapshot;
use life_core::money::{AccountNow, CategoryNow, Money, River, Source, amount_text, capitalized, plain};
use life_core::series::days_between;
use rust_decimal::Decimal;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MoneyPage {
    pub net_worth: String,
    pub accounts: Vec<AccountLine>,
    pub bills: Vec<BillLine>,
    pub has_moved: bool,
    pub month: String,
    pub figure: MoneyFigure,
    pub sources: Vec<Stream>,
    pub branches: Vec<Stream>,
    pub without_rate: Option<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MoneyFigure {
    pub title: String,
    pub value: String,
    pub told: String,
}

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum StreamKind {
    Income,
    FromAccounts,
    Spending,
    Stays,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Stream {
    pub kind: StreamKind,
    pub title: String,
    pub amount: String,
    pub share: f64,
    pub hue: i32,
    pub budget: Option<String>,
    pub over: Option<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct AccountLine {
    pub title: String,
    pub balance: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct BillLine {
    pub reference: String,
    pub title: String,
    pub amount: String,
    pub next: Date,
    pub days_left: i64,
}

impl MoneyPage {
    pub(super) fn of(data: &Snapshot) -> Self {
        let money = &data.money;
        let today = data.today.day;
        let account_line = |account: &AccountNow| AccountLine {
            title: account.title.clone(),
            balance: format!("{} {}", amount_text(account.balance), account.currency),
        };
        let river = money.rivers.get(&today.first_of_month()).cloned().unwrap_or_default();
        Self {
            has_moved: !river.is_dry() || !money.accounts.is_empty(),
            month: today.strftime("%B").to_string(),
            figure: MoneyFigure::of(money, today),
            sources: sources(&river),
            branches: branches(&river, money),
            without_rate: (!river.uncounted.is_empty()).then(|| {
                let currencies: Vec<&str> = river.uncounted.keys().map(String::as_str).collect();
                format!("{} is not counted: type a rate, like rate eur 1.08 usd", currencies.join(", "))
            }),
            net_worth: in_currency(money.net_worth, money),
            accounts: money.accounts.iter().map(account_line).collect(),
            bills: money
                .bills
                .iter()
                .map(|bill| BillLine {
                    reference: bill.reference.clone(),
                    title: bill.title.clone(),
                    amount: format!("{} {}", amount_text(bill.amount), bill.currency),
                    next: bill.next,
                    days_left: days_between(today, bill.next),
                })
                .collect(),
        }
    }
}

fn in_currency(amount: Decimal, money: &Money) -> String {
    format!("{} {}", amount_text(amount), money.currency)
}

impl MoneyFigure {
    fn of(money: &Money, today: Date) -> Self {
        let Some(left) = money.budget_left else {
            let spent = money.this_month().map(|month| month.spent).unwrap_or_default();
            return Self {
                title: "Spent this month".to_owned(),
                value: in_currency(spent, money),
                told: "spent this month".to_owned(),
            };
        };
        let days = days_between(today, today.last_of_month()) + 1;
        let days = if days == 1 { "today".to_owned() } else { format!("{days} days") };
        let per_day = money.budget_left_per_day.unwrap_or_default().trunc();
        Self {
            title: "Left this month".to_owned(),
            value: in_currency(left, money),
            told: format!("left for {days}, {} a day", amount_text(per_day)),
        }
    }
}

fn share_of(amount: Decimal, river: &River) -> f64 {
    let whole = river.income.max(river.spent);
    if whole.is_zero() { 0.0 } else { plain(amount) / plain(whole) }
}

fn sources(river: &River) -> Vec<Stream> {
    let stream = |kind, title: &str, amount: Decimal| Stream {
        kind,
        title: title.to_owned(),
        amount: amount_text(amount),
        share: share_of(amount, river),
        hue: 0,
        budget: None,
        over: None,
    };
    let income = |source: &Source| stream(StreamKind::Income, &source.name, source.amount);
    let taken = Some(river.from_accounts()).filter(|taken| !taken.is_zero());
    let taken = taken.map(|taken| stream(StreamKind::FromAccounts, "From accounts", taken));
    river.sources.iter().map(income).chain(taken).collect()
}

fn branches(river: &River, money: &Money) -> Vec<Stream> {
    let place = |category: &str| money.first_seen.iter().position(|seen| seen == category);
    let spending = |category: &CategoryNow| {
        let (spent, budget) = (category.spent, category.budget);
        Stream {
            kind: StreamKind::Spending,
            title: capitalized(&category.category),
            amount: amount_text(spent),
            share: share_of(spent, river),
            hue: count(place(&category.category).unwrap_or(money.first_seen.len())),
            budget: budget.map(|budget| format!("{} of {}", amount_text(spent), amount_text(budget))),
            over: budget
                .filter(|_| category.is_over())
                .map(|budget| format!("{}, {} over", amount_text(spent), amount_text(spent - budget))),
        }
    };
    let mut spent: Vec<&CategoryNow> =
        river.categories.iter().filter(|category| !category.spent.is_zero()).collect();
    spent.sort_by_key(|category| std::cmp::Reverse(category.spent));
    let stays = Some(river.stays()).filter(|stays| !stays.is_zero()).map(|stays| Stream {
        kind: StreamKind::Stays,
        title: "Stays".to_owned(),
        amount: amount_text(stays),
        share: share_of(stays, river),
        hue: 0,
        budget: None,
        over: None,
    });
    spent.into_iter().map(spending).chain(stays).collect()
}
