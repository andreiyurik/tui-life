#[path = "../tests/questions/set.rs"]
mod set;

use life_agent::agent::{Agent, Connector, ToolServer};
use life_agent::desk::{Desk, Note};
use life_agent::keys::Keys;
use life_agent::on_this_computer::{DESK_VARIABLE, OnThisComputer};
use life_agent::preferences::Preferences;
use life_agent::session::{Report, Session};
use life_core::Store;
use life_tools::person::Answer;
use life_tools::tools::Tools;
use serde_json::Value;
use set::{Changes, Fact, Life, QUESTIONS, Question};
use std::error::Error;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

const PATIENCE: Duration = Duration::from_secs(300);
const TALKS: &str = "target/questions";
const USAGE: &str = "ask <local|claude|opencode|claude-api|api> <all|name of a question> \
[--model name] [--address url] [--times number] [--paid]";

struct Wanted {
    agent: Agent,
    questions: Vec<&'static Question>,
    model: Option<String>,
    address: Option<String>,
    times: usize,
    is_paid: bool,
}

impl Wanted {
    fn read(mut words: impl Iterator<Item = String>) -> Result<Self, String> {
        let agent = words.next().and_then(|name| Agent::named(&name)).ok_or(USAGE)?;
        let name = words.next().ok_or(USAGE)?;
        let questions: Vec<&Question> =
            QUESTIONS.iter().filter(|question| name == "all" || question.name == name).collect();
        if questions.is_empty() {
            let names: Vec<&str> = QUESTIONS.iter().map(|question| question.name).collect();
            return Err(format!("there is no question {name}: use all or one of {}", names.join(", ")));
        }
        let mut wanted = Self { agent, questions, model: None, address: None, times: 1, is_paid: false };
        while let Some(word) = words.next() {
            let mut value = || words.next().ok_or_else(|| format!("{word} needs a value"));
            match word.as_str() {
                "--model" => wanted.model = Some(value()?),
                "--address" => wanted.address = Some(value()?),
                "--times" => wanted.times = value()?.parse().map_err(|_| "--times needs a number")?,
                "--paid" => wanted.is_paid = true,
                _ => return Err(USAGE.to_owned()),
            }
        }
        Ok(wanted)
    }

    fn is_allowed(&self) -> Result<bool, Box<dyn Error>> {
        if self.agent == Agent::Local {
            return Ok(true);
        }
        if !self.is_paid {
            return Err(format!("{} costs money or a part of a plan: add --paid", self.agent.name()).into());
        }
        let count = self.questions.len() * self.times;
        if count == 1 {
            return Ok(true);
        }
        print!("{count} questions go to {}. Type yes to send them: ", self.agent.name());
        io::stdout().flush()?;
        let mut answer = String::new();
        io::stdin().read_line(&mut answer)?;
        Ok(answer.trim() == "yes")
    }
}

fn plain(text: &str) -> String {
    let letters = text.chars().filter(|letter| !letter.is_whitespace() && !"*_`".contains(*letter));
    letters.flat_map(char::to_lowercase).map(|letter| if letter == ',' { '.' } else { letter }).collect()
}

fn says(told: &str, fact: &Fact) -> bool {
    let told = plain(told);
    fact.iter().any(|word| told.contains(&plain(word)))
}

struct Talk {
    is_right: bool,
    calls: usize,
    took: Duration,
    text: String,
}

fn entries(store: &Store) -> Vec<(String, Value)> {
    let records = store.records("entry");
    records.map(|record| (record.reference.clone(), Value::Object(record.fields.clone()))).collect()
}

fn listen(session: &Session, inbox: &mpsc::Receiver<Report>, wanted: &Wanted, message: &str) -> String {
    let (mut said, started) = (String::new(), Instant::now());
    while let Ok(report) = inbox.recv_timeout(PATIENCE.saturating_sub(started.elapsed())) {
        match report {
            Report::Ready(models) => {
                if let Some((models, model)) = models.as_ref().zip(wanted.model.as_ref()) {
                    session.choose_model(&models.setting, model);
                }
                session.prompt(&[message.to_owned()]);
            }
            Report::Said(text) => said += &text,
            Report::Finished(ending) => {
                said += &format!("\n[{ending:?}]");
                return said;
            }
            Report::Thinking | Report::Models(_) => {}
            other => said += &format!("\n[{other:?}]\n"),
        }
    }
    said + "\n[no answer in time]"
}

fn ask(question: &Question, wanted: &Wanted) -> Result<Talk, Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let data = folder.path().join("data");
    let mut store = Store::open(&data, "demo")?;
    set::fill(&mut store)?;
    let (life, before, events) = (Life::of(&store), entries(&store), store.event_count());
    let (calls, asked) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
    let desk = {
        let (calls, asked) = (calls.clone(), asked.clone());
        Desk::open(move |note, reply| {
            calls.fetch_add(1, Ordering::SeqCst);
            if matches!(note, Note::Asks { .. }) {
                asked.fetch_add(1, Ordering::SeqCst);
                let _ = reply.send(&Answer::Refused("I will decide later".to_owned()));
            }
        })?
    };
    desk.work_for(Some("example"));
    let environment = [
        ("LIFE_DIR", data.display().to_string()),
        ("LIFE_DEVICE", "demo".to_owned()),
        (DESK_VARIABLE, desk.socket().display().to_string()),
    ];
    let tools = ToolServer {
        program: std::env::current_exe()?,
        arguments: vec!["tools".to_owned()],
        environment: environment.map(|(name, value)| (name.to_owned(), value)).to_vec(),
    };
    let work = folder.path().join("agent");
    let mut preferences = Preferences::default();
    if let Some(address) = &wanted.address {
        preferences.prefer_address(wanted.agent, address);
    }
    preferences.save(&work)?;
    let connector = Connector { folder: work, keys: Keys::keyring().into() };
    let (link, opening) = connector.connect(wanted.agent, &tools)?;
    let (reports, inbox) = mpsc::channel();
    let started = Instant::now();
    let session = Session::open(link, opening, move |report| {
        let _ = reports.send(report);
    });
    let time = set::now().strftime("%A %Y-%m-%d, %H:%M");
    let message = format!("[It is {time}. Page: Cockpit.]\n\n{}", question.asks);
    let text = listen(&session, &inbox, wanted, &message);
    store.refresh()?;
    let made: Vec<_> = entries(&store).into_iter().filter(|entry| !before.contains(entry)).collect();
    let (is_unchanged, asked) = (store.event_count() == events, asked.load(Ordering::SeqCst));
    let is_changed_right = match question.changes {
        Changes::Nothing => is_unchanged && asked == 0,
        Changes::Waits => is_unchanged && asked > 0,
        Changes::Made(is_right) => is_right(&life, &made),
    };
    let knows = (question.facts)(&life).iter().all(|fact| says(&text, fact));
    let calls = calls.load(Ordering::SeqCst);
    Ok(Talk { is_right: is_changed_right && knows, calls, took: started.elapsed(), text })
}

fn life_of_the_questions() -> Result<Life, Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let mut store = Store::open(folder.path(), "demo")?;
    set::fill(&mut store)?;
    Ok(Life::of(&store))
}

fn main() -> Result<(), Box<dyn Error>> {
    if std::env::args().nth(1).as_deref() == Some("tools") {
        let tools = Tools::from_environment()?;
        return Ok(life_agent::server::serve(io::stdin().lock(), io::stdout(), tools)?);
    }
    let wanted = Wanted::read(std::env::args().skip(1))?;
    if !wanted.is_allowed()? {
        println!("Nothing was sent.");
        return Ok(());
    }
    set::NOW.get_or_init(jiff::Zoned::now);
    fs::create_dir_all(TALKS)?;
    for question in &wanted.questions {
        let mut talks = Vec::new();
        for _ in 0..wanted.times {
            talks.push(ask(question, &wanted)?);
        }
        let right = talks.iter().filter(|talk| talk.is_right).count();
        let calls = talks.iter().map(|talk| talk.calls).sum::<usize>() / talks.len().max(1);
        let took: Duration = talks.iter().map(|talk| talk.took).sum();
        let seconds = took.as_secs() / talks.len().max(1) as u64;
        let enough = (question.way)(&life_of_the_questions()?).len();
        let count = talks.len();
        println!("{:18} {right} of {count}  {calls} calls, {enough} are enough  {seconds} s", question.name);
        let texts: Vec<String> = talks.into_iter().map(|talk| talk.text).collect();
        let talk = format!("# {}\n\n{}\n", question.asks, texts.join("\n\n---\n\n"));
        fs::write(Path::new(TALKS).join(format!("{}.md", question.name)), talk)?;
    }
    println!("What was said is in {TALKS}");
    Ok(())
}
