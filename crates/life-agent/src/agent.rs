use crate::keys::Keys;
use crate::preferences::Preferences;
use crate::provider::address::Address;
use crate::provider::{self, Access, place_of};
use crate::session::{Link, Models, Process};
use life_core::guide;
use life_core::location::own_folder;
use serde_json::{Value, json};
use std::env;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

const CLAUDE_ADAPTER: &str = "claude-agent-acp";
const CLAUDE_PACKAGE: &str = "@agentclientprotocol/claude-agent-acp";
const STAYS_HERE: &str = "stays on this computer";
const VARIABLES_OF_AN_OUTER_AGENT: &[&str] = &["CLAUDECODE", "CLAUDE_CODE_ENTRYPOINT"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Agent {
    #[default]
    Claude,
    OpenCode,
    ClaudeApi,
    Api,
    Local,
}

#[derive(Clone)]
pub struct ToolServer {
    pub program: PathBuf,
    pub arguments: Vec<String>,
    pub environment: Vec<(String, String)>,
}

pub struct Connector {
    pub folder: PathBuf,
    pub keys: Arc<Keys>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    Ready(String),
    Missing(String),
}

impl Connector {
    pub fn standing(&self, agent: Agent) -> Standing {
        if !agent.is_own_program() {
            return provider::standing(&self.access(agent));
        }
        if agent.missing().is_some() {
            Standing::Missing("not installed".to_owned())
        } else {
            Standing::Ready("installed".to_owned())
        }
    }

    fn access(&self, agent: Agent) -> Access {
        let preferences = Preferences::load(&self.folder);
        Access {
            agent,
            address: preferences.address(agent).map(str::to_owned),
            model: preferences.model(agent).map(str::to_owned),
            keys: self.keys.clone(),
        }
    }

    pub fn connect(&self, agent: Agent, tools: &ToolServer) -> Result<(Link, Value), String> {
        if agent.is_own_program() {
            let folder = self.folder.join("agents").join(agent.id());
            return Ok((agent.start(&folder)?, agent.opening(&folder, tools)));
        }
        Ok((provider::open(self.access(agent), tools)?, json!({})))
    }
}

impl Agent {
    pub const ALL: [Self; 5] = [Self::Claude, Self::OpenCode, Self::ClaudeApi, Self::Api, Self::Local];

    pub fn id(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::OpenCode => "opencode",
            Self::ClaudeApi => "claude-api",
            Self::Api => "api",
            Self::Local => "local",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Claude => "Claude Code",
            Self::OpenCode => "OpenCode",
            Self::ClaudeApi => "Claude API",
            Self::Api => "Other API",
            Self::Local => "Local model",
        }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|agent| agent.id() == name.trim().to_lowercase())
    }

    pub fn hears_as(self, models: Option<&Models>) -> Option<String> {
        let model = || models.map(|models| models.current.as_str()).filter(|model| !model.is_empty());
        match self {
            Self::Claude | Self::ClaudeApi => Some(self.id().to_owned()),
            Self::OpenCode => Some(format!("{} {}", self.id(), model()?)),
            Self::Api | Self::Local => {
                Some(format!("{} {} {}", self.id(), models?.place.as_ref()?, model()?))
            }
        }
    }

    pub fn where_words_go(self, models: Option<&Models>, address: Option<&str>) -> String {
        let at_an_address = || {
            let place = models.and_then(|models| models.place.clone()).or_else(|| place_of(self, address))?;
            let is_here = Address::read(&place).is_some_and(|address| address.is_on_this_computer());
            Some(if is_here { STAYS_HERE.to_owned() } else { format!("goes to {place}") })
        };
        match self {
            Self::Claude | Self::ClaudeApi => "goes to Anthropic".to_owned(),
            Self::OpenCode => {
                let provider = models.and_then(|models| models.current.split_once('/'));
                provider.map_or_else(
                    || "goes to the service chosen in it".to_owned(),
                    |(name, _)| format!("goes to {name}"),
                )
            }
            Self::Api => at_an_address().unwrap_or_else(|| "goes to its service".to_owned()),
            Self::Local => at_an_address().unwrap_or_else(|| STAYS_HERE.to_owned()),
        }
    }

    pub fn is_own_program(self) -> bool {
        matches!(self, Self::Claude | Self::OpenCode)
    }

    pub fn how_to_log_in(self) -> &'static str {
        match self {
            Self::Claude => "Run claude in a terminal and type /login, then come back and try again.",
            Self::OpenCode => "Run opencode auth login in a terminal, then come back and try again.",
            Self::ClaudeApi | Self::Api | Self::Local => {
                "Add its key in the settings: press s, or type /settings here."
            }
        }
    }

    pub fn missing(self) -> Option<String> {
        match self {
            Self::Claude if program("claude").is_none() => {
                Some("Claude Code is not installed on this computer.".to_owned())
            }
            Self::Claude if claude_adapter().is_none() => Some(format!(
                "Claude needs a small adapter. Install it with: npm install --prefix {} {CLAUDE_PACKAGE}",
                claude_folder().display()
            )),
            Self::OpenCode if program("opencode").is_none() => {
                Some("OpenCode is not installed on this computer.".to_owned())
            }
            _ => None,
        }
    }

    fn start(self, folder: &Path) -> Result<Link, String> {
        if let Some(missing) = self.missing() {
            return Err(missing);
        }
        fs::create_dir_all(folder).map_err(|error| format!("{}: {error}", folder.display()))?;
        let mut command = if self == Self::OpenCode {
            let settings = folder.join("opencode.json");
            fs::write(&settings, opencode_settings().to_string())
                .map_err(|error| format!("{}: {error}", settings.display()))?;
            let mut command = Command::new(program("opencode").unwrap_or_default());
            command.arg("acp").env("OPENCODE_DISABLE_CLAUDE_CODE", "1");
            command
        } else {
            let mut command = Command::new(claude_adapter().unwrap_or_default());
            command.env("CLAUDE_CODE_EXECUTABLE", program("claude").unwrap_or_default());
            command
        };
        for variable in VARIABLES_OF_AN_OUTER_AGENT {
            command.env_remove(variable);
        }
        command.current_dir(folder).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let child = command.spawn().map_err(|error| format!("{} did not start: {error}", self.name()))?;
        Process::link(child).ok_or_else(|| format!("{} did not start", self.name()))
    }

    fn opening(self, folder: &Path, tools: &ToolServer) -> Value {
        let environment: Vec<Value> =
            tools.environment.iter().map(|(name, value)| json!({ "name": name, "value": value })).collect();
        let mut opening = json!({
            "cwd": folder,
            "mcpServers": [{
                "name": "life",
                "command": tools.program,
                "args": tools.arguments,
                "env": environment,
            }],
        });
        if self == Self::Claude {
            opening["_meta"] = json!({
                "systemPrompt": guide::app(),
                "claudeCode": {
                    "options": {
                        "tools": [],
                        "settingSources": [],
                        "strictMcpConfig": true,
                        "allowedTools": ["mcp__life"],
                    },
                },
            });
        }
        opening
    }
}

fn opencode_settings() -> Value {
    json!({
        "$schema": "https://opencode.ai/config.json",
        "default_agent": "life",
        "agents": {
            "life": {
                "mode": "primary",
                "description": "The assistant inside Life",
                "system": guide::app(),
                "permissions": [
                    { "action": "*", "resource": "*", "effect": "deny" },
                    { "action": "life_*", "resource": "*", "effect": "allow" },
                ],
            },
        },
    })
}

fn claude_folder() -> PathBuf {
    own_folder("XDG_DATA_HOME", ".local/share").join("agents/claude")
}

fn claude_adapter() -> Option<PathBuf> {
    let own = claude_folder().join("node_modules/.bin").join(CLAUDE_ADAPTER);
    if own.exists() { Some(own) } else { program(CLAUDE_ADAPTER) }
}

fn program(name: &str) -> Option<PathBuf> {
    let can_run = |path: &PathBuf| {
        fs::metadata(path).is_ok_and(|file| file.is_file() && file.permissions().mode() & 0o111 != 0)
    };
    env::split_paths(&env::var_os("PATH")?).map(|folder| folder.join(name)).find(can_run)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_talk_is_marked_with_where_its_words_really_go() {
        let models = |current: &str, place: Option<&str>| Models {
            current: current.to_owned(),
            place: place.map(str::to_owned),
            ..Models::default()
        };
        let near = models("llama", Some("localhost:11434"));
        let far = models("gpt", Some("api.openai.com"));
        for agent in [Agent::OpenCode, Agent::Api, Agent::Local] {
            assert!(agent.hears_as(Some(&near)).is_some());
            assert_ne!(agent.hears_as(Some(&near)), agent.hears_as(Some(&far)));
            assert_eq!(agent.hears_as(Some(&models("", Some("localhost")))), None);
            assert_eq!(agent.hears_as(None), None);
        }
        assert_eq!(Agent::Local.hears_as(Some(&models("llama", None))), None);
        assert_ne!(Agent::Claude.hears_as(None), Agent::ClaudeApi.hears_as(None));
    }
}
