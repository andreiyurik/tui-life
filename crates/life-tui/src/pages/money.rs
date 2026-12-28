use super::{TWO_COLUMNS_FROM, side_by_side, stacked};
use crate::canvas::{Area, Canvas, Ink};
use crate::chart::{self, Plot};
use crate::list::{self, Item};
use crate::panel::{PANEL_FRAME, big_number, compact, panel, told_fact};
use crate::screen::{RowId, Screen};
use jiff::ToSpan;
use life_core::money::{
    AccountNow, Bill, CategoryNow, Transaction, TransactionType, amount_text, capitalized, plain,
};
use life_core::need::every_text;
use life_core::series::days_between;
use life_core::text::signed_amount;
use rust_decimal::Decimal;

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if screen.rows().is_empty() {
        paint_start(canvas, area);
        return;
    }
    if area.width < TWO_COLUMNS_FROM {
        paint_one_list(canvas, area, screen);
        return;
    }
    let top_height = if area.height >= 28 { (area.height * 2 / 5).min(26) } else { 0 };
    let [top, bottom] = stacked(area, [top_height, area.height]);
    if top_height > 0 {
        let [worth, flow] = side_by_side(top, [58, 42]);
        paint_worth(canvas, worth, screen);
        paint_flow(canvas, flow, screen);
    }
    let [accounts, budget, right] = side_by_side(bottom, [34, 32, 34]);
    paint_accounts(canvas, accounts, screen);
    paint_budget(canvas, budget, screen);
    let bills = (screen.data.money.bills.len().max(1) as i32 + PANEL_FRAME).min(right.height / 2);
    let [bills, recent] = stacked(right, [bills, right.height]);
    paint_bills(canvas, bills, screen);
    paint_recent(canvas, recent, screen);
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area) {
    let inner = panel(canvas, area, "Money", "", false);
    let mut y = inner.y;
    for (label, text) in [
        ("1", "Tell Life what you have now. Press a and type balance bank 1200 usd, then the next account."),
        ("", "Once a month is enough: type the new balances and Life shows where the money went."),
        ("2", "Optional: coffee 4 usd #food for spending, +2500 usd salary for income."),
        ("3", "Optional: budget food 400 usd and bill Rent 800 usd monthly @01-05."),
    ] {
        y = told_fact(canvas, inner, y, label, text) + 1;
    }
}

fn paint_worth(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let money = &screen.data.money;
    let today = screen.data.today.day;
    let inner = panel(canvas, area, "Net worth", "last 12 months", false);
    let palette = canvas.palette;
    let after = big_number(
        canvas,
        inner.x,
        inner.y,
        &amount_text(money.net_worth),
        palette.bright,
        palette.bright.mix(palette.accent, 0.55),
    ) + 1;
    canvas.text(after, inner.y + 2, &money.currency, Ink::new(palette.muted));
    let color = if money.month_change < Decimal::ZERO { palette.warn } else { palette.good };
    let change = format!("{} this month", signed_amount(money.month_change));
    if after + 5 + canvas.width_of(&change) <= inner.right() {
        canvas.right(inner.right(), inner.y, &change, Ink::new(color));
        let year = money.history.first().map(|(_, first)| plain(money.net_worth) - first).unwrap_or_default();
        let since = money.history.first().map(|(day, _)| day.strftime("%B").to_string()).unwrap_or_default();
        let year = Decimal::from_f64_retain(year.round()).unwrap_or_default();
        let text = format!("{} since {since}", signed_amount(year));
        canvas.right(inner.right(), inner.y + 1, &text, Ink::new(palette.muted));
    }
    let from = money.history.first().map_or_else(|| today.saturating_sub(30.days()), |(day, _)| *day);
    let chart = Area::new(inner.x, inner.y + 4, inner.width, inner.height - 4);
    let plot = Plot { points: &money.history, from, to: today, guide: None, level: None, color };
    chart::labelled_trend(canvas, chart, &plot, |value| {
        compact(Decimal::from_f64_retain(value).unwrap_or_default())
    });
}

fn paint_flow(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let money = &screen.data.money;
    let inner = panel(canvas, area, "In and out", "by month", false);
    let palette = canvas.palette;
    if let Some(month) = money.this_month() {
        let x = canvas.text(inner.x, inner.y, "■ ", Ink::new(palette.good));
        let x =
            canvas.text(x, inner.y, &format!("{} in", amount_text(month.income)), Ink::new(palette.text)) + 3;
        let x = canvas.text(x, inner.y, "■ ", Ink::new(palette.warn));
        canvas.text(x, inner.y, &format!("{} out", amount_text(month.spent)), Ink::new(palette.text));
        let kept = month.income - month.spent;
        let text = if kept < Decimal::ZERO { "more out than in this month" } else { "kept this month" };
        let text = format!("{} {} {text}", amount_text(kept.abs()), money.currency);
        canvas.text(inner.x, inner.y + 1, &canvas.fit(&text, inner.width), Ink::new(palette.muted));
    }
    let chart = Area::new(inner.x, inner.y + 3, inner.width, inner.height - 3);
    chart::month_columns(canvas, chart, &money.months);
}

fn account_items(screen: &Screen) -> Vec<Item<'_>> {
    let accounts = screen.data.money.accounts.iter();
    accounts
        .map(|account| {
            Item::row(RowId::Account(account.name.clone()), move |canvas, line| {
                paint_account(canvas, line, account);
            })
        })
        .collect()
}

fn paint_account(canvas: &mut Canvas<'_, '_>, line: Area, account: &AccountNow) {
    let palette = canvas.palette;
    let color = if account.balance < Decimal::ZERO { palette.warn } else { palette.bright };
    let end = canvas.right(line.right(), line.y, &account.currency, Ink::new(palette.muted)) - 1;
    let end = canvas.right(end, line.y, &amount_text(account.balance), Ink::new(color)) - 2;
    let x =
        canvas.text(line.x, line.y, &canvas.fit(&account.title, end - line.x), Ink::new(palette.text)) + 2;
    let kind = account.account_type.name();
    if x + canvas.width_of(kind) <= end && !account.title.to_lowercase().contains(kind) {
        canvas.text(x, line.y, kind, Ink::new(palette.muted).italic());
    }
}

fn paint_accounts(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Account(_)));
    let inner = panel(canvas, area, "Accounts", "Space: new balance", is_active);
    let mut items = account_items(screen);
    if items.is_empty() {
        items.push(Item::Heading("Press a: balance bank 1200 usd".to_owned()));
    }
    let today = screen.data.today.day;
    if let Some(day) = screen.data.money.oldest_count {
        let days = days_between(day, today);
        let text =
            if days == 0 { "All counted today".to_owned() } else { format!("Oldest count: {days} days ago") };
        items.extend([Item::Gap, Item::Heading(text)]);
    }
    list::paint(canvas, inner, screen, &items);
}

fn budget_items(screen: &Screen, has_room: bool) -> Vec<Item<'_>> {
    let money = &screen.data.money;
    let mut items: Vec<Item<'_>> = Vec::new();
    for category in &money.categories {
        let id = RowId::Budget(category.category.clone());
        let height = if category.budget.is_some() && has_room { 2 } else { 1 };
        items.push(Item::tall(id, height, move |canvas, line| {
            paint_category(canvas, line, category, money.month_passed);
        }));
    }
    items
}

fn paint_category(canvas: &mut Canvas<'_, '_>, line: Area, category: &CategoryNow, month_passed: f64) {
    let palette = canvas.palette;
    let name = capitalized(&category.category);
    let Some(budget) = category.budget else {
        let end =
            canvas.right(line.right(), line.y, &amount_text(category.spent), Ink::new(palette.text)) - 2;
        canvas.text(line.x, line.y, &canvas.fit(&name, end - line.x), Ink::new(palette.muted));
        return;
    };
    let share = plain(category.spent) / plain(budget);
    let color = match share {
        _ if category.is_over() => palette.warn,
        _ if share > month_passed + 0.1 => palette.warn,
        _ => palette.good,
    };
    let of = format!(" of {}", amount_text(budget));
    let end = canvas.right(line.right(), line.y, &of, Ink::new(palette.muted));
    let end = canvas.right(end, line.y, &amount_text(category.spent), Ink::new(color)) - 2;
    canvas.text(line.x, line.y, &canvas.fit(&name, end - line.x), Ink::new(palette.text));
    if line.height > 1 {
        let bar = Area::new(line.x, line.y + 1, line.width, 1);
        canvas.bar(bar, share, Some(month_passed), color);
    }
}

pub fn paint_budget(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let money = &screen.data.money;
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Budget(_)));
    let left = money.budget_left_per_day.map(|left| format!("{} a day left", amount_text(left.round_dp(0))));
    let title = screen.data.today.day.strftime("Spent in %B").to_string();
    let inner = panel(canvas, area, &title, &left.unwrap_or_default(), is_active);
    let mut items = budget_items(screen, true);
    if list::height(&items) > inner.height {
        items = budget_items(screen, false);
    }
    if items.is_empty() {
        items.push(Item::Heading("Press a: budget food 400 usd".to_owned()));
    }
    if money.untracked > Decimal::ZERO {
        let text = format!("{} {} not written down", amount_text(money.untracked), money.currency);
        items.extend([Item::Gap, Item::Heading(text)]);
    }
    list::paint(canvas, inner, screen, &items);
}

fn bill_items(screen: &Screen) -> Vec<Item<'_>> {
    let today = screen.data.today.day;
    let bills = screen.data.money.bills.iter();
    bills
        .map(|bill| {
            Item::row(RowId::Bill(bill.reference.clone()), move |canvas, line| {
                paint_bill(canvas, line, bill, days_between(today, bill.next));
            })
        })
        .collect()
}

fn paint_bill(canvas: &mut Canvas<'_, '_>, line: Area, bill: &Bill, days: i64) {
    let palette = canvas.palette;
    let color = if days <= 3 { palette.warn } else { palette.muted };
    canvas.text(line.x, line.y, &bill.next.strftime("%-d %b").to_string(), Ink::new(color));
    let amount = format!("{} {}", amount_text(bill.amount), bill.currency);
    let end = canvas.right(line.right(), line.y, &amount, Ink::new(palette.text)) - 2;
    let x = line.x + 8;
    let x = canvas.text(x, line.y, &canvas.fit(&bill.title, end - x), Ink::new(palette.text)) + 2;
    let every = every_text(bill.every);
    if x + canvas.width_of(every) <= end {
        canvas.text(x, line.y, every, Ink::new(palette.muted).italic());
    }
}

fn paint_bills(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Bill(_)));
    let inner = panel(canvas, area, "Coming payments", "Space: paid", is_active);
    let mut items = bill_items(screen);
    if items.is_empty() {
        items.push(Item::Heading("Press a: bill Rent 800 usd @01-05".to_owned()));
    }
    list::paint(canvas, inner, screen, &items);
}

fn recent_items(screen: &Screen) -> Vec<Item<'_>> {
    let recent = screen.data.money.recent.iter();
    recent
        .map(|transaction| {
            Item::row(RowId::Transaction(transaction.reference.clone()), move |canvas, line| {
                paint_transaction(canvas, line, transaction);
            })
        })
        .collect()
}

fn paint_transaction(canvas: &mut Canvas<'_, '_>, line: Area, transaction: &Transaction) {
    let palette = canvas.palette;
    canvas.text(line.x, line.y, &transaction.day.strftime("%-d %b").to_string(), Ink::new(palette.muted));
    let (sign, color) = match transaction.transaction_type {
        TransactionType::Income => ("+", palette.good),
        TransactionType::Expense => ("", palette.text),
        TransactionType::Transfer => ("", palette.muted),
    };
    let amount = format!("{sign}{} {}", amount_text(transaction.amount), transaction.currency);
    let end = canvas.right(line.right(), line.y, &amount, Ink::new(color)) - 2;
    let x = line.x + 8;
    let x = canvas.text(x, line.y, &canvas.fit(&transaction.text, end - x), Ink::new(palette.text)) + 2;
    if let Some(category) = &transaction.category
        && x + canvas.width_of(category) <= end
    {
        canvas.text(x, line.y, category, Ink::new(palette.muted).italic());
    }
}

fn paint_recent(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_active = screen.is_pane_active(|id| matches!(id, RowId::Transaction(_)));
    let inner = panel(canvas, area, "Latest", "", is_active);
    let mut items = recent_items(screen);
    if items.is_empty() {
        items.push(Item::Heading("Press a: coffee 4 usd #food".to_owned()));
    }
    list::paint(canvas, inner, screen, &items);
}

fn paint_one_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let money = &screen.data.money;
    let worth = format!("{} {}", amount_text(money.net_worth), money.currency);
    let inner = panel(canvas, area, "Money", &worth, true);
    let mut items = Vec::new();
    for (title, rows) in [
        ("Accounts", account_items(screen)),
        ("Spent this month", budget_items(screen, false)),
        ("Coming payments", bill_items(screen)),
        ("Latest", recent_items(screen)),
    ] {
        if !rows.is_empty() {
            if !items.is_empty() {
                items.push(Item::Gap);
            }
            items.push(Item::Heading(title.to_owned()));
            items.extend(rows);
        }
    }
    list::paint(canvas, inner, screen, &items);
}
