mod days;
mod draft;
mod fireworks;
mod look;
mod pictures;
mod ridge;
mod signs;
mod typed;
mod victory;

use crate::capture::is_known_currency;
use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::focus::{Focus, Period};
use crate::goal::is_health;
use crate::link::{Link, Links, Owner};
use crate::lists::list_named;
use crate::money::{Book, plain};
use crate::private::Private;
use crate::project::{Project, Projects, Stage, step_order};
use crate::rank;
use crate::schema::slug;
use crate::series::{self, Point, Series, days_between};
use crate::snapshot::Snapshot;
use crate::store::{Record, Store};
use crate::tasks::Tasks;
use crate::text::value_text;
use crate::today::{Entry, EntryState, EntryType};
pub use days::{DAY_WANTED, by_from_text, unclear_day, unclear_day_at_the_end};
pub use draft::{DAY_OFFERS, Draft, NO_DAY, Question, text_of_offer};
pub use fireworks::{outline_of_sign, ring};
use jiff::ToSpan;
use jiff::civil::Date;
pub use look::{HUES, SHAPES, free_look, number_of};
pub use pictures::{CHEER, CLIMBER, TENT, picture_of_sign};
pub use ridge::{Form, Peak, Slope, edge_of_dome, edge_of_fuji};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
pub use signs::{SIGNS, name_of_sign, sign_for};
use std::collections::{BTreeMap, BTreeSet};
pub use typed::{Aim, MOST_TO_REACH, Plan, aim_in, aim_typed, milestones_from_text};
pub use victory::{DayOfVictory, time_told};

pub const BIG_GOAL: &str = "big_goal";
pub const MILESTONE: &str = "milestone";
pub const TIE: &str = "tie";
pub const STILL_DAYS: i64 = 14;
pub const WEEKS_OF_WORK: usize = 12;
pub const MOST_IN_FRONT: usize = 5;
pub const NUMBER_IS_OLD: i64 = 7;
const SHARE_WITH_A_NEAR_HILL: f64 = 0.15;
const DAYS_TOLD_WITHOUT_A_YEAR: i64 = 300;
const DAYS_AGO_IN_WORDS: i64 = 6;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    Active,
    Waiting,
    Reached,
    Dropped,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Way {
    Money,
    Number,
    Milestones,
    Open,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Milestone {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub is_done: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub done_on: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by: Option<Date>,
    #[serde(skip)]
    pub number: Option<f64>,
    #[serde(skip)]
    pub is_passed_by_itself: bool,
    #[serde(skip)]
    pub order: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Next {
    Step { entry: String, list: Option<String> },
    Waits { list: String, waiting_for: Option<String>, ask_on: Option<Date> },
    Missing,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct BigGoal {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub state: State,
    pub begin: Date,
    pub by: Option<Date>,
    pub done_when: Option<String>,
    pub obstacle: Option<String>,
    pub why: Option<String>,
    pub way: Way,
    pub measure: Option<String>,
    pub accounts: Vec<String>,
    pub start: f64,
    pub target: Option<f64>,
    pub unit: String,
    pub current: Option<f64>,
    pub share: Option<f64>,
    pub milestones: Vec<Milestone>,
    pub lists: Vec<String>,
    pub goals: Vec<String>,
    pub last_move: Option<Date>,
    pub next: Next,
    pub ask_on: Option<Date>,
    pub since: Option<Date>,
    pub steps_done: usize,
    pub minutes_this_week: u32,
    pub minutes_in_all: u32,
    pub minutes_by_week: [u32; WEEKS_OF_WORK],
    pub per_week: Option<f64>,
    pub reaches_on: Option<Date>,
    pub links: Vec<Link>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_counted: Option<String>,
    #[serde(skip)]
    pub order: String,
    #[serde(skip)]
    pub sign: String,
    #[serde(skip)]
    pub shape: String,
    #[serde(skip)]
    pub hue: usize,
    #[serde(skip)]
    pub points: Vec<Point>,
    #[serde(skip)]
    pub is_about_the_body: bool,
    #[serde(skip)]
    today: Date,
}

#[derive(Deserialize)]
struct BigGoalRecord {
    title: String,
    state: State,
    begin: Date,
    by: Option<Date>,
    done_when: Option<String>,
    obstacle: Option<String>,
    why: Option<String>,
    measure: Option<String>,
    start: Option<f64>,
    target: Option<f64>,
    unit: Option<String>,
    #[serde(default)]
    accounts: Vec<String>,
    ask_on: Option<Date>,
    order: Option<String>,
    sign: Option<String>,
    shape: Option<String>,
    hue: Option<f64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tied<'a> {
    List(&'a str),
    Goal(&'a str),
}

impl<'a> Tied<'a> {
    pub fn read(reference: &'a str) -> Option<Self> {
        match reference.split_once('/')? {
            ("list", list) => Some(Self::List(list)),
            ("goal", goal) => Some(Self::Goal(goal)),
            _ => None,
        }
    }

    pub fn reference(self) -> String {
        match self {
            Self::List(list) => format!("list/{list}"),
            Self::Goal(goal) => format!("goal/{goal}"),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Leads {
    lists: BTreeMap<String, String>,
    goals: BTreeMap<String, String>,
}

impl Leads {
    pub fn of(store: &Store) -> Self {
        let mut leads = Self::default();
        for record in store.records(TIE) {
            let text = |name: &str| record.fields.get(name).and_then(Value::as_str).map(str::to_owned);
            let is_kept = |goal: &String| {
                let goal = store.record(BIG_GOAL, goal);
                goal.and_then(|goal| goal.fields.get("state")).is_some_and(|state| state != "dropped")
            };
            let Some(big_goal) = text("big_goal").filter(is_kept) else { continue };
            if let Some(list) = text("list") {
                leads.lists.insert(list, big_goal);
            } else if let Some(goal) = text("goal") {
                leads.goals.insert(goal, big_goal);
            }
        }
        leads
    }

    pub fn is_empty(&self) -> bool {
        self.lists.is_empty() && self.goals.is_empty()
    }

    pub fn from(&self, list: Option<&str>, goal: Option<&str>) -> Option<&str> {
        let by_goal = goal.and_then(|goal| self.goals.get(goal));
        by_goal.or_else(|| self.lists.get(list?)).map(String::as_str)
    }

    pub fn of_task(&self, task: &Entry) -> Option<&str> {
        self.from(task.list.as_deref(), task.goal.as_deref())
    }

    pub fn of_tied(&self, tied: Tied<'_>) -> Option<&str> {
        match tied {
            Tied::List(list) => self.from(Some(list), None),
            Tied::Goal(goal) => self.from(None, Some(goal)),
        }
    }

    fn lists_of(&self, big_goal: &str) -> Vec<String> {
        let own = self.lists.iter().filter(|(_, goal)| *goal == big_goal);
        own.map(|(list, _)| list.clone()).collect()
    }

    fn goals_of(&self, big_goal: &str) -> Vec<String> {
        let own = self.goals.iter().filter(|(_, goal)| *goal == big_goal);
        own.map(|(goal, _)| goal.clone()).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LetGo {
    pub reference: String,
    pub title: String,
    pub since: Option<Date>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BigGoals {
    pub all: Vec<BigGoal>,
    pub let_go: Vec<LetGo>,
    pub leads: Leads,
}

pub struct Sources<'a> {
    pub store: &'a Store,
    pub entries: &'a [Entry],
    pub tasks: &'a Tasks,
    pub projects: &'a Projects,
    pub focus: &'a Focus,
    pub measures: &'a BTreeMap<String, Series>,
    pub book: &'a Book,
    pub today: Date,
}

#[derive(Default)]
struct Work {
    finished_on: Option<Date>,
    focused_on: Option<Date>,
    steps_done: usize,
    this_week: u32,
    in_all: u32,
    by_week: [u32; WEEKS_OF_WORK],
}

fn work(sources: &Sources<'_>, leads: &Leads) -> BTreeMap<String, Work> {
    let mut found: BTreeMap<String, Work> = BTreeMap::new();
    if leads.is_empty() {
        return found;
    }
    let goals: BTreeMap<&str, (Option<&str>, Option<&str>)> = sources
        .entries
        .iter()
        .map(|entry| (entry.reference.as_str(), (entry.list.as_deref(), entry.goal.as_deref())))
        .collect();
    let is_done = |entry: &&Entry| entry.state == EntryState::Done && entry.entry_type == EntryType::Task;
    for entry in sources.entries.iter().filter(is_done) {
        let of_parent = || {
            let (list, goal) = goals.get(entry.parent.as_deref()?)?;
            leads.from(*list, *goal)
        };
        let Some(goal) = leads.of_task(entry).or_else(of_parent) else { continue };
        let record = sources.store.record("entry", &entry.reference);
        let day = record.and_then(|record| record.finished.as_ref()?.at.day());
        let work = found.entry(goal.to_owned()).or_default();
        work.finished_on = work.finished_on.max(day.or(entry.day).map(|day| day.min(sources.today)));
        work.steps_done += 1;
    }
    let week = Period::Week.first(sources.today);
    for session in &sources.focus.sessions {
        let goal = leads.from(session.list_reference.as_deref(), session.goal.as_deref());
        let Some(goal) = goal.filter(|_| session.day <= sources.today) else { continue };
        let work = found.entry(goal.to_owned()).or_default();
        work.focused_on = work.focused_on.max(Some(session.day));
        work.in_all += session.minutes;
        let weeks_ago = days_between(Period::Week.first(session.day), week) / 7;
        if weeks_ago == 0 {
            work.this_week += session.minutes;
        }
        if let Some(at) = usize::try_from(weeks_ago).ok().and_then(|ago| WEEKS_OF_WORK.checked_sub(ago + 1)) {
            work.by_week[at] += session.minutes;
        }
    }
    found
}

fn balance_of(sources: &Sources<'_>, accounts: &[String], unit: &str, day: Date) -> Option<Decimal> {
    let book = sources.book;
    let balance = |name: &String| {
        let account = book.account(name)?;
        book.convert(account.balance_on(day), &account.currency, unit, day)
    };
    let counted: Vec<Decimal> = accounts.iter().filter_map(balance).collect();
    (!counted.is_empty()).then(|| counted.into_iter().sum())
}

fn why_not_counted(sources: &Sources<'_>, accounts: &[String], unit: &str) -> Option<String> {
    let book = sources.book;
    let reason = |name: &String| {
        let Some(account) = book.account(name) else {
            return Some(format!("The account {name} is not there any more, so it is not counted"));
        };
        let is_counted = book.convert(Decimal::ONE, &account.currency, unit, sources.today).is_some();
        let (from, to) = (account.currency.to_lowercase(), unit.to_lowercase());
        (!is_counted)
            .then(|| format!("{} is not counted: type the rate, like rate {from} 1.08 {to}", account.title))
    };
    accounts.iter().find_map(reason)
}

fn points_of(sources: &Sources<'_>, record: &BigGoalRecord) -> Vec<Point> {
    if let Some(measure) = record.measure.as_ref().filter(|_| record.accounts.is_empty()) {
        let series = sources.measures.get(measure);
        return series.map(|series| series.until(sources.today).collect()).unwrap_or_default();
    }
    let unit = record.unit.as_deref().unwrap_or(&sources.book.currency);
    let accounts = record.accounts.iter().filter_map(|name| sources.book.account(name));
    let days: BTreeSet<Date> = accounts.flat_map(|account| account.days_moved()).collect();
    let days = days.into_iter().filter(|day| *day <= sources.today);
    days.filter_map(|day| Some((day, plain(balance_of(sources, &record.accounts, unit, day)?)))).collect()
}

fn last_nearer(points: &[Point], start: f64, target: f64) -> Option<Date> {
    let is_nearer = |pair: &&[Point]| (pair[1].1 - pair[0].1) * (target - start) > 0.0;
    points.windows(2).rev().find(is_nearer).map(|pair| pair[1].0)
}

fn number_in(title: &str) -> Option<f64> {
    let digits: String = title.chars().filter(|letter| !letter.is_whitespace()).collect();
    let is_number = !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit());
    digits.parse().ok().filter(|_| is_number)
}

fn milestones(store: &Store) -> BTreeMap<String, Vec<Milestone>> {
    let mut found: BTreeMap<String, Vec<(String, Milestone)>> = BTreeMap::new();
    for record in store.records(MILESTONE) {
        let text = |name: &str| record.fields.get(name).and_then(Value::as_str).map(str::to_owned);
        let (Some(big_goal), Some(title), Some(state)) = (text("big_goal"), text("title"), text("state"))
        else {
            continue;
        };
        if state == "dropped" {
            continue;
        }
        let is_done = state == "done";
        let changed = record.state_changed.as_ref().unwrap_or(&record.changed);
        let order = text("order").unwrap_or_else(|| rank::of_creation(&record.created));
        let milestone = Milestone {
            reference: record.reference.clone(),
            number: number_in(&title),
            title,
            is_done,
            done_on: is_done.then(|| changed.day()).flatten(),
            by: text("by").and_then(|day| day.parse().ok()),
            is_passed_by_itself: false,
            order: order.clone(),
        };
        found.entry(big_goal).or_default().push((order, milestone));
    }
    let sorted = found.into_iter().map(|(goal, mut own)| {
        own.sort_by(|one, other| one.0.cmp(&other.0));
        (goal, own.into_iter().map(|(_, milestone)| milestone).collect())
    });
    sorted.collect()
}

fn next_of(sources: &Sources<'_>, leads: &Leads, reference: &str, lists: &[String]) -> Next {
    let Sources { tasks, projects, today, .. } = sources;
    let stage = |list: &str| projects.get(list).and_then(|project| project.state);
    let is_worked_on = |task: &&Entry| {
        let list = task.list.as_deref();
        let is_tied_by_its_list = list.is_some_and(|list| lists.iter().any(|own| own == list));
        let rests = list.and_then(stage).is_some_and(|stage| stage != Stage::Active);
        !(is_tied_by_its_list && rests)
    };
    let leading = tasks.open.iter().filter(|task| task.stands_alone() && !task.expected);
    let leading = leading.filter(|task| leads.of_task(task) == Some(reference)).filter(is_worked_on);
    if let Some(step) = leading.min_by(|one, other| step_order(one, *today).cmp(&step_order(other, *today))) {
        return Next::Step { entry: step.reference.clone(), list: step.list.clone() };
    }
    let waits = |list: &String| projects.get(list).filter(|project| project.state == Some(Stage::Waiting));
    let is_active = lists.iter().any(|list| stage(list) == Some(Stage::Active));
    let waiting =
        lists.iter().filter_map(waits).min_by_key(|project| (project.ask_on.is_none(), project.ask_on));
    match waiting.filter(|_| !is_active) {
        Some(project) => Next::Waits {
            list: project.list.clone(),
            waiting_for: project.waiting_for.clone(),
            ask_on: project.ask_on,
        },
        None => Next::Missing,
    }
}

fn share_between(value: f64, start: f64, target: f64) -> f64 {
    if start == target {
        return if value >= target { 1.0 } else { 0.0 };
    }
    ((value - start) / (target - start)).clamp(0.0, 1.0)
}

impl BigGoals {
    pub fn of(sources: &Sources<'_>) -> Self {
        let leads = Leads::of(sources.store);
        let mut work = work(sources, &leads);
        let mut milestones = milestones(sources.store);
        let links = Links::of(sources.store);
        let read = |record: &Record| {
            let own: BigGoalRecord = record.read()?;
            let reference = &record.reference;
            let known = Known {
                work: work.remove(reference).unwrap_or_default(),
                milestones: milestones.remove(reference).unwrap_or_default(),
                links: links.on(Owner::BigGoal(reference)).to_vec(),
            };
            (own.state != State::Dropped).then(|| BigGoal::of(sources, &leads, record, own, known))
        };
        let mut all: Vec<BigGoal> = sources.store.records(BIG_GOAL).filter_map(read).collect();
        all.sort_by(|one, other| one.order.cmp(&other.order));
        let is_let_go = |record: &&Record| record.fields.get("state").is_some_and(|state| state == "dropped");
        let let_go = |record: &Record| LetGo {
            reference: record.reference.clone(),
            title: record.fields.get("title").and_then(Value::as_str).unwrap_or_default().to_owned(),
            since: record.state_changed.as_ref().unwrap_or(&record.changed).day(),
        };
        let mut let_go: Vec<LetGo> = sources.store.records(BIG_GOAL).filter(is_let_go).map(let_go).collect();
        let_go.sort_by_key(|goal| std::cmp::Reverse(goal.since));
        Self { all, let_go, leads }
    }

    pub fn get(&self, reference: &str) -> Option<&BigGoal> {
        self.all.iter().find(|goal| goal.reference == reference)
    }

    pub fn in_front(&self) -> impl DoubleEndedIterator<Item = &BigGoal> {
        self.all.iter().filter(|goal| goal.state == State::Active)
    }

    pub fn ahead(&self) -> Vec<&BigGoal> {
        let waiting = self.all.iter().filter(|goal| goal.state == State::Waiting);
        self.in_front().chain(waiting).collect()
    }

    pub fn reached(&self) -> Vec<&BigGoal> {
        let mut reached: Vec<&BigGoal> =
            self.all.iter().filter(|goal| goal.state == State::Reached).collect();
        reached.sort_by_key(|goal| goal.since);
        reached
    }

    pub fn of_task(&self, task: &Entry) -> Option<&BigGoal> {
        self.get(self.leads.of_task(task)?)
    }

    pub fn of_tied(&self, tied: Tied<'_>) -> Option<&BigGoal> {
        self.get(self.leads.of_tied(tied)?)
    }

    pub fn still(&self) -> Vec<&BigGoal> {
        let mut still: Vec<&BigGoal> = self.in_front().filter(|goal| goal.is_still()).collect();
        still.sort_by_key(|goal| goal.moved_or_began());
        still
    }

    pub fn still_steps(&self) -> Vec<&str> {
        let step = |goal: &&'_ BigGoal| matches!(goal.next, Next::Step { .. });
        let own = self.still().into_iter().filter(step);
        own.filter_map(
            |goal| if let Next::Step { entry, .. } = &goal.next { Some(entry.as_str()) } else { None },
        )
        .collect()
    }

    pub fn with_an_old_number(&self) -> impl Iterator<Item = &BigGoal> {
        self.in_front().filter(|goal| goal.number_is_old())
    }

    pub fn known(store: &Store) -> Vec<crate::capture::KnownBigGoal> {
        let known = |record: &Record| {
            let text = |name: &str| record.fields.get(name).and_then(Value::as_str).unwrap_or_default();
            crate::capture::KnownBigGoal {
                reference: record.reference.clone(),
                title: text("title").to_owned(),
                shape: shape_of(record.reference.as_str(), text("shape")),
                hue: hue_of(&record.reference, record.fields.get("hue").and_then(Value::as_f64)),
                measure: Some(text("measure")).filter(|name| !name.is_empty()).map(str::to_owned),
                unit: text("unit").to_owned(),
                is_ahead: ["active", "waiting"].contains(&text("state")),
            }
        };
        store.records(BIG_GOAL).map(known).collect()
    }
}

struct Known {
    work: Work,
    milestones: Vec<Milestone>,
    links: Vec<Link>,
}

fn shape_of(reference: &str, saved: &str) -> String {
    let own = || SHAPES[number_of(reference) % SHAPES.len()];
    SHAPES.iter().find(|shape| **shape == saved).copied().unwrap_or_else(own).to_owned()
}

fn hue_of(reference: &str, saved: Option<f64>) -> usize {
    let is_known = |hue: &f64| *hue >= 0.0 && *hue < HUES as f64;
    saved.filter(is_known).map_or_else(|| number_of(reference) / SHAPES.len() % HUES, |hue| hue as usize)
}

impl BigGoal {
    fn of(sources: &Sources<'_>, leads: &Leads, record: &Record, own: BigGoalRecord, known: Known) -> Self {
        let Sources { store, today, .. } = *sources;
        let Known { work, mut milestones, links } = known;
        let since = record.state_changed.as_ref().unwrap_or(&record.created).day();
        let last_day = if own.state == State::Reached { since.unwrap_or(today).min(today) } else { today };
        let mut points = points_of(sources, &own);
        points.retain(|(day, _)| *day <= last_day);
        let is_counted = own.target.is_some() && (own.measure.is_some() || !own.accounts.is_empty());
        let start = own.start.unwrap_or(0.0);
        let current = points.last().map(|(_, value)| *value);
        let current = current.or_else(|| (is_counted && own.accounts.is_empty()).then_some(start));
        if let (Some(target), true) = (own.target, is_counted) {
            for milestone in milestones.iter_mut().filter(|milestone| !milestone.is_done) {
                let Some(number) = milestone.number else { continue };
                let is_there = |value: f64| if target >= start { value >= number } else { value <= number };
                milestone.done_on = points.iter().find(|(_, value)| is_there(*value)).map(|(day, _)| *day);
                milestone.is_done = milestone.done_on.is_some();
                milestone.is_passed_by_itself = milestone.is_done;
            }
        }
        let way = match () {
            () if is_counted && !own.accounts.is_empty() => Way::Money,
            () if is_counted => Way::Number,
            () if !milestones.is_empty() => Way::Milestones,
            () => Way::Open,
        };
        let done = milestones.iter().filter(|milestone| milestone.is_done).count();
        let share = match (way, own.target) {
            _ if own.state == State::Reached => Some(1.0),
            (Way::Money | Way::Number, Some(target)) => {
                current.map(|current| share_between(current, start, target))
            }
            (Way::Milestones, _) => Some(done as f64 / milestones.len() as f64),
            _ => None,
        };
        let nearer = own.target.filter(|_| is_counted).and_then(|target| last_nearer(&points, start, target));
        let passed = milestones.iter().filter_map(|milestone| milestone.done_on).max();
        let last_move = [work.finished_on, work.focused_on, nearer, passed].into_iter().flatten().max();
        let per_week = series::per_week(&points, today).filter(|_| is_counted && points.len() > 1);
        let reaches_on = per_week
            .zip(current)
            .zip(own.target)
            .and_then(|((pace, current), target)| series::reaches_on(current, target, pace, today));
        let lists: Vec<String> = leads
            .lists_of(&record.reference)
            .into_iter()
            .filter(|list| sources.tasks.list(list).is_some())
            .collect();
        let unit = own.unit.unwrap_or_default();
        let not_counted = own.target.and_then(|_| why_not_counted(sources, &own.accounts, &unit));
        let is_about_the_body = own.measure.as_ref().is_some_and(|measure| is_health(store, measure, &unit));
        Self {
            next: next_of(sources, leads, &record.reference, &lists),
            reference: record.reference.clone(),
            sign: own
                .sign
                .filter(|sign| SIGNS.contains(&sign.as_str()))
                .unwrap_or_else(|| sign_for(&own.title, is_known_currency(&unit)).to_owned()),
            shape: shape_of(&record.reference, own.shape.as_deref().unwrap_or_default()),
            hue: hue_of(&record.reference, own.hue),
            title: own.title,
            state: own.state,
            begin: own.begin,
            by: own.by,
            done_when: own.done_when,
            obstacle: own.obstacle,
            why: own.why,
            way,
            measure: own.measure,
            accounts: own.accounts,
            start,
            target: own.target,
            unit,
            current: current.filter(|_| is_counted),
            share,
            milestones,
            lists,
            goals: leads.goals_of(&record.reference),
            last_move,
            ask_on: own.ask_on.filter(|_| own.state == State::Waiting),
            since,
            steps_done: work.steps_done,
            minutes_this_week: work.this_week,
            minutes_in_all: work.in_all,
            minutes_by_week: work.by_week,
            per_week,
            reaches_on,
            links,
            not_counted,
            order: own.order.unwrap_or_else(|| rank::of_creation(&record.created)),
            points,
            is_about_the_body,
            today,
        }
    }

    pub fn today(&self) -> Date {
        self.today
    }

    pub fn moved_or_began(&self) -> Date {
        self.last_move.map_or(self.begin, |day| day.max(self.begin))
    }

    pub fn is_still(&self) -> bool {
        self.state == State::Active && days_between(self.moved_or_began(), self.today) > STILL_DAYS
    }

    pub fn is_at_its_target(&self) -> bool {
        self.state != State::Reached && self.share.is_some_and(|share| share >= 1.0)
    }

    pub fn is_there_by_number(&self) -> bool {
        let (Some(current), Some(target)) = (self.current, self.target) else { return false };
        share_between(current, self.start, target) >= 1.0
    }

    pub fn number_is_old(&self) -> bool {
        let last = self.points.last().map_or(self.begin, |(day, _)| *day);
        self.way == Way::Number && days_between(last, self.today) > NUMBER_IS_OLD
    }

    pub fn milestones_done(&self) -> usize {
        self.milestones.iter().filter(|milestone| milestone.is_done).count()
    }

    pub fn next_milestone(&self) -> Option<&Milestone> {
        self.milestones.iter().find(|milestone| !milestone.is_done)
    }

    pub fn near_hill(&self) -> Option<(&Milestone, f64)> {
        let is_far = self.share.is_some_and(|share| share < SHARE_WITH_A_NEAR_HILL);
        let current = self.current.filter(|_| is_far && self.state != State::Reached)?;
        let ahead = self.milestones.iter().filter(|milestone| !milestone.is_done);
        let numbered = ahead.filter_map(|milestone| Some((milestone, milestone.number?)));
        let (near, number) =
            numbered.min_by(|one, other| (one.1 - current).abs().total_cmp(&(other.1 - current).abs()))?;
        Some((near, share_between(current, self.start, number)))
    }

    pub fn private(&self) -> Option<Private> {
        match () {
            () if !self.accounts.is_empty() || is_known_currency(&self.unit) => Some(Private::Money),
            () if self.is_about_the_body => Some(Private::Health),
            () => None,
        }
    }

    pub fn number_told(&self) -> Option<String> {
        match (self.way, self.current, self.target) {
            (Way::Money | Way::Number, Some(current), Some(target)) => {
                Some(format!("{} of {}", value_text(current, ""), value_text(target, &self.unit)))
            }
            (Way::Milestones, ..) => {
                let (done, all) = (self.milestones_done(), self.milestones.len());
                Some(format!("{done} of {all} milestone{}", if all == 1 { "" } else { "s" }))
            }
            _ => None,
        }
    }

    pub fn by_told(&self) -> Option<String> {
        self.by.map(by_told)
    }

    pub fn told_state(&self) -> String {
        match self.state {
            State::Active if self.is_still() => {
                format!("still since {}", day_told(self.moved_or_began(), self.today))
            }
            State::Active => {
                let verb =
                    if self.last_move.is_some_and(|day| day >= self.begin) { "moved" } else { "started" };
                format!("{verb} {}", ago_told(self.moved_or_began(), self.today))
            }
            State::Waiting => match self.ask_on {
                Some(day) if day > self.today => format!("waits until {}", from_told(day, self.today)),
                Some(day) => format!("waited until {}", from_told(day, self.today)),
                None => "waits".to_owned(),
            },
            State::Reached => match self.since {
                Some(day) if day == self.today => "reached today".to_owned(),
                Some(day) => day.strftime("reached in %B %Y").to_string(),
                None => "reached".to_owned(),
            },
            State::Dropped => "let go".to_owned(),
        }
    }

    pub fn days_it_took(&self) -> i64 {
        days_between(self.begin, self.since.filter(|_| self.state == State::Reached).unwrap_or(self.today))
            .max(0)
    }

    pub fn sign_from_the_name(&self) -> &'static str {
        sign_for(&self.title, is_known_currency(&self.unit))
    }

    pub fn project_moved_last<'a>(&self, projects: &'a Projects) -> Option<&'a Project> {
        let own = self.lists.iter().filter_map(|list| projects.get(list));
        let rank = |project: &&Project| match project.state {
            Some(Stage::Active) => 0,
            None => 1,
            Some(Stage::Idea) => 2,
            Some(Stage::Waiting) => 3,
            Some(Stage::Done) => 4,
        };
        own.min_by_key(|project| (rank(project), project.quiet_days))
    }

    pub fn with_steps(&self, steps: Vec<Change>, now: &Snapshot) -> Option<Steps> {
        self.place_for_a_step(now).map(|place| put_steps(steps, place))
    }

    fn place_for_a_step(&self, now: &Snapshot) -> Option<(String, Vec<Change>)> {
        match self.project_moved_last(&now.projects) {
            Some(project) => Some((project.list.clone(), Vec::new())),
            None => own_list(&self.title, &self.reference, &now.tasks, &now.big_goals.leads),
        }
    }
}

fn own_list(title: &str, big_goal: &str, tasks: &Tasks, leads: &Leads) -> Option<(String, Vec<Change>)> {
    let leads_elsewhere = |list: &str| leads.of_tied(Tied::List(list)).is_some_and(|goal| goal != big_goal);
    let mut found = list_named(title, tasks)?;
    let mut number = 2;
    while leads_elsewhere(&found.0) {
        found = list_named(&format!("{title} {number}"), tasks)?;
        number += 1;
    }
    let (list, mut changes) = found;
    changes.push(tie(Tied::List(&list), big_goal));
    Some((list, changes))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Steps {
    pub changes: Vec<Change>,
    pub go_elsewhere: bool,
}

fn put_steps(steps: Vec<Change>, (list, made): (String, Vec<Change>)) -> Steps {
    let has_a_list = |change: &Change| match change {
        Change::Set { kind, fields, .. } => kind != "entry" || fields.contains_key("list"),
        Change::Drop { .. } => true,
    };
    let go_elsewhere = steps.iter().all(has_a_list) && !made.is_empty();
    let placed = steps.into_iter().map(|mut change| {
        if !has_a_list(&change)
            && let Change::Set { fields, .. } = &mut change
        {
            fields.extend(fields! { "list": list });
        }
        change
    });
    let made = if go_elsewhere { Vec::new() } else { made };
    Steps { changes: made.into_iter().chain(placed).collect(), go_elsewhere }
}

pub fn by_told(day: Date) -> String {
    if day.month() == 12 && day.day() == 31 {
        return format!("by {}", day.year());
    }
    let form = if day == day.last_of_month() { "by %b %Y" } else { "by %-d %b %Y" };
    day.strftime(form).to_string()
}

fn from_told(day: Date, today: Date) -> String {
    let is_near = days_between(today, day).abs() < DAYS_TOLD_WITHOUT_A_YEAR;
    let form = match (day.day(), is_near) {
        (1, true) => "%B",
        (1, false) => "%B %Y",
        (_, true) => "%-d %b",
        (_, false) => "%-d %b %Y",
    };
    day.strftime(form).to_string()
}

fn day_told(day: Date, today: Date) -> String {
    let is_near = days_between(day, today) < DAYS_TOLD_WITHOUT_A_YEAR;
    day.strftime(if is_near { "%-d %b" } else { "%-d %b %Y" }).to_string()
}

fn ago_told(day: Date, today: Date) -> String {
    match days_between(day, today) {
        ..=0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        ago @ 2..=DAYS_AGO_IN_WORDS => format!("{ago} days ago"),
        _ => day_told(day, today),
    }
}

pub fn first_day_of_the_next_quarter(today: Date) -> Date {
    let months = 3 - i64::from((today.month() - 1) % 3);
    today.first_of_month().saturating_add(months.months())
}

pub fn tie(tied: Tied<'_>, big_goal: &str) -> Change {
    let mut fields = fields! { "big_goal": big_goal };
    match tied {
        Tied::List(list) => fields.extend(fields! { "list": list }),
        Tied::Goal(goal) => fields.extend(fields! { "goal": goal }),
    }
    Change::set(TIE, tied.reference(), fields)
}

pub fn untie(store: &Store, tied: Tied<'_>) -> Option<Change> {
    let reference = tied.reference();
    store.record(TIE, &reference).map(|_| Change::drop(TIE, reference))
}

pub fn put_in_state(big_goal: &BigGoal, state: State, today: Date) -> Change {
    let mut fields = fields! { "state": state };
    let ask_on = match state {
        State::Waiting => Value::from(first_day_of_the_next_quarter(today).to_string()),
        _ => Value::Null,
    };
    if state == State::Waiting || big_goal.ask_on.is_some() {
        fields.insert("ask_on".to_owned(), ask_on);
    }
    Change::set(BIG_GOAL, &big_goal.reference, fields)
}

pub fn take_up_again(let_go: &LetGo) -> Change {
    Change::set(BIG_GOAL, &let_go.reference, fields! { "state": State::Active })
}

pub fn unclear_accounts(fields: &Fields, is_an_account: impl Fn(&str) -> bool) -> Option<String> {
    let names = fields.get("accounts").and_then(Value::as_array)?.iter().filter_map(Value::as_str);
    let unknown = names.into_iter().find(|name| !is_an_account(name))?;
    Some(format!("big_goal.accounts: there is no account \"{unknown}\""))
}

pub fn unclear_size(fields: &Fields) -> Option<String> {
    let is_too_big = |name: &&str| {
        fields.get(*name).and_then(Value::as_f64).is_some_and(|number| number.abs() > MOST_TO_REACH)
    };
    let name = ["target", "start"].into_iter().find(|name| is_too_big(name))?;
    Some(format!("big_goal.{name} is too big: 1 000 000 000 000 is the most"))
}

pub fn save_number(big_goal: &BigGoal, value: f64, today: Date) -> Option<Change> {
    let measure = big_goal.measure.as_ref().filter(|_| big_goal.accounts.is_empty())?;
    let mut fields = fields! { "name": measure, "day": today, "value": value };
    if !big_goal.unit.is_empty() {
        fields.extend(fields! { "unit": big_goal.unit });
    }
    Some(Change::create("measure", fields))
}

pub fn finish_milestone(milestone: &Milestone, is_done: bool) -> Change {
    Change::set(MILESTONE, &milestone.reference, fields! { "state": if is_done { "done" } else { "open" } })
}

pub fn unclear_big_goal(fields: &Fields) -> Vec<String> {
    let has = |name: &str| fields.contains_key(name);
    let text = |name: &str| fields.get(name).and_then(Value::as_str);
    let number = |name: &str| fields.get(name).and_then(Value::as_f64);
    let has_accounts = fields.get("accounts").and_then(Value::as_array).is_some_and(|all| !all.is_empty());
    let day = |name: &str| text(name).and_then(|text| text.parse::<Date>().ok());
    let rules = [
        (
            !has("measure") || has("target"),
            "big_goal.measure needs a \"target\": the number to reach".to_owned(),
        ),
        (!has_accounts || has("target"), "big_goal.accounts need a \"target\": the sum to reach".to_owned()),
        (
            !has_accounts || text("unit").is_some_and(is_known_currency),
            "big_goal.accounts need a \"unit\": the currency to add them up in, like USD".to_owned(),
        ),
        (
            !has("target") || has("measure") || has_accounts,
            "big_goal.target needs a \"measure\" or \"accounts\": what is counted".to_owned(),
        ),
        (
            number("target").is_none_or(|target| target != number("start").unwrap_or(0.0)),
            "big_goal.target must differ from its start".to_owned(),
        ),
        (
            day("begin").zip(day("by")).is_none_or(|(begin, by)| by > begin),
            "big_goal.by must be after big_goal.begin".to_owned(),
        ),
        (
            text("title").is_none_or(|title| !slug(title).is_empty()),
            "big_goal.title needs a letter or a digit".to_owned(),
        ),
    ];
    rules.into_iter().filter(|(is_met, _)| !is_met).map(|(_, problem)| problem).collect()
}

pub fn unknown_look(changed: &Fields) -> Vec<String> {
    let is_unknown = |name: &str, known: &[&str]| {
        changed.get(name).and_then(Value::as_str).is_some_and(|look| !known.contains(&look))
    };
    [("sign", SIGNS.as_slice()), ("shape", SHAPES.as_slice())]
        .into_iter()
        .filter(|(name, known)| is_unknown(name, known))
        .map(|(name, known)| format!("big_goal.{name} must be one of {}", known.join(", ")))
        .collect()
}

#[cfg(test)]
mod tests;
