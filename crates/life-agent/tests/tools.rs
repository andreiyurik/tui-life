use jiff::ToSpan;
use life_agent::desk::{Desk, Note};
use life_agent::on_this_computer::OnThisComputer;
use life_agent::server::serve;
use life_core::caller::Caller;
use life_core::location::Location;
use life_core::{Author, Change, Snapshot, Store, demo, fields, short};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::outside::{Client, save_while_small};
use life_tools::person::Answer;
use life_tools::tools::{TOOLS, Tools};
use serde_json::{Value, json};
use std::io::{self, Write};
use std::sync::{Arc, Mutex, mpsc};
use tempfile::TempDir;

struct Home {
    folder: TempDir,
    tools: Tools,
}

fn home() -> Home {
    home_on(jiff::Zoned::now().date())
}

fn home_on(today: jiff::civil::Date) -> Home {
    let folder = tempfile::tempdir().unwrap();
    let mut store = Store::open(folder.path(), "desktop").unwrap();
    demo::fill(&mut store, today).unwrap();
    let location = Location { root: folder.path().to_owned(), device: "desktop".to_owned() };
    Home { folder, tools: Tools::at(location) }
}

impl Home {
    fn tools_at(&self, clock: fn() -> jiff::Zoned) -> Tools {
        let location = Location { root: self.folder.path().to_owned(), device: "desktop".to_owned() };
        Tools::at(location).with_clock(clock)
    }

    fn store(&self) -> Store {
        Store::open(self.folder.path(), "desktop").unwrap()
    }

    fn count(&self, kind: &str) -> usize {
        self.store().records(kind).count()
    }

    fn answering(answer: Answer) -> (Self, Desk, mpsc::Receiver<Note>) {
        let mut home = home();
        let (notes, inbox) = mpsc::channel();
        let desk = Desk::open(move |note, reply| {
            if matches!(note, Note::Asks { .. }) {
                reply.send(&answer).unwrap();
            }
            notes.send(note).unwrap();
        })
        .unwrap();
        desk.work_for(Some("one"));
        home.tools = home.tools.with_desk(desk.socket());
        (home, desk, inbox)
    }
}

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

fn exchange(tools: Tools, messages: &[Value]) -> Vec<Value> {
    let input: String = messages.iter().map(|message| format!("{message}\n")).collect();
    let paper = Paper::default();
    serve(input.as_bytes(), paper.clone(), tools).unwrap();
    let written = String::from_utf8(paper.0.lock().unwrap().clone()).unwrap();
    let mut answers: Vec<Value> = written.lines().map(|line| serde_json::from_str(line).unwrap()).collect();
    answers.sort_by_key(|answer| answer["id"].as_u64());
    answers
}

#[test]
fn the_server_introduces_itself_lists_tools_and_answers_every_request_once() {
    let answers = exchange(
        home().tools,
        &[
            json!({ "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }),
            json!({ "method": "notifications/initialized" }),
            json!({ "id": 2, "method": "tools/list" }),
            json!({ "id": 3, "method": "tools/call", "params": { "name": "today", "arguments": {} } }),
            json!({ "id": 4, "method": "tools/call", "params": { "name": "shell", "arguments": {} } }),
            json!({ "id": 5, "method": "resources/list" }),
        ],
    );
    assert_eq!(answers.len(), 5);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(answers[1]["result"]["tools"].as_array().unwrap().len(), home().tools.offered().count());
    assert_eq!(answers[2]["result"]["isError"], false);
    assert_eq!(answers[3]["result"]["isError"], true);
    assert_eq!(answers[4]["error"]["code"], -32601);
}

#[test]
fn small_additions_are_saved_as_the_agents_and_can_be_taken_back() {
    let home = home();
    let before = home.count("entry");
    let told = home.tools.call("add", &json!({ "lines": ["Call Anna", "Buy milk"] })).unwrap();
    assert!(told.starts_with("Saved:\n- New task: Call Anna"), "{told}");
    assert_eq!(home.count("entry"), before + 2);
    assert_eq!(home.store().next_undo().unwrap().0, Author::Llm);
    let word = told.lines().last().unwrap().strip_prefix("Undo: ").unwrap();
    home.tools.call("undo", &json!({ "change": word })).unwrap();
    assert_eq!(home.count("entry"), before);
}

#[test]
fn many_small_changes_of_one_app_wait_for_a_yes_within_ten_minutes() {
    let home = home();
    let add = |by: &str, call: usize, count: usize| {
        let lines: Vec<String> =
            (0..count).map(|number| format!("Call number {call} task {number}")).collect();
        home.tools.call_by(Client::named(by), "add", &json!({ "lines": lines })).unwrap()
    };
    let before = home.count("entry");
    for call in 0..3 {
        assert!(add("one app", call, 4).starts_with("Saved"));
    }
    assert!(add("one app", 3, 1).starts_with("Waits for the person"));
    assert!(add("another app", 4, 12).starts_with("Saved"));
    assert_eq!(home.count("entry"), before + 24);
    home.tools
        .call_by(Client::named("another app"), "undo", &json!({ "change": home.store().undo_word() }))
        .unwrap();
    assert!(add("another app", 5, 12).starts_with("Saved"));
}

#[test]
fn a_change_at_midnight_is_counted_by_one_day_and_is_answered() {
    let folder = tempfile::tempdir().unwrap();
    let (ends, begins) = (jiff::civil::date(2026, 12, 27), jiff::civil::date(2026, 12, 28));
    let star = |text: String, day: jiff::civil::Date, is_top: bool| {
        fields! { "type": "task", "state": "open", "text": text, "day": day, "top": is_top }
    };
    let mut store = Store::open(folder.path(), "desktop").unwrap();
    store.commit(Author::Me, vec![Change::create("entry", star("Before".to_owned(), ends, true))]).unwrap();
    let location = Location { root: folder.path().to_owned(), device: "desktop".to_owned() };
    let just_after_midnight = move || begins.at(0, 30, 0, 0).in_tz("Pacific/Kiritimati").unwrap();
    let tools = Tools::at(location).with_clock(just_after_midnight);
    let new = |at: usize| json!({ "do": "set", "kind": "entry", "fields": star(format!("Task {at}"), begins, at == 0) });
    let given = json!({ "changes": (0..12).map(new).collect::<Vec<_>>() });
    let (answers, answered) = mpsc::channel();
    std::thread::spawn(move || answers.send(tools.call("change", &given)));
    let told = answered.recv_timeout(std::time::Duration::from_secs(20)).expect("no answer").unwrap();
    assert!(told.starts_with("Waits for the person"), "{told}");
}

#[test]
fn what_an_app_saved_more_than_ten_minutes_ago_leaves_room_again() {
    let folder = tempfile::tempdir().unwrap();
    let store = || Store::open(folder.path(), "desktop").unwrap();
    let notes = |count: usize| -> Vec<Change> {
        let note = |number| fields! { "type": "note", "state": "open", "text": format!("Note {number}") };
        (0..count).map(|number| Change::create("entry", note(number))).collect()
    };
    let client = Client::named("one app");
    let save_at = |clock: fn() -> jiff::Timestamp| {
        let mut store = store().with_clock(clock);
        store.commit_from(Author::Llm, Some(client.origin()), |_| Ok(notes(12))).unwrap();
    };
    save_at(|| jiff::Timestamp::now() - jiff::SignedDuration::from_mins(11));
    assert_eq!(client.saved_without_a_yes(&store()), 0);
    let saves =
        |count: usize| save_while_small(&mut store(), &notes(count), client, || Ok(())).unwrap().is_some();
    assert!(!saves(13));
    save_at(|| jiff::Timestamp::now() - jiff::SignedDuration::from_mins(9));
    assert_eq!(client.saved_without_a_yes(&store()), 12);
    assert!(!saves(1));
}

#[test]
fn a_refused_line_is_told_beside_what_was_saved_and_the_last_star_wins() {
    let home = home();
    let lines = json!({ "lines": ["! Call Anna", "neck 6j", "! Buy milk"] });
    let told = home.tools.call("add", &lines).unwrap();
    assert!(told.contains("Buy milk") && told.contains("\"neck 6j\" was not saved. "), "{told}");
    let store = home.store();
    let is_starred = |text: &str| {
        let entry = store.records("entry").find(|record| record.fields["text"] == text).unwrap();
        entry.fields.get("top") == Some(&json!(true))
    };
    assert!(is_starred("Buy milk") && !is_starred("Call Anna"));
    let problem = home.tools.call("add", &json!({ "lines": ["neck 6j"] })).unwrap_err();
    assert!(problem.contains("was not saved"), "{problem}");
}

#[test]
fn without_a_window_a_big_change_waits_in_a_file_and_nothing_is_saved() {
    let home = home();
    let (before, entries) = (home.count("transaction"), home.count("entry"));
    let told =
        home.tools.call_by(Client::named("an app"), "add", &json!({ "lines": ["coffee 4 usd"] })).unwrap();
    assert!(told.starts_with("Waits for the person, nothing is saved yet (waiting "), "{told}");
    assert!(told.contains("New expense: coffee, 4 USD") && told.contains("(will be ref "), "{told}");
    assert_eq!(home.count("transaction"), before);
    let waiting = home.tools.call("waiting", &json!({})).unwrap();
    assert!(waiting.contains(": still waits, asked just now\n- New expense: coffee, 4 USD"), "{waiting}");
    let context = home.tools.call("context", &json!({})).unwrap();
    assert!(context.contains("1 about money") && context.contains("In full: waiting ref="), "{context}");
    assert!(!context.contains("coffee, 4 USD"), "{context}");
    let gone = home.tools_at(jiff::Zoned::now).with_desk("/nowhere/desk".into());
    for line in ["tea 4 usd", "Buy tea"] {
        let problem = gone.call("add", &json!({ "lines": [line] })).unwrap_err();
        assert!(problem.contains("is gone, and without it nothing is saved"), "{problem}");
    }
    assert_eq!((home.count("transaction"), home.count("entry")), (before, entries));
}

#[test]
fn a_refusal_is_told_with_the_persons_words_and_saves_nothing() {
    let (home, _desk, notes) = Home::answering(Answer::Refused("it was 5".to_owned()));
    let before = home.count("transaction");
    let problem = home.tools.call("add", &json!({ "lines": ["coffee 4 usd"] })).unwrap_err();
    assert!(problem.contains("They say: it was 5"), "{problem}");
    assert_eq!(home.count("transaction"), before);
    let Note::Asks { shown, .. } = notes.recv().unwrap() else { panic!("the desk was not asked") };
    assert!(shown[0].in_one_line().contains("coffee, 4 USD"), "{shown:?}");
}

#[test]
fn the_agent_cannot_take_back_what_the_person_did_or_approved() {
    let home = home();
    let account = home.store().records("account").next().unwrap().reference.clone();
    let expense = json!({ "do": "set", "kind": "transaction", "fields": {
        "type": "expense", "text": "coffee", "amount": "4", "currency": "USD", "day": "2026-12-27", "account": account,
    }});
    for (author, reason) in [(Author::Llm, "The person"), (Author::Me, "made by the person")] {
        let change = life_core::Change::from_json(expense.clone()).unwrap();
        home.store().commit(author, vec![change]).unwrap();
        let before = home.count("transaction");
        let problem = home.tools.call("undo", &json!({ "change": home.store().undo_word() })).unwrap_err();
        assert!(problem.contains(reason), "{problem}");
        assert_eq!(home.count("transaction"), before);
    }
}

#[test]
fn wrong_requests_are_explained_and_save_nothing() {
    let home = home();
    for (tool, given, reason) in [
        ("show", json!({ "area": "weather" }), "unknown area"),
        ("show", json!({ "area": "journal", "day": "friday" }), "2026-12-27"),
        ("list", json!({ "kind": "dream" }), "unknown kind"),
        ("add", json!({ "lines": [] }), "nothing to save"),
        ("add", json!({ "lines": ["Call", ""] }), "needs text"),
        (
            "change",
            json!({ "changes": [{ "do": "set", "kind": "entry", "ref": "nobody", "fields": { "day": 5 } }] }),
            "day",
        ),
        ("change", json!({ "changes": [{ "do": "burn", "kind": "entry" }] }), "burn"),
    ] {
        let problem = home.tools.call(tool, &given).unwrap_err();
        assert!(problem.contains(reason), "{tool} {given}: {problem}");
    }
    assert_eq!(home.store().next_undo().map(|(by, _)| by), Some(Author::Me));
}

#[test]
fn a_repeating_task_is_finished_once_and_its_rule_is_explained_when_it_is_wrong() {
    let home = home();
    let today = jiff::Zoned::now().date();
    let change = |reference: &str, fields: Value| {
        let change = json!({ "do": "set", "kind": "entry", "ref": reference, "fields": fields });
        home.tools.call("change", &json!({ "changes": [change] }))
    };
    let task =
        json!({ "type": "task", "text": "Stretch", "state": "open", "day": today, "repeat": "every day" });
    let told = change("stretch", task).unwrap();
    assert!(told.contains("New task: Stretch") && told.contains("every day"), "{told}");
    let told = change("stretch", json!({ "state": "done" })).unwrap();
    assert!(told.contains("Task Stretch on ") && told.contains("state open → done"), "{told}");
    assert!(told.contains(&format!("(ref stretch/{today})")) && told.contains("(ref stretch)"), "{told}");
    let store = home.store();
    assert_eq!(store.record("entry", &format!("stretch/{today}")).unwrap().fields["state"], "done");
    assert_eq!(store.record("entry", "stretch").unwrap().fields["state"], "open");
    let problem = change("stretch", json!({ "repeat": "now and then" })).unwrap_err();
    assert!(problem.contains("every 2 weeks") && problem.contains("repeat"), "{problem}");
}

#[test]
fn one_list_is_shown_in_its_groups_and_an_unknown_one_is_explained() {
    let home = home();
    let show = |which: &str| home.tools.call("show", &json!({ "area": "tasks", "which": which }));
    let work = show("~work").unwrap();
    assert!(work.starts_with("# Tasks, Work\n") && work.contains("\n## Clients\n"), "{work}");
    assert!(work.contains("show area=tasks which=\"~work all\"") && !work.contains("life show"), "{work}");
    assert!(show("~nothing").unwrap_err().contains("a list like ~work"));
    let all = show("").unwrap();
    assert!(all.starts_with("# Open tasks\n") && all.contains("Lists: Work "), "{all}");
}

#[test]
fn some_days_are_shown_with_their_free_time() {
    let home = home();
    let show = |which: &str| home.tools.call("show", &json!({ "area": "calendar", "which": which }));
    let tomorrow = jiff::Zoned::now().date().tomorrow().unwrap();
    let days = show(&format!("{tomorrow}..{}", tomorrow.tomorrow().unwrap())).unwrap();
    for part in [
        "Planning with Olga",
        "Order the test prints",
        "Call with the bank",
        "07:00 to 11:00",
        "15:30 to 21:00",
    ] {
        assert!(days.contains(part), "{part} is missing in\n{days}");
    }
    assert_eq!(days.matches("\n## ").count(), 2, "{days}");
    assert!(show("whenever").unwrap_err().contains("mon..fri"));
}

#[test]
fn focus_time_can_be_read_and_added_and_nothing_else_is_offered_for_the_timer() {
    let home = home();
    let show = |which: &str| home.tools.call("show", &json!({ "area": "focus", "which": which }));
    assert!(show("year").unwrap().contains("Work"));
    assert!(show("whenever").unwrap_err().contains("last week"));
    let said = home.tools.call("add", &json!({ "lines": ["focus 45m Book the dentist"] })).unwrap();
    assert!(said.contains("Book the dentist") && said.contains("45 min"), "{said}");
    assert!(show("today").unwrap().contains("Book the dentist"));
    assert!(TOOLS.iter().all(|tool| !tool.name.contains("timer")));
}

#[test]
fn everything_is_found_by_words_with_its_ref() {
    let home = home();
    let found = home.tools.call("find", &json!({ "words": "pricing page" })).unwrap();
    let first = found.lines().next().unwrap();
    assert!(
        first.starts_with("Finish the pricing page: task") && first.ends_with("(entry pricing-page)"),
        "{found}"
    );
    let few = home.tools.call("find", &json!({ "words": "a", "limit": 2 })).unwrap();
    assert!(few.lines().last().unwrap().ends_with(" more, add a word to see less"), "{few}");
    assert!(home.tools.call("find", &json!({})).unwrap_err().contains("needs words"));
}

#[test]
fn a_filter_is_made_at_once_shown_by_name_and_changed_only_with_consent() {
    let home = home();
    let fields = json!({ "title": "Late work", "lists": ["work"], "dates": ["late", "today"] });
    let made = home.tools.call(
        "change",
        &json!({ "changes": [{ "do": "set", "kind": "filter", "ref": "late-work", "fields": fields }] }),
    );
    assert!(made.is_ok(), "{made:?}");
    let shown = home.tools.call("show", &json!({ "area": "tasks", "which": "late work" })).unwrap();
    assert!(shown.contains("Finish the pricing page") && !shown.contains("Back up the photos"), "{shown}");
    let fields = json!({ "dates": ["no date"] });
    let changed = home.tools.call(
        "change",
        &json!({ "changes": [{ "do": "set", "kind": "filter", "ref": "late-work", "fields": fields }] }),
    );
    assert!(changed.unwrap().starts_with("Waits for the person"));
    let kept = home.store().record("filter", "late-work").cloned().unwrap();
    assert_eq!(kept.fields["dates"], json!(["late", "today"]));
}

#[test]
fn the_assistant_reads_the_same_brief_as_the_command() {
    let home = home();
    let show = |which: &str| home.tools.call("show", &json!({ "area": "project", "which": which }));
    let today = jiff::Zoned::now().date();
    let seen = Snapshot::of(&home.store(), today, today);
    for which in ["work", "Work all"] {
        let of_the_command = short::told(&seen, "project", Some(which), Caller::Command).unwrap();
        assert!(of_the_command.contains("a goal about money") && !of_the_command.contains("12 000"));
        let of_the_command =
            of_the_command.replace("life show project work all", "show area=project which=\"work all\"");
        let of_the_command =
            of_the_command.replace("life show tasks ~work done", "show area=tasks which=\"~work done\"");
        assert_eq!(show(which).unwrap(), of_the_command);
    }
    assert!(show("wrok").unwrap_err().contains("use one of Work, Home"));
}

#[test]
fn a_brief_of_a_large_project_stays_under_five_thousand_characters() {
    const LAST_DAY_OF_THE_YEAR: jiff::civil::Date = jiff::civil::date(2026, 12, 31);
    let home = home_on(LAST_DAY_OF_THE_YEAR);
    let tools = home.tools_at(|| LAST_DAY_OF_THE_YEAR.at(12, 0, 0, 0).in_tz("UTC").unwrap());
    let mut store = home.store();
    let task = |at: usize, state: &str| {
        let day = jiff::civil::date(2026, 1, 1).saturating_add((at as i64 % 300).days());
        Change::create(
            "entry",
            fields! {
                "type": "task", "text": format!("Prepare the page about prices, part {at}"), "state": state,
                "list": "work", "section": "Website", "day": day, "priority": "medium",
                "details": "Ask Olga for the numbers of the last month and compare them.\n".repeat(4),
            },
        )
    };
    let note = |at: usize| {
        let tags = [["decision"], ["fact"], ["idea"]][at % 3];
        let text = format!("What we agreed about the prices and the text, number {at}");
        let day = "2026-11-02";
        let fields = fields! { "type": "note", "text": text, "state": "open", "day": day, "list": "work", "tags": tags };
        Change::create("entry", fields)
    };
    let open = (0..54).map(|at| task(at, "open"));
    let changes = open.chain((0..1100).map(|at| task(at, "done"))).chain((0..30).map(note)).collect();
    store.commit(Author::Me, changes).unwrap();
    let told = tools.call("show", &json!({ "area": "project", "which": "work" })).unwrap();
    assert!((2000..5000).contains(&told.chars().count()), "{} characters\n{told}", told.chars().count());
    let tasks = tools.call("show", &json!({ "area": "tasks", "which": "~work" })).unwrap();
    assert!(tasks.contains("1111 done") && tasks.chars().count() < 4_000, "{tasks}");
}

#[test]
fn marks_of_direction_in_a_title_reach_no_agent_as_they_are() {
    let home = home();
    let title = "Evil \u{202e} title";
    let task = json!({ "do": "set", "kind": "entry", "ref": "evil", "fields": {
        "type": "task", "text": title, "state": "open",
    }});
    let change = life_core::Change::from_json(task).unwrap();
    home.store().commit(Author::Me, vec![change]).unwrap();
    for (tool, given) in [
        ("list", json!({ "kind": "entry", "text": "Evil" })),
        ("show", json!({ "ref": "evil" })),
        ("find", json!({ "words": "evil" })),
    ] {
        let told = home.tools.call(tool, &given).unwrap();
        assert!(told.contains("Evil") && !told.contains('\u{202e}'), "{tool}: {told}");
    }
}

fn with_secret_links(home: &Home) {
    let link = |on: &str, owner: &str, name: Option<&str>, key: &str| {
        let mut fields = fields! { "url": format!("https://docs.example.com/d/SECRETKEY{key}?token=1") };
        fields.insert(on.to_owned(), json!(owner));
        fields.extend(name.map(|name| ("name".to_owned(), json!(name))));
        Change::set("link", key, fields)
    };
    let goal = home.store().records("big_goal").next().unwrap().reference.clone();
    let links = vec![
        link("list", "work", None, "one"),
        link("list", "work", Some("Plan"), "two"),
        link("big_goal", &goal, None, "three"),
    ];
    home.store().commit(Author::Me, links).unwrap();
}

fn every_call(tool: &str) -> Vec<Value> {
    match tool {
        "context" => vec![json!({}), json!({ "size": "large", "with": ["money", "health"] })],
        "show" => {
            let areas = life_core::exchange::AREAS.iter().map(|area| json!({ "area": area }));
            let which = areas.clone().map(|area| json!({ "area": area["area"], "which": "all" }));
            let refs = ["one", "two", "three", "work"].map(|reference| json!({ "ref": reference }));
            let project = json!({ "area": "project", "which": "work" });
            areas.chain(which).chain(refs).chain([project]).collect()
        }
        "find" => ["docs", "plan", "secretkey", "token"].map(|words| json!({ "words": words })).into(),
        "list" => vec![
            json!({ "kind": "link" }),
            json!({ "kind": "link", "text": "secretkey" }),
            json!({ "kind": "big_goal" }),
        ],
        "schema" => vec![json!({ "kind": "link" })],
        "open_page" => vec![json!({ "page": "projects", "ref": "one" }), json!({ "page": "secretkey" })],
        "guide" => vec![json!({}), json!({ "topic": "projects" })],
        "add" => vec![json!({ "lines": ["Look at the plan"] })],
        "change" => vec![
            json!({ "changes": [{ "do": "set", "kind": "link", "ref": "one", "fields": { "name": "X" } }] }),
            json!({ "changes": [{ "do": "set", "kind": "link", "ref": "two", "fields": { "url": "https://a.example" } }] }),
            json!({ "changes": [{ "do": "set", "kind": "link", "ref": "two", "fields": { "url": "wrong" } }] }),
            json!({ "changes": [{ "do": "drop", "kind": "link", "ref": "three" }] }),
        ],
        "undo" => vec![json!({}), json!({ "change": "word" })],
        "waiting" => vec![json!({}), json!({ "ref": "nothing" })],
        other => panic!("say how {other} is asked, it may tell an address"),
    }
}

#[test]
fn must_1_no_tool_tells_an_assistant_the_address_of_a_link() {
    let outside = home();
    let (agreed, _desk, notes) = Home::answering(Answer::Saved(vec!["one".to_owned()]));
    let (refused, _other_desk, _inbox) = Home::answering(Answer::Refused("not now".to_owned()));
    for home in [&outside, &agreed, &refused] {
        with_secret_links(home);
        for tool in home.tools.offered() {
            for given in every_call(tool.name) {
                let told = home.tools.call(tool.name, &given);
                let text = format!("{told:?}");
                assert!(!text.contains("SECRETKEY") && !text.contains("token=1"), "{}: {text}", tool.name);
                let finds = given["text"] == "secretkey" || given["words"] == "secretkey";
                assert!(!finds || !text.contains("example"), "{}: {text}", tool.name);
            }
        }
    }
    let waiting = outside.tools.call("waiting", &json!({})).unwrap();
    assert!(waiting.contains("docs.example.com"), "{waiting}");
    let shown = notes.try_iter().filter_map(|note| match note {
        Note::Asks { shown, .. } => {
            Some(shown.iter().map(BeforeAndAfter::in_one_line).collect::<Vec<_>>().join("\n"))
        }
        _ => None,
    });
    assert!(shown.collect::<String>().contains("SECRETKEYone"), "the person sees the whole address");
}
