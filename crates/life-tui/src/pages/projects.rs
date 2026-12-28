use super::preview;
use super::tasks::mark_of as mark_of_list;
use crate::canvas::{Area, Canvas, Ink};
use crate::keys::Act;
use crate::list::{self, Item, paint_entry};
use crate::panel::{fact, inside, panel, told_fact, wrapped};
use crate::preview::{Preview, can_be_shown};
use crate::projects::{Contents, Line, PlaceNow, Version};
use crate::screen::{Hit, RowId, Screen, counted};
use crate::theme::{Palette, Rgb};
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use life_core::files::{FileNow, FileType, size_told};
use life_core::filter::Filter;
use life_core::project::{Attachment, Project};
use life_core::series::days_between;
use life_core::today::Entry;
use std::collections::BTreeMap;
use std::path::PathBuf;

const SIDE_BY_SIDE_FROM: i32 = 60;
const THREE_COLUMNS_FROM: i32 = 104;
const LIST_WIDTH: i32 = 26;
const GAP: i32 = 2;
const LATEST_SHOWN: usize = 6;
const BUTTONS: i32 = 2;
const FACTS_BELOW_PREVIEW: i32 = 11;
const LOWEST_PREVIEW: i32 = 5;
const LINES_OVER_LARGE: i32 = 2;
const ROOM_FOR_PROJECT: i32 = 36;

pub fn mark_of(file_type: FileType, palette: Palette) -> (&'static str, Rgb) {
    match file_type {
        FileType::Table => ("▦", palette.good),
        FileType::Photo => ("◩", palette.cool),
        FileType::Document => ("≡", palette.text),
        FileType::Video => ("▶", palette.accent),
        FileType::Sound => ("♪", palette.warn),
        FileType::Other => ("·", palette.muted),
    }
}

struct Columns {
    side: Option<Area>,
    middle: Option<Area>,
    right: Option<Area>,
}

fn columns(area: Area, screen: &Screen) -> Columns {
    if area.width < SIDE_BY_SIDE_FROM {
        let is_side = screen.is_among_projects();
        return Columns { side: is_side.then_some(area), middle: (!is_side).then_some(area), right: None };
    }
    let side = Area::new(area.x, area.y, LIST_WIDTH, area.height);
    let rest = Area::new(side.right() + GAP, area.y, area.width - LIST_WIDTH - GAP, area.height);
    if area.width < THREE_COLUMNS_FROM {
        return Columns { side: Some(side), middle: Some(rest), right: None };
    }
    let [middle, right] = super::side_by_side(rest, [56, 44]);
    Columns { side: Some(side), middle: Some(middle), right: Some(right) }
}

pub fn has_room_beside(area: Area, screen: &Screen) -> bool {
    columns(area, screen).right.is_some()
}

fn over_the_facts(inner: Area) -> Option<Area> {
    let height = (inner.height - FACTS_BELOW_PREVIEW).min(inner.width / 2);
    (height >= LOWEST_PREVIEW).then(|| Area::new(inner.x, inner.y, inner.width, height))
}

fn under_the_place(inner: Area) -> Area {
    Area::new(inner.x, inner.y + LINES_OVER_LARGE, inner.width, inner.height - LINES_OVER_LARGE)
}

pub fn place_of_preview(area: Area, screen: &Screen) -> Option<Area> {
    if screen.shows_a_large_preview() {
        return Some(under_the_place(inside(area)));
    }
    columns(area, screen).right.map(inside).and_then(over_the_facts)
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if screen.data.projects.all.is_empty() {
        paint_start(canvas, area);
        return;
    }
    if let Some(file) = screen.large_file() {
        paint_large(canvas, area, screen, file);
        return;
    }
    let columns = columns(area, screen);
    if let Some(side) = columns.side {
        paint_projects(canvas, side, screen);
    }
    if let Some(middle) = columns.middle {
        paint_files(canvas, middle, screen);
    }
    if let Some(right) = columns.right {
        paint_beside(canvas, right, screen);
    }
}

fn paint_large(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, file: &FileNow) {
    let palette = canvas.palette;
    let files: Vec<PathBuf> = screen
        .rows_of_project()
        .into_iter()
        .filter_map(|row| if let RowId::File(path) = row { Some(path) } else { None })
        .collect();
    let at = files.iter().position(|path| *path == file.path).map_or(1, |at| at + 1);
    let changed = moment(file.changed).strftime("%-d %B %Y").to_string();
    let aside = format!("{}  ·  {changed}  ·  {at} of {}", size_told(file.size), files.len());
    let inner = panel(canvas, area, &file.name(), &aside, true);
    let folder = file.path.parent().map(|folder| screen.projects.text_of(folder)).unwrap_or_default();
    let folder = canvas.fit_name(&folder, inner.width);
    canvas.text(inner.x, inner.y, &folder, Ink::new(palette.muted));
    paint_shown(canvas, under_the_place(inner), screen, file, screen.projects.scrolled);
}

fn paint_shown(
    canvas: &mut Canvas<'_, '_>,
    area: Area,
    screen: &Screen,
    file: &FileNow,
    from: (usize, usize),
) {
    if can_be_shown(&file.path) {
        preview::paint(canvas, area, screen.preview_of(&file.path), from);
    } else {
        let why = Preview::Nothing("No preview for this type. Enter opens it in its program");
        preview::paint(canvas, area, Some(&why), from);
    }
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area) {
    let inner = panel(canvas, area, "Projects", "", false);
    let mut y = inner.y;
    for (label, text) in [
        ("Start", "Press a and type project Blog ~/Documents/blog. The folder may come later"),
        ("Files", "stay where they are: Life only keeps the path and never moves, changes or deletes them"),
        ("Tasks", "Every list of tasks is a project too, with its board, calendar and timer"),
        ("Notes", "o opens your Obsidian"),
    ] {
        y = told_fact(canvas, inner, y, label, text) + 1;
    }
}

fn paint_projects(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let inner = Area::new(area.x + 2, area.y + 1, area.width - 4, area.height - 1);
    let mut lines: Vec<Item<'_>> = Vec::new();
    for line in screen.side_lines() {
        lines.push(match line {
            Line::Gap => Item::Gap,
            Line::Heading { title, .. } => Item::Heading(title),
            Line::Row(id) => {
                let row = id.clone();
                Item::row(id, move |canvas, line| match &row {
                    RowId::Project(list) => {
                        if let Some(project) = screen.data.projects.get(list) {
                            paint_name(canvas, line, screen, project);
                        }
                    }
                    RowId::Collection(file_type) => paint_collection(canvas, line, screen, *file_type),
                    _ => {}
                })
            }
        });
    }
    list::paint_with_place(canvas, inner, screen, &lines, screen.chosen_row().as_ref());
}

fn paint_collection(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, file_type: FileType) {
    let palette = canvas.palette;
    let (mark, color) = mark_of(file_type, palette);
    canvas.text(line.x, line.y, mark, Ink::new(color));
    let count = screen.projects.everything().of(file_type).len().to_string();
    let end = canvas.right(line.right(), line.y, &count, Ink::new(palette.muted)) - 1;
    let is_chosen = screen.collection() == Some(file_type);
    let ink = if is_chosen { Ink::new(palette.bright).bold() } else { Ink::new(palette.text) };
    canvas.text(line.x + 2, line.y, &canvas.fit(&title_of_all(file_type), end - line.x - 2), ink);
}

fn title_of_all(file_type: FileType) -> String {
    format!("All {}", file_type.title().to_lowercase())
}

fn paint_name(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, project: &Project) {
    let palette = canvas.palette;
    let (mark, color) = mark_of_list(&Filter::List(project.list.clone()), palette, screen);
    canvas.text(line.x, line.y, mark, Ink::new(color));
    let mut end = line.right();
    if project.open_tasks > 0 {
        end = canvas.right(end, line.y, &project.open_tasks.to_string(), Ink::new(palette.muted)) - 1;
    }
    let is_chosen = screen.project().is_some_and(|chosen| chosen.list == project.list);
    let ink = if is_chosen { Ink::new(palette.bright).bold() } else { Ink::new(palette.text) };
    canvas.text(line.x + 2, line.y, &canvas.fit(&project.title, end - line.x - 2), ink);
}

fn paint_buttons(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    let manager = screen.projects.manager.map_or("Folder", |manager| manager.name);
    let attach = screen.project().map(|_| ("+", "Attach", Act::Longer));
    let others = [("y", manager, Act::OpenFolder), ("o", "Obsidian", Act::AddList)];
    let mut x = area.x;
    for (key, name, act) in attach.into_iter().chain(others) {
        let width = canvas.width_of(key) + canvas.width_of(name) + 3;
        if x + width > area.right() {
            break;
        }
        let button = Area::new(x, area.y, width, 1);
        canvas.fill(button, palette.selection);
        let after = canvas.text(x + 1, area.y, key, Ink::new(palette.accent).bold());
        canvas.text(after + 1, area.y, name, Ink::new(palette.text));
        screen.mark(button, Hit::Act(act));
        x = button.right() + 2;
    }
}

fn paint_files(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let collection = screen.collection();
    let project = screen.project();
    let has_files = collection.is_some() || project.is_some_and(Project::has_files);
    let aside = match (screen.contents(), collection) {
        _ if !has_files => String::new(),
        (None, _) => "looking…".to_owned(),
        (Some(contents), Some(file_type)) => counted(contents.of(file_type).len(), file_type.name()),
        (Some(contents), None) => {
            let more = if contents.is_cut { "more than " } else { "" };
            format!("{more}{}", counted(contents.total(), "file"))
        }
    };
    let title = match (collection, project) {
        (Some(file_type), _) => title_of_all(file_type),
        (None, project) => project.map(|project| project.title.clone()).unwrap_or_default(),
    };
    let inner = panel(canvas, area, &title, &aside, !screen.is_among_projects());
    paint_buttons(canvas, Area::new(inner.x, inner.y, inner.width, 1), screen);
    let inner = Area::new(inner.x, inner.y + BUTTONS, inner.width, inner.height - BUTTONS);
    let mut lines: Vec<Item<'_>> = Vec::new();
    for line in screen.project_lines() {
        lines.push(match line {
            Line::Gap => Item::Gap,
            Line::Heading { title, count } => Item::Heading(format!("{title}  {count}")),
            Line::Row(id) => {
                let row = id.clone();
                Item::row(id, move |canvas, line| paint_row(canvas, line, screen, &row))
            }
        });
    }
    if !has_files {
        if !lines.is_empty() {
            lines.push(Item::Gap);
        }
        lines.push(Item::Heading("No files yet. + attaches a folder or a file".to_owned()));
    }
    list::paint(canvas, inner, screen, &lines);
}

fn paint_row(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, id: &RowId) {
    let muted = Ink::new(canvas.palette.muted);
    match id {
        RowId::Entry(reference) => {
            if let Some(task) = screen.entry(reference) {
                paint_entry(canvas, line, screen, task);
            }
        }
        RowId::List(_) => {
            canvas.text(line.x + 3, line.y, &format!("{} more", screen.hidden_tasks()), muted);
        }
        RowId::Attachment(reference) => {
            if let Some(attachment) = screen.attachment(reference) {
                paint_attachment(canvas, line, screen, attachment);
            }
        }
        RowId::File(path) => {
            if let Some(file) = screen.file(path) {
                paint_file(canvas, line, screen, file, true);
            }
        }
        RowId::MoreFiles(file_type) if screen.projects.is_unfolded(*file_type) => {
            canvas.text(line.x + 3, line.y, "Show fewer", muted);
        }
        RowId::MoreFiles(file_type) => {
            let count = screen.hidden_files(*file_type);
            let text =
                if *file_type == FileType::Other { "Show them".to_owned() } else { format!("{count} more") };
            canvas.text(line.x + 3, line.y, &text, muted);
        }
        _ => {}
    }
}

fn paint_attachment(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, attachment: &Attachment) {
    let palette = canvas.palette;
    let place = screen.contents().and_then(|contents| contents.place(&attachment.path));
    let (mark, color, aside) = match place {
        Some(PlaceNow::Missing) => ("!", palette.warn, "not on this computer".to_owned()),
        Some(PlaceNow::Folder { files, .. }) => ("▸", palette.accent, counted(files, "file")),
        Some(PlaceNow::File) | None => ("▸", palette.accent, String::new()),
    };
    canvas.text(line.x, line.y, mark, Ink::new(color).bold());
    let end = canvas.right(line.right(), line.y, &aside, Ink::new(palette.muted)) - 2;
    let ink = Ink::new(if place == Some(PlaceNow::Missing) { palette.muted } else { palette.text });
    canvas.text(line.x + 3, line.y, &canvas.fit_name(&attachment.path, end - line.x - 3), ink);
}

fn moment(changed: Timestamp) -> DateTime {
    changed.to_zoned(TimeZone::system()).datetime()
}

fn changed_told(changed: Timestamp, now: DateTime) -> String {
    let changed = moment(changed);
    match days_between(changed.date(), now.date()) {
        0 => changed.strftime("%H:%M").to_string(),
        1 => "yesterday".to_owned(),
        _ if changed.year() == now.year() => changed.strftime("%-d %b").to_string(),
        _ => changed.strftime("%b %Y").to_string(),
    }
}

fn paint_file(
    canvas: &mut Canvas<'_, '_>,
    line: Area,
    screen: &Screen,
    file: &FileNow,
    tells_versions: bool,
) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let version = match screen.contents() {
        Some(contents) if tells_versions => contents.version(&file.path),
        _ => Version::Newest { older: 0 },
    };
    let is_older = version == Version::Older;
    let start = line.x + if is_older { 6 } else { 3 };
    if is_older {
        canvas.text(line.x + 3, line.y, "└", muted);
    } else {
        let (mark, color) = mark_of(file.file_type, palette);
        canvas.text(line.x, line.y, mark, Ink::new(color));
    }
    let mut end = canvas.right(line.right(), line.y, &changed_told(file.changed, screen.now), muted) - 2;
    let project = screen.collection().and_then(|_| screen.project_with(&file.path));
    if let Some(project) = project.filter(|_| line.width >= ROOM_FOR_PROJECT) {
        let (_, color) = mark_of_list(&Filter::List(project.list.clone()), palette, screen);
        let title = canvas.fit(&project.title, line.width / 4);
        end = canvas.right(end, line.y, &title, Ink::new(color)) - 2;
    }
    if let Version::Newest { older: older @ 1.. } = version {
        let is_open = screen.projects.shows_versions_of(&file.path);
        let told = if is_open { "▾ older".to_owned() } else { format!("▸ {older} older") };
        end = canvas.right(end, line.y, &told, muted) - 2;
    }
    let ink = if is_older { muted } else { Ink::new(palette.text) };
    canvas.text(start, line.y, &canvas.fit_name(&file.name(), end - start), ink);
}

fn paint_beside(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    match screen.selected() {
        Some(RowId::File(path)) => {
            if let Some(file) = screen.file(path) {
                paint_facts_of_file(canvas, area, screen, file);
                return;
            }
        }
        Some(RowId::Attachment(reference)) => {
            if let Some(attachment) = screen.attachment(reference) {
                paint_facts_of_folder(canvas, area, screen, attachment);
                return;
            }
        }
        Some(RowId::Entry(reference)) => {
            if let Some(task) = screen.entry(reference) {
                paint_facts_of_task(canvas, area, task);
                return;
            }
        }
        _ => {}
    }
    paint_latest(canvas, area, screen);
}

fn paint_title(canvas: &mut Canvas<'_, '_>, inner: Area, title: &str) -> i32 {
    let mut y = inner.y;
    for line in wrapped(canvas, title, inner.width) {
        if y < inner.bottom() {
            canvas.text(inner.x, y, &line, Ink::new(canvas.palette.bright).bold());
        }
        y += 1;
    }
    y + 1
}

fn paint_keys(canvas: &mut Canvas<'_, '_>, inner: Area, from: i32, keys: &[(&str, &str)]) {
    let palette = canvas.palette;
    let start = (inner.bottom() - keys.len() as i32).max(from + 1);
    for (y, (key, does)) in (start..inner.bottom()).zip(keys) {
        canvas.text(inner.x, y, key, Ink::new(palette.accent));
        canvas.text(inner.x + 9, y, &canvas.fit(does, inner.width - 9), Ink::new(palette.muted));
    }
}

fn paint_facts_of_file(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, file: &FileNow) {
    let inner = panel(canvas, area, "File", file.file_type.name(), false);
    let shown = over_the_facts(inner).filter(|_| can_be_shown(&file.path));
    let below = match shown {
        Some(place) => {
            paint_shown(canvas, place, screen, file, (0, 0));
            Area::new(inner.x, place.bottom() + 1, inner.width, inner.bottom() - place.bottom() - 1)
        }
        None => inner,
    };
    let mut y = paint_title(canvas, below, &file.name());
    if let Some(project) = screen.collection().and_then(|_| screen.project_with(&file.path)) {
        y = fact(canvas, below, y, "Project", &project.title);
    }
    let folder = file.path.parent().map(|folder| screen.projects.text_of(folder)).unwrap_or_default();
    y = fact(canvas, below, y, "Folder", &folder);
    let size = match screen.preview_of(&file.path) {
        Some(Preview::Picture(picture)) => {
            format!("{}, {} × {}", size_told(file.size), picture.own_size.0, picture.own_size.1)
        }
        _ => size_told(file.size),
    };
    y = fact(canvas, below, y, "Size", &size);
    let changed = moment(file.changed).strftime("%-d %B %Y, %H:%M").to_string();
    y = fact(canvas, below, y, "Changed", &changed);
    if screen.attachment_of(&file.path).is_some() {
        y = fact(canvas, below, y, "Attached", "on its own, dd takes it off");
    }
    let manager = screen.projects.manager.map_or("your file manager", |manager| manager.name);
    let keys = [("Space", "looks closer"), ("Enter", "opens it"), ("y", &format!("its folder in {manager}"))];
    paint_keys(canvas, below, y, &keys);
}

fn types_told(contents: &Contents) -> String {
    let told = FileType::ALL.into_iter().filter_map(|file_type| {
        let count = contents.of(file_type).len();
        let name = if file_type == FileType::Other { "other file" } else { file_type.name() };
        (count > 0).then(|| counted(count, name))
    });
    told.collect::<Vec<_>>().join(", ")
}

fn paint_facts_of_folder(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, attachment: &Attachment) {
    let place = screen.contents().and_then(|contents| contents.place(&attachment.path));
    let inner = panel(canvas, area, "Folder", "attached", false);
    let mut y = paint_title(canvas, inner, &attachment.path);
    match place {
        Some(PlaceNow::Missing) => {
            let text = "This folder is not on this computer. It may be on another one, or it was moved";
            y = fact(canvas, inner, y, "Where", text);
        }
        Some(PlaceNow::Folder { files, latest }) => {
            y = fact(canvas, inner, y, "Holds", &counted(files, "file"));
            if let Some(latest) = latest {
                let changed = moment(latest).strftime("%-d %B %Y").to_string();
                y = fact(canvas, inner, y, "Changed", &changed);
            }
        }
        Some(PlaceNow::File) | None => {}
    }
    let manager = screen.projects.manager.map_or("your file manager", |manager| manager.name);
    let opens = format!("opens it in {manager}");
    paint_keys(canvas, inner, y, &[("Enter", &opens), ("dd", "takes it off, the files stay")]);
}

fn paint_facts_of_task(canvas: &mut Canvas<'_, '_>, area: Area, task: &Entry) {
    let inner = panel(canvas, area, "Task", "", false);
    let mut y = paint_title(canvas, inner, &task.text);
    if let Some(day) = task.day {
        y = fact(canvas, inner, y, "Day", &day.strftime("%A, %-d %B").to_string());
    }
    if let Some(section) = &task.section {
        y = fact(canvas, inner, y, "Section", section);
    }
    if let Some(priority) = task.priority {
        y = fact(canvas, inner, y, "Priority", priority.name());
    }
    if let Some(details) = &task.details {
        y = fact(canvas, inner, y, "Details", details);
    }
    paint_keys(
        canvas,
        inner,
        y,
        &[("Space", "done"), ("f", "starts the timer"), ("gl", "opens it in Tasks")],
    );
}

fn paint_latest(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let palette = canvas.palette;
    if let Some(file_type) = screen.collection() {
        paint_shares(canvas, area, screen, file_type);
        return;
    }
    let has_files = screen.project().is_some_and(Project::has_files);
    let contents = screen.contents().filter(|_| has_files);
    let inner = panel(canvas, area, "Changed last", "", false);
    let mut y = inner.y;
    let latest = contents.map(|contents| contents.latest(LATEST_SHOWN)).unwrap_or_default();
    for file in latest {
        if y < inner.bottom() {
            let line = Area::new(inner.x, y, inner.width, 1);
            paint_file(canvas, line, screen, file, false);
            screen.mark_row(line, RowId::File(file.path.clone()));
        }
        y += 1;
    }
    match contents {
        Some(contents) if contents.total() > 0 => {
            fact(canvas, inner, y + 1, "In all", &types_told(contents));
        }
        Some(_) => {
            canvas.text(inner.x, y, "The folders are empty", Ink::new(palette.muted));
        }
        None if has_files => {}
        None => {
            let help = "Attach the folders of this project, and everything in them is at hand: tables, photos, documents, the newest first";
            for line in wrapped(canvas, help, inner.width) {
                if y < inner.bottom() {
                    canvas.text(inner.x, y, &line, Ink::new(palette.muted));
                }
                y += 1;
            }
        }
    }
}

fn paint_shares(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen, file_type: FileType) {
    let palette = canvas.palette;
    let inner = panel(canvas, area, "By project", "", false);
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for file in screen.projects.everything().of(file_type) {
        if let Some(project) = screen.project_with(&file.path) {
            *counts.entry(&project.list).or_default() += 1;
        }
    }
    let mut y = inner.y;
    for project in &screen.data.projects.all {
        let Some(count) = counts.get(project.list.as_str()).filter(|_| y < inner.bottom()) else { continue };
        let (mark, color) = mark_of_list(&Filter::List(project.list.clone()), palette, screen);
        canvas.text(inner.x, y, mark, Ink::new(color));
        let end = canvas.right(inner.right(), y, &count.to_string(), Ink::new(palette.muted)) - 2;
        canvas.text(inner.x + 3, y, &canvas.fit(&project.title, end - inner.x - 3), Ink::new(palette.text));
        screen.mark_row(Area::new(inner.x, y, inner.width, 1), RowId::Project(project.list.clone()));
        y += 1;
    }
}
