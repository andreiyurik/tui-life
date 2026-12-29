use super::{Capture, CaptureKind, Context, Line};
use crate::files::is_a_path;
use crate::money::capitalized;
use crate::project::{Stage, attach, first_stage, put_in_stage};
use crate::schema::slug;
use crate::tasks::{ListState, new_list};
use crate::{Change, fields};

const WORD: &str = "project";
const MARKS_OF_A_TASK: &[char] = &['#', '!', '~', '@'];

fn split_at_path(rest: &str) -> Option<(&str, &str)> {
    let starts = rest.char_indices().filter(|(at, _)| *at > 0 && rest[..*at].ends_with(char::is_whitespace));
    let (title, path) = starts.map(|(at, _)| rest.split_at(at)).find(|(_, path)| is_a_path(path))?;
    Some((title.trim(), path.trim()))
}

fn made(title: &str, path: Option<&str>, context: Context<'_>) -> Option<Capture> {
    if slug(title).is_empty() {
        return None;
    }
    let known = context.known.lists.iter().find(|list| list.is_named(title));
    let title = known.map_or_else(|| capitalized(title), |list| list.title.clone());
    let reference = known.map_or_else(|| slug(&title), |list| list.reference.clone());
    let list = match known {
        Some(list) => Change::set("list", &list.reference, fields! { "state": ListState::Active }),
        None => new_list(&title, &[]),
    };
    let stage = context.target.and_then(|target| target.stage);
    let is_new = !context.known.projects.contains(&reference);
    let stage = stage.or(is_new.then_some(Stage::Active));
    let summary = path.map_or(title.clone(), |path| format!("{title}, files in {path}"));
    let mut capture = Capture::one(CaptureKind::Project, summary, None, list);
    capture.changes.extend(path.map(|path| attach(&reference, path)));
    capture.changes.extend(
        stage.map(
            |stage| {
                if is_new { first_stage(&reference, stage) } else { put_in_stage(&reference, stage) }
            },
        ),
    );
    Some(capture)
}

pub(super) fn with_a_place(input: &str, context: Context<'_>) -> Option<Capture> {
    let (word, rest) = input.trim().split_once(char::is_whitespace)?;
    let (title, path) = split_at_path(rest).filter(|_| word.eq_ignore_ascii_case(WORD))?;
    let path = path.trim_end_matches('/');
    made(title, Some(path).filter(|path| is_a_path(path)), context)
}

pub(super) fn project(line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let title = &line.words[1..];
    let has_marks = title.iter().any(|word| word.len() > 1 && word.starts_with(MARKS_OF_A_TASK));
    let is_planned = line.day.is_some() || line.month.is_some() || line.is_undated;
    if has_marks || is_planned || !line.accounts.is_empty() {
        return None;
    }
    made(&title.join(" "), None, context)
}

#[cfg(test)]
mod tests {
    use crate::capture::{Capture, CaptureKind, Known, parse};
    use crate::tasks::{List, ListState};
    use jiff::civil::date;

    fn typed(line: &str) -> Capture {
        let blog = List {
            reference: "blog".to_owned(),
            title: "My blog".to_owned(),
            state: ListState::Archived,
            folder: None,
            color: None,
            sections: Vec::new(),
            order: String::new(),
            open: 0,
        };
        let known = Known { lists: vec![blog], ..Known::default() };
        parse(line, date(2026, 12, 28), &known).unwrap()
    }

    fn written(line: &str) -> Vec<String> {
        let capture = typed(line);
        assert_eq!(capture.kind, CaptureKind::Project, "{line}");
        capture.changes.iter().map(|change| change.reference().unwrap()).collect()
    }

    #[test]
    fn a_project_is_a_list_with_its_folder() {
        assert_eq!(written("project Zeekr ~/Documents/Zeekr"), ["zeekr", "zeekr/~/Documents/Zeekr", "zeekr"]);
        assert_eq!(
            written("Project New site /data/New  site/"),
            ["new-site", "new-site//data/New  site", "new-site"]
        );
        assert_eq!(written("project Garden"), ["garden", "garden"]);
        assert_eq!(written("project blog ~/Blog"), ["blog", "blog/~/Blog", "blog"], "the list that is there");
        assert_eq!(typed("project blog ~/Blog").summary, "My blog, files in ~/Blog");
    }

    #[test]
    fn a_plan_that_starts_with_the_word_stays_a_task() {
        for line in ["project plan tomorrow", "Project review @fri", "project call #work", "project"] {
            assert_eq!(typed(line).kind, CaptureKind::Task, "{line}");
        }
    }
}
