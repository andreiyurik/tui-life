use super::{changed_told, mark_of, moment, paint_shown};
use crate::canvas::{Area, Canvas, Ink};
use crate::mountains::OnBigGoal;
use crate::pages::tasks::mark_of as mark_of_list;
use crate::panel::wrapped;
use crate::preview::{Preview, can_be_shown};
use crate::projects::{Contents, PlaceNow, Version};
use crate::range::hue_of;
use crate::screen::{Hit, RowId, Screen, counted};
use life_core::big_goal::Tied;
use life_core::files::{FileNow, FileType, size_told};
use life_core::filter::Filter;
use life_core::link::Owner;
use life_core::project::{Attachment, Project};
use life_core::today::Entry;
use std::collections::BTreeMap;

const LINES_OVER_PREVIEW: i32 = 6;
const LOWEST_PREVIEW: i32 = 5;

#[derive(Clone, Copy)]
enum Tone {
    Title,
    Plain,
    Quiet,
    Help,
    Warning,
}

pub(super) fn under_the_facts(facts: Area) -> Option<Area> {
    let height = facts.height - LINES_OVER_PREVIEW;
    let place = Area::new(facts.x, facts.y + LINES_OVER_PREVIEW, facts.width, height);
    (height >= LOWEST_PREVIEW).then_some(place)
}

pub(super) fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let lines = match screen.selected() {
        Some(RowId::File(path)) => screen.file(path).map(|file| about_file(screen, file)),
        Some(RowId::Attachment(reference)) => {
            screen.attachment(reference).map(|attachment| about_folder(screen, attachment))
        }
        Some(RowId::Entry(reference)) => screen.entry(reference).map(about_task),
        Some(RowId::Collection(_)) => {
            paint_shares(canvas, area, screen);
            return;
        }
        _ => None,
    };
    match lines {
        Some(lines) => write(canvas, area, &lines),
        None => {
            let y = paint_what_it_leads_to(canvas, area, screen);
            let rest = Area { y, height: area.bottom() - y, ..area };
            write(canvas, rest, &about_project(screen));
        }
    }
    if let Some(RowId::File(path)) = screen.selected()
        && let Some(file) = screen.file(path).filter(|file| can_be_shown(&file.path))
        && let Some(place) = under_the_facts(area)
    {
        paint_shown(canvas, place, screen, file, (0, 0));
    }
}

fn paint_what_it_leads_to(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) -> i32 {
    let Some(project) = screen.project() else { return area.y };
    let palette = canvas.palette;
    let goal = screen.data.big_goals.of_tied(Tied::List(&project.list));
    let goal = goal.map(|goal| {
        let look = Hit::OnBigGoal(OnBigGoal::Look, goal.reference.clone());
        (format!("▲ {}", goal.title), Ink::new(hue_of(palette, goal.hue)), look)
    });
    let links = screen.data.links.on(Owner::List(&project.list)).iter().map(|link| {
        let open = Hit::OnBigGoal(OnBigGoal::OpenLink(link.url.clone()), project.list.clone());
        (format!("↗ {}", link.told()), Ink::new(palette.accent), open)
    });
    let mut y = area.y;
    for (text, ink, hit) in goal.into_iter().chain(links).take(area.height.max(0) as usize) {
        let end = canvas.text(area.x, y, &canvas.fit(&text, area.width), ink);
        screen.mark(Area::new(area.x, y, end - area.x, 1), hit);
        y += 1;
    }
    y
}

fn write(canvas: &mut Canvas<'_, '_>, area: Area, lines: &[(String, Tone)]) {
    let palette = canvas.palette;
    let mut y = area.y;
    for (text, tone) in lines {
        let ink = match tone {
            Tone::Title => Ink::new(palette.bright).bold(),
            Tone::Plain => Ink::new(palette.text),
            Tone::Quiet | Tone::Help => Ink::new(palette.muted),
            Tone::Warning => Ink::new(palette.warn),
        };
        for line in wrapped(canvas, text, area.width) {
            if y < area.bottom() {
                match tone {
                    Tone::Help => canvas.hint(area.x, y, &line, ink),
                    _ => canvas.text(area.x, y, &line, ink),
                };
            }
            y += 1;
        }
    }
}

fn about_file(screen: &Screen, file: &FileNow) -> Vec<(String, Tone)> {
    let mut size = size_told(file.size);
    if let Some(Preview::Picture(picture)) = screen.preview_of(&file.path) {
        size = format!("{size}, {} × {}", picture.own_size.0, picture.own_size.1);
    }
    let changed = moment(file.changed);
    let is_today = changed.date() == screen.now.date();
    let changed = changed.strftime(if is_today { "today %H:%M" } else { "%-d %B %Y" }).to_string();
    let folder = file.path.parent().map(|folder| screen.projects.text_of(folder)).unwrap_or_default();
    let mut lines =
        vec![(file.name(), Tone::Title), (format!("{size}, {changed}"), Tone::Quiet), (folder, Tone::Quiet)];
    if let Some(project) = screen.collection().and_then(|_| screen.project_with(&file.path)) {
        lines.push((format!("In {}", project.title), Tone::Plain));
    }
    match screen.contents().map(|contents| contents.version(&file.path)) {
        Some(Version::Newest { older: older @ 1.. }) => {
            let does = if screen.projects.shows_versions_of(&file.path) { "folds" } else { "shows" };
            let them = if older == 1 { "it" } else { "them" };
            let told = format!("{}, z {does} {them}", counted(older, "older version"));
            lines.push((told, Tone::Help));
        }
        Some(Version::Older) => lines.push(("An older version, z folds it".to_owned(), Tone::Help)),
        _ => {}
    }
    if screen.attachment_of(&file.path).is_some() {
        lines.push(("Attached on its own, dd takes it off".to_owned(), Tone::Help));
    }
    lines
}

fn about_folder(screen: &Screen, attachment: &Attachment) -> Vec<(String, Tone)> {
    let mut lines = vec![(attachment.path.clone(), Tone::Title)];
    match screen.contents().and_then(|contents| contents.place(&attachment.path)) {
        Some(PlaceNow::Missing) => {
            let text = "It is not on this computer. It may be on another one, or it was moved";
            lines.push((text.to_owned(), Tone::Warning));
        }
        Some(PlaceNow::Folder { files, latest }) => {
            let latest = latest.map(|latest| format!(", newest {}", changed_told(latest, screen.now)));
            lines.push((format!("{}{}", counted(files, "file"), latest.unwrap_or_default()), Tone::Quiet));
        }
        Some(PlaceNow::File) | None => {}
    }
    lines.push(("dd takes it off, the files stay".to_owned(), Tone::Help));
    lines
}

fn about_task(task: &Entry) -> Vec<(String, Tone)> {
    let mut lines = vec![(task.text.clone(), Tone::Title)];
    let day = task.day.map(|day| day.strftime("%A, %-d %B").to_string());
    let priority = task.priority.map(|priority| format!("{} priority", priority.name()));
    let facts: Vec<String> = [day, task.section.clone(), priority].into_iter().flatten().collect();
    if !facts.is_empty() {
        lines.push((facts.join(", "), Tone::Quiet));
    }
    lines.extend(task.details.iter().map(|details| (details.clone(), Tone::Plain)));
    lines.push(("Space finishes it, gl opens it in Tasks".to_owned(), Tone::Help));
    lines
}

fn types_told(contents: &Contents) -> String {
    let told = FileType::ALL.into_iter().filter_map(|file_type| {
        let count = contents.of(file_type).len();
        let name = if file_type == FileType::Other { "other file" } else { file_type.name() };
        (count > 0).then(|| counted(count, name))
    });
    told.collect::<Vec<_>>().join(", ")
}

fn about_project(screen: &Screen) -> Vec<(String, Tone)> {
    if !screen.project().is_some_and(Project::has_files) {
        let help = "+ attaches a folder or a file of this project. They stay where they are, and everything in them is at hand here";
        return vec![(help.to_owned(), Tone::Help)];
    }
    match screen.contents() {
        Some(contents) if contents.is_nowhere() => {
            let them = if contents.paths.len() == 1 { "Its folder is" } else { "Its folders are" };
            let text =
                format!("{them} not on this computer. The project may be on another one, or it was moved");
            vec![(text, Tone::Warning)]
        }
        Some(contents) if contents.total() > 0 => vec![(types_told(contents), Tone::Quiet)],
        Some(_) => vec![("The folders are empty".to_owned(), Tone::Quiet)],
        None => Vec::new(),
    }
}

fn paint_shares(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let Some(file_type) = screen.collection() else { return };
    let palette = canvas.palette;
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for file in screen.files_in(file_type) {
        if let Some(project) = screen.project_with(&file.path) {
            *counts.entry(&project.list).or_default() += 1;
        }
    }
    canvas.text(area.x, area.y, "By project", Ink::new(mark_of(file_type, palette).1).bold());
    let mut y = area.y + 2;
    for project in &screen.data.projects.all {
        let Some(count) = counts.get(project.list.as_str()).filter(|_| y < area.bottom()) else { continue };
        let (mark, color) = mark_of_list(&Filter::List(project.list.clone()), palette, screen);
        canvas.text(area.x, y, mark, Ink::new(color));
        let end = canvas.right(area.right(), y, &count.to_string(), Ink::new(palette.muted)) - 2;
        canvas.text(area.x + 3, y, &canvas.fit(&project.title, end - area.x - 3), Ink::new(palette.text));
        screen.mark_row(Area::new(area.x, y, area.width, 1), RowId::Project(project.list.clone()));
        y += 1;
    }
}
