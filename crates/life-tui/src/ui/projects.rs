use super::Ui;
use crate::choices::{Choice, Maker, Pick};
use crate::keys::Act;
use crate::managers::{Manager, Managers, Shown};
use crate::obsidian::{Vault, link_to_note, vault_of};
use crate::page::Page;
use crate::pages::projects::mark_of;
use crate::projects::Contents;
use crate::screen::{RowId, Screen};
use crate::theme::Palette;
use life_core::files::{
    FileType, Place, best_places, is_a_path, name_of, path_from_text, places_in, text_of_path, typed_places,
};
use life_core::filter::Filter;
use life_core::layout::on_us_layout;
use life_core::project::{Attachment, Project, attach, detach};
use std::cell::{Cell, OnceCell, RefCell};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

const MOST_FOUND: usize = 40;
const MOST_SUGGESTED: usize = 6;
const LONGEST_PLACE: usize = 36;
const ASKS_FOR_A_NAME: &str = "Type a part of its name, or a path like ~/Documents";
const LOOKING: &str = "Looking through your folders…";
const HOW_TO_ATTACH: &str = "Enter attaches or takes off, Tab goes into a folder, Esc ends";

struct Wake;

enum News {
    Contents(String, Contents),
    Places(Vec<Place>),
    Managers(Managers),
}

pub(super) struct Files {
    heard: Receiver<News>,
    tell: Sender<News>,
    is_reading: Cell<bool>,
    is_indexing: Cell<bool>,
    places: RefCell<Arc<Vec<Place>>>,
    managers: OnceCell<Managers>,
    is_asking_for_managers: Cell<bool>,
}

impl Default for Files {
    fn default() -> Self {
        let (tell, heard) = channel();
        Self {
            heard,
            tell,
            is_reading: Cell::new(false),
            is_indexing: Cell::new(false),
            places: RefCell::default(),
            managers: OnceCell::new(),
            is_asking_for_managers: Cell::new(false),
        }
    }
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

    fn project(&self) -> Option<Project> {
        self.0.screen.with(|screen| screen.project().cloned())
    }

    pub(super) fn listen_to_files(&self) {
        let ui = self.clone();
        self.0.app.on_message(move |_, _: &Wake| ui.hear_of_files());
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
            }
        }
        self.look_at_files();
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
        let Some((list, paths)) = self.0.screen.with(Screen::wants_a_look) else { return };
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
        let waits_for_files = self.0.screen.with(|screen| screen.wants_a_look().is_some());
        waits_for_files || files.is_reading.get() || files.is_indexing.get() || waits_for_managers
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
        let selected = self.selected();
        let is_on_a_task = matches!(selected, Some(RowId::Entry(_)));
        match act {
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
            Act::Edit => match selected {
                Some(id @ RowId::Project(_)) => self.rename(id),
                Some(RowId::Attachment(_) | RowId::File(_)) => {
                    self.say("Life never renames files. y shows it in your file manager");
                }
                _ => return false,
            },
            Act::Toggle | Act::Open => match selected {
                Some(RowId::List(_)) => self.show_tasks_of_project(),
                None => self.open_attach(),
                _ => return false,
            },
            _ => return false,
        }
        true
    }

    fn step_within(&self, by: isize) {
        let (rows, selected) = self.0.screen.with(|screen| {
            let is_among = screen.is_among_projects();
            let rows = if is_among { screen.project_rows() } else { screen.rows_of_project() };
            (rows, screen.selected().cloned())
        });
        let last = rows.len().saturating_sub(1);
        let at = selected.and_then(|id| rows.iter().position(|row| *row == id));
        let next = at.map_or(0, |at| (at as isize).saturating_add(by).clamp(0, last as isize) as usize);
        self.select(rows.into_iter().nth(next));
    }

    fn select_project(&self) {
        self.select(self.project().map(|project| RowId::Project(project.list)));
    }

    fn enter_project(&self) {
        let first = self.0.screen.with(|screen| {
            let rows = screen.rows_of_project();
            let is_file = |id: &&RowId| !matches!(id, RowId::Entry(_) | RowId::List(_));
            rows.iter().find(is_file).or(rows.first()).cloned()
        });
        match first {
            _ if !self.0.screen.with(Screen::is_among_projects) => {}
            Some(first) => self.select(Some(first)),
            None => self.open_attach(),
        }
    }

    fn show_tasks_of_project(&self) {
        if let Some(project) = self.project() {
            self.show_filter(&Filter::List(project.list));
        }
    }

    pub(super) fn open_on_projects(&self, id: &RowId) {
        match id {
            RowId::Project(_) => self.enter_project(),
            RowId::File(path) => self.open_file(path),
            RowId::MoreFiles(file_type) => {
                self.0.screen.update(|screen| screen.projects.fold(*file_type));
            }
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
        let link = note.clone().unwrap_or_else(|| path.to_string_lossy().into_owned());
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
            self.say("Make a project first: press a and type project Blog");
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
