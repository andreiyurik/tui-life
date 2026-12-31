use life_agent::on_this_computer::OnThisComputer;
use life_agent::server::serve;
use life_tools::tools::Tools;
use serde_json::{Map, Value, json};
use std::env;
use std::io::{self, IsTerminal};

const FOR_APPS: &str = "This is for apps. See: life mcp --setup";
const CARRIED_ALONG: [&str; 2] = ["LIFE_DIR", "LIFE_DEVICE"];

pub fn stay() -> io::Result<()> {
    if io::stdin().is_terminal() {
        eprintln!("{FOR_APPS}");
    }
    serve(io::stdin().lock(), io::stdout(), Tools::for_apps())
}

fn quoted(word: &str) -> String {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "/-_.=:~".contains(letter);
    if !word.is_empty() && word.chars().all(is_plain) {
        word.to_owned()
    } else {
        format!("'{}'", word.replace('\'', "'\\''"))
    }
}

pub fn setup() -> io::Result<String> {
    let program = env::current_exe()?.display().to_string();
    let environment: Vec<(&str, String)> =
        CARRIED_ALONG.into_iter().filter_map(|name| Some((name, env::var(name).ok()?))).collect();
    let for_claude: String = environment
        .iter()
        .map(|(name, value)| format!(" --env {}", quoted(&format!("{name}={value}"))))
        .collect();
    let variables: Map<String, Value> =
        environment.iter().map(|(name, value)| ((*name).to_owned(), json!(value))).collect();
    let mut desktop = json!({ "command": program, "args": ["mcp"] });
    let mut opencode = json!({ "type": "local", "command": [program, "mcp"] });
    if !variables.is_empty() {
        desktop["env"] = json!(variables);
        opencode["environment"] = json!(variables);
    }
    let desktop = json!({ "mcpServers": { "life": desktop } });
    let opencode = json!({ "mcp": { "servers": { "life": opencode } } });
    let program = quoted(&program);
    Ok(format!(
        "\
Nothing is changed by this command. Copy what your app needs.

Claude Code, for all folders:
claude mcp add --scope user life{for_claude} -- {program} mcp

Claude Desktop: Settings, Developer, Edit Config. Then quit it fully and start it again.
{desktop:#}

OpenCode, in opencode.json:
{opencode:#}

Any other app: command {program}, argument mcp, transport stdio.

What the app reads goes to the company behind its model, also money and health when you ask about them.
Money, goals, deletions and other big changes wait for you in Life: press ga there."
    ))
}
