use jiff::ToSpan;
use jiff::civil::Date;
use life_agent::tools::Tools;
use life_core::caller::Caller;
use life_core::context::{Asked, Context};
use life_core::location::Location;
use life_core::short::{self, record};
use life_core::{Author, Change, Snapshot, Store, demo, exchange, fields};
use serde_json::{Value, json};
use std::collections::{BTreeSet, VecDeque};
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

const AREAS: [&str; 17] = [
    "tasks",
    "projects",
    "board",
    "matrix",
    "timeline",
    "goals",
    "habits",
    "countdowns",
    "health",
    "money",
    "library",
    "review",
    "journal",
    "calendar",
    "focus",
    "statistics",
    "needs",
];
const TASK_FORMS: [&str; 12] = [
    "today",
    "today all",
    "tomorrow",
    "next",
    "inbox",
    "done",
    "done all",
    "~work",
    "~work all",
    "~work done",
    "~work done all",
    "#calls",
];
const LONG: &str = "Write to everyone who asked about the prices of the new pages and tell them in a few plain \
                    words what changed, why it changed, when it starts and whom they can ask about it";
const DAYS: i64 = 3 * 365;
const MOST_LETTERS: usize = 4_000;
const MOST_LETTERS_OF_A_PROJECT: usize = 6_000;
const MOST_LETTERS_OF_ALL: usize = 16_000;
const HINTS_FOLLOWED_DEEP: usize = 2;

fn today() -> Date {
    jiff::Zoned::now().date()
}

fn demo_folder() -> TempDir {
    let folder = TempDir::new().unwrap();
    demo::fill(&mut Store::open(folder.path(), "desktop").unwrap(), today()).unwrap();
    folder
}

fn three_years() -> TempDir {
    let folder = demo_folder();
    let mut changes = Vec::new();
    for number in 0..40 {
        let title = format!("Plan number {number}");
        changes.push(Change::set(
            "list",
            format!("plan-{number}"),
            fields! { "title": title, "state": "active" },
        ));
    }
    for ago in 0..DAYS {
        let day = today().saturating_sub(ago.days());
        let ahead = today().saturating_add((ago % 300).days());
        let list = if ago % 3 == 0 { "work".to_owned() } else { format!("plan-{}", ago % 40) };
        let text = format!("{ago} {LONG}");
        let words = format!("{LONG}. {LONG}. {LONG}");
        for (state, at) in [("done", day), ("done", day), ("open", ahead)] {
            changes.push(Change::create(
                "entry",
                fields! { "type": "task", "text": text, "state": state, "day": at, "list": list,
                "details": words, "tags": ["calls", "a-long-tag-of-this-plan"], "priority": "high" },
            ));
        }
        changes.push(Change::create(
            "entry",
            fields! { "type": "note", "text": text, "state": "open", "day": day, "list": list, "tags": ["decision"] },
        ));
        changes.push(Change::create(
            "transaction",
            fields! { "type": "expense", "text": text, "amount": "4.20", "currency": "USD", "day": day,
            "category": format!("category-{}", ago % 50) },
        ));
        for name in ["weight", "waist"] {
            let reference = format!("{name}/{day}");
            changes.push(Change::set(
                "measure",
                reference,
                fields! { "name": name, "day": day, "value": 80, "unit": "kg" },
            ));
        }
        if ago % 5 == 0 {
            let title = format!("Book {ago} {LONG}");
            changes.push(Change::create(
                "item",
                fields! { "type": "book", "title": title, "state": "done", "added": day, "finished": day, "takeaway": words },
            ));
        }
        if ago % 30 == 0 {
            changes.push(Change::create(
                "goal",
                fields! { "title": text, "measure": format!("pages-{ago}"), "start": 0, "target": 100,
                "begin": day, "due": ahead.saturating_add(9.days()), "state": "active", "plan": words },
            ));
            changes.push(Change::create(
                "habit",
                fields! { "title": text, "per_week": 3, "since": day, "state": "active" },
            ));
            changes.push(Change::create(
                "countdown",
                fields! { "title": text, "day": ahead, "type": "day", "state": "active" },
            ));
        }
    }
    let mut store = Store::open(folder.path(), "desktop").unwrap();
    store.commit(Author::Me, changes).unwrap();
    folder
}

fn words_of(told: &str) -> Vec<String> {
    let mut words = vec![String::new()];
    let mut is_quoted = false;
    for letter in told.chars() {
        match letter {
            '"' => is_quoted = !is_quoted,
            ' ' if !is_quoted => words.push(String::new()),
            _ => words.last_mut().unwrap().push(letter),
        }
    }
    words.retain(|word| !word.is_empty());
    words
}

fn hint_at(told: &str) -> &str {
    let mut is_quoted = false;
    let ends = |(at, letter): (usize, char)| {
        is_quoted ^= letter == '"';
        let next = told[at + letter.len_utf8()..].chars().next();
        let is_last = next.is_none_or(char::is_whitespace);
        let is_a_stop = letter == ')' || (",.;:".contains(letter) && is_last);
        (!is_quoted && (letter == '\n' || letter == '(' || is_a_stop)).then_some(at)
    };
    let end = told.char_indices().find_map(ends).unwrap_or(told.len());
    told[..end].trim_end()
}

fn commands_in(answer: &str) -> Vec<String> {
    let starts = answer.match_indices("life ").filter(|(at, _)| {
        let is_a_word = answer[..*at].chars().next_back().is_none_or(|before| " \n(".contains(before));
        let next = answer[at + 5..].split_whitespace().next().unwrap_or_default();
        is_a_word && ["show", "find", "context", "list", "guide", "waiting"].contains(&next)
    });
    starts.map(|(at, _)| hint_at(&answer[at + 5..]).to_owned()).collect()
}

fn most_letters(call: &str) -> usize {
    match call {
        _ if call.ends_with("--json") => usize::MAX,
        _ if ["all", "all\"", "large"].iter().any(|word| call.ends_with(word)) => MOST_LETTERS_OF_ALL,
        _ if call.contains("money health") || call.starts_with("list ") => MOST_LETTERS_OF_ALL,
        _ if call.starts_with("show project ") || call.starts_with("context") => MOST_LETTERS_OF_A_PROJECT,
        _ => MOST_LETTERS,
    }
}

fn shape(call: &str) -> String {
    let call = call.replace('"', "");
    let words = call.split(' ').map(|word| {
        let is_a_ref = word.chars().any(|letter| letter.is_ascii_digit());
        if is_a_ref { "#" } else { word }
    });
    words.collect::<Vec<_>>().join(" ")
}

fn answer_of(folder: &Path, call: &str) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_life"))
        .args(words_of(call))
        .env("LIFE_DIR", folder)
        .env("LIFE_DEVICE", "desktop")
        .env("XDG_STATE_HOME", folder.join("state"))
        .env("XDG_DATA_HOME", folder.join("share"))
        .output()
        .unwrap();
    assert!(output.status.success(), "life {call}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap()
}

struct Life {
    folder: TempDir,
    store: Store,
    snapshot: Snapshot,
    starts_the_program: bool,
}

impl Life {
    fn of(folder: TempDir, starts_the_program: bool) -> Self {
        let store = Store::open(folder.path(), "desktop").unwrap();
        let snapshot = Snapshot::of(&store, today(), today());
        Self { folder, store, snapshot, starts_the_program }
    }

    fn told(&self, call: &str) -> String {
        let words = words_of(call);
        let words: Vec<&str> = words.iter().map(String::as_str).collect();
        let Self { store, snapshot, .. } = self;
        let caller = Caller::Command;
        let told = match words.as_slice() {
            [.., "--json"] => Ok(answer_of(self.folder.path(), call)),
            _ if self.starts_the_program => Ok(answer_of(self.folder.path(), call)),
            ["show", area, which @ ..] => {
                let which = (!which.is_empty()).then(|| which.join(" "));
                match exchange::asks_for_a_record(area, which.as_deref()) {
                    Some((kind, reference)) => {
                        record::told(store, snapshot, kind, reference).ok_or("no record".to_owned())
                    }
                    None => short::told(snapshot, area, which.as_deref(), caller),
                }
            }
            ["find", words @ ..] => {
                Ok(exchange::find(store, snapshot, &words.join(" "), 30).told(today(), caller))
            }
            ["context", asked @ ..] => {
                let now = jiff::Zoned::now().datetime();
                let context = |asked| Context::of(snapshot, now, &[], asked, caller).markdown();
                Asked::read(asked.iter().copied()).map(context)
            }
            _ => Ok(answer_of(self.folder.path(), call)),
        };
        told.unwrap_or_else(|problem| panic!("life {call}: {problem}"))
    }

    fn hints_of(&self, call: &str) -> Vec<String> {
        let answer = self.told(call);
        let (letters, most) = (answer.chars().count(), most_letters(call));
        assert!(letters <= most, "life {call}: {letters} letters, not {most}");
        if call.starts_with("guide") {
            return Vec::new();
        }
        commands_in(&answer).into_iter().map(|hint| hint.replace("<words>", "pricing")).collect()
    }

    fn follow_every_hint(&self) -> usize {
        let areas = AREAS.iter().flat_map(|area| [format!("show {area}"), format!("show {area} all")]);
        let tasks = TASK_FORMS.iter().map(|form| format!("show tasks {form}"));
        let others = [
            "context",
            "context large",
            "context money health",
            "show project work",
            "show project work all",
            "find pricing",
            "find a",
            "waiting",
        ];
        let mut waiting: Vec<String> =
            areas.chain(tasks).chain(others.into_iter().map(str::to_owned)).collect();
        let mut seen = BTreeSet::new();
        for depth in 0..=HINTS_FOLLOWED_DEEP {
            waiting.retain(|call| seen.insert(shape(call)));
            let hints = waiting.iter().flat_map(|call| self.hints_of(call)).collect();
            waiting = if depth < HINTS_FOLLOWED_DEEP { hints } else { Vec::new() };
        }
        seen.len()
    }
}

#[test]
fn must_3_every_hint_of_the_demo_leads_to_a_short_answer() {
    assert!(Life::of(demo_folder(), true).follow_every_hint() > 60);
}

#[test]
fn must_3_and_d_every_answer_and_hint_of_three_years_is_short() {
    assert!(Life::of(three_years(), false).follow_every_hint() > 60);
}

fn tool_call_in(told: &str) -> Option<(&str, Value)> {
    let words = words_of(told);
    let mut given = json!({});
    let (tool, parts) = words.split_first()?;
    for part in parts {
        let (name, value) = part.split_once('=')?;
        given[name] = match name {
            "with" => return None,
            _ => json!(value),
        };
    }
    let tool = ["show", "find", "context", "guide", "waiting"].into_iter().find(|known| known == tool)?;
    Some((tool, given))
}

#[test]
fn must_3_and_d_every_answer_and_hint_of_the_tools_is_short_too() {
    let folder = three_years();
    let location = Location { root: folder.path().to_owned(), device: "desktop".to_owned() };
    let tools = Tools::at(location);
    let areas =
        AREAS.iter().flat_map(|area| [format!("show area={area}"), format!("show area={area} which=all")]);
    let tasks = TASK_FORMS.iter().map(|form| format!("show area=tasks which=\"{form}\""));
    let projects = ["work", "work all"].map(|which| format!("show area=project which=\"{which}\""));
    let mut seen = BTreeSet::new();
    let mut waiting: VecDeque<(String, usize)> =
        areas.chain(tasks).chain(projects).map(|call| (call, 0)).collect();
    while let Some((call, depth)) = waiting.pop_front() {
        let Some((tool, given)) = tool_call_in(&call).filter(|_| seen.insert(shape(&call))) else { continue };
        let answer = tools.call(tool, &given).unwrap_or_else(|problem| panic!("{call}: {problem}"));
        let most = match call.contains("area=project ") {
            _ if call.ends_with("all") || call.ends_with("all\"") => MOST_LETTERS_OF_ALL,
            true => MOST_LETTERS_OF_A_PROJECT,
            false => MOST_LETTERS,
        };
        let letters = answer.chars().count();
        assert!(letters <= most, "{call}: {letters} letters, not {most}");
        if depth < HINTS_FOLLOWED_DEEP && tool != "guide" {
            let hints = answer.match_indices("show area=").chain(answer.match_indices("show ref="));
            waiting.extend(hints.map(|(at, _)| (hint_at(&answer[at..]).to_owned(), depth + 1)));
        }
    }
    assert!(seen.len() > 50);
}

#[test]
fn must_d_done_tasks_are_tasks_and_not_only_headings() {
    let folder = three_years();
    for form in ["done", "done all", "~work done"] {
        let answer = answer_of(folder.path(), &format!("show tasks \"{form}\""));
        let count = |start: &str| answer.lines().filter(|line| line.starts_with(start)).count();
        assert!(count("- ") >= 15 && count("- ") > 2 * count("## "), "{form}: {answer}");
    }
}

fn with_a_large_task() -> Life {
    let folder = demo_folder();
    let details: Vec<String> = (0..220).map(|line| format!("Line {line} of the paper")).collect();
    let mut changes = vec![Change::set(
        "entry",
        "large",
        fields! { "type": "task", "text": "Read the paper", "state": "open", "list": "work", "day": today(),
        "priority": "high", "details": details.join("\n") },
    )];
    for step in 0..150 {
        let text = format!("Step {step} of the paper");
        changes.push(Change::set(
            "entry",
            format!("step-{step}"),
            fields! { "type": "task", "text": text, "state": "open", "list": "work", "parent": "large" },
        ));
    }
    Store::open(folder.path(), "desktop").unwrap().commit(Author::Me, changes).unwrap();
    Life::of(folder, false)
}

#[test]
fn must_a_large_record_is_cut_inside_and_says_how_much_is_left_out() {
    let life = with_a_large_task();
    let told = life.told("show large");
    assert!(told.chars().count() <= MOST_LETTERS_OF_ALL && told.lines().count() <= 200, "{told}");
    let shown = told.lines().filter(|line| line.starts_with("  Line ")).count();
    let steps = told.lines().filter(|line| line.starts_with("  - [ ] Step ")).count();
    assert!(shown > 40 && steps > 40, "{told}");
    let all: Vec<String> = (0..220).map(|line| format!("Line {line} of the paper")).collect();
    let letters: usize = all.join("\n").len() - all[..shown].join("\n").len() - 1;
    let of_details = format!("  … left out here: {} lines, {letters} letters", 220 - shown);
    let of_steps = format!("  … left out here: {} subtasks", 150 - steps);
    assert!(told.contains(&of_details) && told.contains(&of_steps), "{told}");
    assert!(told.contains("All of it: life show large --json"), "{told}");
    let json: Value = serde_json::from_str(&answer_of(life.folder.path(), "show large --json")).unwrap();
    assert_eq!(json["records"][0]["details"], all.join("\n"));
}

#[test]
fn a_very_long_line_is_cut_inside_too() {
    let folder = demo_folder();
    let words = "word ".repeat(9_000);
    let task = fields! { "type": "task", "text": "Read", "state": "open", "details": words.trim() };
    let mut store = Store::open(folder.path(), "desktop").unwrap();
    store.commit(Author::Me, vec![Change::set("entry", "long", task)]).unwrap();
    let told = Life::of(folder, false).told("show long");
    assert!(told.contains("- details: word word") && told.contains("- state: open"), "{told}");
    assert!((12_000..=MOST_LETTERS_OF_ALL).contains(&told.chars().count()), "{}", told.chars().count());
    assert!(told.contains("… (left out here: ") && told.contains("life show long --json"));
}

#[test]
fn a_large_task_never_empties_a_page() {
    let life = with_a_large_task();
    let forms = TASK_FORMS.iter().map(|form| format!("show tasks {form}"));
    let areas = AREAS.iter().flat_map(|area| [format!("show {area}"), format!("show {area} all")]);
    let others = ["show board ~work", "show board ~work all", "show project work", "show project work all"];
    let others = others.into_iter().chain(["context", "context large"]).map(str::to_owned);
    for call in forms.chain(areas).chain(others) {
        let told = life.told(&call);
        let letters = told.chars().count();
        assert!(letters <= most_letters(&call), "{call}: {letters}");
    }
    let others_of_work = ["Send the invoice to Acme", "Finish the pricing page"];
    for call in [
        "show tasks ~work",
        "show tasks ~work all",
        "show tasks today",
        "show tasks today all",
        "show board ~work all",
        "show project work",
        "show project work all",
    ] {
        let told = life.told(call);
        assert!(told.contains("Read the paper"), "{call}: {told}");
        assert!(others_of_work.iter().all(|title| told.contains(title)), "{call}: {told}");
    }
    let told = life.told("show tasks ~work all");
    assert!(told.contains("Line 0 of the paper") && told.contains(" letters)"), "{told}");
    assert!(told.contains("Step 0 of the paper") && told.contains("Step 99 of the paper"), "{told}");
}

#[test]
fn all_after_a_ref_tells_the_record_and_a_day_outside_the_series_is_refused() {
    let life = Life::of(demo_folder(), true);
    assert_eq!(life.told("show pricing-page all"), life.told("show pricing-page"));
    assert!(life.told("show work all").contains("## list"));
    let first =
        life.store.record("entry", "water-plants").unwrap().fields["day"].as_str().unwrap().to_owned();
    let first: Date = first.parse().unwrap();
    let at = |days: i64| format!("water-plants/{}", first.saturating_add(days.days()));
    assert!(life.told(&format!("show {}", at(4))).contains("this is its date"));
    assert!(record::told(&life.store, &life.snapshot, None, &at(1)).is_none());
}
