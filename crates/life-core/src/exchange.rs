use crate::arrange::{Arrangement, Group, GroupKey, Grouping, columns, groups};
use crate::big_goal::BigGoal;
use crate::brief;
use crate::calendar::{Plan, day_to_go, period_from_text};
use crate::caller::Caller;
use crate::event::{Change, Fields};
use crate::filter::Filter;
use crate::find::{DayTyped, Index, State, Thing, What, day_told};
use crate::focus::{Period, Share};
use crate::habit::{HabitState, HabitToday};
use crate::hours::{EVENING, LEAST_FREE, MORNING, UNKNOWN_LENGTH, clock, free_on};
use crate::journal::Journal;
use crate::link::host_of;
use crate::matrix::{Quarter, Rule};
use crate::private::Private;
use crate::project::PROJECT;
use crate::review::monday_of;
use crate::series::days_between;
use crate::short;
use crate::short::life::items;
use crate::short::money::{slice, transactions_of};
use crate::short::{LETTERS_OF_A_SHORT_ANSWER, LETTERS_OF_A_WHOLE_ANSWER};
use crate::snapshot::Snapshot;
use crate::statistics::Statistics;
use crate::store::{Record, Store};
use crate::tasks::Tasks;
use crate::text::{length_text, one_line, shortened};
use crate::today::Entry;
use crate::views::TasksView;
use crate::waiting::Question;
use jiff::civil::{Date, DateTime, Time};
use jiff::{ToSpan, Zoned};
use serde::Serialize;
use serde_json::{Value, json};

pub const BIG_GOALS: &str = "big-goals";
pub const AREAS: &[&str] = &[
    "tasks",
    "projects",
    PROJECT,
    "board",
    "matrix",
    "timeline",
    BIG_GOALS,
    "goals",
    "habits",
    "countdowns",
    "health",
    "money",
    "library",
    "review",
    "journal",
    "calendar",
    "focus",
    "statistics",
    "needs",
];
const AREAS_WITHOUT_A_CHOICE: &[&str] = &["projects", BIG_GOALS, "goals", "countdowns", "health", "needs"];
pub const PERIODS: &str =
    "days like 2026-12-28..2027-01-03, mon..fri, tomorrow, next or 2027-01, at most 3 months";
pub const FOCUS_PERIODS: &str = "today, week, month, year, last week, or week 2026-12-20";
pub const COLUMNS: &str = "section, date, priority, list or tag";
const LETTERS_FOUND: usize = 200;
const FOUND_IN_A_SHORT_ANSWER: usize = 30;
const DAYS_ON_THE_TIMELINE: i64 = 14;

pub struct AskedFor<'a> {
    pub which: Option<&'a str>,
    pub is_whole: bool,
    pub names: Vec<Private>,
}

pub fn unknown_area(name: &str) -> String {
    format!("unknown area \"{name}\": use one of {}, or the ref of a record", AREAS.join(", "))
}

pub fn asks_for_a_record<'a>(area: &'a str, which: Option<&'a str>) -> Option<(Option<&'a str>, &'a str)> {
    match which.map(str::trim).filter(|which| !which.is_empty()) {
        _ if AREAS.contains(&area) => None,
        None => Some((None, area)),
        Some(which) if which.eq_ignore_ascii_case(short::ALL) && crate::schema::kind(area).is_none() => {
            Some((None, area))
        }
        Some(which) => crate::schema::kind(area).map(|kind| (Some(kind.name), which)),
    }
}

fn is_about_tasks(area: &str) -> bool {
    ["tasks", "board", "matrix"].contains(&area)
}

pub fn asked<'a>(snapshot: &Snapshot, area: &str, which: Option<&'a str>) -> AskedFor<'a> {
    let mut left = which.map(str::trim).filter(|which| !which.is_empty());
    let mut asked = AskedFor { which: None, is_whole: false, names: Vec::new() };
    if is_about_tasks(area)
        && let Some(whole) = left.filter(|which| which.to_lowercase().ends_with(short::ALL))
    {
        let is_part = matches!(filter_and_part(whole, &snapshot.tasks), Some((_, Some(Part::All))));
        let is_every_task = whole.eq_ignore_ascii_case(short::ALL);
        if show_exactly(snapshot, area, Some(whole)).is_some() {
            return AskedFor { which: Some(whole), is_whole: is_part || is_every_task, ..asked };
        }
    }
    while let Some(which) = left {
        let (rest, last) = which
            .rsplit_once(char::is_whitespace)
            .map_or((None, which), |(rest, last)| (Some(rest.trim()).filter(|rest| !rest.is_empty()), last));
        if last.eq_ignore_ascii_case(short::ALL) {
            asked.is_whole = true;
        } else if let Some(name) = Private::named(last)
            .filter(|_| [BIG_GOALS, "goals", "needs", "calendar", "review"].contains(&area))
        {
            asked.names.push(name);
        } else {
            break;
        }
        left = rest;
    }
    AskedFor { which: left, ..asked }
}

pub fn check(snapshot: &Snapshot, area: &str, which: Option<&str>) -> Result<(), String> {
    match which {
        Some(which) if AREAS_WITHOUT_A_CHOICE.contains(&area) => {
            Err(format!("{area} has no part \"{which}\": leave it out, or use all"))
        }
        Some(which) if show_exactly(snapshot, area, Some(which)).is_none() => Err(unclear(area, which)),
        _ => Ok(()),
    }
}

pub fn show(snapshot: &Snapshot, name: &str, which: Option<&str>) -> Result<Value, String> {
    if name == PROJECT {
        return brief::read(snapshot, which).map(|brief| as_json(&brief));
    }
    if !AREAS.contains(&name) {
        return Err(unknown_area(name));
    }
    let asked = asked(snapshot, name, which).which;
    check(snapshot, name, asked)?;
    show_exactly(snapshot, name, asked).ok_or_else(|| unclear(name, asked.unwrap_or_default()))
}

fn show_exactly(snapshot: &Snapshot, name: &str, which: Option<&str>) -> Option<Value> {
    let Some(which) = which else { return area(snapshot, name) };
    match name {
        "tasks" => tasks(snapshot, which),
        "board" => board(snapshot, which),
        "matrix" => matrix(snapshot, which),
        "timeline" => timeline(snapshot, which),
        "calendar" => calendar(snapshot, which),
        "focus" => focus(snapshot, which),
        "habits" => habits(snapshot, which),
        "statistics" => statistics(snapshot, which),
        "money" => {
            let slice = slice(snapshot, which)?;
            let river = snapshot.money.rivers.get(&slice.month);
            let mut shown = json!({
                "month": slice.month.strftime("%Y-%m").to_string(), "category": slice.category,
                "currency": snapshot.money.currency,
                "income": river.map(|river| river.income).unwrap_or_default(),
                "spent": river.map(|river| river.spent).unwrap_or_default(),
                "categories": river.map(|river| as_json(&river.categories)),
                "transactions": transactions_of(snapshot, &slice),
            });
            if let Some(only) = &slice.only {
                shown["only"] = json!(only.name());
            }
            Some(shown)
        }
        "library" => Some(json!({ "which": which, "items": items(&snapshot.library, Some(which))? })),
        "review" => {
            let today = snapshot.today.day;
            Some(as_json(&snapshot.review_of(monday_of(day_to_go(which, today, today)?))))
        }
        "journal" => {
            let today = snapshot.today.day;
            Some(journal_on(
                snapshot,
                &Journal::with(&snapshot.entries, day_to_go(which, today, today)?, today),
            ))
        }
        _ => None,
    }
}

pub fn unclear(area: &str, which: &str) -> String {
    match area {
        "calendar" | "timeline" => format!("unclear days \"{which}\": use {PERIODS}"),
        "focus" | "habits" | "statistics" => {
            format!("unclear period \"{which}\": use {FOCUS_PERIODS}")
        }
        "board" => format!(
            "unknown board \"{which}\": use one of {}, and after it, if needed, \"by\" with {COLUMNS}",
            Filter::NAMES
        ),
        "money" => format!(
            "unknown month, category or account \"{which}\": use a month like 2026-11, a category like food, an account like bank or \"transfer\", or a month after one of them"
        ),
        "library" => format!("unknown part \"{which}\": use now, want, done, book, film or article"),
        "review" => format!("unclear week \"{which}\": use its Monday, like 2026-12-14"),
        "journal" => format!("unclear day \"{which}\": use a day like 2026-12-27"),
        _ => format!("unknown list \"{which}\": use one of {}", Filter::NAMES),
    }
}

fn journal_on(snapshot: &Snapshot, journal: &Journal) -> Value {
    let mut shown = as_json(journal);
    shown["days_that_matter"] = days_that_matter(snapshot, journal.day);
    shown
}

fn area(snapshot: &Snapshot, name: &str) -> Option<Value> {
    Some(match name {
        "tasks" => as_json(&snapshot.tasks),
        "projects" => as_json(&snapshot.projects),
        "board" => board(snapshot, "all")?,
        "matrix" => matrix(snapshot, "all")?,
        "timeline" => timeline_between(snapshot, snapshot.today.day, DAYS_ON_THE_TIMELINE - 1),
        BIG_GOALS => as_json(&snapshot.big_goals.all),
        "goals" => as_json(&snapshot.today.goals),
        "habits" => habits(snapshot, "week")?,
        "countdowns" => as_json(&snapshot.countdowns),
        "statistics" => statistics(snapshot, "week")?,
        "health" => as_json(&snapshot.health),
        "money" => as_json(&snapshot.money),
        "library" => as_json(&snapshot.library),
        "review" => as_json(&snapshot.review),
        "journal" => journal_on(snapshot, &snapshot.journal),
        "calendar" => as_json(&snapshot.calendar.around(snapshot.today.day)),
        "focus" => focus(snapshot, "week")?,
        "needs" => as_json(&snapshot.needs),
        _ => return None,
    })
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Part {
    All,
    Done,
}

pub(crate) fn groups_of<'a>(tasks: &'a Tasks, filter: &Filter, day: Date) -> Vec<Group<'a>> {
    groups(tasks, filter, Arrangement::usual(filter, tasks), day)
}

pub(crate) fn filter_and_part(which: &str, tasks: &Tasks) -> Option<(Filter, Option<Part>)> {
    if let Some(filter) = Filter::read(which, tasks) {
        return Some((filter, None));
    }
    let (list, part) = which.trim().rsplit_once(char::is_whitespace)?;
    let part = match part.to_lowercase().as_str() {
        "all" => Part::All,
        "done" => Part::Done,
        _ => return None,
    };
    let filter = Filter::read(list, tasks).filter(|filter| matches!(filter, Filter::List(_)))?;
    Some((filter, Some(part)))
}

pub fn tasks(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (tasks, day) = (&snapshot.tasks, snapshot.today.day);
    let (filter, asked) = filter_and_part(which, tasks)?;
    let mut groups = groups_of(tasks, &filter, day);
    let is_done = |group: &Group<'_>| group.key == GroupKey::Finished;
    let done = groups.iter().filter(|group| is_done(group)).map(|group| group.tasks.len()).sum::<usize>();
    let leaves_out_done = asked.is_none() && matches!(filter, Filter::List(_)) && done > 0;
    match asked {
        Some(Part::Done) => groups.retain(is_done),
        _ if leaves_out_done => groups.retain(|group| !is_done(group)),
        _ => {}
    }
    let groups: Vec<Value> = groups
        .into_iter()
        .map(|group| match group.title.as_str() {
            "" => json!({ "tasks": group.tasks }),
            title => json!({ "group": title, "tasks": group.tasks }),
        })
        .collect();
    let mut shown = json!({ "which": filter.name(), "title": filter.title(tasks), "groups": groups });
    if leaves_out_done {
        shown["left_out"] =
            json!({ "done": done, "more": format!("life show tasks {} done", filter.name()) });
    }
    if let Some(own) = filter.own(tasks) {
        shown["asks_for"] = json!(own.asks.told(tasks));
    }
    Some(shown)
}

pub(crate) struct Board<'a> {
    pub filter: Filter,
    pub by: String,
    pub columns: Vec<Group<'a>>,
}

pub(crate) fn board_of<'a>(snapshot: &'a Snapshot, which: &str) -> Option<Board<'a>> {
    let (tasks, day) = (&snapshot.tasks, snapshot.today.day);
    let (which, by) = match which.rsplit_once(" by ") {
        Some((which, by)) if Grouping::named(by.trim()).is_some() => (which, Some(by.trim())),
        _ => (which, None),
    };
    let filter = Filter::read(which.trim(), tasks)?;
    let usual = TasksView::Board.arranged(Arrangement::usual(&filter, tasks));
    let group = match by {
        Some(by) => Grouping::named(by).filter(|group| Grouping::offered(&filter, tasks).contains(group))?,
        None => usual.group,
    };
    let columns = columns(tasks, &filter, Arrangement { group, ..usual }, day);
    Some(Board { by: group.title().to_lowercase(), filter, columns })
}

pub fn board(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let Board { filter, by, columns } = board_of(snapshot, which)?;
    let column = |column: &Group<'_>| json!({ "column": column.title, "tasks": column.tasks });
    let columns: Vec<Value> = columns.iter().map(column).collect();
    let title = filter.title(&snapshot.tasks);
    Some(json!({ "which": filter.name(), "title": title, "by": by, "columns": columns }))
}

pub(crate) struct Matrix<'a> {
    pub filter: Filter,
    pub fields: Vec<(&'a Rule, Vec<&'a Entry>)>,
    pub in_no_field: Vec<&'a Entry>,
}

pub(crate) fn matrix_of<'a>(snapshot: &'a Snapshot, which: &str) -> Option<Matrix<'a>> {
    let (tasks, day) = (&snapshot.tasks, snapshot.today.day);
    let filter = Filter::read(which, tasks)?;
    let arrangement = TasksView::Matrix.arranged(Arrangement::usual(&filter, tasks));
    let mut groups = groups(tasks, &filter, arrangement, day);
    let mut held_by = |quarter: Option<Quarter>| -> Vec<&'a Entry> {
        let group = groups.iter_mut().find(|group| group.key == GroupKey::Quarter(quarter));
        group.map(|group| std::mem::take(&mut group.tasks)).unwrap_or_default()
    };
    let fields = tasks.matrix.rules.iter().map(|rule| (rule, held_by(Some(rule.quarter)))).collect();
    let in_no_field = held_by(None);
    Some(Matrix { filter, fields, in_no_field })
}

pub fn matrix(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let Matrix { filter, fields, in_no_field } = matrix_of(snapshot, which)?;
    let field = |(rule, tasks): &(&Rule, Vec<&Entry>)| {
        json!({
            "place": rule.quarter, "title": rule.title, "is_the_usual_rule": rule.is_usual(),
            "rule": {
                "priorities": rule.priorities, "date": rule.date, "lists": rule.lists, "tags": rule.tags,
            },
            "tasks": tasks,
        })
    };
    let fields: Vec<Value> = fields.iter().map(field).collect();
    let title = filter.title(&snapshot.tasks);
    Some(json!({ "which": filter.name(), "title": title, "fields": fields, "in_no_field": in_no_field }))
}

pub fn timeline(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (first, last) = period_from_text(which, snapshot.today.day)?;
    Some(timeline_between(snapshot, first, days_between(first, last)))
}

fn timeline_between(snapshot: &Snapshot, first: Date, days: i64) -> Value {
    let (tasks, today) = (&snapshot.tasks, snapshot.today.day);
    let last = first.saturating_add(days.days());
    let every_task = || Filter::All.tasks(tasks, today).into_iter();
    let mut bars: Vec<(Date, Date, &Entry)> =
        every_task().filter_map(|entry| Some((entry.day?, entry.final_day()?, entry))).collect();
    bars.sort_by_key(|(from, to, _)| (*from, *to));
    let shown: Vec<Value> = bars
        .iter()
        .filter(|(from, to, _)| *from <= last && *to >= first)
        .map(|(from, to, entry)| {
            json!({
                "ref": entry.reference, "text": entry.text, "day": from, "last_day": to,
                "days": days_between(*from, *to) + 1,
                "list": entry.list.as_ref().and_then(|list| tasks.list(list)).map(|list| &list.title),
                "section": entry.section, "priority": entry.priority, "repeat": entry.repeat,
                "is_late": *to < today,
            })
        })
        .collect();
    json!({
        "from": first, "to": last, "today": today, "tasks": shown,
        "open_before": bars.iter().filter(|(_, to, _)| *to < first).count(),
        "open_after": bars.iter().filter(|(from, ..)| *from > last).count(),
        "without_a_date": every_task().filter(|entry| entry.day.is_none()).count(),
    })
}

pub fn calendar(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (first, last) = period_from_text(which, snapshot.today.day)?;
    let days: Vec<Value> = first
        .series(1.day())
        .take_while(|day| *day <= last)
        .map(|day| {
            let mut things: Vec<&Plan> = snapshot.calendar.on(day).iter().collect();
            things.sort_by_key(|plan| (plan.starts().is_none(), plan.starts()));
            json!({
                "day": day,
                "weekday": day.strftime("%A").to_string(),
                "things": things,
                "free": free_on(&snapshot.calendar, day),
            })
        })
        .collect();
    let counted = json!({
        "from": clock(MORNING), "until": clock(EVENING), "least_minutes": LEAST_FREE,
        "minutes_of_a_thing_without_a_length": UNKNOWN_LENGTH,
    });
    Some(json!({ "from": first, "to": last, "free_is_counted": counted, "days": days }))
}

fn days_that_matter(snapshot: &Snapshot, day: Date) -> Value {
    snapshot.countdowns.on(day).map(|(_, label)| json!(label)).collect()
}

pub(crate) fn period_and_day(which: &str, today: Date) -> Option<(Period, Date)> {
    let words: Vec<&str> = which.split_whitespace().collect();
    Some(match words.as_slice() {
        [period] => match Period::read(period) {
            Some(period) => (period, today),
            None => (Period::Day, day_to_go(period, today, today)?),
        },
        ["last", period] => {
            let period = Period::read(period)?;
            (period, period.step(today, -1))
        }
        [period, day] => (Period::read(period)?, day_to_go(day, today, today)?),
        _ => return None,
    })
}

pub fn habits(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (period, day) = period_and_day(which, snapshot.today.day)?;
    let (first, last) = (period.first(day), period.last(day));
    let one = |habit: &HabitToday| {
        let mut shown = as_json(habit);
        let days = habit.days.range(first..=last).map(|(day, done)| match &habit.daily {
            Some(_) => json!({ "day": day, "amount": done.amount, "of": done.of, "done": done.is_done() }),
            None => json!({ "day": day, "done": done.is_done() }),
        });
        shown["days"] = days.collect();
        shown
    };
    let resting = |state: HabitState| -> Vec<Value> {
        snapshot.today.resting.iter().filter(|habit| habit.state == state).map(one).collect()
    };
    Some(json!({
        "days_from": first, "days_to": last,
        "active": snapshot.today.habits.iter().map(one).collect::<Vec<_>>(),
        "paused": resting(HabitState::Paused), "archived": resting(HabitState::Archived),
    }))
}

pub fn statistics(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let (period, day) = period_and_day(which, snapshot.today.day)?;
    let seen = Statistics::of(snapshot, period, day, now_on(snapshot));
    let mut tasks = as_json(&seen.tasks);
    let bars = seen.tasks.bars.iter().filter(|(_, count)| *count > 0);
    tasks["by_day_or_month"] = bars.map(|(from, count)| json!({ "from": from, "finished": count })).collect();
    let focus = &seen.focus;
    Some(json!({
        "period": period, "from": seen.first, "to": seen.last,
        "tasks": tasks,
        "habits": seen.habits,
        "focus": {
            "minutes": focus.total.minutes, "time": length_text(focus.total.minutes),
            "rounds": focus.total.rounds, "minutes_before": focus.before.minutes,
        },
    }))
}

pub(crate) fn now_on(snapshot: &Snapshot) -> DateTime {
    let now = Zoned::now().datetime();
    if now.date() == snapshot.today.day { now } else { snapshot.today.day.to_datetime(Time::MAX) }
}

pub fn focus(snapshot: &Snapshot, which: &str) -> Option<Value> {
    let today = snapshot.today.day;
    let (period, day) = period_and_day(which, today)?;
    let seen = snapshot.focus.statistics(period, day, today.to_datetime(Time::MAX));
    let told = |minutes: u32| length_text(minutes);
    let shares = |shares: &[Share]| -> Vec<Value> {
        let one = |share: &Share| {
            let mut shown = as_json(share);
            shown["time"] = json!(told(share.minutes));
            shown
        };
        shares.iter().map(one).collect()
    };
    let bars = seen.bars.iter().filter(|(_, minutes)| *minutes > 0);
    let bars: Vec<Value> = bars.map(|(from, minutes)| json!({ "from": from, "minutes": minutes })).collect();
    Some(json!({
        "period": period, "from": seen.first, "to": seen.last,
        "minutes": seen.total.minutes, "time": told(seen.total.minutes), "rounds": seen.total.rounds,
        "period_before": { "minutes": seen.before.minutes, "rounds": seen.before.rounds },
        "lists": shares(&seen.lists), "tasks": shares(&seen.tasks), "tags": shares(&seen.tags),
        "by_day_or_month": bars,
        "busiest_hours": seen.busiest_hours().map(|(from, to)| format!("{from:02}:00-{to:02}:00")),
        "records": snapshot.focus.between(seen.first, seen.last).collect::<Vec<_>>(),
    }))
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Found {
    pub kind: &'static str,
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub sort: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<&'static str>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub place: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<String>,
    #[serde(skip)]
    private: Option<Private>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Findings {
    pub words: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<Date>,
    pub is_only_close: bool,
    pub count: usize,
    pub things: Vec<Found>,
}

pub fn find(store: &Store, snapshot: &Snapshot, words: &str, most: usize) -> Findings {
    let index = Index::for_an_assistant(store, snapshot);
    let (typed, matches) = index.find(words, most);
    let private_big_goal = |thing: &Thing| match &thing.what {
        What::BigGoal(goal) | What::Milestone { big_goal: goal, .. } => {
            snapshot.big_goals.get(goal).and_then(BigGoal::private)
        }
        _ => None,
    };
    let is_about_a_big_sum = |thing: &Thing| private_big_goal(thing).is_some();
    let found = |thing: &Thing| Found {
        kind: thing.what.kind(),
        reference: thing.what.reference(),
        title: match thing.what {
            What::Milestone { .. } if is_about_a_big_sum(thing) => "A milestone".to_owned(),
            _ => thing.title.clone(),
        },
        sort: thing.sort,
        state: match thing.state {
            State::Open => None,
            State::Closed(told) => Some(told),
        },
        place: thing.place.clone(),
        day: thing.day,
        line: thing.line_found(&typed).map(|(line, _)| line).filter(|_| !is_about_a_big_sum(thing)),
        private: match &thing.what {
            What::Goal(reference) => snapshot.private_goals.get(reference).copied(),
            What::BigGoal(_) | What::Milestone { .. } => private_big_goal(thing),
            what => Private::of_kind(what.kind()),
        },
    };
    Findings {
        words: words.trim().to_owned(),
        day: DayTyped::read(words, snapshot.today.day).filter(|day| day.is_clear).map(|day| day.day),
        is_only_close: typed.is_corrected() && matches.count > 0,
        count: matches.count,
        things: matches.best.into_iter().map(|(_, thing)| found(thing)).collect(),
    }
}

impl Found {
    fn is_a_record(&self) -> bool {
        self.kind != "measure"
    }

    pub fn told(&self, today: Date) -> String {
        let day = self.day.map(|day| day_told(day, today));
        let is_open = self.private.is_none();
        let place = (is_open && !self.place.is_empty()).then(|| shortened(&self.place, LETTERS_FOUND));
        let state = self.state.map(str::to_owned);
        let about = [Some(self.sort.to_owned()), state, place, day].into_iter().flatten();
        let about = one_line(&about.collect::<Vec<_>>().join(", "));
        let line = self.line.as_ref().filter(|_| is_open);
        let line = line.map(|line| format!("\n    {}", shortened(line, LETTERS_FOUND))).unwrap_or_default();
        let title = match self.private.filter(|_| self.kind == "goal") {
            Some(private) => format!("A goal about {}", private.name()),
            None => shortened(&self.title, LETTERS_FOUND),
        };
        format!("{title}: {about} ({} {}){line}", self.kind, self.reference)
    }
}

impl Findings {
    pub fn told(&self, today: Date, caller: Caller) -> String {
        let letters = match self.things.len() {
            0..=FOUND_IN_A_SHORT_ANSWER => LETTERS_OF_A_SHORT_ANSWER,
            _ => LETTERS_OF_A_WHOLE_ANSWER,
        };
        let mut shown = self.things.len();
        loop {
            let text = self.first_told(shown, today, caller);
            if shown == 0 || text.chars().count() <= letters {
                return text;
            }
            shown -= 1;
        }
    }

    fn first_told(&self, shown: usize, today: Date, caller: Caller) -> String {
        let words = shortened(&self.words, LETTERS_FOUND);
        let things = &self.things[..shown];
        let mut lines = Vec::new();
        if let Some(day) = self.day {
            lines.push(day.strftime("%A, %-d %B %Y: a day (calendar %Y-%m-%d)").to_string());
        }
        match (self.count, self.is_only_close) {
            (0, _) if self.day.is_none() => lines.push(format!("nothing found for \"{words}\"")),
            (_, true) => lines.push(format!("nothing has exactly \"{words}\", this is close:")),
            _ => {}
        }
        lines.extend(things.iter().map(|thing| thing.told(today)));
        if self.count > shown {
            lines.push(format!("{} more, add a word to see less", self.count - shown));
        }
        let private = || things.iter().filter_map(|thing| Some((thing, thing.private?)));
        let names = Private::ALL.into_iter().filter(|name| private().any(|(_, private)| private == *name));
        let names: Vec<&str> = names.map(Private::name).collect();
        if let Some((first, _)) = private().find(|(thing, _)| thing.is_a_record()) {
            let how = caller.record(first.kind, &first.reference);
            lines.push(format!("Sums about {} are left out. One of them: {how}", names.join(" and ")));
        }
        lines.join("\n")
    }
}

pub fn today(snapshot: &Snapshot) -> Value {
    let mut today = as_json(&snapshot.today);
    today["needs"] = as_json(&snapshot.needs);
    today["countdowns"] = snapshot.countdowns.shown_today().map(as_json).collect();
    today
}

pub fn record(record: &Record) -> Value {
    let mut fields = Fields::new();
    fields.insert("ref".to_owned(), json!(record.reference));
    fields.extend(record.fields.clone());
    Value::Object(without_its_address(fields))
}

fn without_its_address(mut fields: Fields) -> Fields {
    if let Some(address) = fields.remove("url") {
        let host = address.as_str().and_then(host_of).unwrap_or_default();
        fields.insert("host".to_owned(), json!(host));
    }
    fields
}

fn change(change: &Change) -> Value {
    let mut change = change.clone();
    if let Change::Set { fields, .. } = &mut change {
        *fields = without_its_address(std::mem::take(fields));
    }
    as_json(&change)
}

pub fn question(question: &Question) -> Value {
    let mut told = as_json(question);
    let before = question.before().iter().cloned();
    told["changes"] = question.changes.iter().map(change).collect();
    told["told"] = json!(question.told_to_an_assistant());
    told["before"] = before.map(|fields| json!(fields.map(without_its_address))).collect();
    told
}

fn as_json(view: &impl Serialize) -> Value {
    serde_json::to_value(view).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Author, Change, demo, fields};
    use jiff::civil::date;

    #[test]
    fn a_list_a_tag_and_a_day_are_shown_by_name() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let day = date(2026, 12, 27);
        demo::fill(&mut store, day).unwrap();
        let snapshot = Snapshot::of(&store, day, day);
        let work = tasks(&snapshot, "~work").unwrap();
        assert_eq!((&work["title"], &work["groups"][0]["group"]), (&json!("Work"), &json!("Website")));
        assert_eq!(work["groups"][0]["tasks"][0]["text"], "Finish the pricing page");
        assert_eq!(tasks(&snapshot, "#calls").unwrap()["which"], "#calls");
        assert_eq!(tasks(&snapshot, "today").unwrap()["groups"][0]["group"], "Left from earlier");
        assert_eq!(tasks(&snapshot, "~nothing"), None);
    }

    #[test]
    fn the_board_the_matrix_and_the_timeline_answer_in_plain_words() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let day = date(2026, 12, 27);
        demo::fill(&mut store, day).unwrap();
        let snapshot = Snapshot::of(&store, day, day);
        let shown = |area: &str, which: Option<&str>| show(&snapshot, area, which).unwrap();
        let named = |shown: &Value, groups: &str, title: &str| -> Vec<String> {
            let groups = shown[groups].as_array().unwrap().iter();
            groups.map(|group| group[title].as_str().unwrap().to_owned()).collect()
        };
        let work = shown("board", Some("~work"));
        assert_eq!(named(&work, "columns", "column"), ["Website", "Clients", "Done"]);
        let by_priority = shown("board", Some("~work by priority"));
        assert_eq!(by_priority["by"], "priority");
        assert_eq!(named(&by_priority, "columns", "column")[..2], ["High priority", "Medium priority"]);
        let matrix = shown("matrix", None);
        assert_eq!(named(&matrix, "fields", "place"), ["important-urgent", "important", "urgent", "neither"]);
        let first = &matrix["fields"][0];
        assert_eq!(first["rule"]["date"], "within 2 days");
        assert_eq!(first["rule"]["priorities"], json!(["high", "medium", "top"]));
        assert!(matrix["fields"].as_array().unwrap().iter().all(|field| field["tasks"][0].is_object()));
        assert_eq!(matrix["in_no_field"], json!([]));
        assert_eq!(shown("matrix", Some("~work"))["title"], "Work");
        let timeline = shown("timeline", None);
        assert_eq!((&timeline["from"], &timeline["to"]), (&json!("2026-12-27"), &json!("2027-01-09")));
        let long = |task: &&Value| task["days"].as_i64() > Some(1);
        assert!(timeline["tasks"].as_array().unwrap().iter().filter(long).count() > 1, "{timeline:#}");
        assert!(timeline["open_before"].as_u64() > Some(0) && timeline["without_a_date"].as_u64() > Some(0));
        assert_eq!(shown("timeline", Some("2027-01"))["to"], "2027-01-31");
        for (area, which, told) in [
            ("board", "~nothing", "unknown board"),
            ("board", "~work by mood", "section, date, priority"),
            ("matrix", "~nothing", "unknown list"),
            ("timeline", "sometimes", "unclear days"),
            ("mood", "today", "unknown area"),
        ] {
            let problem = show(&snapshot, area, Some(which)).unwrap_err();
            assert!(problem.contains(told), "{problem}");
        }
    }

    #[test]
    fn everything_is_found_with_its_ref_and_told_in_one_line() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let day = date(2026, 12, 27);
        demo::fill(&mut store, day).unwrap();
        let snapshot = Snapshot::of(&store, day, day);
        let found = find(&store, &snapshot, "work", 3);
        let list = Found {
            kind: "list",
            reference: "work".to_owned(),
            title: "Work".to_owned(),
            sort: "list",
            state: None,
            place: String::new(),
            day: None,
            line: None,
            private: None,
        };
        assert_eq!((found.things.len(), &found.things[0]), (3, &list));
        let told = found.told(day, Caller::Command);
        assert!(told.starts_with("Work: list (list work)\n"), "{told}");
        assert!(told.contains(&format!("\n{} more, add a word to see less", found.count - 3)), "{told}");
        assert!(told.contains("Client work: income") && !told.contains("3400"), "{told}");
        let close = find(&store, &snapshot, "pricng", 10).told(day, Caller::Command);
        assert!(
            close.starts_with(
                "nothing has exactly \"pricng\", this is close:\nFinish the pricing page: task, "
            )
        );
        assert_eq!(
            find(&store, &snapshot, "12 jan", 10).told(day, Caller::Command),
            "Tuesday, 12 January 2027: a day (calendar 2027-01-12)"
        );
        assert_eq!(
            find(&store, &snapshot, "xyzzy", 10).told(day, Caller::Command),
            "nothing found for \"xyzzy\""
        );
        let shown = as_json(&find(&store, &snapshot, "back up", 10));
        assert_eq!((&shown["things"][0]["kind"], &shown["count"]), (&json!("entry"), &json!(1)));
    }

    #[test]
    fn some_days_are_shown_with_their_things_and_the_free_time_between_them() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let day = date(2026, 12, 27);
        let entry = |text: &str, more: Fields| {
            let mut fields = fields! { "type": "task", "text": text, "state": "open" };
            fields.extend(more);
            Change::create("entry", fields)
        };
        let changes = vec![
            entry("Write", fields! { "day": "2026-12-28", "time": "09:00", "minutes": 120 }),
            entry("Trip", fields! { "day": "2026-12-28", "last_day": "2026-12-30" }),
        ];
        store.commit(Author::Me, changes).unwrap();
        let snapshot = Snapshot::of(&store, day, day);
        let shown = calendar(&snapshot, "2026-12-28..2026-12-30").unwrap();
        let days = shown["days"].as_array().unwrap();
        assert_eq!((days.len(), &days[0]["weekday"]), (3, &json!("Monday")));
        let texts = |day: usize| -> Vec<&str> {
            let things = days[day]["things"].as_array().unwrap().iter();
            things.map(|thing| thing["text"].as_str().unwrap()).collect()
        };
        assert_eq!((texts(0), texts(1), texts(2)), (vec!["Write", "Trip"], vec!["Trip"], vec!["Trip"]));
        assert_eq!(days[0]["things"][0]["until"], "11:00");
        assert_eq!(days[2]["things"][0]["last_day"], "2026-12-30");
        assert_eq!(
            days[0]["free"],
            json!([
                { "from": "07:00", "until": "09:00", "minutes": 120 },
                { "from": "11:00", "until": "21:00", "minutes": 600 },
            ])
        );
        for which in ["today", "tomorrow", "next", "mon..fri", "2027-01", "01-05", "2026-12-20..2026-12-22"] {
            assert!(calendar(&snapshot, which).is_some(), "{which}");
        }
        for which in ["", "soon", "2026-12-30..2026-12-28", "2026-01-01..2027-01-01"] {
            assert_eq!(calendar(&snapshot, which), None, "{which}");
        }
    }
}
