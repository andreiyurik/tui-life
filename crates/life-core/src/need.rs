use crate::goal::GoalNow;
use crate::health::Health;
use crate::money::{Every, Money, amount_text, capitalized};
use crate::project::{Projects, Stage};
use crate::review::Review;
use crate::series::days_between;
use jiff::civil::Date;
use serde::Serialize;

const BILL_NOTICE_DAYS: i64 = 3;
const DEADLINE_NOTICE_DAYS: i64 = 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum NeedType {
    Bill,
    Deadline,
    Ask,
    Review,
    Tape,
    Weigh,
    Balances,
    Rate,
    Budget,
    Behind,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Need {
    #[serde(rename = "type")]
    pub need_type: NeedType,
    pub about: String,
    pub text: String,
}

impl Need {
    fn new(need_type: NeedType, about: impl Into<String>, text: String) -> Self {
        Self { need_type, about: about.into(), text }
    }

    pub fn deserves_notification(&self) -> bool {
        matches!(
            self.need_type,
            NeedType::Bill
                | NeedType::Deadline
                | NeedType::Ask
                | NeedType::Review
                | NeedType::Tape
                | NeedType::Balances
        )
    }
}

pub fn needs(
    goals: &[GoalNow],
    projects: &Projects,
    health: &Health,
    money: &Money,
    review: &Review,
    today: Date,
) -> Vec<Need> {
    let mut needs = Vec::new();
    for bill in &money.bills {
        let days = days_between(today, bill.next);
        if days <= BILL_NOTICE_DAYS {
            let when = match days {
                0 => "is due today".to_owned(),
                1 => "is due tomorrow".to_owned(),
                2.. => format!("is due in {days} days"),
                _ => format!("was due {} ago", counted(-days, "day")),
            };
            let text = format!("{} {when}, {} {}", bill.title, amount_text(bill.amount), bill.currency);
            needs.push(Need::new(NeedType::Bill, &bill.reference, text));
        }
    }
    for goal in goals.iter().filter(|goal| goal.days_left <= DEADLINE_NOTICE_DAYS && !goal.is_reached()) {
        let text = match goal.days_left {
            0 => format!("{} ends today", goal.title),
            1.. => format!("{} ends in {}", goal.title, counted(goal.days_left, "day")),
            _ => format!("{} ended {} ago", goal.title, counted(-goal.days_left, "day")),
        };
        needs.push(Need::new(NeedType::Deadline, &goal.reference, text));
    }
    for project in projects.in_stage(Some(Stage::Waiting)) {
        let ask_on = project.ask_on.filter(|ask_on| *ask_on <= today);
        if let (Some(ask_on), Some(waiting_for)) = (ask_on, &project.waiting_for) {
            let late = days_between(ask_on, today);
            let late = if late > 0 { format!(", {} late", counted(late, "day")) } else { String::new() };
            let text = format!("Ask again{late}: {}, {waiting_for}", project.title);
            needs.push(Need::new(NeedType::Ask, &project.list, text));
        }
    }
    if review.is_due {
        let text = "Look back at the week, 5 minutes".to_owned();
        needs.push(Need::new(NeedType::Review, review.week.to_string(), text));
    }
    let names = health.tape_to_measure(today);
    if let Some(days) = health.days_since_tape(today).filter(|_| !names.is_empty()) {
        let text = format!("Measure {}, last {} ago", tape_places(&names), counted(days, "day"));
        needs.push(Need::new(NeedType::Tape, names.first().copied().unwrap_or_default(), text));
    }
    if let Some(days) =
        health.weigh_due.filter(|due| *due <= today).and_then(|_| health.days_since_weighing(today))
    {
        let text = format!("Weigh yourself, last {} ago", counted(days, "day"));
        needs.push(Need::new(NeedType::Weigh, "weight", text));
    }
    if let Some(days) = money.balances_are_old(today) {
        let text = format!("Update balances, {days} days old");
        needs.push(Need::new(NeedType::Balances, "", text));
    }
    for currency in &money.without_rate {
        let text = format!(
            "{currency} is not counted: add rate {} <price in {}>",
            currency.to_lowercase(),
            money.currency
        );
        needs.push(Need::new(NeedType::Rate, currency, text));
    }
    for category in money.categories.iter().filter(|category| category.is_over()) {
        let over = category.spent - category.budget.unwrap_or_default();
        let name = capitalized(&category.category);
        let text = format!("{name} is {} {} over budget", amount_text(over), money.currency);
        needs.push(Need::new(NeedType::Budget, &category.category, text));
    }
    for goal in goals.iter().filter(|goal| !goal.on_track() && goal.days_left > DEADLINE_NOTICE_DAYS) {
        let text = format!("{} is behind its pace", goal.title);
        needs.push(Need::new(NeedType::Behind, &goal.reference, text));
    }
    needs
}

pub fn counted(count: i64, noun: &str) -> String {
    if count == 1 { format!("1 {noun}") } else { format!("{count} {noun}s") }
}

fn tape_places(names: &[&str]) -> String {
    match names {
        [one] => (*one).to_owned(),
        [first, second] => format!("{first} and {second}"),
        _ => "your body".to_owned(),
    }
}

pub fn every_text(every: Every) -> &'static str {
    match every {
        Every::Week => "every week",
        Every::Month => "every month",
        Every::Year => "every year",
    }
}
