use crate::arguments::{Devices, Staying};
use crate::output::{complain, say, say_as_it_is_laid_out, say_json};
use jiff::{Timestamp, Unit};
use life_core::location::{Location, state_folder};
use life_sync::{Code, Device, Error, Home, Met, News, Post, Reach, Result, State, invite, wait_for};
use serde_json::json;
use std::io::{self, IsTerminal};
use std::sync::Arc;
use tokio::sync::mpsc::unbounded_channel;

const BLACK_ON_WHITE: &str = "\x1b[38;5;16;48;5;231m";
const USUAL_COLORS: &str = "\x1b[0m";

fn home(location: Location) -> Home {
    let state = State::in_folder(state_folder().join("sync"));
    Home { root: location.root, name: location.device, state }
}

pub fn run(asked: Devices, location: Location, wants_json: bool) -> Result<()> {
    let home = home(location);
    match asked {
        Devices::List if wants_json => {
            let devices = home.state.devices()?;
            let devices: Vec<_> = devices
                .iter()
                .map(|device| json!({ "name": device.name, "since": device.since, "seen": device.seen }))
                .collect();
            say_json(&json!({ "this": home.name, "others": devices }));
        }
        Devices::List => say_as_it_is_laid_out(listed(&home.name, &home.state.devices()?, Timestamp::now())),
        Devices::Add => match wait_for(invite(home, Reach::World, show))?? {
            Some(device) => say(format!("{} is connected and has your data", device.name)),
            None => say("no device came, and the code no longer works"),
        },
        Devices::Join(code) => {
            let code: Code = code.parse()?;
            let met = wait_for(async {
                let post = Post::open(home, Reach::World).await?;
                let met = post.join(&code).await;
                post.close().await;
                met
            })??;
            say(told(&met));
        }
        Devices::Forget(name) => {
            if home.state.forget(&name)? {
                say(format!("{name} is forgotten and gets nothing new"));
            } else {
                say(format!("there is no device \"{name}\""));
            }
        }
    }
    Ok(())
}

pub fn sync(staying: &Staying, location: Location) -> Result<()> {
    let home = home(location);
    if *staying == Staying::Once {
        return wait_for(once(home))?;
    }
    wait_for(async {
        let post = Arc::new(Post::open(home, Reach::World).await?);
        let (sender, mut news) = unbounded_channel();
        tokio::spawn(async move { post.stay(sender).await });
        let mut last_trouble = None;
        while let Some(news) = news.recv().await {
            match news {
                News::Paired(name) => say(format!("{name} is connected")),
                News::Synced(met) if met.got + met.sent + met.clashes > 0 => say(told(&met)),
                News::Synced(_) => {}
                News::Trouble(problem) if last_trouble.as_ref() == Some(&problem) => {}
                News::Trouble(problem) => {
                    complain(&problem);
                    last_trouble = Some(problem);
                }
            }
        }
        Ok(())
    })?
}

async fn once(home: Home) -> Result<()> {
    let devices = home.state.devices()?;
    if devices.is_empty() {
        say("no other devices yet: life devices add");
        return Ok(());
    }
    let post = match Post::open(home, Reach::World).await {
        Err(Error::AlreadyRunning) => {
            say("another Life program already keeps your devices in sync");
            return Ok(());
        }
        opened => opened?,
    };
    for device in &devices {
        match post.sync_with(device).await {
            Ok(met) => say(told(&met)),
            Err(error) => complain(error),
        }
    }
    post.close().await;
    Ok(())
}

fn changes(count: usize) -> String {
    if count == 1 { "1 change".to_owned() } else { format!("{count} changes") }
}

fn told(met: &Met) -> String {
    let clash = match met.clashes {
        0 => String::new(),
        count => format!(", {} left out: two devices use one name", changes(count)),
    };
    format!("{}: got {}, sent {}{clash}", met.name, changes(met.got), changes(met.sent))
}

fn ago(moment: Timestamp, now: Timestamp) -> String {
    let minutes = now.since(moment).ok().and_then(|span| span.total(Unit::Minute).ok()).unwrap_or(0.0);
    match minutes {
        ..1.0 => "just now".to_owned(),
        ..60.0 => format!("{minutes:.0} min ago"),
        ..1440.0 => format!("{:.0} h ago", minutes / 60.0),
        _ => format!("{:.0} days ago", minutes / 1440.0),
    }
}

fn listed(name: &str, devices: &[Device], now: Timestamp) -> String {
    let mut lines = format!("{name} (this device)\n");
    for device in devices {
        let seen =
            device.seen.map_or("not synced yet".to_owned(), |seen| format!("synced {}", ago(seen, now)));
        lines.push_str(&format!("{}, {seen}\n", device.name));
    }
    if devices.is_empty() {
        lines.push_str("no other devices yet: life devices add\n");
    }
    lines
}

fn show(code: &Code) {
    say("Scan this with Life on your phone:\n");
    if io::stdout().is_terminal() {
        println!("{}", drawn(&code.dots()));
    }
    say(format!("Or type on another computer:\n\n  life devices join {code}\n"));
    say("The code works once, for 10 minutes. Ctrl+C stops waiting.");
}

fn drawn(dots: &[Vec<bool>]) -> String {
    let line = |pair: &[Vec<bool>]| {
        let dots: String = (0..pair[0].len())
            .map(|column| match (pair[0][column], pair.get(1).is_some_and(|row| row[column])) {
                (true, true) => '█',
                (true, false) => '▀',
                (false, true) => '▄',
                (false, false) => ' ',
            })
            .collect();
        format!("  {BLACK_ON_WHITE}{dots}{USUAL_COLORS}\n")
    };
    dots.chunks(2).map(line).collect()
}
