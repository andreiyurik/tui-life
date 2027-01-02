pub(crate) mod address;
mod chat;
mod claude;
mod look;

use crate::agent::{Agent, Standing, ToolServer};
use crate::keys::Keys;
use crate::on_this_computer::OnThisComputer;
use crate::session::{IN_THE_CLOUD, Link, PLACE_OF_THE_WORDS};
use address::Address;
use chat::Chat;
use claude::Claude;
use life_tools::tools::Tools;
use look::{Found, Looker, Obstacle, Offer};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use tokio::runtime::Builder;
use tokio::sync::mpsc::{UnboundedReceiver, unbounded_channel};
use tokio::task::spawn_blocking;

pub(crate) use claude::{PLACE as CLAUDE_PLACE, place_in_the_environment as place_of_claude};

const LOGIN_NEEDED: i64 = -32000;
const METHOD_NOT_FOUND: i64 = -32601;
const PROBLEM: i64 = -32603;
const MOST_ROUNDS: usize = 40;
const SESSION: &str = "life";
const STOPPED: &str = "The person stopped you before this finished. Look at the data before you try again.";
const DONE: &str = "end_turn";
const CANCELLED: &str = "cancelled";
const DECLINED: &str = "refusal";
const CUT_SHORT: &str = "max_tokens";
const TOO_LONG: &str = "max_turn_requests";

pub struct Access {
    pub agent: Agent,
    pub address: Option<String>,
    pub model: Option<String>,
    pub keys: Arc<Keys>,
}

type Outcome = Result<String, String>;

#[derive(Clone, Debug)]
struct Call {
    id: String,
    name: String,
    given: Result<Value, String>,
}

enum Piece<'a> {
    Text(&'a str),
    Thinking,
}

enum Step {
    Called(Vec<Call>),
    Ended(&'static str),
}

enum Brain {
    Claude(Box<Claude>),
    Chat(Box<Chat>),
}

pub fn place_of(agent: Agent, address: Option<&str>) -> Option<String> {
    match agent {
        Agent::ClaudeApi => Some(CLAUDE_PLACE.to_owned()),
        Agent::Api | Agent::Local => Address::read(address?).map(|address| address.place()),
        Agent::Claude | Agent::OpenCode => None,
    }
}

pub fn standing(access: &Access) -> Standing {
    if access.agent != Agent::Local {
        let place = place_of(access.agent, access.address.as_deref());
        return match place.and_then(|place| access.keys.find(&place)) {
            Some(_) => Standing::Ready("key saved".to_owned()),
            None => Standing::Missing("not set up".to_owned()),
        };
    }
    let looking = Builder::new_current_thread().enable_all().build().map(|runtime| {
        runtime.block_on(async { access.find().await.map(|(_, found)| found.dialect.name()) })
    });
    match looking {
        Ok(Ok(name)) => Standing::Ready(format!("{name} is running")),
        Ok(Err(Obstacle::NeedsKey)) => Standing::Missing("needs a key".to_owned()),
        _ => Standing::Missing("not running".to_owned()),
    }
}

impl Access {
    async fn find(&self) -> Result<(Looker, Found), Obstacle> {
        let typed = self.address.as_deref().map(str::trim).filter(|typed| !typed.is_empty());
        let address = match typed {
            Some(typed) => Some(
                Address::read(typed)
                    .ok_or_else(|| Obstacle::Problem(format!("\"{typed}\" is not an address.")))?,
            ),
            None => None,
        };
        let is_near = address.as_ref().is_none_or(Address::is_on_this_computer);
        let looker = Looker::new(is_near)?;
        let key = address.as_ref().and_then(|address| self.keys.find(&address.place()));
        let found = match (address, self.agent) {
            (Some(address), Agent::Local) => looker.look_at_own(&address, key).await?,
            (Some(address), _) => looker.look_at_api(&address, key).await?,
            (None, _) => looker.look_around().await?,
        };
        Ok((looker, found))
    }
}

impl Brain {
    async fn wake(access: &Access) -> Result<Self, Obstacle> {
        let wanted = access.model.as_deref();
        if access.agent == Agent::ClaudeApi {
            let client = claude::client(&access.keys)?;
            return Ok(Self::Claude(Box::new(Claude::connect(client, wanted).await?)));
        }
        let (looker, found) = access.find().await?;
        Ok(Self::Chat(Box::new(Chat::new(looker.into_http(), found, wanted))))
    }

    fn offers(&self) -> &[Offer] {
        match self {
            Self::Claude(claude) => claude.offers(),
            Self::Chat(chat) => chat.offers(),
        }
    }

    fn model(&self) -> &str {
        match self {
            Self::Claude(claude) => claude.model(),
            Self::Chat(chat) => chat.model(),
        }
    }

    fn place(&self) -> String {
        match self {
            Self::Claude(claude) => claude.place(),
            Self::Chat(chat) => chat.place(),
        }
    }

    fn choose(&mut self, model: &str) {
        match self {
            Self::Claude(claude) => claude.choose(model),
            Self::Chat(chat) => chat.choose(model),
        }
    }

    fn hear(&mut self, words: &str) {
        match self {
            Self::Claude(claude) => claude.hear(words),
            Self::Chat(chat) => chat.hear(words),
        }
    }

    async fn think(&mut self, tell: &dyn Fn(Piece<'_>)) -> Result<Step, Obstacle> {
        match self {
            Self::Claude(claude) => claude.think(tell).await,
            Self::Chat(chat) => chat.think(tell).await,
        }
    }

    fn learn(&mut self, outcomes: &[(Call, Outcome)]) {
        match self {
            Self::Claude(claude) => claude.learn(outcomes),
            Self::Chat(chat) => chat.learn(outcomes),
        }
    }

    fn interrupted(&mut self) {
        match self {
            Self::Claude(claude) => claude.interrupted(),
            Self::Chat(chat) => chat.interrupted(),
        }
    }

    fn options(&self) -> Value {
        let choices: Vec<Value> = self
            .offers()
            .iter()
            .map(|offer| {
                json!({
                    "value": offer.id, "name": offer.name, "description": offer.note,
                    IN_THE_CLOUD: offer.is_in_the_cloud,
                })
            })
            .collect();
        json!([{
            "id": "model", "name": "Model", "category": "model", "type": "select",
            "currentValue": self.model(), "options": choices, PLACE_OF_THE_WORDS: self.place(),
        }])
    }
}

struct Ear(UnixStream);

impl Write for Ear {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.0.flush()
    }
}

impl Drop for Ear {
    fn drop(&mut self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

struct Mouth(Mutex<UnixStream>);

impl Mouth {
    fn say(&self, message: &Value) {
        let mut stream = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let _ = writeln!(stream, "{message}");
    }

    fn answer(&self, id: &Value, result: Result<Value, (i64, String)>) {
        self.say(&match result {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err((code, message)) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
            }
        });
    }

    fn update(&self, update: &Value) {
        let given = json!({ "sessionId": SESSION, "update": update });
        self.say(&json!({ "jsonrpc": "2.0", "method": "session/update", "params": given }));
    }

    fn piece(&self, piece: Piece<'_>, message: usize) {
        self.update(&match piece {
            Piece::Text(text) => json!({
                "sessionUpdate": "agent_message_chunk", "messageId": message.to_string(),
                "content": { "type": "text", "text": text },
            }),
            Piece::Thinking => json!({
                "sessionUpdate": "agent_thought_chunk", "content": { "type": "text", "text": "" },
            }),
        });
    }
}

struct Inbox {
    messages: UnboundedReceiver<Value>,
    later: VecDeque<Value>,
}

impl Inbox {
    async fn next(&mut self) -> Option<Value> {
        match self.later.pop_front() {
            Some(message) => Some(message),
            None => self.messages.recv().await,
        }
    }

    async fn stopped(&mut self) {
        while let Some(message) = self.messages.recv().await {
            if message["method"] == "session/cancel" {
                return;
            }
            self.later.push_back(message);
        }
    }
}

pub fn open(access: Access, tools: &ToolServer) -> Result<Link, String> {
    let tools = Tools::from_variables(&tools.environment)?;
    let problem = |error: io::Error| format!("The assistant did not start: {error}");
    let (near, far) = UnixStream::pair().map_err(problem)?;
    let hearing = far.try_clone().map_err(problem)?;
    let reader: Box<dyn Read + Send> = Box::new(near.try_clone().map_err(problem)?);
    let (sender, messages) = unbounded_channel();
    thread::spawn(move || {
        for line in BufReader::new(hearing).lines().map_while(Result::ok) {
            let Ok(message) = serde_json::from_str(&line) else { continue };
            if sender.send(message).is_err() {
                return;
            }
        }
    });
    let runtime = Builder::new_current_thread().enable_all().build().map_err(problem)?;
    thread::spawn(move || {
        let inbox = Inbox { messages, later: VecDeque::new() };
        let mouth = Mouth(Mutex::new(far));
        runtime.block_on(serve(inbox, &mouth, access, Arc::new(tools)));
        let _ = mouth.0.lock().unwrap_or_else(PoisonError::into_inner).shutdown(Shutdown::Both);
        runtime.shutdown_background();
    });
    Ok(Link { reader, writer: Box::new(Ear(near)), process: None })
}

async fn serve(mut inbox: Inbox, mouth: &Mouth, access: Access, tools: Arc<Tools>) {
    let mut brain = None;
    let mut last_message = 0;
    while let Some(message) = inbox.next().await {
        let given = &message["params"];
        let Some(id) = message.get("id") else { continue };
        match (message["method"].as_str().unwrap_or_default(), &mut brain) {
            ("initialize", _) => {
                mouth.answer(id, Ok(json!({ "protocolVersion": 1, "agentCapabilities": {} })));
            }
            ("session/new", brain) => match Brain::wake(&access).await {
                Ok(woken) => {
                    let result = json!({ "sessionId": SESSION, "configOptions": woken.options() });
                    *brain = Some(woken);
                    mouth.answer(id, Ok(result));
                }
                Err(obstacle) => mouth.answer(id, Err(refusal(&obstacle))),
            },
            ("session/prompt", Some(brain)) => {
                let words: Vec<&str> = given["prompt"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|block| block["text"].as_str())
                    .collect();
                brain.hear(&words.join("\n\n"));
                let done = answer_fully(brain, &mut inbox, mouth, &tools, &mut last_message).await;
                let result = done.map(|reason| json!({ "stopReason": reason }));
                mouth.answer(id, result.map_err(|obstacle| refusal(&obstacle)));
            }
            ("session/set_config_option", Some(brain)) => {
                brain.choose(given["value"].as_str().unwrap_or_default());
                mouth.answer(id, Ok(json!({ "configOptions": brain.options() })));
            }
            _ => mouth.answer(id, Err((METHOD_NOT_FOUND, "Method not found".to_owned()))),
        }
    }
}

async fn answer_fully(
    brain: &mut Brain,
    inbox: &mut Inbox,
    mouth: &Mouth,
    tools: &Arc<Tools>,
    last_message: &mut usize,
) -> Result<&'static str, Obstacle> {
    for _ in 0..MOST_ROUNDS {
        *last_message += 1;
        let message = *last_message;
        let tell = |piece: Piece<'_>| mouth.piece(piece, message);
        let step = tokio::select! {
            biased;
            () = inbox.stopped() => None,
            step = brain.think(&tell) => Some(step?),
        };
        let calls = match step {
            None => {
                brain.interrupted();
                return Ok(CANCELLED);
            }
            Some(Step::Ended(reason)) => return Ok(reason),
            Some(Step::Called(calls)) => calls,
        };
        let mut outcomes = Vec::with_capacity(calls.len());
        let mut is_stopped = false;
        for call in calls {
            let outcome = match &call.given {
                _ if is_stopped => Err(STOPPED.to_owned()),
                Err(problem) => Err(problem.clone()),
                Ok(given) => {
                    mouth.update(&json!({ "sessionUpdate": "tool_call", "title": call.name }));
                    let (tools, name, given) = (tools.clone(), call.name.clone(), given.clone());
                    let mut working = spawn_blocking(move || tools.call(&name, &given));
                    tokio::select! {
                        biased;
                        done = &mut working => done.unwrap_or_else(|error| Err(error.to_string())),
                        () = inbox.stopped() => {
                            is_stopped = true;
                            let _ = working.await;
                            Err(STOPPED.to_owned())
                        }
                    }
                }
            };
            outcomes.push((call, outcome));
        }
        brain.learn(&outcomes);
        if is_stopped {
            brain.interrupted();
            return Ok(CANCELLED);
        }
    }
    Ok(TOO_LONG)
}

fn refusal(obstacle: &Obstacle) -> (i64, String) {
    let code = if *obstacle == Obstacle::NeedsKey { LOGIN_NEEDED } else { PROBLEM };
    (code, obstacle.text())
}
