use crate::details::{self, Detail};
use crate::lanes::Shelves;
use crate::screen::RowId;
use crate::timeline::Timeline;
use jiff::civil::Date;
use life_core::Snapshot;
use life_core::arrange::{Arrangement, Group, GroupKey, Span, columns, groups};
use life_core::filter::Filter;
use life_core::tasks::Tasks;
use life_core::today::Entry;
use life_core::views::{Shelf, Showing, TasksView, Views};
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const ARCHIVED: &str = "Archived";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Column {
    Lists,
    #[default]
    Tasks,
    Details,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ListRow {
    Gap,
    Heading(&'static str),
    Folder { name: String, is_folded: bool, count: usize },
    Choice { filter: Filter, title: String, count: usize, is_inside: bool },
    New,
}

impl ListRow {
    pub fn id(&self) -> Option<RowId> {
        match self {
            Self::Folder { name, .. } => Some(RowId::Folder(name.clone())),
            Self::Choice { filter, .. } => Some(RowId::List(filter.clone())),
            Self::Gap | Self::Heading(_) | Self::New => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum TaskRow {
    Gap,
    Days,
    Group { key: GroupKey, title: String, count: usize, is_folded: bool },
    Task { reference: String, group: usize, is_subtask: bool, is_folded: Option<bool> },
}

impl TaskRow {
    pub fn id(&self) -> Option<RowId> {
        match self {
            Self::Gap => None,
            Self::Days => Some(RowId::Calendar),
            Self::Group { key, .. } => Some(RowId::Group(key.clone())),
            Self::Task { reference, .. } => Some(RowId::Entry(reference.clone())),
        }
    }

    pub fn is(&self, id: &RowId) -> bool {
        match (self, id) {
            (Self::Task { reference, .. }, RowId::Entry(wanted)) => reference == wanted,
            (Self::Group { key, .. }, RowId::Group(wanted)) => key == wanted,
            (Self::Days, RowId::Calendar) => true,
            _ => false,
        }
    }

    pub fn task(&self) -> Option<&str> {
        match self {
            Self::Task { reference, .. } => Some(reference),
            _ => None,
        }
    }

    fn is_a_stop(&self) -> bool {
        match self {
            Self::Gap => false,
            Self::Group { count, is_folded, .. } => *is_folded || *count == 0,
            Self::Task { .. } | Self::Days => true,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scroll {
    pub offset: i32,
    pub is_free: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spot {
    On(RowId),
    Before(RowId),
    After(RowId),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Carried {
    Tasks(Vec<String>),
    List(String),
    Filter(String),
    Section(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Carrying {
    pub what: Carried,
    pub title: String,
    pub spot: Option<Spot>,
    pub is_by_keys: bool,
}

#[derive(Clone, Copy, Debug)]
struct Position {
    is_done: bool,
    at: usize,
    subtask: Option<usize>,
}

pub struct TasksPage {
    pub which: Filter,
    pub views: Views,
    pub column: Column,
    pub lists: Vec<ListRow>,
    pub rows: Vec<TaskRow>,
    pub marked: BTreeSet<String>,
    pub carrying: Option<Carrying>,
    pub is_held: bool,
    pub hidden: Option<(GroupKey, usize)>,
    pub shelves: Shelves,
    pub timeline: Timeline,
    kept: Option<String>,
    pub scrolls: [Cell<Scroll>; 3],
    pub(crate) list_at: RowId,
    pub(crate) task_at: Option<RowId>,
    stands_for: Option<(RowId, RowId)>,
    pub(crate) detail_at: RowId,
    anchor: Option<String>,
    marked_before: BTreeSet<String>,
    remembered: BTreeMap<Filter, RowId>,
    positions: HashMap<String, Position>,
    is_stale: bool,
}

impl TasksPage {
    pub fn new(views: Views, today: Date) -> Self {
        Self {
            which: Filter::Today,
            views,
            column: Column::default(),
            lists: Vec::new(),
            rows: Vec::new(),
            marked: BTreeSet::new(),
            carrying: None,
            is_held: false,
            hidden: None,
            shelves: Shelves::default(),
            timeline: Timeline::new(today),
            kept: None,
            scrolls: Default::default(),
            list_at: RowId::List(Filter::Today),
            task_at: None,
            stands_for: None,
            detail_at: RowId::Detail(Detail::Title),
            anchor: None,
            marked_before: BTreeSet::new(),
            remembered: BTreeMap::new(),
            positions: HashMap::new(),
            is_stale: true,
        }
    }

    pub fn view(&self) -> TasksView {
        self.views.shown(&self.which)
    }

    pub fn arrangement(&self, tasks: &Tasks) -> Arrangement {
        self.view().arranged(self.views.arrangement(&self.which, tasks))
    }

    pub fn groups<'a>(&self, data: &'a Snapshot) -> Vec<Group<'a>> {
        let arrange = if self.view() == TasksView::Board { columns } else { groups };
        arrange(&data.tasks, &self.which, self.arrangement(&data.tasks), data.today.day)
    }

    pub fn turn_to(&mut self, view: TasksView, has_room_to_plan: bool, data: &Snapshot) {
        let is_on_a_task = matches!(self.task_at, Some(RowId::Entry(_)));
        let instead = self.stands_for.take().filter(|(_, other)| self.task_at.as_ref() == Some(other));
        let chosen = match instead {
            Some((wanted, _)) if self.column != Column::Details => Some(wanted),
            _ if is_on_a_task => self.task_at.clone(),
            _ => self.remembered.get(&self.which).cloned().or(self.task_at.clone()),
        };
        let entry = match &chosen {
            Some(RowId::Entry(task)) => self.entry(data, task),
            _ => None,
        };
        let parent = entry.and_then(|entry| entry.parent.clone()).map(RowId::Entry);
        let is_waiting = parent.is_none() && entry.is_some_and(|entry| entry.day.is_none());
        self.views.show(&self.which, view);
        if view == TasksView::Timeline && is_waiting && has_room_to_plan {
            self.views.timeline_mut().shows_to_plan = true;
        }
        self.scrolls[Column::Tasks as usize].set(Scroll::default());
        self.shelves = Shelves::default();
        self.task_at.clone_from(&chosen);
        self.arrange(data);
        let shows = |id: &RowId| self.rows.iter().any(|row| row.is(id));
        if self.task_at != chosen
            && let Some(parent) = parent.filter(shows)
        {
            self.task_at = Some(parent);
        }
        if self.task_at != chosen {
            self.stands_for = chosen.zip(self.task_at.clone());
        }
        self.follow(Column::Tasks);
    }

    pub fn is_stale(&self) -> bool {
        self.is_stale
    }

    pub fn forget(&mut self) {
        self.is_stale = true;
    }

    pub fn learn(&mut self, data: &Snapshot) {
        self.is_stale = false;
        self.timeline.learn(data.today.day);
        self.positions = positions(&data.tasks);
        if !self.which.is_there(&data.tasks) {
            self.which = Filter::Inbox;
        }
        self.lists = self.list_rows(data);
        if !self.lists.iter().any(|row| row.id().as_ref() == Some(&self.list_at)) {
            self.list_at = RowId::List(self.which.clone());
        }
        self.arrange(data);
    }

    pub fn arrange(&mut self, data: &Snapshot) {
        self.keep_what_is_open();
        let before = std::mem::take(&mut self.rows);
        self.hidden = None;
        self.rows = match self.view() {
            TasksView::List => self.task_rows(data),
            TasksView::Board | TasksView::Matrix => self.lane_rows(data),
            TasksView::Timeline => self.dated_rows(data),
        };
        self.return_to_kept();
        let is_there = |id: &RowId| self.rows.iter().any(|row| row.is(id));
        if self.task_at.as_ref().is_none_or(|id| !is_there(id)) {
            self.task_at = self.nearest(&before).or_else(|| self.first_task());
        }
        if !self.marked.is_empty() {
            let shown: BTreeSet<&str> = self.rows.iter().filter_map(TaskRow::task).collect();
            self.marked.retain(|task| shown.contains(task.as_str()));
            self.marked_before.retain(|task| shown.contains(task.as_str()));
            self.anchor.take_if(|anchor| !shown.contains(anchor.as_str()));
        }
    }

    fn nearest(&self, before: &[TaskRow]) -> Option<RowId> {
        let at = self.task_at.as_ref()?;
        let old = before.iter().position(|row| row.is(at))?;
        let now: HashMap<&str, usize> =
            self.rows.iter().enumerate().filter_map(|(index, row)| Some((row.task()?, index))).collect();
        let still_there = |row: &TaskRow| row.task().is_some_and(|task| now.contains_key(task));
        let below = before[old..].iter().find(|row| still_there(row));
        let near = below.or_else(|| before[..old].iter().rev().find(|row| still_there(row)));
        near.and_then(TaskRow::id)
    }

    pub fn place_of_task(&self) -> Option<usize> {
        let id = self.task_at.as_ref()?;
        self.rows.iter().position(|row| row.is(id))
    }

    fn first_task(&self) -> Option<RowId> {
        let task = self.rows.iter().find(|row| matches!(row, TaskRow::Task { .. }));
        task.or_else(|| self.rows.iter().find(|row| row.is_a_stop())).and_then(TaskRow::id)
    }

    fn list_rows(&self, data: &Snapshot) -> Vec<ListRow> {
        let (tasks, today) = (&data.tasks, data.today.day);
        let choice = |filter: Filter, is_inside: bool| {
            let count = if filter == Filter::Done { 0 } else { filter.tasks(tasks, today).len() };
            ListRow::Choice { title: filter.title(tasks), count, is_inside, filter }
        };
        let stands_beside = |filter: &Filter| match self.views.showing(&Shelf::Smart(filter.clone())) {
            _ if self.which == *filter => true,
            Showing::Always => true,
            Showing::WhenNotEmpty => !filter.tasks(tasks, today).is_empty(),
            Showing::Never => false,
        };
        let smart = Filter::SMART.into_iter().filter(stands_beside);
        let mut rows: Vec<ListRow> = smart.map(|filter| choice(filter, false)).collect();
        if !rows.is_empty() {
            rows.push(ListRow::Gap);
        }
        if !tasks.filters.is_empty() {
            rows.push(ListRow::Heading("Filters"));
            let own = tasks.filters.iter().map(|filter| Filter::Own(filter.reference.clone()));
            rows.extend(own.map(|filter| choice(filter, false)));
            rows.push(ListRow::Gap);
        }
        let active = || tasks.lists.iter().filter(|list| list.is_active());
        if active().next().is_some() {
            rows.push(ListRow::Heading("Lists"));
        }
        let folder_of = |list: &life_core::tasks::List| list.folder.clone().filter(|name| !name.is_empty());
        let mut folders_shown = BTreeSet::new();
        for list in active() {
            let Some(folder) = folder_of(list) else {
                rows.push(choice(Filter::List(list.reference.clone()), false));
                continue;
            };
            if !folders_shown.insert(folder.clone()) {
                continue;
            }
            let inside: Vec<ListRow> = active()
                .filter(|list| folder_of(list).as_ref() == Some(&folder))
                .map(|list| choice(Filter::List(list.reference.clone()), true))
                .collect();
            rows.extend(self.folder(folder, inside));
        }
        rows.push(ListRow::New);
        let shows_tags = self.views.showing(&Shelf::Tags) != Showing::Never;
        let tags = tasks.tags.keys().map(|tag| Filter::Tag(tag.clone()));
        let tags = tags.filter(|tag| shows_tags || self.which == *tag);
        let tags: Vec<ListRow> =
            tags.map(|tag| choice(tag, false)).filter(|row| !shows_tags || is_used(row)).collect();
        if !tags.is_empty() {
            rows.extend([ListRow::Gap, ListRow::Heading("Tags")]);
            rows.extend(tags);
        }
        let archived: Vec<ListRow> = tasks
            .lists
            .iter()
            .filter(|list| !list.is_active())
            .map(|list| choice(Filter::List(list.reference.clone()), true))
            .collect();
        if !archived.is_empty() {
            rows.push(ListRow::Gap);
            rows.extend(self.folder(ARCHIVED.to_owned(), archived));
        }
        rows
    }

    fn folder(&self, name: String, inside: Vec<ListRow>) -> Vec<ListRow> {
        let is_folded = self.views.is_folder_folded(&name) != (name == ARCHIVED);
        let count = inside.iter().map(|row| if let ListRow::Choice { count, .. } = row { *count } else { 0 });
        let header = ListRow::Folder { is_folded, count: count.sum(), name };
        let shown = if is_folded { Vec::new() } else { inside };
        std::iter::once(header).chain(shown).collect()
    }

    fn holds_dated_subtasks(&self) -> bool {
        self.which.has_finished_ones()
    }

    fn task_rows(&self, data: &Snapshot) -> Vec<TaskRow> {
        let holds_dated = self.holds_dated_subtasks();
        let groups = self.groups(data);
        let title = self.which.title(&data.tasks);
        let is_alone = groups.len() == 1 && groups[0].title == title;
        let mut rows = Vec::new();
        for (index, group) in groups.into_iter().enumerate() {
            let has_heading = !group.title.is_empty() && !is_alone;
            let is_folded = has_heading && self.views.is_group_folded(&self.which, &group.key);
            if has_heading {
                if !rows.is_empty() {
                    rows.push(TaskRow::Gap);
                }
                let count = group.tasks.len();
                rows.push(TaskRow::Group { title: group.title, count, is_folded, key: group.key });
            }
            if is_folded {
                continue;
            }
            for entry in group.tasks {
                let inside: Vec<&Entry> =
                    subtasks_shown(entry, holds_dated).filter(|_| entry.is_open_task()).collect();
                let folds = (!inside.is_empty()).then(|| self.views.is_task_folded(&entry.reference));
                let row = |entry: &Entry, is_subtask: bool, is_folded| TaskRow::Task {
                    reference: entry.reference.clone(),
                    group: index,
                    is_subtask,
                    is_folded,
                };
                rows.push(row(entry, false, folds));
                if folds == Some(false) {
                    rows.extend(inside.into_iter().map(|subtask| row(subtask, true, None)));
                }
            }
        }
        rows
    }

    fn plain_group(index: usize, group: Group<'_>, is_folded: bool) -> impl Iterator<Item = TaskRow> {
        let count = group.tasks.len();
        let row = |entry: &Entry| TaskRow::Task {
            reference: entry.reference.clone(),
            group: index,
            is_subtask: false,
            is_folded: None,
        };
        let tasks: Vec<TaskRow> = group.tasks.into_iter().filter(|_| !is_folded).map(row).collect();
        std::iter::once(TaskRow::Group { key: group.key, title: group.title, count, is_folded }).chain(tasks)
    }

    fn lane_rows(&mut self, data: &Snapshot) -> Vec<TaskRow> {
        let mut rows = Vec::new();
        for (index, group) in self.groups(data).into_iter().enumerate() {
            if group.key.is_usually_folded() && self.views.is_group_folded(&self.which, &group.key) {
                self.hidden = Some((group.key, group.tasks.len()));
            } else {
                rows.extend(Self::plain_group(index, group, false));
            }
        }
        rows
    }

    fn dated_rows(&mut self, data: &Snapshot) -> Vec<TaskRow> {
        let mut rows = vec![TaskRow::Days];
        let mut waiting: Vec<&Entry> = Vec::new();
        let holds_dated = self.holds_dated_subtasks();
        for (index, mut group) in self.groups(data).into_iter().enumerate() {
            waiting.extend(group.tasks.iter().filter(|entry| entry.is_open_task() && entry.day.is_none()));
            group.tasks =
                group.tasks.into_iter().flat_map(|entry| dated_with_steps(entry, holds_dated)).collect();
            if group.tasks.is_empty() || group.key == GroupKey::Finished {
                continue;
            }
            let is_folded = !group.title.is_empty() && self.views.is_group_folded(&self.which, &group.key);
            let has_heading = !group.title.is_empty();
            rows.extend(Self::plain_group(index, group, is_folded).skip(usize::from(!has_heading)));
        }
        let key = GroupKey::Span(Span::Someday);
        if self.views.timeline().shows_to_plan {
            let to_plan = Group { key, title: "To plan".to_owned(), tasks: waiting };
            rows.extend(Self::plain_group(usize::MAX, to_plan, false));
        } else if !waiting.is_empty() {
            self.hidden = Some((key, waiting.len()));
        }
        rows
    }

    pub fn entry<'a>(&self, data: &'a Snapshot, reference: &str) -> Option<&'a Entry> {
        let position = self.positions.get(reference)?;
        let entries = if position.is_done { &data.tasks.done } else { &data.tasks.open };
        let entry = entries.get(position.at)?;
        match position.subtask {
            Some(subtask) => entry.subtasks.get(subtask),
            None => Some(entry),
        }
    }

    pub fn selected(&self) -> Option<&RowId> {
        match self.column {
            Column::Lists => Some(&self.list_at),
            Column::Tasks => self.task_at.as_ref(),
            Column::Details => Some(&self.detail_at),
        }
    }

    pub fn chosen_in(&self, column: Column) -> Option<&RowId> {
        match column {
            Column::Lists => Some(&self.list_at),
            Column::Tasks => self.task_at.as_ref(),
            Column::Details => Some(&self.detail_at),
        }
    }

    pub fn shown_task(&self) -> Option<&str> {
        match (&self.kept, self.task_at.as_ref()?) {
            (Some(kept), _) => Some(kept),
            (None, RowId::Entry(reference)) => Some(reference),
            _ => None,
        }
    }

    pub fn enter(&mut self, column: Column) {
        self.column = column;
        self.follow(column);
        if column != Column::Details {
            self.kept = None;
        }
    }

    fn keep_what_is_open(&mut self) {
        let open = self.shown_task().filter(|_| self.column == Column::Details).map(str::to_owned);
        let is_there = |task: &String| self.is_held || self.positions.contains_key(task);
        self.kept = open.filter(is_there);
    }

    fn return_to_kept(&mut self) {
        let is_shown = |kept: &mut String| self.rows.iter().any(|row| row.task() == Some(kept.as_str()));
        if let Some(kept) = self.kept.take_if(is_shown) {
            self.task_at = Some(RowId::Entry(kept));
        }
    }

    pub fn shows(&self, id: &RowId) -> bool {
        let is_listed = || self.lists.iter().any(|row| row.id().as_ref() == Some(id));
        matches!(id, RowId::Detail(_)) || self.rows.iter().any(|row| row.is(id)) || is_listed()
    }

    pub fn step_detail(&mut self, stops: &[Detail], by: isize) {
        let RowId::Detail(now) = &self.detail_at else { return };
        if let Some(stop) = details::stepped(stops, now, by) {
            self.detail_at = RowId::Detail(stop.clone());
            self.follow(Column::Details);
        }
    }

    pub fn select(&mut self, id: RowId, data: &Snapshot) {
        match id {
            RowId::List(filter) => {
                self.list_at = RowId::List(filter.clone());
                self.enter(Column::Lists);
                self.show(filter, data);
            }
            RowId::Folder(_) => {
                self.list_at = id;
                self.enter(Column::Lists);
            }
            RowId::Detail(_) => {
                self.detail_at = id;
                self.enter(Column::Details);
            }
            RowId::Entry(_) | RowId::Leftover(_) | RowId::Group(_) | RowId::Calendar => {
                let id = if let RowId::Leftover(reference) = id { RowId::Entry(reference) } else { id };
                if self.rows.iter().any(|row| row.is(&id)) {
                    self.choose_task(id);
                    self.enter(Column::Tasks);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn choose_task(&mut self, id: RowId) {
        if self.task_at.as_ref() != Some(&id) {
            self.detail_at = RowId::Detail(Detail::Title);
            self.scrolls[Column::Details as usize].set(Scroll::default());
        }
        if matches!(id, RowId::Entry(_)) || self.view() == TasksView::List {
            self.remembered.insert(self.which.clone(), id.clone());
        }
        self.task_at = Some(id);
        self.follow(Column::Tasks);
        self.extend_marks();
    }

    pub fn show(&mut self, filter: Filter, data: &Snapshot) {
        if self.which == filter {
            return;
        }
        self.which = filter;
        if self.views.hides_some() {
            self.lists = self.list_rows(data);
        }
        self.kept = None;
        self.shelves = Shelves::default();
        self.unmark();
        self.scrolls[Column::Tasks as usize].set(Scroll::default());
        self.scrolls[Column::Details as usize].set(Scroll::default());
        self.task_at = self.remembered.get(&self.which).cloned();
        self.arrange(data);
        self.follow(Column::Tasks);
    }

    pub fn go_to(&mut self, filter: Filter, task: &str, data: &Snapshot) {
        if self.is_stale {
            self.learn(data);
        }
        self.list_at = RowId::List(filter.clone());
        self.show(filter, data);
        let holds = |group: &Group<'_>| {
            let mut all = group.tasks.iter().flat_map(|entry| std::iter::once(*entry).chain(&entry.subtasks));
            all.any(|entry| entry.reference == task)
        };
        let group = self.groups(data).into_iter().find(holds);
        if let Some(group) = group {
            self.views.fold_group(&self.which, &group.key, false);
        }
        let entry = self.entry(data, task);
        let parent = entry.and_then(|entry| entry.parent.clone());
        let is_waiting = entry.is_some_and(|entry| entry.is_open_task() && entry.day.is_none());
        if let Some(parent) = &parent {
            self.views.fold_task(parent, false);
        }
        if is_waiting && self.view() == TasksView::Timeline {
            self.views.timeline_mut().shows_to_plan = true;
        }
        self.arrange(data);
        let shown = |task: &String| self.rows.iter().any(|row| row.task() == Some(task));
        let task = task.to_owned();
        let task = if shown(&task) { task } else { parent.filter(shown).unwrap_or(task) };
        self.select(RowId::Entry(task), data);
    }

    pub fn home_of(&self, task: &str, data: &Snapshot) -> Filter {
        let entry = self.entry(data, task);
        let whole = entry.and_then(|entry| self.entry(data, entry.parent.as_deref()?)).or(entry);
        whole.and_then(|whole| whole.list.clone()).map_or(Filter::Inbox, Filter::List)
    }

    pub fn uncover(&mut self, filter: &Filter, data: &Snapshot) {
        if self.is_stale {
            self.learn(data);
        }
        let Some(list) = filter.list(&data.tasks) else { return };
        let folder = if list.is_active() { list.folder.as_deref().unwrap_or_default() } else { ARCHIVED };
        if !folder.is_empty() {
            self.views.fold_folder(folder, folder == ARCHIVED);
            self.lists = self.list_rows(data);
        }
    }

    pub fn follow(&self, column: Column) {
        let scroll = &self.scrolls[column as usize];
        scroll.set(Scroll { is_free: false, ..scroll.get() });
        if column == Column::Tasks {
            self.shelves.follow();
            self.timeline.follow();
        }
    }

    pub fn wheel(&self, column: Column, by: i32) {
        let scroll = &self.scrolls[column as usize];
        scroll.set(Scroll { offset: (scroll.get().offset + by).max(0), is_free: true });
    }

    fn stops(&self) -> Vec<RowId> {
        match self.column {
            Column::Lists => self.lists.iter().filter_map(ListRow::id).collect(),
            Column::Tasks => {
                let current = self.task_at.as_ref();
                let is_stop = |row: &&TaskRow| row.is_a_stop() || row.id().as_ref() == current;
                self.rows.iter().filter(is_stop).filter_map(TaskRow::id).collect()
            }
            Column::Details => Vec::new(),
        }
    }

    pub fn step(&mut self, by: isize, data: &Snapshot) {
        let stops = self.stops();
        let at = self.selected().and_then(|id| stops.iter().position(|row| row == id));
        let last = stops.len().saturating_sub(1);
        let next = at.map_or(0, |at| at.saturating_add_signed(by).min(last));
        if let Some(id) = stops.into_iter().nth(next) {
            self.select(id, data);
        }
    }

    pub fn step_group(&mut self, by: isize) {
        let headers: Vec<usize> =
            (0..self.rows.len()).filter(|index| matches!(self.rows[*index], TaskRow::Group { .. })).collect();
        let at = self.place_of_task().unwrap_or(0);
        let next = if by > 0 {
            headers.iter().find(|header| **header > at)
        } else {
            headers.iter().rev().find(|header| **header < at)
        };
        let id = next.and_then(|next| self.rows[*next].id());
        if let Some(id) = id {
            self.choose_task(id);
            self.enter(Column::Tasks);
        }
    }

    pub fn next_after(&self, tasks: &[String]) -> Option<RowId> {
        let is_leaving = |row: &TaskRow| row.task().is_some_and(|task| tasks.iter().any(|one| one == task));
        let last = self.rows.iter().rposition(is_leaving)?;
        let is_subtask = matches!(self.rows[last], TaskRow::Task { is_subtask: true, .. });
        let fits = |row: &&TaskRow| match row {
            TaskRow::Task { is_subtask: inside, .. } => (is_subtask || !inside) && !is_leaving(row),
            _ => false,
        };
        let below = self.rows[last + 1..].iter().take_while(|row| !is_finished_group(row)).find(fits);
        below.or_else(|| self.rows[..last].iter().rev().find(fits)).and_then(TaskRow::id)
    }

    pub fn group_of(&self, task: &str) -> Option<usize> {
        self.rows.iter().find_map(|row| match row {
            TaskRow::Task { reference, group, .. } if reference == task => Some(*group),
            _ => None,
        })
    }

    pub fn group_above(&self, at: usize) -> Option<&GroupKey> {
        self.rows[..=at].iter().rev().find_map(|row| match row {
            TaskRow::Group { key, .. } => Some(key),
            _ => None,
        })
    }

    pub fn row_in_sight(&self) -> Option<usize> {
        let carrying = self.carrying.as_ref().filter(|carrying| carrying.is_by_keys);
        match carrying.and_then(|carrying| carrying.spot.as_ref()) {
            Some(Spot::On(id) | Spot::Before(id) | Spot::After(id)) => {
                self.rows.iter().position(|row| row.is(id))
            }
            None => self.place_of_task(),
        }
    }

    pub fn chosen_group(&self) -> Option<&GroupKey> {
        self.group_above(self.place_of_task()?)
    }

    pub fn unmark(&mut self) {
        self.marked.clear();
        self.marked_before.clear();
        self.anchor = None;
    }

    pub fn is_marking(&self) -> bool {
        self.anchor.is_some()
    }

    pub fn turn_marking(&mut self) {
        if self.anchor.take().is_some() {
            return;
        }
        let Some(task) = self.shown_task().map(str::to_owned) else { return };
        if self.marked.remove(&task) {
            return;
        }
        self.marked_before.clone_from(&self.marked);
        self.marked.insert(task.clone());
        self.anchor = Some(task);
    }

    fn extend_marks(&mut self) {
        let (Some(anchor), Some(to)) = (self.anchor.clone(), self.shown_task()) else { return };
        let range = self.between(&anchor, to);
        self.marked = self.marked_before.iter().cloned().chain(range).collect();
    }

    fn between(&self, one: &str, other: &str) -> Vec<String> {
        let place = |task: &str| self.rows.iter().position(|row| row.task() == Some(task));
        let (Some(one), Some(other)) = (place(one), place(other)) else { return Vec::new() };
        let rows = &self.rows[one.min(other)..=one.max(other)];
        rows.iter().filter_map(|row| row.task().map(str::to_owned)).collect()
    }

    pub fn mark_with_click(&mut self, task: &str, is_range: bool) {
        self.anchor = None;
        let from = self.shown_task().unwrap_or(task).to_owned();
        if is_range {
            self.marked.extend(self.between(&from, task));
        } else {
            if self.marked.is_empty() && from != task {
                self.marked.insert(from);
            }
            if !self.marked.remove(task) {
                self.marked.insert(task.to_owned());
            }
        }
        self.choose_task(RowId::Entry(task.to_owned()));
        self.enter(Column::Tasks);
    }

    pub fn marked_in_order(&self) -> Vec<String> {
        let marked = self.rows.iter().filter_map(TaskRow::task).filter(|task| self.marked.contains(*task));
        marked.map(str::to_owned).collect()
    }
}

fn is_used(row: &ListRow) -> bool {
    matches!(row, ListRow::Choice { count: 1.., .. })
}

fn is_finished_group(row: &TaskRow) -> bool {
    matches!(row, TaskRow::Group { key: GroupKey::Finished, .. })
}

fn subtasks_shown(entry: &Entry, holds_dated: bool) -> impl Iterator<Item = &Entry> {
    entry.subtasks.iter().filter(move |subtask| holds_dated || !subtask.has_date())
}

fn dated_with_steps(entry: &Entry, holds_dated: bool) -> impl Iterator<Item = &Entry> {
    let has_steps = holds_dated && entry.is_open_task();
    let steps = entry.subtasks.iter().filter(move |step| has_steps && step.is_open_task());
    std::iter::once(entry).chain(steps).filter(|entry| entry.day.is_some())
}

fn positions(tasks: &Tasks) -> HashMap<String, Position> {
    let mut positions = HashMap::with_capacity(tasks.open.len() + tasks.done.len());
    for (is_done, entries) in [(true, &tasks.done), (false, &tasks.open)] {
        for (at, entry) in entries.iter().enumerate() {
            for (inside, subtask) in entry.subtasks.iter().enumerate() {
                let position = Position { is_done, at, subtask: Some(inside) };
                positions.entry(subtask.reference.clone()).or_insert(position);
            }
        }
        for (at, entry) in entries.iter().enumerate() {
            positions.insert(entry.reference.clone(), Position { is_done, at, subtask: None });
        }
    }
    positions
}
