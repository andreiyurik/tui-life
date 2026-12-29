use crate::brief::Aim;
use crate::calendar::day_to_go;
use crate::capture::day_from_text;
use crate::clock::Stamp;
use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::focus::{Focus, Period};
use crate::schema::fixed_reference;
use crate::series::days_between;
use crate::store::{Record, Store};
use crate::tasks::{List, Tasks};
use crate::today::{Entry, EntryState, EntryType};
use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

pub const ATTACHMENT: &str = "attachment";
pub const PROJECT: &str = "project";
pub const DECISION: &str = "decision";
pub const FACT: &str = "fact";
pub const OFF: &str = "off";
pub const NEAR_DAYS: i64 = 7;
pub const QUIET_DAYS: i64 = 7;
pub const DAYS_TO_WAIT: i64 = 7;
pub const MOST_ACTIVE: usize = 3;
const WORDS_IN_A_DAY: usize = 3;
const BEFORE_A_DAY: [&str; 5] = ["on", "until", "till", "by", "до"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Idea,
    Active,
    Waiting,
    Done,
}

impl Stage {
    pub const ALL: [Self; 4] = [Self::Idea, Self::Active, Self::Waiting, Self::Done];

    pub fn name(self) -> &'static str {
        match self {
            Self::Idea => "idea",
            Self::Active => "active",
            Self::Waiting => "waiting",
            Self::Done => "done",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Idea => "Idea",
            Self::Active => "Active",
            Self::Waiting => "Waiting",
            Self::Done => "Done",
        }
    }

    pub fn beside(self, by: isize) -> Option<Self> {
        let at = Self::ALL.iter().position(|stage| *stage == self)?;
        Self::ALL.get(at.checked_add_signed(by)?).copied()
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Attachment {
    #[serde(rename = "ref")]
    pub reference: String,
    pub path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Project {
    pub list: String,
    pub title: String,
    pub open_tasks: usize,
    pub attachments: Vec<Attachment>,
    pub state: Option<Stage>,
    pub state_is_assumed: bool,
    pub since: Option<Date>,
    pub waiting_for: Option<String>,
    pub ask_on: Option<Date>,
    pub next_step: Option<String>,
    pub nearest_date: Option<Date>,
    pub tasks_done: usize,
    pub focus_minutes_this_week: u32,
    pub quiet_days: i64,
    pub goals: Vec<String>,
    #[serde(skip)]
    pub focus_minutes_in_all: u32,
    #[serde(skip)]
    pub aims: Vec<Aim>,
    #[serde(skip)]
    pub purpose: Option<String>,
    #[serde(skip)]
    pub tasks_to_finish: usize,
    #[serde(skip)]
    pub is_planned: bool,
    #[serde(skip)]
    place: usize,
}

impl Project {
    pub fn attached(&self, path: &str) -> Option<&Attachment> {
        self.attachments.iter().find(|attachment| attachment.path == path)
    }

    pub fn has_files(&self) -> bool {
        !self.attachments.is_empty()
    }

    pub fn is_quiet(&self) -> bool {
        self.state == Some(Stage::Active) && self.quiet_days >= QUIET_DAYS && !self.is_planned
    }

    pub fn lacks_a_step(&self) -> bool {
        self.state == Some(Stage::Active) && self.next_step.is_none()
    }

    pub fn asks_again(&self, today: Date) -> Option<String> {
        let ask_on = self.ask_on.filter(|_| self.state == Some(Stage::Waiting))?;
        Some(match days_between(ask_on, today) {
            0 => "ask again today".to_owned(),
            1 => "ask again, 1 day late".to_owned(),
            late @ 2.. => format!("ask again, {late} days late"),
            _ => format!("ask again on {}", ask_on.strftime("%a %-d %b")),
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Projects {
    pub all: Vec<Project>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Shown {
    Off,
    #[serde(untagged)]
    In(Stage),
}

impl Shown {
    fn stage(self) -> Option<Stage> {
        match self {
            Self::Off => None,
            Self::In(stage) => Some(stage),
        }
    }
}

#[derive(Deserialize)]
struct ProjectRecord {
    list: String,
    state: Shown,
    purpose: Option<String>,
    waiting_for: Option<String>,
    ask_on: Option<Date>,
}

type StepOrder<'a> = (u8, Option<String>, (bool, Option<&'a str>), u8, &'a str);

pub fn step_order(task: &Entry, today: Date) -> StepOrder<'_> {
    let near = today.saturating_add(NEAR_DAYS.days());
    let group = match task.day {
        Some(day) if task.top && day <= today => 0,
        _ if task.comes_from_a_series() => 4,
        Some(day) if day <= near => 1,
        None if task.month.is_none() => 2,
        _ => 3,
    };
    let when = task.day.map(|day| day.to_string()).or_else(|| task.month.clone());
    let time = task.time.as_deref();
    let priority = task.priority.map_or(u8::MAX, |priority| priority as u8);
    (group, when, (time.is_none(), time), priority, &task.order)
}

pub fn tasks_by_step<'a>(tasks: &'a Tasks, list: &str, today: Date) -> Vec<&'a Entry> {
    let mut own: Vec<&Entry> = tasks.open.iter().filter(|task| task.list.as_deref() == Some(list)).collect();
    own.sort_by(|one, other| step_order(one, today).cmp(&step_order(other, today)));
    own
}

fn text_of<'a>(record: &'a Record, field: &str) -> Option<&'a str> {
    record.fields.get(field).and_then(Value::as_str)
}

fn attachments_of<'a>(store: &'a Store, list: &'a str) -> impl Iterator<Item = &'a Record> {
    store.records(ATTACHMENT).filter(move |record| text_of(record, "list") == Some(list))
}

#[derive(Default)]
struct Gathered {
    changed_at: i64,
    focused_on: Option<Date>,
    nearest: Option<Date>,
    is_planned: bool,
    has_tasks: bool,
    done: usize,
    to_finish: usize,
    minutes_this_week: u32,
    minutes_in_all: u32,
}

impl Gathered {
    fn see(&mut self, entry: &Entry, store: &Store, today: Date) {
        let changed = store.record("entry", &entry.reference).map_or(0, |record| record.changed.millis);
        self.changed_at = self.changed_at.max(changed);
        let is_task = entry.entry_type == EntryType::Task;
        self.has_tasks |= is_task;
        if entry.state == EntryState::Dropped {
            return;
        }
        let is_once = entry.repeat.is_none() && entry.series.is_none();
        let is_done = entry.state == EntryState::Done;
        if is_task && is_once && entry.parent.is_none() {
            self.done += usize::from(is_done);
            self.to_finish += 1;
        }
        if is_done || entry.entry_type == EntryType::Note {
            return;
        }
        let is_over = entry.final_day().is_some_and(|last| last < today);
        let date = if is_over { entry.final_day() } else { entry.day_nearest(today) };
        let counts = is_task || !is_over;
        self.nearest = [self.nearest, date.filter(|_| counts)].into_iter().flatten().min();
        let this_month = today.strftime("%Y-%m").to_string();
        let has_a_month = entry.month.as_ref().is_some_and(|month| *month >= this_month);
        self.is_planned |= is_once && ((date.is_some() && !is_over) || has_a_month);
    }
}

fn gathered(store: &Store, entries: &[Entry], focus: &Focus, today: Date) -> BTreeMap<String, Gathered> {
    let mut lists: BTreeMap<String, Gathered> = BTreeMap::new();
    for entry in entries {
        let Some(list) = entry.list.as_deref() else { continue };
        if !lists.contains_key(list) {
            lists.insert(list.to_owned(), Gathered::default());
        }
        if let Some(gathered) = lists.get_mut(list) {
            gathered.see(entry, store, today);
        }
    }
    let week = Period::Week.first(today)..=Period::Week.last(today);
    for session in &focus.sessions {
        let Some(gathered) = session.list_reference.as_ref().and_then(|list| lists.get_mut(list)) else {
            continue;
        };
        gathered.focused_on = gathered.focused_on.max(Some(session.day));
        gathered.minutes_in_all += session.minutes;
        if week.contains(&session.day) {
            gathered.minutes_this_week += session.minutes;
        }
    }
    lists
}

fn goals_by_tasks(tasks: &[&Entry]) -> Vec<String> {
    let mut goals: Vec<(&str, usize)> = Vec::new();
    for goal in tasks.iter().filter_map(|task| task.goal.as_deref()) {
        match goals.iter_mut().find(|(known, _)| *known == goal) {
            Some((_, count)) => *count += 1,
            None => goals.push((goal, 1)),
        }
    }
    goals.sort_by_key(|(_, count)| Reverse(*count));
    goals.into_iter().map(|(goal, _)| goal.to_owned()).collect()
}

fn aim(store: &Store, goal: &str) -> Option<Aim> {
    let record = store.record("goal", goal)?;
    let text = |field: &str| text_of(record, field).map(str::to_owned);
    Some(Aim {
        reference: goal.to_owned(),
        title: text("title")?,
        state: text("state")?,
        due: text("due")?.parse().ok()?,
    })
}

impl Projects {
    pub fn of(store: &Store, tasks: &Tasks, entries: &[Entry], focus: &Focus, today: Date) -> Self {
        let mut gathered = gathered(store, entries, focus, today);
        let project = |(place, list): (usize, &List)| {
            let mut records: Vec<&Record> = attachments_of(store, &list.reference).collect();
            records.sort_by_key(|record| record.created.clone());
            let attachment = |record: &&Record| {
                let path = text_of(record, "path")?.to_owned();
                Some(Attachment { reference: record.reference.clone(), path })
            };
            let seen = gathered.remove(&list.reference).unwrap_or_default();
            let record = store.record(PROJECT, &list.reference);
            let own: Option<ProjectRecord> = record.and_then(Record::read);
            let own = own.filter(|own| own.list == list.reference);
            let assumed =
                (!records.is_empty()).then_some(if seen.has_tasks { Stage::Active } else { Stage::Idea });
            let touched = records.iter().map(|record| &record.created);
            let touched = touched.chain(record.map(|record| &record.changed));
            let touched = touched.chain(store.record("list", &list.reference).map(|record| &record.created));
            let last =
                touched.max_by_key(|stamp| stamp.millis).filter(|stamp| stamp.millis > seen.changed_at);
            let last = match last {
                Some(stamp) => stamp.day(),
                None => day_at(seen.changed_at),
            };
            let last = last.max(seen.focused_on);
            let steps = tasks_by_step(tasks, &list.reference, today);
            let goals = goals_by_tasks(&steps);
            let since = record.and_then(|record| record.state_changed.as_ref()?.day());
            Project {
                list: list.reference.clone(),
                title: list.title.clone(),
                open_tasks: list.open,
                attachments: records.iter().filter_map(attachment).collect(),
                state: own.as_ref().map_or(assumed, |own| own.state.stage()),
                state_is_assumed: own.is_none() && assumed.is_some(),
                since: since.filter(|_| own.as_ref().is_some_and(|own| own.state.stage().is_some())),
                next_step: steps.first().map(|step| step.reference.clone()),
                nearest_date: seen.nearest,
                tasks_done: seen.done,
                focus_minutes_this_week: seen.minutes_this_week,
                quiet_days: last.map_or(0, |last| days_between(last, today)).max(0),
                aims: goals.iter().filter_map(|goal| aim(store, goal)).collect(),
                goals,
                focus_minutes_in_all: seen.minutes_in_all,
                tasks_to_finish: seen.to_finish,
                is_planned: seen.is_planned,
                place,
                waiting_for: own.as_ref().and_then(|own| own.waiting_for.clone()),
                ask_on: own.as_ref().and_then(|own| own.ask_on),
                purpose: own.and_then(|own| own.purpose),
            }
        };
        let mut all: Vec<Project> =
            tasks.lists.iter().enumerate().filter(|(_, list)| list.is_active()).map(project).collect();
        all.sort_by_key(|project| !project.has_files());
        Self { all }
    }

    pub fn get(&self, list: &str) -> Option<&Project> {
        self.all.iter().find(|project| project.list == list)
    }

    pub fn in_stage(&self, stage: Option<Stage>) -> Vec<&Project> {
        let mut projects: Vec<&Project> = self.all.iter().filter(|project| project.state == stage).collect();
        match stage {
            Some(Stage::Waiting) => projects.sort_by_key(|project| (project.ask_on, project.place)),
            Some(Stage::Done) => projects.sort_by_key(|project| (Reverse(project.since), project.place)),
            _ => projects.sort_by_key(|project| project.place),
        }
        projects
    }

    pub fn recorded(store: &Store) -> BTreeSet<String> {
        let is_shown = |record: &&Record| {
            let stage = text_of(record, "state");
            let has_a_stage = Stage::ALL.iter().any(|known| Some(known.name()) == stage);
            has_a_stage && store.record("list", &record.reference).is_some()
        };
        store.records(PROJECT).filter(is_shown).map(|record| record.reference.clone()).collect()
    }

    pub fn holding(&self, attachment: &str) -> Option<(&Project, &Attachment)> {
        self.all.iter().find_map(|project| {
            let held = project.attachments.iter().find(|held| held.reference == attachment)?;
            Some((project, held))
        })
    }
}

fn day_at(millis: i64) -> Option<Date> {
    let stamp = Stamp { millis, count: 0, device: String::new() };
    (millis > 0).then(|| stamp.day()).flatten()
}

pub fn put_in_stage(list: &str, stage: Stage) -> Change {
    moved(list, stage, &Value::Null, &Value::Null)
}

pub fn take_off_the_board(store: &Store, list: &str) -> Change {
    let nothing = Value::Null;
    let known = store.record(PROJECT, list);
    let mut fields = fields! { "list": list, "state": OFF };
    if known.is_some() {
        fields.extend(fields! { "waiting_for": nothing, "ask_on": nothing });
    }
    Change::set(PROJECT, list, fields)
}

pub fn first_stage(list: &str, stage: Stage) -> Change {
    Change::set(PROJECT, list, fields! { "list": list, "state": stage })
}

pub fn move_to_stage(store: &Store, list: &str, stage: Stage) -> Change {
    match store.record(PROJECT, list) {
        Some(_) => put_in_stage(list, stage),
        None => first_stage(list, stage),
    }
}

pub fn reason_and_day(typed: &str, today: Date) -> (String, Option<Date>) {
    let mut words: Vec<&str> = typed.split_whitespace().collect();
    let marked = words.iter().enumerate().find_map(|(at, word)| {
        word.strip_prefix('@').and_then(|day| day_from_text(day, today)).map(|day| (at..at + 1, day))
    });
    let at_the_end = || {
        (1..=WORDS_IN_A_DAY.min(words.len())).rev().find_map(|count| {
            let from = words.len() - count;
            let last = words[from..].join(" ");
            let day = if count == 1 { day_from_text(&last, today) } else { day_to_go(&last, today, today) };
            day.map(|day| (from..words.len(), day))
        })
    };
    let Some((place, day)) = marked.or_else(at_the_end) else { return (words.join(" "), None) };
    let is_at_the_end = place.end == words.len();
    words.drain(place);
    if is_at_the_end && words.last().is_some_and(|word| BEFORE_A_DAY.contains(&word.to_lowercase().as_str()))
    {
        words.pop();
    }
    (words.join(" "), Some(day))
}

pub fn put_to_wait(list: &str, waiting_for: &str, ask_on: Date) -> Change {
    moved(list, Stage::Waiting, &waiting_for.into(), &ask_on.to_string().into())
}

fn moved(list: &str, stage: Stage, waiting_for: &Value, ask_on: &Value) -> Change {
    let fields = fields! { "list": list, "state": stage, "waiting_for": waiting_for, "ask_on": ask_on };
    Change::set(PROJECT, list, fields)
}

pub fn drop_record(store: &Store, list: &str) -> Vec<Change> {
    if store.record(PROJECT, list).is_none() {
        return Vec::new();
    }
    let nothing = Value::Null;
    let emptied =
        fields! { "state": Stage::Idea, "purpose": nothing, "waiting_for": nothing, "ask_on": nothing };
    vec![Change::set(PROJECT, list, emptied), Change::drop(PROJECT, list)]
}

pub(crate) fn with_clean_starts(store: &Store, changes: Vec<Change>) -> Vec<(Change, bool)> {
    let is_live = |list: &str| store.record(PROJECT, list).is_some();
    let drops_project = |change: &Change, list: &str| matches!(change, Change::Drop { kind, reference } if kind == PROJECT && reference == list);
    let mut gone: BTreeSet<String> = changes
        .iter()
        .filter_map(|change| match change {
            Change::Set { kind, reference, fields } if kind == PROJECT => {
                reference.clone().or_else(|| fixed_reference(kind, fields))
            }
            _ => None,
        })
        .filter(|list| !is_live(list))
        .collect();
    let drops: BTreeSet<String> = changes
        .iter()
        .filter_map(|change| match change {
            Change::Drop { kind, reference } if kind == "list" => Some(reference.clone()),
            _ => None,
        })
        .filter(|list| is_live(list) && !changes.iter().any(|change| drops_project(change, list)))
        .collect();
    let mut all = Vec::with_capacity(changes.len());
    for mut change in changes {
        match &mut change {
            Change::Set { kind, reference, fields } if kind == PROJECT => {
                let list = reference.clone().or_else(|| fixed_reference(kind, fields)).unwrap_or_default();
                if gone.remove(&list) {
                    let old = store.once_known(PROJECT, &list).map(|record| &record.fields);
                    for name in old.into_iter().flat_map(Fields::keys) {
                        fields.entry(name.clone()).or_insert(Value::Null);
                    }
                }
            }
            Change::Drop { kind, reference } if kind == PROJECT => {
                gone.insert(reference.clone());
            }
            Change::Set { kind, reference: Some(list), .. }
                if kind == "list" && store.record("list", list).is_none() && is_live(list) =>
            {
                all.push((Change::drop(PROJECT, list.as_str()), false));
                gone.insert(list.clone());
            }
            _ => {}
        }
        let dropped = match &change {
            Change::Drop { kind, reference } if kind == "list" && drops.contains(reference) => {
                Some(reference.clone())
            }
            _ => None,
        };
        all.push((change, true));
        if let Some(list) = dropped {
            all.push((Change::drop(PROJECT, list.as_str()), false));
            gone.insert(list);
        }
    }
    all
}

fn leaves_waiting(fields: &Fields) -> bool {
    fields.get("state").and_then(Value::as_str).is_some_and(|stage| stage != Stage::Waiting.name())
}

pub fn as_a_whole_move(store: &Store, change: Change) -> Change {
    let Change::Set { kind, reference, mut fields } = change else { return change };
    let reference = reference.or_else(|| fixed_reference(&kind, &fields).filter(|_| kind == PROJECT));
    let Some(reference) = reference else { return Change::Set { kind, reference, fields } };
    if kind == PROJECT {
        if store.record(PROJECT, &reference).is_none() && !fields.contains_key("list") {
            fields.insert("list".to_owned(), reference.as_str().into());
        }
        let is_left_over = |known: &Record| leaves_waiting(&known.fields);
        let stays_out = !fields.contains_key("state")
            && store.record(PROJECT, &reference).is_some_and(is_left_over)
            && !["waiting_for", "ask_on"].iter().any(|name| fields.contains_key(*name));
        if leaves_waiting(&fields) || stays_out {
            for name in ["waiting_for", "ask_on"] {
                fields.entry(name).or_insert(Value::Null);
            }
        }
    }
    Change::Set { kind, reference: Some(reference), fields }
}

pub fn unclear_wait(fields: &Fields) -> Vec<String> {
    let has = |name: &str| fields.contains_key(name);
    let waits = fields.get("state").and_then(Value::as_str) == Some(Stage::Waiting.name());
    let mut found = Vec::new();
    if waits && !(has("waiting_for") && has("ask_on")) {
        found.push(
            "waiting needs \"waiting_for\" and \"ask_on\", what it waits for and the day to ask again, like waiting_for=\"their answer\" ask_on=2027-01-08".to_owned(),
        );
    }
    if !waits && (has("waiting_for") || has("ask_on")) {
        found.push("project.waiting_for and \"ask_on\" need the state waiting: add state=waiting to wait, or leave both empty".to_owned());
    }
    found
}

pub fn attach(list: &str, path: &str) -> Change {
    Change::set(ATTACHMENT, format!("{list}/{path}"), fields! { "list": list, "path": path })
}

pub fn detach(attachment: &str) -> Change {
    Change::drop(ATTACHMENT, attachment)
}

pub fn detach_all<'a>(store: &'a Store, list: &'a str) -> impl Iterator<Item = Change> + 'a {
    attachments_of(store, list).map(|record| detach(&record.reference))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lists::drop_list;
    use crate::tasks::new_list;
    use crate::{Author, Snapshot};
    use jiff::civil::date;

    fn projects(store: &Store) -> Projects {
        projects_on(store, date(2026, 12, 29))
    }

    fn projects_on(store: &Store, today: Date) -> Projects {
        Snapshot::of(store, today, today).projects
    }

    fn told(projects: &Projects) -> Vec<String> {
        let paths = |project: &Project| {
            let paths: Vec<&str> = project.attachments.iter().map(|held| held.path.as_str()).collect();
            format!("{}: {}", project.title, paths.join(" "))
        };
        projects.all.iter().map(paths).collect()
    }

    #[test]
    fn a_list_with_files_is_a_project_and_stands_first() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        store.commit(Author::Me, vec![new_list("Groceries", &[]), new_list("Blog", &[])]).unwrap();
        assert_eq!(told(&projects(&store)), ["Groceries: ", "Blog: "]);
        let changes = vec![attach("blog", "~/Blog"), attach("blog", "~/Photos/2026")];
        store.commit(Author::Me, changes).unwrap();
        assert_eq!(told(&projects(&store)), ["Blog: ~/Blog ~/Photos/2026", "Groceries: "]);
        store.commit(Author::Me, vec![attach("blog", "~/Blog")]).unwrap();
        assert_eq!(told(&projects(&store))[0], "Blog: ~/Blog ~/Photos/2026", "the same place is kept once");
        let (project, held) =
            projects(&store).holding("blog/~/Blog").map(|(a, b)| (a.clone(), b.clone())).unwrap();
        assert_eq!((project.title.as_str(), held.path.as_str()), ("Blog", "~/Blog"));
        store.commit(Author::Me, vec![detach("blog/~/Blog")]).unwrap();
        assert_eq!(told(&projects(&store))[0], "Blog: ~/Photos/2026");
    }

    #[test]
    fn what_a_project_waits_for_may_end_with_the_day_to_ask_again() {
        let today = date(2026, 12, 29);
        for (typed, reason, day) in [
            ("their answer", "their answer", None),
            ("their answer fri", "their answer", Some(date(2027, 1, 1))),
            ("the  lawyer on 18 jan", "the lawyer", Some(date(2027, 1, 18))),
            ("photos @01-08 from Olga", "photos from Olga", Some(date(2027, 1, 8))),
            ("ответ банка завтра", "ответ банка", Some(date(2026, 12, 30))),
            ("invoice 15", "invoice 15", None),
            ("on tomorrow", "", Some(date(2026, 12, 30))),
            ("", "", None),
        ] {
            assert_eq!(reason_and_day(typed, today), (reason.to_owned(), day), "{typed}");
        }
    }

    #[test]
    fn two_computers_that_attach_the_same_folder_write_one_record() {
        assert_eq!(attach("blog", "~/Blog").reference().unwrap(), "blog/~/Blog");
        let fields = fields! { "list": "blog", "path": "~/Blog" };
        assert_eq!(crate::schema::fixed_reference(ATTACHMENT, &fields).unwrap(), "blog/~/Blog");
        assert!(crate::schema::problems(ATTACHMENT, &fields).is_empty());
        let loose = fields! { "list": "blog", "path": "Blog" };
        assert_eq!(crate::schema::problems(ATTACHMENT, &loose).len(), 1);
    }

    #[test]
    fn a_dropped_list_lets_its_files_go_and_undo_brings_them_back() {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        store.commit(Author::Me, vec![new_list("Blog", &[]), attach("blog", "~/Blog")]).unwrap();
        store.commit(Author::Me, drop_list(&store, "blog")).unwrap();
        assert_eq!(store.records(ATTACHMENT).count(), 0);
        store.undo(Author::Me).unwrap();
        assert_eq!(told(&projects(&store)), ["Blog: ~/Blog"]);
    }
}
