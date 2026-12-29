use crate::caller::Caller;

const APP: &str = include_str!("guide/app.md");
const LINES: &str = include_str!("guide/lines.md");
const HEALTH: &str = include_str!("guide/health.md");
const ADVICE: &str = include_str!("guide/advice.md");

type Topic = (&'static str, &'static str, &'static str);

const TOPICS: &[Topic] = &[
    ("lines", LINES, LINES),
    ("tasks", include_str!("guide/command/tasks.md"), include_str!("guide/tool/tasks.md")),
    ("time", include_str!("guide/command/time.md"), include_str!("guide/tool/time.md")),
    ("repeats", include_str!("guide/command/repeats.md"), include_str!("guide/tool/repeats.md")),
    ("habits", include_str!("guide/command/habits.md"), include_str!("guide/tool/habits.md")),
    ("projects", include_str!("guide/command/projects.md"), include_str!("guide/tool/projects.md")),
    ("filters", include_str!("guide/command/filters.md"), include_str!("guide/tool/filters.md")),
    ("matrix", include_str!("guide/command/matrix.md"), include_str!("guide/tool/matrix.md")),
    ("money", include_str!("guide/command/money.md"), include_str!("guide/tool/money.md")),
    ("health", HEALTH, HEALTH),
    ("review", include_str!("guide/command/review.md"), include_str!("guide/tool/review.md")),
    ("advice", ADVICE, ADVICE),
];

pub fn topics() -> Vec<&'static str> {
    TOPICS.iter().map(|(name, ..)| *name).collect()
}

pub fn core(caller: Caller) -> String {
    let (text, how) = match caller {
        Caller::Command => (include_str!("guide/command/core.md"), "`life guide <topic>`"),
        Caller::Tool => (include_str!("guide/tool/core.md"), "the tool `guide` with a `topic`"),
    };
    format!("{text}\n## More about one thing\n\n{how}: {}.\n", topics().join(", "))
}

pub fn app() -> String {
    format!("{APP}\n{}", core(Caller::Tool))
}

pub fn topic(caller: Caller, name: &str) -> Result<&'static str, String> {
    let name = name.trim().to_lowercase();
    let found = TOPICS.iter().find(|(known, ..)| *known == name);
    let found = found.map(|(_, command, tool)| if caller == Caller::Command { *command } else { *tool });
    found.ok_or_else(|| format!("the guide has no topic \"{name}\": use one of {}", topics().join(", ")))
}

pub fn topic_of_kind(kind: &str) -> Option<&'static str> {
    Some(match kind {
        "entry" | "list" => "tasks",
        "habit" | "check" | "portion" | "countdown" => "habits",
        "project" | "attachment" | "link" | "big_goal" | "milestone" | "tie" => "projects",
        "filter" => "filters",
        "matrix" => "matrix",
        "focus" => "time",
        "review" => "review",
        "measure" | "target" | "tracked" => "health",
        "transaction" | "account" | "balance" | "budget" | "bill" | "rate" => "money",
        _ => return None,
    })
}
