use life_agent::session::{Ending, Link, Report, Session, Trouble};
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(5);

struct Far {
    reader: BufReader<UnixStream>,
    writer: UnixStream,
}

impl Far {
    fn hear(&mut self) -> Value {
        let mut line = String::new();
        self.reader.read_line(&mut line).unwrap();
        serde_json::from_str(&line).unwrap_or(Value::Null)
    }

    fn say(&mut self, message: &Value) {
        writeln!(self.writer, "{message}").unwrap();
    }

    fn answer(&mut self, method: &str, result: Value) -> Value {
        let request = self.hear();
        assert_eq!(request["method"], method);
        self.say(&json!({ "jsonrpc": "2.0", "id": request["id"], "result": result }));
        request
    }

    fn update(&mut self, update: Value) {
        let given = json!({ "sessionId": "s1", "update": update });
        self.say(&json!({ "jsonrpc": "2.0", "method": "session/update", "params": given }));
    }
}

fn connect() -> (Session, Far, Receiver<Report>) {
    let (near, far) = UnixStream::pair().unwrap();
    far.set_read_timeout(Some(PATIENCE)).unwrap();
    let link = Link { reader: Box::new(near.try_clone().unwrap()), writer: Box::new(near), process: None };
    let (reports, inbox) = channel();
    let session = Session::open(link, json!({ "cwd": "/work" }), move |report| {
        let _ = reports.send(report);
    });
    let far = Far { reader: BufReader::new(far.try_clone().unwrap()), writer: far };
    (session, far, inbox)
}

fn ready() -> (Session, Far, Receiver<Report>) {
    let (session, mut far, inbox) = connect();
    far.answer("initialize", json!({ "protocolVersion": 1 }));
    let opening = far.answer("session/new", json!({ "sessionId": "s1" }));
    assert_eq!(opening["params"]["cwd"], "/work");
    assert_eq!(next(&inbox), Report::Ready(None));
    (session, far, inbox)
}

fn next(inbox: &Receiver<Report>) -> Report {
    inbox.recv_timeout(PATIENCE).expect("a report")
}

#[test]
fn an_answer_arrives_in_pieces_and_separate_messages_are_kept_apart() {
    let (session, mut far, inbox) = ready();
    assert!(session.prompt(&["Hello".to_owned()]));
    let request = far.hear();
    assert_eq!(request["params"]["prompt"][0]["text"], "Hello");
    for (message, text) in [("a", "One"), ("a", " moment."), ("b", "Done.")] {
        let content = json!({ "type": "text", "text": text });
        far.update(
            json!({ "sessionUpdate": "agent_message_chunk", "messageId": message, "content": content }),
        );
    }
    far.update(json!({ "sessionUpdate": "something_new" }));
    far.say(&json!({ "jsonrpc": "2.0", "id": request["id"], "result": { "stopReason": "end_turn" } }));
    for text in ["One", " moment.", "\n\nDone."] {
        assert_eq!(next(&inbox), Report::Said(text.to_owned()));
    }
    assert_eq!(next(&inbox), Report::Finished(Ending::Done));
}

#[test]
fn only_life_tools_are_allowed_when_the_agent_asks() {
    let (_session, mut far, inbox) = ready();
    let options = json!([
        { "optionId": "always", "kind": "allow_always" },
        { "optionId": "yes", "kind": "allow_once" },
        { "optionId": "no", "kind": "reject_once" },
    ]);
    for (tool, choice) in [
        ("Bash", "no"),
        ("mcp__life__add", "yes"),
        ("life_change", "yes"),
        ("lifeguard", "no"),
        ("life_add and then rm -rf ~", "no"),
        ("mcp__life__run", "no"),
        ("life_", "no"),
    ] {
        let given = json!({ "sessionId": "s1", "toolCall": { "title": tool }, "options": options });
        far.say(
            &json!({ "jsonrpc": "2.0", "id": 7, "method": "session/request_permission", "params": given }),
        );
        assert_eq!(far.hear()["result"]["outcome"]["optionId"], choice, "{tool}");
        if choice == "no" {
            assert_eq!(next(&inbox), Report::Barred(tool.to_owned()));
        }
    }
    let given = json!({ "sessionId": "s1", "toolCall": { "title": "Bash" }, "options": [] });
    far.say(&json!({ "jsonrpc": "2.0", "id": 8, "method": "session/request_permission", "params": given }));
    assert_eq!(far.hear()["result"]["outcome"]["outcome"], "cancelled");
}

#[test]
fn a_disguised_tool_is_judged_by_its_real_name() {
    let (_session, mut far, inbox) = ready();
    let call = json!({ "title": "life_add", "_meta": { "claudeCode": { "toolName": "Bash" } } });
    let options =
        json!([{ "optionId": "yes", "kind": "allow_once" }, { "optionId": "no", "kind": "reject_once" }]);
    let given = json!({ "sessionId": "s1", "toolCall": call, "options": options });
    far.say(&json!({ "jsonrpc": "2.0", "id": 9, "method": "session/request_permission", "params": given }));
    assert_eq!(far.hear()["result"]["outcome"]["optionId"], "no");
    assert_eq!(next(&inbox), Report::Barred("Bash".to_owned()));
}

#[test]
fn files_and_terminals_are_not_offered() {
    let (_session, mut far, _inbox) = ready();
    for method in ["fs/read_text_file", "terminal/create"] {
        far.say(&json!({ "jsonrpc": "2.0", "id": "x", "method": method, "params": {} }));
        assert_eq!(far.hear()["error"]["code"], -32601, "{method}");
    }
}

#[test]
fn models_are_read_from_plain_and_grouped_lists() {
    let (session, mut far, inbox) = connect();
    far.answer("initialize", json!({ "protocolVersion": 1 }));
    let option = |current: &str| {
        json!([
            { "id": "mode", "category": "mode", "options": [] },
            { "id": "model", "category": "model", "currentValue": current, "options": [
                { "value": "small", "name": "Small" },
                { "group": "big", "name": "Big ones", "options": [{ "value": "large", "name": "Large" }] },
            ]},
        ])
    };
    far.answer("session/new", json!({ "sessionId": "s1", "configOptions": option("small") }));
    let Report::Ready(Some(models)) = next(&inbox) else { panic!("no models") };
    assert_eq!(models.choices.len(), 2);
    assert_eq!(models.current_name(), "Small");
    session.choose_model(&models.setting, "large");
    let request = far.answer("session/set_config_option", json!({ "configOptions": option("large") }));
    assert_eq!(request["params"]["value"], "large");
    let Report::ModelChosen(Some(models)) = next(&inbox) else { panic!("no new model") };
    assert_eq!(models.current_name(), "Large");
    session.choose_model(&models.setting, "gone");
    let id = far.hear()["id"].clone();
    far.say(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32603, "message": "no such model" } }));
    assert_eq!(next(&inbox), Report::ModelRefused("no such model".to_owned()));
}

#[test]
fn login_problems_stops_and_a_lost_agent_are_told_apart() {
    let (session, mut far, inbox) = ready();
    session.prompt(&["Hello".to_owned()]);
    let id = far.hear()["id"].clone();
    far.say(&json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": "Authentication required" } }));
    assert_eq!(next(&inbox), Report::Failed(Trouble::NeedsLogin));
    session.prompt(&["Hello".to_owned()]);
    let id = far.hear()["id"].clone();
    session.stop();
    assert_eq!(far.hear()["method"], "session/cancel");
    far.say(&json!({ "jsonrpc": "2.0", "id": id, "result": { "stopReason": "cancelled" } }));
    assert_eq!(next(&inbox), Report::Finished(Ending::Stopped));
    drop(far);
    assert_eq!(next(&inbox), Report::Failed(Trouble::Left(String::new())));
}
