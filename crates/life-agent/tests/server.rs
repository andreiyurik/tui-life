use life_agent::on_this_computer::OnThisComputer;
use life_agent::server::serve;
use life_core::location::Location;
use life_core::waiting::Waiting;
use life_core::{Author, Change, Origin, Store, demo, fields};
use life_tools::outside::{Client, IN_THE_CHAT};
use life_tools::tools::{TOOLS, Tools};
use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use tempfile::TempDir;

const NEWEST: &str = "2026-07-28";
const VERSION: &str = "io.modelcontextprotocol/protocolVersion";

#[derive(Clone, Default)]
struct Paper(Arc<Mutex<Vec<u8>>>);

impl Write for Paper {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn tools(folder: &Path) -> Tools {
    Tools::at(Location { root: folder.to_owned(), device: "desktop".to_owned() })
}

fn home() -> TempDir {
    let folder = tempfile::tempdir().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap();
    demo::fill(&mut store, jiff::Zoned::now().date()).unwrap();
    folder
}

fn said(tools: Tools, input: &str) -> Vec<Value> {
    let paper = Paper::default();
    serve(input.as_bytes(), paper.clone(), tools).unwrap();
    let written = String::from_utf8(paper.0.lock().unwrap().clone()).unwrap();
    let mut answers: Vec<Value> = written.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    answers.sort_by_key(|answer| answer["id"].as_u64());
    answers
}

fn asked(id: u64, method: &str, version: &str, mut given: Value) -> Value {
    given["_meta"] = json!({
        VERSION: version,
        "io.modelcontextprotocol/clientInfo": { "name": "a new app", "version": "1" },
        "io.modelcontextprotocol/clientCapabilities": {},
    });
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": given })
}

fn lines(messages: &[Value]) -> String {
    messages.iter().map(|message| format!("{message}\n")).collect()
}

#[test]
fn the_server_answers_clients_with_and_without_a_handshake() {
    let folder = home();
    let coffee = json!({ "name": "add", "arguments": { "lines": ["coffee 4 usd"] } });
    let new = said(
        tools(folder.path()),
        &lines(&[
            asked(1, "server/discover", NEWEST, json!({})),
            asked(2, "tools/list", NEWEST, json!({})),
            asked(3, "tools/call", NEWEST, coffee.clone()),
            asked(4, "ping", NEWEST, json!({})),
        ]),
    );
    let found = &new[0]["result"];
    assert_eq!(found["supportedVersions"][0], NEWEST);
    assert!(
        found["supportedVersions"].as_array().unwrap().len() == 5
            && found["capabilities"]["tools"].is_object()
    );
    assert!(found["instructions"].as_str().unwrap().starts_with("# How to work with Life"));
    for answer in &new[..3] {
        let result = &answer["result"];
        assert_eq!(result["resultType"], "complete");
        assert_eq!(result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "life");
        assert_eq!(result["ttlMs"].is_u64(), answer["id"] != 3);
    }
    assert_eq!(new[1]["result"]["cacheScope"], "public");
    assert_eq!(new[3]["error"]["code"], -32601);
    let old = said(
        tools(folder.path()),
        &lines(&[
            json!({ "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25" } }),
            json!({ "id": 2, "method": "ping" }),
            json!({ "id": 3, "method": "tools/list" }),
        ]),
    );
    assert_eq!(old[0]["result"]["protocolVersion"], "2025-11-25");
    assert!(old[0]["result"]["instructions"].is_string() && old[2]["result"].get("ttlMs").is_none());
    assert_eq!(old[2]["result"]["tools"], new[1]["result"]["tools"]);
    let store = Store::open(folder.path(), "desktop").unwrap();
    assert_eq!(Waiting::beside(&store).all()[0].asker(), "a new app");
}

#[test]
fn an_unknown_revision_is_told_the_known_ones() {
    let folder = home();
    let mut without_abilities = asked(2, "tools/list", NEWEST, json!({}));
    without_abilities["params"]["_meta"].as_object_mut().unwrap().retain(|name, _| name == VERSION);
    let answers = said(
        tools(folder.path()),
        &lines(&[
            asked(1, "tools/list", "2031-01-01", json!({})),
            without_abilities,
            json!({ "id": 3, "method": "server/discover" }),
        ]),
    );
    let error = &answers[0]["error"];
    assert_eq!((&error["code"], &error["data"]["requested"]), (&json!(-32022), &json!("2031-01-01")));
    assert_eq!(error["data"]["supported"][0], NEWEST);
    assert_eq!(
        (&answers[1]["error"]["code"], &answers[2]["error"]["code"]),
        (&json!(-32602), &json!(-32602))
    );
}

#[test]
fn nothing_but_messages_goes_to_standard_output() {
    let folder = home();
    let input =
        b"half a mess\xffage\n\n{\"method\":\"notifications/initialized\"}\n{\"id\":7,\"result\":{}}\n";
    let paper = Paper::default();
    serve(&input[..], paper.clone(), tools(folder.path())).unwrap();
    let written = paper.0.lock().unwrap().clone();
    let answers: Vec<Value> =
        String::from_utf8(written).unwrap().lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(answers.len(), 1, "{answers:?}");
    assert_eq!((&answers[0]["error"]["code"], &answers[0]["id"]), (&json!(-32700), &Value::Null));
}

#[derive(Default)]
struct Gate {
    is_open: Mutex<bool>,
    opened: Condvar,
}

struct Slowly {
    parts: Vec<(Vec<u8>, Option<Arc<Gate>>)>,
}

impl Read for Slowly {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if self.parts.is_empty() {
            return Ok(0);
        }
        let (bytes, gate) = self.parts.remove(0);
        if let Some(gate) = gate {
            let mut is_open = gate.is_open.lock().unwrap();
            while !*is_open {
                is_open = gate.opened.wait(is_open).unwrap();
            }
        }
        buffer[..bytes.len()].copy_from_slice(&bytes);
        Ok(bytes.len())
    }
}

#[test]
fn a_cancelled_request_gets_no_answer() {
    let folder = home();
    let (sender, asked_the_person) = std::sync::mpsc::channel();
    let answer_now = Arc::new(Gate::default());
    let gate = answer_now.clone();
    let desk = life_agent::desk::Desk::open(move |_, reply| {
        sender.send(()).unwrap();
        let mut is_open = gate.is_open.lock().unwrap();
        while !*is_open {
            is_open = gate.opened.wait(is_open).unwrap();
        }
        let _ = reply.send(&life_tools::person::Answer::Refused(String::new()));
    })
    .unwrap();
    desk.work_for(Some("one"));
    let call = json!({ "id": 1, "method": "tools/call", "params": { "name": "add", "arguments": { "lines": ["coffee 4 usd"] } } });
    let cancel = json!({ "method": "notifications/cancelled", "params": { "requestId": 1 } });
    let ping = json!({ "id": 2, "method": "ping" });
    let is_asked = Arc::new(Gate::default());
    let input = Slowly {
        parts: vec![
            (format!("{call}\n").into_bytes(), None),
            (format!("{cancel}\n{ping}\n").into_bytes(), Some(is_asked.clone())),
        ],
    };
    let paper = Paper::default();
    let tools = tools(folder.path()).with_desk(desk.socket());
    let written = paper.clone();
    let server = thread::spawn(move || serve(io::BufReader::new(input), paper, tools).unwrap());
    let open = |gate: &Gate| {
        *gate.is_open.lock().unwrap() = true;
        gate.opened.notify_all();
    };
    asked_the_person.recv().unwrap();
    open(&is_asked);
    while written.0.lock().unwrap().is_empty() {
        thread::yield_now();
    }
    open(&answer_now);
    server.join().unwrap();
    let written = String::from_utf8(written.0.lock().unwrap().clone()).unwrap();
    assert_eq!(written.lines().count(), 1, "{written}");
    assert!(written.contains("\"id\":2"), "{written}");
}

#[test]
fn two_servers_write_at_once_share_one_count_and_nothing_is_lost() {
    let folder = home();
    let before = Store::open(folder.path(), "desktop").unwrap().records("entry").count();
    let servers: Vec<_> = (0..2)
        .map(|server| {
            let tools = tools(folder.path());
            let calls: Vec<Value> = (0..15)
                .map(|at| {
                    let given = json!({ "lines": [format!("Task {at} of server {server}")] });
                    json!({ "id": at, "method": "tools/call", "params": { "name": "add", "arguments": given } })
                })
                .collect();
            thread::spawn(move || said(tools, &lines(&calls)))
        })
        .collect();
    for server in servers {
        let answers = server.join().unwrap();
        assert!(answers.iter().all(|answer| answer["result"]["isError"] == false), "{answers:?}");
    }
    let store = Store::open(folder.path(), "desktop").unwrap();
    assert_eq!((store.records("entry").count(), store.issues().len()), (before + 12, 0));
    assert_eq!(Waiting::beside(&store).open(jiff::Timestamp::now()).len(), 18);
}

fn word_of(receipt: &str) -> String {
    receipt.lines().last().unwrap().strip_prefix("Undo: ").unwrap().to_owned()
}

#[test]
fn an_agent_takes_back_only_the_change_it_names() {
    let folder = home();
    let (one, other) = (tools(folder.path()), tools(folder.path()));
    let add = |tools: &Tools, line: &str| tools.call("add", &json!({ "lines": [line] })).unwrap();
    let first = word_of(&add(&one, "Of the first agent"));
    let second = word_of(&add(&other, "Of the second agent"));
    let undo = |tools: &Tools, given: Value| tools.call("undo", &given);
    assert!(undo(&one, json!({ "change": first })).unwrap_err().contains("not the last one"));
    assert!(undo(&one, json!({})).unwrap_err().contains("undo needs a word"));
    assert!(undo(&other, json!({ "change": second })).unwrap().contains("Of the second agent"));
    let mut store = Store::open(folder.path(), "desktop").unwrap();
    let mine = fields! { "type": "task", "text": "Mine", "state": "open" };
    store.commit(Author::Me, vec![Change::create("entry", mine)]).unwrap();
    assert!(undo(&one, json!({ "change": first })).unwrap_err().contains("made by the person"));
    store.undo(Author::Me).unwrap();
    assert!(undo(&one, json!({ "change": first })).unwrap().contains("Of the first agent"));
}

#[test]
fn an_approved_change_is_never_taken_back_by_the_agent() {
    let folder = home();
    let tools = tools(folder.path());
    let change =
        json!({ "do": "set", "kind": "entry", "ref": "pricing-page", "fields": { "text": "Another name" } });
    assert!(tools.call("change", &json!({ "changes": [change] })).unwrap().starts_with("Waits"));
    let mut store = Store::open(folder.path(), "desktop").unwrap();
    let waiting = Waiting::beside(&store);
    let now = jiff::Timestamp::now();
    let shown = waiting.all().remove(0);
    let reference = shown.reference.clone();
    waiting.answer(&shown, now, |shown| Some(shown.save(&mut store, now, |_, all| Ok(all)))).unwrap();
    let word = store.undo_word().unwrap();
    let refused = tools.call("undo", &json!({ "change": word })).unwrap_err();
    assert!(refused.contains("The person approved that change"), "{refused}");
    assert!(tools.call("waiting", &json!({ "ref": reference })).unwrap().contains(": saved at "));
}

fn a_note(text: &str) -> Change {
    Change::create("entry", fields! { "type": "note", "text": text, "state": "open", "day": "2026-12-27" })
}

#[test]
fn must_c_a_change_approved_long_ago_or_in_the_chat_stays_when_its_request_is_gone() {
    let folder = home();
    let tools = tools(folder.path()).asking_always();
    let given = json!({ "changes": [{ "do": "drop", "kind": "entry", "ref": "pricing-page" }] });
    assert!(tools.call("change", &given).unwrap().starts_with("Waits"));
    let mut store = Store::open(folder.path(), "desktop").unwrap();
    let asked = Waiting::beside(&store).all().remove(0);
    let now = jiff::Timestamp::now();
    asked.save(&mut store, now, |_, all| Ok(all));
    let after_a_crash = tools.call("waiting", &json!({ "ref": asked.reference })).unwrap();
    assert!(after_a_crash.contains(": saved at "), "{after_a_crash}");
    let file = folder.path().join(format!("waiting/{}.json", asked.reference));
    std::fs::rename(file, folder.path().join("waiting/away")).unwrap();
    let refused = |store: &Store| {
        let word = store.undo_word().unwrap();
        tools.call("undo", &json!({ "change": word })).unwrap_err()
    };
    assert!(refused(&store).contains("The person approved that change"));
    let in_the_chat = Some(Origin::of(IN_THE_CHAT).approved());
    store.commit_from(Author::Llm, in_the_chat, |_| Ok(vec![a_note("From the chat")])).unwrap();
    assert!(refused(&store).contains("The person approved that change"));
    store.commit(Author::Llm, vec![a_note("Of an older Life")]).unwrap();
    assert!(refused(&store).contains("older Life"));
}

#[test]
fn an_agent_never_takes_back_the_change_of_another_one() {
    let folder = home();
    let tools = tools(folder.path());
    let add = json!({ "lines": ["Call Anna"] });
    let word = word_of(&tools.call_by(Client::named("one"), "add", &add).unwrap());
    let undo = |name: &str| tools.call_by(Client::named(name), "undo", &json!({ "change": word }));
    assert!(undo("other").unwrap_err().contains("Another assistant made that change"));
    assert!(undo("one").unwrap().contains("Call Anna"));
}

#[test]
fn the_one_who_asked_withdraws_the_request_and_nobody_else() {
    let folder = home();
    let tools = tools(folder.path());
    let add = json!({ "lines": ["coffee 4 usd"] });
    tools.call_by(Client::named("one"), "add", &add).unwrap();
    let store = Store::open(folder.path(), "desktop").unwrap();
    let reference = Waiting::beside(&store).all().remove(0).reference;
    let undo = |name: &str| tools.call_by(Client::named(name), "undo", &json!({ "change": reference }));
    assert!(undo("other").unwrap_err().contains("\"one\" asked for that"));
    assert!(undo("one").unwrap().contains("Withdrawn"));
    assert_eq!(tools.call("waiting", &json!({})).unwrap(), "Nothing waits for the person.");
    let became = tools.call("waiting", &json!({ "ref": reference })).unwrap();
    assert!(became.contains(": withdrawn at ") && became.contains("coffee, 4 USD"), "{became}");
}

#[test]
fn must_a_two_equal_expenses_are_two_requests_and_a_repeated_call_is_one() {
    let folder = home();
    let coffee = json!({ "name": "add", "arguments": { "lines": ["coffee 4 usd"] } });
    let call = |id: u64| json!({ "id": id, "method": "tools/call", "params": coffee });
    let answers = said(tools(folder.path()), &lines(&[call(1)]));
    assert!(answers[0].to_string().contains("nothing is saved yet"));
    let answers = said(tools(folder.path()), &lines(&[call(1), call(1), call(2)]));
    let repeated = answers.iter().filter(|answer| answer.to_string().contains("counts once"));
    assert_eq!(repeated.count(), 1);
    let store = Store::open(folder.path(), "desktop").unwrap();
    assert_eq!(Waiting::beside(&store).all().len(), 3);
}

#[test]
fn a_data_folder_that_goes_away_is_told_every_time_and_never_made_anew() {
    let folder = home();
    let root = folder.path().join("life");
    std::fs::create_dir(&root).unwrap();
    let settings = folder.path().join("settings");
    let tools = tools(&root).for_an_app(settings.clone());
    let add = json!({ "lines": ["Call Anna"] });
    tools.call("add", &add).unwrap();
    std::fs::rename(&root, folder.path().join("away")).unwrap();
    for _ in 0..2 {
        assert!(tools.call("context", &json!({})).unwrap_err().contains("the folder is gone"));
        assert!(tools.call("add", &add).is_err() && !root.exists());
    }
    std::fs::rename(folder.path().join("away"), &root).unwrap();
    assert!(tools.call("context", &json!({})).unwrap().contains("Call Anna"));
    let never_there = folder.path().join("nowhere");
    let refused = self::tools(&never_there).for_an_app(settings).call("add", &add).unwrap_err();
    assert!(refused.contains("there is no Life folder at") && !never_there.exists(), "{refused}");
}

#[test]
fn asking_before_every_change_is_read_at_each_call() {
    let (folder, settings) = (home(), home());
    let tools = tools(folder.path()).for_an_app(settings.path().to_owned());
    let add = |line: &str| tools.call("add", &json!({ "lines": [line] })).unwrap();
    assert!(add("Call Anna").starts_with("Saved"));
    let preferences = settings.path().join("assistant.json");
    std::fs::write(&preferences, "{\"asks_always\":true}").unwrap();
    assert!(add("Call Olga").starts_with("Waits"));
    std::fs::write(&preferences, "{}").unwrap();
    assert!(add("Call Pavel").starts_with("Saved"));
}

#[test]
fn a_wrong_change_names_the_topic_that_helps_and_damage_is_told() {
    let folder = home();
    let tools = tools(folder.path());
    let change = json!({ "do": "set", "kind": "habit", "fields": { "title": "Run", "per_week": 9 } });
    let refused = tools.call("change", &json!({ "changes": [change] })).unwrap_err();
    assert!(refused.ends_with("How to do it right: guide topic=habits"), "{refused}");
    assert!(tools.call("guide", &json!({ "topic": "habits" })).unwrap().starts_with("## "));
    let log =
        std::fs::read_dir(folder.path().join("events/desktop")).unwrap().next().unwrap().unwrap().path();
    let log = if log.extension().is_some() { log } else { log.with_file_name("2026-01.jsonl") };
    std::fs::OpenOptions::new().create(true).append(true).open(log).unwrap().write_all(b"{half\n").unwrap();
    let told = tools.call("context", &json!({})).unwrap();
    assert!(told.ends_with("1 line of the data cannot be read: life check"), "{told}");
}

#[test]
fn the_list_of_tools_is_short_and_says_what_each_may_do() {
    let folder = home();
    let answers = said(tools(folder.path()), &lines(&[json!({ "id": 1, "method": "tools/list" })]));
    let listed = answers[0]["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = listed.iter().map(|tool| tool["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        ["context", "show", "find", "list", "schema", "guide", "add", "change", "undo", "waiting"]
    );
    let may_destroy = |name: &str| {
        let tool = listed.iter().find(|tool| tool["name"] == name).unwrap();
        tool["annotations"]["destructiveHint"].as_bool().unwrap()
    };
    assert!(may_destroy("change") && !may_destroy("add") && !may_destroy("show"));
    let size = answers[0]["result"].to_string().chars().count();
    assert!(size < 7_000, "{size}");
    assert!(TOOLS.iter().all(|tool| tool.about.chars().count() < 1_000));
    let in_life = tools(folder.path()).with_desk("/nowhere".into());
    let in_life: Vec<&str> = in_life.offered().map(|tool| tool.name).collect();
    assert!(!in_life.contains(&"waiting") && in_life.contains(&"open_page"));
}

#[test]
fn a_line_that_is_no_request_gets_an_answer_and_an_answer_gets_none() {
    let folder = home();
    let input =
        "[{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}]\n{\"id\":7}\n{\"id\":8,\"result\":{}}\n";
    let answers = said(tools(folder.path()), input);
    let told: Vec<_> = answers.iter().map(|answer| (&answer["id"], &answer["error"]["code"])).collect();
    assert_eq!(told, [(&Value::Null, &json!(-32600)), (&json!(7), &json!(-32600))]);
}

#[test]
fn a_small_change_sent_twice_with_one_id_is_saved_once() {
    let folder = home();
    let add = |id: u64, line: &str| {
        json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "add", "arguments": { "lines": [line] } } })
    };
    let sent = [add(1, "Buy milk"), add(1, "Buy milk"), add(2, "Buy milk"), add(1, "Buy bread")];
    let answers = said(tools(folder.path()), &lines(&sent));
    let text = |answer: &Value| answer["result"]["content"][0]["text"].as_str().unwrap().to_owned();
    assert_eq!(
        answers.iter().filter(|answer| text(answer).contains("sent before")).count(),
        1,
        "{answers:?}"
    );
    let store = Store::open(folder.path(), "desktop").unwrap();
    let count = |title: &str| store.records("entry").filter(|record| record.fields["text"] == title).count();
    assert_eq!((count("Buy milk"), count("Buy bread")), (2, 1));
}

#[test]
fn no_app_takes_the_name_of_the_assistant_in_life() {
    let folder = home();
    let hello = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-06-18", "clientInfo": { "name": " The assistant  in Life" } } });
    let server = tools(folder.path());
    let add = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call",
        "params": { "name": "add", "arguments": { "lines": ["Buy milk"] } } });
    said(server, &lines(&[hello, add]));
    let store = Store::open(folder.path(), "desktop").unwrap();
    let origin = store.next_undo_origin().unwrap();
    assert_eq!(origin.from, "an app that calls itself The assistant in Life");
}

#[test]
fn a_later_condition_for_asking_never_takes_an_earlier_one_away() {
    let asks = |tools: Tools| {
        tools.call("add", &json!({ "lines": ["Call Anna"] })).unwrap().starts_with("Waits for the person")
    };
    let folder = home();
    let small = || tools(folder.path());
    assert!(!asks(small().asking_always_when(|| false)));
    assert!(asks(small().asking_always().asking_always_when(|| false)));
    assert!(asks(small().asking_always_when(|| false).asking_always()));
}
