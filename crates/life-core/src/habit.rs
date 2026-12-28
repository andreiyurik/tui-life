use crate::clock::Stamp;
use crate::event::Change;
use crate::fields;
use crate::rank;
use crate::schema::minutes_from_text;
use crate::store::{Record, Store};
use crate::text::value_text;
use jiff::ToSpan;
use jiff::civil::{Date, DateTime};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

const SMOOTHING_DAYS: f64 = 13.0;
const RECENT_DAYS: i64 = 14;
const MOST_COUNTED_ONE_BY_ONE: f64 = 12.0;
const ALMOST_NOTHING: f64 = 1e-6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HabitState {
    Active,
    Paused,
    Archived,
}

impl HabitState {
    pub fn name(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Paused => "paused",
            Self::Archived => "archived",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PartOfDay {
    Morning,
    Afternoon,
    Evening,
}

impl PartOfDay {
    pub const ALL: [Self; 3] = [Self::Morning, Self::Afternoon, Self::Evening];

    pub fn name(self) -> &'static str {
        match self {
            Self::Morning => "morning",
            Self::Afternoon => "afternoon",
            Self::Evening => "evening",
        }
    }

    pub fn title(part: Option<Self>) -> &'static str {
        match part {
            Some(Self::Morning) => "Morning",
            Some(Self::Afternoon) => "Afternoon",
            Some(Self::Evening) => "Evening",
            None => "Any time",
        }
    }

    pub fn read(text: &str) -> Option<Self> {
        let text = text.trim().to_lowercase();
        let text =
            ["in the ", "every ", "at "].iter().find_map(|start| text.strip_prefix(start)).unwrap_or(&text);
        Self::ALL.into_iter().find(|part| text.strip_suffix('s').unwrap_or(text) == part.name())
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct HabitRecord {
    title: String,
    per_week: f64,
    since: Date,
    state: HabitState,
    cue: Option<String>,
    goal: Option<String>,
    amount: Option<f64>,
    unit: Option<String>,
    portion: Option<f64>,
    part_of_day: Option<PartOfDay>,
    #[serde(default)]
    remind: Vec<String>,
    snooze: Option<DateTime>,
    #[serde(default)]
    order: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Check {
    habit: String,
    day: Date,
    done: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Portion {
    habit: String,
    day: Date,
    amount: f64,
    of: Option<f64>,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct FocusOnHabit {
    habit: Option<String>,
    day: Date,
    minutes: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DailyAmount {
    pub amount: f64,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub unit: String,
    pub portion: f64,
}

pub fn minutes_in(unit: &str) -> Option<f64> {
    match unit.to_lowercase().trim_end_matches('.') {
        "min" | "mins" | "minute" | "minutes" => Some(1.0),
        "h" | "hr" | "hrs" | "hour" | "hours" => Some(60.0),
        _ => None,
    }
}

pub fn one_of(unit: &str) -> &str {
    let with_two_letters = ["sses", "xes", "ches", "shes"].iter().any(|ending| unit.ends_with(ending));
    match unit {
        _ if with_two_letters => &unit[..unit.len() - 2],
        _ if unit.ends_with("ss") => unit,
        _ => unit.strip_suffix('s').unwrap_or(unit),
    }
}

impl DailyAmount {
    pub fn new(amount: f64, unit: &str, portion: Option<f64>) -> Self {
        let is_done_at_once = minutes_in(unit).is_some() || amount > MOST_COUNTED_ONE_BY_ONE;
        let usual = if is_done_at_once { amount } else { amount.min(1.0) };
        Self { amount, unit: unit.to_owned(), portion: portion.unwrap_or(usual) }
    }

    pub fn is_done_at_once(&self) -> bool {
        self.portion >= self.amount
    }

    pub fn counts_time(&self) -> bool {
        minutes_in(&self.unit).is_some()
    }

    fn of_minutes(&self, minutes: u32) -> Option<f64> {
        Some(f64::from(minutes) / minutes_in(&self.unit)?)
    }

    pub fn in_minutes(&self) -> Option<u32> {
        Some((self.amount * minutes_in(&self.unit)?).round() as u32)
    }

    pub fn told(&self) -> String {
        value_text(self.amount, &self.unit)
    }

    pub fn told_part(&self, part: f64) -> String {
        value_text(part, if part == 1.0 { one_of(&self.unit) } else { &self.unit })
    }

    pub fn progress(&self, day: HabitDay) -> String {
        format!("{} {}", day.progress(self), self.unit).trim_end().to_owned()
    }

    pub fn read(&self, text: &str) -> Option<f64> {
        let text = text.trim();
        let is_digit = |character: char| character.is_ascii_digit() || matches!(character, '.' | ',');
        let digits = text.find(|character| !is_digit(character)).unwrap_or(text.len());
        let (count, unit) = text.split_at(digits);
        let count = count.replace(',', ".").parse::<f64>().ok().filter(|count| count.is_finite())?;
        let unit = unit.trim();
        if unit.is_empty() || !self.counts_time() || unit.eq_ignore_ascii_case(&self.unit) {
            return Some(count);
        }
        self.of_minutes(minutes_from_text(text)?)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct HabitDay {
    pub amount: f64,
    pub of: f64,
    pub share: f64,
}

impl HabitDay {
    const WHOLE: Self = Self { amount: 0.0, of: 0.0, share: 1.0 };

    pub fn is_done(self) -> bool {
        self.share >= 1.0
    }

    pub fn is_partly_done(self) -> bool {
        self.share > 0.0 && !self.is_done()
    }

    fn progress(self, daily: &DailyAmount) -> String {
        let of = if self.of > 0.0 { self.of } else { daily.amount };
        format!("{}/{}", value_text(self.amount, ""), value_text(of, ""))
    }
}

#[derive(Clone, Debug, PartialEq)]
enum Source {
    Check,
    Portion(String),
    Focus,
}

#[derive(Clone, Debug, PartialEq)]
struct Addition {
    at: Stamp,
    source: Source,
    amount: f64,
    of: Option<f64>,
}

type DaysOfHabits = BTreeMap<String, BTreeMap<Date, Vec<Addition>>>;

fn additions(store: &Store, only: Option<(&str, Date)>) -> DaysOfHabits {
    let mut found = DaysOfHabits::new();
    let is_wanted = |habit: &str, day: Date| only.is_none_or(|wanted| wanted == (habit, day));
    let mut add = |habit: String, day: Date, addition: Addition| {
        if is_wanted(&habit, day) {
            found.entry(habit).or_default().entry(day).or_default().push(addition);
        }
    };
    for record in store.records("check") {
        if let Some(Check { habit, day, done: true }) = record.read() {
            add(
                habit,
                day,
                Addition { at: record.changed.clone(), source: Source::Check, amount: 0.0, of: None },
            );
        }
    }
    for record in store.records("portion") {
        if let Some(Portion { habit, day, amount, of }) = record.read() {
            let source = Source::Portion(record.reference.clone());
            add(habit, day, Addition { at: record.created.clone(), source, amount, of });
        }
    }
    for record in store.records("focus") {
        if let Some(FocusOnHabit { habit: Some(habit), day, minutes }) = record.read() {
            let amount = f64::from(minutes);
            add(habit, day, Addition { at: record.created.clone(), source: Source::Focus, amount, of: None });
        }
    }
    for additions in found.values_mut().flat_map(BTreeMap::values_mut) {
        additions.sort_by(|one, other| one.at.cmp(&other.at));
    }
    found
}

fn day_of(additions: &[Addition], daily: Option<&DailyAmount>, is_today: bool) -> HabitDay {
    let now = daily.map(|daily| daily.amount);
    let then = additions.iter().rev().find_map(|addition| addition.of);
    let of = if is_today { now.or(then) } else { then.or(now) };
    let Some(of) = of else {
        let is_checked = additions.iter().any(|addition| addition.source == Source::Check);
        return if is_checked { HabitDay::WHOLE } else { HabitDay::default() };
    };
    let amount_of = |addition: &Addition| match addition.source {
        Source::Check => 0.0,
        Source::Portion(_) => addition.amount,
        Source::Focus => daily.and_then(|daily| daily.of_minutes(addition.amount as u32)).unwrap_or_default(),
    };
    let counted: f64 = additions.iter().map(amount_of).sum();
    let by_hand = additions.iter().fold(0.0, |sum: f64, addition| match addition.source {
        Source::Check => sum.max(of),
        Source::Portion(_) => sum + addition.amount,
        Source::Focus => sum,
    });
    let amount = counted.max(by_hand);
    let share = if amount + ALMOST_NOTHING >= of { 1.0 } else { amount / of };
    HabitDay { amount, of, share }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HabitToday {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub state: HabitState,
    pub cue: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub part_of_day: Option<PartOfDay>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub remind: Vec<String>,
    pub per_week: f64,
    #[serde(flatten, skip_serializing_if = "Option::is_none")]
    pub daily: Option<DailyAmount>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amount_today: Option<f64>,
    pub done_today: bool,
    pub done_this_week: usize,
    pub strength: f64,
    pub recent: Vec<bool>,
    pub goal: Option<String>,
    #[serde(skip)]
    pub snooze: Option<DateTime>,
    #[serde(skip)]
    pub since: Date,
    #[serde(skip)]
    pub seen_on: Date,
    #[serde(skip)]
    pub order: String,
    #[serde(skip)]
    pub days: BTreeMap<Date, HabitDay>,
}

impl HabitToday {
    pub fn on(&self, day: Date) -> HabitDay {
        self.days.get(&day).copied().unwrap_or_default()
    }

    pub fn done_between(&self, first: Date, last: Date) -> usize {
        self.days.range(first..=last).filter(|(_, day)| day.is_done()).count()
    }

    pub fn recent_days(&self) -> impl Iterator<Item = HabitDay> {
        recent_dates(self.seen_on).map(|day| self.on(day))
    }

    pub fn waits_for_today(&self) -> bool {
        self.is_active() && !self.done_today && (self.done_this_week as f64) < self.per_week
    }

    pub fn is_active(&self) -> bool {
        self.state == HabitState::Active
    }

    pub fn progress_on(&self, day: Date) -> Option<String> {
        self.daily.as_ref().map(|daily| daily.progress(self.on(day)))
    }
}

fn recent_dates(today: Date) -> impl Iterator<Item = Date> {
    (0..RECENT_DAYS).rev().map(move |back| today.saturating_sub(back.days()))
}

pub fn every_habit(store: &Store, today: Date) -> Vec<HabitToday> {
    let mut logs = additions(store, None);
    let mut records: Vec<&Record> = store.records("habit").collect();
    records.sort_by(|left, right| left.created.cmp(&right.created));
    let mut habits: Vec<HabitToday> = records
        .into_iter()
        .filter_map(|record| Some((record, record.read::<HabitRecord>()?)))
        .map(|(record, habit)| {
            let daily = habit.amount.map(|amount| {
                DailyAmount::new(amount, habit.unit.as_deref().unwrap_or_default(), habit.portion)
            });
            let log = logs.remove(&record.reference).unwrap_or_default();
            let days: BTreeMap<Date, HabitDay> = log
                .iter()
                .map(|(day, additions)| (*day, day_of(additions, daily.as_ref(), *day == today)))
                .filter(|(_, day)| day.share > 0.0)
                .collect();
            let on_today = days.get(&today).copied().unwrap_or_default();
            HabitToday {
                reference: record.reference.clone(),
                state: habit.state,
                part_of_day: habit.part_of_day,
                remind: habit.remind,
                snooze: habit.snooze,
                amount_today: daily.as_ref().map(|_| on_today.amount),
                daily,
                done_today: on_today.is_done(),
                done_this_week: done_in_week_ending(&days, today),
                strength: strength(&days, habit.since, today, habit.per_week),
                recent: recent_dates(today)
                    .map(|day| days.get(&day).is_some_and(|day| day.is_done()))
                    .collect(),
                order: if habit.order.is_empty() { rank::of_creation(&record.created) } else { habit.order },
                title: habit.title,
                cue: habit.cue,
                per_week: habit.per_week,
                goal: habit.goal,
                since: habit.since,
                seen_on: today,
                days,
            }
        })
        .collect();
    let place = |habit: &HabitToday| habit.part_of_day.map_or(PartOfDay::ALL.len(), |part| part as usize);
    habits.sort_by(|one, other| (place(one), &one.order).cmp(&(place(other), &other.order)));
    habits
}

pub fn done_in_week_ending(days: &BTreeMap<Date, HabitDay>, day: Date) -> usize {
    let first = day.saturating_sub(6.days());
    days.range(first..=day).filter(|(_, day)| day.is_done()).count()
}

pub fn strength(days: &BTreeMap<Date, HabitDay>, since: Date, today: Date, per_week: f64) -> f64 {
    let per_day = (per_week / 7.0).clamp(1.0 / 7.0, 1.0);
    let keep = 0.5_f64.powf(per_day.sqrt() / SMOOTHING_DAYS);
    let first = days.keys().next().copied().map_or(since, |day| day.min(since));
    let is_done_today = days.get(&today).is_some_and(|day| day.is_done());
    let last = if is_done_today { today } else { today.yesterday().unwrap_or(today) };
    let in_week_ending =
        |day: Date| -> f64 { days.range(day.saturating_sub(6.days())..=day).map(|(_, day)| day.share).sum() };
    first.series(1.day()).take_while(|day| *day <= last).fold(0.0, |score, day| {
        let met = (in_week_ending(day) / per_week).min(1.0);
        score * keep + met * (1.0 - keep)
    })
}

pub(crate) fn check(habit: &str, day: Date, done: bool) -> Change {
    Change::create("check", fields! { "habit": habit, "day": day, "done": done })
}

pub(crate) fn portion(habit: &str, day: Date, amount: f64, of: f64) -> Change {
    let (amount, of) = (whole_if_possible(amount), whole_if_possible(of));
    Change::create("portion", fields! { "habit": habit, "day": day, "amount": amount, "of": of })
}

pub(crate) fn whole_if_possible(number: f64) -> serde_json::Value {
    let rounded = (number * 1000.0).round() / 1000.0;
    if rounded.fract() == 0.0 && rounded.abs() < 1e15 {
        serde_json::json!(rounded as i64)
    } else {
        serde_json::json!(rounded)
    }
}

pub fn press(store: &Store, habit: &HabitToday, day: Date) -> Vec<Change> {
    let is_done = habit.on(day).is_done();
    match &habit.daily {
        Some(daily) if !daily.is_done_at_once() => one_more(habit, day),
        _ if is_done => undone(store, habit, day),
        _ => fill(habit, day),
    }
}

pub fn one_more(habit: &HabitToday, day: Date) -> Vec<Change> {
    match &habit.daily {
        Some(daily) => vec![portion(&habit.reference, day, daily.portion, daily.amount)],
        None => fill(habit, day),
    }
}

pub fn fill(habit: &HabitToday, day: Date) -> Vec<Change> {
    if habit.on(day).is_done() { Vec::new() } else { vec![check(&habit.reference, day, true)] }
}

fn taken_back(habit: &HabitToday, day: Date, addition: &Addition) -> Option<Change> {
    match &addition.source {
        Source::Check => Some(check(&habit.reference, day, false)),
        Source::Portion(reference) => Some(Change::drop("portion", reference)),
        Source::Focus => None,
    }
}

fn additions_on(store: &Store, habit: &HabitToday, day: Date) -> Vec<Addition> {
    let mut found = additions(store, Some((&habit.reference, day)));
    found.remove(&habit.reference).and_then(|mut days| days.remove(&day)).unwrap_or_default()
}

fn take_back_while(
    store: &Store,
    habit: &HabitToday,
    day: Date,
    is_too_much: impl Fn(HabitDay) -> bool,
) -> (Vec<Change>, HabitDay) {
    let mut left = additions_on(store, habit, day);
    let is_today = day == habit.seen_on;
    let mut changes = Vec::new();
    loop {
        let now = day_of(&left, habit.daily.as_ref(), is_today);
        let last = left.iter().rposition(|addition| addition.source != Source::Focus);
        let Some(last) = last.filter(|_| is_too_much(now)) else { return (changes, now) };
        changes.extend(taken_back(habit, day, &left.remove(last)));
    }
}

pub fn undone(store: &Store, habit: &HabitToday, day: Date) -> Vec<Change> {
    let (changes, now) = take_back_while(store, habit, day, HabitDay::is_done);
    if now.is_done() { Vec::new() } else { changes }
}

pub fn one_less(store: &Store, habit: &HabitToday, day: Date) -> Vec<Change> {
    if habit.daily.is_none() {
        return if habit.on(day).is_done() { undone(store, habit, day) } else { Vec::new() };
    }
    let before = habit.on(day).amount;
    let (changes, now) = take_back_while(store, habit, day, |now| now.amount + ALMOST_NOTHING > before);
    if now.amount + ALMOST_NOTHING > before { Vec::new() } else { changes }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Logged {
    More(f64),
    Less(f64),
    Exactly(f64),
    All,
}

impl Logged {
    pub fn read(text: &str, daily: &DailyAmount) -> Option<Self> {
        let text = text.trim();
        let amount = |text: &str| daily.read(text).filter(|amount| *amount > 0.0);
        if ["all", "done", "whole", "everything"].iter().any(|all| text.eq_ignore_ascii_case(all)) {
            return Some(Self::All);
        }
        match text.chars().next()? {
            '=' => daily.read(&text[1..]).map(Self::Exactly),
            '-' | '−' => amount(text.trim_start_matches(['-', '−'])).map(Self::Less),
            '+' => amount(&text[1..]).map(Self::More),
            _ => amount(text).map(Self::More),
        }
    }
}

pub fn log(store: &Store, habit: &HabitToday, day: Date, logged: Logged) -> Vec<Change> {
    let Some(daily) = &habit.daily else { return Vec::new() };
    let more = |amount: f64| portion(&habit.reference, day, amount, daily.amount);
    let wanted = match logged {
        Logged::All => return fill(habit, day),
        Logged::More(amount) => return vec![more(amount)],
        Logged::Less(amount) => (habit.on(day).amount - amount).max(0.0),
        Logged::Exactly(amount) => amount,
    };
    let (mut changes, now) = take_back_while(store, habit, day, |now| now.amount > wanted + ALMOST_NOTHING);
    if now.amount > wanted + ALMOST_NOTHING {
        return Vec::new();
    }
    if now.amount + ALMOST_NOTHING < wanted {
        changes.push(more(wanted - now.amount));
    }
    changes
}

pub fn moved_by(habits: &[HabitToday], moved: &str, by: isize) -> Option<Change> {
    let at = habits.iter().position(|habit| habit.reference == moved)?;
    let to = at.checked_add_signed(by).filter(|to| *to < habits.len())?;
    let place = if by < 0 { Beside::Above } else { Beside::Below };
    let has_parts = habits.iter().any(|habit| habit.part_of_day.is_some());
    if has_parts && habits[at].part_of_day != habits[to].part_of_day {
        let entered = if by < 0 { Beside::Below } else { Beside::Above };
        return put(habits, moved, &habits[to].reference, entered);
    }
    put(habits, moved, &habits[to].reference, place)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beside {
    Above,
    Below,
}

pub fn put(habits: &[HabitToday], moved: &str, target: &str, place: Beside) -> Option<Change> {
    let own = habits.iter().find(|habit| habit.reference == moved)?;
    let target = habits.iter().find(|habit| habit.reference == target).filter(|_| moved != target)?;
    let group: Vec<&HabitToday> = habits
        .iter()
        .filter(|habit| habit.part_of_day == target.part_of_day && habit.reference != moved)
        .collect();
    let at = group.iter().position(|habit| habit.reference == target.reference)?;
    let below = if place == Beside::Above { at } else { at + 1 };
    let order_at = |at: usize| group.get(at).map(|habit| habit.order.as_str());
    let above = below.checked_sub(1).and_then(order_at);
    let order = match order_at(below) {
        Some(next) => rank::between(above, Some(next), moved),
        None => rank::at_the_end(above, moved),
    };
    let mut fields = fields! { "order": order };
    if own.part_of_day != target.part_of_day {
        fields.extend(fields! { "part_of_day": target.part_of_day });
    }
    Some(Change::set("habit", moved, fields))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const START: Date = date(2026, 9, 1);

    fn every(step: i64, days: i64) -> BTreeMap<Date, HabitDay> {
        let offsets = (0..days).step_by(step as usize);
        offsets.map(|offset| (START.saturating_add(offset.days()), HabitDay::WHOLE)).collect()
    }

    #[test]
    fn strength_grows_with_repetition_and_stays_below_one() {
        let short = strength(&every(1, 14), START, date(2026, 9, 14), 7.0);
        let long = strength(&every(1, 90), START, date(2026, 11, 29), 7.0);
        assert!(short > 0.2 && short < long && long < 1.0, "{short} {long}");
    }

    #[test]
    fn one_missed_day_costs_little() {
        let mut done = every(1, 60);
        let before = strength(&done, START, date(2026, 10, 30), 7.0);
        done.remove(&date(2026, 10, 29));
        let after = strength(&done, START, date(2026, 10, 30), 7.0);
        assert!(before - after < 0.03, "{before} {after}");
    }

    #[test]
    fn a_habit_done_three_times_a_week_can_reach_full_strength() {
        let result = strength(&every(2, 300), START, START.saturating_add(299.days()), 3.0);
        assert!(result > 0.95, "{result}");
    }

    #[test]
    fn today_does_not_count_against_you_before_it_is_over() {
        let done = every(1, 30);
        let last_day = START.saturating_add(29.days());
        let next_morning = last_day.saturating_add(1.day());
        assert_eq!(strength(&done, START, last_day, 7.0), strength(&done, START, next_morning, 7.0));
    }

    #[test]
    fn a_partly_done_day_counts_with_its_share_for_strength_and_not_as_a_done_day() {
        let whole = every(1, 60);
        let part = |share: f64| {
            let mut days = whole.clone();
            days.insert(date(2026, 10, 29), HabitDay { amount: 8.0 * share, of: 8.0, share });
            days
        };
        let last = date(2026, 10, 30);
        let strengths = [0.0, 0.5, 1.0].map(|share| strength(&part(share), START, last, 7.0));
        assert!(strengths.is_sorted_by(|less, more| less < more), "{strengths:?}");
        assert_eq!(strengths[2], strength(&whole, START, last, 7.0));
        assert_eq!([0.5, 1.0].map(|share| done_in_week_ending(&part(share), last)), [6, 7]);
    }

    #[test]
    fn a_part_of_today_waits_until_the_day_is_over() {
        let mut days = every(1, 30);
        let today = START.saturating_add(30.days());
        let before = strength(&days, START, today, 7.0);
        days.insert(today, HabitDay { amount: 3.0, of: 8.0, share: 3.0 / 8.0 });
        assert_eq!(strength(&days, START, today, 7.0), before);
    }

    #[test]
    fn one_press_adds_one_of_a_few_things_and_all_of_many() {
        let portion = |amount: f64, unit: &str| DailyAmount::new(amount, unit, None).portion;
        assert_eq!(portion(8.0, "glasses"), 1.0);
        assert_eq!(portion(20.0, "pages"), 20.0);
        assert_eq!(portion(10.0, "min"), 10.0);
        assert_eq!(portion(0.5, "l"), 0.5);
        assert_eq!(DailyAmount::new(2000.0, "ml", Some(250.0)).portion, 250.0);
        let one = |unit: &str| DailyAmount::new(8.0, unit, None).told_part(1.0);
        assert_eq!(["glasses", "pages", "km"].map(one), ["1 glass", "1 page", "1 km"]);
    }

    #[test]
    fn an_amount_is_typed_the_way_people_say_it() {
        let glasses = DailyAmount::new(8.0, "glasses", None);
        let hours = DailyAmount::new(2.0, "h", None);
        for (typed, daily, read) in [
            ("3", &glasses, Some(Logged::More(3.0))),
            ("+2 glasses", &glasses, Some(Logged::More(2.0))),
            ("1,5", &glasses, Some(Logged::More(1.5))),
            ("-1", &glasses, Some(Logged::Less(1.0))),
            ("=6", &glasses, Some(Logged::Exactly(6.0))),
            ("= 0", &glasses, Some(Logged::Exactly(0.0))),
            ("All", &glasses, Some(Logged::All)),
            ("45m", &hours, Some(Logged::More(0.75))),
            ("1h30m", &hours, Some(Logged::More(1.5))),
            ("1", &hours, Some(Logged::More(1.0))),
            ("", &glasses, None),
            ("0", &glasses, None),
            ("some", &glasses, None),
        ] {
            assert_eq!(Logged::read(typed, daily), read, "{typed}");
        }
    }

    #[test]
    fn a_part_of_the_day_is_read_with_the_words_around_it() {
        for typed in ["in the morning", "Mornings", "morning", "every morning"] {
            assert_eq!(PartOfDay::read(typed), Some(PartOfDay::Morning), "{typed}");
        }
        assert_eq!(PartOfDay::read("in the morning before work"), None);
    }
}
