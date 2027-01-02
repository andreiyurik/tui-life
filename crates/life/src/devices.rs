use crate::arguments::{Devices, Staying};
use crate::output::{complain, say, say_as_it_is_laid_out, say_json};
use jiff::Timestamp;
use life_agent::on_this_computer::requests_of_phones;
use life_core::Store;
use life_core::location::{Location, state_folder};
use life_sync::{
    Code, Company, Device, Error, Home, Invited, LeftOut, Met, News, Post, Reach, Result, State, Step, ago,
    invite, wait_for,
};
use serde_json::json;
use std::io::{self, IsTerminal};
use std::path::Path;
use std::sync::Arc;
use tokio::sync::mpsc::unbounded_channel;

const BLACK_ON_WHITE: &str = "\x1b[38;5;16;48;5;231m";
const USUAL_COLORS: &str = "\x1b[0m";
const THIS: &str = "laptop";
const STAY_IN_SYNC: &str = "To stay in sync, keep this running: life sync";

fn home(location: Location) -> Result<Home> {
    if let Some(back) = Store::open(&location.root, &location.device)?.put_right_after_a_wrong_clock()? {
        complain(back.told(THIS));
    }
    let state = State::in_folder(state_folder().join("sync"));
    Ok(Home::new(location.root, &location.device, state).with_shelf(requests_of_phones()))
}

pub fn names_of_others(root: &Path) -> Vec<String> {
    let state = State::in_folder(state_folder().join("sync"));
    let is_of_this_folder = std::path::absolute(root).is_ok_and(|root| state.belongs_to(&root));
    let devices = state.devices().unwrap_or_default();
    devices.into_iter().filter(|_| is_of_this_folder).map(|device| device.name).collect()
}

pub fn run(asked: Devices, location: Location, wants_json: bool) -> Result<()> {
    let home = home(location)?;
    match asked {
        Devices::List if wants_json => {
            let devices = home.state.devices()?;
            let devices: Vec<_> = devices
                .iter()
                .map(|device| json!({ "name": device.name, "joined_as": device.joined_as(), "since": device.since, "seen": device.seen }))
                .collect();
            say_json(&json!({ "this": home.name, "others": devices }));
        }
        Devices::List => say_as_it_is_laid_out(listed(&home.name, &home.state.devices()?, Timestamp::now())),
        Devices::Add => match wait_for(invite(home, Reach::World, tell))?? {
            Invited::Synced(device) => {
                say(format!("{} has your data", device.name));
                say(STAY_IN_SYNC);
            }
            Invited::Joined(device) => {
                say(format!("{} does not have all of your data yet", device.name));
                say(STAY_IN_SYNC);
            }
            Invited::TriedWrongly => {
                say(
                    "somebody tried wrong codes, so this one no longer works. For a new one: life devices add",
                );
            }
            Invited::SameName => say(
                "a device with the name of another one tried to join, so this code no longer works. Every device needs its own name",
            ),
            Invited::Nobody => say("no device came, and the code no longer works"),
        },
        Devices::Join(code) => {
            let code: Code = code.parse()?;
            let joined = wait_for(async {
                let post = Post::open(home, Reach::World).await?;
                let joined = post.join(&code, Company::Many).await;
                post.close().await;
                joined
            })??;
            match joined.first {
                Ok(met) => say(told(&met)),
                Err(error) => {
                    say(format!("connected to {}, but not in sync yet: {error}", joined.name));
                    say(STAY_IN_SYNC);
                }
            }
        }
        Devices::Forget(name) => {
            if home.forget(&name)? {
                say(format!("{name} is forgotten and gets nothing new"));
            } else {
                say(format!("there is no device \"{name}\""));
            }
        }
    }
    Ok(())
}

pub fn sync(staying: &Staying, location: Location) -> Result<()> {
    let home = home(location)?;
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
                News::Paired(name) => {
                    say(format!("{name} is connected. Not yours? life devices forget {name}"));
                }
                News::Synced(met) if has_news(&met) => say(told(&met)),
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
    let mut lines =
        vec![format!("{}: got {}, sent {}{clash}", met.name, changes(met.got), changes(met.sent))];
    lines.extend(left_out("this device", &met.left_here));
    lines.extend(left_out(&met.name, &met.left_there));
    lines.extend(met.brought_back.as_ref().map(|back| back.told(THIS)));
    if met.is_outdated {
        lines.push(format!("{} runs an older Life: update it", met.name));
    }
    lines.join("\n")
}

fn left_out(taker: &str, left: &LeftOut) -> Vec<String> {
    let told = |(writer, count): (&String, &usize)| {
        let count = changes(*count);
        format!("{taker} left out {count} of {writer}, more than a day in the future: check the date on both")
    };
    left.iter().map(told).collect()
}

fn has_news(met: &Met) -> bool {
    met.got + met.sent + met.clashes + met.left_here.len() + met.left_there.len() > 0
        || met.is_outdated
        || met.brought_back.is_some()
}

fn listed(name: &str, devices: &[Device], now: Timestamp) -> String {
    let mut lines = format!("{name} (this device)\n");
    for device in devices {
        let seen =
            device.seen.map_or("not synced yet".to_owned(), |seen| format!("synced {}", ago(seen, now)));
        let renamed = match device.joined_as() == device.name {
            true => String::new(),
            false => format!(" (now calls itself {})", device.name),
        };
        lines.push_str(&format!("{}{renamed}, {seen}\n", device.joined_as()));
    }
    if devices.is_empty() {
        lines.push_str("no other devices yet: life devices add\n");
    }
    lines
}

fn tell(step: Step<'_>) {
    match step {
        Step::Code(code) => show(code),
        Step::Joined(device) => {
            let name = &device.name;
            say(format!("{name} is connected. Not yours? life devices forget {name}"));
        }
    }
}

fn show(code: &Code) {
    say("Scan this with Life on your phone:\n");
    if io::stdout().is_terminal() {
        println!("{}", drawn(&code.dots()));
    }
    say(format!("Or type on another computer:\n\n  life devices join {code}\n"));
    say("The code works once, for 10 minutes. Ctrl+C ends it.");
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
