use life_agent::desk::{Desk, Note};
use life_agent::on_this_computer::OnThisComputer;
use life_agent::server::serve;
use life_core::location::Location;
use life_core::waiting::{Answer as Decided, Answered, Question, Waiting};
use life_core::{Author, Change, Store};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::person::{Answer, OpenCall, Person, View};
use life_tools::tools::Tools;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use tempfile::TempDir;

const WHY_NOT: &str = "Too much coffee";
const REQUEST: &str = "one";
const SMALL: &str = "Call Anna";
const BIG: [&str; 2] = ["coffee 4 usd", "Buy milk"];

#[derive(Clone, Copy, PartialEq)]
enum Says {
    Yes,
    No,
}

type Asked = Arc<Mutex<Vec<(Vec<Change>, Vec<String>)>>>;

struct StubPerson {
    folder: PathBuf,
    asked: Asked,
    says: Says,
}

impl Person for StubPerson {
    fn call_begins(&self) -> Result<OpenCall, String> {
        Ok(OpenCall { said: Some(REQUEST.to_owned()), until_it_ends: Box::new(()) })
    }

    fn request_wanted(&self) -> Result<Option<String>, String> {
        Ok(Some(REQUEST.to_owned()))
    }

    fn looked(&self, _: &str) {}

    fn saved(&self, _: &str, _: &[BeforeAndAfter]) {}

    fn took_back(&self, _: &str, _: &str) {}

    fn opens(&self, _: &str, _: View) -> Result<Answer, String> {
        Ok(Answer::Saved(Vec::new()))
    }

    fn ask(&self, _: &str, changes: Vec<Change>, shown: Vec<BeforeAndAfter>) -> Result<Answer, String> {
        Ok(answer(self.says, &self.folder, &self.asked, changes, &shown))
    }
}

struct Outcome {
    replies: Vec<String>,
    saved: Vec<Value>,
    asked: Vec<(Vec<Value>, Vec<String>)>,
}

fn answer(
    says: Says,
    folder: &Path,
    asked: &Asked,
    changes: Vec<Change>,
    shown: &[BeforeAndAfter],
) -> Answer {
    let told = shown.iter().map(BeforeAndAfter::in_one_line).collect();
    asked.lock().unwrap().push((changes.clone(), told));
    if says == Says::No {
        return Answer::Refused(WHY_NOT.to_owned());
    }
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
    let replies =
        requests().map(|given| without_refs(&tools.call("add", &given).unwrap_or_else(|refused| refused)));
    let asked = told_to(&asked.lock().unwrap());
    Outcome { replies: replies.to_vec(), saved: saved(folder), asked }
}

fn through_a_stub(says: Says) -> Outcome {
    let (folder, asked) = (TempDir::new().unwrap(), Asked::default());
    let person = StubPerson { folder: folder.path().to_owned(), asked: asked.clone(), says };
    called_beside_a_person(&folder, &tools(&folder).beside(person), &asked)
}

fn through_the_socket(says: Says) -> Outcome {
    let (folder, asked) = (TempDir::new().unwrap(), Asked::default());
    let (root, heard) = (folder.path().to_owned(), asked.clone());
    let desk = Desk::open(move |note, reply| {
        if let Note::Asks { changes, shown, .. } = note {
            reply.send(&answer(says, &root, &heard, changes, &shown)).unwrap();
        }
    })
    .unwrap();
    desk.work_for(Some(REQUEST));
    called_beside_a_person(&folder, &tools(&folder).with_desk(desk.socket()), &asked)
}

fn through_mcp(says: Says) -> Outcome {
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
    let open = waiting.open(now);
    for question in &open {
        let decide = |question: &Question| match says {
            Says::Yes => Some(question.save(&mut store, now, |_, all| Ok(all))),
            Says::No => Some(Decided::Refused { at: now, said: WHY_NOT.to_owned() }),
        };
        let answered = waiting.answer(question, now, decide).unwrap();
        let is_as_said = match says {
            Says::Yes => matches!(answered, Answered::Done(Decided::Saved { .. })),
            Says::No => matches!(answered, Answered::Done(Decided::Refused { .. })),
        };
        assert!(is_as_said, "{answered:?}");
    }
    let asked: Vec<_> = open.into_iter().map(|question| (question.changes, question.told)).collect();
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

fn ends_the_same_three_ways(says: Says) -> Outcome {
    let (stub, socket, app) = (through_a_stub(says), through_the_socket(says), through_mcp(says));
    assert_eq!(stub.replies, socket.replies);
    assert_eq!(stub.replies[0], app.replies[0]);
    assert!(app.replies[1].starts_with("Waits for the person"), "{}", app.replies[1]);
    assert_eq!(stub.asked.len(), 1);
    assert_eq!(stub.asked, socket.asked);
    assert_eq!(stub.asked, app.asked);
    assert_eq!(stub.saved, socket.saved);
    assert_eq!(stub.saved, app.saved);
    stub
}

#[test]
fn one_list_of_changes_ends_the_same_through_the_socket_an_app_and_a_stub_person() {
    let agreed = ends_the_same_three_ways(Says::Yes);
    assert!(agreed.replies[1].starts_with("The person agreed. Saved:\n- New expense: coffee, 4 USD"));
    assert_eq!(agreed.saved.len(), 3);
}

#[test]
fn a_refusal_saves_nothing_more_through_the_socket_an_app_and_a_stub_person() {
    let refused = ends_the_same_three_ways(Says::No);
    assert!(refused.replies[1].ends_with(&format!("They say: {WHY_NOT}")), "{}", refused.replies[1]);
    assert_eq!(refused.saved.len(), 1);
}
