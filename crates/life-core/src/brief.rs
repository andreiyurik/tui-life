use crate::project::{DECISION, FACT, Project, Stage, tasks_by_step};
use crate::snapshot::Snapshot;
use crate::tasks::{List, Tasks};
use crate::text::length_text;
use crate::today::{Entry, EntryState, EntryType, Priority};
use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::BTreeMap;
use std::fmt::Write;

pub const FORM: &str = "life.project/1";
pub const DAYS_BACK: i64 = 14;
const ALL: &str = "all";
const TASKS: usize = 12;
const EVENTS: usize = 10;
const KEPT_NOTES: usize = 10;
const OTHER_NOTES: usize = 5;
const LATELY: usize = 8;
const FILES: usize = 10;
const DONE_IN_ALL: usize = 100;
const MOST_NAMES: usize = 30;

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Aim {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub due: Date,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Step {
    #[serde(rename = "ref")]
    pub reference: String,
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub state: Option<EntryState>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub day: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_day: Option<Date>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub month: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub time: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub top: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub priority: Option<Priority>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub section: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub goal: Option<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_details: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subtasks: Vec<Step>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Focus,
    Done,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Lately {
    pub day: Date,
    pub what: What,
    pub text: String,
    #[serde(rename = "ref")]
    pub reference: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub minutes: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Path {
    #[serde(rename = "ref")]
    pub reference: String,
    pub path: String,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct LeftOut {
    pub open_tasks: usize,
    pub done_tasks: usize,
    pub details: usize,
    pub events: usize,
    pub decisions: usize,
    pub facts: usize,
    pub notes: usize,
    pub lately: usize,
    pub files: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Brief {
    pub form: &'static str,
    pub written: Date,
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub state: Option<Stage>,
    pub state_is_assumed: bool,
    pub since: Option<Date>,
    pub purpose: Option<String>,
    pub waiting_for: Option<String>,
    pub ask_on: Option<Date>,
    pub next_step: Option<String>,
    pub quiet_days: i64,
    pub goals: Vec<Aim>,
    pub tasks_done: usize,
    pub tasks_open: usize,
    pub focus_minutes_this_week: u32,
    pub focus_minutes_in_all: u32,
    pub open_tasks: Vec<Step>,
    pub events: Vec<Step>,
    pub decisions: Vec<Step>,
    pub facts: Vec<Step>,
    pub notes: Vec<Step>,
    pub lately: Vec<Lately>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub done_tasks: Vec<Step>,
    pub files: Vec<Path>,
    pub left_out: LeftOut,
    pub more: Option<String>,
    #[serde(skip)]
    is_quiet: bool,
}

fn cut<T>(mut all: Vec<T>, most: usize) -> (Vec<T>, usize) {
    let left_out = all.len().saturating_sub(most);
    all.truncate(most);
    (all, left_out)
}

fn project_named<'a>(snapshot: &'a Snapshot, name: &str) -> Option<&'a Project> {
    let name = name.trim().trim_start_matches('~');
    let is_named = |list: &&List| list.is_active() && list.is_named(name);
    let by_reference = snapshot.projects.get(name);
    by_reference.or_else(|| snapshot.projects.get(&snapshot.tasks.lists.iter().find(is_named)?.reference))
}

fn names_to_choose_from(snapshot: &Snapshot) -> String {
    let (projects, others): (Vec<&Project>, Vec<&Project>) =
        snapshot.projects.all.iter().partition(|project| project.state.is_some());
    let names = if projects.is_empty() { others } else { projects };
    let titles: Vec<&str> = names.iter().take(MOST_NAMES).map(|project| project.title.as_str()).collect();
    if titles.is_empty() {
        return "there is none yet, life add \"project Website\" makes one".to_owned();
    }
    format!("one of {}", titles.join(", "))
}

pub fn read(snapshot: &Snapshot, which: Option<&str>) -> Result<Brief, String> {
    let which = which.map(str::trim).filter(|which| !which.is_empty());
    let which =
        which.ok_or_else(|| format!("show project needs a name: {}", names_to_choose_from(snapshot)))?;
    let shorter =
        || which.rsplit_once(char::is_whitespace).filter(|(_, last)| last.eq_ignore_ascii_case(ALL));
    if let Some(project) = project_named(snapshot, which) {
        return Ok(Brief::of(snapshot, project, false));
    }
    shorter()
        .and_then(|(name, _)| project_named(snapshot, name))
        .map(|project| Brief::of(snapshot, project, true))
        .ok_or_else(|| {
            let names = names_to_choose_from(snapshot);
            format!("there is no project \"{which}\": use {names}")
        })
}

fn step(entry: &Entry, shows_details: bool) -> Step {
    let is_task = entry.entry_type == EntryType::Task;
    let details = entry.details.clone();
    Step {
        reference: entry.reference.clone(),
        text: entry.text.clone(),
        day: entry.day,
        last_day: entry.last_day,
        month: entry.month.clone(),
        time: entry.time.clone(),
        minutes: entry.minutes,
        top: entry.top,
        priority: entry.priority,
        section: entry.section.clone(),
        repeat: entry.repeat.as_ref().map(ToString::to_string),
        goal: entry.goal.clone(),
        tags: entry.tags.clone(),
        has_details: details.is_some() && !shows_details,
        details: details.filter(|_| shows_details),
        subtasks: entry
            .subtasks
            .iter()
            .filter(|_| is_task)
            .map(|subtask| Step {
                state: Some(subtask.state),
                section: None,
                subtasks: Vec::new(),
                ..step(subtask, shows_details)
            })
            .collect(),
        state: None,
    }
}

fn hidden_details(steps: &[Step]) -> usize {
    steps.iter().map(|step| usize::from(step.has_details) + hidden_details(&step.subtasks)).sum()
}

fn lately(snapshot: &Snapshot, list: &str) -> Vec<Lately> {
    let today = snapshot.today.day;
    let first = today.saturating_sub((DAYS_BACK - 1).days());
    let mut focused: BTreeMap<&str, Lately> = BTreeMap::new();
    let sessions = snapshot.focus.sessions.iter().filter(|session| session.day >= first);
    for session in sessions.filter(|session| session.list_reference.as_deref() == Some(list)) {
        let Some(entry) = session.entry.as_deref() else { continue };
        let line = focused.entry(entry).or_insert_with(|| Lately {
            day: session.day,
            what: What::Focus,
            text: session.name().to_owned(),
            reference: entry.to_owned(),
            minutes: Some(0),
        });
        line.day = line.day.max(session.day);
        line.minutes = line.minutes.map(|minutes| minutes + session.minutes);
    }
    let finished = snapshot.finishes.between(first, today).iter().filter(|task| task.is_in(list));
    let finished = finished.map(|task| Lately {
        day: task.day,
        what: What::Done,
        text: task.text.clone(),
        reference: task.reference.clone(),
        minutes: None,
    });
    let mut lines: Vec<Lately> = focused.into_values().chain(finished).collect();
    lines.sort_by_key(|line| (Reverse(line.day), line.minutes.is_none()));
    lines
}

impl Brief {
    pub fn of(snapshot: &Snapshot, project: &Project, is_whole: bool) -> Self {
        let (tasks, today) = (&snapshot.tasks, snapshot.today.day);
        let list = project.list.as_str();
        let most = |usual: usize| if is_whole { usize::MAX } else { usual };
        let own = |entry: &&Entry| entry.list.as_deref() == Some(list) && entry.state != EntryState::Dropped;
        let is_next = |entry: &Entry| {
            let is_it = |entry: &Entry| Some(&entry.reference) == project.next_step.as_ref();
            is_it(entry) || entry.subtasks.iter().any(is_it)
        };
        let open = tasks_by_step(tasks, list, today).into_iter().filter(|task| task.parent.is_none());
        let open: Vec<Step> = open.map(|task| step(task, is_whole || is_next(task))).collect();
        let (open_tasks, open_left) = cut(open, most(TASKS));

        let is_ahead = |entry: &&Entry| {
            let is_event = entry.entry_type == EntryType::Event && entry.state == EntryState::Open;
            let ends = entry.final_day().map(|day| day.to_string()).or_else(|| entry.month.clone());
            let now =
                if entry.day.is_some() { today.to_string() } else { today.strftime("%Y-%m").to_string() };
            is_event && !entry.expected && ends.is_some_and(|ends| ends >= now)
        };
        let mut events: Vec<&Entry> = snapshot.entries.iter().filter(own).filter(is_ahead).collect();
        events.sort_by_key(|event| (event.day.is_none(), event.day, &event.time));
        let (events, events_left) =
            cut(events.into_iter().map(|event| step(event, is_whole)).collect(), most(EVENTS));

        let mut notes: Vec<&Entry> =
            snapshot.entries.iter().filter(own).filter(|entry| entry.entry_type == EntryType::Note).collect();
        notes.sort_by_key(|note| Reverse(note.day));
        let has_tag = |note: &Entry, wanted: &str| note.tags.iter().any(|tag| tag == wanted);
        let kept = |wanted: &str, note: &&Entry| match wanted {
            DECISION => has_tag(note, DECISION),
            FACT => has_tag(note, FACT) && !has_tag(note, DECISION),
            _ => !has_tag(note, FACT) && !has_tag(note, DECISION),
        };
        let kept = |wanted: &str, usual: usize| {
            let notes = notes.iter().copied().filter(|note| kept(wanted, note));
            let without_mark = |mut note: Step| {
                note.tags.retain(|tag| tag != wanted);
                note
            };
            cut(notes.map(|note| without_mark(step(note, is_whole))).collect(), most(usual))
        };
        let (decisions, decisions_left) = kept(DECISION, KEPT_NOTES);
        let (facts, facts_left) = kept(FACT, KEPT_NOTES);
        let (notes, notes_left) = kept("", OTHER_NOTES);

        let done_tasks = if is_whole { done(tasks, list) } else { Vec::new() };
        let (lately, lately_left) = cut(lately(snapshot, list), most(LATELY));
        let files = project.attachments.iter();
        let files = files.map(|held| Path { reference: held.reference.clone(), path: held.path.clone() });
        let (files, files_left) = cut(files.collect(), most(FILES));
        let shown = [&open_tasks, &events, &decisions, &facts, &notes];
        let left_out = LeftOut {
            open_tasks: open_left,
            done_tasks: project.tasks_done.saturating_sub(done_tasks.len()),
            details: shown.into_iter().map(|steps| hidden_details(steps)).sum(),
            events: events_left,
            decisions: decisions_left,
            facts: facts_left,
            notes: notes_left,
            lately: lately_left,
            files: files_left,
        };
        let more = (left_out != LeftOut::default()).then(|| match is_whole {
            true => format!("life show tasks ~{list} done"),
            false => format!("life show project {list} {ALL}"),
        });
        let goal = |goal: &String| {
            let goal = snapshot.today.goals.iter().find(|known| known.reference == *goal)?;
            Some(Aim { reference: goal.reference.clone(), title: goal.title.clone(), due: goal.due })
        };
        Self {
            form: FORM,
            written: today,
            reference: project.list.clone(),
            title: project.title.clone(),
            state: project.state,
            state_is_assumed: project.state_is_assumed,
            since: project.since,
            purpose: project.purpose.clone(),
            waiting_for: project.waiting_for.clone(),
            ask_on: project.ask_on,
            next_step: project.next_step.clone(),
            quiet_days: project.quiet_days,
            goals: project.goals.iter().filter_map(goal).collect(),
            tasks_done: project.tasks_done,
            tasks_open: project.open_tasks,
            focus_minutes_this_week: project.focus_minutes_this_week,
            focus_minutes_in_all: project.focus_minutes_in_all,
            open_tasks,
            events,
            decisions,
            facts,
            notes,
            lately,
            done_tasks,
            files,
            left_out,
            more,
            is_quiet: project.is_quiet(),
        }
    }

    pub fn markdown(&self) -> String {
        let mut text = format!("# {}\n\n{}\n", one_line(&self.title), self.opening());
        if let Some(purpose) = &self.purpose {
            let _ = writeln!(text, "\n{}", quoted(purpose, ""));
        }
        let _ = write!(text, "\n{}", self.summary());
        let open = format!("Open tasks, {}", self.tasks_open);
        section(&mut text, &open, self.open_tasks.iter().map(|task| self.task(task, "")));
        section(&mut text, "Events", self.events.iter().map(|event| self.thing(event)));
        section(&mut text, "Decisions", self.decisions.iter().map(|note| self.note(note)));
        section(&mut text, "Facts", self.facts.iter().map(|note| self.note(note)));
        section(&mut text, "Notes", self.notes.iter().map(|note| self.note(note)));
        let days = format!("Last {DAYS_BACK} days");
        section(&mut text, &days, self.lately.iter().map(Lately::line));
        section(
            &mut text,
            "Done tasks, the newest first",
            self.done_tasks.iter().map(|task| self.note(task)),
        );
        section(
            &mut text,
            "Files, paths only",
            self.files.iter().map(|file| format!("- {}", one_line(&file.path))),
        );
        if let Some(more) = &self.more {
            let _ = writeln!(text, "\nLeft out: {}. To read it: {more}", self.left_out.told());
        }
        text
    }

    fn opening(&self) -> String {
        let since = self.since.map(|since| format!(" since {since}")).unwrap_or_default();
        let state = match self.state {
            None => "a list that is not on the board of projects".to_owned(),
            Some(stage) if self.state_is_assumed => format!("{}, nobody chose a stage yet", stage.name()),
            Some(Stage::Waiting) => {
                let waiting_for = self.waiting_for.as_deref().map(one_line).unwrap_or_default();
                let ask_on = self.ask_on.map(|day| match self.told(day) {
                    near if near.starts_with(char::is_alphabetic) => format!(", ask again {near}"),
                    date => format!(", ask again on {date}"),
                });
                format!("waiting{since} for {waiting_for}{}", ask_on.unwrap_or_default())
            }
            Some(stage) => format!("{}{since}", stage.name()),
        };
        format!("Project {}, {state}. Written {}.", self.reference, self.written)
    }

    fn summary(&self) -> String {
        let steps = self.open_tasks.iter().flat_map(|task| std::iter::once(task).chain(&task.subtasks));
        let next = steps.into_iter().find(|step| Some(&step.reference) == self.next_step.as_ref());
        let next = next.map(|step| {
            let day = self.days(step).map(|day| format!(", {day}")).unwrap_or_default();
            format!("- Next step: {} (ref {}{day})", one_line(&step.text), step.reference)
        });
        let lacks = (self.state == Some(Stage::Active) && self.next_step.is_none())
            .then(|| "- No next step".to_owned());
        let quiet = self.is_quiet.then(|| format!("- Quiet for {} days", self.quiet_days));
        let goals = self.goals.iter().map(|goal| {
            format!("- Goal: {}, due {} (ref {})", one_line(&goal.title), goal.due, goal.reference)
        });
        let tasks = format!("- Tasks: {} done, {} open", self.tasks_done, self.tasks_open);
        let focus = (self.focus_minutes_in_all > 0).then(|| {
            let (week, all) = (self.focus_minutes_this_week, self.focus_minutes_in_all);
            format!("- Focus: {} this week, {} in all", length_text(week), length_text(all))
        });
        let lines = next.into_iter().chain(lacks).chain(quiet).chain(goals).chain([tasks]).chain(focus);
        lines.fold(String::new(), |text, line| text + &line + "\n")
    }

    fn told(&self, day: Date) -> String {
        let days = crate::series::days_between(self.written, day);
        match days {
            0 => format!("today {day}"),
            1 => format!("tomorrow {day}"),
            _ => day.to_string(),
        }
    }

    fn days(&self, step: &Step) -> Option<String> {
        let last = step.last_day.or(step.day);
        let late = if last.is_some_and(|last| last < self.written) { "late, " } else { "" };
        let time = step.time.as_ref().map(|time| format!(" {time}")).unwrap_or_default();
        match (step.day, step.last_day) {
            (Some(first), Some(last)) => Some(format!("{late}{first} to {last}{time}")),
            (Some(day), None) => Some(format!("{late}{}{time}", self.told(day))),
            (None, _) => step.month.as_ref().map(|month| format!("in {month}")),
        }
    }

    fn facts_of(&self, step: &Step, is_open: bool) -> String {
        let mut facts = vec![format!("ref {}", step.reference)];
        facts.extend(self.days(step).filter(|_| is_open));
        facts.extend(step.top.then(|| "main task".to_owned()));
        facts.extend(step.priority.map(|priority| format!("{} priority", priority.name())));
        facts.extend(step.minutes.map(length_text));
        facts.extend(step.repeat.clone());
        facts.extend(step.section.as_deref().map(one_line));
        let goal = self.goals.iter().find(|goal| Some(&goal.reference) == step.goal.as_ref());
        facts.extend(goal.map(|goal| format!("for {}", one_line(&goal.title))));
        facts.extend(step.tags.iter().map(|tag| format!("#{tag}")));
        facts.extend(step.has_details.then(|| "has details".to_owned()));
        facts.join(", ")
    }

    fn task(&self, task: &Step, indent: &str) -> String {
        let is_done = task.state == Some(EntryState::Done);
        let mark = if is_done { "x" } else { " " };
        let mut lines =
            vec![format!("{indent}- [{mark}] {} ({})", one_line(&task.text), self.facts_of(task, !is_done))];
        let inside = format!("{indent}  ");
        lines.extend(task.details.as_deref().map(|details| quoted(details, &inside)));
        lines.extend(task.subtasks.iter().map(|subtask| self.task(subtask, &inside)));
        lines.join("\n")
    }

    fn thing(&self, event: &Step) -> String {
        self.with_details(format!("- {} ({})", one_line(&event.text), self.facts_of(event, true)), event)
    }

    fn note(&self, note: &Step) -> String {
        let day = note.day.map(|day| format!("{day}: ")).unwrap_or_default();
        self.with_details(format!("- {day}{} ({})", one_line(&note.text), self.facts_of(note, false)), note)
    }

    fn with_details(&self, line: String, step: &Step) -> String {
        match &step.details {
            Some(details) => format!("{line}\n{}", quoted(details, "  ")),
            None => line,
        }
    }
}

fn done(tasks: &Tasks, list: &str) -> Vec<Step> {
    let is_own = |task: &&Entry| task.list.as_deref() == Some(list) && task.parent.is_none();
    let is_once = |task: &&Entry| task.repeat.is_none() && task.series.is_none();
    let mut done: Vec<&Entry> = tasks.done.iter().filter(is_own).filter(is_once).collect();
    done.sort_by_key(|task| Reverse(task.day));
    let short = |task: &Entry| Step {
        reference: task.reference.clone(),
        text: task.text.clone(),
        day: task.day,
        ..Step::default()
    };
    done.into_iter().take(DONE_IN_ALL).map(short).collect()
}

impl Lately {
    fn line(&self) -> String {
        let what = match self.what {
            What::Focus => "focus",
            What::Done => "done",
        };
        let minutes = self.minutes.map(|minutes| format!(", {}", length_text(minutes))).unwrap_or_default();
        format!("- {}: {what} {}{minutes} (ref {})", self.day, one_line(&self.text), self.reference)
    }
}

impl LeftOut {
    fn told(self) -> String {
        let named = [
            (self.open_tasks, "open task", "open tasks"),
            (self.details, "text of details", "texts of details"),
            (self.events, "event", "events"),
            (self.decisions, "decision", "decisions"),
            (self.facts, "fact", "facts"),
            (self.notes, "note", "notes"),
            (self.lately, "thing done lately", "things done lately"),
            (self.files, "path", "paths"),
            (self.done_tasks, "done task", "done tasks"),
        ];
        let told = named.into_iter().filter(|(count, ..)| *count > 0);
        let told = told.map(|(count, one, many)| format!("{count} {}", if count == 1 { one } else { many }));
        told.collect::<Vec<_>>().join(", ")
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn quoted(text: &str, indent: &str) -> String {
    let line = |line: &str| {
        let line: String =
            line.chars().map(|letter| if letter.is_control() { ' ' } else { letter }).collect();
        format!("{indent}> {}", line.trim_end()).trim_end().to_owned()
    };
    text.trim().lines().map(line).collect::<Vec<_>>().join("\n")
}

fn section(text: &mut String, title: &str, lines: impl Iterator<Item = String>) {
    let mut lines = lines.peekable();
    if lines.peek().is_some() {
        let _ = writeln!(text, "\n## {title}\n");
        for line in lines {
            let _ = writeln!(text, "{line}");
        }
    }
}
