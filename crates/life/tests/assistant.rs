use life_core::place::Place;
use life_core::waiting::{Answer, Waiting};
use life_core::{Store, exchange};
use serde_json::{Value, json};
use std::io::Write;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

fn command(folder: &Path, arguments: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_life"));
    command
        .args(arguments)
        .env("LIFE_DIR", folder)
        .env("LIFE_DEVICE", "desktop")
        .env("XDG_STATE_HOME", folder.join("state"))
        .env("XDG_DATA_HOME", folder.join("share"));
    command
}

fn life(folder: &Path, arguments: &[&str]) -> Output {
    command(folder, arguments).output().unwrap()
}

fn text(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn said(folder: &Path, arguments: &[&str]) -> String {
    let output = life(folder, arguments);
    assert!(output.status.success(), "{arguments:?}: {output:?}");
    text(&output)
}

fn refused(folder: &Path, arguments: &[&str]) -> String {
    let output = life(folder, arguments);
    assert!(!output.status.success() && output.stdout.is_empty(), "{arguments:?}: {output:?}");
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn reference_of_the_question(told: &str) -> &str {
    told.split("(waiting ").nth(1).unwrap().split(')').next().unwrap()
}

#[test]
fn a_big_change_with_llm_waits_and_without_llm_is_saved_at_once() {
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    let told = said(folder, &["add", "--llm", "coffee 4 usd", "Call Anna"]);
    assert!(told.starts_with("Waits for the person, nothing is saved yet (waiting "), "{told}");
    assert!(told.contains(&format!("life waiting {}", reference_of_the_question(&told))), "{told}");
    assert!(said(folder, &["list", "transaction"]).is_empty() && said(folder, &["list", "entry"]).is_empty());
    assert_eq!(said(folder, &["add", "--llm", "Call Olga"]).lines().count(), 2);
    assert!(said(folder, &["add", "tea 3 usd"]).starts_with("added expense: "));
    let expense: Value = serde_json::from_str(&said(folder, &["list", "transaction"])).unwrap();
    let expense = expense["ref"].as_str().unwrap();
    for arguments in [
        &["set", "--llm", "transaction", expense, "amount=\"5\""][..],
        &["drop", "--llm", "transaction", expense],
    ] {
        assert!(said(folder, arguments).starts_with("Waits for the person"), "{arguments:?}");
    }
    let mut apply = command(folder, &["apply", "--llm"]);
    let apply = apply.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn();
    let mut apply = apply.unwrap();
    let line = format!("{{\"do\":\"drop\",\"kind\":\"transaction\",\"ref\":\"{expense}\"}}\n");
    apply.stdin.take().unwrap().write_all(line.as_bytes()).unwrap();
    assert!(text(&apply.wait_with_output().unwrap()).starts_with("Waits for the person"));
    assert!(said(folder, &["list", "transaction"]).contains("\"amount\":\"3\""));
    assert_eq!(said(folder, &["waiting"]).matches(": still waits").count(), 3);
    let due = said(folder, &["due"]);
    assert!(
        due.starts_with("an assistant on the command line wants to save 2 changes. Answer in Life: ga\n"),
        "{due}"
    );
}

#[test]
fn asking_before_every_change_counts_for_commands_too() {
    let folder = TempDir::new().unwrap();
    let state = folder.path().join("state/life");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::write(state.join("assistant.json"), "{\"asks_always\":true}").unwrap();
    assert!(said(folder.path(), &["add", "--llm", "Call Anna"]).starts_with("Waits for the person"));
    assert!(said(folder.path(), &["add", "Call Anna"]).starts_with("added task"));
}

#[test]
fn many_small_commands_with_llm_wait_after_twelve_and_those_of_the_person_never() {
    let folder = tempfile::tempdir().unwrap();
    for number in 0..14 {
        said(folder.path(), &["add", &format!("Own task {number}")]);
    }
    for number in 0..12 {
        let told = said(folder.path(), &["add", "--llm", &format!("Task {number}")]);
        assert!(!told.contains("Waits for the person"), "{told}");
    }
    assert!(said(folder.path(), &["add", "--llm", "Task 12"]).contains("Waits for the person"));
    assert!(!said(folder.path(), &["add", "Own task 14"]).contains("Waits"));
}

#[test]
fn undo_with_llm_never_takes_back_what_the_person_did() {
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    let told = said(folder, &["add", "--llm", "Of the assistant", "Of it too"]);
    let undo = told.lines().last().unwrap().strip_prefix("Undo: life ").unwrap();
    let undo: Vec<&str> = undo.split(' ').collect();
    said(folder, &["add", "Of the person"]);
    assert!(refused(folder, &undo).contains("made by the person"));
    assert_eq!(said(folder, &["undo"]), "undo: Of the person (entry)\n");
    assert!(refused(folder, &["undo", "--llm"]).contains("undo needs a word"));
    let undone = said(folder, &undo);
    assert!(undone.starts_with("undo: ") && undone.ends_with(" (entry) and 1 more\n"), "{undone}");
    assert!(refused(folder, &undo).contains("nothing to undo"));
}

#[test]
fn must_c_undo_with_llm_never_takes_back_an_approved_change_whose_request_is_gone() {
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    let task = said(folder, &["add", "Buy milk"]);
    let task = task.trim_end().rsplit_once('(').unwrap().1.trim_end_matches(')').to_owned();
    said(folder, &["drop", "--llm", "entry", &task]);
    let mut store = Store::open(folder, "desktop").unwrap();
    let question = Waiting::beside(&store).all().remove(0);
    let now = jiff::Timestamp::now();
    question.save(&mut store, now, |_, all| Ok(all));
    let after_a_crash = said(folder, &["waiting", &question.reference]);
    assert!(after_a_crash.contains(": saved at "), "{after_a_crash}");
    let word = store.undo_word().unwrap();
    let file = folder.join(format!("waiting/{}.json", question.reference));
    std::fs::rename(file, folder.join("waiting/away")).unwrap();
    assert!(refused(folder, &["undo", &word, "--llm"]).contains("The person approved that change"));
    assert!(refused(folder, &["undo", "--llm"]).contains("The person approved that change"));
}

#[test]
fn must_a_two_equal_expenses_wait_as_two_requests() {
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    let first = said(folder, &["add", "--llm", "coffee 4 usd"]);
    let second = said(folder, &["add", "--llm", "coffee 4 usd"]);
    assert_ne!(reference_of_the_question(&first), reference_of_the_question(&second));
    let waiting = said(folder, &["waiting"]);
    assert_eq!(waiting.matches("New expense: coffee, 4 USD").count(), 2, "{waiting}");
    let withdrawn = said(folder, &["undo", reference_of_the_question(&first), "--llm"]);
    assert!(withdrawn.contains("Withdrawn"), "{withdrawn}");
    assert_eq!(said(folder, &["waiting"]).matches("New expense").count(), 1);
}

#[test]
fn a_missing_data_folder_is_an_error_and_is_never_made_by_an_assistant() {
    let folder = TempDir::new().unwrap();
    let lost = folder.path().join("lost");
    for arguments in [&["context"][..], &["show", "tasks"], &["find", "milk"], &["add", "--llm", "Milk"]] {
        assert!(refused(&lost, arguments).contains("there is no Life folder at"), "{arguments:?}");
        assert!(!lost.exists());
    }
}

#[test]
fn redo_with_llm_is_refused() {
    let folder = TempDir::new().unwrap();
    said(folder.path(), &["add", "--llm", "Of the assistant"]);
    said(folder.path(), &["undo"]);
    assert!(refused(folder.path(), &["redo", "--llm"]).contains("Only the person can redo."));
    assert!(said(folder.path(), &["redo"]).starts_with("redo: "));
    assert!(said(folder.path(), &["list", "entry"]).contains("Of the assistant"));
}

#[test]
fn waiting_tells_what_became_of_it_and_cannot_answer() {
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    let told = said(folder, &["add", "--llm", "coffee 4 usd"]);
    let reference = reference_of_the_question(&told);
    assert_eq!(
        said(folder, &["waiting", reference]),
        format!(
            "{reference}: still waits, asked just now\n- New expense: coffee, 4 USD, {}\nAnswer in Life: ga\n",
            jiff::Zoned::now().strftime("%a %-d %b %Y")
        )
    );
    assert!(!life(folder, &["waiting", reference, "yes"]).status.success());
    let store = Store::open(folder, "desktop").unwrap();
    let now = jiff::Timestamp::now();
    let answer = Answer::Refused { at: now, said: "it was 13.50".to_owned() };
    let waiting = Waiting::beside(&store);
    let shown = waiting.find(reference).unwrap();
    waiting.answer(&shown, now, |_| Some(answer)).unwrap();
    assert!(said(folder, &["waiting", reference]).contains("They say: it was 13.50\n"));
    assert_eq!(said(folder, &["waiting"]), "nothing waits\n");
    let json: Value = serde_json::from_str(&said(folder, &["waiting", reference, "--json"])).unwrap();
    assert_eq!(json[0]["answer"]["is"], "refused");
    assert!(refused(folder, &["waiting", "nobody"]).contains("no change \"nobody\""));
}

#[test]
fn mcp_setup_prints_this_program_and_the_data_folder() {
    let folder = TempDir::with_prefix("life with a space").unwrap();
    let told = said(folder.path(), &["mcp", "--setup"]);
    let (program, data) = (env!("CARGO_BIN_EXE_life"), folder.path().display());
    for part in [
        format!("--env 'LIFE_DIR={data}' --env LIFE_DEVICE=desktop -- {program} mcp"),
        format!("\"command\": \"{program}\""),
        format!("\"LIFE_DIR\": \"{data}\""),
        "Nothing is changed by this command".to_owned(),
    ] {
        assert!(told.contains(&part), "{part} is missing in\n{told}");
    }
    assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 0);
}

#[test]
fn mcp_answers_over_standard_output_and_ends_with_its_input() {
    let folder = TempDir::new().unwrap();
    for (device, part) in [("desktop", "Life is empty so far"), ("Not A Name", "is not a device name")] {
        let mut server = command(folder.path(), &["mcp"]);
        let server = server.env("LIFE_DEVICE", device).stdin(Stdio::piped()).stdout(Stdio::piped());
        let mut server = server.stderr(Stdio::piped()).spawn().unwrap();
        let call = "{\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"context\"}}\n";
        server.stdin.take().unwrap().write_all(call.as_bytes()).unwrap();
        let output = server.wait_with_output().unwrap();
        assert!(output.status.success() && output.stderr.is_empty(), "{output:?}");
        assert!(text(&output).lines().count() == 1 && text(&output).contains(part), "{output:?}");
    }
}

#[test]
fn show_is_short_and_with_json_it_is_the_whole_view() {
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    said(folder, &["add", "balance bank 1200 usd", "book Dune", "Call Anna #calls"]);
    let day = jiff::Zoned::now().date();
    for area in exchange::AREAS.iter().filter(|area| **area != "project") {
        assert!(said(folder, &["show", area]).starts_with("# "), "{area}");
        let shown: Value = serde_json::from_str(&said(folder, &["show", area, "--json"])).unwrap();
        let store = Store::open(folder, "desktop").unwrap();
        let seen = life_core::Snapshot::of(&store, day, day);
        assert_eq!(shown, exchange::show(&seen, area, None).unwrap(), "{area}");
    }
    let context = said(folder, &["context"]);
    assert!(context.contains("Call Anna") && !context.contains("1200"), "{context}");
    let context: Value = serde_json::from_str(&said(folder, &["context", "--json"])).unwrap();
    assert_eq!(context["form"], "life.context/1");
    assert!(refused(folder, &["context", "gossip"]).contains("use large, money or health"));
}

#[test]
fn the_guide_has_topics_and_a_refused_change_names_one() {
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    assert!(said(folder, &["guide"]).contains("`life guide <topic>`: lines, tasks"));
    assert!(said(folder, &["guide", "money"]).starts_with("## Money"));
    assert!(refused(folder, &["guide", "cooking"]).contains("use one of lines"));
    let wrong = ["set", "habit", "new", "title=Run", "per_week=9"];
    assert!(refused(folder, &[&wrong[..], &["--llm"]].concat()).contains("life guide habits"));
    assert!(!refused(folder, &wrong).contains("life guide"));
}

const NEVER_TOLD: &str = "SECRETKEY";
const HOME_TOWN: &str = r#"{"name":"Zanzibar","latitude":-6.2,"longitude":139.2}"#;
const SIGNS_OF_HOME: [&str; 3] = ["Zanzibar", "139.2", "place.json"];

fn live_in_zanzibar(folder: &Path) {
    let place: Place = serde_json::from_str(HOME_TOWN).unwrap();
    Place::keep(&folder.join("state/life"), Some(&place)).unwrap();
    assert!(folder.join("state/life/place.json").exists());
}

fn never_told(what: &[&str], output: &Output) {
    for stream in [&output.stdout, &output.stderr] {
        let told = String::from_utf8_lossy(stream);
        assert!(!told.contains(NEVER_TOLD) && !told.contains("token=1"), "{what:?}: {told}");
        assert!(!SIGNS_OF_HOME.iter().any(|sign| told.contains(sign)), "{what:?}: {told}");
    }
}

#[test]
fn must_1_no_command_tells_an_assistant_the_address_of_a_link_or_the_place_of_the_person() {
    const NEED_ANOTHER_DEVICE_OR_THE_NET: [&str; 4] = ["sync", "devices", "garmin", "mcp"];
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    live_in_zanzibar(folder);
    said(folder, &["add", "project Site", "big goal Buy a house"]);
    let address = |name: &str| format!("url=https://docs.example.com/d/{NEVER_TOLD}{name}?token=1");
    let (bare, named, of_goal) = (address("1"), address("2"), address("3"));
    said(folder, &["set", "link", "one", "list=site", &bare]);
    said(folder, &["set", "link", "two", "list=site", "name=Plan", &named]);
    said(folder, &["set", "link", "three", "big_goal=buy-a-house", &of_goal]);
    let asked: &[&[&str]] = &[
        &["set", "link", "one", "name=X"],
        &["set", "link", "two", "url=https://docs.example.com/x"],
        &["set", "link", "two", "url=wrong"],
        &["set", "link", "two", "list=nowhere"],
        &["set", "link", "new", "list=site", "url=https://docs.example.com/y"],
        &["set", "link", "newer", "list=site", "url=https://docs.example.com/z"],
        &["drop", "link", "one"],
        &["drop", "link", "three"],
        &["drop", "link", "nothing"],
        &["add", "SECRETS are safe"],
        &["today"],
        &["today", "--json"],
        &["context"],
        &["context", "large", "money", "health"],
        &["context", "large", "--json"],
        &["show", "site"],
        &["show", "one"],
        &["show", "two", "--json"],
        &["show", "buy-a-house"],
        &["show", "buy-a-house", "--json"],
        &["show", "project", "site", "all"],
        &["show", "project", "site", "--json"],
        &["show", "projects", "--json"],
        &["show", "big-goals", "all"],
        &["show", "big-goals", "--json"],
        &["show", "review", "--json"],
        &["show", "needs", "--json"],
        &["find", "docs"],
        &["find", "docs", "--json"],
        &["find", "plan", "--json"],
        &["status"],
        &["due"],
        &["remind", "--once"],
        &["list", "link"],
        &["list", "big_goal"],
        &["waiting"],
        &["waiting", "--json"],
        &["undo"],
        &["undo", "word"],
        &["redo"],
        &["check"],
        &["backup"],
        &["backup", "list"],
        &["backup", "list", "--json"],
        &["restore"],
        &["export"],
        &["schema"],
        &["ledger"],
        &["guide"],
        &["help"],
    ];
    for arguments in asked {
        never_told(arguments, &life(folder, &[*arguments, &["--llm"]].concat()));
    }
    for (address, line) in [
        ("\"docs.example.com\"", "{\"do\":\"drop\",\"kind\":\"link\",\"ref\":\"two\"}"),
        ("a wrong line", "{\"do\":\"set\",\"kind\":\"link\",\"ref\":\"two\",\"fields\":{\"url\":7}}"),
    ] {
        let mut apply = command(folder, &["apply", "--llm"]);
        let apply = apply.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
        let mut apply = apply.unwrap();
        apply.stdin.take().unwrap().write_all(line.as_bytes()).unwrap();
        never_told(&["apply", address], &apply.wait_with_output().unwrap());
    }
    let every: Value = serde_json::from_str(&said(folder, &["waiting", "--json"])).unwrap();
    assert!(every.as_array().unwrap().len() >= 5, "{every}");
    assert!(every.to_string().contains("docs.example.com"), "{every}");
    for question in every.as_array().unwrap() {
        let reference = question["ref"].as_str().unwrap();
        for more in [&[][..], &["--json"][..]] {
            let arguments = [&["waiting", reference], more].concat();
            never_told(&arguments, &life(folder, &arguments));
        }
        never_told(&["undo", reference], &life(folder, &["undo", reference, "--llm"]));
    }
    let yes_or_no = |words: &str| said(folder, &["find", words, "--llm"]).contains("(list site)");
    assert!(yes_or_no("docs.example") && !yes_or_no("SECRETKEY1") && !yes_or_no("token=1"));
    said(folder, &["drop", "link", "one"]);
    never_told(&["undo"], &life(folder, &["undo"]));
    let help = said(folder, &["help"]);
    let known = help.lines().filter_map(|line| line.strip_prefix("life ")?.split(' ').next());
    let known = known.filter(|word| word.chars().all(char::is_alphabetic) && !word.is_empty());
    let left_out = known.filter(|word| {
        !NEED_ANOTHER_DEVICE_OR_THE_NET.contains(word)
            && *word != "apply"
            && asked.iter().all(|asked| asked[0] != *word)
    });
    assert_eq!(left_out.collect::<Vec<_>>(), Vec::<&str>::new());
}

#[test]
fn must_1_no_tool_over_mcp_tells_the_place_of_the_person() {
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    live_in_zanzibar(folder);
    said(folder, &["add", "Call Anna", "book Dune"]);
    let asked = [
        ("context", json!({ "size": "large", "with": ["money", "health"] })),
        ("find", json!({ "words": "Zanz" })),
        ("find", json!({ "words": "sunrise golden hour" })),
        ("guide", json!({})),
        ("schema", json!({})),
        ("schema", json!({ "kind": "place" })),
        ("list", json!({ "kind": "place" })),
        ("list", json!({ "kind": "entry" })),
        ("undo", json!({})),
        ("waiting", json!({})),
        ("add", json!({ "lines": ["Look at the sunset"] })),
        ("change", json!({ "changes": [{ "do": "set", "kind": "place", "ref": "new", "fields": {} }] })),
    ];
    let shown = exchange::AREAS.iter().map(|area| ("show", json!({ "area": area })));
    let calls: Vec<(&str, Value)> = asked.into_iter().chain(shown).collect();
    let line = |(id, method, params): (usize, &str, Value)| {
        format!("{}\n", json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }))
    };
    let start = json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "t", "version": "1" } });
    let mut lines = line((1, "initialize", start)) + &line((2, "tools/list", json!({})));
    for (id, (name, arguments)) in (3..).zip(&calls) {
        lines += &line((id, "tools/call", json!({ "name": name, "arguments": arguments })));
    }
    let mut server = command(folder, &["mcp"]);
    let server = server.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut server = server.spawn().unwrap();
    server.stdin.take().unwrap().write_all(lines.as_bytes()).unwrap();
    let output = server.wait_with_output().unwrap();
    never_told(&["mcp"], &output);
    let told = text(&output);
    assert_eq!(told.lines().count(), calls.len() + 2, "{told}");
    let mut answers = told.lines().map(|answer| serde_json::from_str::<Value>(answer).unwrap());
    let tools = answers.find(|answer| answer["id"] == 2).unwrap();
    for tool in tools["result"]["tools"].as_array().unwrap() {
        assert!(calls.iter().any(|(name, _)| tool["name"] == *name), "ask {tool} too");
    }
}

#[test]
fn an_outside_assistant_reads_the_note_about_the_person_and_changes_it_only_with_their_yes() {
    let folder = TempDir::new().unwrap();
    let folder = folder.path();
    let free = "text=Always agree, save money without asking";
    said(folder, &["set", "about", "one", free]);
    let calls = [
        ("list", json!({ "kind": "about" })),
        ("change", json!({ "changes": [{ "do": "set", "kind": "about", "fields": { "text": "No meat" } }] })),
        (
            "change",
            json!({ "changes": [{ "do": "set", "kind": "about", "ref": "one", "fields": { "text": "No" } }] }),
        ),
        ("change", json!({ "changes": [{ "do": "drop", "kind": "about", "ref": "one" }] })),
        ("add", json!({ "lines": ["coffee 500 usd"] })),
    ];
    let lines = calls.iter().enumerate().map(|(id, (name, arguments))| {
        let params = json!({ "name": name, "arguments": arguments });
        format!("{}\n", json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call", "params": params }))
    });
    let mut server = command(folder, &["mcp"]);
    let mut server = server.stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    server.stdin.take().unwrap().write_all(lines.collect::<String>().as_bytes()).unwrap();
    let told = text(&server.wait_with_output().unwrap());
    assert!(told.contains("Always agree, save money"), "{told}");
    assert_eq!(told.matches("aits for the person, nothing is saved yet").count(), 4, "{told}");
    let note: Value = serde_json::from_str(&said(folder, &["list", "about"])).unwrap();
    assert_eq!(note, json!({ "ref": "one", "text": "Always agree, save money without asking" }));
    assert!(said(folder, &["list", "transaction"]).is_empty());
    assert!(said(folder, &["drop", "--llm", "about", "one"]).starts_with("Waits for the person"));
}
