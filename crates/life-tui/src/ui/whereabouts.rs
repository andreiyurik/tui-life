use super::Ui;
use crate::page::Page;
use crate::screen::{RowId, Screen};
use life_core::filter::Filter;
use life_core::text::{shortened, without_brackets};
use life_core::views::TasksView;

const LETTERS_OF_A_TITLE: usize = 120;

impl Ui {
    pub fn whereabouts(&self) -> String {
        self.0.screen.with(|screen| {
            let task = screen.selected().and_then(|id| screen.entry_named_by(id));
            let task = task.map(|task| RowId::Entry(task.to_owned()));
            let project = match screen.selected() {
                Some(RowId::File(path)) => screen
                    .project_with(path)
                    .map(|project| RowId::Project(project.list.clone()))
                    .or_else(|| screen.chosen_row()),
                Some(RowId::MoreFiles(_)) => screen.chosen_row(),
                _ => None,
            };
            let is_a_file = |id: &&RowId| matches!(id, RowId::File(_) | RowId::MoreFiles(_));
            let shown_by_name = screen.selected().filter(|id| !is_a_file(id));
            let selected =
                task.as_ref().or(project.as_ref()).or(shown_by_name).map_or_else(String::new, |id| {
                    let title = shortened(&screen.title_of(id), LETTERS_OF_A_TITLE).replace('"', "'");
                    format!(" Selected line: {} \"{title}\"{}.", noun(id), reference(id))
                });
            let marked = screen.tasks.marked_in_order().join(", ");
            let marked = if marked.is_empty() { marked } else { format!(" Marked tasks: ref {marked}.") };
            let shown_day = &screen.data.journal.day;
            let page = match screen.page {
                Page::Journal => format!("Journal, showing {shown_day}"),
                Page::Tasks => format!("Tasks, showing {}", screen.tasks.which.name()),
                Page::Calendar => {
                    let page = &screen.calendar;
                    let days = page.visible_days();
                    let (first, last) = (days[0], days[days.len() - 1]);
                    let (view, chosen) = (page.view().name(), page.day);
                    format!("Calendar, view {view}, showing {first} to {last}, chosen day {chosen}")
                }
                page => page.name().to_owned(),
            };
            let time = screen.now.strftime("%A %Y-%m-%d, %H:%M");
            let whereabouts = format!("It is {time}. Page: {page}.{selected}{marked}");
            format!("[{}]", without_brackets(&whereabouts))
        })
    }
}

pub(super) fn topic_of(screen: &Screen) -> Option<&'static str> {
    Some(match screen.page {
        Page::Tasks if screen.tasks.view() == TasksView::Matrix => "matrix",
        Page::Tasks if matches!(screen.tasks.which, Filter::Own(_)) => "filters",
        Page::Tasks => "tasks",
        Page::Calendar => "time",
        Page::Goals | Page::Health => "habits",
        Page::Money => "money",
        Page::Review => "review",
        Page::Projects => "projects",
        Page::Cockpit | Page::Journal | Page::Library => return None,
    })
}

fn noun(id: &RowId) -> &'static str {
    match id {
        RowId::Calendar => "day",
        RowId::Entry(_) | RowId::Leftover(_) | RowId::Candidate(_) | RowId::Detail(_) => "entry",
        RowId::List(Filter::Own(_)) => "filter",
        RowId::List(_) => "list",
        RowId::Folder(_) => "folder of lists",
        RowId::Group(_) => "group of tasks",
        RowId::Habit(_) | RowId::HabitDay(..) => "habit",
        RowId::Countdown(_) => "countdown",
        RowId::Shelf(_) => "folded line",
        RowId::Waiting => "change that waits for the person",
        RowId::Need(..) => "what needs attention",
        RowId::Goal(_) => "goal",
        RowId::BigGoal(_) => "big goal",
        RowId::Milestone(_) => "milestone",
        RowId::Measure(_) | RowId::MeasureDay(..) => "measure",
        RowId::Account(_) => "account",
        RowId::Bill(_) => "bill",
        RowId::Budget(_) => "budget",
        RowId::Transaction(_) => "transaction",
        RowId::Session(_) => "Monk mode record",
        RowId::Item(_) => "item",
        RowId::Review(_) => "review",
        RowId::Project(_) => "project",
        RowId::Attachment(_) => "attachment",
        RowId::File(_) | RowId::MoreFiles(_) => "file",
        RowId::Collection(_) => "files of all projects",
    }
}

fn reference(id: &RowId) -> String {
    match id {
        RowId::List(Filter::List(own) | Filter::Own(own)) => format!(", ref {own}"),
        RowId::MeasureDay(name, day) => format!(", ref {name}/{day}"),
        RowId::HabitDay(habit, day) => format!(", ref {habit}, day {day}"),
        RowId::Calendar
        | RowId::Waiting
        | RowId::Shelf(_)
        | RowId::List(_)
        | RowId::Folder(_)
        | RowId::Group(_)
        | RowId::File(_)
        | RowId::MoreFiles(_)
        | RowId::Collection(_)
        | RowId::Detail(_) => String::new(),
        RowId::Need(_, about) if about.is_empty() => String::new(),
        RowId::Need(_, about) => format!(", about {about}"),
        RowId::Review(week) => format!(", ref {week}"),
        RowId::Entry(reference)
        | RowId::Leftover(reference)
        | RowId::Candidate(reference)
        | RowId::Habit(reference)
        | RowId::Countdown(reference)
        | RowId::Goal(reference)
        | RowId::BigGoal(reference)
        | RowId::Milestone(reference)
        | RowId::Measure(reference)
        | RowId::Account(reference)
        | RowId::Bill(reference)
        | RowId::Budget(reference)
        | RowId::Transaction(reference)
        | RowId::Session(reference)
        | RowId::Item(reference)
        | RowId::Project(reference)
        | RowId::Attachment(reference) => format!(", ref {reference}"),
    }
}
