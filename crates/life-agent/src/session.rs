use life_tools::tools::TOOLS;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::io::{BufRead, BufReader, Read, Write};
use std::process::Child;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const PROTOCOL: u64 = 1;
const METHOD_NOT_FOUND: i64 = -32601;
const LOGIN_NEEDED: i64 = -32000;
const COMPLAINTS_KEPT: usize = 6;
const TIME_TO_LEAVE: Duration = Duration::from_secs(3);
pub(crate) const PLACE_OF_THE_WORDS: &str = "_place";
pub(crate) const IN_THE_CLOUD: &str = "_cloud";
const OWN_TOOLS: &[&str] = &["mcp__life__", "life_"];

pub struct Link {
    pub reader: Box<dyn Read + Send>,
    pub writer: Box<dyn Write + Send>,
    pub process: Option<Process>,
}

pub struct Process {
    child: Child,
    complaints: Arc<Mutex<VecDeque<String>>>,
}

impl Process {
    pub fn link(mut child: Child) -> Option<Link> {
        let (reader, writer) = (child.stdout.take()?, child.stdin.take()?);
        let errors = child.stderr.take()?;
        let complaints = Arc::new(Mutex::new(VecDeque::new()));
        let kept = complaints.clone();
        thread::spawn(move || {
            for line in BufReader::new(errors).lines().map_while(Result::ok) {
                let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
                kept.push_back(line);
                if kept.len() > COMPLAINTS_KEPT {
                    kept.pop_front();
                }
            }
        });
        let process = Self { child, complaints };
        Some(Link { reader: Box::new(reader), writer: Box::new(writer), process: Some(process) })
    }

    fn leave(mut self) {
        thread::spawn(move || {
            let deadline = Instant::now() + TIME_TO_LEAVE;
            while Instant::now() < deadline {
                if !matches!(self.child.try_wait(), Ok(None)) {
                    return;
                }
                thread::sleep(Duration::from_millis(50));
            }
            let _ = self.child.kill();
            let _ = self.child.wait();
        });
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Models {
    pub setting: String,
    pub current: String,
    pub choices: Vec<Model>,
    pub place: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub note: String,
    pub is_in_the_cloud: Option<bool>,
}

impl Models {
    pub fn current_name(&self) -> &str {
        let current = self.choices.iter().find(|model| model.id == self.current);
        current.map_or(self.current.as_str(), |model| model.name.as_str())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ending {
    Done,
    Stopped,
    CutShort,
    Declined,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    NeedsLogin,
    Problem(String),
    Left(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Report {
    Ready(Option<Models>),
    Thinking,
    Said(String),
    Barred(String),
    Models(Models),
    ModelChosen(Option<Models>),
    ModelRefused(String),
    Finished(Ending),
    Failed(Trouble),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Purpose {
    Greeting,
    Opening,
    Prompt,
    Choice,
}

struct Wire {
    writer: Mutex<Option<Box<dyn Write + Send>>>,
    last_id: AtomicU64,
    waiting: Mutex<BTreeMap<u64, Purpose>>,
    session: OnceLock<String>,
    is_closed: AtomicBool,
}

impl Wire {
    fn write(&self, message: &Value) -> bool {
        let mut writer = self.writer.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(writer) = writer.as_mut() else { return false };
        writeln!(writer, "{message}").and_then(|()| writer.flush()).is_ok()
    }

    fn request(&self, purpose: Purpose, method: &str, given: &Value) -> bool {
        let id = self.last_id.fetch_add(1, Ordering::Relaxed) + 1;
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).insert(id, purpose);
        self.write(&json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": given }))
    }

    fn answer(&self, id: &Value, result: Result<Value, (i64, &str)>) {
        let mut answer = json!({ "jsonrpc": "2.0", "id": id });
        match result {
            Ok(result) => answer["result"] = result,
            Err((code, message)) => answer["error"] = json!({ "code": code, "message": message }),
        }
        self.write(&answer);
    }

    fn purpose_of(&self, id: &Value) -> Option<Purpose> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner).remove(&id.as_u64()?)
    }
}

pub struct Session {
    wire: Arc<Wire>,
    process: Option<Process>,
}

impl Session {
    pub fn open(link: Link, opening: Value, report: impl Fn(Report) + Send + 'static) -> Self {
        let Link { reader, writer, process } = link;
        let wire = Arc::new(Wire {
            writer: Mutex::new(Some(writer)),
            last_id: AtomicU64::new(0),
            waiting: Mutex::default(),
            session: OnceLock::new(),
            is_closed: AtomicBool::new(false),
        });
        let complaints = process.as_ref().map(|process| process.complaints.clone()).unwrap_or_default();
        let listener = Listener { wire: wire.clone(), opening, report, last_message: None };
        thread::spawn(move || listener.run(reader, &complaints));
        Self { wire, process }
    }

    pub fn prompt(&self, texts: &[String]) -> bool {
        let content: Vec<Value> = texts.iter().map(|text| json!({ "type": "text", "text": text })).collect();
        let given = json!({ "sessionId": self.wire.session.get(), "prompt": content });
        self.wire.request(Purpose::Prompt, "session/prompt", &given)
    }

    pub fn stop(&self) {
        let given = json!({ "sessionId": self.wire.session.get() });
        self.wire.write(&json!({ "jsonrpc": "2.0", "method": "session/cancel", "params": given }));
    }

    pub fn choose_model(&self, setting: &str, model: &str) {
        let given = json!({ "sessionId": self.wire.session.get(), "configId": setting, "value": model });
        self.wire.request(Purpose::Choice, "session/set_config_option", &given);
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.wire.is_closed.store(true, Ordering::Relaxed);
        self.wire.writer.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(process) = self.process.take() {
            process.leave();
        }
    }
}

struct Listener<R> {
    wire: Arc<Wire>,
    opening: Value,
    report: R,
    last_message: Option<String>,
}

impl<R: Fn(Report)> Listener<R> {
    fn run(mut self, reader: Box<dyn Read + Send>, complaints: &Mutex<VecDeque<String>>) {
        let greeting = json!({
            "protocolVersion": PROTOCOL,
            "clientInfo": { "name": "life", "title": "Life", "version": env!("CARGO_PKG_VERSION") },
            "clientCapabilities": { "fs": { "readTextFile": false, "writeTextFile": false }, "terminal": false },
        });
        self.wire.request(Purpose::Greeting, "initialize", &greeting);
        for line in BufReader::new(reader).lines().map_while(Result::ok) {
            if let Ok(message) = serde_json::from_str::<Value>(&line) {
                self.hear(&message);
            }
        }
        if !self.wire.is_closed.load(Ordering::Relaxed) {
            let complaints = complaints.lock().unwrap_or_else(PoisonError::into_inner);
            let last = complaints.iter().rev().find(|line| !line.trim().is_empty()).cloned();
            (self.report)(Report::Failed(Trouble::Left(last.unwrap_or_default())));
        }
    }

    fn hear(&mut self, message: &Value) {
        let given = &message["params"];
        match (message["method"].as_str(), message.get("id")) {
            (Some("session/update"), None) => self.update(&given["update"]),
            (Some("session/request_permission"), Some(id)) => self.decide(id, given),
            (Some(_), Some(id)) => self.wire.answer(id, Err((METHOD_NOT_FOUND, "Method not found"))),
            (Some(_), None) => {}
            (None, Some(id)) => {
                if let Some(purpose) = self.wire.purpose_of(id) {
                    match message.get("error") {
                        Some(error) => self.failed(purpose, error),
                        None => self.answered(purpose, &message["result"]),
                    }
                }
            }
            (None, None) => {}
        }
    }

    fn answered(&mut self, purpose: Purpose, result: &Value) {
        match purpose {
            Purpose::Greeting => {
                self.wire.request(Purpose::Opening, "session/new", &self.opening);
            }
            Purpose::Opening => {
                if let Some(session) = result["sessionId"].as_str() {
                    let _ = self.wire.session.set(session.to_owned());
                    (self.report)(Report::Ready(models_in(result)));
                }
            }
            Purpose::Prompt => {
                self.last_message = None;
                (self.report)(Report::Finished(match result["stopReason"].as_str() {
                    Some("cancelled") => Ending::Stopped,
                    Some("refusal") => Ending::Declined,
                    Some("max_tokens" | "max_turn_requests") => Ending::CutShort,
                    _ => Ending::Done,
                }));
            }
            Purpose::Choice => (self.report)(Report::ModelChosen(models_in(result))),
        }
    }

    fn failed(&mut self, purpose: Purpose, error: &Value) {
        if purpose == Purpose::Prompt {
            self.last_message = None;
        }
        let trouble = if error["code"].as_i64() == Some(LOGIN_NEEDED) {
            Trouble::NeedsLogin
        } else {
            let details = error["data"]["details"].as_str().or(error["message"].as_str());
            Trouble::Problem(details.unwrap_or("unknown problem").to_owned())
        };
        (self.report)(match (purpose, trouble) {
            (Purpose::Choice, Trouble::Problem(problem)) => Report::ModelRefused(problem),
            (_, trouble) => Report::Failed(trouble),
        });
    }

    fn update(&mut self, update: &Value) {
        match update["sessionUpdate"].as_str() {
            Some("agent_message_chunk") => {
                let Some(text) = update["content"]["text"].as_str() else { return };
                let message = update["messageId"].as_str().map(str::to_owned);
                let is_next =
                    self.last_message.is_some() && message.is_some() && self.last_message != message;
                if message.is_some() {
                    self.last_message = message;
                }
                (self.report)(Report::Said(if is_next { format!("\n\n{text}") } else { text.to_owned() }));
            }
            Some("agent_thought_chunk" | "tool_call" | "tool_call_update") => {
                (self.report)(Report::Thinking);
            }
            Some("config_option_update") => {
                if let Some(models) = models_in(update) {
                    (self.report)(Report::Models(models));
                }
            }
            _ => {}
        }
    }

    fn decide(&self, id: &Value, given: &Value) {
        let call = &given["toolCall"];
        let real_name = call["_meta"]["claudeCode"]["toolName"].as_str();
        let name = real_name.or(call["title"].as_str()).unwrap_or("something else");
        let is_one_of_life = |own: &str| real_name.is_some() || TOOLS.iter().any(|tool| tool.name == own);
        let is_own = OWN_TOOLS.iter().filter_map(|prefix| name.strip_prefix(prefix)).any(is_one_of_life);
        let wanted = if is_own { "allow_once" } else { "reject_once" };
        let option =
            given["options"].as_array().into_iter().flatten().find(|option| option["kind"] == wanted);
        let outcome = match option {
            Some(option) => json!({ "outcome": "selected", "optionId": option["optionId"] }),
            None => json!({ "outcome": "cancelled" }),
        };
        self.wire.answer(id, Ok(json!({ "outcome": outcome })));
        if !is_own {
            (self.report)(Report::Barred(name.to_owned()));
        }
    }
}

fn models_in(result: &Value) -> Option<Models> {
    let option = result["configOptions"].as_array()?.iter().find(|option| option["category"] == "model")?;
    let mut choices = Vec::new();
    for entry in option["options"].as_array()? {
        let grouped = entry["options"].as_array().map(Vec::as_slice);
        for choice in grouped.unwrap_or(std::slice::from_ref(entry)) {
            if let (Some(id), Some(name)) = (choice["value"].as_str(), choice["name"].as_str()) {
                let note = choice["description"].as_str().unwrap_or_default();
                choices.push(Model {
                    id: id.to_owned(),
                    name: name.to_owned(),
                    note: note.to_owned(),
                    is_in_the_cloud: choice[IN_THE_CLOUD].as_bool(),
                });
            }
        }
    }
    Some(Models {
        setting: option["id"].as_str()?.to_owned(),
        current: option["currentValue"].as_str().unwrap_or_default().to_owned(),
        choices,
        place: option[PLACE_OF_THE_WORDS].as_str().map(str::to_owned),
    })
}
