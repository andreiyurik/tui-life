mod board;
mod facts;
mod pieces;

use super::preview;
use super::tasks::mark_of as mark_of_list;
use crate::canvas::{Area, Canvas, Ink};
use crate::desk::{Desk, OnDesk, Thing};
use crate::goals::color_of;
use crate::keys::Act;
use crate::list::{self, Item, paint_entry};
use crate::panel::{inside, panel, told_fact};
use crate::preview::{Preview, can_be_shown};
use crate::projects::{Line, PlaceNow, Version};
use crate::screen::{Hit, RowId, Screen, counted};
use crate::theme::{Palette, Rgb};
use jiff::Timestamp;
use jiff::civil::DateTime;
use jiff::tz::TimeZone;
use life_core::files::{FileNow, FileType, size_told};
use life_core::filter::Filter;
use life_core::project::{Attachment, Project};
use life_core::series::days_between;
use pieces::{Materials, Piece, paint_button, paint_note, paint_on};
use std::path::{Path, PathBuf};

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

fn under_the_place(inner: Area) -> Area {
    Area::new(inner.x, inner.y + LINES_OVER_LARGE, inner.width, inner.height - LINES_OVER_LARGE)
}

pub fn place_of_preview(area: Area, screen: &Screen) -> Option<Area> {
    if screen.shows_a_large_preview() {
        return Some(under_the_place(inside(area)));
    }
    Desk::of(area, screen).and_then(|desk| facts::under_the_facts(desk.facts))
}

pub fn paint(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    if let Some(file) = screen.large_file() {
        paint_large(canvas, area, screen, file);
        return;
    }
    if screen.is_on_board() {
        match screen.project().filter(|_| screen.board.is_reading) {
            Some(project) => board::paint_brief(canvas, area, screen, project),
            None => board::paint(canvas, area, screen),
        }
        return;
    }
    if !Desk::fits(area) {
        if screen.data.projects.all.is_empty() {
            let inner = panel(canvas, area, "Projects", "", false);
            paint_help(canvas, inner);
        } else {
            paint_one_list(canvas, area, screen);
        }
        return;
    }
    let materials = Materials::of(canvas.palette);
    let top = Area::new(0, area.y, area.right() + area.x, area.height);
    canvas.fill(top, materials.desk);
    let edge = "▀".repeat(top.width.max(0) as usize);
    canvas.text(0, top.bottom(), &edge, Ink::new(materials.edge));
    paint_on(canvas, materials.desk, |canvas| match Desk::of(area, screen) {
        Some(desk) => paint_desk(canvas, &desk, materials, screen),
        None => paint_start(canvas, area, materials, screen),
    });
}

fn paint_help(canvas: &mut Canvas<'_, '_>, inner: Area) {
    let mut y = inner.y;
    for (label, text) in [
        ("Start", "Press a and type project Blog ~/Documents/blog. The folder may come later"),
        ("Files", "stay where they are: Life only keeps the path and never moves, changes or deletes them"),
        ("Tasks", "Every list of tasks is a project too, with its Kanban, calendar and timer"),
        ("Notes", "o opens your Obsidian"),
    ] {
        y = told_fact(canvas, inner, y, label, text) + 1;
    }
}

fn paint_start(canvas: &mut Canvas<'_, '_>, area: Area, materials: Materials, screen: &Screen) {
    let palette = canvas.palette;
    let (width, height) = (17, 6);
    let place = Area::new(area.x + 1, area.y + 1, width, height);
    let (folder, front) = Piece::folder((width, height), palette.muted, materials.desk, None);
    folder.paint(canvas, place.x, place.y, area);
    let before = canvas.legible_on(Some(front));
    canvas.text(place.x + 2, place.y + 3, "+ New project", Ink::new(palette.on(front)).bold());
    canvas.legible_on(before);
    screen.mark(place, Hit::OnDesk(OnDesk::NewProject));
    let x = place.right() + 4;
    let note = Area::new(x, place.y, (area.right() - x).min(64), (area.height - 2).min(17));
    paint_note(canvas, note, materials);
    paint_on(canvas, materials.note, |canvas| paint_help(canvas, note.inset(2, 1)));
}

fn paint_desk(canvas: &mut Canvas<'_, '_>, desk: &Desk, materials: Materials, screen: &Screen) {
    board::paint_names(canvas, desk.names, screen);
    paint_folders(canvas, desk, materials, screen);
    paint_piles(canvas, desk, materials, screen);
    paint_heading(canvas, desk, screen);
    paint_things(canvas, desk, materials, screen);
    paint_tools(canvas, desk.tools, screen);
    if let Some(note) = desk.note {
        paint_tasks(canvas, note, desk.sizes.is_wide, materials, screen);
    }
    facts::paint(canvas, desk.facts, screen);
}

fn color_of_project(palette: Palette, screen: &Screen, list: &str) -> Rgb {
    mark_of_list(&Filter::List(list.to_owned()), palette, screen).1
}

fn paint_folders(canvas: &mut Canvas<'_, '_>, desk: &Desk, materials: Materials, screen: &Screen) {
    let palette = canvas.palette;
    let sizes = desk.sizes;
    for (list, place) in &desk.folders.places {
        let Some(project) = screen.data.projects.get(list) else { continue };
        let id = RowId::Project(list.clone());
        let color = color_of_project(materials.palette, screen, list);
        let paper = project.has_files().then_some(materials.paper);
        let (folder, front) = Piece::folder(sizes.folder, color, materials.desk, paper);
        folder.paint(canvas, place.x, place.y, *place);
        let before = canvas.legible_on(Some(front));
        let ink = Ink::new(palette.on(front));
        let count = project.open_tasks;
        if sizes.is_wide {
            let room = place.width - 4;
            canvas.text(place.x + 2, place.y + 3, &canvas.fit(&project.title, room), ink.bold());
            if count > 0 {
                canvas.text(place.x + 2, place.y + 4, &format!("{count} to do"), ink);
            }
        } else {
            let count = if count > 0 { count.to_string() } else { String::new() };
            let end = canvas.right(place.right() - 1, place.y + 1, &count, ink) - 1;
            canvas.text(place.x + 1, place.y + 1, &canvas.fit(&project.title, end - place.x - 1), ink.bold());
        }
        canvas.legible_on(before);
        paint_choice(canvas, *place, screen.is_selected(&id), screen.chosen_row().as_ref() == Some(&id));
        screen.mark_row(*place, id);
    }
    let Some(beside) = desk.folders.beside else { return };
    let y = beside.y + i32::from(sizes.is_wide);
    let muted = Ink::new(palette.muted);
    let turn = |canvas: &mut Canvas<'_, '_>, y: i32, text: String, list: &str| {
        let end = canvas.text(beside.x, y, &text, muted);
        screen.mark_row(Area::new(beside.x, y, end - beside.x, 1), RowId::Project(list.to_owned()));
    };
    if let Some((count, list)) = &desk.folders.before {
        turn(canvas, y, format!("‹ {count} before"), list);
    }
    let end = canvas.text(beside.x, y + 1, "+", Ink::new(palette.accent).bold());
    let end = canvas.text(end + 1, y + 1, "New project", muted);
    screen.mark(Area::new(beside.x, y + 1, end - beside.x, 1), Hit::OnDesk(OnDesk::NewProject));
    if let Some((count, list)) = &desk.folders.after {
        turn(canvas, y + 2, format!("{count} more ›"), list);
    }
}

fn paint_choice(canvas: &mut Canvas<'_, '_>, place: Area, is_selected: bool, is_open: bool) {
    if is_open || is_selected {
        let palette = canvas.palette;
        let color = if is_selected { palette.accent } else { palette.bright };
        let line = if is_selected { "▀" } else { "▔" };
        canvas.text(place.x, place.bottom(), &line.repeat(place.width.max(0) as usize), Ink::new(color));
    }
}

fn paint_piles(canvas: &mut Canvas<'_, '_>, desk: &Desk, materials: Materials, screen: &Screen) {
    const SHEET: (i32, i32) = (8, 4);
    let palette = canvas.palette;
    for (file_type, place) in &desk.piles {
        let id = RowId::Collection(*file_type);
        let is_selected = screen.is_selected(&id);
        let count = screen.files_in(*file_type).count();
        let count_told = count.to_string();
        let ink = Ink::new(if is_selected { palette.bright } else { palette.text });
        let ink = if screen.collection() == Some(*file_type) { ink.bold() } else { ink };
        if desk.sizes.is_wide {
            let mark = mark_of(*file_type, palette);
            let sheet = Piece::sheet(SHEET, *file_type, materials, false, mark);
            let piece = if count > 1 { Piece::pile(SHEET, &sheet, materials) } else { sheet };
            piece.paint(canvas, place.x + 1, place.y, *place);
        }
        let height = if desk.sizes.is_wide { 2 } else { 1 };
        let line = Area::new(place.x, place.bottom() - height, place.width, height);
        let before = canvas.legible_on(Some(if is_selected { palette.selection } else { palette.base }));
        if is_selected {
            canvas.fill(line, palette.selection);
        }
        if desk.sizes.is_wide {
            canvas.centered(line, line.y, file_type.title(), ink);
            canvas.centered(line, line.y + 1, &count_told, Ink::new(palette.muted));
        } else {
            let (mark, color) = mark_of(*file_type, palette);
            canvas.text(line.x, line.y, mark, Ink::new(color));
            let room = line.width - 3 - canvas.width_of(&count_told);
            let end = canvas.text(line.x + 2, line.y, &canvas.fit(file_type.title(), room), ink);
            canvas.text(end + 1, line.y, &count_told, ink);
        }
        canvas.legible_on(before);
        screen.mark_row(*place, id);
    }
}

fn paint_heading(canvas: &mut Canvas<'_, '_>, desk: &Desk, screen: &Screen) {
    let palette = canvas.palette;
    let line = desk.heading;
    let title = title_told(screen);
    let x = canvas.text(line.x, line.y, &canvas.fit(&title, line.width), Ink::new(palette.bright).bold()) + 2;
    let aside = files_told(screen);
    let has_an_order = screen.contents().is_some_and(|contents| contents.total() > 1);
    let aside =
        if has_an_order && screen.collection().is_none() { format!("{aside}, newest first") } else { aside };
    canvas.hint(x, line.y, &canvas.fit(&aside, line.right() - x), Ink::new(palette.muted));
}

fn title_told(screen: &Screen) -> String {
    match screen.collection() {
        Some(file_type) => title_of_all(file_type),
        None => screen.project().map(|project| project.title.clone()).unwrap_or_default(),
    }
}

fn files_told(screen: &Screen) -> String {
    let collection = screen.collection();
    if collection.is_none() && !screen.project().is_some_and(Project::has_files) {
        return "nothing is attached yet".to_owned();
    }
    match (screen.contents(), collection) {
        (None, _) => "looking…".to_owned(),
        (Some(_), Some(file_type)) => counted(screen.files_in(file_type).count(), file_type.name()),
        (Some(contents), None) if contents.is_nowhere() => "not on this computer".to_owned(),
        (Some(contents), None) => {
            let more = if contents.is_cut { "more than " } else { "" };
            format!("{more}{}", counted(contents.total(), "file"))
        }
    }
}

fn paint_things(canvas: &mut Canvas<'_, '_>, desk: &Desk, materials: Materials, screen: &Screen) {
    let grid = desk.grid;
    let height = desk.sizes.height_of_a_thing();
    let chosen =
        screen.selected().and_then(|id| desk.place_of(id)).map(|thing| (thing.top, thing.top + height));
    let offset = list::settle(screen, grid, chosen, desk.rows);
    for (top, month) in &desk.months {
        let y = grid.y + top - offset;
        if grid.contains(grid.x, y) {
            canvas.text(grid.x, y, month, Ink::new(canvas.palette.muted));
        }
    }
    for thing in &desk.things {
        let y = grid.y + thing.top - offset;
        if y < grid.bottom() && y + height > grid.y {
            paint_thing(canvas, desk, materials, screen, (thing, y));
        }
    }
    list::frame(canvas, screen, grid, desk.rows);
}

struct Shown {
    piece: Piece,
    name: String,
    under: String,
    is_warning: bool,
    versions: Option<PathBuf>,
}

fn paint_thing(
    canvas: &mut Canvas<'_, '_>,
    desk: &Desk,
    materials: Materials,
    screen: &Screen,
    (thing, y): (&Thing, i32),
) {
    let palette = canvas.palette;
    let (sizes, grid) = (desk.sizes, desk.grid);
    let x = grid.x + thing.x;
    let clipped = |area: Area| {
        let (top, bottom) = (area.y.max(grid.y), area.bottom().min(grid.bottom()));
        Area::new(area.x, top, area.width, bottom - top)
    };
    let names = Area::new(x - (sizes.name - sizes.sheet.0) / 2, y + sizes.sheet.1, sizes.name, 2);
    let Some(id) = &thing.id else {
        let line = Area::new(names.x, y + sizes.sheet.1 / 2, names.width, 1);
        if grid.contains(line.x, line.y) {
            let end = canvas.text(line.x + 1, line.y, "+", Ink::new(palette.accent).bold());
            canvas.text(end + 1, line.y, "Attach", Ink::new(palette.muted));
            screen.mark(line, Hit::Act(Act::Longer));
        }
        return;
    };
    let Some(shown) = shown(desk, materials, screen, id) else { return };
    shown.piece.paint(canvas, x, y, grid);
    let is_selected = screen.is_selected(id);
    if grid.contains(names.x, names.y) {
        let before = canvas.legible_on(Some(if is_selected { palette.selection } else { materials.desk }));
        if is_selected {
            canvas.fill(Area { height: 1, ..names }, palette.selection);
        }
        let name = canvas.fit_file(&shown.name, names.width);
        let ink = Ink::new(if is_selected { palette.bright } else { palette.text });
        canvas.centered(names, names.y, &name, if is_selected { ink.bold() } else { ink });
        canvas.legible_on(before);
    }
    if grid.contains(names.x, names.y + 1) {
        let ink = Ink::new(if shown.is_warning { palette.warn } else { palette.muted });
        canvas.centered(names, names.y + 1, &shown.under, ink);
    }
    if let Some(newest) = shown.versions {
        let behind =
            [Area::new(x + 1, y, sizes.sheet.0, 1), Area::new(x + sizes.sheet.0, y, 1, sizes.sheet.1 - 1)];
        for part in behind.map(clipped) {
            screen.mark(part, Hit::OnDesk(OnDesk::Versions(newest.clone())));
        }
    }
    screen.mark_row(clipped(Area::new(x, y, sizes.sheet.0, sizes.sheet.1)), id.clone());
    screen.mark_row(clipped(names), id.clone());
}

fn shown(desk: &Desk, materials: Materials, screen: &Screen, id: &RowId) -> Option<Shown> {
    let sizes = desk.sizes;
    let plain = |piece, name, under| Shown { piece, name, under, is_warning: false, versions: None };
    match id {
        RowId::Attachment(reference) => {
            let attachment = screen.attachment(reference)?;
            let place = screen.contents().and_then(|contents| contents.place(&attachment.path));
            let is_missing = place == Some(PlaceNow::Missing);
            let list = screen.project().map(|project| project.list.clone()).unwrap_or_default();
            let color = color_of_project(materials.palette, screen, &list);
            let color = if is_missing { materials.palette.muted.mix(materials.desk, 0.5) } else { color };
            let paper = (!is_missing).then_some(materials.paper);
            let (piece, _) = Piece::folder(sizes.sheet, color, materials.desk, paper);
            let under = match place {
                Some(PlaceNow::Missing) => "not here".to_owned(),
                Some(PlaceNow::Folder { files, .. }) => counted(files, "file"),
                Some(PlaceNow::File) | None => String::new(),
            };
            let name = Path::new(&attachment.path).file_name();
            let name =
                name.map_or_else(|| attachment.path.clone(), |name| name.to_string_lossy().into_owned());
            Some(Shown { is_warning: is_missing, ..plain(piece, name, under) })
        }
        RowId::File(path) => {
            let file = screen.file(path)?;
            let version = screen.contents()?.version(path);
            let mark = mark_of(file.file_type, materials.palette);
            let is_old = version == Version::Older;
            let sheet = |size| Piece::sheet(size, file.file_type, materials, is_old, mark);
            let has_older = matches!(version, Version::Newest { older: 1.. });
            let piece = if has_older {
                Piece::pile(sizes.sheet, &sheet((sizes.sheet.0, sizes.sheet.1 - 1)), materials)
            } else {
                sheet(sizes.sheet)
            };
            let under = changed_told(file.changed, screen.now);
            let under = if is_old { format!("old, {under}") } else { under };
            let versions = has_older.then(|| path.clone());
            Some(Shown { versions, ..plain(piece, file.name(), under) })
        }
        RowId::MoreFiles(file_type) => {
            let mark = mark_of(FileType::Other, materials.palette);
            let sheet = Piece::sheet(sizes.sheet, FileType::Other, materials, true, mark);
            let (name, under) = more_told(screen, *file_type);
            Some(plain(sheet, name, under))
        }
        _ => None,
    }
}

fn more_told(screen: &Screen, file_type: FileType) -> (String, String) {
    if screen.projects.is_unfolded(file_type) {
        return ("Show fewer".to_owned(), String::new());
    }
    let count = screen.hidden_files(file_type);
    (format!("{count} more"), if count == 1 { "file" } else { "files" }.to_owned())
}

fn paint_tools(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let manager = screen.projects.manager.map_or("Folder", |manager| manager.opens());
    let mut x = area.x;
    for (key, name, act) in [("y", manager, Act::OpenFolder), ("o", "Obsidian", Act::AddList)] {
        let button = Area::new(x, area.y, canvas.width_of(key) + canvas.width_of(name) + 3, 1);
        if button.right() > area.right() {
            break;
        }
        paint_button(canvas, button, key, name);
        screen.mark(button, Hit::Act(act));
        x = button.right() + 2;
    }
}

fn paint_tasks(
    canvas: &mut Canvas<'_, '_>,
    note: Area,
    is_wide: bool,
    materials: Materials,
    screen: &Screen,
) {
    paint_note(canvas, note, materials);
    paint_on(canvas, materials.note, |canvas| {
        let palette = canvas.palette;
        let inner = note.inset(2, 1);
        let link = "gl";
        let start = canvas.right(inner.right(), inner.y, link, Ink::new(palette.muted));
        canvas.press(Area::new(start, inner.y, 2, 1), Act::ShowInList);
        let title = format!("To do in {}", title_told(screen));
        let title = canvas.fit(&title, start - inner.x - 2);
        canvas.text(inner.x, inner.y, &title, Ink::new(palette.bright).bold());
        let top = if is_wide { 2 } else { 1 };
        let place = Area::new(inner.x, inner.y + top, inner.width, inner.height - top);
        let items = note_items(screen);
        if items.is_empty() {
            let end = canvas.text(place.x, place.y, "a", Ink::new(palette.accent).bold());
            let end = canvas.text(end + 1, place.y, "adds a task", Ink::new(palette.text));
            canvas.press(Area::new(place.x, place.y, end - place.x, 1), Act::Add);
        }
        list::paint(canvas, place, screen, &items);
    });
}

fn note_items(screen: &Screen) -> Vec<Item<'_>> {
    let mut items = Vec::new();
    let mut has_goals = false;
    for id in screen.note_rows() {
        if matches!(id, RowId::Goal(_)) && !std::mem::replace(&mut has_goals, true) {
            items.push(Item::Gap);
        }
        let row = id.clone();
        items.push(Item::row(id, move |canvas, line| paint_row(canvas, line, screen, &row)));
    }
    items
}

fn paint_one_list(canvas: &mut Canvas<'_, '_>, area: Area, screen: &Screen) {
    let is_among = screen.is_among_projects();
    let aside = if is_among { String::new() } else { files_told(screen) };
    let title = if is_among { "Projects".to_owned() } else { title_told(screen) };
    let inner = if area.height < 8 {
        Area::new(area.x + 2, area.y, area.width - 4, area.height)
    } else {
        panel(canvas, area, &title, &aside, true)
    };
    let row = |id: RowId| {
        let shown = id.clone();
        Item::row(id, move |canvas, line| paint_row(canvas, line, screen, &shown))
    };
    let mut items: Vec<Item<'_>> = Vec::new();
    if is_among {
        for line in screen.side_lines() {
            items.push(match line {
                Line::Gap => Item::Gap,
                Line::Heading(title) => Item::Named(title),
                Line::Row(id) => row(id),
            });
        }
        list::paint_with_place(canvas, inner, screen, &items, screen.chosen_row().as_ref());
        return;
    }
    items.extend(note_items(screen));
    for section in screen.sections() {
        if !items.is_empty() {
            items.push(Item::Gap);
        }
        if !section.title.is_empty() {
            items.push(Item::Named(section.title));
        }
        items.extend(section.rows.into_iter().map(row));
    }
    list::paint(canvas, inner, screen, &items);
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

fn paint_collection(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, file_type: FileType) {
    let palette = canvas.palette;
    let (mark, color) = mark_of(file_type, palette);
    canvas.text(line.x, line.y, mark, Ink::new(color));
    let count = screen.files_in(file_type).count().to_string();
    let end = canvas.right(line.right(), line.y, &count, Ink::new(palette.muted)) - 1;
    let is_chosen = screen.collection() == Some(file_type);
    let ink = if is_chosen { Ink::new(palette.bright).bold() } else { Ink::new(palette.text) };
    canvas.text(line.x + 2, line.y, &canvas.fit(&title_of_all(file_type), end - line.x - 2), ink);
}

fn title_of_all(file_type: FileType) -> String {
    match file_type {
        FileType::Other => file_type.title().to_owned(),
        _ => format!("All {}", file_type.title().to_lowercase()),
    }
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

fn paint_row(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, id: &RowId) {
    let muted = Ink::new(canvas.palette.muted);
    match id {
        RowId::Entry(reference) => {
            if let Some(task) = screen.entry(reference) {
                paint_entry(canvas, line, screen, task);
            }
        }
        RowId::Goal(reference) => {
            if let Some(goal) = screen.goal(reference) {
                let ink = Ink::new(color_of(canvas.palette, goal));
                let title = canvas.fit(&format!("→ {}", goal.title), line.width);
                canvas.text(line.x, line.y, &title, ink);
                screen.mark(line, Hit::ShowOnGoals(id.clone()));
            }
        }
        RowId::Project(list) => {
            if let Some(project) = screen.data.projects.get(list) {
                paint_name(canvas, line, screen, project);
            }
        }
        RowId::Collection(file_type) => paint_collection(canvas, line, screen, *file_type),
        RowId::Attachment(reference) => {
            if let Some(attachment) = screen.attachment(reference) {
                paint_attachment(canvas, line, screen, attachment);
            }
        }
        RowId::File(path) => {
            if let Some(file) = screen.file(path) {
                paint_file(canvas, line, screen, file);
            }
        }
        RowId::MoreFiles(file_type) => {
            let (count, what) = more_told(screen, *file_type);
            canvas.text(line.x + 3, line.y, &format!("{count} {what}"), muted);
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

fn paint_file(canvas: &mut Canvas<'_, '_>, line: Area, screen: &Screen, file: &FileNow) {
    let palette = canvas.palette;
    let muted = Ink::new(palette.muted);
    let version =
        screen.contents().map_or(Version::Newest { older: 0 }, |contents| contents.version(&file.path));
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
