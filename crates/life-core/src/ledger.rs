use crate::money::{AccountBook, AccountType, Book, Step, Transaction, TransactionType, UNSORTED};
use jiff::civil::Date;
use std::fmt::Write;

pub fn hledger_journal(book: &Book) -> String {
    let mut journal = String::new();
    for ((currency, to), values) in &book.rates {
        for (day, value) in values {
            let _ = writeln!(journal, "P {day} {currency} {value} {to}");
        }
    }
    for account in &book.accounts {
        if let Some((first, _, _)) = account.steps.first()
            && !account.opening.is_zero()
        {
            let _ = write!(
                journal,
                "\n{first} * Opening balance\n    {}  {} {}\n    equity:opening\n",
                path(account),
                account.opening,
                account.currency
            );
        }
    }
    let mut lines: Vec<(Date, &crate::clock::Stamp, String)> = Vec::new();
    for (stamp, transaction) in &book.transactions {
        lines.push((transaction.day, stamp, transaction_lines(book, transaction)));
    }
    for account in &book.accounts {
        for (day, stamp, step) in &account.steps {
            if let Step::Becomes(amount) = step {
                let text = format!(
                    "\n{day} * Counted balance\n    {}  = {amount} {}\n    equity:untracked\n",
                    path(account),
                    account.currency
                );
                lines.push((*day, stamp, text));
            }
        }
    }
    lines.sort_by(|left, right| (left.0, left.1).cmp(&(right.0, right.1)));
    journal.extend(lines.into_iter().map(|(_, _, text)| text));
    journal
}

fn path(account: &AccountBook) -> String {
    match account.account_type {
        AccountType::Debt => format!("liabilities:{}", account.name),
        kind => format!("assets:{}:{}", kind.name(), account.name),
    }
}

fn transaction_lines(book: &Book, transaction: &Transaction) -> String {
    let category = transaction.category.as_deref().unwrap_or(UNSORTED);
    let moves = book.moves(transaction);
    let place = |name: Option<&String>| {
        name.and_then(|name| book.account(name))
            .filter(|account| moves.iter().any(|(moved, _)| *moved == account.name))
            .map_or_else(|| "equity:no-account".to_owned(), path)
    };
    let (source, target) = match transaction.transaction_type {
        TransactionType::Expense => (place(transaction.account.as_ref()), format!("expenses:{category}")),
        TransactionType::Income => (format!("income:{category}"), place(transaction.account.as_ref())),
        TransactionType::Transfer => (place(transaction.account.as_ref()), place(transaction.to.as_ref())),
    };
    let whole = format!("{} {}", transaction.amount, transaction.currency);
    let mut text = format!("\n{} * {}\n", transaction.day, transaction.text.replace([';', '|'], ","));
    for (account_path, sign) in [(source, "-"), (target, "")] {
        let own = moves
            .iter()
            .find(|(name, _)| book.account(name).is_some_and(|account| path(account) == account_path));
        let line = match own.and_then(|(name, amount)| Some((amount, &book.account(name)?.currency))) {
            Some((amount, currency)) if *currency != transaction.currency => {
                format!("{amount} {currency} @@ {whole}")
            }
            _ => format!("{sign}{whole}"),
        };
        let _ = writeln!(text, "    {account_path}  {line}");
    }
    text
}
