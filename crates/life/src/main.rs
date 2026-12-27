mod arguments;
mod remind;
mod report;

use arguments::{Command, Reminding, USAGE};
use jiff::Zoned;
use life_core::action::as_meant;
use life_core::capture;
use life_core::exchange::{self, HELP_GUIDE, LINES_GUIDE};
use life_core::filter::Filter;
use life_core::ledger::hledger_journal;
use life_core::location::Location;
use life_core::money::Book;
use life_core::remind::notify_desktop;
use life_core::{Author, Change, Snapshot, Store, schema};
use serde_json::Value;
use std::error::Error;
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{self, ExitCode};

fn open_interface(arguments: &[String]) -> Result<(), Box<dyn Error>> {
    let program = std::env::current_exe()?.with_file_name("life-tui");
    let error = process::Command::new(&program).args(arguments).exec();
    Err(format!("could not start {}: {error}", program.display()).into())
}

fn print_json(value: &Value) -> Result<(), Box<dyn Error>> {
    println!("{}", serde_json::to_string_pretty(value)?);
    Ok(())
}

const GUIDE: &str = include_str!("guide.md");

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
            print_json(&schema::as_json())?;
            return Ok(ExitCode::SUCCESS);
        }
        Command::Guide => {
            println!("{GUIDE}\n{LINES_GUIDE}\n{HELP_GUIDE}");
            return Ok(ExitCode::SUCCESS);
        }
        Command::Help => {
            println!("{USAGE}");
            return Ok(ExitCode::SUCCESS);
        }
        Command::Remind(Reminding::Service) => {
            print!("{}", remind::service()?);
            return Ok(ExitCode::SUCCESS);
        }
        _ => {}
    }
    let location = Location::from_environment()?;
    let mut store = Store::open(location.root, &location.device)?;
    let day = Zoned::now().date();
    match command {
        Command::Add(lines) => {
            let known = Snapshot::of(&store, day, day).known;
            let captures = lines
                .iter()
                .map(|line| capture::parse(line, day, &known).ok_or_else(|| format!("\"{line}\" is empty")))
                .collect::<Result<Vec<_>, _>>()?;
            let added: Vec<(String, usize)> = captures
                .iter()
                .map(|capture| {
                    (format!("{}: {}", capture.kind.name(), capture.summary), capture.changes.len())
                })
                .collect();
            let changes = captures.into_iter().flat_map(|capture| capture.changes).collect();
            let mut references = store.commit(author, changes)?.into_iter();
            for (summary, count) in added {
                let reference = references.by_ref().take(count).last().unwrap_or_default();
                println!("added {summary} ({reference})");
            }
        }
        Command::Today => {
            let snapshot = Snapshot::of(&store, day, day);
            if wants_json {
                print_json(&exchange::today(&snapshot))?;
            } else {
                print!("{}", report::markdown(&snapshot));
            }
        }
        Command::Show { area, which: Some(which) } => {
            let snapshot = Snapshot::of(&store, day, day);
            let shown = match area.as_str() {
                "calendar" => exchange::calendar(&snapshot, &which)
                    .ok_or_else(|| format!("unclear days \"{which}\": use {}", exchange::PERIODS))?,
                "focus" => exchange::focus(&snapshot, &which)
                    .ok_or_else(|| format!("unclear period \"{which}\": use {}", exchange::FOCUS_PERIODS))?,
                _ => exchange::tasks(&snapshot, &which)
                    .ok_or_else(|| format!("unknown list \"{which}\": use one of {}", Filter::NAMES))?,
            };
            print_json(&shown)?;
        }
        Command::Show { area, which: None } => {
            let shown = exchange::area(&Snapshot::of(&store, day, day), &area);
            print_json(&shown.ok_or_else(|| {
                format!("unknown area \"{area}\": use one of {}", exchange::AREAS.join(", "))
            })?)?;
        }
        Command::Due { notify: wants_notification } => {
            let needs = Snapshot::of(&store, day, day).needs;
            let lines: Vec<String> =
                needs.into_iter().filter(|need| need.deserves_notification()).map(|need| need.text).collect();
            for line in &lines {
                println!("{line}");
            }
            if wants_notification && !lines.is_empty() {
                notify_desktop("Life", &lines.join("\n"))?;
            }
        }
        Command::Remind(Reminding::Once) => remind::once(&store)?,
        Command::Remind(_) => remind::stay(&mut store),
        Command::Apply => {
            let mut text = String::new();
            io::stdin().read_to_string(&mut text)?;
            let count = store.commit(author, as_meant(&store, changes_from(&text)?, day))?.len();
            println!("saved {count} changes");
        }
        Command::Ledger => print!("{}", hledger_journal(&Book::of(&store))),
        Command::List(kind) => {
            if schema::kind(&kind).is_none() {
                return Err(format!("unknown kind \"{kind}\": use one of {}", schema::kind_names()).into());
            }
            for record in store.records(&kind) {
                println!("{}", exchange::record(record));
            }
        }
        Command::Set { kind, reference, mut fields } => {
            schema::coerce(&kind, &mut fields);
            let change = Change::Set { kind, reference, fields };
            for reference in store.commit(author, as_meant(&store, vec![change], day))? {
                println!("saved {reference}");
            }
        }
        Command::Drop { kind, reference } => {
            store.commit(author, vec![Change::drop(&kind, &reference)])?;
            println!("dropped {reference}");
        }
        Command::Undo | Command::Redo => {
            let is_undo = matches!(command, Command::Undo);
            let reverted = if is_undo { store.undo(author)? } else { store.redo(author)? };
            let verb = if is_undo { "undo" } else { "redo" };
            match reverted {
                Some(reverted) => println!("{verb}: {} ({})", reverted.text, reverted.kind),
                None => println!("nothing to {verb}"),
            }
        }
        Command::Check => {
            for issue in store.issues() {
                println!("{}: {}", issue.place, issue.problem);
            }
            println!(
                "{} events, {} problems, in {}",
                store.event_count(),
                store.issues().len(),
                store.root().display()
            );
            if !store.issues().is_empty() {
                return Ok(ExitCode::FAILURE);
            }
        }
        Command::Interface(_) | Command::Schema | Command::Guide | Command::Help => {}
    }
    Ok(ExitCode::SUCCESS)
}

fn main() -> ExitCode {
    let parsed = match arguments::parse(std::env::args().skip(1).collect()) {
        Ok(parsed) => parsed,
        Err(problem) => {
            eprintln!("life: {problem}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    match run(parsed.command, parsed.author, parsed.wants_json) {
        Ok(code) => code,
        Err(error) => {
            eprintln!("life: {error}");
            ExitCode::FAILURE
        }
    }
}
