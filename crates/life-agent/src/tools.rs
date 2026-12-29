use crate::consent::{may_undo, needs_consent};
use crate::describe::describe;
use crate::desk::{self, Answer, Note};
use jiff::Zoned;
use jiff::civil::Date;
use life_core::action::{as_meant, one_star_a_day};
use life_core::event::Value;
use life_core::location::Location;
use life_core::store::Record;
use life_core::{Author, Change, Snapshot, Store, capture, exchange, schema};
use serde_json::json;
use std::env;
use std::path::PathBuf;

pub const DESK_VARIABLE: &str = "LIFE_DESK";
pub const CAUTION_VARIABLE: &str = "LIFE_ASK_ALWAYS";
const MOST_LISTED: usize = 100;
const MOST_FOUND: usize = 20;
const NOBODY_TO_ASK: &str =
    "This change needs the person's consent, and no Life window is open to ask them. Nothing was saved.";

pub struct Tools {
    pub location: Location,
    pub desk: Option<PathBuf>,
    pub asks_always: bool,
}

pub struct Tool {
    pub name: &'static str,
    pub about: &'static str,
    pub only_reads: bool,
    pub takes: fn() -> Value,
}

pub const TOOLS: &[Tool] = &[
    Tool {
        name: "today",
        about: "The day at a glance: tasks, events, leftovers, habits, goals and what needs attention, with refs.",
        only_reads: true,
        takes: || object(json!({}), &[]),
    },
    Tool {
        name: "show",
        about: "One area in full, with the numbers Life already worked out: progress, pace, trends, budgets, balances, and in statistics what was finished, on time or late, and which habits were kept. Area project is one project on one page, as text.",
        only_reads: true,
        takes: || {
            object(
                json!({
                    "area": { "type": "string", "enum": exchange::AREAS },
                    "day": { "type": "string", "description": "Only for journal: the day, like 2026-12-27" },
                    "which": { "type": "string", "description": "For tasks, to read less: today, tomorrow, next (7 days), inbox, all, done, a list like ~work or a tag like #calls. Tasks come in their groups and in their order. A list leaves out its done tasks and counts them: ask for ~work done or ~work all. For project, its name, and all after it for everything: website, website all. For matrix, one of these lists, to see what is important and what is urgent in it. For board, one of these lists, if needed with its columns: ~work by priority (section, date, priority, list or tag). For timeline, some days. For calendar, some days with their things, how long they take and the free time between them: 2026-12-28..2027-01-03, mon..fri, tomorrow or next (7 days). For focus, how much time went into focused work and into what: today, week, month, year, last week, or week 2026-12-20. For habits and statistics, the same periods as for focus" },
                }),
                &["area"],
            )
        },
    },
    Tool {
        name: "find",
        about: "Look everywhere at once by words: tasks open and done, subtasks, notes, events, details, lists, sections, tags, goals, habits, countdowns, books and films, accounts, bills, transactions and reviews. Gives kind, ref, title, state, place and day, the best first. Use it to turn what the person says into a ref.",
        only_reads: true,
        takes: || {
            object(
                json!({
                    "words": { "type": "string", "description": "Words in any order, also only parts of them: pric page, #calls anna" },
                    "limit": { "type": "integer", "description": "At most this many, 20 unless you say otherwise" },
                }),
                &["words"],
            )
        },
    },
    Tool {
        name: "list",
        about: "Raw records of one kind, newest first. Filter instead of reading everything.",
        only_reads: true,
        takes: || {
            object(
                json!({
                    "kind": { "type": "string", "enum": kinds() },
                    "text": { "type": "string", "description": "Only records that contain this text" },
                    "from": { "type": "string", "description": "First day, like 2026-12-01" },
                    "to": { "type": "string", "description": "Last day" },
                    "limit": { "type": "integer", "description": "At most this many, 100 unless you say otherwise" },
                }),
                &["kind"],
            )
        },
    },
    Tool {
        name: "schema",
        about: "The fields of one kind of record and what each accepts.",
        only_reads: true,
        takes: || object(json!({ "kind": { "type": "string", "enum": kinds() } }), &["kind"]),
    },
    Tool {
        name: "add",
        about: "Create records from plain lines, such as \"Call Anna tomorrow\", \"weight 82.4\", \"coffee 4 usd #food\", \"did Water 3\", \"birthday Anna 1996-04-03\" or \"book Dune\". Several lines are one change.",
        only_reads: false,
        takes: || {
            object(
                json!({ "lines": { "type": "array", "items": { "type": "string" }, "minItems": 1 } }),
                &["lines"],
            )
        },
    },
    Tool {
        name: "change",
        about: "Change, create or drop records by ref. All changes of one call are saved together or not at all. Leave out ref to create a record; set a field to null to clear it. One date of something that repeats has the ref with the day at the end, like water-plants/2026-12-30.",
        only_reads: false,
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
        about: "Take back your own last change.",
        only_reads: false,
        takes: || object(json!({}), &[]),
    },
];

fn object(properties: Value, required: &[&str]) -> Value {
    json!({ "type": "object", "properties": properties, "required": required, "additionalProperties": false })
}

fn kinds() -> Vec<&'static str> {
    schema::KINDS.iter().map(|kind| kind.name).collect()
}

impl Tools {
    pub fn from_environment() -> life_core::Result<Self> {
        let desk = env::var_os(DESK_VARIABLE).map(PathBuf::from);
        let asks_always = env::var_os(CAUTION_VARIABLE).is_some();
        Ok(Self { location: Location::from_environment()?, desk, asks_always })
    }

    pub fn from_variables(variables: &[(String, String)]) -> Result<Self, String> {
        let find = |wanted: &str| variables.iter().find(|(name, _)| name == wanted).map(|(_, value)| value);
        let location = match (find("LIFE_DIR"), find("LIFE_DEVICE")) {
            (Some(root), Some(device)) => Location { root: root.into(), device: device.clone() },
            _ => Location::from_environment().map_err(|error| error.to_string())?,
        };
        let asks_always = find(CAUTION_VARIABLE).is_some();
        Ok(Self { location, desk: find(DESK_VARIABLE).map(PathBuf::from), asks_always })
    }

    pub fn call(&self, name: &str, given: &Value) -> Result<String, String> {
        let mut store = self.open()?;
        let day = Zoned::now().date();
        match name {
            "today" => {
                self.tell(Note::Looked("today".to_owned()));
                Ok(exchange::today(&Snapshot::of(&store, day, day)).to_string())
            }
            "show" => {
                let area = text(given, "area").ok_or("show needs an area")?;
                let shown_day = date(given, "day")?.unwrap_or(day);
                let snapshot = Snapshot::of(&store, day, shown_day);
                let which = text(given, "which").filter(|which| !which.trim().is_empty());
                let shown = exchange::told(&snapshot, area, which)?;
                self.tell(Note::Looked(area.to_owned()));
                Ok(shown)
            }
            "find" => {
                let words = text(given, "words").ok_or("find needs words")?;
                let most =
                    given.get("limit").and_then(Value::as_u64).map_or(MOST_FOUND, |most| most as usize);
                let found = exchange::find(&store, &Snapshot::of(&store, day, day), words, most);
                self.tell(Note::Looked(format!("\"{words}\"")));
                serde_json::to_string(&found).map_err(|error| error.to_string())
            }
            "list" => self.list(&store, given),
            "schema" => {
                let kind = text(given, "kind").ok_or("schema needs a kind")?;
                schema::as_json().get(kind).map(Value::to_string).ok_or_else(|| unknown_kind(kind))
            }
            "add" => {
                let lines = given.get("lines").and_then(Value::as_array).ok_or("add needs lines")?;
                let known = Snapshot::of(&store, day, day).known;
                let text = |line: &'_ Value| line.as_str().map(str::trim).unwrap_or_default().to_owned();
                let lines: Vec<String> = lines.iter().map(text).collect();
                if lines.iter().any(String::is_empty) {
                    return Err("every line needs text".to_owned());
                }
                let capture::ReadLines { captures, refused, hints } =
                    capture::parse_lines(lines.iter().map(String::as_str), day, known);
                if captures.is_empty() && !refused.is_empty() {
                    return Err(refused.join("\n"));
                }
                let changes = captures.into_iter().flat_map(|capture| capture.changes).collect();
                let saved = self.save(&mut store, changes)?;
                Ok([vec![saved], hints, refused].concat().join("\n"))
            }
            "change" => {
                let changes = given.get("changes").and_then(Value::as_array).ok_or("change needs changes")?;
                let changes = changes.iter().cloned().map(Change::from_json).collect::<Result<_, _>>()?;
                let changes = as_meant(&store, changes, day);
                self.save(&mut store, changes)
            }
            "undo" => self.undo(&mut store),
            _ => Err(format!("there is no tool \"{name}\"")),
        }
    }

    fn open(&self) -> Result<Store, String> {
        Store::open(&self.location.root, &self.location.device).map_err(|error| error.to_string())
    }

    fn tell(&self, note: Note) {
        if let Some(socket) = &self.desk {
            let _ = desk::tell(socket, &note);
        }
    }

    fn list(&self, store: &Store, given: &Value) -> Result<String, String> {
        let kind = text(given, "kind").ok_or("list needs a kind")?;
        if schema::kind(kind).is_none() {
            return Err(unknown_kind(kind));
        }
        let wanted = text(given, "text").map(str::to_lowercase);
        let (from, to) = (date(given, "from")?, date(given, "to")?);
        let limit = given.get("limit").and_then(Value::as_u64).map_or(MOST_LISTED, |limit| limit as usize);
        let is_wanted = |record: &&Record| {
            let holds = |wanted: &String| {
                let has =
                    |value: &Value| value.as_str().is_some_and(|text| text.to_lowercase().contains(wanted));
                record
                    .fields
                    .values()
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
        self.tell(Note::Looked(several(kind)));
        Ok(lines.join("\n"))
    }

    fn save(&self, store: &mut Store, changes: Vec<Change>) -> Result<String, String> {
        if changes.is_empty() {
            return Err("there is nothing to save".to_owned());
        }
        store.validate(&changes).map_err(|error| error.to_string())?;
        let changes = one_star_a_day(store, changes, Zoned::now().date());
        let told: Vec<String> = changes.iter().map(|change| describe(change, store)).collect();
        if self.asks_always || needs_consent(&changes, store) {
            let socket = self.desk.as_ref().ok_or(NOBODY_TO_ASK)?;
            let answer = desk::ask(socket, changes, told.clone())
                .map_err(|error| format!("{NOBODY_TO_ASK} ({error})"))?;
            return match answer {
                Answer::Saved(references) => Ok(receipt("The person agreed. Saved", &told, &references)),
                Answer::Refused(said) if said.is_empty() => {
                    Err("The person refused. Nothing was saved.".to_owned())
                }
                Answer::Refused(said) => {
                    Err(format!("The person refused, nothing was saved. They say: {said}"))
                }
                Answer::Failed(problem) => Err(format!("Nothing was saved: {problem}")),
            };
        }
        let references = store.commit(Author::Llm, changes).map_err(|error| error.to_string())?;
        self.tell(Note::Saved(told.clone()));
        Ok(receipt("Saved", &told, &references))
    }

    fn undo(&self, store: &mut Store) -> Result<String, String> {
        match store.next_undo() {
            None => return Err("there is nothing to undo".to_owned()),
            Some((Author::Me, _)) => {
                return Err("The last change was made by the person. They can press u to undo it.".to_owned());
            }
            Some((Author::Llm, kinds)) if !may_undo(kinds.iter().copied()) => {
                return Err("The person approved that change. They can press u to undo it.".to_owned());
            }
            Some((Author::Llm, _)) => {}
        }
        let reverted = store.undo(Author::Llm).map_err(|error| error.to_string())?;
        let told = reverted.map_or_else(String::new, |reverted| {
            let more =
                if reverted.count > 1 { format!(" and {} more", reverted.count - 1) } else { String::new() };
            format!("Took back {} {}{more}", reverted.kind, reverted.text)
        });
        self.tell(Note::Saved(vec![told.clone()]));
        Ok(told)
    }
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
