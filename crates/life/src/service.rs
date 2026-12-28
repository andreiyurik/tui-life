use std::env;
use std::error::Error;

const PASSED_ON: &[&str] = &["LIFE_DIR", "LIFE_DEVICE", "XDG_STATE_HOME"];

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%"))
}

pub fn unit(description: &str, word: &str, target: &str) -> Result<String, Box<dyn Error>> {
    let program = env::current_exe()?.display().to_string().replace('$', "$$");
    let variables = PASSED_ON.iter().filter_map(|name| Some((name, env::var(name).ok()?)));
    let variables: String = variables
        .map(|(name, value)| format!("Environment={}\n", quoted(&format!("{name}={value}"))))
        .collect();
    let bound =
        if target == "default.target" { String::new() } else { format!("PartOf={target}\nAfter={target}\n") };
    Ok(format!(
        "[Unit]
Description={description}
{bound}
[Service]
ExecStart={} {word}
Restart=on-failure
RestartSec=30
{variables}
[Install]
WantedBy={target}
",
        quoted(&program)
    ))
}
