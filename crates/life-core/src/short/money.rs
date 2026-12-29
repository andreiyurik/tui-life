use super::{Page, Question, days_left, percent};
use crate::money::{AccountNow, CategoryNow, River, Transaction, TransactionType, exact_text};
use crate::series::days_between;
use crate::text::shortened;
use jiff::ToSpan;
use jiff::civil::Date;
use rust_decimal::Decimal;

const CATEGORIES: usize = 8;
const ACCOUNTS: usize = 10;
const PAYMENTS: usize = 5;
const MONTHS: usize = 3;
const ENTRIES: usize = 5;
const ENTRIES_OF_A_QUESTION: usize = 20;

pub(crate) struct Slice {
    pub month: Date,
    pub category: Option<String>,
    pub only: Option<Only>,
}

pub(crate) enum Only {
    Transfers,
    Account(String),
}

impl Only {
    fn read(name: &str, accounts: &[AccountNow]) -> Option<Self> {
        if ["transfer", "transfers"].contains(&name) {
            return Some(Self::Transfers);
        }
        let is_named = |account: &&AccountNow| {
            [&account.name, &account.title].iter().any(|own| own.to_lowercase() == name)
        };
        accounts.iter().find(is_named).map(|account| Self::Account(account.name.clone()))
    }

    fn holds(&self, one: &Transaction) -> bool {
        match self {
            Self::Transfers => one.transaction_type == TransactionType::Transfer,
            Self::Account(name) => [&one.account, &one.to].contains(&&Some(name.clone())),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::Transfers => "transfers",
            Self::Account(name) => name,
        }
    }
}

pub(crate) fn slice(question: &crate::Snapshot, which: &str) -> Option<Slice> {
    let this_month = question.today.day.first_of_month();
    let mut slice = Slice { month: this_month, category: None, only: None };
    let mut names: Vec<&str> = Vec::new();
    for word in which.split_whitespace() {
        match format!("{word}-01").parse::<Date>() {
            Ok(month) if word.len() == 7 => slice.month = month,
            _ => names.push(word),
        }
    }
    if names.is_empty() {
        return Some(slice);
    }
    let name = names.join(" ").trim_start_matches('#').to_lowercase();
    let is_known = question.money.rivers.values().flat_map(|river| &river.categories);
    let mut known = is_known.chain(&question.money.categories);
    slice.category =
        known.find(|known| known.category.to_lowercase() == name).map(|known| known.category.clone());
    if slice.category.is_none() {
        slice.only = Some(Only::read(&name, &question.money.accounts)?);
    }
    Some(slice)
}

pub(crate) fn transactions_of<'a>(snapshot: &'a crate::Snapshot, slice: &Slice) -> Vec<&'a Transaction> {
    let is_asked = |one: &&Transaction| {
        let is_spent = one.transaction_type == TransactionType::Expense;
        let is_in_category =
            slice.category.as_ref().is_none_or(|category| is_spent && one.category_name() == category);
        one.day.first_of_month() == slice.month
            && is_in_category
            && slice.only.as_ref().is_none_or(|only| only.holds(one))
    };
    snapshot.money.transactions.iter().filter(is_asked).collect()
}

fn with_its_sign(amount: Decimal) -> String {
    let sign = if amount > Decimal::ZERO { "+" } else { "" };
    format!("{sign}{}", exact_text(amount))
}

fn category_line(category: &CategoryNow) -> String {
    let spent = exact_text(category.spent);
    let told = match category.budget {
        Some(budget) if category.spent > budget => {
            format!("{spent} of {}, {} over", exact_text(budget), exact_text(category.spent - budget))
        }
        Some(budget) => format!("{spent} of {}", exact_text(budget)),
        None => spent,
    };
    format!("{}: {told}", shortened(&category.category, 60))
}

fn entry_line(one: &Transaction) -> String {
    let what = match one.transaction_type {
        TransactionType::Expense => one.category_name().to_owned(),
        TransactionType::Income => "income".to_owned(),
        TransactionType::Transfer => {
            let side = |word: &str, account: &Option<String>| {
                account
                    .as_ref()
                    .map(|account| format!(" {word} {}", shortened(account, 30)))
                    .unwrap_or_default()
            };
            format!("transfer{}{}", side("from", &one.account), side("to", &one.to))
        }
    };
    let sign = if one.transaction_type == TransactionType::Income { "+" } else { "" };
    format!(
        "{} {}, {sign}{} {}, {} (ref {})",
        one.day,
        shortened(&one.text, 60),
        exact_text(one.amount),
        one.currency,
        shortened(&what, 90),
        one.reference
    )
}

fn by_spending(river: &River) -> Vec<String> {
    let mut categories: Vec<&CategoryNow> = river.categories.iter().collect();
    categories.sort_by_key(|one| std::cmp::Reverse(one.spent));
    categories.into_iter().map(category_line).collect()
}

fn uncounted(river: &River) -> Vec<String> {
    let told = |(currency, left): (&String, &crate::money::Uncounted)| {
        format!(
            "Not counted, no rate for {currency}: {} in, {} out",
            exact_text(left.income),
            exact_text(left.spent)
        )
    };
    river.uncounted.iter().map(told).collect()
}

pub(super) fn this_month(question: &Question<'_>) -> Page {
    let (money, today) = (&question.snapshot.money, question.today());
    let month = today.first_of_month();
    let empty = River::default();
    let river = money.rivers.get(&month).unwrap_or(&empty);
    let mut page = question.page(&format!("Money, {}, in {}", today.strftime("%Y-%m"), money.currency));
    let mut sums = vec![
        in_and_out(river),
        format!(
            "Net worth {}, {} this month",
            exact_text(money.net_worth),
            with_its_sign(money.month_change)
        ),
    ];
    let per_day = money
        .budget_left_per_day
        .map(|left| format!(", {} a day left in the budgets", exact_text(left.round_dp(2))));
    sums.push(format!(
        "{} of the month has passed{}",
        percent(money.month_passed),
        per_day.unwrap_or_default()
    ));
    sums.extend(uncounted(river));
    if let Some((day, _)) = money.oldest_count.zip(money.balances_are_old(today)) {
        sums.push(format!("At least one account was last counted on {day}, so sums may be off"));
    }
    page.part("", sums);
    page.some("Where it went", ["category", "categories"], by_spending(river), CATEGORIES);
    let before = money.months.iter().rev().skip(1).map(|flow| {
        let month = flow.month.strftime("%Y-%m");
        format!("{month}: {} in, {} out", exact_text(flow.income), exact_text(flow.spent))
    });
    page.some("Months before, in and out", ["month", "months"], before.collect(), MONTHS);
    let accounts = money.accounts.iter().map(|account| {
        let title = shortened(&account.title, 60);
        format!("{title}: {} {} (ref {})", exact_text(account.balance), account.currency, account.name)
    });
    page.some("Accounts", ["account", "accounts"], accounts.collect(), ACCOUNTS);
    let mut bills: Vec<_> = money.bills.iter().collect();
    bills.sort_by_key(|bill| bill.next);
    let bills = bills.into_iter().map(|bill| {
        let title = shortened(&bill.title, 60);
        format!(
            "{} {title}, {} {} (ref {})",
            bill.next,
            exact_text(bill.amount),
            bill.currency,
            bill.reference
        )
    });
    page.some("Next payments", ["payment", "payments"], bills.collect(), PAYMENTS);
    let entries = money.transactions.iter().map(entry_line).collect();
    page.some("Last entries", ["entry before them", "entries before them"], entries, ENTRIES);
    let earlier = month.yesterday().unwrap_or(month).strftime("%Y-%m").to_string();
    let category = river.categories.first();
    let category = category.map(|one| format!("One category: {}", question.how("money", &one.category)));
    let month = format!("One month: {}", question.how("money", &earlier));
    let narrower = std::iter::once(month).chain(category).collect::<Vec<_>>().join(". ");
    page.more = Some(match question.is_whole {
        true => narrower,
        false => format!("More: {}. {narrower}", question.how("money", "all")),
    });
    page
}

fn in_and_out(river: &River) -> String {
    let stays = river.income - river.spent;
    let rest = if stays < Decimal::ZERO { "more went out than came in, by" } else { "stays" };
    format!(
        "Came in {}, went out {}, {rest} {}",
        exact_text(river.income),
        exact_text(river.spent),
        exact_text(stays.abs())
    )
}

pub(super) fn money(question: &Question<'_>) -> Option<Page> {
    let Some(which) = question.which else { return Some(this_month(question)) };
    let slice = slice(question.snapshot, which)?;
    let money = &question.snapshot.money;
    let month = slice.month.strftime("%Y-%m");
    let empty = River::default();
    let river = money.rivers.get(&slice.month).unwrap_or(&empty);
    let entries = transactions_of(question.snapshot, &slice);
    let named = slice.category.as_deref().or_else(|| slice.only.as_ref().map(Only::name));
    let title = match named {
        Some(name) => format!("Money, {name}, {month}, in {}", money.currency),
        None => format!("Money, {month}, in {}", money.currency),
    };
    let mut page = question.page(&title);
    let spent_on =
        |river: &River, name: &str| river.categories.iter().find(|one| one.category == name).cloned();
    let mut sums = Vec::new();
    match &slice.category {
        Some(name) => {
            let now = spent_on(river, name).map_or_else(|| format!("{name}: 0"), |one| category_line(&one));
            sums.push(now);
            if slice.month == question.today().first_of_month() {
                let last = question.today().last_of_month();
                let left = days_left(days_between(question.today(), last));
                sums.push(format!("The month goes on, {left}"));
            }
        }
        None if slice.only.is_none() => sums.push(in_and_out(river)),
        None => {}
    }
    if slice.only.is_none() {
        sums.extend(uncounted(river));
    }
    page.part("", sums);
    match &slice.category {
        Some(name) => {
            let before = (1..=6).filter_map(|back| {
                let month = slice.month.saturating_sub(i32::from(back as u8).months());
                let spent = spent_on(money.rivers.get(&month)?, name).map_or(Decimal::ZERO, |one| one.spent);
                Some(format!("{}: {}", month.strftime("%Y-%m"), exact_text(spent)))
            });
            page.part("Months before", before.collect());
        }
        None if slice.only.is_some() => {}
        None => page.some("Where it went", ["category", "categories"], by_spending(river), 2 * CATEGORIES),
    }
    let count = match entries.len() {
        1 => "1 entry".to_owned(),
        count => format!("{count} entries"),
    };
    let first = entries.first().map(|one| question.caller.record("transaction", &one.reference));
    let lines = entries.into_iter().map(entry_line).collect();
    page.some(
        &format!("{count}, the newest first"),
        ["entry before them", "entries before them"],
        lines,
        ENTRIES_OF_A_QUESTION,
    );
    page.more = match question.is_whole {
        true => first.map(|first| format!("One entry in full: {first}")),
        false => Some(format!("More: {}", question.how("money", &format!("{which} all")))),
    };
    Some(page)
}
