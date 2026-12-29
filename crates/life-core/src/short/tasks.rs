use super::piece::Piece;
use super::{ALL, LETTERS_OF_A_TITLE, Page, Question, in_full, task_line};
use crate::arrange::{Group, GroupKey};
use crate::context::ProjectNow;
use crate::exchange::{self, filter_and_part, groups_of};
use crate::filter::Filter;
use crate::need::counted;
use crate::project::Stage;
use crate::text::{shortened, with_facts};
use crate::today::Entry;
use serde_json::Value;

const NEWEST_FIRST: &str = "Done, the newest first";
const TASKS: usize = 20;
const DONE: usize = 5;
const IN_A_COLUMN: usize = 5;
const BARS: usize = 20;
const LISTS: usize = 15;

fn lines(tasks: &[&Entry], question: &Question<'_>, shows_its_day: bool) -> Vec<String> {
    tasks.iter().map(|task| task_line(task, question.snapshot, shows_its_day)).collect()
}

fn lists(question: &Question<'_>) -> Option<String> {
    let open = question.snapshot.tasks.lists.iter().filter(|list| list.is_active() && list.open > 0);
    let told: Vec<String> = open
        .map(|list| format!("{} {} (ref {})", shortened(&list.title, 40), list.open, list.reference))
        .collect();
    let more = told.len().saturating_sub(LISTS);
    let more = if more > 0 { format!(", and {more} more") } else { String::new() };
    let told = told.into_iter().take(LISTS).collect::<Vec<_>>().join(", ");
    (!told.is_empty()).then(|| format!("Lists: {told}{more}"))
}

pub(super) fn tasks(question: &Question<'_>) -> Option<Page> {
    let (snapshot, today) = (question.snapshot, question.today());
    let which = question.which.unwrap_or("all");
    let (filter, part) = filter_and_part(which, &snapshot.tasks)?;
    let groups = groups_of(&snapshot.tasks, &filter, today);
    let is_done = |group: &Group<'_>| group.key == GroupKey::Finished || filter == Filter::Done;
    let done: usize = groups.iter().filter(|group| is_done(group)).map(|group| group.tasks.len()).sum();
    let open: usize = groups.iter().map(|group| group.tasks.len()).sum::<usize>() - done;
    let title = match filter {
        Filter::All => "Open tasks".to_owned(),
        _ => format!("Tasks, {}", filter.title(&snapshot.tasks)),
    };
    let mut page = question.page(&title);
    let is_only_done = part == Some(exchange::Part::Done) || filter == Filter::Done;
    let counts =
        [(!is_only_done).then(|| format!("{open} open")), (done > 0).then(|| format!("{done} done"))];
    page.say(&counts.into_iter().flatten().collect::<Vec<_>>().join(", "));
    if let Some(own) = filter.own(&snapshot.tasks) {
        page.say(&format!("Asks for: {}", shortened(&own.asks.told(&snapshot.tasks), 300)));
    }
    if question.which.is_none() {
        lists(question).iter().for_each(|lists| page.say(lists));
    }
    let tells_all = question.is_whole && filter != Filter::All;
    let told = |tasks: &[&Entry]| -> Vec<Piece> {
        let whole = |line: String, task: &Entry| if tells_all { in_full(line, task) } else { line.into() };
        let lines = lines(tasks, question, true).into_iter().zip(tasks);
        lines.map(|(line, task)| whole(line, task)).collect()
    };
    let mut room = TASKS;
    for group in groups.iter().filter(|group| !is_only_done && !is_done(group)) {
        page.pieces(&group.title, ["task", "tasks"], told(&group.tasks), room);
        room = room.saturating_sub(group.tasks.len());
    }
    let finished: Vec<&Entry> =
        groups.iter().filter(|group| is_done(group)).flat_map(|group| group.tasks.iter().copied()).collect();
    let most = if is_only_done { TASKS } else { DONE };
    page.pieces(NEWEST_FIRST, ["done task", "done tasks"], told(&finished), most);
    let hides_something = |group: &Group<'_>| {
        group.tasks.iter().any(|task| task.details.is_some() || !task.subtasks.is_empty())
    };
    if !tells_all && groups.iter().any(hides_something) {
        page.never_tell("the texts of details and subtasks");
    }
    let name = filter.name();
    let first = groups.iter().find(|group| !is_only_done || is_done(group));
    let first = first.and_then(|group| group.tasks.first());
    let one_task =
        first.map(|task| format!("One task in full: {}", question.caller.record("entry", &task.reference)));
    let one_list = question.one_list().map(|list| format!("One list: {}", question.how("tasks", &list)));
    let hints = match (question.is_whole, &filter) {
        (true, _) => [Some(format!("To read less at once: {}", question.how("tasks", "next"))), one_task],
        (false, Filter::All) => [Some(format!("More: {}", question.how("tasks", "all"))), one_list],
        (false, Filter::List(_)) if !is_only_done && done > 0 => [
            Some(format!("More: {}", question.how("tasks", &format!("{name} all")))),
            Some(format!("Only finished ones: {}", question.how("tasks", &format!("{name} done")))),
        ],
        (false, _) => [Some(format!("More: {}", question.how("tasks", &format!("{name} all")))), one_task],
    };
    page.more = Some(hints.into_iter().flatten().collect::<Vec<_>>().join(". "));
    Some(page)
}

fn columns(
    question: &Question<'_>,
    area: &str,
    title: &str,
    which: &str,
    columns: Vec<(String, Vec<String>, usize)>,
) -> Page {
    let whole = if which.eq_ignore_ascii_case(ALL) { ALL.to_owned() } else { format!("{which} all") };
    let mut page = question.page(title);
    for (title, tasks, count) in columns {
        let title = format!("{title}, {count}");
        page.some(&title, ["task", "tasks"], tasks, IN_A_COLUMN);
        if count == 0 {
            page.parts.push(super::Part { title, ..Default::default() });
        }
    }
    page.never_tell("the texts of details and subtasks");
    let more = (!question.is_whole).then(|| format!("More: {}", question.how(area, &whole)));
    let one_list = question.one_list().map(|list| format!("One list: {}", question.how(area, &list)));
    page.more = Some(more.into_iter().chain(one_list).collect::<Vec<_>>().join(". "));
    page
}

pub(super) fn board(question: &Question<'_>) -> Option<Page> {
    let which = question.which.unwrap_or("all");
    let board = exchange::board_of(question.snapshot, which)?;
    let told = board
        .columns
        .into_iter()
        .map(|column| (column.title, lines(&column.tasks, question, true), column.tasks.len()))
        .collect();
    let title = format!("Board, {}, by {}", board.filter.title(&question.snapshot.tasks), board.by);
    Some(columns(question, "board", &title, which, told))
}

pub(super) fn matrix(question: &Question<'_>) -> Option<Page> {
    let which = question.which.unwrap_or("all");
    let matrix = exchange::matrix_of(question.snapshot, which)?;
    let mut told: Vec<(String, Vec<String>, usize)> = matrix
        .fields
        .iter()
        .map(|(rule, tasks)| {
            let place = serde_json::to_value(rule.quarter).unwrap_or_default();
            let title = format!("{} (field {})", rule.title, place.as_str().unwrap_or_default());
            (title, lines(tasks, question, true), tasks.len())
        })
        .collect();
    if !matrix.in_no_field.is_empty() {
        let tasks = &matrix.in_no_field;
        told.push(("In no field".to_owned(), lines(tasks, question, true), tasks.len()));
    }
    let title = format!("Matrix, {}", matrix.filter.title(&question.snapshot.tasks));
    let mut page = columns(question, "matrix", &title, which, told);
    page.never_tell("the rules of the fields");
    Some(page)
}

pub(super) fn timeline(question: &Question<'_>) -> Option<Page> {
    let shown = exchange::show(question.snapshot, "timeline", question.which).ok()?;
    let text = |value: &Value, name: &str| value[name].as_str().unwrap_or_default().to_owned();
    let mut page = question.page(&format!("Timeline, {} to {}", text(&shown, "from"), text(&shown, "to")));
    let [before, after, without] =
        ["open_before", "open_after", "without_a_date"].map(|name| shown[name].as_u64().unwrap_or_default());
    let tasks = shown["tasks"].as_array().cloned().unwrap_or_default();
    page.say(&format!(
        "{} here, {before} before, {after} after, {without} without a date",
        counted(tasks.len() as i64, "open task")
    ));
    let line = |task: &Value| {
        let (first, last) = (text(task, "day"), text(task, "last_day"));
        let days = if first == last { first } else { format!("{first} to {last}") };
        let late = (task["is_late"] == true).then(|| "late".to_owned());
        let list = task["list"].as_str().map(|list| format!("in {}", shortened(list, 60)));
        let facts = std::iter::once(format!("ref {}", text(task, "ref"))).chain(late).chain(list);
        let title = shortened(&text(task, "text"), LETTERS_OF_A_TITLE);
        format!("{days} {}", with_facts(&title, facts.collect()))
    };
    page.some("", ["task", "tasks"], tasks.iter().map(line).collect(), BARS);
    page.more = Some(format!("Other days: {}", question.how("timeline", &question.next_month())));
    Some(page)
}

pub(super) fn projects(question: &Question<'_>) -> Page {
    let snapshot = question.snapshot;
    let mut page = question.page("Projects");
    for stage in [Stage::Active, Stage::Waiting, Stage::Idea, Stage::Done] {
        let projects = snapshot.projects.in_stage(Some(stage));
        let told = projects.iter().filter_map(|project| {
            let mut told = ProjectNow::of(project, snapshot)?.told(question.today());
            if project.is_quiet() {
                told += &format!(", quiet for {} days", project.quiet_days);
            }
            Some(told)
        });
        let most = if stage == Stage::Done { 3 } else { 10 };
        page.some(stage.title(), ["project", "projects"], told.collect(), most);
    }
    if page.parts.is_empty() {
        page.say("There is no project yet.");
    }
    let others = snapshot.projects.in_stage(None).len();
    if others > 0 {
        page.never_tell(format!("{} without a stage", counted(others as i64, "list")));
    }
    page.never_tell("decisions, facts and paths");
    let more = (!question.is_whole).then(|| format!("More: {}", question.how("projects", "all")));
    let one =
        question.one_project().map(|project| format!("One project: {}", question.how("project", project)));
    page.more = Some(more.into_iter().chain(one).collect::<Vec<_>>().join(". "));
    page
}
