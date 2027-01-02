use life_agent::agent::{Agent, Connector, ToolServer};
use life_agent::destination::Destination;
use life_agent::keys::{Keys, Secret};
use life_agent::preferences::Preferences;
use life_agent::session::{Ending, Models, Report, Session, Trouble};
use life_core::Store;
use serde_json::{Value, json};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

const PATIENCE: Duration = Duration::from_secs(10);

struct Request {
    path: String,
    key: Option<String>,
    body: Value,
}

type Answer = (u16, String);

struct Server {
    address: String,
    requests: Arc<Mutex<Vec<Request>>>,
}

impl Server {
    fn start(answer: impl Fn(&Request) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let (kept, answer) = (requests.clone(), Arc::new(answer));
        thread::spawn(move || {
            for stream in listener.incoming().map_while(Result::ok) {
                let (kept, answer) = (kept.clone(), answer.clone());
                thread::spawn(move || {
                    let request = heard(&stream);
                    let (status, body) = answer(&request);
                    kept.lock().unwrap().push(request);
                    let (more, body) = match status {
                        300..400 => (format!("{body}\r\n"), String::new()),
                        _ => (String::new(), body),
                    };
                    let head = format!(
                        "HTTP/1.1 {status} OK\r\n{more}content-length: {}\r\nconnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = (&stream).write_all(format!("{head}{body}").as_bytes());
                });
            }
        });
        Self { address, requests }
    }

    fn asked(&self, path: &str) -> Vec<Value> {
        let requests = self.requests.lock().unwrap();
        requests.iter().filter(|request| request.path == path).map(|request| request.body.clone()).collect()
    }
}

fn heard(stream: &TcpStream) -> Request {
    let mut reader = BufReader::new(stream);
    let mut first = String::new();
    reader.read_line(&mut first).unwrap();
    let (mut length, mut key) = (0, None);
    for line in reader.by_ref().lines().map_while(Result::ok).take_while(|line| !line.is_empty()) {
        let Some((name, value)) = line.split_once(": ") else { continue };
        match name.to_lowercase().as_str() {
            "content-length" => length = value.parse().unwrap(),
            "authorization" => key = value.strip_prefix("Bearer ").map(str::to_owned),
            _ => {}
        }
    }
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let path = first.split(' ').nth(1).unwrap().to_owned();
    Request { path, key, body: serde_json::from_slice(&body).unwrap_or_default() }
}

struct Stage {
    folder: tempfile::TempDir,
    session: Session,
    reports: Receiver<Report>,
}

impl Stage {
    fn open(agent: Agent, address: &str, key: Option<&str>) -> Self {
        let folder = tempfile::tempdir().unwrap();
        let keys = Keys::in_memory();
        if let Some(key) = key {
            keys.save(address.split('/').nth(2).unwrap(), Secret::new(key).unwrap()).unwrap();
        }
        let mut preferences = Preferences::default();
        preferences.prefer_address(agent, address);
        preferences.save(folder.path()).unwrap();
        let connector = Connector { folder: folder.path().to_owned(), keys: Arc::new(keys) };
        let tools = ToolServer {
            program: "unused".into(),
            arguments: Vec::new(),
            environment: vec![
                ("LIFE_DIR".to_owned(), folder.path().join("life").display().to_string()),
                ("LIFE_DEVICE".to_owned(), "desktop".to_owned()),
            ],
        };
        let (link, opening) = connector.connect(agent, &tools).unwrap();
        let (sender, reports) = channel();
        let session = Session::open(link, opening, move |report| {
            let _ = sender.send(report);
        });
        Self { folder, session, reports }
    }

    fn next(&self) -> Report {
        self.reports.recv_timeout(PATIENCE).unwrap()
    }

    fn models(&self) -> Models {
        match self.next() {
            Report::Ready(Some(models)) => models,
            other => panic!("{other:?}"),
        }
    }

    fn ask(&self, words: &str) -> (String, Report) {
        assert!(self.session.prompt(&[words.to_owned()]));
        self.answer()
    }

    fn answer(&self) -> (String, Report) {
        let mut said = String::new();
        loop {
            match self.next() {
                Report::Said(text) => said.push_str(&text),
                Report::Thinking => {}
                last => return (said, last),
            }
        }
    }

    fn saved_entries(&self) -> usize {
        Store::open(self.folder.path().join("life"), "desktop").unwrap().records("entry").count()
    }
}

fn events(parts: &[Value]) -> Answer {
    let lines = parts.iter().map(|part| format!("data: {part}\n\n")).collect::<String>();
    (200, format!("{lines}data: [DONE]\n\n"))
}

fn lines(parts: &[Value]) -> Answer {
    (200, parts.iter().map(|part| format!("{part}\n")).collect())
}

fn has_results(request: &Request) -> bool {
    request.body["messages"].as_array().unwrap().iter().any(|message| message["role"] == "tool")
}

fn open_ai(request: &Request) -> Answer {
    match (request.path.as_str(), request.key.as_deref()) {
        (_, None) => (401, json!({ "error": { "message": "Missing key" } }).to_string()),
        (_, Some("wrong")) => (401, json!({ "error": { "message": "Bad key" } }).to_string()),
        ("/v1/models", _) => {
            let models = json!([{ "id": "text-embedding-3" }, { "id": "smart" }, { "id": "fast" }]);
            (200, json!({ "data": models }).to_string())
        }
        ("/v1/chat/completions", _) if has_results(request) => events(&[
            json!({ "choices": [{ "delta": { "content": "Added " } }] }),
            json!({ "choices": [{ "delta": { "content": "it." }, "finish_reason": "stop" }] }),
        ]),
        ("/v1/chat/completions", _) => events(&[
            json!({ "choices": [{ "delta": { "tool_calls": [
                { "index": 0, "id": "a1", "function": { "name": "add", "arguments": "{\"lines\":" } },
            ] } }] }),
            json!({ "choices": [{ "delta": { "tool_calls": [
                { "index": 0, "function": { "arguments": "[\"Call Anna\"]}" } },
            ] } }] }),
            json!({ "choices": [{ "delta": {}, "finish_reason": "tool_calls" }] }),
        ]),
        _ => (404, String::new()),
    }
}

#[test]
fn an_api_with_a_key_lists_its_models_and_uses_the_tools() {
    let server = Server::start(open_ai);
    let stage = Stage::open(Agent::Api, &format!("{}/v1", server.address), Some("right"));
    let models = stage.models();
    let names: Vec<&str> = models.choices.iter().map(|model| model.name.as_str()).collect();
    assert_eq!((names, models.current.as_str()), (vec!["fast", "smart"], "fast"));
    stage.session.choose_model(&models.setting, "smart");
    assert!(matches!(stage.next(), Report::ModelChosen(Some(models)) if models.current == "smart"));
    let answer = stage.ask("Remind me to call Anna");
    assert_eq!(answer, ("Added it.".to_owned(), Report::Finished(Ending::Done)));
    assert_eq!(stage.saved_entries(), 1);
    let asked = server.asked("/v1/chat/completions");
    assert_eq!((asked.len(), &asked[1]["model"]), (2, &json!("smart")));
    let messages = asked[1]["messages"].as_array().unwrap();
    let call = &messages[2]["tool_calls"][0];
    assert_eq!((&messages[0]["role"], &call["id"]), (&json!("system"), &json!("a1")));
    assert_eq!(call["function"]["arguments"], json!(r#"{"lines":["Call Anna"]}"#));
    assert_eq!((&messages[3]["role"], &messages[3]["tool_call_id"]), (&json!("tool"), &json!("a1")));
}

#[test]
fn an_address_without_its_version_still_works() {
    let server = Server::start(open_ai);
    let stage = Stage::open(Agent::Api, &server.address, Some("right"));
    assert_eq!(stage.models().choices.len(), 2);
}

#[test]
fn a_missing_key_and_a_wrong_key_are_told_apart() {
    let server = Server::start(open_ai);
    let address = format!("{}/v1", server.address);
    assert_eq!(Stage::open(Agent::Api, &address, None).next(), Report::Failed(Trouble::NeedsLogin));
    match Stage::open(Agent::Api, &address, Some("wrong")).next() {
        Report::Failed(Trouble::Problem(problem)) => assert!(problem.contains("did not accept the key")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_server_that_is_not_running_is_named() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    match Stage::open(Agent::Local, &address, None).next() {
        Report::Failed(Trouble::Problem(problem)) => assert!(problem.contains("no answer from 127.0.0.1")),
        other => panic!("{other:?}"),
    }
}

fn ollama(request: &Request) -> Answer {
    match request.path.as_str() {
        "/api/version" => (200, json!({ "version": "0.20.0" }).to_string()),
        "/api/tags" => {
            let models = json!([
                { "name": "big:cloud", "size": 300, "remote_host": "https://ollama.com" },
                { "name": "alias", "size": 300, "remote_model": "big" },
                { "name": "named:120b-cloud", "size": 300 },
                { "name": "drawer:1b", "size": 1_000_000_000 },
                { "name": "helper:8b", "size": 5_200_000_000_u64 },
            ]);
            (200, json!({ "models": models }).to_string())
        }
        "/api/show" => {
            let able =
                if request.body["model"] == "drawer:1b" { json!(["completion"]) } else { json!(["tools"]) };
            let info = json!({ "some.context_length": 131_072 });
            (200, json!({ "capabilities": able, "model_info": info }).to_string())
        }
        "/api/chat" if has_results(request) => lines(&[
            json!({ "message": { "content": "", "thinking": "Fine" }, "done": false }),
            json!({ "message": { "content": "Done" }, "done": false }),
            json!({ "message": { "content": "." }, "done": true, "done_reason": "stop" }),
        ]),
        "/api/chat" => lines(&[
            json!({ "message": { "content": "", "tool_calls": [
                { "function": { "name": "add", "arguments": { "lines": ["Call Anna", "Buy milk"] } } },
            ] }, "done": false }),
            json!({ "message": { "content": "" }, "done": true, "done_reason": "stop" }),
        ]),
        _ => (404, String::new()),
    }
}

#[test]
fn ollama_gets_enough_context_and_offers_only_models_with_tools() {
    let server = Server::start(ollama);
    let stage = Stage::open(Agent::Local, &server.address, None);
    let models = stage.models();
    let shown: Vec<(&str, &str, Option<bool>)> = models
        .choices
        .iter()
        .map(|model| (model.id.as_str(), model.note.as_str(), model.is_in_the_cloud))
        .collect();
    let cloud = |name| (name, "runs in the cloud", Some(true));
    let wanted =
        [("helper:8b", "5.2 GB", Some(false)), cloud("big:cloud"), cloud("alias"), cloud("named:120b-cloud")];
    assert_eq!(shown, wanted);
    assert_eq!(stage.ask("Add two things"), ("Done.".to_owned(), Report::Finished(Ending::Done)));
    assert_eq!(stage.saved_entries(), 2);
    let asked = server.asked("/api/chat");
    assert_eq!(asked[0]["options"]["num_ctx"], 16_384);
    let messages = asked[1]["messages"].as_array().unwrap();
    assert_eq!(messages[2]["tool_calls"][0]["function"]["arguments"]["lines"][1], "Buy milk");
    assert_eq!((&messages[3]["role"], &messages[3]["tool_name"]), (&json!("tool"), &json!("add")));
}

fn lm_studio(request: &Request) -> Answer {
    match request.path.as_str() {
        "/api/v1/models" => {
            let able = json!({ "trained_for_tool_use": true });
            let models = json!([
                { "type": "embedding", "key": "embed", "display_name": "Embed" },
                { "type": "llm", "key": "plain", "display_name": "Plain", "capabilities": {},
                  "loaded_instances": [{ "id": "plain", "config": { "context_length": 4096 } }],
                  "max_context_length": 32_768 },
                { "type": "llm", "key": "helper", "display_name": "Helper", "capabilities": able,
                  "loaded_instances": [], "max_context_length": 8_000 },
            ]);
            (200, json!({ "models": models }).to_string())
        }
        "/api/v1/models/load" => (200, json!({ "status": "loaded" }).to_string()),
        "/v1/chat/completions" => events(&[
            json!({ "choices": [{ "delta": { "content": "<think>well</think>\n\nHello" } }] }),
            json!({ "choices": [{ "delta": {}, "finish_reason": "length" }] }),
        ]),
        _ => (404, String::new()),
    }
}

#[test]
fn lm_studio_loads_the_model_once_with_enough_context() {
    let server = Server::start(lm_studio);
    let stage = Stage::open(Agent::Local, &format!("{}/v1", server.address), None);
    let models = stage.models();
    let names: Vec<&str> = models.choices.iter().map(|model| model.name.as_str()).collect();
    assert_eq!(names, ["Helper", "Plain"]);
    for _ in 0..2 {
        assert_eq!(stage.ask("Hi"), ("Hello".to_owned(), Report::Finished(Ending::CutShort)));
    }
    let loaded = server.asked("/api/v1/models/load");
    assert_eq!(loaded, [json!({ "model": "helper", "context_length": 8_000 })]);
    stage.session.choose_model(&models.setting, "plain");
    assert!(matches!(stage.next(), Report::ModelChosen(Some(_))));
    match stage.ask("Hi").1 {
        Report::Failed(Trouble::Problem(problem)) => assert!(problem.contains("only 4096 tokens")),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_stopped_answer_leaves_a_conversation_that_can_go_on() {
    let is_slow = Arc::new(Mutex::new(true));
    let slow = is_slow.clone();
    let server = Server::start(move |request| {
        if request.path == "/v1/chat/completions" {
            if std::mem::take(&mut *slow.lock().unwrap()) {
                thread::sleep(Duration::from_millis(600));
            }
            return events(&[
                json!({ "choices": [{ "delta": { "content": "Yes" }, "finish_reason": "stop" }] }),
            ]);
        }
        open_ai(request)
    });
    let stage = Stage::open(Agent::Api, &format!("{}/v1", server.address), Some("right"));
    stage.models();
    assert!(stage.session.prompt(&["Tell me everything".to_owned()]));
    thread::sleep(Duration::from_millis(150));
    stage.session.stop();
    assert_eq!(stage.answer().1, Report::Finished(Ending::Stopped));
    assert_eq!(stage.ask("Only yes or no").0, "Yes");
    let asked = server.asked("/v1/chat/completions");
    let roles: Vec<&str> =
        asked.iter().max_by_key(|body| body["messages"].as_array().unwrap().len()).unwrap()["messages"]
            .as_array()
            .unwrap()
            .iter()
            .map(|message| message["role"].as_str().unwrap())
            .collect();
    assert_eq!(roles, ["system", "user", "assistant", "user"]);
}

#[test]
fn choosing_another_address_forgets_the_model_of_the_first() {
    let mut preferences = Preferences::default();
    preferences.prefer_address(Agent::Api, "https://api.openai.com/v1");
    preferences.prefer_model(Agent::Api, "smart");
    preferences.prefer_address(Agent::Api, "https://api.openai.com/v1");
    assert_eq!(preferences.model(Agent::Api), Some("smart"));
    preferences.prefer_address(Agent::Api, "https://openrouter.ai/api/v1");
    assert_eq!(preferences.model(Agent::Api), None);
}

fn redirecting_to(other: &str) -> Server {
    let other = other.to_owned();
    Server::start(move |request| {
        let is_asked_to_answer = request.path.ends_with("completions") || request.path.ends_with("messages");
        if request.path == "/v1/models" && request.key.is_some() {
            return open_ai(request);
        }
        let status = if is_asked_to_answer { 307 } else { 308 };
        (status, format!("location: {other}{}?from=here", request.path))
    })
}

#[test]
fn an_address_that_sends_elsewhere_is_named_and_gets_nothing_sent_on() {
    let elsewhere = Server::start(open_ai);
    let server = redirecting_to(&elsewhere.address);
    let stage = Stage::open(Agent::Api, &format!("{}/v1", server.address), Some("right"));
    stage.models();
    let (_, report) = stage.ask("What did I spend?");
    let Report::Failed(Trouble::Problem(told)) = &report else { panic!("{report:?}") };
    assert!(told.contains(&format!("answered with another address: {}/v1.", elsewhere.address)), "{told}");
    assert!(!told.contains("from=here"), "{told}");
    let stage = Stage::open(Agent::Local, &server.address, None);
    let report = stage.next();
    assert!(format!("{report:?}").contains(&elsewhere.address), "{report:?}");
    assert!(elsewhere.requests.lock().unwrap().is_empty());
}

const SECOND_RUN: &str = "LIFE_TEST_RUNS_AGAIN";

fn runs_again_with(test: &str, variables: &[(&str, &str)]) -> bool {
    if std::env::var_os(SECOND_RUN).is_some() {
        return false;
    }
    let again = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(SECOND_RUN, "1")
        .envs(variables.iter().copied())
        .output()
        .unwrap();
    let told = String::from_utf8_lossy(&again.stdout) + String::from_utf8_lossy(&again.stderr);
    assert!(again.status.success() && told.contains("1 passed"), "{told}");
    true
}

#[test]
fn claude_at_an_address_from_the_environment_is_told_and_is_not_led_elsewhere() {
    let elsewhere = Server::start(|_| (200, json!({ "data": [] }).to_string()));
    let server = redirecting_to(&elsewhere.address);
    let variables = [("ANTHROPIC_BASE_URL", server.address.as_str()), ("ANTHROPIC_API_KEY", "sk-test")];
    let test = "claude_at_an_address_from_the_environment_is_told_and_is_not_led_elsewhere";
    if runs_again_with(test, &variables) {
        assert!(!server.requests.lock().unwrap().is_empty());
        assert!(elsewhere.requests.lock().unwrap().is_empty());
        return;
    }
    let place = std::env::var("ANTHROPIC_BASE_URL").unwrap().replace("http://", "");
    for agent in [Agent::Claude, Agent::ClaudeApi] {
        let preferences = Preferences::default();
        assert_eq!(Destination::of(agent, None, &preferences).to_string(), format!("goes to {place}"));
        assert_eq!(agent.hears_as(None), Some(format!("{} {place}", agent.id())));
        let at_work = Models { place: Some("api.anthropic.com".to_owned()), ..Models::default() };
        let really = if agent == Agent::ClaudeApi { "Anthropic" } else { &place };
        assert_eq!(
            Destination::of(agent, Some(&at_work), &preferences).to_string(),
            format!("goes to {really}")
        );
    }
    let stage = Stage::open(Agent::ClaudeApi, "", None);
    let report = format!("{:?}", stage.next());
    assert!(report.contains(&place) && report.contains("answered with another address"), "{report}");
}

#[test]
fn a_server_that_numbers_a_call_far_too_high_is_not_followed() {
    let server = Server::start(|request| match request.path.as_str() {
        "/v1/chat/completions" if !has_results(request) => events(&[json!({ "choices": [{
            "delta": { "tool_calls": [
                { "index": 5_000_000, "function": { "name": "add", "arguments": "{\"lines\":[\"Call Anna\"]}" } },
            ] },
            "finish_reason": "tool_calls",
        }] })]),
        _ => open_ai(request),
    });
    let stage = Stage::open(Agent::Api, &format!("{}/v1", server.address), Some("right"));
    stage.models();
    assert_eq!(stage.ask("Add a task").1, Report::Finished(Ending::Done));
    assert_eq!(stage.saved_entries(), 0);
}

#[test]
fn an_answer_that_does_not_end_is_stopped() {
    const MUCH: usize = 9 * 1024 * 1024;
    let one_line = || (200, "x".repeat(MUCH));
    let many_lines = || {
        let part = json!({ "choices": [{ "delta": { "content": "long ".repeat(200_000) } }] });
        events(&vec![part; 9])
    };
    let answers: [fn() -> Answer; 2] = [one_line, many_lines];
    for answer in answers {
        let server = Server::start(move |request| match request.path.as_str() {
            "/v1/chat/completions" => answer(),
            _ => open_ai(request),
        });
        let stage = Stage::open(Agent::Api, &format!("{}/v1", server.address), Some("right"));
        stage.models();
        let report = stage.ask("Tell me").1;
        assert!(format!("{report:?}").contains("did not end, so Life stopped it"), "{report:?}");
    }
    let server = Server::start(|_| (200, format!("{{\"data\":[{{\"id\":\"{}\"}}]}}", "x".repeat(MUCH))));
    let stage = Stage::open(Agent::Api, &format!("{}/v1", server.address), Some("right"));
    let report = format!("{:?}", stage.next());
    assert!(report.contains("answered in an unknown way"), "{}", &report[..report.len().min(300)]);
}
