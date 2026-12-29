use super::{Typing, Ui};
use crate::choices::{Choice, Maker, Pick};
use crate::screen::{RowId, Screen, counted};
use crate::tasks::{ARCHIVED, Column};
use life_core::arrange::{Arrangement, GroupKey, Grouping};
use life_core::event::Value;
use life_core::filter::Filter;
use life_core::lists::{
    self, add_section, drop_list, list_named, move_section, put_in_state, remove_section, rename_section,
};
use life_core::matrix::{self, Quarter};
use life_core::schema::LIST_COLORS;
use life_core::tasks::{List, ListState};
use life_core::views::{Shelf, TasksView};
use life_core::{Change, fields};

const ONLY_LISTS: &str = "That works on your own lists. Press o to make one";

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Naming {
    List,
    Section(String),
    RenamedList(String),
    RenamedSection { list: String, section: String },
    RenamedFolder(String),
    Field(Quarter),
    Filter,
    RenamedFilter(String),
}

impl Naming {
    pub(super) const fn title(&self) -> &'static str {
        match self {
            Self::List => "New list",
            Self::Section(_) => "New section",
            Self::Filter => "New filter",
            Self::RenamedList(_)
            | Self::RenamedSection { .. }
            | Self::RenamedFolder(_)
            | Self::RenamedFilter(_)
            | Self::Field(_) => "New name",
        }
    }
}

impl Ui {
    fn chosen_list(&self) -> Option<List> {
        self.0.screen.with(|screen| {
            let filter = match screen.selected()? {
                RowId::List(filter) => filter,
                RowId::Folder(_) => return None,
                RowId::Project(list) => return screen.data.tasks.list(list).cloned(),
                _ => &screen.tasks.which,
            };
            filter.list(&screen.data.tasks).cloned()
        })
    }

    fn list(&self, reference: &str) -> Option<List> {
        self.0.screen.with(|screen| screen.data.tasks.list(reference).cloned())
    }

    fn own_list(&self) -> Option<List> {
        let list = self.chosen_list();
        if list.is_none() {
            self.say(ONLY_LISTS);
        }
        list
    }

    pub(super) fn name_a_list(&self) {
        self.open_capture(Typing::Naming(Naming::List), "");
    }

    pub(super) fn name_a_section(&self) {
        if let Some(list) = self.own_list() {
            self.open_capture(Typing::Naming(Naming::Section(list.reference)), "");
        }
    }

    pub(super) fn rename(&self, id: RowId) {
        let (naming, title) = match id {
            RowId::List(Filter::List(list)) | RowId::Project(list) => {
                let title = self.list(&list).map(|list| list.title).unwrap_or_default();
                (Naming::RenamedList(list), title)
            }
            RowId::List(Filter::Own(own)) => {
                let title = self.own_filter(&own).map(|filter| filter.title).unwrap_or_default();
                (Naming::RenamedFilter(own), title)
            }
            RowId::Folder(name) if name != ARCHIVED => (Naming::RenamedFolder(name.clone()), name),
            RowId::Group(GroupKey::Section(Some(section))) => {
                let Some(list) = self.own_list() else { return };
                (Naming::RenamedSection { list: list.reference, section: section.clone() }, section)
            }
            RowId::Group(GroupKey::Quarter(Some(quarter))) => {
                let title = self.0.screen.with(|screen| screen.data.tasks.matrix.rule(quarter).title.clone());
                (Naming::Field(quarter), title)
            }
            _ => {
                self.say("This name is fixed. Your own lists, filters, folders and sections can be renamed");
                return;
            }
        };
        self.open_capture(Typing::Naming(naming), &title);
    }

    pub(super) fn told_name(&self, naming: &Naming) -> String {
        let title = |list: &String| self.list(list).map(|list| list.title).unwrap_or_default();
        match naming {
            Naming::List => "Name of the new list. Enter makes it, Esc cancels".to_owned(),
            Naming::Section(list) => format!("New section in {}. Enter adds it, Esc cancels", title(list)),
            Naming::RenamedSection { .. } => {
                "New name of the section, its tasks stay in it. Enter saves, Esc cancels".to_owned()
            }
            Naming::Filter => {
                let name = self.suggested_name_of_draft();
                format!("Name the filter, or press Enter for \"{name}\"")
            }
            Naming::RenamedList(_)
            | Naming::RenamedFolder(_)
            | Naming::RenamedFilter(_)
            | Naming::Field(_) => "New name. Enter saves, Esc leaves it as it was".to_owned(),
        }
    }

    pub(super) fn give_name(&self, naming: Naming, name: &str) {
        let screen = &self.0.screen;
        match naming {
            Naming::List => {
                let new = screen.with(|screen| list_named(name, &screen.data.tasks));
                let Some((list, changes)) = new else {
                    self.complain("A list needs a name with letters");
                    return;
                };
                if changes.is_empty() || self.commit(changes).is_some() {
                    self.show_list(&list);
                    self.say("Your list is ready. Press a to add a task, A to add a section");
                }
            }
            Naming::Section(list) => {
                let Some(list) = self.list(&list) else { return };
                match add_section(&list, name) {
                    Some(change) => {
                        if self.commit(vec![change]).is_some() {
                            self.show_new_section(name);
                            self.say(&format!("New section in {}: {name}", list.title));
                        }
                    }
                    None => self.say(&format!("{} has this section already", list.title)),
                }
            }
            Naming::RenamedList(list) => {
                let is_taken = |other: &List| {
                    other.reference != list && other.is_active() && other.title.eq_ignore_ascii_case(name)
                };
                if screen.with(|screen| screen.data.tasks.lists.iter().any(is_taken)) {
                    self.complain(&format!("There is a list {name} already"));
                } else {
                    self.commit(vec![Change::set("list", list, fields! { "title": name })]);
                }
            }
            Naming::RenamedSection { list, section } => {
                let Some(list) = self.list(&list) else { return };
                let changes = rename_section(&self.0.store.borrow(), &list, &section, name);
                if !changes.is_empty() && self.commit(changes).is_some() {
                    self.select(Some(RowId::Group(GroupKey::Section(Some(name.to_owned())))));
                    self.say(&format!("Renamed to {name}. Its tasks stay in it"));
                }
            }
            Naming::Filter => self.name_draft(name),
            Naming::RenamedFilter(own) => self.rename_filter(&own, name),
            Naming::Field(quarter) => {
                let change = matrix::changed(quarter, fields! { "title": name });
                if self.commit(vec![change]).is_some() {
                    self.say(&format!("This field is called {name} now. Press u to undo"));
                }
            }
            Naming::RenamedFolder(folder) => {
                let changes = self.in_folder(&folder, &Value::from(name));
                if name != folder && self.commit(changes).is_some() {
                    self.select(Some(RowId::Folder(name.to_owned())));
                }
            }
        }
    }

    fn show_new_section(&self, name: &str) {
        let is_a_board = |screen: &Screen| screen.is_on_tasks() && screen.tasks.view() == TasksView::Board;
        if !self.0.screen.with(is_a_board) {
            return;
        }
        let group = Grouping::Section;
        let is_shown = |screen: &Screen| screen.tasks.arrangement(&screen.data.tasks).group == group;
        if !self.0.screen.with(is_shown) {
            self.arrange(|now| Arrangement { group, ..now });
        }
        let title = life_core::money::capitalized(name.trim());
        self.select(Some(RowId::Group(GroupKey::Section(Some(title)))));
    }

    pub(super) fn put_section_beside(&self, section: &str, beside: &str, is_after: bool) {
        let Some(list) = self.own_list() else { return };
        let place = |name: &str| list.sections.iter().position(|one| one == name);
        let (Some(from), Some(over)) = (place(section), place(beside)) else { return };
        let to = over + usize::from(is_after) - usize::from(from < over);
        if let Some(change) = move_section(&list, section, to)
            && self.commit(vec![change]).is_some()
        {
            self.say(&format!("Moved the column {section}. Press u to undo"));
        }
    }

    fn in_folder(&self, folder: &str, to: &Value) -> Vec<Change> {
        let lists: Vec<Change> = self.0.screen.with(|screen| {
            let inside = screen.data.tasks.lists.iter().filter(|list| list.folder.as_deref() == Some(folder));
            inside.map(|list| Change::set("list", &list.reference, fields! { "folder": to })).collect()
        });
        self.filters_after_folder(folder, to.as_str()).into_iter().chain(lists).collect()
    }

    fn show_list(&self, list: &str) {
        self.0.screen.update(|screen| {
            let filter = Filter::List(list.to_owned());
            let folder = screen.data.tasks.list(list).and_then(|list| list.folder.clone());
            if let Some(folder) = folder {
                screen.tasks.views.fold_folder(&folder, false);
                screen.tasks.learn(&screen.data);
            }
            screen.tasks.select(RowId::List(filter), &screen.data);
        });
    }

    pub(super) fn choose_color(&self) {
        if let Some(RowId::List(Filter::Own(own))) = self.selected() {
            return self.choose_color_of_a_filter(&own);
        }
        let Some(list) = self.own_list() else { return };
        let palette = self.0.screen.with(|screen| screen.palette);
        let choices = LIST_COLORS.iter().zip(palette.lists).map(|(name, color)| {
            let choice = Choice::new(life_core::money::capitalized(name), Pick::Color(Some(name)));
            choice.marked("●", color).current(list.color.as_deref() == Some(name))
        });
        self.choose(&format!("Color of {}", list.title), vec![list.reference], choices.collect(), None);
    }

    pub(super) fn choose_folder(&self) {
        let Some(list) = self.own_list() else { return };
        let mut folders: Vec<String> = self
            .0
            .screen
            .with(|screen| screen.data.tasks.lists.iter().filter_map(|list| list.folder.clone()).collect());
        folders.sort();
        folders.dedup();
        let mut choices = vec![Choice::new("No folder", Pick::Folder(None)).current(list.folder.is_none())];
        choices.extend(folders.iter().map(|folder| {
            let is_current = list.folder.as_ref() == Some(folder);
            Choice::new(folder, Pick::Folder(Some(folder.clone()))).current(is_current)
        }));
        let maker: Maker = Box::new(move |typed| {
            let is_known = folders.iter().any(|folder| folder.eq_ignore_ascii_case(typed));
            let pick = Pick::Folder(Some(life_core::money::capitalized(typed)));
            let new = (!is_known).then(|| Choice::new(format!("New folder \"{typed}\""), pick));
            new.into_iter().collect()
        });
        self.choose(&format!("Folder of {}", list.title), vec![list.reference], choices, Some(maker));
    }

    pub(super) fn let_go_of_a_list(&self) {
        match self.selected() {
            Some(RowId::List(Filter::Own(own))) => self.remove_filter(&own),
            Some(RowId::List(Filter::Tag(_))) => self.choose_showing(&Shelf::Tags),
            Some(RowId::List(smart)) if Filter::SMART.contains(&smart) => {
                self.choose_showing(&Shelf::Smart(smart));
            }
            Some(RowId::Folder(name)) if name != ARCHIVED => {
                let changes = self.in_folder(&name, &Value::Null);
                if self.commit(changes).is_some() {
                    self.say(&format!("No longer a folder: {name}. Its lists stay. Press u to undo"));
                }
            }
            Some(RowId::Group(GroupKey::Section(Some(section)))) => {
                let Some(list) = self.own_list() else { return };
                let changes = remove_section(&self.0.store.borrow(), &list, &section);
                if self.commit(changes).is_some() {
                    self.say(&format!(
                        "Section {section} is gone, its tasks stay in {}. Press u to undo",
                        list.title
                    ));
                }
            }
            _ => {
                let Some(list) = self.own_list() else { return };
                let tasks = match list.open {
                    0 => String::new(),
                    1 => "its task stays in All".to_owned(),
                    open => format!("its {} stay in All", counted(open, "task")),
                };
                let drops = match list.open {
                    0 => String::new(),
                    open => format!("{} to the Inbox", counted(open, "task")),
                };
                let first = if list.is_active() {
                    Choice::new("Archive it", Pick::Archive).aside(tasks)
                } else {
                    Choice::new("Bring it back", Pick::BringBack)
                };
                let choices = vec![first, Choice::new("Delete it", Pick::DropList).aside(drops)];
                self.choose(&format!("List {}", list.title), vec![list.reference], choices, None);
            }
        }
    }

    pub(super) fn change_list(&self, pick: Pick, targets: &[String]) {
        let Some(list) = targets.first().and_then(|list| self.list(list)) else { return };
        let set = |fields| vec![Change::set("list", &list.reference, fields)];
        let title = &list.title;
        let (changes, said) = match pick {
            Pick::Color(color) => (set(fields! { "color": color }), format!("New color for {title}")),
            Pick::Folder(folder) => {
                let said = folder.as_ref().map_or_else(
                    || format!("{title} is in no folder"),
                    |folder| format!("{title} is in the folder {folder}"),
                );
                (set(fields! { "folder": folder }), said)
            }
            Pick::Archive => {
                let said = format!("Archived: {title}. It waits at the end of the lists. Press u to undo");
                (vec![put_in_state(&list.reference, ListState::Archived)], said)
            }
            Pick::BringBack => {
                (vec![put_in_state(&list.reference, ListState::Active)], format!("{title} is back"))
            }
            Pick::DropList => {
                let changes = drop_list(&self.0.store.borrow(), &list.reference);
                let kept = if list.open > 0 { ". Its tasks are in the Inbox" } else { "" };
                (changes, format!("Deleted the list {title}{kept}. Press u to undo"))
            }
            _ => return,
        };
        if self.commit(changes).is_some() {
            self.0.screen.update(|screen| screen.tasks.enter(Column::Lists));
            self.say(&said);
        }
    }

    pub(super) fn move_list_or_section(&self, by: isize) -> Result<Vec<Change>, String> {
        match self.selected() {
            Some(RowId::Group(GroupKey::Section(Some(section)))) => {
                let list = self.chosen_list().ok_or(ONLY_LISTS)?;
                let at = list.sections.iter().position(|one| *one == section).unwrap_or(0);
                let to = at.checked_add_signed(by).filter(|to| *to < list.sections.len());
                let change = to.and_then(|to| move_section(&list, &section, to));
                change.map(|change| vec![change]).ok_or_else(|| "It is at the end already".to_owned())
            }
            Some(RowId::List(Filter::List(own))) => {
                let shown = self.lists_beside(&own);
                let at = shown.iter().position(|one| *one == own).unwrap_or(0);
                let to = at.checked_add_signed(by).filter(|to| *to < shown.len());
                let beside = to.map(|to| shown[to].clone()).ok_or("It is at the end already")?;
                Ok(self.list_moved(&own, &beside, by > 0))
            }
            Some(RowId::List(Filter::Own(own))) => self.step_filter(&own, by),
            _ => Err("Only your own lists, filters and sections can be moved".to_owned()),
        }
    }

    fn lists_beside(&self, own: &str) -> Vec<String> {
        self.0.screen.with(|screen| {
            let lists = &screen.data.tasks.lists;
            let Some(list) = screen.data.tasks.list(own) else { return Vec::new() };
            let is_beside = |other: &&List| other.folder == list.folder && other.state == list.state;
            lists.iter().filter(is_beside).map(|list| list.reference.clone()).collect()
        })
    }

    pub(super) fn list_moved(&self, own: &str, beside: &str, is_after: bool) -> Vec<Change> {
        self.0.screen.with(|screen| {
            let lists = &screen.data.tasks.lists;
            let places: Vec<(&str, &str)> =
                lists.iter().map(|list| (list.reference.as_str(), list.order.as_str())).collect();
            let order = lists::beside(&places, own, beside, is_after);
            let near = screen.data.tasks.list(beside);
            let Some((order, near)) = order.zip(near) else { return Vec::new() };
            let mut fields = fields! { "order": order };
            let folder = &near.folder;
            if screen.data.tasks.list(own).is_some_and(|list| list.folder != *folder) {
                fields.extend(fields! { "folder": folder });
            }
            vec![Change::set("list", own, fields)]
        })
    }

    pub(super) fn put_in_folder(&self, list: &str, folder: &str) {
        self.commit(vec![Change::set("list", list, fields! { "folder": folder })]);
    }
}
