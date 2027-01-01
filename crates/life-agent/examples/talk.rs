use life_agent::agent::{Agent, Connector, ToolServer};
use life_agent::desk::{Desk, Note};
use life_agent::keys::Keys;
use life_agent::on_this_computer::{DESK_VARIABLE, OnThisComputer};
use life_agent::preferences::Preferences;
use life_agent::session::{Report, Session};
use life_core::{Author, Store, demo};
use life_tools::person::Answer;
use life_tools::tools::Tools;
use std::error::Error;
use std::io;
use std::sync::mpsc;
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(100);

fn main() -> Result<(), Box<dyn Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    if words.first().is_some_and(|word| word == "tools") {
        let tools = Tools::from_environment()?;
        return Ok(life_agent::server::serve(io::stdin().lock(), io::stdout(), tools)?);
    }
    let (Some(agent), Some(message)) = (words.first().and_then(|name| Agent::named(name)), words.get(1))
    else {
        return Err(
            "talk <claude|opencode|claude-api|api|local> <message> [yes|no words] [model] [address]".into()
        );
    };
    let answer = words.get(2).cloned().unwrap_or_default();
    let folder = tempfile::tempdir()?;
    let mut store = Store::open(folder.path().join("data"), "demo")?;
    demo::fill(&mut store, jiff::Zoned::now().date())?;
    let desk = {
        let root = folder.path().join("data");
        Desk::open(move |note, reply| {
            println!("[life] {note:?}");
            if let Note::Asks { changes, .. } = note {
                let decision = if answer == "yes" {
                    let mut store = Store::open(&root, "demo").expect("the example data opens");
                    match store.commit(Author::Llm, changes) {
                        Ok(references) => Answer::Saved(references),
                        Err(error) => Answer::Failed(error.to_string()),
                    }
                } else {
                    Answer::Refused(answer.clone())
                };
                let _ = reply.send(&decision);
            }
        })?
    };
    desk.work_for(Some("example"));
    let tools = ToolServer {
        program: std::env::current_exe()?,
        arguments: vec!["tools".to_owned()],
        environment: vec![
            ("LIFE_DIR".to_owned(), folder.path().join("data").display().to_string()),
            ("LIFE_DEVICE".to_owned(), "demo".to_owned()),
            (DESK_VARIABLE.to_owned(), desk.socket().display().to_string()),
        ],
    };
    let work = folder.path().join("agent");
    let mut preferences = Preferences::default();
    if let Some(address) = words.get(4) {
        preferences.prefer_address(agent, address);
    }
    preferences.save(&work)?;
    let (link, opening) = Connector { folder: work, keys: Keys::keyring().into() }.connect(agent, &tools)?;
    let (reports, inbox) = mpsc::channel();
    let started = Instant::now();
    let session = Session::open(link, opening, move |report| {
        let _ = reports.send(report);
    });
    while started.elapsed() < PATIENCE {
        let Ok(report) = inbox.recv_timeout(PATIENCE.saturating_sub(started.elapsed())) else { break };
        match report {
            Report::Ready(models) => {
                let models = models.unwrap_or_default();
                println!(
                    "[ready {:.1?}] {} of {} models",
                    started.elapsed(),
                    models.current,
                    models.choices.len()
                );
                if let Some(model) = words.get(3) {
                    session.choose_model(&models.setting, model);
                }
                session.prompt(std::slice::from_ref(message));
            }
            Report::Said(text) => print!("{text}"),
            Report::Thinking => {}
            Report::Finished(ending) => {
                println!("\n[{ending:?} {:.1?}]", started.elapsed());
                break;
            }
            Report::Models(models) | Report::ModelChosen(Some(models)) => {
                println!("[model] {}", models.current)
            }
            other => println!("\n[{other:?}]"),
        }
    }
    Ok(())
}
