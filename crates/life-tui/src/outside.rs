use crate::managers::{Manager, Managers, Shown};
use crate::obsidian::{Vault, vaults};
use std::io;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::thread;

type Show = dyn Fn(&Manager, &Shown) -> io::Result<()>;

pub struct Outside {
    pub home: PathBuf,
    pub managers: Arc<dyn Fn() -> Managers + Send + Sync>,
    pub vaults: Box<dyn Fn() -> Vec<Vault>>,
    pub show: Box<Show>,
}

pub fn start_apart(mut command: Command) -> io::Result<()> {
    let mut started = command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
    thread::spawn(move || started.wait());
    Ok(())
}

impl Outside {
    pub fn of_this_computer(home: PathBuf, config: PathBuf) -> Self {
        Self {
            home,
            managers: Arc::new(Managers::on_this_computer),
            vaults: Box::new(move || vaults(&config)),
            show: Box::new(|manager, shown| {
                let mut command = manager.command(shown);
                if manager.is_in_terminal { command.status().map(|_| ()) } else { start_apart(command) }
            }),
        }
    }

    pub fn untouched(home: PathBuf) -> Self {
        Self {
            home,
            managers: Arc::new(|| Managers::of(Vec::new(), "")),
            vaults: Box::new(Vec::new),
            show: Box::new(|_, _| Ok(())),
        }
    }
}
