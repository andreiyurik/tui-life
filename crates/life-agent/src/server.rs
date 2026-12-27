use crate::tools::{TOOLS, Tools};
use life_core::exchange::{HELP_GUIDE, LINES_GUIDE};
use serde_json::{Value, json};
use std::io::{self, BufRead, Write};
use std::sync::{Arc, Mutex};
use std::thread;

const GUIDE: &str = include_str!("guide.md");
const REVISIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];
const METHOD_NOT_FOUND: i64 = -32601;

pub fn guide() -> String {
    format!("{GUIDE}\n{LINES_GUIDE}\n{HELP_GUIDE}")
}

pub fn serve(input: impl BufRead, output: impl Write + Send + 'static, tools: Tools) -> io::Result<()> {
    let output = Arc::new(Mutex::new(output));
    let tools = Arc::new(tools);
    let mut running = Vec::new();
    for line in input.lines() {
        let line = line?;
        let Ok(message) = serde_json::from_str::<Value>(&line) else { continue };
        let Some(id) = message.get("id").filter(|id| !id.is_null()).cloned() else { continue };
        let (tools, output) = (tools.clone(), output.clone());
        running.retain(|call: &thread::JoinHandle<_>| !call.is_finished());
        running.push(thread::spawn(move || {
            let answer = match respond(&message, &tools) {
                Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                Err((code, problem)) => {
                    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": problem } })
                }
            };
            if let Ok(mut output) = output.lock() {
                let _ = writeln!(output, "{answer}").and_then(|()| output.flush());
            }
        }));
    }
    for call in running {
        let _ = call.join();
    }
    Ok(())
}

fn respond(message: &Value, tools: &Tools) -> Result<Value, (i64, String)> {
    let given = message.get("params").cloned().unwrap_or_default();
    match message.get("method").and_then(Value::as_str).unwrap_or_default() {
        "initialize" => {
            let asked = given.get("protocolVersion").and_then(Value::as_str).unwrap_or_default();
            let revision = REVISIONS.iter().find(|known| **known == asked).unwrap_or(&REVISIONS[0]);
            Ok(json!({
                "protocolVersion": revision,
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "life", "version": env!("CARGO_PKG_VERSION") },
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => {
            let tools = TOOLS.iter().map(|tool| {
                json!({
                    "name": tool.name,
                    "description": tool.about,
                    "inputSchema": (tool.takes)(),
                    "annotations": { "readOnlyHint": tool.only_reads, "openWorldHint": false },
                })
            });
            Ok(json!({ "tools": tools.collect::<Vec<_>>() }))
        }
        "tools/call" => {
            let name = given.get("name").and_then(Value::as_str).unwrap_or_default();
            let result = tools.call(name, given.get("arguments").unwrap_or(&Value::Null));
            let is_error = result.is_err();
            let text = result.unwrap_or_else(|problem| problem);
            Ok(json!({ "content": [{ "type": "text", "text": text }], "isError": is_error }))
        }
        method => Err((METHOD_NOT_FOUND, format!("Method not found: {method}"))),
    }
}
