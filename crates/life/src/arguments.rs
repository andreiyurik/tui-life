use life_core::Author;
use life_core::event::Fields;
use serde_json::Value;
use std::path::PathBuf;

pub const USAGE: &str = "\
life                              open the app (add --demo to try it with sample data)
life add \"text\" [\"text\" ...]      add tasks, events, notes, weight, books, expenses
life today [--json]               show today and what needs you
life context [large] [money] [health]   your day, goals and projects on one page for an assistant; money and
                                  health only when named; also as --json
life show <area> [all]            one area in short: goals, countdowns, health, money, library, review, journal,
                                  needs or one of those below; all tells more, --json gives every field
life show <ref>                    one record in full, by the ref that stands in brackets; also as --json
life show money [which]           a month like 2026-11, a category like food, an account, transfer, or
                                  \"food 2026-11\"
life show library [which]         now, want, done, book, film or article
life show journal <day>           one day like 2026-12-27; review takes the Monday of a week
life show tasks [which]           every task, or today, tomorrow, next, inbox, all, done, \"~list\", \"#tag\";
                                  \"~list\" leaves out done tasks, \"~list all\" and \"~list done\" show them
life show projects                every project with its stage, next step and numbers
life show project <name> [all]    one project on one page, with all more of it; also as --json
life show board <list> [by date]  the columns of a board: a list as for tasks, by section, date, priority,
                                  list or tag
life show matrix [which]          open tasks in the four fields of what is important and what is urgent
life show timeline [days]         open tasks from their first to their last day; without days, the next 14
life show calendar [days]         what is planned on some days and the free time between, like mon..fri or
                                  2026-12-28..2027-01-03; without days, the next 7
life show focus [period]          where time in Monk mode went, by list, tag and task: today, week, month,
                                  year, \"last week\" or \"week 2026-12-20\"; without a period, this week
life show habits [period]         every habit and its days in a period, with amounts; periods as for focus
life show statistics [period]     tasks finished, on time or late, by list, tag and priority, compared with
                                  the time before, habits kept and time in Monk mode; periods as for focus
life find <words> [--json]        look everywhere: tasks, notes, events, lists, goals, books, money, reviews
life status [--json]              the days of your life and the free ones left, also for a bar widget
life due [--notify]               rare things that wait for you, also as a desktop notification
life remind [--once]              stay and send each reminder as a desktop notification, or look once
life remind --service             print a systemd user service that does this while Life is closed
life devices [--json]             the devices that share your data
life devices add                  show a code for Life on another device and wait for it
life devices join <code>          take the code of another device and share the data of both
life devices forget <name>        stop sharing with a device; what it has stays on it
life sync [--once]                stay and keep your devices in sync, or do it once
life sync --service               print a systemd user service that does this all the time
life list <kind>                  one JSON record per line
life set <kind> <ref|new> k=v ... change or create a record
life drop <kind> <ref>            remove a record
life apply                        read many changes from standard input, one JSON object per line
life undo | life redo
life undo <word> --llm            take back a change of an assistant by the word in its receipt, or a request
                                  of it that still waits
life waiting [ref] [--json]       changes of an assistant that wait for you, and what became of one;
                                  you answer them in the app: ga
life backup [folder]              make a checked copy of your data on this computer, or in a folder of a USB disk;
                                  old copies are thinned to 7 days, 4 weeks and 12 months
life backup list [folder]         your copies, and whether each one is whole
life restore [copy]               go back to the newest whole copy, or to the one you name: shows what would
                                  change and asks first; what you have now is copied before
life export [folder]              all your data as Markdown to read without Life; without a folder, ~/life-export
life check [--repair]             look for damaged data; --repair moves damaged lines into a file beside it
life garmin check                 what Garmin answers: names of fields and their types, no value of yours
life schema                       every kind and its fields, as JSON
life ledger                       your money as an hledger journal
life guide [topic]                instructions for an assistant such as Claude, or more about one thing
life mcp                          serve Life to an app such as Claude Desktop, over standard input and output
life mcp --setup                  print the lines to put into each app; changes nothing

life <command> --help             this text; no command changes anything then

--llm marks a change as made by an assistant: money, goals, deletions and other big changes then wait for you";

#[derive(Debug, PartialEq)]
pub enum Staying {
    Stay,
    Once,
    Service,
}

#[derive(Debug, PartialEq)]
pub enum Devices {
    List,
    Add,
    Join(String),
    Forget(String),
}

#[derive(Debug, PartialEq)]
pub enum Command {
    Interface(Vec<String>),
    Add(Vec<String>),
    Today,
    Context(Vec<String>),
    Status,
    Show { area: String, which: Option<String> },
    Find(String),
    Due { notify: bool },
    Remind(Staying),
    Sync(Staying),
    Devices(Devices),
    Apply,
    Ledger,
    Guide(Option<String>),
    Waiting(Option<String>),
    Mcp { setup: bool },
    List(String),
    Set { kind: String, reference: Option<String>, fields: Fields },
    Drop { kind: String, reference: String },
    Undo(Option<String>),
    Redo,
    Check { repair: bool },
    Backup(Option<PathBuf>),
    Backups(Option<PathBuf>),
    Restore(Option<PathBuf>),
    Export(Option<PathBuf>),
    GarminCheck,
    Schema,
    Help,
}

#[derive(Debug, PartialEq)]
pub struct Arguments {
    pub command: Command,
    pub author: Author,
    pub wants_json: bool,
}

const HELP: [&str; 2] = ["--help", "-h"];

fn flags_of(command: &str) -> &'static [&'static str] {
    match command {
        "due" => &["--notify"],
        "remind" | "sync" => &["--once", "--service"],
        "check" => &["--repair"],
        "mcp" => &["--setup"],
        _ => &[],
    }
}

fn refuse_unknown_flags(command: &str, words: &[String]) -> Result<(), String> {
    let is_known = |word: &str| ["--llm", "--json"].contains(&word) || flags_of(command).contains(&word);
    let is_a_flag = |word: &str| {
        let is_short = word.strip_prefix('-').is_some_and(|rest| rest.starts_with(char::is_alphabetic));
        word.starts_with("--") || (is_short && !word.contains(char::is_whitespace))
    };
    match words.iter().find(|word| is_a_flag(word) && !is_known(word)) {
        Some(word) => Err(format!("\"{word}\" is not known here, nothing was done")),
        None => Ok(()),
    }
}

pub fn parse(mut words: Vec<String>) -> Result<Arguments, String> {
    if words.iter().any(|word| HELP.contains(&word.as_str())) {
        return Ok(Arguments { command: Command::Help, author: Author::Me, wants_json: false });
    }
    if words.first().is_none_or(|word| matches!(word.as_str(), "--demo" | "--page")) {
        return Ok(Arguments { command: Command::Interface(words), author: Author::Me, wants_json: false });
    }
    let name = words.iter().find(|word| !word.starts_with("--")).cloned().unwrap_or_default();
    refuse_unknown_flags(&name, &words)?;
    let mut take_flag = |flag: &str| {
        let before = words.len();
        words.retain(|word| word != flag);
        words.len() != before
    };
    let author = if take_flag("--llm") { Author::Llm } else { Author::Me };
    let wants_json = take_flag("--json");
    let notify = take_flag("--notify");
    let setup = take_flag("--setup");
    let (is_once, is_service) = (take_flag("--once"), take_flag("--service"));
    let staying = match (is_once, is_service) {
        (_, true) => Staying::Service,
        (true, false) => Staying::Once,
        (false, false) => Staying::Stay,
    };
    let mut words = words.into_iter();
    let name = words.next().unwrap_or_default();
    let mut rest: Vec<String> = words.collect();
    let command = match (name.as_str(), rest.len()) {
        ("add", 1..) => Command::Add(rest),
        ("today", 0) => Command::Today,
        ("context", _) => Command::Context(rest),
        ("status", 0) => Command::Status,
        ("show", 1) => Command::Show { area: rest.remove(0), which: None },
        ("show", 2..) => {
            let which = rest.split_off(1).join(" ");
            Command::Show { area: rest.remove(0), which: Some(which) }
        }
        ("find", 1..) => Command::Find(rest.join(" ")),
        ("due", 0) => Command::Due { notify },
        ("remind", 0) => Command::Remind(staying),
        ("sync", 0) => Command::Sync(staying),
        ("devices", 0) => Command::Devices(Devices::List),
        ("devices", 1) if rest[0] == "add" => Command::Devices(Devices::Add),
        ("devices", 2) if rest[0] == "join" => Command::Devices(Devices::Join(rest.remove(1))),
        ("devices", 2) if rest[0] == "forget" => Command::Devices(Devices::Forget(rest.remove(1))),
        ("apply", 0) => Command::Apply,
        ("ledger", 0) => Command::Ledger,
        ("guide", 0..=1) => Command::Guide(rest.pop()),
        ("waiting", 0..=1) => Command::Waiting(rest.pop()),
        ("mcp", 0) => Command::Mcp { setup },
        ("list", 1) => Command::List(rest.remove(0)),
        ("set", 3..) => {
            let fields = rest.split_off(2).iter().map(|pair| field(pair)).collect::<Result<_, _>>()?;
            let reference = rest.remove(1);
            Command::Set {
                kind: rest.remove(0),
                reference: (reference != "new").then_some(reference),
                fields,
            }
        }
        ("drop", 2) => Command::Drop { reference: rest.remove(1), kind: rest.remove(0) },
        ("undo", 0..=1) => Command::Undo(rest.pop()),
        ("redo", 0) => Command::Redo,
        ("check", 0) => Command::Check { repair: false },
        ("check", 1) if rest[0] == "--repair" => Command::Check { repair: true },
        ("backup", 1..=2) if rest[0] == "list" => Command::Backups(rest.drain(1..).next().map(PathBuf::from)),
        ("backup", 0 | 1) => Command::Backup(rest.pop().map(PathBuf::from)),
        ("restore", 0..=1) => Command::Restore(rest.pop().map(PathBuf::from)),
        ("export", 0..=1) => Command::Export(rest.pop().map(PathBuf::from)),
        ("garmin", 1) if rest[0] == "check" => Command::GarminCheck,
        ("schema", 0) => Command::Schema,
        ("help", _) => Command::Help,
        _ => {
            return Err(format!(
                "\"{}\" is not complete or not known",
                [vec![name], rest].concat().join(" ")
            ));
        }
    };
    Ok(Arguments { command, author, wants_json })
}

fn field(pair: &str) -> Result<(String, Value), String> {
    let (name, text) =
        pair.split_once('=').ok_or_else(|| format!("\"{pair}\" should look like name=value"))?;
    let value = match serde_json::from_str::<Value>(text) {
        Ok(value @ (Value::Number(_) | Value::Bool(_) | Value::Null | Value::String(_))) => value,
        _ => Value::String(text.to_owned()),
    };
    Ok((name.to_owned(), value))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(line: &[&str]) -> Result<Arguments, String> {
        parse(line.iter().map(|word| (*word).to_owned()).collect())
    }

    #[test]
    fn nothing_or_demo_opens_the_interface() {
        assert_eq!(parsed(&[]).unwrap().command, Command::Interface(vec![]));
        assert_eq!(parsed(&["--demo"]).unwrap().command, Command::Interface(vec!["--demo".into()]));
    }

    #[test]
    fn values_keep_their_types() {
        let Command::Set { reference, fields, .. } =
            parsed(&["set", "goal", "new", "target=78", "title=Weigh 78", "amount=\"4.50\"", "why=null"])
                .unwrap()
                .command
        else {
            panic!("expected set");
        };
        assert_eq!(reference, None);
        assert_eq!(fields["target"], 78);
        assert_eq!(fields["title"], "Weigh 78");
        assert_eq!(fields["amount"], "4.50");
        assert_eq!(fields["why"], Value::Null);
    }

    #[test]
    fn the_assistant_flag_works_anywhere() {
        let arguments = parsed(&["add", "Call", "--llm"]).unwrap();
        assert_eq!((arguments.author, arguments.command), (Author::Llm, Command::Add(vec!["Call".into()])));
    }

    #[test]
    fn tasks_can_be_narrowed_to_one_list() {
        let show = |area: &str, which: Option<&str>| Command::Show {
            area: area.to_owned(),
            which: which.map(str::to_owned),
        };
        assert_eq!(parsed(&["show", "tasks"]).unwrap().command, show("tasks", None));
        assert_eq!(parsed(&["show", "tasks", "~work"]).unwrap().command, show("tasks", Some("~work")));
        assert_eq!(parsed(&["show", "tasks", "day", "job"]).unwrap().command, show("tasks", Some("day job")));
        assert_eq!(
            parsed(&["show", "calendar", "mon..fri"]).unwrap().command,
            show("calendar", Some("mon..fri"))
        );
        assert_eq!(
            parsed(&["show", "focus", "last", "week"]).unwrap().command,
            show("focus", Some("last week"))
        );
        assert_eq!(
            parsed(&["show", "statistics", "last", "month"]).unwrap().command,
            show("statistics", Some("last month"))
        );
        assert_eq!(parsed(&["show", "habits", "year"]).unwrap().command, show("habits", Some("year")));
        assert_eq!(parsed(&["show", "money", "food"]).unwrap().command, show("money", Some("food")));
        assert_eq!(parsed(&["find", "call", "anna"]).unwrap().command, Command::Find("call anna".to_owned()));
    }

    #[test]
    fn devices_and_sync_have_their_own_words() {
        let devices = |line: &[&str]| parsed(line).unwrap().command;
        assert_eq!(devices(&["devices"]), Command::Devices(Devices::List));
        assert_eq!(devices(&["devices", "join", "LIFE:x"]), Command::Devices(Devices::Join("LIFE:x".into())));
        assert_eq!(devices(&["sync", "--once"]), Command::Sync(Staying::Once));
        assert_eq!(devices(&["sync"]), Command::Sync(Staying::Stay));
        assert!(parsed(&["devices", "join"]).is_err() && parsed(&["devices", "sell"]).is_err());
    }

    #[test]
    fn help_and_unknown_flags_never_reach_a_command() {
        let commands = [
            "add", "today", "status", "show", "find", "due", "remind", "sync", "devices", "apply", "ledger",
            "guide", "list", "set", "drop", "undo", "redo", "check", "schema", "context", "waiting", "mcp",
            "garmin", "backup", "restore", "export", "help", "--demo",
        ];
        for command in commands {
            for help in HELP {
                assert_eq!(parsed(&[command, help]).unwrap().command, Command::Help, "{command} {help}");
                assert_eq!(parsed(&[command, "Call", help]).unwrap().command, Command::Help);
            }
        }
        for command in &commands[..commands.len() - 1] {
            for flag in ["--halp", "--force", "--dry-run", "-help"] {
                let refused = parsed(&[command, "goal", "x", "title=1", flag]);
                assert!(refused.is_err_and(|told| told.contains(flag)), "{command} {flag}");
            }
        }
        for flag in ["--once", "--repair", "--notify", "--service", "--setup"] {
            assert!(parsed(&["add", "Call", flag]).is_err(), "{flag}");
            assert!(parsed(&["undo", flag]).is_err(), "{flag}");
        }
        assert_eq!(parsed(&["add", "- An idea"]).unwrap().command, Command::Add(vec!["- An idea".into()]));
        assert_eq!(parsed(&["add", "-5 kg"]).unwrap().command, Command::Add(vec!["-5 kg".into()]));
        assert_eq!(parsed(&["check", "--repair"]).unwrap().command, Command::Check { repair: true });
        assert_eq!(parsed(&["garmin", "check"]).unwrap().command, Command::GarminCheck);
        assert!(parsed(&["garmin"]).is_err());
        assert_eq!(parsed(&["due", "--notify"]).unwrap().command, Command::Due { notify: true });
    }

    #[test]
    fn copies_are_made_listed_and_restored_by_name_or_folder() {
        let command = |line: &[&str]| parsed(line).unwrap().command;
        let usb = || Some(PathBuf::from("/media/usb"));
        assert_eq!(command(&["backup"]), Command::Backup(None));
        assert_eq!(command(&["backup", "/media/usb"]), Command::Backup(usb()));
        assert_eq!(command(&["backup", "list"]), Command::Backups(None));
        assert_eq!(command(&["backup", "list", "/media/usb"]), Command::Backups(usb()));
        assert_eq!(command(&["restore"]), Command::Restore(None));
        assert_eq!(command(&["restore", "/media/usb"]), Command::Restore(usb()));
        assert_eq!(command(&["export"]), Command::Export(None));
        for wrong in [&["backup", "/media/usb", "now"][..], &["restore", "a", "b"], &["backup", "--all"]] {
            assert!(parsed(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn unknown_or_partial_commands_are_refused() {
        for line in [
            &["fly"][..],
            &["add"],
            &["find"],
            &["set", "goal"],
            &["drop", "goal"],
            &["set", "goal", "x", "title"],
        ] {
            assert!(parsed(line).is_err(), "{line:?}");
        }
    }
}
