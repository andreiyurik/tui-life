use life_agent::desk::{Desk, Note};
use life_agent::on_this_computer::OnThisComputer;
use life_agent::server::serve;
use life_core::location::Location;
use life_core::waiting::Waiting;
use life_core::{Author, Change, Store};
use life_tools::person::{Answer, Person};
use life_tools::tools::Tools;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

const SMALL: &str = "Call Anna";
const BIG: [&str; 2] = ["coffee 4 usd", "Buy milk"];

type Asked = Arc<Mutex<Vec<(Vec<Change>, Vec<String>)>>>;

struct StubPerson {
    folder: PathBuf,
    asked: Asked,
}

impl Person for StubPerson {
    fn looked(&self, _: &str) {}

    fn saved(&self, _: &[String]) {}

    fn ask(&self, changes: Vec<Change>, told: Vec<String>) -> Result<Answer, String> {
        Ok(agree(&self.folder, &self.asked, changes, told))
    }
}

struct Outcome {
    replies: Vec<String>,
    saved: Vec<Value>,
    asked: Vec<(Vec<Value>, Vec<String>)>,
}

fn agree(folder: &Path, asked: &Asked, changes: Vec<Change>, told: Vec<String>) -> Answer {
    asked.lock().unwrap().push((changes.clone(), told));
    Answer::Saved(open(folder).commit(Author::Llm, changes).unwrap())
}

fn open(folder: &Path) -> Store {
    Store::open(folder, "desktop").unwrap()
}

fn tools(folder: &TempDir) -> Tools {
    Tools::at(Location { root: folder.path().to_owned(), device: "desktop".to_owned() })
}

fn requests() -> [Value; 2] {
    [json!({ "lines": [SMALL] }), json!({ "lines": BIG })]
}

fn saved(folder: &TempDir) -> Vec<Value> {
    let store = open(folder.path());
    let records = ["entry", "transaction"].into_iter().flat_map(|kind| store.records(kind));
    let mut saved: Vec<Value> = records.map(|record| json!(record.fields)).collect();
    saved.sort_by_key(Value::to_string);
    saved
}

fn without_refs(reply: &str) -> String {
    let lines = reply.lines().filter(|line| !line.starts_with("Undo: "));
    lines.map(|line| line.split(" (ref ").next().unwrap()).collect::<Vec<_>>().join("\n")
}

fn without_its_ref(change: &Change) -> Value {
    let mut change = json!(change);
    change.as_object_mut().unwrap().remove("ref");
    change
}

fn told_to(asked: &[(Vec<Change>, Vec<String>)]) -> Vec<(Vec<Value>, Vec<String>)> {
    let bare = |changes: &[Change]| changes.iter().map(without_its_ref).collect();
    asked.iter().map(|(changes, told)| (bare(changes), told.clone())).collect()
}

fn called_beside_a_person(folder: &TempDir, tools: &Tools, asked: &Asked) -> Outcome {
    let replies = requests().map(|given| without_refs(&tools.call("add", &given).unwrap()));
    let asked = told_to(&asked.lock().unwrap());
    Outcome { replies: replies.to_vec(), saved: saved(folder), asked }
}

fn through_a_stub() -> Outcome {
    let (folder, asked) = (TempDir::new().unwrap(), Asked::default());
    let person = StubPerson { folder: folder.path().to_owned(), asked: asked.clone() };
    called_beside_a_person(&folder, &tools(&folder).beside(person), &asked)
}

fn through_the_socket() -> Outcome {
    let (folder, asked) = (TempDir::new().unwrap(), Asked::default());
    let (root, heard) = (folder.path().to_owned(), asked.clone());
    let desk = Desk::open(move |note, reply| {
        if let Note::Asks { changes, told } = note {
            reply.send(&agree(&root, &heard, changes, told)).unwrap();
        }
    })
    .unwrap();
    called_beside_a_person(&folder, &tools(&folder).with_desk(desk.socket()), &asked)
}

fn through_mcp() -> Outcome {
    let folder = TempDir::new().unwrap();
    let call = |(id, given): (usize, Value)| {
        let call =
            json!({ "id": id, "method": "tools/call", "params": { "name": "add", "arguments": given } });
        let paper = Arc::new(Mutex::new(Vec::new()));
        serve(format!("{call}\n").as_bytes(), Paper(paper.clone()), tools(&folder)).unwrap();
        let answer: Value = serde_json::from_slice(&paper.lock().unwrap()).unwrap();
        without_refs(answer["result"]["content"][0]["text"].as_str().unwrap())
    };
    let replies = requests().into_iter().enumerate().map(call).collect();
    let mut store = open(folder.path());
    let waiting = Waiting::beside(&store);
    let now = jiff::Timestamp::now();
    let asked: Vec<_> =
        waiting.open(now).into_iter().map(|question| (question.changes, question.told)).collect();
    for (changes, _) in &asked {
        store.commit(Author::Llm, changes.clone()).unwrap();
    }
    Outcome { replies, saved: saved(&folder), asked: told_to(&asked) }
}

struct Paper(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Paper {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn one_list_of_changes_ends_the_same_through_the_socket_an_app_and_a_stub_person() {
    let (stub, socket, app) = (through_a_stub(), through_the_socket(), through_mcp());
    assert_eq!(stub.replies, socket.replies);
    assert!(stub.replies[1].starts_with("The person agreed. Saved:\n- New expense: coffee, 4 USD"));
    assert_eq!(stub.replies[0], app.replies[0]);
    assert!(app.replies[1].starts_with("Waits for the person"), "{}", app.replies[1]);
    assert_eq!((stub.asked.len(), stub.saved.len()), (1, 3));
    assert_eq!(stub.asked, socket.asked);
    assert_eq!(stub.asked, app.asked);
    assert_eq!(stub.saved, socket.saved);
    assert_eq!(stub.saved, app.saved);
}
