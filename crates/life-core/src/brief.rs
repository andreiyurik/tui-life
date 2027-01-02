use crate::big_goal::Tied;
use crate::caller::Caller;
use crate::link::{Link, Owner};
use crate::need::counted;
use crate::private::Private;
use crate::project::{DECISION, FACT, PROJECT, Project, Stage, tasks_by_step};
use crate::series::days_between;
use crate::snapshot::Snapshot;
use crate::tasks::{List, Tasks};
use crate::text::{
    length_text, one_line, shortened, with_capital, with_facts, with_plain_ends, without_controls,
};
use crate::today::{Entry, EntryState, EntryType, Priority};
use jiff::ToSpan;
use jiff::civil::Date;
use serde::Serialize;
use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};

pub const FORM: &str = "life.project/1";
pub const DAYS_BACK: i64 = 14;
const TASKS_AREA: &str = "tasks";
const ACTIVE: &str = "active";
const DAYS_WITHOUT_A_YEAR: i64 = 300;
const HOW_TO_DECIDE: &str =
    "None yet. Press a and type decision: One page first, or fact: Olga makes the photos";
const ALL: &str = "all";
const LETTERS_OF_A_LINE: usize = 200;
const LETTERS_OF_DETAILS: usize = 2_000;
const LETTERS_OF_A_DETAILED_LINE: usize = LETTERS_OF_DETAILS + 2 * LETTERS_OF_A_LINE;
const LETTERS_OF_FACTS: usize = 40;
const LEAST_SUBTASKS: usize = 3;
const LEAST_LETTERS_OF_DETAILS: usize = 200;
const LARGE_STEPS_IN_A_PAGE: usize = 5;
const TASKS: usize = 12;
const EVENTS: usize = 10;
const KEPT_NOTES: usize = 10;
const OTHER_NOTES: usize = 5;
const LATELY: usize = 8;
const FILES: usize = 10;
const DONE_IN_ALL: usize = 100;
const MOST_NAMES: usize = 30;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Aim {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
    pub state: String,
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
    #[serde(skip)]
    letters_left_out: usize,
    #[serde(skip)]
    subtasks_left_out: usize,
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

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct LeadsTo {
    #[serde(rename = "ref")]
    pub reference: String,
    pub title: String,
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
    pub big_goal: Option<LeadsTo>,
    pub links: Vec<Link>,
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
    #[serde(skip)]
    is_whole: bool,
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
        letters_left_out: 0,
        subtasks_left_out: 0,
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

fn cut_text(text: &str) -> String {
    match text.char_indices().nth(LETTERS_OF_DETAILS) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}

impl Step {
    fn shorten(&mut self) {
        self.text = shortened(&self.text, LETTERS_OF_A_LINE);
        self.cut_details_to(LETTERS_OF_DETAILS);
        self.subtasks.iter_mut().for_each(Self::shorten);
    }

    fn cut_details_to(&mut self, letters: usize) {
        let Some(details) = &mut self.details else { return };
        if let Some((end, _)) = details.char_indices().nth(letters) {
            self.letters_left_out += details[end..].chars().count();
            details.truncate(end);
        }
    }

    fn letters(&self) -> usize {
        let details = self.details.as_ref().map_or(0, |details| details.chars().count());
        let subtasks: usize = self.subtasks.iter().map(Self::letters).sum();
        self.text.chars().count() + LETTERS_OF_FACTS + details + subtasks
    }

    fn cut_by(&mut self, letters: usize) -> bool {
        let before = self.letters();
        let wanted = before.saturating_sub(letters);
        while self.subtasks.len() > LEAST_SUBTASKS && self.letters() > wanted {
            self.subtasks.pop();
            self.subtasks_left_out += 1;
        }
        let over = self.letters().saturating_sub(wanted);
        let details = self.details.as_ref().map_or(0, |details| details.chars().count());
        self.cut_details_to(details.saturating_sub(over).max(LEAST_LETTERS_OF_DETAILS));
        self.letters() < before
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

fn open_by_step<'a>(tasks: &'a Tasks, list: &str, today: Date) -> Vec<&'a Entry> {
    let steps = tasks_by_step(tasks, list, today);
    let holder = |step: &&'a Entry| {
        let parent = step.parent.as_ref()?;
        steps.iter().copied().find(|known| known.reference == *parent)
    };
    let mut open: Vec<&Entry> = Vec::new();
    let mut seen = BTreeSet::new();
    for step in &steps {
        let shown = holder(step).unwrap_or(step);
        if seen.insert(shown.reference.as_str()) {
            open.push(shown);
        }
    }
    open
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
        let open = open_by_step(tasks, list, today);
        let tasks_open = open.len();
        let open: Vec<Step> = open.into_iter().map(|task| step(task, is_whole || is_next(task))).collect();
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
            goals: project.aims.clone(),
            big_goal: snapshot.big_goals.of_tied(Tied::List(list)).map(|goal| LeadsTo {
                reference: goal.reference.clone(),
                title: shortened(&goal.title, LETTERS_OF_A_LINE),
            }),
            links: snapshot.links.on(Owner::List(list)).to_vec(),
            tasks_done: project.tasks_done,
            tasks_open,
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
            is_whole,
        }
    }

    pub fn is_whole(&self) -> bool {
        self.is_whole
    }

    pub fn name_private_goals_by_their_kind(&mut self, known: &BTreeMap<String, Private>) {
        for goal in &mut self.goals {
            if let Some(private) = known.get(&goal.reference) {
                goal.title = format!("a goal about {}", private.name());
            }
        }
    }

    fn shorten_long_texts(&mut self) {
        let lists =
            [&mut self.open_tasks, &mut self.events, &mut self.decisions, &mut self.facts, &mut self.notes];
        lists.into_iter().flatten().chain(&mut self.done_tasks).for_each(Step::shorten);
        for line in &mut self.lately {
            line.text = shortened(&line.text, LETTERS_OF_A_LINE);
        }
        self.purpose = self.purpose.as_deref().map(cut_text);
        self.waiting_for = self.waiting_for.as_deref().map(cut_text);
    }

    fn cut_inside_the_largest(&mut self, over: usize, least: usize) -> bool {
        let lists =
            [&mut self.open_tasks, &mut self.events, &mut self.decisions, &mut self.facts, &mut self.notes];
        let steps = lists.into_iter().flatten().map(|step| (step.letters(), step));
        let mut large: Vec<(usize, &mut Step)> = steps.filter(|(letters, _)| *letters > least).collect();
        large.sort_by_key(|(letters, _)| Reverse(*letters));
        large.into_iter().any(|(letters, step)| step.cut_by(over.min(letters - least)))
    }

    fn leave_one_out(&mut self) -> bool {
        let left = &mut self.left_out;
        let mut lists = [
            (&mut self.open_tasks, &mut left.open_tasks),
            (&mut self.events, &mut left.events),
            (&mut self.decisions, &mut left.decisions),
            (&mut self.facts, &mut left.facts),
            (&mut self.notes, &mut left.notes),
            (&mut self.done_tasks, &mut left.done_tasks),
        ];
        let longest = lists.iter_mut().max_by_key(|(steps, _)| steps.len());
        let of_steps = longest.as_ref().map_or(0, |(steps, _)| steps.len());
        if self.lately.len().max(self.files.len()) > of_steps {
            let (count, is_left) = match self.lately.len() > self.files.len() {
                true => (&mut left.lately, self.lately.pop().is_some()),
                false => (&mut left.files, self.files.pop().is_some()),
            };
            *count += usize::from(is_left);
            return is_left;
        }
        longest.is_some_and(|(steps, count)| {
            let is_left = steps.pop().is_some();
            **count += usize::from(is_left);
            is_left
        })
    }

    pub fn fitted(mut self, caller: Caller, letters: usize) -> String {
        self.shorten_long_texts();
        loop {
            let text = self.markdown_for(caller);
            let over = text.chars().count().saturating_sub(letters);
            if over > 0 && self.cut_inside_the_largest(over, letters / LARGE_STEPS_IN_A_PAGE) {
                continue;
            }
            let leaves_out = over.div_ceil(LETTERS_OF_A_DETAILED_LINE);
            if (0..leaves_out).filter(|_| self.leave_one_out()).count() == 0 {
                return text;
            }
            self.more.get_or_insert_default();
        }
    }

    fn markdown_for(&self, caller: Caller) -> String {
        let which = match self.is_whole {
            true if self.left_out.open_tasks > 0 => (TASKS_AREA, format!("~{} all", self.reference)),
            true => (TASKS_AREA, format!("~{} done", self.reference)),
            false => (PROJECT, format!("{} {ALL}", self.reference)),
        };
        let more = self.more.as_ref().map(|_| caller.show(which.0, &which.1));
        Self { more, ..self.clone() }.markdown()
    }

    pub fn markdown(&self) -> String {
        self.lines(Reader::Llm).iter().fold(String::new(), |text, line| text + &line.markdown() + "\n")
    }

    pub fn lines(&self, reader: Reader) -> Vec<Line> {
        Page { brief: self, reader, lines: Vec::new() }.written()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reader {
    Person,
    Llm,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Title,
    State,
    Heading,
    Item,
    Purpose,
    Details,
    Hint,
    Blank,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub role: Role,
    pub depth: usize,
    pub text: String,
}

impl Line {
    fn markdown(&self) -> String {
        let mark = match self.role {
            Role::Title => "# ",
            Role::Heading => "## ",
            Role::Item => "- ",
            Role::Purpose | Role::Details => "> ",
            Role::State | Role::Hint | Role::Blank => "",
        };
        format!("{}{mark}{}", "  ".repeat(self.depth), self.text).trim_end().to_owned()
    }
}

struct Page<'a> {
    brief: &'a Brief,
    reader: Reader,
    lines: Vec<Line>,
}

impl Page<'_> {
    fn is_for_a_person(&self) -> bool {
        self.reader == Reader::Person
    }

    fn say(&mut self, role: Role, depth: usize, text: impl Into<String>) {
        self.lines.push(Line { role, depth, text: text.into() });
    }

    fn quote(&mut self, role: Role, depth: usize, text: &str) {
        for line in with_plain_ends(text).trim().lines() {
            self.say(role, depth, without_controls(line).trim_end());
        }
    }

    fn head(&mut self, title: &str) {
        self.say(Role::Blank, 0, "");
        self.say(Role::Heading, 0, title);
        self.say(Role::Blank, 0, "");
    }

    fn written(mut self) -> Vec<Line> {
        let brief = self.brief;
        if !self.is_for_a_person() {
            self.say(Role::Title, 0, one_line(&brief.title));
            self.say(Role::Blank, 0, "");
        }
        let state = self.state();
        if self.is_for_a_person() {
            self.purpose();
            self.say(Role::State, 0, state);
        } else {
            self.say(Role::State, 0, state);
            self.say(Role::Blank, 0, "");
            self.purpose();
        }
        if self.is_for_a_person() {
            self.say(Role::Blank, 0, "");
        }
        self.summary();
        if !brief.open_tasks.is_empty() {
            self.head(&format!("Open tasks, {}", brief.tasks_open));
            brief.open_tasks.iter().for_each(|task| self.task(task, 0));
        }
        if !brief.events.is_empty() {
            self.head("Events");
            brief.events.iter().for_each(|event| self.thing(event, true));
        }
        let kept = [("Decisions", &brief.decisions), ("Facts", &brief.facts), ("Notes", &brief.notes)];
        for (title, notes) in kept.into_iter().filter(|(_, notes)| !notes.is_empty()) {
            self.head(title);
            notes.iter().for_each(|note| self.thing(note, false));
        }
        if self.is_for_a_person() && brief.decisions.is_empty() && brief.facts.is_empty() {
            self.head("Decisions and facts");
            self.say(Role::Hint, 0, HOW_TO_DECIDE);
        }
        if !brief.lately.is_empty() {
            self.head(&format!("Last {DAYS_BACK} days"));
            brief.lately.iter().for_each(|line| self.lately(line));
        }
        if !brief.done_tasks.is_empty() {
            self.head("Done tasks, the newest first");
            brief.done_tasks.iter().for_each(|task| self.thing(task, false));
        }
        if !brief.files.is_empty() {
            self.head("Files, paths only");
            brief.files.iter().for_each(|file| self.say(Role::Item, 0, one_line(&file.path)));
        }
        if let Some(more) = &brief.more {
            let told = brief.left_out.told();
            self.say(Role::Blank, 0, "");
            if self.is_for_a_person() {
                self.say(Role::Hint, 0, format!("Not shown here: {told}"));
            } else {
                self.say(Role::Hint, 0, format!("Left out: {told}. To read it: {more}"));
            }
        }
        self.lines
    }

    fn purpose(&mut self) {
        if let Some(purpose) = &self.brief.purpose {
            self.quote(Role::Purpose, 0, purpose);
            self.say(Role::Blank, 0, "");
        }
    }

    fn state(&self) -> String {
        let brief = self.brief;
        let since = brief.since.map(|since| format!(" since {}", self.date(since))).unwrap_or_default();
        let state = match brief.state {
            None => "a list that is not on the board of projects".to_owned(),
            Some(stage) if brief.state_is_assumed => {
                format!("{}, nobody chose a stage yet", stage.name())
            }
            Some(Stage::Waiting) => {
                let ask_on = brief.ask_on.map(|day| match self.told(day) {
                    near if near.starts_with("to") => format!(", ask again {near}"),
                    date => format!(", ask again on {date}"),
                });
                format!("waiting{since}{}", ask_on.unwrap_or_default())
            }
            Some(stage) => format!("{}{since}", stage.name()),
        };
        match self.reader {
            Reader::Person => with_capital(&state),
            Reader::Llm => format!("Project {}, {state}. Written {}.", brief.reference, brief.written),
        }
    }

    fn summary(&mut self) {
        let brief = self.brief;
        if let Some(reason) = brief.waiting_for.as_deref().filter(|_| brief.state == Some(Stage::Waiting)) {
            self.say(Role::Item, 0, format!("Waits for: {}", one_line(reason)));
        }
        let steps = brief.open_tasks.iter().flat_map(|task| std::iter::once(task).chain(&task.subtasks));
        if let Some(step) = steps.into_iter().find(|step| Some(&step.reference) == brief.next_step.as_ref()) {
            let facts = self.reference(&step.reference).into_iter().chain(self.days(step)).collect();
            self.say(Role::Item, 0, format!("Next step: {}", with_facts(&step.text, facts)));
        }
        if brief.state == Some(Stage::Active) && brief.next_step.is_none() {
            self.say(Role::Item, 0, "No next step");
        }
        if brief.is_quiet {
            self.say(Role::Item, 0, format!("Quiet for {} days", brief.quiet_days));
        }
        if let Some(goal) = &brief.big_goal {
            let facts = self.reference(&goal.reference).into_iter().collect();
            self.say(Role::Item, 0, format!("Big goal: {}", with_facts(&goal.title, facts)));
        }
        for link in &brief.links {
            self.say(Role::Item, 0, format!("Link: {}", link.told()));
        }
        for goal in &brief.goals {
            let state = (goal.state != ACTIVE).then(|| goal.state.clone());
            let due = format!("due {}", self.date(goal.due));
            let facts = self.reference(&goal.reference).into_iter().chain(state).chain([due]).collect();
            self.say(Role::Item, 0, format!("Goal: {}", with_facts(&goal.title, facts)));
        }
        self.say(Role::Item, 0, format!("Tasks: {} done, {} open", brief.tasks_done, brief.tasks_open));
        if brief.focus_minutes_in_all > 0 {
            let (week, all) = (brief.focus_minutes_this_week, brief.focus_minutes_in_all);
            let told = format!("Monk mode: {} this week, {} in all", length_text(week), length_text(all));
            self.say(Role::Item, 0, told);
        }
    }

    fn reference(&self, reference: &str) -> Option<String> {
        (!self.is_for_a_person()).then(|| format!("ref {reference}"))
    }

    fn date(&self, day: Date) -> String {
        if !self.is_for_a_person() {
            return day.to_string();
        }
        let is_far = days_between(self.brief.written, day).abs() > DAYS_WITHOUT_A_YEAR;
        day.strftime(if is_far { "%-d %b %Y" } else { "%-d %b" }).to_string()
    }

    fn told(&self, day: Date) -> String {
        let near = match days_between(self.brief.written, day) {
            0 => "today",
            1 => "tomorrow",
            _ => return self.date(day),
        };
        if self.is_for_a_person() { near.to_owned() } else { format!("{near} {day}") }
    }

    fn days(&self, step: &Step) -> Option<String> {
        let last = step.last_day.or(step.day);
        let late = if last.is_some_and(|last| last < self.brief.written) { "late, " } else { "" };
        let time = step.time.as_ref().map(|time| format!(" {time}")).unwrap_or_default();
        match (step.day, step.last_day) {
            (Some(first), Some(last)) => {
                Some(format!("{late}{} to {}{time}", self.date(first), self.date(last)))
            }
            (Some(day), None) => Some(format!("{late}{}{time}", self.told(day))),
            (None, _) => step.month.as_ref().map(|month| format!("in {month}")),
        }
    }

    fn facts_of(&self, step: &Step, is_open: bool) -> Vec<String> {
        let mut facts: Vec<String> = self.reference(&step.reference).into_iter().collect();
        facts.extend(self.days(step).filter(|_| is_open));
        facts.extend(step.top.then(|| "main task".to_owned()));
        facts.extend(step.priority.map(|priority| format!("{} priority", priority.name())));
        facts.extend(step.minutes.map(length_text));
        facts.extend(step.repeat.clone());
        facts.extend(step.section.clone());
        let goal = self.brief.goals.iter().find(|goal| Some(&goal.reference) == step.goal.as_ref());
        facts.extend(goal.map(|goal| format!("for {}", goal.title)));
        facts.extend(step.tags.iter().map(|tag| format!("#{tag}")));
        facts.extend(step.has_details.then(|| "has details".to_owned()));
        facts
    }

    fn task(&mut self, task: &Step, depth: usize) {
        let is_done = task.state == Some(EntryState::Done);
        let mark = if is_done { "x" } else { " " };
        let told = with_facts(&task.text, self.facts_of(task, !is_done));
        self.say(Role::Item, depth, format!("[{mark}] {told}"));
        if let Some(details) = &task.details {
            self.quote(Role::Details, depth + 1, details);
        }
        self.left_out_of(depth + 1, task.letters_left_out, "letter");
        task.subtasks.iter().for_each(|subtask| self.task(subtask, depth + 1));
        self.left_out_of(depth + 1, task.subtasks_left_out, "subtask");
    }

    fn thing(&mut self, step: &Step, is_ahead: bool) {
        let day = step.day.filter(|_| !is_ahead).map(|day| format!("{}: ", self.date(day)));
        let told = with_facts(&step.text, self.facts_of(step, is_ahead));
        self.say(Role::Item, 0, day.unwrap_or_default() + &told);
        if let Some(details) = &step.details {
            self.quote(Role::Details, 1, details);
        }
        self.left_out_of(1, step.letters_left_out, "letter");
    }

    fn left_out_of(&mut self, depth: usize, count: usize, what: &str) {
        if count > 0 {
            self.say(Role::Details, depth, format!("… left out here: {}", counted(count as i64, what)));
        }
    }

    fn lately(&mut self, line: &Lately) {
        let what = match line.what {
            What::Focus => "Monk mode",
            What::Done => "done",
        };
        let facts = self.reference(&line.reference).into_iter().chain(line.minutes.map(length_text));
        let told = with_facts(&line.text, facts.collect());
        self.say(Role::Item, 0, format!("{}: {what} {told}", self.date(line.day)));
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
