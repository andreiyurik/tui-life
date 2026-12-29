mod arguments;
mod devices;
mod mcp;
mod output;
mod remind;
mod report;
mod service;

use arguments::{Command, Staying, USAGE};
use jiff::civil::Date;
use jiff::{Timestamp, Zoned};
use life_agent::outside::{self, ANSWER_IN_LIFE, all_that_waits, became, told_that_it_waits};
use life_agent::preferences::Preferences;
use life_core::action::{as_meant, one_star_a_day};
use life_core::caller::Caller;
use life_core::capture;
use life_core::context::{Asked, Context};
use life_core::exchange;
use life_core::guide;
use life_core::ledger::hledger_journal;
use life_core::lifetime;
use life_core::location::{Location, state_folder};
use life_core::money::Book;
use life_core::need::counted;
use life_core::remind::notify_desktop;
use life_core::store::SetAside;
use life_core::waiting::{ON_THE_COMMAND_LINE, Question, Waiting};
use life_core::{Author, Change, Snapshot, Store, schema, short};
use output::{complain, say, say_as_it_is_laid_out, say_json, say_json_line};
use std::error::Error;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{self, ExitCode};

enum Saved {
    Now(Vec<String>),
    Waits(String),
}

fn topic_of(changes: &[Change]) -> Option<&'static str> {
    changes.iter().find_map(|change| guide::topic_of_kind(change.kind()))
}

fn with_topic(problem: &str, author: Author, topic: Option<&str>) -> String {
    match topic.filter(|_| author == Author::Llm) {
        Some(topic) => format!("{problem}\nHow to do it right: {}", Caller::Command.guide(topic)),
        None => problem.to_owned(),
    }
}

fn save(store: &mut Store, author: Author, changes: Vec<Change>, day: Date) -> Result<Saved, Box<dyn Error>> {
    if author == Author::Llm {
        let topic = topic_of(&changes);
        store.validate(&changes).map_err(|error| with_topic(&error.to_string(), author, topic))?;
        let asks_always = Preferences::load(&state_folder()).asks_always;
        let now = Timestamp::now();
        let waits = outside::waits_instead(store, &changes, ON_THE_COMMAND_LINE, asks_always, now)?;
        if let Some(question) = waits {
            return Ok(Saved::Waits(told_that_it_waits(&question, Caller::Command)));
        }
    }
    let asked = changes.len();
    let changes = one_star_a_day(store, changes, day);
    let taken_stars = changes.len() - asked;
    Ok(Saved::Now(store.commit(author, changes)?.split_off(taken_stars)))
}

fn open_interface(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let program = std::env::current_exe()?.with_file_name("life-tui");
    let error = process::Command::new(&program).args(arguments).exec();
    Err(format!("could not start {}: {error}", program.display()).into())
}

const MOST_FOUND: usize = 30;
const HOW_TO_REPAIR: &str = "
Life cannot read a damaged line, so the change in it is missing. All other changes are safe.
To stop the warning: life check --repair
It moves damaged lines into a file beside the data. Nothing is deleted.";
const HOW_TO_READ_ALL: &str = "
A newer Life wrote something this one does not know. It is safe where it is, and --repair leaves it there.
Update Life on this computer to see it.";

fn changes_from(text: &str) -> Result<Vec<Change>, String> {
    let lines = text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty());
    lines
        .map(|(index, line)| {
            serde_json::from_str(line)
                .map_err(|error| error.to_string())
                .and_then(Change::from_json)
                .map_err(|error| format!("line {}: {error}", index + 1))
        })
        .collect()
}

fn run(command: Command, author: Author, wants_json: bool) -> Result<ExitCode, Box<dyn Error>> {
    match command {
        Command::Interface(arguments) => {
            open_interface(&arguments)?;
            return Ok(ExitCode::SUCCESS);
        }
        Command::Schema => {
            say_json(&schema::as_json());
            return Ok(ExitCode::SUCCESS);
        }
        Command::Guide(topic) => {
            say(match topic {
                Some(topic) => guide::topic(Caller::Command, &topic)?.to_owned(),
                None => guide::core(Caller::Command),
            });
            return Ok(ExitCode::SUCCESS);
        }
        Command::Mcp { setup } => {
            if setup {
                say(mcp::setup()?);
            } else {
                mcp::stay()?;
            }
            return Ok(ExitCode::SUCCESS);
        }
        Command::Help => {
            say(USAGE);
            return Ok(ExitCode::SUCCESS);
        }
        Command::Remind(Staying::Service) => {
            say_as_it_is_laid_out(service::unit(
                "Reminders from Life",
                "remind",
                "graphical-session.target",
            )?);
            return Ok(ExitCode::SUCCESS);
        }
        Command::Sync(Staying::Service) => {
            say_as_it_is_laid_out(service::unit("Life on several devices", "sync", "default.target")?);
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }
    let location = Location::from_environment()?;
    let command = match command {
        Command::Devices(asked) => {
            devices::run(asked, location, wants_json)?;
            return Ok(ExitCode::SUCCESS);
        }
        Command::Sync(staying) => {
            devices::sync(&staying, location)?;
            return Ok(ExitCode::SUCCESS);
        }
        command => command,
    };
    let mut store = Store::open(location.root, &location.device)?;
    let day = Zoned::now().date();
    match command {
        Command::Add(lines) => {
            let known = Snapshot::of(&store, day, day).known;
            let capture::ReadLines { captures, refused, hints } =
                capture::parse_lines(lines.iter().map(String::as_str), day, known);
            if captures.is_empty() {
                return Err(with_topic(&refused.join("\n"), author, Some("lines")).into());
            }
            let added: Vec<(String, usize)> =
                captures.iter().map(|capture| (capture.told(day), capture.changes.len())).collect();
            let changes = captures.into_iter().flat_map(|capture| capture.changes).collect();
            match save(&mut store, author, changes, day)? {
                Saved::Waits(told) => say(told),
                Saved::Now(references) => {
                    let mut references = references.into_iter();
                    for (summary, count) in added {
                        let reference = references.by_ref().take(count).last().unwrap_or_default();
                        say(format!("added {summary} ({reference})"));
                    }
                }
            }
            hints.iter().for_each(say);
            if !refused.is_empty() {
                complain(refused.join("\n"));
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Today => {
            let snapshot = Snapshot::of(&store, day, day);
            if wants_json {
                say_json(&exchange::today(&snapshot));
            } else {
                say_as_it_is_laid_out(report::markdown(&snapshot));
            }
        }
        Command::Context(words) => {
            let asked = Asked::read(words.iter().map(String::as_str))?;
            let snapshot = Snapshot::of(&store, day, day);
            let context = {
                let now = Zoned::now();
                let waiting = Waiting::beside(&store).open(now.timestamp());
                let waiting: Vec<String> = waiting.iter().map(Question::in_short).collect();
                Context::of(&snapshot, now.datetime(), &waiting, asked, Caller::Command)
            };
            if wants_json {
                say_json(&serde_json::to_value(&context)?);
            } else {
                say_as_it_is_laid_out(context.markdown());
            }
        }
        Command::Status => {
            let snapshot = Snapshot::of(&store, day, day);
            if wants_json {
                say_json(&lifetime::status(&store, &snapshot, day));
            } else {
                say(report::lifetime(&store, day));
            }
        }
        Command::Show { area, which } => {
            let snapshot = Snapshot::of(&store, day, day);
            if wants_json {
                say_json(&exchange::show(&snapshot, &area, which.as_deref())?);
            } else {
                say_as_it_is_laid_out(short::told(&snapshot, &area, which.as_deref(), Caller::Command)?);
            }
        }
        Command::Find(words) => {
            let snapshot = Snapshot::of(&store, day, day);
            let most = if wants_json { usize::MAX } else { MOST_FOUND };
            let findings = exchange::find(&store, &snapshot, &words, most);
            if wants_json {
                say_json(&serde_json::to_value(&findings)?);
            } else {
                say(findings.told(day));
            }
        }
        Command::Due { notify: wants_notification } => {
            let needs = Snapshot::of(&store, day, day).needs;
            let waiting = Waiting::beside(&store).open(Timestamp::now());
            let waiting = waiting.iter().map(|question| format!("{}. {ANSWER_IN_LIFE}", question.in_short()));
            let needs = needs.into_iter().filter(|need| need.deserves_notification()).map(|need| need.text);
            let lines: Vec<String> = waiting.chain(needs).collect();
            for line in &lines {
                say(line);
            }
            if wants_notification && !lines.is_empty() {
                notify_desktop("Life", &lines.join("\n"))?;
            }
        }
        Command::Remind(Staying::Once) => remind::once(&store)?,
        Command::Remind(_) => remind::stay(&mut store),
        Command::Apply => {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text)?;
            let changes = as_meant(&store, changes_from(&text)?, day);
            match save(&mut store, author, changes, day)? {
                Saved::Waits(told) => say(told),
                Saved::Now(references) => say(format!("saved {} changes", references.len())),
            }
        }
        Command::Ledger => say_as_it_is_laid_out(hledger_journal(&Book::of(&store))),
        Command::List(kind) => {
            if schema::kind(&kind).is_none() {
                return Err(format!("unknown kind \"{kind}\": use one of {}", schema::kind_names()).into());
            }
            for record in store.records(&kind) {
                say_json_line(&exchange::record(record));
            }
        }
        Command::Set { kind, reference, mut fields } => {
            schema::coerce(&kind, &mut fields);
            let change = Change::Set { kind, reference, fields };
            let changes = as_meant(&store, vec![change], day);
            match save(&mut store, author, changes, day)? {
                Saved::Waits(told) => say(told),
                Saved::Now(references) => {
                    references.iter().for_each(|reference| say(format!("saved {reference}")));
                }
            }
        }
        Command::Drop { kind, reference } => {
            match save(&mut store, author, vec![Change::drop(&kind, &reference)], day)? {
                Saved::Waits(told) => say(told),
                Saved::Now(_) => say(format!("dropped {reference}")),
            }
        }
        Command::Waiting(reference) => {
            let now = Timestamp::now();
            let all = all_that_waits(&store, reference.as_deref(), now)?;
            if wants_json {
                say_json(&serde_json::to_value(&all)?);
            } else if all.is_empty() {
                say("nothing waits");
            } else {
                all.iter().for_each(|question| say(became(question, now)));
                if all.iter().any(|question| question.is_open(now)) {
                    say(ANSWER_IN_LIFE);
                }
            }
        }
        Command::Redo if author == Author::Llm => return Err("Only the person can redo.".into()),
        Command::Undo | Command::Redo => {
            let is_undo = matches!(command, Command::Undo);
            let reverted = match (is_undo, author) {
                (true, Author::Llm) => outside::undo_own(&mut store, None, false, |_| false)?,
                (true, Author::Me) => store.undo(author)?,
                (false, _) => store.redo(author)?,
            };
            let verb = if is_undo { "undo" } else { "redo" };
            match reverted {
                Some(reverted) => say(format!("{verb}: {} ({})", reverted.text, reverted.kind)),
                None => say(format!("nothing to {verb}")),
            }
        }
        Command::Check { repair } => {
            if !store.root().is_dir() {
                let folder = store.root().display();
                return Err(
                    format!("there is no Life folder at {folder}. If it was moved, put it back").into()
                );
            }
            if repair {
                let moved = store.set_damaged_lines_aside()?;
                for SetAside { lines, place } in &moved {
                    say(format!("moved {} to {place}", counted(*lines as i64, "damaged line")));
                }
                if moved.is_empty() {
                    say("no damaged lines to move");
                }
            }
            for issue in store.issues() {
                say(format!("{}: {}", issue.place, issue.problem));
            }
            say(format!(
                "{} events, {}, in {}",
                store.event_count(),
                counted(store.issues().len() as i64, "problem"),
                store.root().display()
            ));
            if store.damaged_lines() > 0 {
                say(HOW_TO_REPAIR);
            }
            if store.lines_of_a_newer_life() > 0 {
                say(HOW_TO_READ_ALL);
            }
            if !store.issues().is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Interface(_)
        | Command::Schema
        | Command::Guide(_)
        | Command::Mcp { .. }
        | Command::Help
        | Command::Devices(_)
        | Command::Sync(_) => {}
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let parsed = match arguments::parse(std::env::args().skip(1).collect()) {
        Ok(parsed) => parsed,
        Err(problem) => {
            eprintln!("{USAGE}\n");
            complain(problem);
            return ExitCode::from(2);
        }
    };
    match run(parsed.command, parsed.author, parsed.wants_json) {
        Ok(code) => code,
        Err(error) => {
            complain(error);
            ExitCode::FAILURE
        }
    }
}
