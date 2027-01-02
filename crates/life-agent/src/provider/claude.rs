use crate::keys::{Keys, Secret};
use crate::provider::address::Address;
use crate::provider::look::{Obstacle, Offer, told_of_another_address};
use crate::provider::{CUT_SHORT, Call, DECLINED, DONE, Outcome, Piece, Step};
use anthropic::error::{ApiErrorKind, CallError, RequestError, StreamError};
use anthropic::types::beta::messages::{
    BetaCacheControlEphemeral, BetaContentBlock, BetaContentBlockParam, BetaEffortLevel, BetaFallbacksParam,
    BetaMessage, BetaMessageParam, BetaMessageStreamEvent, BetaOutputConfig, BetaStopReason,
    BetaThinkingConfigAdaptive, BetaTool, BetaToolInputSchema, BetaToolResultBlockParam, MessageCreateParams,
};
use anthropic::types::beta::models::{BetaModelInfo, ModelListParams};
use anthropic::{Client, ClientBuilder};
use life_core::guide;
use life_tools::tools::in_life;
use reqwest::Url;
use serde_json::{Map, Value};
use std::env;

pub const PLACE: &str = "api.anthropic.com";
const BASE_ADDRESS: &str = "ANTHROPIC_BASE_URL";
const USUAL_MODEL: &str = "claude-opus-5-6";
const FALLBACK: &str = "server-side-fallback-2026-07-01";
const MOST_WRITTEN: i64 = 64_000;
const MODELS_ON_A_PAGE: i64 = 1_000;

struct Model {
    offer: Offer,
    most_written: i64,
    adapts_thinking: bool,
    takes_effort: bool,
    has_fallback: bool,
}

pub struct Claude {
    client: Client,
    models: Vec<Model>,
    offers: Vec<Offer>,
    chosen: usize,
    tools: Vec<BetaTool>,
    messages: Vec<BetaMessageParam>,
    asked_at: usize,
    said: String,
    was_stopped: bool,
}

pub fn client(keys: &Keys) -> Result<Client, Obstacle> {
    let built = match keys.saved(PLACE).as_ref().map(Secret::reveal) {
        Some(key) => Client::builder().api_key(key).max_redirects(0).build(),
        None => ClientBuilder::from_env().max_redirects(0).build(),
    };
    built.map_err(|error| Obstacle::Problem(error.to_string()))
}

fn place_at(address: &str) -> String {
    Address::read(address).map_or_else(|| format!("the address in {BASE_ADDRESS}"), |address| address.place())
}

pub fn place_in_the_environment() -> String {
    let address = env::var(BASE_ADDRESS).unwrap_or_default();
    if address.trim().is_empty() { PLACE.to_owned() } else { place_at(&address) }
}

impl Claude {
    pub async fn connect(client: Client, wanted: Option<&str>) -> Result<Self, Obstacle> {
        let listing = client.beta().models().list(ModelListParams::new().limit(MODELS_ON_A_PAGE)).await;
        let models: Vec<Model> =
            listing.map_err(|error| obstacle(&client, &error))?.data.into_iter().map(described).collect();
        let at = |id: &str| models.iter().position(|model| model.offer.id == id);
        let chosen = wanted.and_then(at).or_else(|| at(USUAL_MODEL)).unwrap_or(0);
        if models.is_empty() {
            return Err(Obstacle::Problem("This key cannot use any Claude model.".to_owned()));
        }
        let offers = models.iter().map(|model| model.offer.clone()).collect();
        let tools = in_life().map(|tool| {
            let schema = BetaToolInputSchema::try_from((tool.takes)());
            schema.map(|schema| BetaTool::new(tool.name, schema).description(tool.about))
        });
        let tools = tools.collect::<Result<_, _>>().map_err(|error| Obstacle::Problem(error.to_string()))?;
        Ok(Self {
            client,
            models,
            offers,
            chosen,
            tools,
            messages: Vec::new(),
            asked_at: 0,
            said: String::new(),
            was_stopped: false,
        })
    }

    pub fn place(&self) -> String {
        place_at(self.client.base_url())
    }

    pub fn offers(&self) -> &[Offer] {
        &self.offers
    }

    pub fn model(&self) -> &str {
        &self.models[self.chosen].offer.id
    }

    pub fn choose(&mut self, wanted: &str) {
        if let Some(at) = self.models.iter().position(|model| model.offer.id == wanted) {
            self.chosen = at;
        }
    }

    pub fn hear(&mut self, words: &str) {
        self.asked_at = self.messages.len();
        let words = if std::mem::take(&mut self.was_stopped) {
            format!("(The person stopped your previous answer.)\n\n{words}")
        } else {
            words.to_owned()
        };
        self.messages.push(BetaMessageParam::user(words));
    }

    pub async fn think(&mut self, tell: &dyn Fn(Piece<'_>)) -> Result<Step, Obstacle> {
        self.said.clear();
        let call = self.client.beta().messages().create_stream(self.request());
        let mut stream = call.accumulate().await.map_err(|error| obstacle(&self.client, &error))?;
        while let Some(event) = stream.try_next().await.map_err(|error| cut_off(&self.client, &error))? {
            match event.text_delta() {
                Some(text) => {
                    self.said.push_str(text);
                    tell(Piece::Text(text));
                }
                None if matches!(event, BetaMessageStreamEvent::ContentBlockStart(_)) => {
                    tell(Piece::Thinking)
                }
                None => {}
            }
        }
        let mut message = stream.final_message().await.map_err(|error| cut_off(&self.client, &error))?;
        self.said.clear();
        match message.stop_reason {
            Some(BetaStopReason::EndTurn | BetaStopReason::StopSequence) => {
                self.keep(message);
                Ok(Step::Ended(DONE))
            }
            Some(BetaStopReason::ToolUse) => {
                keep_the_last_attempt(&mut message);
                let calls = message.tool_uses().map(|call| Call {
                    id: call.id.clone(),
                    name: call.name.clone(),
                    given: call
                        .parse_input::<Map<String, Value>>()
                        .map(Value::Object)
                        .map_err(|error| error.to_string()),
                });
                let calls = calls.collect();
                self.keep(message);
                Ok(Step::Called(calls))
            }
            Some(BetaStopReason::Refusal) => {
                self.messages.truncate(self.asked_at);
                Ok(Step::Ended(DECLINED))
            }
            _ => {
                self.keep_words(&message.text());
                Ok(Step::Ended(CUT_SHORT))
            }
        }
    }

    pub fn learn(&mut self, outcomes: &[(Call, Outcome)]) {
        let results = outcomes.iter().map(|(call, outcome)| {
            let result = BetaToolResultBlockParam::new(&call.id);
            match outcome {
                Ok(told) => result.content(told.as_str()),
                Err(problem) => result.content(problem.as_str()).is_error(true),
            }
        });
        self.messages.push(BetaMessageParam::user(results.collect::<Vec<_>>()));
    }

    pub fn interrupted(&mut self) {
        let said = std::mem::take(&mut self.said);
        self.keep_words(&said);
        self.was_stopped = true;
    }

    fn request(&self) -> MessageCreateParams {
        let model = &self.models[self.chosen];
        let mut request = MessageCreateParams::new(
            model.offer.id.as_str(),
            self.messages.clone(),
            model.most_written.min(MOST_WRITTEN),
        )
        .system(guide::app())
        .cache_control(BetaCacheControlEphemeral::new());
        for tool in &self.tools {
            request = request.add_tool(tool.clone());
        }
        if model.adapts_thinking {
            request = request.thinking(BetaThinkingConfigAdaptive::new());
        }
        if model.takes_effort {
            request = request.output_config(BetaOutputConfig::new().effort(BetaEffortLevel::Medium));
        }
        if model.has_fallback {
            request = request.add_beta(FALLBACK).fallbacks(BetaFallbacksParam::Default);
        }
        request
    }

    fn keep(&mut self, mut message: BetaMessage) {
        keep_the_last_attempt(&mut message);
        message
            .content
            .retain(|block| !matches!(block, BetaContentBlock::Text(text) if text.text.is_empty()));
        if !message.content.is_empty() {
            self.messages.push(message.into());
        }
    }

    fn keep_words(&mut self, words: &str) {
        if !words.trim().is_empty() {
            let words = BetaContentBlockParam::from(words.trim_end());
            self.messages.push(BetaMessageParam::assistant(vec![words]));
        }
    }
}

fn keep_the_last_attempt(message: &mut BetaMessage) {
    let Some(last) = message.content.iter().rposition(|block| block.kind() == "fallback") else { return };
    let mut index = 0;
    message.content.retain(|block| {
        let is_kept = index >= last || matches!(block.kind(), "text" | "fallback");
        index += 1;
        is_kept
    });
}

fn described(info: BetaModelInfo) -> Model {
    let able = info.capabilities.as_ref();
    Model {
        most_written: info.max_tokens.unwrap_or(MOST_WRITTEN),
        adapts_thinking: able.is_some_and(|able| able.thinking.types.adaptive.supported),
        takes_effort: able.is_some_and(|able| able.effort.medium.supported),
        has_fallback: info.allowed_fallback_models.as_ref().is_some_and(|models| !models.is_empty()),
        offer: Offer {
            id: info.id,
            name: info.display_name,
            context: info.max_input_tokens.and_then(|most| most.try_into().ok()),
            ..Offer::default()
        },
    }
}

fn obstacle(client: &Client, error: &CallError) -> Obstacle {
    let place = place_at(client.base_url());
    match error {
        CallError::Api(error) => {
            let another = error.header("location").filter(|_| error.status().is_redirection());
            let another = another.and_then(|location| {
                let base = Url::parse(client.base_url()).ok()?;
                told_of_another_address(&place, client.base_url(), &base, location)
            });
            another.map_or_else(|| told(&place, error.kind(), error.message()), Obstacle::Problem)
        }
        CallError::Request(RequestError::Credentials(_)) => Obstacle::NeedsKey,
        CallError::Timeout(_) | CallError::Connection(_) => Obstacle::Closed(place),
        other => Obstacle::Problem(other.to_string()),
    }
}

fn cut_off(client: &Client, error: &StreamError) -> Obstacle {
    let place = place_at(client.base_url());
    match error {
        StreamError::Event(event) => told(&place, event.kind(), event.message()),
        StreamError::Timeout(_) | StreamError::Connection(_) => {
            Obstacle::Problem(format!("The connection to {place} was lost."))
        }
        other => Obstacle::Problem(other.to_string()),
    }
}

fn told(place: &str, kind: ApiErrorKind, message: Option<&str>) -> Obstacle {
    match kind {
        ApiErrorKind::Authentication => Obstacle::WrongKey(place.to_owned()),
        ApiErrorKind::RateLimit => {
            Obstacle::Problem("Too many requests right now. Wait a minute and try again.".to_owned())
        }
        ApiErrorKind::Overloaded => {
            Obstacle::Problem("Claude is overloaded right now. Try again in a minute.".to_owned())
        }
        _ => Obstacle::Problem(message.unwrap_or("Claude answered with an unknown problem.").to_owned()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use anthropic::transport::mock::MockHttpClient;
    use serde_json::json;
    use tokio::runtime::Builder;

    struct Stage {
        server: MockHttpClient,
        claude: Claude,
    }

    fn run<T>(work: impl Future<Output = T>) -> T {
        Builder::new_current_thread().enable_all().build().unwrap().block_on(work)
    }

    fn client_of(server: &MockHttpClient) -> Client {
        Client::builder().api_key("sk-test").http_client(server.clone()).max_retries(0).build().unwrap()
    }

    fn model(id: &str, is_new: bool) -> Value {
        let support = json!({ "supported": is_new });
        json!({
            "id": id, "type": "model", "display_name": id, "created_at": "2026-12-01T00:00:00Z",
            "lifecycle": "active", "line": null, "deprecated_at": null, "retires_at": null,
            "max_input_tokens": 1_000_000, "max_tokens": if is_new { 128_000 } else { 32_000 },
            "allowed_fallback_models": if is_new { json!(["claude-opus-4-8"]) } else { json!([]) },
            "capabilities": {
                "batch": support, "citations": support, "code_execution": support,
                "image_input": support, "pdf_input": support, "structured_outputs": support,
                "context_management": { "supported": is_new },
                "effort": {
                    "supported": is_new, "low": support, "medium": support, "high": support, "max": support,
                },
                "thinking": { "supported": true, "types": { "adaptive": support, "enabled": support } },
            },
        })
    }

    fn stage() -> Stage {
        let server = MockHttpClient::new();
        let models = json!({
            "data": [model("claude-old", false), model("claude-opus-5-6", true)],
            "has_more": false, "first_id": null, "last_id": null,
        });
        server.push_json(200, models.to_string());
        let claude = run(Claude::connect(client_of(&server), None)).unwrap();
        Stage { server, claude }
    }

    fn reply(blocks: &[Value], reason: &str) -> Vec<(&'static str, Value)> {
        let usage = json!({ "input_tokens": 1, "output_tokens": 1 });
        let start = json!({
            "id": "msg_1", "type": "message", "role": "assistant", "model": "claude-opus-5-6", "content": [],
            "stop_reason": null, "stop_sequence": null, "usage": usage,
        });
        let mut events = vec![("message_start", json!({ "type": "message_start", "message": start }))];
        for (index, block) in blocks.iter().enumerate() {
            let (mut opened, delta) = (
                block.clone(),
                match block["type"].as_str().unwrap() {
                    "text" => json!({ "type": "text_delta", "text": block["text"] }),
                    "tool_use" => {
                        json!({ "type": "input_json_delta", "partial_json": block["input"].to_string() })
                    }
                    "thinking" => json!({ "type": "signature_delta", "signature": block["signature"] }),
                    _ => Value::Null,
                },
            );
            match block["type"].as_str().unwrap() {
                "text" => opened["text"] = json!(""),
                "tool_use" => opened["input"] = json!({}),
                "thinking" => opened["signature"] = json!(""),
                _ => {}
            }
            let start = json!({ "type": "content_block_start", "index": index, "content_block": opened });
            events.push(("content_block_start", start));
            if !delta.is_null() {
                let delta = json!({ "type": "content_block_delta", "index": index, "delta": delta });
                events.push(("content_block_delta", delta));
            }
            events.push(("content_block_stop", json!({ "type": "content_block_stop", "index": index })));
        }
        let ending = json!({ "stop_reason": reason, "stop_sequence": null });
        let ending = json!({ "type": "message_delta", "delta": ending, "usage": { "output_tokens": 5 } });
        events.push(("message_delta", ending));
        events.push(("message_stop", json!({ "type": "message_stop" })));
        events
    }

    fn thought() -> Value {
        json!({ "type": "thinking", "thinking": "", "signature": "signed" })
    }

    fn call(id: &str) -> Value {
        json!({ "type": "tool_use", "id": id, "name": "show", "input": { "area": "money" } })
    }

    fn text(words: &str) -> Value {
        json!({ "type": "text", "text": words })
    }

    impl Stage {
        fn think(&mut self, blocks: &[Value], reason: &str) -> Step {
            self.server.push_events(reply(blocks, reason));
            run(self.claude.think(&|_| {})).unwrap()
        }

        fn sent(&self) -> Value {
            self.server.last_request().json()
        }
    }

    #[test]
    fn a_request_uses_the_current_opus_with_what_it_supports() {
        let mut stage = stage();
        assert_eq!(stage.claude.model(), "claude-opus-5-6");
        stage.claude.hear("How is my money?");
        assert!(matches!(stage.think(&[text("Fine")], "end_turn"), Step::Ended(DONE)));
        let sent = stage.sent();
        assert_eq!((&sent["model"], &sent["fallbacks"]), (&json!("claude-opus-5-6"), &json!("default")));
        assert_eq!(sent["output_config"]["effort"], "medium");
        assert_eq!(sent["thinking"]["type"], "adaptive");
        assert_eq!(sent["cache_control"]["type"], "ephemeral");
        assert_eq!(sent["tools"].as_array().unwrap().len(), in_life().count());
        assert_eq!(stage.server.last_request().header("anthropic-beta"), Some(FALLBACK));
        stage.claude.choose("claude-old");
        stage.claude.hear("And now?");
        stage.think(&[text("Fine")], "end_turn");
        let sent = stage.sent();
        assert_eq!((&sent["model"], &sent["max_tokens"]), (&json!("claude-old"), &json!(32_000)));
        assert!(["fallbacks", "output_config", "thinking"].iter().all(|name| sent.get(name).is_none()));
    }

    #[test]
    fn thoughts_and_calls_go_back_unchanged_with_their_results() {
        let mut stage = stage();
        stage.claude.hear("How is my money?");
        let Step::Called(calls) = stage.think(&[thought(), text(""), call("t1"), call("t2")], "tool_use")
        else {
            panic!("no calls")
        };
        assert_eq!(calls[0].given, Ok(json!({ "area": "money" })));
        let outcomes = [(calls[0].clone(), Ok("900".to_owned())), (calls[1].clone(), Err("no".to_owned()))];
        stage.claude.learn(&outcomes);
        stage.think(&[text("900")], "end_turn");
        let messages = stage.sent()["messages"].clone();
        assert_eq!(messages[1]["content"][0], thought());
        assert_eq!(messages[1]["content"].as_array().unwrap().len(), 3);
        let results = &messages[2]["content"];
        assert_eq!((&results[0]["tool_use_id"], &results[1]["is_error"]), (&json!("t1"), &json!(true)));
    }

    #[test]
    fn a_declined_question_is_taken_out_of_the_conversation() {
        let mut stage = stage();
        stage.claude.hear("Something forbidden");
        assert!(matches!(stage.think(&[], "refusal"), Step::Ended(DECLINED)));
        stage.claude.hear("Something else");
        stage.think(&[text("Sure")], "end_turn");
        assert_eq!(stage.sent()["messages"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn calls_of_a_model_that_handed_over_are_not_run_or_sent_back() {
        let mut stage = stage();
        stage.claude.hear("How is my money?");
        let handover = json!({
            "type": "fallback", "from": { "model": "claude-opus-5-6" }, "to": { "model": "claude-opus-4-8" },
            "trigger": { "type": "refusal", "category": null, "explanation": null },
        });
        let blocks = [thought(), text("Let me"), call("t1"), handover, call("t2")];
        let Step::Called(calls) = stage.think(&blocks, "tool_use") else { panic!("no calls") };
        assert_eq!(calls.iter().map(|call| call.id.as_str()).collect::<Vec<_>>(), ["t2"]);
        stage.claude.learn(&[(calls[0].clone(), Ok("900".to_owned()))]);
        stage.think(&[text("900")], "end_turn");
        let sent = stage.sent();
        let kinds: Vec<&str> = sent["messages"][1]["content"]
            .as_array()
            .unwrap()
            .iter()
            .map(|block| block["type"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["text", "fallback", "tool_use"]);
    }

    #[test]
    fn a_call_that_was_cut_off_is_not_run() {
        let mut stage = stage();
        stage.claude.hear("How is my money?");
        assert!(matches!(
            stage.think(&[text("Let me see"), call("t1")], "max_tokens"),
            Step::Ended(CUT_SHORT)
        ));
        stage.claude.hear("Go on");
        stage.think(&[text("900")], "end_turn");
        let messages = stage.sent()["messages"].clone();
        assert_eq!(messages[1]["content"], json!([text("Let me see")]));
    }

    #[test]
    fn a_refused_key_is_told_apart_from_other_problems() {
        for (status, kind, expected) in [
            (401, "authentication_error", Obstacle::WrongKey(PLACE.to_owned())),
            (400, "invalid_request_error", Obstacle::Problem("Your credit balance is too low".to_owned())),
        ] {
            let server = MockHttpClient::new();
            let error = json!({ "type": kind, "message": "Your credit balance is too low" });
            server.push_json(status, json!({ "type": "error", "error": error }).to_string());
            let refused = run(Claude::connect(client_of(&server), None)).err();
            assert_eq!(refused, Some(expected));
        }
    }
}
