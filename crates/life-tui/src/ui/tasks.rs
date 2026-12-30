use super::act::done_words;
use super::matrix::fields_told;
use super::{Typing, Ui};
use crate::choices::{Choice, Maker, Pick};
use crate::commands::{title_of_grouping, title_of_sorting};
use crate::details::{Detail, missing};
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{RowId, Screen, counted};
use crate::tasks::{Column, ListRow, TaskRow};
use jiff::civil::Date;
use life_core::action;
use life_core::arrange::{Arrangement, GroupKey, Grouping, Sorting, between};
use life_core::capture::Target;
use life_core::event::Value;
use life_core::filter::Filter;
use life_core::lists::{add_section, list_named};
use life_core::rank;
use life_core::tasks::INBOX;
use life_core::timeline::Scale;
use life_core::today::{Entry, EntryState, EntryType, Priority};
use life_core::views::TasksView;
use life_core::{Change, Fields, fields};

const BY_HAND_ONLY: &str = "It is sorted here. Press S to order by hand";
const BY_DAY_DONE: &str = "Finished tasks stand by their day";

pub(super) fn day_of(fields: &Fields) -> Option<Date> {
    fields.get("day").and_then(Value::as_str).and_then(|day| day.parse().ok())
}

enum Landing {
    InPlace(Vec<Change>),
    InGroup(GroupKey, Vec<String>),
    Nowhere(&'static str),
}

impl Ui {
    pub(super) fn is_on_tasks(&self) -> bool {
        self.0.screen.with(Screen::is_on_tasks)
    }

    pub(super) fn column(&self) -> Column {
        self.0.screen.with(Screen::column)
    }

    pub(super) fn focus_column(&self, column: Column) {
        self.0.screen.update(|screen| {
            if column == Column::Details && screen.shown_task().is_none() {
                return;
            }
            if column != Column::Details {
                self.0.opened_from.take();
            }
            if screen.is_on_calendar() {
                screen.calendar.enter(column);
            } else {
                screen.tasks.enter(column);
            }
            screen.choose_a_detail();
        });
    }

    pub(super) fn targets(&self) -> Vec<String> {
        self.0.screen.with(|screen| {
            let marked = screen.tasks.marked_in_order();
            if screen.is_on_tasks() && screen.tasks.column == Column::Tasks && !marked.is_empty() {
                return marked;
            }
            let own = screen.selected().and_then(|id| screen.entry_named_by(id));
            own.map(str::to_owned).into_iter().collect()
        })
    }

    pub(super) fn entries(&self, targets: &[String]) -> Vec<Entry> {
        self.0.screen.with(|screen| targets.iter().filter_map(|task| screen.entry(task).cloned()).collect())
    }

    fn chosen_entries(&self) -> Vec<Entry> {
        let entries = self.entries(&self.targets());
        if entries.is_empty() {
            self.say("Choose a task first");
        }
        entries
    }

    pub(super) fn act_in_details(&self, act: Act) -> bool {
        let Some(RowId::Detail(detail)) = self.selected() else { return false };
        let is_a_task = matches!(detail, Detail::Title | Detail::Subtask(_));
        let step = |by: isize| self.0.screen.update(|screen| screen.step_detail(by));
        match act {
            Act::Down => step(1),
            Act::Up => step(-1),
            Act::First => step(-isize::MAX),
            Act::Last => step(isize::MAX),
            Act::Toggle if detail == Detail::Title && self.is_on_calendar() => self.toggle(),
            Act::Toggle if is_a_task => self.finish_tasks(&self.targets()),
            Act::Open | Act::Toggle | Act::Edit => self.change_detail(&detail),
            Act::AddSubtask
                if self.chosen_entries().iter().all(|entry| entry.entry_type != EntryType::Task) =>
            {
                self.say("Only a task has subtasks");
            }
            Act::AddSubtask => self.change_detail(&Detail::NewSubtask),
            Act::MoveDown | Act::MoveUp if self.is_on_days() && !matches!(detail, Detail::Subtask(_)) => {
                return false;
            }
            Act::EditAll => match self.targets().into_iter().next() {
                Some(task) => self.open_form("entry", Some(task)),
                None => return false,
            },
            Act::MoveDown => self.move_by_hand(1),
            Act::MoveUp => self.move_by_hand(-1),
            Act::Drop if is_a_task => self.drop_tasks(&self.targets()),
            Act::Drop => self.take_away(&detail),
            _ => return false,
        }
        true
    }

    pub(super) fn act_on_tasks(&self, act: Act) -> bool {
        if self
            .0
            .screen
            .with(|screen| screen.tasks.carrying.as_ref().is_some_and(|carrying| carrying.is_by_keys))
        {
            self.carry_task_with_keys(act);
            return true;
        }
        if self.act_on_draft(act) || self.act_in_details(act) || self.act_on_view(act) {
            return true;
        }
        let selected = self.selected();
        let column = self.column();
        match act {
            Act::Down => self.step_on_tasks(1),
            Act::Up => self.step_on_tasks(-1),
            Act::First => self.step_on_tasks(-isize::MAX),
            Act::Last => self.step_on_tasks(isize::MAX),
            Act::NextGroup => self.0.screen.update(|screen| screen.tasks.step_group(1)),
            Act::PreviousGroup => self.0.screen.update(|screen| screen.tasks.step_group(-1)),
            Act::Left => match column {
                Column::Details => self.focus_column(Column::Tasks),
                _ => self.focus_column(Column::Lists),
            },
            Act::Right => match column {
                Column::Lists => self.focus_column(Column::Tasks),
                _ => self.focus_column(Column::Details),
            },
            Act::NextPane | Act::PreviousPane => {
                let has_task = self.0.screen.with(|screen| screen.tasks.shown_task().is_some());
                self.focus_column(match (column, act == Act::NextPane) {
                    (Column::Lists, true) | (Column::Details, false) => Column::Tasks,
                    (Column::Tasks, true) | (Column::Lists, false) if has_task => Column::Details,
                    (Column::Lists, false) => Column::Tasks,
                    _ => Column::Lists,
                });
            }
            Act::Open | Act::Toggle => match selected {
                Some(RowId::List(_)) => self.focus_column(Column::Tasks),
                Some(RowId::Folder(_) | RowId::Group(_)) => self.fold(),
                Some(RowId::Entry(_)) if act == Act::Open => self.focus_column(Column::Details),
                Some(_) => self.finish_tasks(&self.targets()),
                None => self.open_capture(Typing::New, ""),
            },
            Act::Edit => match selected {
                Some(RowId::Entry(_)) => return false,
                Some(id) => self.rename(id),
                None => return false,
            },
            Act::EditAll => match selected {
                Some(RowId::List(Filter::List(list))) => self.open_form("list", Some(list)),
                Some(RowId::List(Filter::Own(own))) => self.change_a_filter(&own),
                Some(RowId::List(_) | RowId::Folder(_) | RowId::Group(_)) => {
                    self.say("Only your own lists, filters and tasks have fields");
                }
                _ => match self.targets().into_iter().next() {
                    Some(task) => self.open_form("entry", Some(task)),
                    None => return false,
                },
            },
            Act::AddSubtask => match selected {
                Some(RowId::List(_) | RowId::Group(_)) => self.name_a_section(),
                Some(RowId::Folder(_)) => self.say("Choose a list first, then A adds a section to it"),
                _ => return false,
            },
            Act::AddList if column == Column::Lists => self.name_a_list(),
            Act::AddFilter if column == Column::Lists => self.draft_a_filter(),
            Act::Fold => self.fold(),
            Act::FoldAll => self.fold_all(),
            Act::MoveDown => self.move_by_hand(1),
            Act::MoveUp => self.move_by_hand(-1),
            Act::Mark => self.0.screen.update(|screen| {
                screen.tasks.enter(Column::Tasks);
                screen.tasks.turn_marking();
            }),
            Act::Arrange => self.choose_arrangement(),
            Act::Priority if column == Column::Lists => self.choose_color(),
            Act::PutInList if column == Column::Lists => self.choose_folder(),
            Act::Drop => match selected {
                Some(RowId::List(_) | RowId::Folder(_) | RowId::Group(_)) => self.let_go_of_a_list(),
                Some(_) => self.drop_tasks(&self.targets()),
                None => return false,
            },
            Act::Close => return self.step_back(),
            Act::Tomorrow | Act::Today | Act::Star | Act::Skip => return self.act_on_several(act),
            _ => return false,
        }
        true
    }

    fn act_on_several(&self, act: Act) -> bool {
        let targets = self.targets();
        if targets.len() < 2 {
            return false;
        }
        let today = self.today();
        match act {
            Act::Tomorrow => {
                self.plan_tasks(&targets, today.tomorrow().unwrap_or(today), "Moved to tomorrow");
            }
            Act::Today => self.plan_tasks(&targets, today, "Planned for today"),
            Act::Star => self.say("Only one task a day is the main one. Choose it alone, then press !"),
            _ => self.skip_tasks(&targets),
        }
        true
    }

    fn step_back(&self) -> bool {
        if self.0.screen.with(|screen| screen.tasks.carrying.is_some()) {
            self.0.screen.update(|screen| screen.tasks.carrying = None);
            return true;
        }
        let has_marks = self.0.screen.with(|screen| !screen.tasks.marked.is_empty());
        if self.0.chat.is_open() {
            return false;
        }
        match self.column() {
            _ if has_marks => self.0.screen.update(|screen| screen.tasks.unmark()),
            Column::Tasks => return false,
            Column::Details if self.return_where_from() => {}
            Column::Lists | Column::Details => self.focus_column(Column::Tasks),
        }
        true
    }

    fn is_on_days(&self) -> bool {
        self.0.screen.with(|screen| screen.is_on_calendar() || screen.is_on_timeline())
    }

    fn step_on_tasks(&self, by: isize) {
        self.0.screen.update(|screen| screen.tasks.step(by, &screen.data));
    }

    pub(super) fn target_of_new(screen: &Screen) -> Target {
        let page = &screen.tasks;
        let (tasks, today) = (&screen.data.tasks, screen.data.today.day);
        let task = page.shown_task().and_then(|task| screen.entry(task));
        let on = |day: Option<Date>| Target { day, ..Target::default() };
        let usual = match &page.which {
            Filter::Today => on(Some(today)),
            Filter::Tomorrow => on(today.tomorrow().ok()),
            Filter::NextDays => {
                on(task.and_then(|task| task.day).filter(|day| *day >= today).or(Some(today)))
            }
            Filter::Inbox | Filter::All | Filter::Done => Target::default(),
            Filter::List(list) => {
                let section = match page.chosen_group() {
                    Some(GroupKey::Section(section)) => section.clone(),
                    _ => task.and_then(|task| task.section.clone()),
                };
                Target { list: Some(list.clone()), section, ..Target::default() }
            }
            Filter::Tag(tag) => Target { tags: vec![tag.clone()], ..Target::default() },
            Filter::Own(own) => tasks.filter(own).map_or_else(Target::default, |filter| {
                let (priority, is_top) = filter.priority_of_new();
                Target {
                    day: filter.day_of_new(task.and_then(|task| task.day), today),
                    list: filter.list_of_new().map(str::to_owned),
                    tags: filter.tags_of_new().to_vec(),
                    priority,
                    is_top,
                    ..Target::default()
                }
            }),
        };
        match page.view() {
            TasksView::List => usual,
            TasksView::Board | TasksView::Matrix => {
                let base = Target { section: None, ..usual };
                let Some(key) = page.chosen_group() else { return base };
                let is_first = page.task_at == Some(RowId::Group(key.clone()));
                let next = page.rows[page.place_of_task().map_or(0, |at| at + 1)..].first();
                let next = next.and_then(TaskRow::task).and_then(|task| screen.entry(task));
                let order = next.filter(|_| is_first && page.is_by_hand(&screen.data));
                let order = order.map(|next| rank::between(None, Some(&next.order), &screen.now.to_string()));
                Target { order, ..key.target(base, tasks, today) }
            }
            TasksView::Timeline => screen.target_on_timeline(usual),
        }
    }

    fn shows_one_of(&self, targets: &[String]) -> bool {
        self.0.screen.with(|screen| {
            let shown = screen.tasks.shown_task().filter(|_| screen.is_on_tasks());
            shown.is_some_and(|shown| targets.iter().any(|target| target == shown))
        })
    }

    pub(super) fn finish_tasks(&self, targets: &[String]) {
        let entries = self.chosen_or(targets);
        let Some(first) = entries.first() else { return };
        let today = self.today();
        let reopens = entries.iter().all(|entry| entry.state == EntryState::Done);
        let finish = |entry: &Entry| match entry.final_day() {
            _ if reopens => action::finish_or_reopen(entry, today),
            _ if entry.state == EntryState::Done => Vec::new(),
            Some(day) if day < today => action::finish_leftover(entry, today),
            _ => action::finish_or_reopen(entry, today),
        };
        let changes: Vec<Change> = entries.iter().flat_map(finish).collect();
        let next = self.0.screen.with(|screen| screen.tasks.next_after(targets)).filter(|_| !reopens);
        let leaves_the_shown_one = self.shows_one_of(targets);
        if self.commit(changes).is_none() {
            return;
        }
        self.0.screen.update(|screen| {
            screen.tasks.unmark();
            if leaves_the_shown_one && !reopens {
                screen.tasks.enter(Column::Tasks);
                next.into_iter().for_each(|next| screen.select(next));
            }
        });
        let what = told(&entries);
        self.say_done(&match (reopens, entries.len(), first.is_repeating()) {
            (true, _, _) => format!("Open again: {what}"),
            (false, 1, true) => format!("{}. {}", done_words(&what), self.what_comes_after(first)),
            _ => done_words(&what),
        });
    }

    fn chosen_or(&self, targets: &[String]) -> Vec<Entry> {
        if targets.is_empty() { self.chosen_entries() } else { self.entries(targets) }
    }

    fn change_tasks(
        &self,
        entries: &[Entry],
        make: impl Fn(&Entry) -> Fields,
        said: &str,
        keeps_marks: bool,
    ) {
        let change = |entry: &Entry| Change::set("entry", &entry.reference, make(entry));
        let changes: Vec<Change> = entries.iter().map(change).collect();
        if !changes.is_empty() && self.commit(changes).is_some() {
            if !keeps_marks {
                self.0.screen.update(|screen| screen.tasks.unmark());
            }
            self.say(&format!("{said}: {}. Press u to undo", told(entries)));
        }
    }

    pub(super) fn plan_tasks(&self, targets: &[String], day: Date, said: &str) {
        let entries = self.entries(targets);
        let today = self.today();
        let changes: Vec<Change> =
            entries.iter().flat_map(|entry| action::move_this_one(entry, day, today)).collect();
        if changes.is_empty() {
            self.say(&format!(
                "{} already planned for this day",
                if entries.len() == 1 { "It is" } else { "They are" }
            ));
        } else if self.commit(changes).is_some() {
            self.0.screen.update(|screen| screen.tasks.unmark());
            self.say(&format!("{said}: {}. Press u to undo", told(&entries)));
        }
    }

    fn skip_tasks(&self, targets: &[String]) {
        let entries = self.entries(targets);
        let changes: Vec<Change> =
            entries.iter().flat_map(|entry| action::skip(entry, self.today())).collect();
        if changes.is_empty() {
            self.say("Only something that repeats can be skipped");
        } else if self.commit(changes).is_some() {
            self.0.screen.update(|screen| screen.tasks.unmark());
            self.say(&format!("Skipped once: {}. Press u to undo", told(&entries)));
        }
    }

    fn drop_tasks(&self, targets: &[String]) {
        let entries = self.entries(targets);
        let changes: Vec<Change> = {
            let store = self.0.store.borrow();
            entries.iter().flat_map(|entry| action::let_go(&store, entry)).collect()
        };
        let leaves_the_shown_one = self.shows_one_of(targets);
        if changes.is_empty() || self.commit(changes).is_none() {
            return;
        }
        self.0.screen.update(|screen| {
            screen.tasks.unmark();
            if leaves_the_shown_one {
                screen.tasks.enter(Column::Tasks);
            }
            screen.choose_a_detail();
        });
        let said = match &entries[..] {
            [one] if one.is_repeating() => "No longer repeats",
            _ => "Dropped",
        };
        self.say(&format!("{said}: {}. Press u to undo", told(&entries)));
    }

    pub(super) fn choose_place(&self) {
        let entries = self.chosen_entries();
        let Some(first) = entries.first() else { return };
        if entries.iter().any(|entry| entry.entry_type != EntryType::Task) {
            self.say("Only tasks are kept in lists");
            return;
        }
        let is_same = |list: &Option<String>, section: &Option<String>| {
            entries.iter().all(|entry| entry.list == *list && entry.section == *section)
        };
        let here = first.list.clone();
        let (choices, maker) = self.0.screen.with(|screen| {
            let (tasks, palette) = (&screen.data.tasks, screen.palette);
            let place = |list: Option<&str>, section: Option<&str>| Pick::Place {
                list: list.map(str::to_owned),
                section: section.map(str::to_owned),
            };
            let mut choices = vec![
                Choice::new(INBOX, place(None, None))
                    .marked("▽", palette.muted)
                    .current(is_same(&None, &None)),
            ];
            for list in tasks.lists.iter().filter(|list| list.is_active()) {
                let own = Some(list.reference.clone());
                let whole = Choice::new(&list.title, place(Some(&list.reference), None));
                choices.push(whole.marked("●", palette.of_list(list)).current(is_same(&own, &None)));
                choices.extend(list.sections.iter().map(|section| {
                    let choice = Choice::new(section, place(Some(&list.reference), Some(section)));
                    let is_here = is_same(&own, &Some(section.clone()));
                    choice.aside(&list.title).inside().current(is_here)
                }));
            }
            let lists = tasks.lists.clone();
            let here = here.and_then(|list| tasks.list(&list).cloned());
            let maker: Maker = Box::new(move |typed| {
                let (name, section) = typed.split_once('/').unwrap_or((typed, ""));
                let known = lists.iter().find(|list| list.is_active() && list.is_named(name));
                let inside = if section.is_empty() {
                    here.as_ref().map(|list| (list, typed))
                } else {
                    known.map(|list| (list, section))
                };
                let new_section =
                    inside.filter(|(list, title)| add_section(list, title).is_some()).map(|(list, title)| {
                        let pick = Pick::NewSection { list: list.reference.clone(), title: title.to_owned() };
                        Choice::new(format!("New section \"{}\" in {}", title.trim(), list.title), pick)
                    });
                let new_list = (known.is_none() && section.is_empty())
                    .then(|| Choice::new(format!("New list \"{typed}\""), Pick::NewList(typed.to_owned())));
                new_list.into_iter().chain(new_section).collect()
            });
            (choices, maker)
        });
        let title = format!("Move to a list: {}", told(&entries));
        self.choose(&title, references(&entries), choices, Some(maker));
    }

    fn put_in_place(
        &self,
        targets: &[String],
        (list, section): (Option<String>, Option<String>),
        before: Vec<Change>,
    ) {
        let entries = self.entries(targets);
        let whole = match (&list, &section) {
            (None, _) => INBOX.to_owned(),
            (Some(list), section) => {
                let title =
                    self.0.screen.with(|screen| screen.data.tasks.list(list).map(|list| list.title.clone()));
                let title = title.or_else(|| title_of_new(&before)).unwrap_or_default();
                section.as_ref().map_or_else(|| title.clone(), |section| format!("{title} / {section}"))
            }
        };
        let mut changes = before;
        let mut above: Option<String> = None;
        for entry in &entries {
            let order = rank::at_the_end(above.as_deref(), &entry.reference);
            let mut fields = fields! { "list": list, "section": section, "order": order };
            if entry.parent.is_some() {
                fields.extend(fields! { "parent": Value::Null });
            }
            above = Some(order);
            changes.push(Change::set("entry", &entry.reference, fields));
        }
        if !entries.is_empty() && self.commit(changes).is_some() {
            self.0.screen.update(|screen| screen.tasks.unmark());
            self.say(&format!("Moved to {whole}: {}. Press u to undo", told(&entries)));
        }
    }

    pub(super) fn choose_priority(&self) {
        let entries = self.chosen_entries();
        if entries.is_empty() {
            return;
        }
        let palette = self.0.screen.with(|screen| screen.palette);
        let is_same = |priority| entries.iter().all(|entry| entry.priority == priority);
        let mut choices: Vec<Choice> = Priority::ALL
            .into_iter()
            .map(|priority| {
                let title = life_core::money::capitalized(priority.name());
                let choice = Choice::new(title, Pick::Priority(Some(priority)));
                choice.marked("□", palette.of_priority(priority)).current(is_same(Some(priority)))
            })
            .collect();
        choices.push(
            Choice::new("None", Pick::Priority(None)).marked("□", palette.muted).current(is_same(None)),
        );
        self.choose(&format!("Priority: {}", told(&entries)), references(&entries), choices, None);
    }

    pub(super) fn choose_tag(&self) {
        let entries = self.chosen_entries();
        if entries.is_empty() {
            return;
        }
        let known = self.0.screen.with(|screen| screen.data.tasks.tags.clone());
        let mut tags: Vec<(String, usize)> = known.into_iter().collect();
        tags.sort_by(|one, other| (other.1, &one.0).cmp(&(one.1, &other.0)));
        let has = |tag: &String| entries.iter().all(|entry| entry.tags.contains(tag));
        let choice = |(tag, _): &(String, usize)| {
            Choice::new(format!("#{tag}"), Pick::Tag(tag.clone())).current(has(tag))
        };
        let choices = tags.iter().map(choice).collect();
        let maker: Maker = Box::new(move |typed| {
            let tag = life_core::schema::slug(typed);
            let is_known = tag.is_empty() || tags.iter().any(|(known, _)| *known == tag);
            let new = (!is_known).then(|| Choice::new(format!("New tag #{tag}"), Pick::Tag(tag.clone())));
            new.into_iter().collect()
        });
        self.choose(&format!("Tag: {}", told(&entries)), references(&entries), choices, Some(maker));
    }

    fn choose_goal(&self) {
        let entries = self.chosen_entries();
        if entries.is_empty() {
            return;
        }
        let is_same = |goal: Option<&String>| entries.iter().all(|entry| entry.goal.as_ref() == goal);
        let goals = self.0.screen.with(|screen| screen.data.today.goals.clone());
        let mut choices: Vec<Choice> = goals
            .iter()
            .map(|goal| {
                let pick = Pick::Goal(Some(goal.reference.clone()));
                Choice::new(&goal.title, pick).current(is_same(Some(&goal.reference)))
            })
            .collect();
        choices.push(Choice::new("No goal", Pick::Goal(None)).current(is_same(None)));
        self.choose(&format!("Goal: {}", told(&entries)), references(&entries), choices, None);
    }

    fn choose_arrangement(&self) {
        let view = self.0.screen.with(|screen| screen.tasks.view());
        let (title, choices) = self.0.screen.with(|screen| {
            let tasks = &screen.data.tasks;
            let now = screen.tasks.arrangement(tasks);
            let group = |group: Grouping| {
                Choice::new(title_of_grouping(group), Pick::Group(group)).current(now.group == group)
            };
            let sort = |sort: Sorting| {
                Choice::new(title_of_sorting(sort), Pick::Sort(sort)).current(now.sort == sort)
            };
            let mut groups = Grouping::offered(&screen.tasks.which, tasks);
            groups.retain(|group| view != TasksView::Board || *group != Grouping::None);
            let scale = screen.tasks.views.timeline().scale;
            let scales = Scale::ALL.into_iter().filter(|_| view == TasksView::Timeline).map(|one| {
                Choice::new(format!("Show {}", one.name()), Pick::Scale(one)).current(one == scale)
            });
            let groups = groups.into_iter().map(group);
            let choices: Vec<Choice> = scales.chain(groups).chain(Sorting::ALL.map(sort)).collect();
            (format!("Group and sort {}", screen.tasks.which.title(tasks)), choices)
        });
        self.choose(&title, Vec::new(), choices, None);
    }

    pub(super) fn arrange(&self, change: impl Fn(Arrangement) -> Arrangement) {
        self.0.screen.update(|screen| {
            let tasks = &screen.data.tasks;
            let arrangement = change(screen.tasks.views.arrangement(&screen.tasks.which, tasks));
            let which = screen.tasks.which.clone();
            screen.tasks.views.arrange(&which, arrangement, tasks);
            screen.tasks.arrange(&screen.data);
            screen.tasks.follow(Column::Tasks);
        });
        self.remember_views();
    }

    pub(super) fn remember_views(&self) {
        if let Err(error) = self.0.screen.with(|screen| screen.tasks.views.save()) {
            self.complain(&format!("Could not remember this choice: {error}"));
        }
    }

    pub(super) fn follow_pick(&self, pick: Pick, targets: &[String]) {
        let entries = self.entries(targets);
        match pick {
            Pick::Place { list, section } => self.put_in_place(targets, (list, section), Vec::new()),
            Pick::NewList(title) => {
                let new = self.0.screen.with(|screen| list_named(&title, &screen.data.tasks));
                match new {
                    Some((list, changes)) => self.put_in_place(targets, (Some(list), None), changes),
                    None => self.complain("A list needs a name with letters"),
                }
            }
            Pick::NewSection { list, title } => {
                let change = self.0.screen.with(|screen| add_section(screen.data.tasks.list(&list)?, &title));
                let title = life_core::money::capitalized(title.trim());
                self.put_in_place(targets, (Some(list), Some(title)), change.into_iter().collect());
            }
            Pick::Priority(priority) => {
                let said = priority.map_or("No priority".to_owned(), |priority| {
                    format!("{} priority", life_core::money::capitalized(priority.name()))
                });
                self.change_tasks(&entries, |_| fields! { "priority": priority }, &said, true);
            }
            Pick::Tag(tag) => {
                let has_all = entries.iter().all(|entry| entry.tags.contains(&tag));
                let tags = |entry: &Entry| {
                    let mut tags = entry.tags.clone();
                    tags.retain(|own| *own != tag);
                    if !has_all {
                        tags.push(tag.clone());
                    }
                    fields! { "tags": if tags.is_empty() { Value::Null } else { Value::from(tags) } }
                };
                let said = if has_all { format!("No longer #{tag}") } else { format!("Tagged #{tag}") };
                self.change_tasks(&entries, tags, &said, true);
            }
            Pick::Goal(goal) => {
                self.change_tasks(&entries, |_| fields! { "goal": goal }, "Goal changed", true);
            }
            Pick::Group(group) => self.arrange(|now| Arrangement { group, ..now }),
            Pick::Sort(sort) => self.arrange(|now| Arrangement { sort, ..now }),
            Pick::Asked(asked) => self.follow_asked(asked),
            Pick::Filter(own) => self.change_a_filter(&own),
            Pick::FilterColor(own, color) => self.color_filter(&own, color),
            Pick::Shelf(shelf) => self.choose_showing(&shelf),
            Pick::Shelves => self.choose_shelf(),
            Pick::Showing(shelf, showing) => self.show_shelf(&shelf, showing),
            Pick::Field(detail) => self.change_detail(&detail),
            Pick::Act(act) => self.perform(act),
            Pick::Show(layer) => self.turn_layer(layer),
            Pick::Focus(subject) => self.work_on(subject),
            Pick::Keep(kept) => self.keep_time(kept),
            Pick::Rhythm(part) => self.choose_rhythm_value(part),
            Pick::RhythmValue(part, value) => self.change_rhythm(part, value),
            Pick::Days(part) => self.choose_days_value(part),
            Pick::DaysValue(part, value) => self.change_days(part, value),
            Pick::PlaceOfLight(place) => self.keep_the_place(place),
            Pick::Rule(quarter, part) => self.choose_part_of_a_rule(quarter, part),
            Pick::RuleValue(quarter, value) => self.change_rule(quarter, value),
            Pick::Scale(scale) => self.show_scale(scale),
            Pick::HabitState(state) => self.put_habit_in_state(state, targets),
            Pick::CountdownState(state) => self.put_countdown_in_state(state, targets),
            Pick::Remove(kind) => self.remove_with_history(kind, targets),
            Pick::TieTo(goal) => self.tie_what_was_asked(targets, goal.as_deref()),
            Pick::TieToANewOne => self.make_a_big_goal_for(targets),
            Pick::TieHere(tied) => self.turn_a_tie(&tied, targets),
            Pick::TieANewProject(title) => self.tie_a_new_project(&title, targets),
            Pick::Nothing => {}
            Pick::TakeUpAgain(goal) => self.take_up_again(&goal),
            Pick::LineToSave(line) => self.save_the_chosen_line(&line),
            Pick::CountAccount(account) => self.turn_an_account(&account, targets),
            Pick::OpenLink(address) => self.open_address(&address),
            Pick::DropLink(link) => self.drop_link(&link),
            Pick::AddLink => {
                self.add_a_link("");
            }
            Pick::Attach(path) => self.attach_or_take_off(targets, &path),
            Pick::Manager(program) => self.use_manager(program),
            Pick::Follow(name) => self.follow_measure(&name),
            Pick::FollowOwn(new) => self.follow_own_measure(&new),
            Pick::Watch(wish) => self.grant_to_the_watch(wish),
            Pick::Folder(_) | Pick::Color(_) | Pick::Archive | Pick::BringBack | Pick::DropList => {
                self.change_list(pick, targets);
            }
        }
    }

    pub(super) fn change_detail(&self, detail: &Detail) {
        match detail {
            Detail::When => self.open_picker(),
            Detail::List => self.choose_place(),
            Detail::Priority => self.choose_priority(),
            Detail::Tags => self.choose_tag(),
            Detail::Goal => self.choose_goal(),
            Detail::More => {
                let targets = self.targets();
                let Some(entry) = self.entries(&targets).pop() else { return };
                let missing = self.0.screen.with(|screen| missing(screen, &entry));
                let choices =
                    missing.into_iter().map(|detail| Choice::new(detail.chip(), Pick::Field(detail)));
                self.choose(&format!("Add to: {}", entry.text), targets, choices.collect(), None);
            }
            Detail::Parent => {
                let parent = self.entries(&self.targets()).pop().and_then(|entry| entry.parent);
                if let Some(parent) = parent {
                    self.show_in_list_of(&parent);
                }
            }
            Detail::Title
            | Detail::Time
            | Detail::Length
            | Detail::Repeat
            | Detail::Remind
            | Detail::Subtask(_)
            | Detail::NewSubtask
            | Detail::Notes => {
                self.focus_column(Column::Details);
                self.write(detail.clone());
            }
        }
    }

    fn take_away(&self, detail: &Detail) {
        let name = match detail {
            Detail::When => "day",
            Detail::Priority => "priority",
            Detail::Tags => "tags",
            Detail::Goal => "goal",
            Detail::List => "list",
            other => match other.field() {
                Some(name) => name,
                None => return self.say("There is nothing to take away here"),
            },
        };
        let Some(entry) = self.entries(&self.targets()).pop() else { return };
        let nothing = Value::Null;
        if name == "day" && entry.is_repeating() {
            self.say("It repeats, so it needs a day. Take away Repeats first");
            return;
        }
        let mut fields = Fields::from_iter([(name.to_owned(), nothing.clone())]);
        match detail {
            Detail::When => fields.extend(fields! { "month": nothing }),
            Detail::List => fields.extend(fields! { "section": nothing }),
            _ => {}
        }
        let change = vec![Change::set("entry", &entry.reference, fields)];
        if self.commit(self.for_a_series(change, false)).is_some() {
            self.say(&format!("Taken away from {}. Press u to undo", entry.text));
        }
    }

    pub(super) fn unfold(&self, task: &str) {
        if self.is_on_tasks() {
            self.0.screen.update(|screen| {
                let which = screen.tasks.which.clone();
                screen.tasks.go_to(which, task, &screen.data);
            });
            self.remember_views();
        }
    }

    fn fold(&self) {
        self.0.screen.update(|screen| {
            let page = &mut screen.tasks;
            let which = page.which.clone();
            match (page.column, page.selected().cloned()) {
                (Column::Lists, Some(id)) => {
                    let folder = match &id {
                        RowId::Folder(name) => Some(name.clone()),
                        RowId::List(Filter::List(list)) => {
                            screen.data.tasks.list(list).and_then(|list| list.folder.clone())
                        }
                        _ => None,
                    };
                    let Some(folder) = folder else { return };
                    let is_folded = page.views.is_folder_folded(&folder);
                    page.views.fold_folder(&folder, !is_folded);
                    page.learn(&screen.data);
                    page.select(RowId::Folder(folder), &screen.data);
                }
                (_, Some(RowId::Group(key))) => {
                    let is_folded = page.views.is_group_folded(&which, &key);
                    page.views.fold_group(&which, &key, !is_folded);
                    page.arrange(&screen.data);
                }
                (_, Some(RowId::Entry(task))) => {
                    let entry = page.entry(&screen.data, &task);
                    let parent = entry.and_then(|entry| entry.parent.clone());
                    let has_subtasks = |task: &str| {
                        page.rows.iter().any(|row| {
                            matches!(row, TaskRow::Task { reference, is_folded: Some(_), .. } if reference == task)
                        })
                    };
                    let whole = parent.filter(|parent| has_subtasks(parent)).unwrap_or(task);
                    if has_subtasks(&whole) {
                        let is_folded = page.views.is_task_folded(&whole);
                        page.views.fold_task(&whole, !is_folded);
                        page.select(RowId::Entry(whole), &screen.data);
                        page.arrange(&screen.data);
                    } else if let Some(key) = page.chosen_group().cloned() {
                        page.views.fold_group(&which, &key, true);
                        page.arrange(&screen.data);
                        page.select(RowId::Group(key), &screen.data);
                    }
                }
                _ => {}
            }
        });
        self.remember_views();
    }

    fn fold_all(&self) {
        self.0.screen.update(|screen| {
            let page = &mut screen.tasks;
            let which = page.which.clone();
            if page.column == Column::Lists {
                let folders: Vec<(String, bool)> = page
                    .lists
                    .iter()
                    .filter_map(|row| match row {
                        ListRow::Folder { name, is_folded, .. } => Some((name.clone(), *is_folded)),
                        _ => None,
                    })
                    .collect();
                let folds =
                    folders.iter().any(|(name, is_folded)| !is_folded && name != crate::tasks::ARCHIVED);
                for (name, _) in folders.iter().filter(|(name, _)| name != crate::tasks::ARCHIVED) {
                    page.views.fold_folder(name, folds);
                }
                page.learn(&screen.data);
                return;
            }
            let groups: Vec<(GroupKey, bool)> = page
                .rows
                .iter()
                .filter_map(|row| match row {
                    TaskRow::Group { key, is_folded, .. } if *key != GroupKey::Finished => {
                        Some((key.clone(), *is_folded))
                    }
                    _ => None,
                })
                .collect();
            let folds = groups.iter().any(|(_, is_folded)| !is_folded);
            let chosen = page.chosen_group().cloned();
            for (key, _) in &groups {
                page.views.fold_group(&which, key, folds);
            }
            page.arrange(&screen.data);
            if let Some(key) = chosen.filter(|_| folds) {
                page.select(RowId::Group(key), &screen.data);
            }
        });
        self.remember_views();
    }

    fn move_by_hand(&self, by: isize) {
        let moved = match self.selected() {
            Some(RowId::Detail(Detail::Subtask(subtask))) => self.move_subtask(&subtask, by),
            Some(RowId::Entry(_)) => self.move_tasks(by),
            Some(RowId::Group(_) | RowId::List(_) | RowId::Folder(_)) => self.move_list_or_section(by),
            _ => Err("Choose a line first, then J and K move it".to_owned()),
        };
        match moved {
            Ok(changes) => {
                self.commit(changes);
            }
            Err(why) => self.say(&why),
        }
    }

    fn move_subtask(&self, subtask: &str, by: isize) -> Result<Vec<Change>, String> {
        self.0.screen.with(|screen| {
            let nowhere = || "This is the end of the list".to_owned();
            let entry = screen.entry(subtask).ok_or_else(nowhere)?;
            let parent =
                entry.parent.as_deref().and_then(|parent| screen.entry(parent)).ok_or_else(nowhere)?;
            let all: Vec<&Entry> = parent.subtasks.iter().collect();
            step_among(&all, &[entry], by).ok_or_else(nowhere)
        })
    }

    fn move_tasks(&self, by: isize) -> Result<Vec<Change>, String> {
        let targets = self.targets();
        let selected = self.0.screen.with(|screen| screen.tasks.shown_task().map(str::to_owned));
        let nested = selected.filter(|_| targets.len() == 1).filter(|task| {
            self.0.screen.with(|screen| {
                let is_nested = |row: &TaskRow| {
                    matches!(row, TaskRow::Task { reference, is_subtask: true, .. } if reference == task)
                };
                screen.tasks.rows.iter().any(is_nested)
            })
        });
        if let Some(subtask) = nested {
            return self.move_subtask(&subtask, by);
        }
        let mut unfolded = None;
        let changes = self.0.screen.with(|screen| {
            let page = &screen.tasks;
            let sort = page.arrangement(&screen.data.tasks).sort;
            let groups = page.groups(&screen.data);
            let is_moving = |entry: &&Entry| targets.contains(&entry.reference);
            let holds = groups.iter().position(|group| group.tasks.iter().any(&is_moving));
            let at = holds.ok_or("Choose a task first")?;
            let group = &groups[at];
            if group.key == GroupKey::Finished || page.which == Filter::Done {
                return Err(BY_DAY_DONE.to_owned());
            }
            let moving: Vec<&Entry> = group.tasks.iter().copied().filter(|entry| is_moving(entry)).collect();
            let rest: Vec<&Entry> = group.tasks.iter().copied().filter(|entry| !is_moving(entry)).collect();
            let edge = if by > 0 {
                group.tasks.iter().rposition(&is_moving)
            } else {
                group.tasks.iter().position(&is_moving)
            };
            let before = group.tasks[..edge.unwrap_or(0)].iter().filter(|entry| !is_moving(entry)).count();
            let is_at_the_edge = if by > 0 { before == rest.len() } else { before == 0 };
            if is_at_the_edge && page.has_lanes() {
                let end = if by > 0 { "last" } else { "first" };
                return Err(format!("It is the {end} one here. w carries it to another place"));
            }
            if is_at_the_edge {
                let next = at.checked_add_signed(by).and_then(|next| groups.get(next));
                let next = next.filter(|next| matches!(next.key, GroupKey::Section(_)));
                let Some(next) = next else {
                    let end = if by > 0 { "last" } else { "first" };
                    return Err(format!(
                        "It is the {end} one here. Drag it further, or press m for another day"
                    ));
                };
                unfolded = Some(next.key.clone());
                let ranks = if by > 0 {
                    between(None, next.tasks.first().copied(), &moving)
                } else {
                    between(next.tasks.last().copied(), None, &moving)
                };
                let is_empty = next.tasks.is_empty();
                return Ok(moving
                    .iter()
                    .zip(ranks)
                    .map(|(entry, order)| {
                        let mut fields = next
                            .key
                            .joining(entry, &screen.data.tasks, screen.data.today.day)
                            .unwrap_or_default();
                        if !is_empty {
                            fields.extend(fields! { "order": order });
                        }
                        Change::set("entry", &entry.reference, fields)
                    })
                    .collect());
            }
            let neighbor = if by > 0 { rest[before] } else { rest[before - 1] };
            if !moving.iter().all(|entry| sort.leaves_to_the_hand(neighbor, entry)) {
                return Err(BY_HAND_ONLY.to_owned());
            }
            let place = before.saturating_add_signed(by);
            Ok(put_between(&rest, place, &moving, |entry| sort.leaves_to_the_hand(entry, moving[0])))
        })?;
        if let Some(key) = unfolded {
            self.0.screen.update(|screen| {
                let which = screen.tasks.which.clone();
                screen.tasks.views.fold_group(&which, &key, false);
            });
        }
        Ok(changes)
    }

    pub(super) fn show_in_list(&self) {
        if self.selected() == Some(RowId::Detail(Detail::Goal))
            && let Some(goal) = self.entries(&self.targets()).pop().and_then(|entry| entry.goal)
        {
            self.show_on_goals(RowId::Goal(goal));
            return;
        }
        let task = self.0.screen.with(|screen| {
            let id = screen.selected()?;
            let entry = screen.entry(screen.entry_named_by(id)?)?;
            (entry.entry_type == EntryType::Task).then(|| {
                entry.series.clone().filter(|_| entry.expected).unwrap_or_else(|| entry.reference.clone())
            })
        });
        match task {
            Some(task) => self.show_in_list_of(&task),
            None => self.say("Only a task is in a list"),
        }
    }

    pub(super) fn show_in_list_of(&self, task: &str) {
        let from = self.standing();
        self.go(Page::Tasks);
        self.0.screen.update(|screen| {
            let filter = screen.tasks.home_of(task, &screen.data);
            screen.tasks.go_to(filter, task, &screen.data);
        });
        self.remember_where_from(from);
    }

    pub(super) fn join_group(&self, targets: &[String], key: &GroupKey, order: Option<&[String]>) {
        let entries = self.entries(targets);
        let today = self.today();
        let mut changes = Vec::new();
        let mut what_changed = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            let mut fields = self.taken_out_of_its_task(entry);
            let joined = self.0.screen.with(|screen| key.joining(entry, &screen.data.tasks, today));
            let Some(joined) = joined else {
                self.say(match key {
                    GroupKey::Quarter(None) => "Drop it on a field. This place holds what no rule takes",
                    GroupKey::Quarter(Some(_)) => {
                        "Another field takes every such task first. S changes the rules"
                    }
                    _ => "Drop it on a day, or press m to choose one",
                });
                return;
            };
            if matches!(key, GroupKey::Quarter(_)) {
                what_changed = self.0.screen.with(|screen| fields_told(screen, &joined));
            }
            fields.extend(joined);
            if entry.state == EntryState::Done {
                changes.extend(action::finish_or_reopen(entry, today));
            }
            if let Some(day) = day_of(&fields).filter(|_| entry.is_repeating()) {
                fields.remove("day");
                fields.remove("month");
                if entry.day != Some(day) {
                    changes.extend(action::move_this_one(entry, day, today));
                }
            }
            if let Some(order) = order.and_then(|order| order.get(index)) {
                fields.extend(fields! { "order": order });
            }
            if !fields.is_empty() {
                changes.push(Change::set("entry", &entry.reference, fields));
            }
        }
        let title = self.0.screen.with(|screen| key.title(&screen.data.tasks, screen.data.today.day));
        if !changes.is_empty() && self.commit(changes).is_some() {
            self.0.screen.update(|screen| screen.tasks.unmark());
            let to = if title.is_empty() { "Moved".to_owned() } else { format!("Moved to {title}") };
            let now = match &what_changed[..] {
                [] => String::new(),
                _ if entries.len() > 1 => String::new(),
                now => format!(", now {}", now.join(", ")),
            };
            self.say(&format!("{to}{now}: {}. Press u to undo", told(&entries)));
        }
    }

    pub(super) fn drop_on_list(&self, targets: &[String], filter: &Filter) {
        let today = self.today();
        match filter {
            Filter::List(list) => self.put_in_place(targets, (Some(list.clone()), None), Vec::new()),
            Filter::Inbox => self.put_in_place(targets, (None, None), Vec::new()),
            Filter::Today => self.plan_tasks(targets, today, "Planned for today"),
            Filter::Tomorrow => {
                self.plan_tasks(targets, today.tomorrow().unwrap_or(today), "Moved to tomorrow")
            }
            Filter::Tag(tag) => {
                let entries = self.entries(targets);
                let tags = |entry: &Entry| {
                    let others = entry.tags.iter().filter(|own| *own != tag);
                    fields! { "tags": others.chain([tag]).collect::<Vec<_>>() }
                };
                self.change_tasks(&entries, tags, &format!("Tagged #{tag}"), false);
            }
            Filter::Done => self.finish_tasks(targets),
            Filter::Own(own) => self.drop_on_filter(targets, own),
            Filter::NextDays | Filter::All => self.say("Drop it on a list, a tag, Today or Tomorrow"),
        }
    }

    pub(super) fn taken_out_of_its_task(&self, entry: &Entry) -> Fields {
        let Some(parent) = &entry.parent else { return Fields::new() };
        let (list, section) = self.0.screen.with(|screen| {
            let whole = screen.entry(parent);
            let list = whole.and_then(|whole| whole.list.clone());
            (list, whole.and_then(|whole| whole.section.clone()))
        });
        fields! { "parent": Value::Null, "list": list, "section": section }
    }

    pub(super) fn drop_beside(&self, targets: &[String], beside: &str, is_after: bool) {
        match self.0.screen.with(|screen| landing(screen, targets, beside, is_after)) {
            Some(Landing::InGroup(key, ranks)) => self.join_group(targets, &key, Some(&ranks)),
            Some(Landing::InPlace(changes)) => {
                self.commit(changes);
            }
            Some(Landing::Nowhere(why)) => self.say(why),
            None => self.say("Nothing moved"),
        }
    }
}

fn landing(screen: &Screen, targets: &[String], beside: &str, is_after: bool) -> Option<Landing> {
    let page = &screen.tasks;
    let is_moving = |entry: &&Entry| targets.contains(&entry.reference);
    let moving: Vec<&Entry> = targets.iter().filter_map(|task| screen.entry(task)).collect();
    let parent = moving.first()?.parent.as_deref().and_then(|parent| screen.entry(parent));
    if let Some(parent) = parent
        && moving.iter().all(|entry| entry.parent.as_ref() == Some(&parent.reference))
    {
        let rest: Vec<&Entry> = parent.subtasks.iter().filter(|entry| !is_moving(entry)).collect();
        let above = rest.iter().position(|entry| entry.reference == beside);
        let at = above.map(|above| above + usize::from(is_after));
        let is_right_under_it = is_after && parent.reference == beside;
        if let Some(at) = at.or(is_right_under_it.then_some(0)) {
            return Some(Landing::InPlace(put_between(&rest, at, &moving, |_| true)));
        }
    }
    let sort = page.arrangement(&screen.data.tasks).sort;
    let is_there = |entry: &&Entry| {
        entry.reference == beside || entry.subtasks.iter().any(|inside| inside.reference == beside)
    };
    let groups = page.groups(&screen.data);
    let group = groups.iter().find(|group| group.tasks.iter().any(&is_there))?;
    let rest: Vec<&Entry> = group.tasks.iter().copied().filter(|entry| !is_moving(entry)).collect();
    let at = rest.iter().position(is_there)? + usize::from(is_after);
    let fits = |entry: &Entry| sort.leaves_to_the_hand(entry, moving[0]);
    let ranks = orders_between(&rest, at, &moving, fits);
    if !moving.iter().all(|entry| group.tasks.iter().any(|task| task.reference == entry.reference)) {
        return Some(Landing::InGroup(group.key.clone(), ranks));
    }
    if group.key == GroupKey::Finished || page.which == Filter::Done {
        return Some(Landing::Nowhere(BY_DAY_DONE));
    }
    let neighbors = [at.checked_sub(1), Some(at)].into_iter().flatten().filter_map(|at| rest.get(at));
    if !neighbors.into_iter().any(|entry| fits(entry)) {
        return Some(Landing::Nowhere(BY_HAND_ONLY));
    }
    Some(Landing::InPlace(put_between(&rest, at, &moving, fits)))
}

fn orders_between(
    rest: &[&Entry],
    at: usize,
    moving: &[&Entry],
    fits: impl Fn(&Entry) -> bool,
) -> Vec<String> {
    let above = at.checked_sub(1).and_then(|above| rest.get(above)).copied().filter(|entry| fits(entry));
    let below = rest.get(at).copied().filter(|entry| fits(entry));
    between(above, below, moving)
}

fn put_between(rest: &[&Entry], at: usize, moving: &[&Entry], fits: impl Fn(&Entry) -> bool) -> Vec<Change> {
    let ranks = orders_between(rest, at, moving, fits);
    let change = |(entry, order): (&&Entry, String)| {
        Change::set("entry", &entry.reference, fields! { "order": order })
    };
    moving.iter().zip(ranks).map(change).collect()
}

fn step_among(all: &[&Entry], moving: &[&Entry], by: isize) -> Option<Vec<Change>> {
    let is_moving = |entry: &&&Entry| moving.iter().any(|one| one.reference == entry.reference);
    let at = all.iter().position(|entry| is_moving(&entry))?;
    let rest: Vec<&Entry> = all.iter().filter(|entry| !is_moving(entry)).copied().collect();
    let place = at.checked_add_signed(by).filter(|place| *place <= rest.len())?;
    Some(put_between(&rest, place, moving, |_| true))
}

fn title_of_new(changes: &[Change]) -> Option<String> {
    changes.iter().find_map(|change| match change {
        Change::Set { fields, .. } => fields.get("title").and_then(Value::as_str).map(str::to_owned),
        Change::Drop { .. } => None,
    })
}

fn references(entries: &[Entry]) -> Vec<String> {
    entries.iter().map(|entry| entry.reference.clone()).collect()
}

pub(super) fn told(entries: &[Entry]) -> String {
    match entries {
        [one] => one.text.clone(),
        many => counted(many.len(), "task"),
    }
}
