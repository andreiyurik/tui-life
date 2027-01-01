use jiff::Timestamp;
use life_core::caller::Caller;
use life_core::guide;
use life_tools::outside::{Client, own_name};
use life_tools::tools::Tools;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::{self, BufRead, Write};
use std::process;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

const WITHOUT_A_HANDSHAKE: &str = "2026-07-28";
const REVISIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const NOT_A_REQUEST: i64 = -32600;
const METHOD_NOT_FOUND: i64 = -32601;
const INVALID_PARAMS: i64 = -32602;
const NOT_JSON: i64 = -32700;
const UNSUPPORTED_VERSION: i64 = -32022;
const VERSION: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT: &str = "io.modelcontextprotocol/clientInfo";
const CAPABILITIES: &str = "io.modelcontextprotocol/clientCapabilities";
const SERVER: &str = "io.modelcontextprotocol/serverInfo";
const LISTS_STAY_FOR_MILLIS: u64 = 3_600_000;

struct Problem {
    code: i64,
    message: String,
    data: Option<Value>,
}

impl Problem {
    fn new(code: i64, message: impl Into<String>) -> Self {
        Self { code, message: message.into(), data: None }
    }

    fn answer(self, id: &Value) -> Value {
        let mut error = json!({ "code": self.code, "message": self.message });
        if let Some(data) = self.data {
            error["data"] = data;
        }
        json!({ "jsonrpc": "2.0", "id": id, "error": error })
    }
}

struct Desk<Output> {
    tools: Tools,
    output: Mutex<Output>,
    cancelled: Mutex<BTreeMap<String, bool>>,
    client: Mutex<String>,
    session: String,
}

fn held<Held>(lock: &Mutex<Held>) -> MutexGuard<'_, Held> {
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<Output: Write> Desk<Output> {
    fn write(&self, answer: &Value) {
        let mut output = held(&self.output);
        let _ = writeln!(output, "{answer}").and_then(|()| output.flush());
    }

    fn begin(&self, id: &Value) {
        held(&self.cancelled).insert(id.to_string(), false);
    }

    fn cancel(&self, id: &Value) {
        if let Some(is_cancelled) = held(&self.cancelled).get_mut(&id.to_string()) {
            *is_cancelled = true;
        }
    }

    fn is_cancelled(&self, id: &Value) -> bool {
        held(&self.cancelled).get(&id.to_string()).copied().unwrap_or_default()
    }

    fn work(&self, id: &Value, message: &Value) {
        let answer = (!self.is_cancelled(id)).then(|| match self.respond(id, message) {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(problem) => problem.answer(id),
        });
        let is_cancelled = held(&self.cancelled).remove(&id.to_string()).unwrap_or_default();
        if let Some(answer) = answer.filter(|_| !is_cancelled) {
            self.write(&answer);
        }
    }

    fn respond(&self, id: &Value, message: &Value) -> Result<Value, Problem> {
        let given = message.get("params").cloned().unwrap_or_default();
        let method = message.get("method").and_then(Value::as_str).unwrap_or_default();
        let about = given.get("_meta").cloned().unwrap_or_default();
        match about.get(VERSION).and_then(Value::as_str) {
            Some(version) => self.respond_at_once(id, method, &given, &about, version),
            None if method == "server/discover" => {
                Err(Problem::new(INVALID_PARAMS, format!("_meta needs {VERSION}")))
            }
            None => self.respond_after_a_handshake(id, method, &given),
        }
    }

    fn respond_at_once(
        &self,
        id: &Value,
        method: &str,
        given: &Value,
        about: &Value,
        version: &str,
    ) -> Result<Value, Problem> {
        if version != WITHOUT_A_HANDSHAKE && !REVISIONS.contains(&version) {
            let data = json!({ "supported": versions(), "requested": version });
            let problem = Problem::new(UNSUPPORTED_VERSION, "Unsupported protocol version");
            return Err(Problem { data: Some(data), ..problem });
        }
        if !about.get(CAPABILITIES).is_some_and(Value::is_object) {
            return Err(Problem::new(INVALID_PARAMS, format!("_meta needs {CAPABILITIES}")));
        }
        let mut result = match method {
            "server/discover" => json!({
                "supportedVersions": versions(),
                "capabilities": { "tools": {} },
                "instructions": guide::core(Caller::Tool),
            }),
            "tools/list" => self.list(),
            "tools/call" => self.call(id, given, about[CLIENT]["name"].as_str().unwrap_or_default()),
            method => return Err(unknown(method)),
        };
        if method != "tools/call" {
            result["ttlMs"] = json!(LISTS_STAY_FOR_MILLIS);
            result["cacheScope"] = json!("public");
        }
        result["resultType"] = json!("complete");
        result["_meta"] = json!({ SERVER: itself() });
        Ok(result)
    }

    fn respond_after_a_handshake(&self, id: &Value, method: &str, given: &Value) -> Result<Value, Problem> {
        match method {
            "initialize" => {
                let asked = given.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
                let revision = REVISIONS.iter().find(|known| **known == asked).unwrap_or(&REVISIONS[0]);
                let name = given["clientInfo"]["name"].as_str().unwrap_or_default();
                name.clone_into(&mut held(&self.client));
                Ok(json!({
                    "protocolVersion": revision,
                    "capabilities": { "tools": {} },
                    "serverInfo": itself(),
                    "instructions": guide::core(Caller::Tool),
                }))
            }
            "ping" => Ok(json!({})),
            "tools/list" => Ok(self.list()),
            "tools/call" => {
                let client = held(&self.client).clone();
                Ok(self.call(id, given, &client))
            }
            method => Err(unknown(method)),
        }
    }

    fn list(&self) -> Value {
        let tools = self.tools.offered().map(|tool| {
            json!({
                "name": tool.name,
                "description": tool.about,
                "inputSchema": (tool.takes)(),
                "annotations": {
                    "readOnlyHint": tool.only_reads,
                    "destructiveHint": tool.may_destroy,
                    "openWorldHint": false,
                },
            })
        });
        json!({ "tools": tools.collect::<Vec<_>>() })
    }

    fn call(&self, id: &Value, given: &Value, client: &str) -> Value {
        let name = given.get("name").and_then(Value::as_str).unwrap_or_default();
        let call = format!("{}/{id}", self.session);
        let name_of_client = own_name(client);
        let client = Client { name: &name_of_client, call: Some(&call), said: None };
        let result = self.tools.call_by(client, name, given.get("arguments").unwrap_or(&Value::Null));
        let is_error = result.is_err();
        let text = result.unwrap_or_else(|problem| problem);
        json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
    }
}

fn unknown(method: &str) -> Problem {
    Problem::new(METHOD_NOT_FOUND, format!("Method not found: {method}"))
}

fn versions() -> Vec<&'static str> {
    [&[WITHOUT_A_HANDSHAKE], REVISIONS].concat()
}

fn itself() -> Value {
    json!({ "name": "life", "version": env!("CARGO_PKG_VERSION") })
}

pub fn serve(input: impl BufRead, output: impl Write + Send + 'static, tools: Tools) -> io::Result<()> {
    let desk = Arc::new(Desk {
        tools,
        output: Mutex::new(output),
        cancelled: Mutex::default(),
        client: Mutex::default(),
        session: format!("{}-{}", process::id(), Timestamp::now().as_nanosecond()),
    });
    let mut running = Vec::new();
    for line in input.split(b'\n') {
        let line = line?;
        if line.iter().all(u8::is_ascii_whitespace) {
            continue;
        }
        let Ok(message) = serde_json::from_slice::<Value>(&line) else {
            desk.write(&Problem::new(NOT_JSON, "This line is not JSON").answer(&Value::Null));
            continue;
        };
        if message["method"] == "notifications/cancelled" {
            desk.cancel(&message["params"]["requestId"]);
        }
        let is_a_request = message.get("method").is_some();
        let is_an_answer = message.get("result").or(message.get("error")).is_some();
        if !is_a_request && !is_an_answer {
            let id = message.get("id").unwrap_or(&Value::Null);
            desk.write(&Problem::new(NOT_A_REQUEST, "Send one request a line, with a method").answer(id));
            continue;
        }
        let Some(id) = message.get("id").filter(|id| is_a_request && !id.is_null()).cloned() else {
            continue;
        };
        desk.begin(&id);
        if message["method"] == "initialize" {
            desk.work(&id, &message);
            continue;
        }
        let desk = desk.clone();
        running.retain(|call: &thread::JoinHandle<_>| !call.is_finished());
        running.push(thread::spawn(move || desk.work(&id, &message)));
    }
    for call in running {
        let _ = call.join();
    }
    Ok(())
}
