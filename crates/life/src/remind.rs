use jiff::Zoned;
use life_core::Store;
use life_core::location::state_folder;
use life_core::remind::{Told, background_moment, nap, notify_desktop, tell_new};
use std::env;
use std::error::Error;
use std::thread;

const PASSED_ON: &[&str] = &["LIFE_DIR", "LIFE_DEVICE", "XDG_STATE_HOME"];

pub fn once(store: &Store) -> Result<(), String> {
    tell_new(store, &Told::in_folder(state_folder()), &Zoned::now(), notify_desktop)
}

pub fn stay(store: &mut Store) -> ! {
    let told = Told::in_folder(state_folder());
    let mut looked_at = None;
    let mut last_problem = None;
    loop {
        let now = background_moment(&Zoned::now());
        let minute = now.timestamp().as_second().div_euclid(60);
        let looked = store.refresh().map_err(|error| error.to_string()).and_then(|has_news| {
            if !has_news && looked_at == Some(minute) {
                return Ok(());
            }
            looked_at = Some(minute);
            tell_new(store, &told, &now, notify_desktop)
        });
        let problem = looked.err();
        if let Some(problem) = problem.as_ref().filter(|problem| Some(*problem) != last_problem.as_ref()) {
            eprintln!("life: {problem}");
        }
        last_problem = problem;
        thread::sleep(nap(&Zoned::now()));
    }
}

fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\"").replace('%', "%%"))
}

pub fn service() -> Result<String, Box<dyn Error>> {
    let program = env::current_exe()?.display().to_string().replace('$', "$$");
    let variables = PASSED_ON.iter().filter_map(|name| Some((name, env::var(name).ok()?)));
    let variables: String = variables
        .map(|(name, value)| format!("Environment={}\n", quoted(&format!("{name}={value}"))))
        .collect();
    Ok(format!(
        "[Unit]
Description=Reminders from Life
PartOf=graphical-session.target
After=graphical-session.target

[Service]
ExecStart={} remind
Restart=on-failure
RestartSec=30
{variables}
[Install]
WantedBy=graphical-session.target
",
        quoted(&program)
    ))
}
