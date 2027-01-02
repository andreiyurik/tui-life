use crate::provider::look::{Dialect, Found, MOST_BYTES_HEARD, Obstacle, Offer, read, refused};
use crate::provider::{CUT_SHORT, Call, DONE, Outcome, Piece, Step};
use life_core::guide;
use life_tools::tools::in_life;
use reqwest::{Client, Response};
use serde_json::{Value, json};

pub const WANTED_CONTEXT: u64 = 16_384;
const LEAST_CONTEXT: u64 = 8_192;
const BYTES_PER_TOKEN: usize = 3;
const SHARE_FOR_HISTORY: usize = 2;
const MOST_CALLS_AT_ONCE: usize = 128;
const THOUGHT_STARTS: &str = "<think>";
const THOUGHT_ENDS: &str = "</think>";

pub struct Chat {
    http: Client,
    server: Found,
    model: Offer,
    tools: Value,
    messages: Vec<Value>,
    said: String,
    is_loaded: bool,
}

impl Chat {
    pub fn new(http: Client, server: Found, wanted: Option<&str>) -> Self {
        let wanted = server.offers.iter().find(|offer| Some(offer.id.as_str()) == wanted);
        let model = wanted.unwrap_or(&server.offers[0]).clone();
        let tools = in_life().map(|tool| {
            let function =
                json!({ "name": tool.name, "description": tool.about, "parameters": (tool.takes)() });
            json!({ "type": "function", "function": function })
        });
        let tools = tools.collect();
        Self { http, server, model, tools, messages: Vec::new(), said: String::new(), is_loaded: false }
    }

    pub fn offers(&self) -> &[Offer] {
        &self.server.offers
    }

    pub fn model(&self) -> &str {
        &self.model.id
    }

    pub fn place(&self) -> String {
        self.server.address.place()
    }

    pub fn choose(&mut self, model: &str) {
        if let Some(offer) = self.server.offers.iter().find(|offer| offer.id == model) {
            self.is_loaded &= offer.id == self.model.id;
            self.model = offer.clone();
        }
    }

    pub fn hear(&mut self, words: &str) {
        match self.messages.last_mut() {
            Some(last) if last["role"] == "user" => {
                let before = last["content"].as_str().unwrap_or_default();
                last["content"] = json!(format!("{before}\n\n{words}"));
            }
            _ => self.messages.push(json!({ "role": "user", "content": words })),
        }
    }

    pub async fn think(&mut self, tell: &dyn Fn(Piece<'_>)) -> Result<Step, Obstacle> {
        self.said.clear();
        self.get_ready().await?;
        self.forget_the_oldest();
        let mut messages = vec![json!({ "role": "system", "content": guide::app() })];
        messages.extend(self.messages.iter().cloned());
        let mut body = json!({
            "model": self.model.id, "messages": messages, "tools": self.tools, "stream": true,
        });
        let path = if self.server.dialect == Dialect::Ollama {
            body["options"] = json!({ "num_ctx": self.context() });
            "api/chat"
        } else {
            self.path_of_chat()
        };
        let answer =
            refused(self.post(path, &body).await, &self.server.address, self.server.key.as_ref()).await;
        let answer = answer.map_err(|obstacle| self.explain(obstacle))?;
        let mut hearing = Hearing::default();
        self.listen(answer, &mut hearing, tell).await?;
        self.said.clear();
        let is_cut = hearing.reason.as_deref() == Some("length");
        let calls = hearing.calls();
        let mut message = json!({ "role": "assistant", "content": hearing.text });
        if is_cut || calls.is_empty() {
            self.messages.push(message);
            return Ok(Step::Ended(if is_cut { CUT_SHORT } else { DONE }));
        }
        message["tool_calls"] = calls.iter().map(|call| self.as_sent(call)).collect();
        self.messages.push(message);
        Ok(Step::Called(calls))
    }

    pub fn learn(&mut self, outcomes: &[(Call, Outcome)]) {
        for (call, outcome) in outcomes {
            let content = match outcome {
                Ok(told) => told.clone(),
                Err(problem) => format!("Error: {problem}"),
            };
            let mut message = json!({ "role": "tool", "content": content, "tool_call_id": call.id });
            if self.server.dialect == Dialect::Ollama {
                message["tool_name"] = json!(call.name);
            }
            self.messages.push(message);
        }
    }

    pub fn interrupted(&mut self) {
        let said = std::mem::take(&mut self.said);
        let content = format!("{said}\n[The person stopped this answer.]");
        self.messages.push(json!({ "role": "assistant", "content": content.trim() }));
    }

    fn path_of_chat(&self) -> &'static str {
        if self.server.dialect == Dialect::LmStudio { "v1/chat/completions" } else { "chat/completions" }
    }

    fn context(&self) -> u64 {
        self.model.context.map_or(WANTED_CONTEXT, |most| most.min(WANTED_CONTEXT))
    }

    async fn post(&self, path: &str, body: &Value) -> reqwest::Result<Response> {
        let mut request = self.http.post(format!("{}/{path}", self.server.address.text())).json(body);
        if let Some(key) = &self.server.key {
            request = request.bearer_auth(key.reveal());
        }
        request.send().await
    }

    async fn get_ready(&mut self) -> Result<(), Obstacle> {
        if self.is_loaded || self.server.dialect != Dialect::LmStudio {
            return Ok(());
        }
        match self.model.loaded_context {
            Some(context) if context < LEAST_CONTEXT => {
                return Err(Obstacle::Problem(format!(
                    "{} is loaded with a context of only {context} tokens. Unload it in LM Studio and ask again: Life loads it with {}.",
                    self.model.name,
                    self.context()
                )));
            }
            Some(_) => {}
            None => {
                let body = json!({ "model": self.model.id, "context_length": self.context() });
                let answer = self.post("api/v1/models/load", &body).await;
                read(answer, &self.server.address, self.server.key.as_ref()).await?;
                self.model.loaded_context = Some(self.context());
            }
        }
        self.is_loaded = true;
        Ok(())
    }

    fn forget_the_oldest(&mut self) {
        let context = match self.server.dialect {
            Dialect::Ollama => Some(self.context()),
            Dialect::LmStudio => self.model.loaded_context,
            Dialect::OpenAi => self.model.context,
        };
        let Some(context) = context else { return };
        let room = context as usize * BYTES_PER_TOKEN / SHARE_FOR_HISTORY;
        let size =
            |messages: &[Value]| messages.iter().map(|message| message.to_string().len()).sum::<usize>();
        while size(&self.messages) > room {
            let next = self.messages.iter().skip(1).position(|message| message["role"] == "user");
            let Some(next) = next else { return };
            self.messages.drain(..=next);
        }
    }

    fn explain(&self, obstacle: Obstacle) -> Obstacle {
        match obstacle {
            Obstacle::Problem(problem) if problem.contains("does not support tools") => {
                Obstacle::Problem(format!(
                    "{} cannot use tools, so it cannot see your data. Choose another model.",
                    self.model.name
                ))
            }
            other => other,
        }
    }

    fn as_sent(&self, call: &Call) -> Value {
        let given = call.given.clone().unwrap_or_else(|_| json!({}));
        let arguments = if self.server.dialect == Dialect::Ollama { given } else { json!(given.to_string()) };
        json!({
            "id": call.id, "type": "function", "function": { "name": call.name, "arguments": arguments },
        })
    }

    async fn listen(
        &mut self,
        mut answer: Response,
        hearing: &mut Hearing,
        tell: &dyn Fn(Piece<'_>),
    ) -> Result<(), Obstacle> {
        let is_ollama = self.server.dialect == Dialect::Ollama;
        let mut waiting = Vec::new();
        loop {
            let chunk = answer.chunk().await.map_err(|_| {
                Obstacle::Problem(format!("The connection to {} was lost.", self.server.address.place()))
            })?;
            let is_last = chunk.is_none();
            let mut searched = waiting.len();
            match chunk {
                Some(chunk) => waiting.extend_from_slice(&chunk),
                None => waiting.push(b'\n'),
            }
            while let Some(end) = waiting[searched..].iter().position(|byte| *byte == b'\n') {
                let line: Vec<u8> = waiting.drain(..=searched + end).collect();
                searched = 0;
                let line = String::from_utf8_lossy(&line);
                let line = if is_ollama { Some(line.trim()) } else { line.trim().strip_prefix("data:") };
                let Some(message) = line.and_then(|line| serde_json::from_str::<Value>(line.trim()).ok())
                else {
                    continue;
                };
                if let Some(problem) = message["error"]["message"].as_str().or(message["error"].as_str()) {
                    return Err(self.explain(Obstacle::Problem(problem.to_owned())));
                }
                let heard = if is_ollama { hearing.ollama(&message) } else { hearing.open_ai(&message) };
                if heard.is_thinking {
                    tell(Piece::Thinking);
                }
                if !heard.text.is_empty() {
                    self.said.push_str(&heard.text);
                    tell(Piece::Text(&heard.text));
                }
            }
            if waiting.len().max(hearing.size()) > MOST_BYTES_HEARD {
                let place = self.server.address.place();
                return Err(Obstacle::Problem(format!(
                    "The answer of {place} did not end, so Life stopped it."
                )));
            }
            if is_last {
                return Ok(());
            }
        }
    }
}

#[derive(Default)]
struct Heard {
    text: String,
    is_thinking: bool,
}

#[derive(Default)]
struct Hearing {
    text: String,
    reason: Option<String>,
    asked: Vec<Asked>,
    filter: ThoughtFilter,
}

#[derive(Default)]
struct Asked {
    id: String,
    name: String,
    given: String,
}

impl Hearing {
    fn size(&self) -> usize {
        let asked = self.asked.iter().map(|asked| asked.id.len() + asked.name.len() + asked.given.len());
        self.text.len() + self.filter.held.len() + asked.sum::<usize>()
    }

    fn open_ai(&mut self, message: &Value) -> Heard {
        let choice = &message["choices"][0];
        let delta = &choice["delta"];
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let index =
                call["index"].as_u64().map_or(self.asked.len().saturating_sub(1), |index| index as usize);
            if index >= MOST_CALLS_AT_ONCE {
                continue;
            }
            while self.asked.len() <= index {
                self.asked.push(Asked::default());
            }
            let asked = &mut self.asked[index];
            if let Some(id) = call["id"].as_str().filter(|id| !id.is_empty()) {
                id.clone_into(&mut asked.id);
            }
            asked.name.push_str(call["function"]["name"].as_str().unwrap_or_default());
            asked.given.push_str(call["function"]["arguments"].as_str().unwrap_or_default());
        }
        let reason = choice["finish_reason"].as_str();
        let thought = ["reasoning_content", "reasoning"].iter().any(|name| delta[*name].is_string());
        self.heard(delta["content"].as_str(), reason, thought || delta["tool_calls"].is_array())
    }

    fn ollama(&mut self, message: &Value) -> Heard {
        let part = &message["message"];
        let room = MOST_CALLS_AT_ONCE.saturating_sub(self.asked.len());
        for call in part["tool_calls"].as_array().into_iter().flatten().take(room) {
            let function = &call["function"];
            let given = &function["arguments"];
            self.asked.push(Asked {
                id: call["id"].as_str().unwrap_or_default().to_owned(),
                name: function["name"].as_str().unwrap_or_default().to_owned(),
                given: given.as_str().map_or_else(|| given.to_string(), str::to_owned),
            });
        }
        let is_thinking = part["thinking"].as_str().is_some_and(|thought| !thought.is_empty());
        self.heard(part["content"].as_str(), message["done_reason"].as_str(), is_thinking)
    }

    fn heard(&mut self, text: Option<&str>, reason: Option<&str>, is_thinking: bool) -> Heard {
        if let Some(reason) = reason {
            self.reason = Some(reason.to_owned());
        }
        let mut shown = self.filter.pass(text.unwrap_or_default());
        if reason.is_some() {
            shown.push_str(&self.filter.rest());
        }
        self.text.push_str(&shown);
        Heard { text: shown, is_thinking: is_thinking || self.filter.is_inside }
    }

    fn calls(&self) -> Vec<Call> {
        let asked = self.asked.iter().filter(|asked| !asked.name.is_empty()).enumerate();
        asked
            .map(|(index, asked)| Call {
                id: if asked.id.is_empty() { format!("call_{index}") } else { asked.id.clone() },
                name: asked.name.clone(),
                given: match asked.given.trim() {
                    "" | "null" => Ok(json!({})),
                    given => serde_json::from_str(given)
                        .map_err(|error| format!("the arguments are not valid JSON: {error}")),
                },
            })
            .collect()
    }
}

#[derive(Default)]
struct ThoughtFilter {
    held: String,
    is_inside: bool,
}

impl ThoughtFilter {
    fn pass(&mut self, text: &str) -> String {
        self.held.push_str(text);
        let mut shown = String::new();
        loop {
            let mark = if self.is_inside { THOUGHT_ENDS } else { THOUGHT_STARTS };
            let (before, is_found) = match self.held.find(mark) {
                Some(at) => (at, true),
                None => (self.held.len() - started(&self.held, mark), false),
            };
            let part: String = self.held.drain(..before).collect();
            if !self.is_inside {
                shown.push_str(&part);
            }
            if !is_found {
                return shown;
            }
            self.held.drain(..mark.len());
            if self.is_inside {
                self.held = self.held.trim_start().to_owned();
            }
            self.is_inside = !self.is_inside;
        }
    }

    fn rest(&mut self) -> String {
        let held = std::mem::take(&mut self.held);
        if self.is_inside { String::new() } else { held }
    }
}

fn started(text: &str, mark: &str) -> usize {
    (1..mark.len()).rev().find(|length| text.ends_with(&mark[..*length])).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn thoughts_inside_the_text_are_not_shown() {
        let mut filter = ThoughtFilter::default();
        let parts = ["<th", "ink>let me", " see</thi", "nk>\n\nYou weigh ", "82 < 90"];
        let mut shown: String = parts.iter().map(|part| filter.pass(part)).collect();
        shown.push_str(&filter.rest());
        assert_eq!(shown, "\n\nYou weigh 82 < 90".trim_start());
    }

    #[test]
    fn a_plain_text_that_looks_like_a_thought_is_kept() {
        let mut filter = ThoughtFilter::default();
        let shown = format!("{}{}", filter.pass("a <"), filter.rest());
        assert_eq!(shown, "a <");
    }
}
