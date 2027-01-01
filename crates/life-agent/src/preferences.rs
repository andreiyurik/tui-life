use crate::agent::Agent;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::Path;

const FILE: &str = "assistant.json";
pub const USUAL_API: &str = "https://api.openai.com/v1";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    agent: String,
    models: BTreeMap<String, String>,
    addresses: BTreeMap<String, String>,
    pub asks_always: bool,
}

impl Preferences {
    pub fn load(folder: &Path) -> Self {
        let text = fs::read_to_string(folder.join(FILE)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn save(&self, folder: &Path) -> io::Result<()> {
        fs::create_dir_all(folder)?;
        fs::write(folder.join(FILE), serde_json::to_string_pretty(self)?)
    }

    pub fn agent(&self) -> Agent {
        Agent::named(&self.agent).unwrap_or_default()
    }

    pub fn model(&self, agent: Agent) -> Option<&str> {
        self.models.get(agent.id()).map(String::as_str)
    }

    pub fn is_chosen(&self) -> bool {
        Agent::named(&self.agent).is_some()
    }

    pub fn address(&self, agent: Agent) -> Option<&str> {
        self.addresses.get(agent.id()).map(String::as_str).or((agent == Agent::Api).then_some(USUAL_API))
    }

    pub(crate) fn is_set_up(&self, agent: Agent) -> bool {
        self.addresses.contains_key(agent.id()) || Agent::named(&self.agent) == Some(agent)
    }

    pub fn prefer_address(&mut self, agent: Agent, address: &str) {
        if self.address(agent) != Some(address) {
            self.models.remove(agent.id());
        }
        self.addresses.insert(agent.id().to_owned(), address.to_owned());
    }

    pub fn prefer_agent(&mut self, agent: Agent) {
        agent.id().clone_into(&mut self.agent);
    }

    pub fn prefer_model(&mut self, agent: Agent, model: &str) {
        self.models.insert(agent.id().to_owned(), model.to_owned());
    }
}
