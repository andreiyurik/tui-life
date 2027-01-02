use crate::before_and_after::BeforeAndAfter;
use crate::consent::{needs_consent, never_from_an_assistant};
use crate::describe::before_and_after;
use crate::outside::{self, Client, IN_THE_CHAT, Judged};
use crate::person::{Answer, Person, View};
use jiff::Zoned;
use jiff::civil::Date;
use life_core::action::{as_meant_or_told, one_star_a_day};
use life_core::caller::Caller;
use life_core::context::{Asked, Context, LARGE};
use life_core::event::{Fields, Value};
use life_core::guide;
use life_core::location::Location;
use life_core::need::counted;
use life_core::store::Record;
use life_core::text::with_escaped_controls;
use life_core::waiting::{Waiting, in_one_line};
use life_core::{Change, Error, Snapshot, Store, capture, exchange, schema, short};
use serde_json::json;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

pub const ONLY_OUTSIDE: &str = "waiting";
const ONLY_IN_LIFE: &str = "open_page";
pub const PAGES: &[&str] =
    &["cockpit", "tasks", "calendar", "journal", "goals", "health", "money", "library", "review", "projects"];
const MOST_LISTED: usize = 30;
const MOST_FOUND: usize = 20;
const WINDOW_IS_GONE: &str =
    "The Life window where the person asked for this is gone, and without it nothing is saved.";
const NOT_WANTED_ANY_MORE: &str =
    "The person stopped this request or it is over. Nothing was saved, and nothing more will be.";

const WAITS_ON_THE_PHONE: &str = "Nothing is saved yet. The person sees this on their phone and answers there, maybe later. Do not wait, do not send it again and do not say it is saved";
const MOST_CALLS_KEPT: usize = 200;
const SENT_BEFORE: &str = "This request was sent before and is saved once. Its receipt:";

pub struct Tools {
    location: Result<Location, String>,
    person: Option<Box<dyn Person>>,
    asks_always: Condition,
    clock: Clock,
    store: Mutex<Option<Store>>,
    makes_no_folder: bool,
    saved_calls: Mutex<VecDeque<(String, SavedCall)>>,
    saving: Mutex<()>,
}

type Clock = Box<dyn Fn() -> Zoned + Send + Sync>;
type Condition = Box<dyn Fn() -> bool + Send + Sync>;
type SavedCall = Arc<Mutex<Option<String>>>;

pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub only_reads: bool,
    pub may_destroy: bool,
    pub takes: fn() -> Value,
}

const fn reading(name: &'static str, about: &'static str, takes: fn() -> Value) -> Tool {
    Tool { name, about, only_reads: true, may_destroy: false, takes }
}

pub const TOOLS: &[Tool] = &[
    reading(
        "context",
        "Start here: the person's day, free time, next days, goals, projects, what is stuck and what waits for them, on one page with refs. Money and health are only counted unless you name them in `with`.",
        || {
            object(
                json!({
                    "size": { "type": "string", "enum": ["small", LARGE] },
                    "with": {
                        "type": "array",
                        "items": { "type": "string", "enum": ["money", "health"] },
                        "description": "Only when the question is about it",
                    },
                }),
                &[],
            )
        },
    ),
    reading(
        "show",
        "One area in short, or one record in full by its ref, as text: the sums Life worked out, the lines that matter with their refs, and at the end what was left out and how to get it.",
        || {
            object(
                json!({
                    "area": { "type": "string", "enum": exchange::AREAS },
                    "which": { "type": "string", "description": "Narrows the area. The last word all tells more. tasks: today, tomorrow, next, inbox, done, a list ~work, a tag #calls, ~work done. project: its name. board: ~work by priority (section, date, priority, list, tag). matrix: as for tasks. calendar and timeline: 2026-12-28..2027-01-03, mon..fri, tomorrow, next, 2027-01. focus, habits, statistics: today, week, month, year, last week. money: 2026-11, food, food 2026-11. library: now, want, done, book. review: a Monday. goals, needs, calendar, review: money or health to see what was only counted" },
                    "day": { "type": "string", "description": "Only for journal: the day, like 2026-12-27" },
                    "ref": { "type": "string", "description": "Instead of area: one record in full by its ref, with its details and subtasks" },
                }),
                &[],
            )
        },
    ),
    reading(
        "find",
        "Look everywhere by words: tasks, notes, events, lists, tags, goals, habits, books, accounts, transactions and more, open and done. Gives title, kind, ref, state, place and day, the best first. Use it to turn what the person says into a ref.",
        || {
            object(
                json!({
                    "words": { "type": "string", "description": "Words in any order, also only parts of them: pric page, #calls anna" },
                    "limit": { "type": "integer", "description": "At most this many, 20 unless you say otherwise" },
                }),
                &["words"],
            )
        },
    ),
    reading(
        "list",
        "Raw records of one kind with every field, newest first. Filter instead of reading everything.",
        || {
            object(
                json!({
                    "kind": { "type": "string", "enum": kinds() },
                    "text": { "type": "string", "description": "Only records that contain this text" },
                    "from": { "type": "string", "description": "First day, like 2026-12-01" },
                    "to": { "type": "string", "description": "Last day" },
                    "limit": { "type": "integer", "description": "At most this many, 30 unless you say otherwise" },
                }),
                &["kind"],
            )
        },
    ),
    reading("schema", "The fields of one kind of record and what each accepts.", || {
        object(json!({ "kind": { "type": "string", "enum": kinds() } }), &["kind"])
    }),
    reading("guide", "How to do one thing well in Life. Read the topic before you do something new.", || {
        object(json!({ "topic": { "type": "string", "enum": guide::topics() } }), &["topic"])
    }),
    Tool {
        name: "add",
        about: "Create records from plain lines, such as \"Call Anna tomorrow\", \"weight 82.4\", \"coffee 4 usd #food\", \"did Water 3\" or \"book Dune\". Several lines are one change. Money waits for the person.",
        only_reads: false,
        may_destroy: false,
        takes: || {
            object(
                json!({ "lines": { "type": "array", "items": { "type": "string" }, "minItems": 1 } }),
                &["lines"],
            )
        },
    },
    Tool {
        name: "change",
        about: "Change, create or drop records by ref. All changes of one call are saved together or not at all. Leave out ref to create a record; set a field to null to clear it. One date of something that repeats has the ref with the day at the end, like water-plants/2026-12-30. Big changes wait for the person.",
        only_reads: false,
        may_destroy: true,
        takes: || {
            object(
                json!({
                    "changes": {
                        "type": "array",
                        "minItems": 1,
                        "items": object(
                            json!({
                                "do": { "type": "string", "enum": ["set", "drop"] },
                                "kind": { "type": "string", "enum": kinds() },
                                "ref": { "type": "string" },
                                "fields": { "type": "object", "description": "Only the fields to change" },
                            }),
                            &["do", "kind"],
                        ),
                    },
                }),
                &["changes"],
            )
        },
    },
    Tool {
        name: "undo",
        about: "Take back a change of your own while it is the last one, or a request of yours that still waits.",
        only_reads: false,
        may_destroy: true,
        takes: || {
            object(
                json!({ "change": { "type": "string", "description": "The word after \"Undo:\" in its receipt" } }),
                &["change"],
            )
        },
    },
    reading(
        ONLY_OUTSIDE,
        "What became of a change that waits for the person: saved, refused with their words, or still waiting. Without ref, all that wait.",
        || object(json!({ "ref": { "type": "string" } }), &[]),
    ),
    reading(
        ONLY_IN_LIFE,
        "Open a page of Life on the person's screen, when they ask to see something. They see it at once, so tell only what matters on it.",
        || {
            object(
                json!({
                    "page": { "type": "string", "enum": PAGES },
                    "day": { "type": "string", "description": "The day to show, like 2026-12-27: its month on money, its week on review" },
                    "ref": { "type": "string", "description": "A record to choose on the page" },
                }),
                &["page"],
            )
        },
    ),
];

pub fn in_life() -> impl Iterator<Item = &'static Tool> {
    TOOLS.iter().filter(|tool| tool.name != ONLY_OUTSIDE)
}

fn object(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn kinds() -> Vec<&'static str> {
    schema::KINDS.iter().map(|kind| kind.name).collect()
}

fn with_topic(problem: &str, topic: Option<&str>) -> String {
    match topic {
        Some(topic) => format!("{problem}\nHow to do it right: {}", Caller::Tool.guide(topic)),
        None => problem.to_owned(),
    }
}

impl Tools {
    pub fn of(location: Result<Location, String>) -> Self {
        Self {
            location,
            person: None,
            asks_always: Box::new(|| false),
            clock: Box::new(Zoned::now),
            store: Mutex::default(),
            makes_no_folder: false,
            saved_calls: Mutex::default(),
            saving: Mutex::default(),
        }
    }

    pub fn at(location: Location) -> Self {
        Self::of(Ok(location))
    }

    pub fn beside(self, person: impl Person + 'static) -> Self {
        Self { person: Some(Box::new(person)), ..self }
    }

    pub fn with_clock(self, clock: impl Fn() -> Zoned + Send + Sync + 'static) -> Self {
        Self { clock: Box::new(clock), ..self }
    }

    pub fn only_in_a_folder_that_exists(self) -> Self {
        Self { makes_no_folder: true, ..self }
    }

    pub fn asking_always(self) -> Self {
        self.asking_always_when(|| true)
    }

    pub fn asking_always_when(self, wanted: impl Fn() -> bool + Send + Sync + 'static) -> Self {
        let before = self.asks_always;
        Self { asks_always: Box::new(move || before() || wanted()), ..self }
    }

    pub fn offered(&self) -> impl Iterator<Item = &'static Tool> {
        let hidden = if self.person.is_some() { ONLY_OUTSIDE } else { ONLY_IN_LIFE };
        TOOLS.iter().filter(move |tool| tool.name != hidden)
    }

    pub fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        self.call_by(Client::named(if self.person.is_some() { IN_THE_CHAT } else { "" }), name, given)
    }

    fn call_known_as(&self, key: String) -> SavedCall {
        let mut calls = self.saved_calls.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, call)) = calls.iter().find(|(known, _)| *known == key) {
            return call.clone();
        }
        if calls.len() >= MOST_CALLS_KEPT {
            calls.pop_front();
        }
        let call = SavedCall::default();
        calls.push_back((key, call.clone()));
        call
    }

    pub fn call_by(&self, client: Client<'_>, name: &str, given: &Value) -> Result<String, String> {
        let may_write = TOOLS.iter().any(|tool| tool.name == name && !tool.only_reads);
        let open = self.person.as_ref().filter(|_| may_write).map(|person| person.call_begins());
        let open = open.transpose().map_err(window_is_gone)?;
        if open.as_ref().is_some_and(|open| open.said.is_none()) {
            return Err(NOT_WANTED_ANY_MORE.to_owned());
        }
        let said = open.as_ref().and_then(|open| open.said.as_deref()).or(client.said);
        let client = Client { said, ..client };
        let Some(call) = client.call.filter(|_| may_write) else {
            return self.call_once(client, name, given);
        };
        let call = self.call_known_as(format!("{call} {name} {given}"));
        let mut saved = call.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(told) = saved.as_ref() {
            return Ok(format!("{SENT_BEFORE}\n{told}"));
        }
        let before = self.last_change();
        let answer = self.call_once(client, name, given);
        if self.last_change() != before {
            *saved = answer.as_ref().ok().cloned();
        }
        answer
    }

    fn last_change(&self) -> Option<String> {
        let store = self.opened().ok()?;
        let word = store.undo_word();
        self.store.lock().unwrap_or_else(PoisonError::into_inner).replace(store);
        word
    }

    fn call_once(&self, client: Client<'_>, name: &str, given: &Value) -> Result<String, String> {
        let mut store = self.opened()?;
        let answer = self.answer(&mut store, client, name, given);
        let mut answer = answer.map(|told| with_escaped_controls(&told));
        let damaged = store.damaged_lines();
        if let Some(told) = answer.as_mut().ok().filter(|_| damaged > 0) {
            told.push_str(&format!(
                "\n{} of the data cannot be read: life check",
                counted(damaged as i64, "line")
            ));
        }
        self.store.lock().unwrap_or_else(PoisonError::into_inner).replace(store);
        answer
    }

    fn opened(&self) -> Result<Store, String> {
        let kept = self.store.lock().unwrap_or_else(PoisonError::into_inner).take();
        let location = self.location.as_ref().map_err(Clone::clone)?;
        let told = |error: Error| format!("Life cannot read its data: {error}. Nothing was changed.");
        let is_missing = self.makes_no_folder && !location.root.is_dir();
        let mut store = match kept {
            Some(store) => store,
            None if is_missing => return Err(told(Error::NoFolder(location.root.clone()))),
            None => Store::open(&location.root, &location.device).map_err(told)?,
        };
        let refreshed = match is_missing {
            true => Err(Error::Gone(location.root.clone())),
            false => store.refresh().map(|_| ()),
        };
        match refreshed {
            Ok(()) => Ok(store),
            Err(error) => {
                self.store.lock().unwrap_or_else(PoisonError::into_inner).replace(store);
                Err(told(error))
            }
        }
    }

    fn answer(
        &self,
        store: &mut Store,
        client: Client<'_>,
        name: &str,
        given: &Value,
    ) -> Result<String, String> {
        let now = (self.clock)();
        let day = now.date();
        match name {
            "context" | "today" => {
                let with = given.get("with").and_then(Value::as_array).into_iter().flatten();
                let asked =
                    Asked::read(text(given, "size").into_iter().chain(with.filter_map(Value::as_str)))?;
                let waiting = Waiting::beside(store).open(now.timestamp());
                let waiting = in_one_line(&waiting, Caller::Tool);
                let snapshot = Snapshot::of(store, day, day);
                self.tell_looked(&asked.told());
                Ok(Context::of(&snapshot, now.datetime(), waiting.as_slice(), asked, Caller::Tool).markdown())
            }
            "show" => {
                let shown_day = date(given, "day")?.unwrap_or(day);
                let snapshot = Snapshot::of(store, day, shown_day);
                if let Some(reference) = text(given, "ref") {
                    let told = short::record::told(store, &snapshot, None, reference.trim());
                    self.tell_looked("one record");
                    return told.ok_or_else(|| format!("there is no record with the ref \"{reference}\""));
                }
                let area = text(given, "area").ok_or("show needs an area or a ref")?;
                let which = text(given, "which").filter(|which| !which.trim().is_empty());
                let shown = short::told(&snapshot, area, which, Caller::Tool)?;
                self.tell_looked(area);
                Ok(shown)
            }
            "find" => {
                let words = text(given, "words").ok_or("find needs words")?;
                let most = limit(given, MOST_FOUND);
                let found = exchange::find(store, &Snapshot::of(store, day, day), words, most);
                self.tell_looked(&format!("\"{words}\""));
                Ok(found.told(day, Caller::Tool))
            }
            "list" => self.list(store, given),
            "schema" => {
                let kind = text(given, "kind").ok_or("schema needs a kind")?;
                schema::as_json().get(kind).map(Value::to_string).ok_or_else(|| unknown_kind(kind))
            }
            "guide" => {
                guide::topic(Caller::Tool, text(given, "topic").unwrap_or_default()).map(str::to_owned)
            }
            "add" => {
                let lines = given.get("lines").and_then(Value::as_array).ok_or("add needs lines")?;
                let mut known = Snapshot::of(store, day, day).known;
                known.now = Some(now.time());
                let text = |line: &'_ Value| line.as_str().map(str::trim).unwrap_or_default().to_owned();
                let lines: Vec<String> = lines.iter().map(text).collect();
                if lines.iter().any(String::is_empty) {
                    return Err("every line needs text".to_owned());
                }
                let capture::ReadLines { captures, refused, hints } =
                    capture::parse_lines(lines.iter().map(String::as_str), day, known);
                if captures.is_empty() && !refused.is_empty() {
                    return Err(with_topic(&refused.join("\n"), Some("lines")));
                }
                let changes = captures.into_iter().flat_map(|capture| capture.changes).collect();
                let saved = self.save(store, client, changes, day)?;
                Ok([vec![saved], hints, refused].concat().join("\n"))
            }
            "change" => {
                let changes = given.get("changes").and_then(Value::as_array).ok_or("change needs changes")?;
                let changes =
                    changes.iter().cloned().map(Change::from_json).collect::<Result<Vec<_>, _>>()?;
                let topic = changes.iter().find_map(|change| guide::topic_of_kind(change.kind()));
                let changes = as_meant_or_told(store, changes, day)
                    .map_err(|error| with_topic(&error.to_string(), topic))?;
                self.save(store, client, changes, day)
            }
            "undo" => self.undo(store, client, given),
            ONLY_IN_LIFE => self.open_page(store, given),
            ONLY_OUTSIDE => {
                let told = outside::told_of_waiting(store, text(given, "ref"), now.timestamp())?;
                Ok(told.unwrap_or_else(|| "Nothing waits for the person.".to_owned()))
            }
            _ => Err(format!("there is no tool \"{name}\"")),
        }
    }

    fn open_page(&self, store: &Store, given: &Value) -> Result<String, String> {
        let person = self.person.as_ref().ok_or("only the assistant inside Life opens its pages")?;
        let page = text(given, "page").unwrap_or_default().trim().to_lowercase();
        if !PAGES.contains(&page.as_str()) {
            return Err(format!("there is no page \"{page}\": use one of {}", PAGES.join(", ")));
        }
        let record = text(given, "ref").map(|reference| {
            let kinds = schema::KINDS.iter().map(|kind| kind.name);
            let kind = kinds.into_iter().find(|kind| store.record(kind, reference.trim()).is_some());
            kind.map(|kind| (kind.to_owned(), reference.trim().to_owned()))
                .ok_or_else(|| format!("there is no record with the ref \"{reference}\""))
        });
        let view = View { page: page.clone(), day: date(given, "day")?, record: record.transpose()? };
        let said = person.request_wanted().map_err(window_is_gone)?.ok_or(NOT_WANTED_ANY_MORE)?;
        match person.opens(&said, view).map_err(window_is_gone)? {
            Answer::Saved(_) => Ok(format!("The person sees {page} now.")),
            Answer::Refused(why) | Answer::Failed(why) => Err(format!("Not opened. {why}")),
            Answer::Waits => Err("Not opened.".to_owned()),
        }
    }

    fn must_be_wanted(&self, client: Client<'_>) -> life_core::Result<()> {
        let Some(person) = &self.person else { return Ok(()) };
        match person.request_wanted().map_err(window_is_gone).map_err(Error::invalid)? {
            said if said.is_some() && said.as_deref() == client.said => Ok(()),
            _ => Err(Error::invalid(NOT_WANTED_ANY_MORE)),
        }
    }

    fn tell_looked(&self, what: &str) {
        if let Some(person) = &self.person {
            person.looked(what);
        }
    }

    fn list(&self, store: &Store, given: &Value) -> Result<String, String> {
        let kind = text(given, "kind").ok_or("list needs a kind")?;
        if schema::kind(kind).is_none() {
            return Err(unknown_kind(kind));
        }
        let wanted = text(given, "text").map(str::to_lowercase);
        let (from, to) = (date(given, "from")?, date(given, "to")?);
        let limit = limit(given, MOST_LISTED);
        let is_wanted = |record: &&Record| {
            let holds = |wanted: &String| {
                let has =
                    |value: &Value| value.as_str().is_some_and(|text| text.to_lowercase().contains(wanted));
                let shown = exchange::record(record);
                let shown = shown.as_object().into_iter().flat_map(Fields::iter);
                shown
                    .map(|(_, value)| value)
                    .any(|value| has(value) || value.as_array().is_some_and(|all| all.iter().any(has)))
            };
            let day = day_of(record);
            wanted.as_ref().is_none_or(holds)
                && from.is_none_or(|from| day.is_some_and(|day| day >= from))
                && to.is_none_or(|to| day.is_some_and(|day| day <= to))
        };
        let mut found: Vec<&Record> = store.records(kind).filter(is_wanted).collect();
        found.sort_by(|one, other| (day_of(other), &other.created).cmp(&(day_of(one), &one.created)));
        let count = found.len();
        let mut lines: Vec<String> =
            found.into_iter().take(limit).map(|record| exchange::record(record).to_string()).collect();
        lines.push(format!("{} of {count} shown", lines.len()));
        self.tell_looked(&several(kind));
        Ok(lines.join("\n"))
    }

    fn save(
        &self,
        store: &mut Store,
        client: Client<'_>,
        changes: Vec<Change>,
        day: Date,
    ) -> Result<String, String> {
        if changes.is_empty() {
            return Err("there is nothing to save".to_owned());
        }
        let topic = changes.iter().find_map(|change| guide::topic_of_kind(change.kind()));
        store.validate(&changes).map_err(|error| with_topic(&error.to_string(), topic))?;
        never_from_an_assistant(&changes).map_err(|error| error.to_string())?;
        let Some(person) = &self.person else {
            let now = (self.clock)().timestamp();
            loop {
                store.refresh().map_err(|error| error.to_string())?;
                let asks_always = (self.asks_always)();
                let judged = outside::judged(store, &changes, client, asks_always, (now, day));
                let small = match judged.map_err(|error| error.to_string())? {
                    Judged::Waits(question) => {
                        return Ok(outside::told_that_it_waits(&question, Caller::Tool));
                    }
                    Judged::Small(all) => all,
                };
                if let Some(told) = self.commit(store, client, &small)? {
                    return Ok(told);
                }
            }
        };
        self.must_be_wanted(client).map_err(|error| error.to_string())?;
        let changes = one_star_a_day(store, changes, day);
        {
            let _one_by_one = self.saving.lock().unwrap_or_else(PoisonError::into_inner);
            store.refresh().map_err(|error| error.to_string())?;
            if !(self.asks_always)()
                && !needs_consent(&changes, store, client.saved_without_a_yes(store))
                && let Some(told) = self.commit(store, client, &changes)?
            {
                return Ok(told);
            }
        }
        let shown = before_and_after(&changes, store);
        let told: Vec<String> = shown.iter().map(BeforeAndAfter::for_an_assistant).collect();
        let answer = person.ask(client.said.unwrap_or_default(), changes, shown).map_err(window_is_gone)?;
        match answer {
            Answer::Saved(references) => Ok(receipt("The person agreed. Saved", &told, &references)),
            Answer::Refused(said) if said.is_empty() => {
                Err("The person refused. Nothing was saved.".to_owned())
            }
            Answer::Refused(said) => Err(format!("The person refused, nothing was saved. They say: {said}")),
            Answer::Failed(problem) => Err(format!("Nothing was saved: {problem}")),
            Answer::Waits => Ok(format!("{WAITS_ON_THE_PHONE}:\n- {}", told.join("\n- "))),
        }
    }

    fn commit(
        &self,
        store: &mut Store,
        client: Client<'_>,
        changes: &[Change],
    ) -> Result<Option<String>, String> {
        let shown = before_and_after(changes, store);
        let told: Vec<String> = shown.iter().map(BeforeAndAfter::for_an_assistant).collect();
        let saved = outside::save_while_small(store, changes, client, || self.must_be_wanted(client));
        let Some(references) = saved.map_err(|error| error.to_string())? else { return Ok(None) };
        if let Some(person) = &self.person {
            person.saved(client.said.unwrap_or_default(), &shown);
        }
        let undo = store.undo_word().unwrap_or_default();
        Ok(Some(format!("{}\nUndo: {undo}", receipt("Saved", &told, &references))))
    }

    fn undo(&self, store: &mut Store, client: Client<'_>, given: &Value) -> Result<String, String> {
        let now = (self.clock)().timestamp();
        let word = text(given, "change");
        let is_wanted = || self.must_be_wanted(client);
        let told = outside::undo_own(store, word, client, self.person.is_none(), now, is_wanted);
        let told = format!("Took back: {}", told.map_err(|error| error.to_string())?);
        if let Some(person) = &self.person {
            person.took_back(client.said.unwrap_or_default(), &told);
        }
        Ok(told)
    }
}

fn window_is_gone(why: String) -> String {
    format!("{WINDOW_IS_GONE} ({why})")
}

fn limit(given: &Value, usual: usize) -> usize {
    given.get("limit").and_then(Value::as_u64).map_or(usual, |limit| limit as usize)
}

fn receipt(outcome: &str, told: &[String], references: &[String]) -> String {
    let lines = told.iter().zip(references).map(|(told, reference)| format!("- {told} (ref {reference})"));
    format!("{outcome}:\n{}", lines.collect::<Vec<_>>().join("\n"))
}

fn several(kind: &str) -> String {
    kind.strip_suffix('y').map_or_else(|| format!("{kind}s"), |stem| format!("{stem}ies"))
}

fn unknown_kind(kind: &str) -> String {
    format!("unknown kind \"{kind}\", use one of {}", schema::kind_names())
}

fn text<'a>(given: &'a Value, name: &str) -> Option<&'a str> {
    given.get(name)?.as_str().filter(|text| !text.is_empty())
}

fn date(given: &Value, name: &str) -> Result<Option<Date>, String> {
    let parse =
        |text: &str| text.parse().map_err(|_| format!("{name} is a day like 2026-12-27, not \"{text}\""));
    text(given, name).map(parse).transpose()
}

fn day_of(record: &Record) -> Option<Date> {
    record.fields.get("day").and_then(Value::as_str)?.parse().ok()
}
