use crate::destination::is_named_as_cloud;
use crate::keys::Secret;
use crate::provider::address::Address;
use life_core::text::shortened;
use reqwest::header::LOCATION;
use reqwest::redirect::Policy;
use reqwest::{Client, Response, StatusCode, Url};
use serde_json::{Value, json};
use std::time::Duration;

const TIME_TO_CONNECT: Duration = Duration::from_secs(5);
const TIME_TO_ANSWER: Duration = Duration::from_secs(20);
const TIME_NEARBY: Duration = Duration::from_secs(2);
pub const MOST_BYTES_HEARD: usize = 8 * 1024 * 1024;
const LETTERS_OF_AN_ADDRESS: usize = 120;
const REMOTE_MARKS: &[&str] = &["remote_host", "remote_model"];
const LLAMA_CPP: &str = "llamacpp";
const OPENROUTER: &str = "openrouter.ai";
const NOT_FOR_CHAT: &[&str] = &[
    "embed",
    "whisper",
    "tts",
    "dall-e",
    "image",
    "moderation",
    "audio",
    "realtime",
    "transcribe",
    "sora",
    "davinci",
    "babbage",
    "rerank",
    "turbo-instruct",
];
const USUAL_PLACES: &[(&str, &str)] = &[
    ("Ollama", "http://127.0.0.1:11434"),
    ("LM Studio", "http://127.0.0.1:1234"),
    ("llama.cpp", "http://127.0.0.1:8080"),
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Obstacle {
    NeedsKey,
    WrongKey(String),
    Closed(String),
    Problem(String),
}

impl Obstacle {
    pub fn text(&self) -> String {
        match self {
            Self::NeedsKey => "A key is needed.".to_owned(),
            Self::WrongKey(place) => format!("{place} did not accept the key from the settings."),
            Self::Closed(place) => format!("There is no answer from {place}."),
            Self::Problem(problem) => problem.clone(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dialect {
    OpenAi,
    LmStudio,
    Ollama,
}

impl Dialect {
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenAi => "A server",
            Self::LmStudio => "LM Studio",
            Self::Ollama => "Ollama",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Offer {
    pub id: String,
    pub name: String,
    pub note: String,
    pub context: Option<u64>,
    pub loaded_context: Option<u64>,
    pub is_in_the_cloud: Option<bool>,
}

#[derive(Clone, Debug)]
pub struct Found {
    pub dialect: Dialect,
    pub address: Address,
    pub key: Option<Secret>,
    pub offers: Vec<Offer>,
}

pub struct Looker {
    http: Client,
}

impl Looker {
    pub fn new(is_near: bool) -> Result<Self, Obstacle> {
        let mut builder = Client::builder().connect_timeout(TIME_TO_CONNECT).redirect(Policy::none());
        if is_near {
            builder = builder.no_proxy();
        }
        let http = builder.build().map_err(|error| Obstacle::Problem(error.to_string()))?;
        Ok(Self { http })
    }

    pub fn into_http(self) -> Client {
        self.http
    }

    pub async fn look_around(&self) -> Result<Found, Obstacle> {
        let mut obstacle = None;
        for (_, place) in USUAL_PLACES {
            let Some(address) = Address::read(place) else { continue };
            match self.look_at_own(&address, None).await {
                Ok(found) => return Ok(found),
                Err(Obstacle::Closed(_)) => {}
                Err(other) => obstacle = obstacle.or(Some(other)),
            }
        }
        let names: Vec<&str> = USUAL_PLACES.iter().map(|(name, _)| *name).collect();
        Err(obstacle.unwrap_or_else(|| {
            Obstacle::Problem(format!(
                "No model server is running on this computer. Start {} and try again.",
                names.join(", ").replace(", llama", " or llama")
            ))
        }))
    }

    pub async fn look_at_own(&self, address: &Address, key: Option<Secret>) -> Result<Found, Obstacle> {
        let root = address.root();
        if self.get(&root, "api/version", None).await.is_ok_and(|answer| answer["version"].is_string()) {
            return self.look_at_ollama(root).await;
        }
        let answer = self.get(&root, "api/v1/models", key.as_ref()).await;
        match answer {
            Ok(answer) if answer["models"].is_array() => lm_studio(root, key, &answer),
            Err(obstacle @ (Obstacle::Closed(_) | Obstacle::NeedsKey | Obstacle::WrongKey(_))) => {
                Err(obstacle)
            }
            _ => self.look_at_api(address, key).await,
        }
    }

    pub async fn look_at_api(&self, address: &Address, key: Option<Secret>) -> Result<Found, Obstacle> {
        if address.place() == OPENROUTER {
            self.get(address, "key", key.as_ref()).await?;
        }
        let (address, answer) = match self.get(address, "models", key.as_ref()).await {
            Ok(answer) if answer["data"].is_array() => (address.clone(), answer),
            Err(obstacle) if !matches!(obstacle, Obstacle::Problem(_)) => return Err(obstacle),
            first => {
                let longer = Address::read(&format!("{}/v1", address.text()));
                let longer =
                    longer.ok_or_else(|| Obstacle::Problem("This address is not valid.".to_owned()))?;
                match self.get(&longer, "models", key.as_ref()).await {
                    Ok(answer) if answer["data"].is_array() => (longer, answer),
                    _ => {
                        return Err(first.err().unwrap_or_else(|| {
                            Obstacle::Problem(format!("{} does not list any models.", address.place()))
                        }));
                    }
                }
            }
        };
        let mut offers: Vec<Offer> =
            answer["data"].as_array().into_iter().flatten().filter_map(offer).collect();
        offers.sort_by_key(|offer| offer.name.to_lowercase());
        found(Dialect::OpenAi, address, key, offers)
    }

    async fn look_at_ollama(&self, address: Address) -> Result<Found, Obstacle> {
        let list = self.get(&address, "api/tags", None).await?;
        let mut offers = Vec::new();
        for model in list["models"].as_array().into_iter().flatten() {
            let Some(name) = model["name"].as_str() else { continue };
            let asked =
                self.http.post(format!("{}/api/show", address.text())).json(&json!({ "model": name }));
            let about = read(asked.timeout(TIME_TO_ANSWER).send().await, &address, None).await?;
            if !about["capabilities"].as_array().is_some_and(|able| able.iter().any(|one| one == "tools")) {
                continue;
            }
            let is_marked =
                REMOTE_MARKS.iter().any(|mark| model[*mark].as_str().is_some_and(|told| !told.is_empty()));
            let is_remote = is_marked || is_named_as_cloud(name);
            let size = model["size"].as_f64().map(|size| format!("{:.1} GB", size / 1e9));
            let context = about["model_info"].as_object().into_iter().flatten();
            offers.push(Offer {
                id: name.to_owned(),
                name: name.to_owned(),
                note: if is_remote { "runs in the cloud".to_owned() } else { size.unwrap_or_default() },
                context: context
                    .filter(|(name, _)| name.ends_with(".context_length"))
                    .find_map(|(_, value)| value.as_u64()),
                loaded_context: None,
                is_in_the_cloud: Some(is_remote),
            });
        }
        offers.sort_by_key(|offer| offer.is_in_the_cloud);
        if offers.is_empty() {
            return Err(Obstacle::Problem(
                "Ollama has no model that can use tools. Choose one at ollama.com/search?c=tools and get it with ollama pull."
                    .to_owned(),
            ));
        }
        found(Dialect::Ollama, address, None, offers)
    }

    async fn get(&self, address: &Address, path: &str, key: Option<&Secret>) -> Result<Value, Obstacle> {
        if key.is_some() && !address.may_carry_a_key() {
            return Err(Obstacle::Problem(format!(
                "{} uses http, so others could read your key on the way. Use an https address.",
                address.place()
            )));
        }
        let limit = if address.is_on_this_computer() { TIME_NEARBY } else { TIME_TO_ANSWER };
        let mut request = self.http.get(format!("{}/{path}", address.text())).timeout(limit);
        if let Some(key) = key {
            request = request.bearer_auth(key.reveal());
        }
        read(request.send().await, address, key).await
    }
}

pub async fn read(
    answer: reqwest::Result<Response>,
    address: &Address,
    key: Option<&Secret>,
) -> Result<Value, Obstacle> {
    let answer = refused(answer, address, key).await?;
    json_in(answer)
        .await
        .ok_or_else(|| Obstacle::Problem(format!("{} answered in an unknown way.", address.place())))
}

async fn json_in(mut answer: Response) -> Option<Value> {
    let mut body = Vec::new();
    while let Some(chunk) = answer.chunk().await.ok()? {
        if body.len() + chunk.len() > MOST_BYTES_HEARD {
            return None;
        }
        body.extend_from_slice(&chunk);
    }
    serde_json::from_slice(&body).ok()
}

pub fn told_of_another_address(place: &str, base: &str, asked: &Url, location: &str) -> Option<String> {
    let mut other = asked.join(location).ok()?;
    other.set_query(None);
    other.set_fragment(None);
    let _ = other.set_username("").and_then(|()| other.set_password(None));
    let path = asked.as_str().strip_prefix(base).unwrap_or_default();
    let other = other.as_str();
    let other = shortened(other.strip_suffix(path).unwrap_or(other), LETTERS_OF_AN_ADDRESS);
    Some(format!(
        "{place} answered with another address: {other}. Life did not follow it and sent nothing there."
    ))
}

pub async fn refused(
    answer: reqwest::Result<Response>,
    address: &Address,
    key: Option<&Secret>,
) -> Result<Response, Obstacle> {
    let answer = answer.map_err(|error| {
        if error.is_connect() || error.is_timeout() {
            Obstacle::Closed(address.place())
        } else {
            Obstacle::Problem(error.without_url().to_string())
        }
    })?;
    let status = answer.status();
    if status.is_success() {
        return Ok(answer);
    }
    if status == StatusCode::UNAUTHORIZED {
        return Err(key.map_or(Obstacle::NeedsKey, |_| Obstacle::WrongKey(address.place())));
    }
    let location = answer.headers().get(LOCATION).and_then(|location| location.to_str().ok());
    let another = location.filter(|_| status.is_redirection()).and_then(|location| {
        told_of_another_address(&address.place(), address.text(), answer.url(), location)
    });
    if let Some(told) = another {
        return Err(Obstacle::Problem(told));
    }
    let told = json_in(answer).await.unwrap_or_default();
    let words = told["error"]["message"].as_str().or(told["error"].as_str()).or(told["message"].as_str());
    Err(Obstacle::Problem(match (words, status) {
        (_, StatusCode::TOO_MANY_REQUESTS) if words.is_none() => {
            "Too many requests right now. Wait a minute and try again.".to_owned()
        }
        (Some(words), _) => words.to_owned(),
        (None, status) => format!("{} answered {status}.", address.place()),
    }))
}

fn found(
    dialect: Dialect,
    address: Address,
    key: Option<Secret>,
    offers: Vec<Offer>,
) -> Result<Found, Obstacle> {
    if offers.is_empty() {
        return Err(Obstacle::Problem(format!("{} has no chat model yet.", address.place())));
    }
    Ok(Found { dialect, address, key, offers })
}

fn offer(model: &Value) -> Option<Offer> {
    let id = model["id"].as_str()?;
    let lower = id.to_lowercase();
    let lacks_tools = model["supported_parameters"]
        .as_array()
        .is_some_and(|supported| !supported.iter().any(|parameter| parameter == "tools"));
    if lacks_tools || NOT_FOR_CHAT.iter().any(|part| lower.contains(part)) {
        return None;
    }
    Some(Offer {
        id: id.to_owned(),
        name: model["name"].as_str().unwrap_or(id).to_owned(),
        context: model["context_length"].as_u64(),
        is_in_the_cloud: (model["owned_by"] == LLAMA_CPP).then_some(false),
        ..Offer::default()
    })
}

fn lm_studio(address: Address, key: Option<Secret>, answer: &Value) -> Result<Found, Obstacle> {
    let models = answer["models"].as_array().into_iter().flatten();
    let mut offers: Vec<(bool, Offer)> = models
        .filter(|model| model["type"] == "llm")
        .filter_map(|model| {
            let id = model["key"].as_str()?;
            let knows_tools = model["capabilities"]["trained_for_tool_use"] == true;
            let size = model["size_bytes"].as_f64().map(|size| format!("{:.1} GB", size / 1e9));
            let note =
                if knows_tools { size.unwrap_or_default() } else { "may not use tools well".to_owned() };
            let instance = &model["loaded_instances"][0];
            Some((
                knows_tools,
                Offer {
                    id: id.to_owned(),
                    name: model["display_name"].as_str().unwrap_or(id).to_owned(),
                    note,
                    context: model["max_context_length"].as_u64(),
                    loaded_context: instance["config"]["context_length"].as_u64(),
                    is_in_the_cloud: Some(false),
                },
            ))
        })
        .collect();
    offers.sort_by_key(|(knows_tools, offer)| (!knows_tools, offer.loaded_context.is_none()));
    if offers.is_empty() {
        return Err(Obstacle::Problem(
            "LM Studio is running but has no chat model. Download one that supports tool use in LM Studio."
                .to_owned(),
        ));
    }
    found(Dialect::LmStudio, address, key, offers.into_iter().map(|(_, offer)| offer).collect())
}
