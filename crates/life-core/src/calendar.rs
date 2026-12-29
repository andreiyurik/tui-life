use crate::capture::{day_from_text, several_days};
use crate::countdown::Countdown;
use crate::filter::DAYS_AHEAD;
use crate::goal::GoalNow;
use crate::layout::on_us_layout;
use crate::money::{Bill, amount_text};
use crate::occurrence::occurrence_ref;
use crate::repeat::weekday_named;
use crate::schema::MOST_DAYS_LONG;
use crate::series::days_between;
use crate::today::{Entry, EntryState, EntryType, Priority};
use jiff::civil::{Date, Weekday};
use jiff::{Span, ToSpan};
use serde::Serialize;
use std::collections::BTreeMap;

const YEAR_AHEAD: i64 = 366;
const TOLD_BACK: i64 = 7;
const TOLD_AHEAD: i64 = 60;
const MOST_DAYS_SHOWN: i64 = 92;
const MONTHS: &[&str] = &[
    "january",
    "february",
    "march",
    "april",
    "may",
    "june",
    "july",
    "august",
    "september",
    "october",
    "november",
    "december",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PlanKind {
    Countdown,
    Event,
    Deadline,
    Bill,
    Task,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Plan {
    pub kind: PlanKind,
    #[serde(rename = "ref")]
    pub reference: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_day: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub list: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub top: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    pub done: bool,
    pub expected: bool,
    #[serde(skip)]
    pub first_day: Date,
    #[serde(skip)]
    pub goal: Option<String>,
    #[serde(skip)]
    pub repeats: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Calendar {
    days: BTreeMap<Date, Vec<Plan>>,
}

impl Plan {
    pub fn fills_the_day(&self) -> bool {
        self.kind == PlanKind::Event && self.time.is_none() && !self.done
    }
}

impl Calendar {
    pub fn of(
        entries: &[Entry],
        bills: &[Bill],
        goals: &[GoalNow],
        countdowns: &[Countdown],
        today: Date,
    ) -> Self {
        let mut calendar = Self::default();
        let last = today.saturating_add(YEAR_AHEAD.days());
        for entry in entries {
            let kind = match entry.entry_type {
                EntryType::Event => PlanKind::Event,
                EntryType::Task => PlanKind::Task,
                EntryType::Note => continue,
            };
            if let Some(day) = entry.day.filter(|_| entry.state != EntryState::Dropped) {
                let plan = Plan {
                    kind,
                    until: entry.ends_at(),
                    reference: entry.reference.clone(),
                    text: entry.text.clone(),
                    time: entry.time.clone(),
                    minutes: entry.minutes,
                    last_day: entry.last_day,
                    list: entry.list.clone(),
                    top: entry.top,
                    priority: entry.priority,
                    done: entry.state == EntryState::Done,
                    expected: false,
                    first_day: day,
                    goal: entry.goal.clone(),
                    repeats: entry.comes_from_a_series(),
                };
                for other in entry.other_days(Date::MIN, last, today) {
                    let reference = occurrence_ref(&entry.reference, other);
                    let expected = other > today;
                    calendar.add(other, Plan { reference, expected, first_day: other, ..plan.clone() });
                }
                let further = entry.last_day.into_iter().flat_map(|last| following_days(day, last));
                for other in further {
                    calendar.add(other, plan.clone());
                }
                calendar.add(day, plan);
            }
        }
        for goal in goals {
            let deadline = due(PlanKind::Deadline, &goal.reference, goal.title.clone(), goal.due);
            calendar.add(goal.due, deadline);
        }
        for bill in bills {
            let text = format!("{}, {} {}", bill.title, amount_text(bill.amount), bill.currency);
            let first = due(PlanKind::Bill, &bill.reference, text, bill.next);
            for (index, day) in bill.dates().take_while(|day| *day <= last.max(bill.next)).enumerate() {
                calendar.add(day, Plan { expected: index > 0, first_day: day, ..first.clone() });
            }
        }
        for countdown in countdowns {
            for day in countdown.dates_between(Date::MIN, last.max(countdown.start())) {
                let text = countdown.label_on(day);
                calendar.add(day, due(PlanKind::Countdown, &countdown.reference, text, day));
            }
        }
        for plans in calendar.days.values_mut() {
            plans.sort_by(|one, other| rank(one).cmp(&rank(other)));
        }
        calendar
    }

    fn add(&mut self, day: Date, plan: Plan) {
        self.days.entry(day).or_default().push(plan);
    }

    pub fn on(&self, day: Date) -> &[Plan] {
        self.days.get(&day).map_or(&[], Vec::as_slice)
    }

    pub fn days(&self) -> impl Iterator<Item = (Date, &[Plan])> {
        self.days.iter().map(|(day, plans)| (*day, plans.as_slice()))
    }

    pub fn due_on(&self, day: Date) -> impl Iterator<Item = &Plan> {
        self.on(day).iter().filter(|plan| matches!(plan.kind, PlanKind::Bill | PlanKind::Deadline))
    }

    pub fn around(&self, today: Date) -> BTreeMap<Date, Vec<&Plan>> {
        let first = today.saturating_sub(TOLD_BACK.days());
        let last = today.saturating_add(TOLD_AHEAD.days());
        let is_told = |plan: &&Plan| !(plan.expected && plan.kind == PlanKind::Task);
        let days = self.days.range(first..=last);
        days.map(|(day, plans)| (*day, plans.iter().filter(is_told).collect::<Vec<_>>()))
            .filter(|(_, plans)| !plans.is_empty())
            .collect()
    }
}

fn following_days(first: Date, last: Date) -> impl Iterator<Item = Date> {
    first.series(1.day()).skip(1).take(MOST_DAYS_LONG as usize).take_while(move |day| *day <= last)
}

fn due(kind: PlanKind, reference: &str, text: String, day: Date) -> Plan {
    Plan {
        kind,
        reference: reference.to_owned(),
        text,
        time: None,
        until: None,
        minutes: None,
        last_day: None,
        list: None,
        top: false,
        priority: None,
        done: false,
        expected: false,
        first_day: day,
        goal: None,
        repeats: matches!(kind, PlanKind::Bill | PlanKind::Countdown),
    }
}

fn rank(plan: &Plan) -> (bool, PlanKind, bool, &str) {
    let comes_last = plan.expected && plan.kind == PlanKind::Task;
    (plan.done, plan.kind, comes_last, plan.time.as_deref().unwrap_or("99:99"))
}

pub fn day_to_go(typed: &str, shown: Date, today: Date) -> Option<Date> {
    let typed = typed.trim().to_lowercase();
    read_day(&typed, shown, today).or_else(|| read_day(&on_us_layout(&typed), shown, today))
}

pub fn period_from_text(typed: &str, today: Date) -> Option<(Date, Date)> {
    let typed = typed.trim().to_lowercase();
    let period = match typed.as_str() {
        "next" => Some((today, today.saturating_add(DAYS_AHEAD.days()))),
        typed if typed.len() == 7 => {
            let first = format!("{typed}-01").parse::<Date>().ok();
            first.map(|first| (first, first.last_of_month()))
        }
        typed => match typed.split_once("..") {
            Some((first, last)) => several_days(typed, today).or_else(|| {
                let (first, last) = (day_to_go(first, today, today)?, day_to_go(last, today, today)?);
                Some((first, last))
            }),
            None => day_to_go(typed, today, today).map(|day| (day, day)),
        },
    };
    period.filter(|(first, last)| first <= last && days_between(*first, *last) < MOST_DAYS_SHOWN)
}

fn read_day(typed: &str, shown: Date, today: Date) -> Option<Date> {
    if let Some(day) = day_from_text(typed, today) {
        return Some(day);
    }
    if typed == "yesterday" {
        return today.yesterday().ok();
    }
    if let Some(name) = typed.strip_prefix("next ") {
        return next_named(name.trim(), today);
    }
    if let Some(count) = typed.strip_prefix(['+', '-']) {
        let days = Span::new().try_days(count.parse::<i64>().ok()?).ok()?;
        return if typed.starts_with('+') { today.checked_add(days) } else { today.checked_sub(days) }.ok();
    }
    if let Ok(number) = typed.parse::<i8>() {
        return Date::new(shown.year(), shown.month(), number).ok();
    }
    if typed.len() == 7
        && let Ok(first) = format!("{typed}-01").parse()
    {
        return Some(first);
    }
    let words: Vec<&str> = typed.split_whitespace().collect();
    let (month, day, year) = match words.as_slice() {
        [month] => (month_named(month)?, 1, None),
        [one, other] => match (month_named(one), month_named(other)) {
            (Some(month), None) if other.len() == 4 => (month, 1, Some(other.parse().ok()?)),
            (Some(month), None) => (month, other.parse().ok()?, None),
            (None, Some(month)) => (month, one.parse().ok()?, None),
            _ => return None,
        },
        [day, month, year] => (month_named(month)?, day.parse().ok()?, Some(year.parse().ok()?)),
        _ => return None,
    };
    if let Some(year) = year {
        return Date::new(year, month, day).ok();
    }
    let in_year = |year: i16| Date::new(year, month, day).ok();
    in_year(today.year()).filter(|day| *day >= today).or_else(|| in_year(today.year().checked_add(1)?))
}

fn next_named(name: &str, today: Date) -> Option<Date> {
    match name {
        "week" => today.nth_weekday(1, Weekday::Monday).ok(),
        "month" => Some(today.first_of_month().saturating_add(1.month())),
        name => weekday_named(name).and_then(|weekday| today.nth_weekday(1, weekday).ok()),
    }
}

pub(crate) fn month_named(word: &str) -> Option<i8> {
    let place = MONTHS.iter().position(|month| word.len() >= 3 && month.starts_with(word))?;
    i8::try_from(place + 1).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Author, Change, Snapshot, Store, fields};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn calendar(changes: Vec<Change>) -> Calendar {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        store.commit(Author::Me, changes).unwrap();
        Snapshot::of(&store, TODAY, TODAY).calendar
    }

    fn entry(kind: &str, text: &str, day: &str, state: &str) -> Change {
        Change::create("entry", fields! { "type": kind, "text": text, "day": day, "state": state })
    }

    #[test]
    fn a_day_joins_events_deadlines_payments_and_tasks_with_finished_ones_last() {
        let calendar = calendar(vec![
            entry("task", "Finished", "2026-12-30", "done"),
            entry("task", "Write", "2026-12-30", "open"),
            entry("note", "An idea", "2026-12-30", "open"),
            entry("task", "Given up", "2026-12-30", "dropped"),
            entry("event", "Dentist", "2026-12-30", "open"),
            Change::create(
                "goal",
                fields! {
                    "title": "Run", "measure": "run", "start": 0, "target": 5, "begin": "2026-12-01",
                    "due": "2026-12-30", "state": "active",
                },
            ),
            Change::create(
                "bill",
                fields! {
                    "title": "Rent", "amount": "800", "currency": "USD", "every": "month",
                    "next": "2026-12-30", "state": "active",
                },
            ),
        ]);
        let texts: Vec<&str> =
            calendar.on(date(2026, 12, 30)).iter().map(|plan| plan.text.as_str()).collect();
        assert_eq!(texts, ["Dentist", "Run", "Rent, 800 USD", "Write", "Finished"]);
        assert_eq!(calendar.due_on(date(2026, 12, 30)).count(), 2);
        assert!(calendar.on(date(2026, 12, 29)).is_empty());
    }

    #[test]
    fn a_monthly_payment_is_expected_for_a_year_and_keeps_its_day() {
        let calendar = calendar(vec![Change::create(
            "bill",
            fields! {
                "title": "Rent", "amount": "800", "currency": "USD", "every": "month",
                "next": "2026-12-31", "state": "active",
            },
        )]);
        let is_expected = |day: Date| calendar.on(day).first().map(|plan| plan.expected);
        assert_eq!(is_expected(date(2026, 12, 31)), Some(false));
        assert_eq!(is_expected(date(2027, 2, 28)), Some(true));
        assert_eq!(is_expected(date(2027, 3, 31)), Some(true));
        assert_eq!(is_expected(date(2028, 1, 31)), None);
        assert_eq!(calendar.around(TODAY).len(), 2);
    }

    #[test]
    fn a_day_to_go_to_is_typed_in_many_ways_and_on_both_layouts() {
        let shown = date(2027, 2, 10);
        for (typed, day) in [
            ("today", TODAY),
            ("yesterday", date(2026, 12, 26)),
            ("next friday", date(2027, 1, 1)),
            ("next week", date(2026, 12, 28)),
            ("next month", date(2027, 1, 1)),
            ("fri", date(2027, 1, 1)),
            ("акш", date(2027, 1, 1)),
            ("+10", date(2027, 1, 6)),
            ("-7", date(2026, 12, 20)),
            ("15", date(2027, 2, 15)),
            ("01-15", date(2027, 1, 15)),
            ("2027-03", date(2027, 3, 1)),
            ("2025-05-09", date(2025, 5, 9)),
            ("march", date(2027, 3, 1)),
            ("15 Jan", date(2027, 1, 15)),
            ("jan 15", date(2027, 1, 15)),
            ("dec 28", date(2026, 12, 28)),
            ("jun 2028", date(2028, 6, 1)),
            ("9 may 2025", date(2025, 5, 9)),
        ] {
            assert_eq!(day_to_go(typed, shown, TODAY), Some(day), "{typed}");
        }
        for typed in ["", "31", "soon", "0", "+", "+99999999999", "feb 30", "ma 5", "1 2 3 4"] {
            assert_eq!(day_to_go(typed, shown, TODAY), None, "{typed}");
        }
    }
}
