use super::{Typing, Ui};
use crate::canvas::Area;
use crate::choices::{Choice, Maker, Pick};
use crate::desk::{Desk, OnDesk, Way, Zone};
use crate::keys::Act;
use crate::managers::{Manager, Managers, Shown};
use crate::obsidian::{Vault, link_to_note, vault_of};
use crate::page::Page;
use crate::pages::projects::{mark_of, place_of_preview};
use crate::preview::{Picture, Preview};
use crate::projects::{Contents, Previewed};
use crate::screen::{RowId, Screen};
use crate::theme::Palette;
use jiff::Timestamp;
use life_core::files::{
    FileType, Place, best_places, is_a_path, name_of, path_from_text, places_in, text_of_path, typed_places,
};
use life_core::filter::Filter;
use life_core::layout::on_us_layout;
use life_core::project::{Attachment, Project, attach, detach};
use opentui::native::Image;
use opentui::prelude::*;
use opentui::widget::ImageView;
use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

const MOST_FOUND: usize = 40;
const MOST_SUGGESTED: usize = 6;
const LONGEST_PLACE: usize = 36;
const SCROLLED_ROWS: isize = 10;
const ASKS_FOR_A_NAME: &str = "Type a part of its name, or a path like ~/Documents";
const LOOKING: &str = "Looking through your folders…";
const HOW_TO_ATTACH: &str = "Enter attaches or takes off, Tab goes into a folder, Esc ends";

fn rows_of(screen: &Screen, zone: Zone) -> Vec<RowId> {
    match zone {
        Zone::Folders => screen.project_rows(),
        Zone::Note => screen.note_rows(),
        Zone::Things => screen.sections().into_iter().flat_map(|section| section.rows).collect(),
    }
}

struct Wake;

enum News {
    Contents(String, Contents),
    Places(Vec<Place>),
    Managers(Managers),
    Preview(Previewed),
}

pub(super) struct Files {
    heard: Receiver<News>,
    tell: Sender<News>,
    is_reading: Cell<bool>,
    is_indexing: Cell<bool>,
    places: RefCell<Arc<Vec<Place>>>,
    managers: OnceCell<Managers>,
    is_asking_for_managers: Cell<bool>,
    is_reading_a_file: Cell<bool>,
    picture: ImageView,
    shown: RefCell<Option<(PathBuf, Timestamp)>>,
    room: Cell<(i32, i32)>,
}

impl Files {
    pub(super) fn new(app: &App) -> Self {
        let (tell, heard) = channel();
        Self {
            heard,
            tell,
            is_reading: Cell::new(false),
            is_indexing: Cell::new(false),
            places: RefCell::default(),
            managers: OnceCell::new(),
            is_asking_for_managers: Cell::new(false),
            is_reading_a_file: Cell::new(false),
            picture: ImageView::new(app).absolute().visible(false),
            shown: RefCell::default(),
            room: Cell::default(),
        }
    }

    pub(super) fn picture(&self) -> &ImageView {
        &self.picture
    }

    pub(super) fn set_room(&self, width: i32, height: i32) {
        self.room.set((width, height));
    }

    fn body(&self) -> Area {
        let (width, height) = self.room.get();
        Screen::inside(Area::new(0, 0, width, height)).2
    }
}

fn is_there<T>(value: &RefCell<Option<T>>) -> bool {
    value.borrow().is_some()
}

fn shortened(place: &str) -> String {
    let count = place.chars().count();
    if count <= LONGEST_PLACE {
        return place.to_owned();
    }
    let end: String = place.chars().skip(count + 1 - LONGEST_PLACE).collect();
    let from = end.find('/').unwrap_or_default();
    format!("…{}", &end[from..])
}

struct Offer {
    home: PathBuf,
    palette: Palette,
    attached: Vec<PathBuf>,
}

impl Offer {
    fn choice(&self, path: &Path, is_folder: bool) -> Choice {
        let is_attached = self.attached.iter().any(|attached| attached == path);
        let beside = path.parent().map(|parent| shortened(&text_of_path(parent, &self.home)));
        let (mark, color) =
            if is_folder { ("▸", self.palette.accent) } else { mark_of(FileType::of(path), self.palette) };
        let name = if path == self.home { "~".to_owned() } else { name_of(path) };
        Choice::new(name, Pick::Attach(text_of_path(path, &self.home)))
            .aside(beside.unwrap_or_default())
            .marked(mark, color)
            .current(is_attached)
    }

    fn found(&self, places: &[Place], typed: &str, most: usize) -> Vec<Choice> {
        let best = best_places(places, typed, most);
        best.iter().map(|place| self.choice(&place.path, place.is_folder)).collect()
    }

    fn answer(&self, places: &[Place], typed: &str) -> Vec<Choice> {
        if is_a_path(typed) {
            let typed = typed_places(typed, &self.home, MOST_FOUND);
            return typed.iter().map(|(path, is_folder)| self.choice(path, *is_folder)).collect();
        }
        match self.found(places, typed, MOST_FOUND) {
            found if found.is_empty() => self.found(places, &on_us_layout(typed), MOST_FOUND),
            found => found,
        }
    }

    fn at_first(&self, places: &[Place], title: &str) -> Vec<Choice> {
        let attached = self.attached.iter().map(|path| self.choice(path, path.is_dir()));
        let suggested = best_places(places, title, MOST_SUGGESTED);
        let suggested = suggested.iter().filter(|place| !self.attached.contains(&place.path));
        attached.chain(suggested.map(|place| self.choice(&place.path, place.is_folder))).collect()
    }
}

impl Ui {
    pub(super) fn is_on_projects(&self) -> bool {
        self.0.screen.with(Screen::is_on_projects)
    }

    pub(super) fn project(&self) -> Option<Project> {
        self.0.screen.with(|screen| screen.project().cloned())
    }

    pub(super) fn listen_to_files(&self) {
        let ui = self.clone();
        self.0.app.on_message(move |_, _: &Wake| ui.hear_of_files());
        let ui = self.clone();
        self.0.app.on_key_capture(move |_, _| ui.follow_files());
        let ui = self.clone();
        self.0.app.on_mouse(move |_, _| ui.follow_files());
    }

    fn find_in_background(&self, work: impl FnOnce() -> News + Send + 'static) {
        let (proxy, tell) = (self.0.app.proxy(), self.0.files.tell.clone());
        thread::spawn(move || {
            let _ = tell.send(work());
            let _ = proxy.send(Wake);
        });
    }

    fn hear_of_files(&self) {
        let files = &self.0.files;
        while let Ok(news) = files.heard.try_recv() {
            match news {
                News::Contents(list, contents) => {
                    files.is_reading.set(false);
                    self.0.screen.update(|screen| screen.put_contents(list, contents));
                    self.renew_found();
                }
                News::Places(places) => {
                    files.is_indexing.set(false);
                    *files.places.borrow_mut() = Arc::new(places);
                    self.renew_attach();
                }
                News::Managers(managers) => {
                    let _ = files.managers.set(managers);
                    self.show_manager();
                }
                News::Preview(previewed) => {
                    files.is_reading_a_file.set(false);
                    self.0.screen.update(|screen| screen.projects.preview = Some(previewed));
                }
            }
        }
        self.follow_files();
    }

    pub(super) fn follow_files(&self) {
        self.look_at_files();
        let ui = self.clone();
        self.0.app.defer(move |_| {
            ui.read_selected_file();
            ui.place_picture();
        });
    }

    fn preview_to_read(&self) -> Option<(PathBuf, Timestamp)> {
        let body = self.0.files.body();
        self.0.screen.with(|screen| {
            let wanted = screen.wants_a_preview()?;
            place_of_preview(body, screen).map(|_| wanted)
        })
    }

    fn read_selected_file(&self) {
        let files = &self.0.files;
        if files.is_reading_a_file.get() {
            return;
        }
        let Some((path, changed)) = self.preview_to_read() else { return };
        files.is_reading_a_file.set(true);
        self.find_in_background(move || {
            let shown = Preview::read(&path);
            News::Preview(Previewed { path, changed, shown })
        });
    }

    fn is_page_covered(&self) -> bool {
        *self.0.typing.borrow() != Typing::Nothing
            || is_there(&self.0.form)
            || self.0.overlay.is_open()
            || self.is_reminding()
            || self.is_asking()
            || self.0.screen.with(|screen| screen.help || screen.picker.is_some())
    }

    fn picture_to_show(&self) -> Option<(PathBuf, Timestamp, Picture, Area)> {
        if self.is_page_covered() {
            return None;
        }
        let body = self.0.files.body();
        self.0.screen.with(|screen| {
            let path = match screen.selected()? {
                RowId::File(path) if screen.is_on_projects() => path,
                _ => return None,
            };
            let changed = screen.projects.preview.as_ref()?.changed;
            match screen.preview_of(path)? {
                Preview::Picture(picture) => {
                    Some((path.clone(), changed, picture.clone(), place_of_preview(body, screen)?))
                }
                _ => None,
            }
        })
    }

    fn place_picture(&self) {
        let files = &self.0.files;
        let view = &files.picture;
        let Some((path, changed, picture, place)) = self.picture_to_show() else {
            view.visible(false);
            return;
        };
        let wanted = Some((path, changed));
        if *files.shown.borrow() != wanted {
            let session = self.0.app.session();
            let image = Image::from_rgba(session.context(), picture.width, picture.height, &picture.pixels);
            view.image(image.ok());
            *files.shown.borrow_mut() = wanted;
        }
        let (width, height) =
            view.fitted_size(place.width.max(0) as u32, place.height.max(0) as u32, view.cell_aspect());
        let left = place.x + (place.width - width as i32) / 2;
        view.width(width)
            .height(height)
            .position(Edge::Left, left.max(0) as u32)
            .position(Edge::Top, place.y.max(0) as u32)
            .visible(width > 0 && height > 0);
    }

    pub fn place_of_picture(&self) -> Option<(PathBuf, Area)> {
        self.picture_to_show().map(|(path, _, _, place)| (path, place))
    }

    fn folders_to_look_into(&self) -> Option<(String, Vec<String>)> {
        let is_wanted = self.is_on_projects() || self.is_finding();
        is_wanted.then(|| self.0.screen.with(Screen::wants_a_look)).flatten()
    }

    pub(super) fn look_at_files(&self) {
        let files = &self.0.files;
        if self.is_on_projects()
            && files.managers.get().is_none()
            && !files.is_asking_for_managers.replace(true)
        {
            let ask = self.0.options.outside.managers.clone();
            self.find_in_background(move || News::Managers(ask()));
        }
        if files.is_reading.get() {
            return;
        }
        let Some((list, paths)) = self.folders_to_look_into() else { return };
        files.is_reading.set(true);
        let home = self.0.options.outside.home.clone();
        self.find_in_background(move || News::Contents(list, Contents::read(paths, &home)));
    }

    pub(super) fn look_again(&self) {
        if self.is_on_projects() {
            self.0.screen.update(|screen| screen.projects.grow_stale());
            self.look_at_files();
        }
    }

    pub fn is_looking_at_files(&self) -> bool {
        let files = &self.0.files;
        let waits_for_managers = files.is_asking_for_managers.get() && files.managers.get().is_none();
        let waits_for_files = self.folders_to_look_into().is_some();
        let waits_for_a_preview = files.is_reading_a_file.get() || self.preview_to_read().is_some();
        waits_for_files
            || waits_for_a_preview
            || files.is_reading.get()
            || files.is_indexing.get()
            || waits_for_managers
    }

    fn managers(&self) -> &Managers {
        self.0.files.managers.get_or_init(|| (self.0.options.outside.managers)())
    }

    fn manager(&self) -> Manager {
        let managers = self.managers();
        self.0.screen.with(|screen| managers.chosen(screen.tasks.views.manager()))
    }

    fn show_manager(&self) {
        let manager = self.manager();
        self.0.screen.update(|screen| screen.projects.manager = Some(manager));
    }

    pub(super) fn choose_manager(&self) {
        let managers = self.managers();
        let chosen = self.0.screen.with(|screen| screen.tasks.views.manager().map(str::to_owned));
        let usual = Choice::new(format!("As the system does: {}", managers.usual.name), Pick::Manager(None));
        let mut choices = vec![usual.aside("usual").current(chosen.is_none())];
        choices.extend(managers.installed.iter().map(|manager| {
            let place = if manager.is_in_terminal { "in this terminal" } else { "in its own window" };
            let is_current = chosen.as_deref() == Some(manager.program);
            Choice::new(manager.name, Pick::Manager(Some(manager.program))).aside(place).current(is_current)
        }));
        self.choose("Open folders in", Vec::new(), choices, None);
    }

    pub(super) fn use_manager(&self, program: Option<&'static str>) {
        self.0.screen.update(|screen| screen.tasks.views.choose_manager(program));
        self.remember_views();
        self.show_manager();
        self.say(&format!("Folders open in {}", self.manager().name));
    }

    pub(super) fn act_on_projects(&self, act: Act) -> bool {
        if self.0.screen.with(Screen::shows_a_large_preview) && self.act_on_large_preview(act) {
            return true;
        }
        if act == Act::NextView {
            self.show_next_projects_view();
            return true;
        }
        if self.is_on_board() && self.act_on_board(act) {
            return true;
        }
        let is_on_board = self.is_on_board();
        let selected = self.selected();
        let is_on_a_task = matches!(selected, Some(RowId::Entry(_)));
        match act {
            Act::Toggle if matches!(selected, Some(RowId::File(_))) => self.look_closer(true),
            Act::Fold => self.turn_versions(),
            Act::Down | Act::Up | Act::Left | Act::Right if self.has_a_desk() => {
                self.step_on_desk(match act {
                    Act::Down => Way::Down,
                    Act::Up => Way::Up,
                    Act::Left => Way::Left,
                    _ => Way::Right,
                })
            }
            Act::Close | Act::Down | Act::Up | Act::Left | Act::Right if is_on_board => return false,
            Act::NextPane if self.has_a_desk() => self.go_to_zone(1),
            Act::PreviousPane if self.has_a_desk() => self.go_to_zone(2),
            Act::Down => self.step_within(1),
            Act::Up => self.step_within(-1),
            Act::First => self.step_within(isize::MIN / 2),
            Act::Last => self.step_within(isize::MAX / 2),
            Act::Left => self.select_project(),
            Act::Right => self.enter_project(),
            Act::NextPane | Act::PreviousPane if self.0.screen.with(Screen::is_among_projects) => {
                self.enter_project();
            }
            Act::NextPane | Act::PreviousPane => self.select_project(),
            Act::Close
                if !self.0.screen.with(|screen| screen.message.is_some() || screen.is_among_projects()) =>
            {
                self.select_project();
            }
            Act::Longer => self.open_attach(),
            Act::OpenFolder => self.open_folder(),
            Act::AddList => self.open_obsidian(),
            Act::Arrange => self.choose_manager(),
            Act::ShowInList if !is_on_a_task => self.show_tasks_of_project(),
            Act::Priority if matches!(selected, Some(RowId::Project(_))) => self.choose_color(),
            Act::Drop if matches!(selected, Some(RowId::Goal(_))) => {
                self.say("A goal is dropped on Goals. Press Enter to open it there");
            }
            Act::Edit => match selected {
                Some(id @ RowId::Project(_)) => self.rename(id),
                Some(RowId::Attachment(_) | RowId::File(_)) => {
                    self.say("Life never renames files. y shows it in your file manager");
                }
                _ => return false,
            },
            Act::Toggle | Act::Open => match selected {
                Some(RowId::Goal(_)) if act == Act::Toggle => self.perform(Act::Open),
                None => self.open_attach(),
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    fn act_on_large_preview(&self, act: Act) -> bool {
        match act {
            Act::Down => self.step_among_files(1),
            Act::Up => self.step_among_files(-1),
            Act::First => self.step_among_files(isize::MIN / 2),
            Act::Last => self.step_among_files(isize::MAX / 2),
            Act::MoveDown => self.scroll_preview(SCROLLED_ROWS, 0),
            Act::MoveUp => self.scroll_preview(-SCROLLED_ROWS, 0),
            Act::Right => self.scroll_preview(0, 1),
            Act::Left if self.0.screen.with(|screen| screen.projects.scrolled.1 > 0) => {
                self.scroll_preview(0, -1);
            }
            Act::Toggle | Act::Close | Act::Left | Act::NextPane | Act::PreviousPane => {
                self.look_closer(false);
            }
            _ => return false,
        }
        true
    }

    fn look_closer(&self, is_large: bool) {
        if !is_large {
            self.0.history.borrow_mut().returns();
        }
        self.0.screen.update(|screen| screen.projects.look_closer(is_large));
    }

    fn scroll_preview(&self, rows: isize, columns: isize) {
        self.0.screen.update(|screen| {
            let (all_rows, all_columns) = match screen.selected_preview() {
                Some(Preview::Sheet(sheet)) => (sheet.rows.len(), sheet.all_columns),
                Some(Preview::Text(lines)) => (lines.len(), 1),
                _ => return,
            };
            let (row, column) = screen.projects.scrolled;
            let moved = |from: usize, by: isize, all: usize| {
                from.saturating_add_signed(by).min(all.saturating_sub(1))
            };
            screen.projects.scrolled = (moved(row, rows, all_rows), moved(column, columns, all_columns));
        });
    }

    fn step_among_files(&self, by: isize) {
        let (files, selected) = self.0.screen.with(|screen| {
            let is_file = |row: &RowId| matches!(row, RowId::File(_));
            let files: Vec<RowId> = screen.rows_of_project().into_iter().filter(is_file).collect();
            (files, screen.selected().cloned())
        });
        self.0.screen.update(|screen| screen.projects.scrolled = (0, 0));
        self.step_through(files, selected, by);
    }

    fn turn_versions(&self) {
        let is_turned = self.0.screen.update(Screen::turn_versions);
        if !is_turned {
            self.say("There are no older versions here. z shows them under a file that has them");
        }
    }

    fn step_through(&self, rows: Vec<RowId>, selected: Option<RowId>, by: isize) {
        let last = rows.len().saturating_sub(1);
        let at = selected.and_then(|id| rows.iter().position(|row| *row == id));
        let next = at.map_or(0, |at| (at as isize).saturating_add(by).clamp(0, last as isize) as usize);
        self.select(rows.into_iter().nth(next));
    }

    fn step_within(&self, by: isize) {
        let (rows, selected) = self.0.screen.with(|screen| {
            let selected = screen.selected().cloned();
            let zone = selected.as_ref().map_or(Zone::Folders, Zone::of);
            let rows = match zone {
                Zone::Folders => screen.project_rows(),
                _ if self.has_a_desk() => rows_of(screen, zone),
                _ => screen.rows_of_project(),
            };
            (rows, selected)
        });
        self.step_through(rows, selected, by);
    }

    fn desk(&self) -> Option<Desk> {
        let body = self.0.files.body();
        self.0.screen.with(|screen| Desk::of(body, screen))
    }

    fn has_a_desk(&self) -> bool {
        Desk::fits(self.0.files.body())
    }

    fn step_on_desk(&self, way: Way) {
        let next = self.desk().and_then(|desk| self.0.screen.with(|screen| desk.step(screen, way)));
        if next.is_some() {
            self.select(next);
        } else if self.selected().is_none() {
            self.select_project();
        }
    }

    fn go_to_zone(&self, by: usize) {
        const ZONES: [Zone; 3] = [Zone::Folders, Zone::Things, Zone::Note];
        let next = self.0.screen.with(|screen| {
            let zone = screen.selected().map_or(Zone::Folders, Zone::of);
            let at = ZONES.iter().position(|one| *one == zone).unwrap_or_default();
            let mut others = (1..ZONES.len()).map(|step| ZONES[(at + step * by) % ZONES.len()]);
            others.find_map(|zone| match zone {
                Zone::Folders => screen.chosen_row(),
                zone => rows_of(screen, zone).into_iter().next(),
            })
        });
        self.select(next);
    }

    pub(super) fn do_on_desk(&self, what: OnDesk) {
        match what {
            OnDesk::NewProject => self.open_capture(Typing::New, "project "),
            OnDesk::Versions(newest) => {
                self.select(Some(RowId::File(newest)));
                self.turn_versions();
            }
        }
    }

    fn select_project(&self) {
        self.select(self.0.screen.with(Screen::chosen_row));
    }

    fn enter_project(&self) {
        let first = self.0.screen.with(|screen| {
            let rows = screen.rows_of_project();
            let is_file = |id: &&RowId| Zone::of(id) == Zone::Things;
            rows.iter().find(is_file).or(rows.first()).cloned()
        });
        match first {
            _ if !self.0.screen.with(Screen::is_among_projects) => {}
            Some(first) => self.select(Some(first)),
            None => self.open_attach(),
        }
    }

    pub(super) fn show_tasks_of_project(&self) {
        if let Some(project) = self.project() {
            self.show_filter(&Filter::List(project.list));
        }
    }

    pub(super) fn open_on_projects(&self, id: &RowId) {
        match id {
            RowId::Project(_) | RowId::Collection(_) => self.enter_project(),
            RowId::File(path) => self.open_file(path),
            RowId::MoreFiles(file_type) => self.0.screen.update(|screen| {
                let place = screen.rows_of_project().iter().position(|row| row == id);
                screen.projects.fold(*file_type);
                let next = place.and_then(|place| screen.rows_of_project().into_iter().nth(place));
                if let Some(first) = next.filter(|row| matches!(row, RowId::File(_))) {
                    screen.choose_row(first);
                }
            }),
            RowId::Attachment(reference) => {
                if let Some(path) = self.path_of(reference) {
                    if path.is_file() {
                        self.open_file(&path)
                    } else {
                        self.show_folder_of(Shown::folder(&path))
                    }
                }
            }
            _ => {}
        }
    }

    fn path_of(&self, attachment: &str) -> Option<PathBuf> {
        self.0.screen.with(|screen| {
            screen.attachment(attachment).map(|attachment| screen.projects.path_of(attachment))
        })
    }

    fn open_file(&self, path: &Path) {
        if !path.exists() {
            self.complain(&format!("{} is not there any more", name_of(path)));
            self.look_again();
            return;
        }
        let note = link_to_note(&(self.0.options.outside.vaults)(), path);
        let Some(link) = note.clone().or_else(|| path.to_str().map(str::to_owned)) else {
            self.complain("Life cannot open a file with such a name. y opens its folder");
            return;
        };
        let place = if note.is_some() { " in Obsidian" } else { "" };
        match (self.0.options.open_link)(&link) {
            Ok(()) => self.say(&format!("Opened {}{place}", name_of(path))),
            Err(error) => self.complain(&format!("Could not open the file: {error}")),
        }
    }

    fn folder_of_selected(&self) -> Option<Shown> {
        let of_project = |project: Option<Project>| {
            let first = project?.attachments.first().map(|attachment| attachment.path.clone())?;
            let path = path_from_text(&first, &self.0.options.outside.home);
            Some(if path.is_file() { Shown::file(&path) } else { Shown::folder(&path) })
        };
        match self.selected() {
            Some(RowId::File(path)) => Some(Shown::file(&path)),
            Some(RowId::Attachment(reference)) => self.path_of(&reference).map(|path| Shown::folder(&path)),
            _ => of_project(self.project()),
        }
    }

    fn open_folder(&self) {
        match self.folder_of_selected() {
            Some(shown) => self.show_folder_of(shown),
            None if self.project().is_none() => self.say("Choose a file first, then y opens its folder"),
            None => self.say("Nothing is attached to this project yet. Press + to attach a folder"),
        }
    }

    fn show_folder_of(&self, shown: Shown) {
        if !shown.folder.is_dir() {
            self.complain(&format!("{} is not on this computer", self.told_path(&shown.folder)));
            return;
        }
        let manager = self.manager();
        let ui = self.clone();
        let open = move || {
            let opened = (ui.0.options.outside.show)(&manager, &shown);
            match opened {
                Ok(()) if manager.is_in_terminal => {
                    ui.say(&format!("Back from {}", manager.name));
                    ui.look_again();
                }
                Ok(()) => ui.say(&format!("Opened {}", ui.told_path(&shown.folder))),
                Err(error) => ui.complain(&format!("Could not start {}: {error}", manager.name)),
            }
        };
        if manager.is_in_terminal { self.0.app.release_terminal(move |_| open()) } else { open() }
    }

    fn told_path(&self, path: &Path) -> String {
        text_of_path(path, &self.0.options.outside.home)
    }

    pub(super) fn open_obsidian(&self) {
        let vaults = (self.0.options.outside.vaults)();
        let Some((link, name)) = self.note_to_open(&vaults) else {
            self.say("Life found no Obsidian vault on this computer");
            return;
        };
        match (self.0.options.open_link)(&link) {
            Ok(()) => self.say(&format!("Opened {name} in Obsidian")),
            Err(error) => self.complain(&format!("Could not open Obsidian: {error}")),
        }
    }

    fn note_to_open(&self, vaults: &[Vault]) -> Option<(String, String)> {
        let of_vault = |vault: &Vault| (vault.link(), vault.name());
        let in_vault = |path: &PathBuf| {
            let note = link_to_note(vaults, path).map(|link| (link, name_of(path)));
            note.or_else(|| vault_of(vaults, path).map(of_vault))
        };
        let attached = |attachments: &[Attachment]| -> Vec<PathBuf> {
            attachments.iter().map(|held| path_from_text(&held.path, &self.0.options.outside.home)).collect()
        };
        let is_here = self.is_on_projects();
        let selected = match self.selected().filter(|_| is_here) {
            Some(RowId::File(path)) => Some(path),
            Some(RowId::Attachment(reference)) => self.path_of(&reference),
            _ => None,
        };
        let project = self.project().filter(|_| is_here);
        let paths = project.map(|project| attached(&project.attachments)).unwrap_or_default();
        let note = || paths.iter().find(|path| link_to_note(vaults, path).is_some()).and_then(in_vault);
        selected
            .as_ref()
            .and_then(in_vault)
            .or_else(note)
            .or_else(|| paths.iter().find_map(in_vault))
            .or_else(|| vaults.first().map(of_vault))
    }

    pub(super) fn let_go_on_projects(&self, id: &RowId) {
        let held = |reference: &str| self.0.screen.with(|screen| screen.attachment(reference).cloned());
        let attachment = match id {
            RowId::Project(_) => return self.let_go_of_a_list(),
            RowId::Attachment(reference) => held(reference),
            RowId::File(path) => self.0.screen.with(|screen| screen.attachment_of(path).cloned()),
            _ => return,
        };
        match attachment {
            Some(attachment) => self.take_off(&attachment),
            None => self.say("Life never deletes files. y opens its folder in your file manager"),
        }
    }

    fn take_off(&self, attachment: &Attachment) {
        if self.commit(vec![detach(&attachment.reference)]).is_some() {
            self.say(&format!("No longer attached: {}. Nothing is deleted, u undoes", attachment.path));
        }
    }

    pub(super) fn open_attach(&self) {
        if !self.is_on_projects() {
            self.go(Page::Projects);
        }
        let Some(project) = self.project() else {
            let has_projects = self.0.screen.with(|screen| !screen.data.projects.all.is_empty());
            self.say(if has_projects {
                "Choose a project first, then + attaches files to it"
            } else {
                "Make a project first: press a and type project Blog"
            });
            return;
        };
        if !self.0.files.is_indexing.replace(true) {
            let home = self.0.options.outside.home.clone();
            self.find_in_background(move || News::Places(places_in(&home)));
        }
        self.offer_places(&project);
    }

    fn offer_places(&self, project: &Project) {
        let places = self.0.files.places.borrow().clone();
        let palette = self.0.screen.with(|screen| screen.palette);
        let home = self.0.options.outside.home.clone();
        let attached = project.attachments.iter().map(|held| path_from_text(&held.path, &home)).collect();
        let offer = Offer { home, palette, attached };
        let at_first = offer.at_first(&places, &project.title);
        let says = if places.is_empty() { LOOKING } else { ASKS_FOR_A_NAME };
        let search: Maker = Box::new(move |typed| offer.answer(&places, typed));
        self.choose(&format!("Attach to {}", project.title), vec![project.list.clone()], at_first, None);
        self.0.chooser.search_with(search, says);
        self.hint_in_chooser(HOW_TO_ATTACH);
    }

    fn renew_attach(&self) {
        if !self.is_choosing() || !self.0.chooser.is_searching() {
            return;
        }
        let typed = self.0.chooser.typed();
        if let Some(project) = self.project() {
            self.offer_places(&project);
            self.type_in_chooser(&typed);
        }
    }

    pub(super) fn go_into_place(&self) -> bool {
        let Some(Pick::Attach(path)) = self.0.chooser.picked().filter(|_| self.0.chooser.is_searching())
        else {
            return false;
        };
        let is_folder = path_from_text(&path, &self.0.options.outside.home).is_dir();
        if is_folder {
            self.type_in_chooser(&format!("{}/", path.trim_end_matches('/')));
        }
        is_folder
    }

    pub(super) fn attach_or_take_off(&self, targets: &[String], path: &str) {
        let Some(list) = targets.first() else { return };
        let held = self.0.screen.with(|screen| {
            let project = screen.data.projects.get(list)?;
            let wanted = path_from_text(path, &screen.projects.home);
            project.attachments.iter().find(|held| screen.projects.path_of(held) == wanted).cloned()
        });
        let (change, said) = match held {
            Some(held) => (detach(&held.reference), format!("Taken off: {path}")),
            None => (attach(list, path), format!("Attached: {path}")),
        };
        if self.commit(vec![change]).is_none() {
            return;
        }
        if let Some(project) = self.project() {
            self.offer_places(&project);
            self.hint_in_chooser(&format!("{said}. Type another, or Esc"));
        }
    }
}
