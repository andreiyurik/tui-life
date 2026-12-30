use crate::managers::{Manager, Managers, Shown};
use crate::obsidian::{Vault, vaults};
use life_core::place::Cities;
use std::fs;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

const ZONES: &str = "/usr/share/zoneinfo";

type Show = dyn Fn(&Manager, &Shown) -> io::Result<()>;

pub struct Outside {
    pub home: PathBuf,
    pub managers: Arc<dyn Fn() -> Managers + Send + Sync>,
    pub vaults: Box<dyn Fn() -> Vec<Vault>>,
    pub show: Box<Show>,
    pub cities: Cities,
}

pub fn start_apart(mut command: Command) -> io::Result<()> {
    let mut started = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    thread::spawn(move || started.wait());
    Ok(())
}

fn run_in_our_place(command: Command) -> io::Result<()> {
    let has_terminal = || io::stdin().is_terminal();
    let had_terminal = has_terminal();
    wait_while(command, || has_terminal() == had_terminal)
}

fn wait_while(mut command: Command, is_shown: impl Fn() -> bool) -> io::Result<()> {
    const BETWEEN_LOOKS: Duration = Duration::from_millis(40);
    let mut running = command.spawn()?;
    while running.try_wait()?.is_none() {
        if !is_shown() {
            return Err(io::Error::other("the terminal is closed"));
        }
        thread::sleep(BETWEEN_LOOKS);
    }
    Ok(())
}

fn cities_of_this_computer() -> Cities {
    let read = |name: &str| fs::read_to_string(Path::new(ZONES).join(name)).ok();
    let table = read("zone.tab").or_else(|| read("zone1970.tab")).unwrap_or_default();
    Cities::read(&table, &read("tzdata.zi").unwrap_or_default())
}

impl Outside {
    pub fn of_this_computer(home: PathBuf, config: PathBuf) -> Self {
        Self {
            home,
            managers: Arc::new(Managers::on_this_computer),
            vaults: Box::new(move || vaults(&config)),
            show: Box::new(|manager, shown| {
                let command = manager.command(shown);
                if manager.is_in_terminal { run_in_our_place(command) } else { start_apart(command) }
            }),
            cities: cities_of_this_computer(),
        }
    }

    pub fn untouched(home: PathBuf) -> Self {
        Self {
            home,
            managers: Arc::new(|| Managers::of(Vec::new(), "")),
            vaults: Box::new(Vec::new),
            show: Box::new(|_, _| Ok(())),
            cities: Cities::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn sleep(seconds: &str) -> Command {
        let mut command = Command::new("sleep");
        command.arg(seconds);
        command
    }

    #[test]
    fn a_program_in_our_place_is_waited_for_only_while_the_terminal_is_open() {
        assert!(wait_while(sleep("0.1"), || true).is_ok());
        let looks = Cell::new(0);
        let is_shown = || {
            looks.set(looks.get() + 1);
            looks.get() < 3
        };
        assert!(wait_while(sleep("2"), is_shown).is_err());
        assert_eq!(looks.get(), 3);
        assert!(wait_while(Command::new("no-such-program-of-life"), || true).is_err());
    }
}
