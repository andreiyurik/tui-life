use crate::agent::Agent;
use crate::preferences::Preferences;
use crate::provider::address::Address;
use crate::provider::{CLAUDE_PLACE, place_of_claude};
use crate::session::Models;
use std::fmt;

const END_OF_A_CLOUD_NAME: &str = "cloud";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Destination {
    Goes(String),
    OllamasCloud,
    StaysHere,
    StaysUnlessCloud,
}

impl fmt::Display for Destination {
    fn fmt(&self, told: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Goes(place) => write!(told, "goes to {place}"),
            Self::OllamasCloud => told.write_str("goes to Ollama's cloud"),
            Self::StaysHere => told.write_str("stays on this computer"),
            Self::StaysUnlessCloud => told.write_str("stays here, unless a cloud model"),
        }
    }
}

impl Destination {
    pub fn of(agent: Agent, models: Option<&Models>, preferences: &Preferences) -> Self {
        let goes = |place: &str| Self::Goes(place.to_owned());
        match agent {
            Agent::Claude | Agent::ClaudeApi => {
                goes(other_place_of_claude(agent, models).as_deref().unwrap_or("Anthropic"))
            }
            Agent::OpenCode => {
                let provider = models.and_then(|models| models.current.split_once('/'));
                goes(provider.map_or("the service chosen in it", |(name, _)| name))
            }
            Agent::Api | Agent::Local => Self::of_a_server(agent, models, preferences),
        }
    }

    pub fn told_on_the_phone(&self) -> String {
        match self {
            Self::StaysHere => "stays on your laptop".to_owned(),
            Self::StaysUnlessCloud => "stays on your laptop, unless a cloud model".to_owned(),
            Self::Goes(_) | Self::OllamasCloud => self.to_string(),
        }
    }

    pub fn is_agreed_by(&self, told: &str, planned: &Self) -> bool {
        *self == Self::StaysHere
            || told == self.told_on_the_phone()
            || (told == planned.told_on_the_phone() && *self != Self::OllamasCloud)
    }

    pub fn is_told_roughly(&self, agent: Agent) -> bool {
        agent == Agent::OpenCode || *self == Self::StaysUnlessCloud
    }

    pub fn may_cost(&self, agent: Agent) -> bool {
        agent != Agent::Local || *self == Self::OllamasCloud
    }

    fn of_a_server(agent: Agent, models: Option<&Models>, preferences: &Preferences) -> Self {
        let typed = preferences.address(agent).filter(|typed| !typed.trim().is_empty());
        let is_found_by_itself = agent == Agent::Local && typed.is_none();
        let address = models.and_then(|models| models.place.as_deref()).or(typed).and_then(Address::read);
        let is_here = address.as_ref().map_or(is_found_by_itself, Address::is_on_this_computer);
        let current = models.map(|models| models.current.as_str()).filter(|current| !current.is_empty());
        let known = models.and_then(|models| models.choices.iter().find(|model| Some(&*model.id) == current));
        let is_cloud = known.and_then(|model| model.is_in_the_cloud).or_else(|| {
            let name = current.or_else(|| preferences.model(agent))?;
            ((is_here || agent == Agent::Local) && is_named_as_cloud(name)).then_some(true)
        });
        match (is_cloud, is_here, address) {
            (Some(true), ..) => Self::OllamasCloud,
            (Some(false), true, _) => Self::StaysHere,
            (None, true, _) => Self::StaysUnlessCloud,
            (_, false, Some(address)) if preferences.is_set_up(agent) => Self::Goes(address.place()),
            (_, false, _) => Self::Goes("its service".to_owned()),
        }
    }
}

pub(crate) fn other_place_of_claude(agent: Agent, models: Option<&Models>) -> Option<String> {
    let known = models.filter(|_| agent == Agent::ClaudeApi).and_then(|models| models.place.clone());
    let place = known.unwrap_or_else(place_of_claude);
    (place != CLAUDE_PLACE).then_some(place)
}

pub(crate) fn is_named_as_cloud(model: &str) -> bool {
    model.to_lowercase().ends_with(END_OF_A_CLOUD_NAME)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Model;

    fn running(place: &str, is_in_the_cloud: Option<bool>) -> Models {
        let model =
            Model { id: "one".to_owned(), name: "One".to_owned(), note: String::new(), is_in_the_cloud };
        Models {
            setting: "model".to_owned(),
            current: "one".to_owned(),
            choices: vec![model],
            place: Some(place.to_owned()),
        }
    }

    fn told(agent: Agent, address: &str, model: &str, models: Option<&Models>) -> String {
        let mut preferences = Preferences::default();
        if !address.is_empty() {
            preferences.prefer_address(agent, address);
        }
        if !model.is_empty() {
            preferences.prefer_model(agent, model);
        }
        Destination::of(agent, models, &preferences).to_string()
    }

    #[test]
    fn words_are_said_to_stay_here_only_when_it_is_known() {
        const HERE: &str = "stays on this computer";
        const UNLESS: &str = "stays here, unless a cloud model";
        const CLOUD: &str = "goes to Ollama's cloud";
        const USUAL: &str = "127.0.0.1:11434";
        for (agent, address, model, models, wanted) in [
            (Agent::Local, "", "", None, UNLESS),
            (Agent::Local, "", "llama:8b", None, UNLESS),
            (Agent::Local, "localhost:11434", "llama:8b", None, UNLESS),
            (Agent::Local, "", "big:cloud", None, CLOUD),
            (Agent::Local, "", "big:120b-Cloud", None, CLOUD),
            (Agent::Local, "", "", Some(running(USUAL, Some(false))), HERE),
            (Agent::Local, "", "", Some(running(USUAL, Some(true))), CLOUD),
            (Agent::Local, "", "", Some(running(USUAL, None)), UNLESS),
            (Agent::Local, "", "old:cloud", Some(running(USUAL, Some(false))), HERE),
            (Agent::Local, "192.168.1.5:11434", "llama:8b", None, "goes to 192.168.1.5:11434"),
            (Agent::Local, "nas", "", Some(running("nas", Some(false))), "goes to nas"),
            (Agent::Local, "nas", "", Some(running("nas", Some(true))), CLOUD),
            (Agent::Local, "two words", "", None, "goes to its service"),
            (Agent::Api, "", "", None, "goes to its service"),
            (Agent::Api, "https://openrouter.ai/api/v1", "x-cloud", None, "goes to openrouter.ai"),
            (Agent::Api, "localhost:8000/v1", "one", None, UNLESS),
            (Agent::Api, "localhost:8000/v1", "big:cloud", None, CLOUD),
            (Agent::Claude, "", "", None, "goes to Anthropic"),
            (Agent::ClaudeApi, "", "", None, "goes to Anthropic"),
            (Agent::OpenCode, "", "", None, "goes to the service chosen in it"),
        ] {
            let said = told(agent, address, model, models.as_ref());
            assert_eq!(said, wanted, "{} {address:?} {model:?} {models:?}", agent.name());
        }
    }

    #[test]
    fn the_usual_service_is_named_once_other_api_is_chosen() {
        let mut preferences = Preferences::default();
        preferences.prefer_agent(Agent::Api);
        let told = Destination::of(Agent::Api, None, &preferences).to_string();
        assert_eq!(told, "goes to api.openai.com");
    }
}
