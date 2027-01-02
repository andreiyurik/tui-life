use crate::focus::Stage;
use crate::keys::{Act, SHORTCUTS};
use crate::page::Page;
use crate::screen::{RowId, Screen, counted};
use crate::tasks::{ARCHIVED, Column};
use life_core::arrange::{GroupKey, Grouping, Sorting};
use life_core::capture::RECIPES;
use life_core::filter::Filter;
use life_core::find::Searched;
use life_core::money::capitalized;
use life_core::project::Project;
use life_core::today::EntryType;
use life_core::views::{CalendarView, GoalsView, ProjectsView, TasksView};

const USEFUL: &[Act] = &[
    Act::Add,
    Act::Focus,
    Act::GoToDay,
    Act::Undo,
    Act::Ask,
    Act::Settings,
    Act::NextView,
    Act::Arrange,
    Act::Help,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Act(Act),
    Page(Page),
    Statistics,
    TasksView(TasksView),
    ProjectsView(ProjectsView),
    GoalsView(GoalsView),
    Links,
    TieToABigGoal,
    TakeUpAgain,
    Calm(bool),
    CalendarView(CalendarView),
    Group(Grouping),
    Sort(Sorting),
    ChangeFilter,
    Shelves,
    MeasureAll,
    Attach,
    Obsidian,
    Manager,
    New { word: &'static str, form: Option<&'static str> },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Command {
    pub text: String,
    pub about: String,
    pub key: &'static str,
    pub doing: Doing,
    pub searched: Searched,
}

impl Command {
    fn new(text: impl Into<String>, doing: Doing) -> Self {
        let text = text.into();
        Self { searched: Searched::new(&text, "", ""), text, about: String::new(), key: "", doing }
    }

    fn about(self, about: impl Into<String>) -> Self {
        Self { about: about.into(), ..self }
    }

    fn also_found_by(self, words: &str) -> Self {
        Self { searched: Searched::new(&self.text, "", words), ..self }
    }

    fn with_key(self, key: &'static str) -> Self {
        Self { key, ..self }
    }

    pub fn name(&self) -> String {
        format!("command {}", self.text.to_lowercase())
    }

    pub fn place_among_useful(&self) -> usize {
        let place = |act: Act| USEFUL.iter().position(|useful| *useful == act);
        match self.doing {
            Doing::Act(act) => place(act).unwrap_or(USEFUL.len()),
            _ => USEFUL.len(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct History {
    pub can_undo: bool,
    pub can_redo: bool,
}

pub fn title_of_grouping(group: Grouping) -> String {
    match group {
        Grouping::None => "Do not group".to_owned(),
        group => format!("Group by {}", group.title().to_lowercase()),
    }
}

pub fn title_of_sorting(sort: Sorting) -> String {
    match sort {
        Sorting::Hand => "Order by hand".to_owned(),
        sort => format!("Sort by {}", sort.title().to_lowercase()),
    }
}

fn is_about_the_chosen(act: Act) -> bool {
    matches!(
        act,
        Act::Toggle
            | Act::Open
            | Act::Fill
            | Act::Shorter
            | Act::ShowInList
            | Act::PickUp
            | Act::NoDay
            | Act::AddSubtask
            | Act::Edit
            | Act::EditAll
            | Act::Drop
            | Act::Tomorrow
            | Act::Today
            | Act::Move
            | Act::Star
            | Act::Priority
            | Act::PutInList
            | Act::Tag
            | Act::Mark
            | Act::Skip
            | Act::Finish
            | Act::Rate
            | Act::Target
            | Act::OpenLink
            | Act::OpenFolder
    )
}

fn works_in_focus(screen: &Screen, act: Act) -> Option<bool> {
    let stage = screen.focus.stage();
    let is_timer = !screen.is_on_statistics();
    Some(match act {
        Act::Open | Act::Focus => is_timer,
        Act::StopTimer => is_timer && stage != Stage::Rest,
        Act::TakeBreak => is_timer && !stage.is_break(),
        Act::Skip => is_timer && (stage.is_break() || stage == Stage::RoundOver),
        Act::NextView => is_timer && stage == Stage::Rest,
        _ => return None,
    })
}

pub fn works_here(screen: &Screen, act: Act, history: History) -> bool {
    if screen.is_focused
        && let Some(works) = works_in_focus(screen, act)
    {
        return works;
    }
    let chosen = screen.selected();
    let entry = chosen.and_then(|id| screen.entry(screen.entry_named_by(id)?));
    let is_a_task = entry.is_some_and(|entry| entry.entry_type == EntryType::Task);
    let is_a_place = chosen == Some(&RowId::Calendar);
    let is_an_own_place = match chosen {
        Some(RowId::List(filter)) => matches!(filter, Filter::List(_) | Filter::Own(_)),
        Some(RowId::Folder(name)) => name != ARCHIVED,
        Some(RowId::Group(key)) => matches!(key, GroupKey::Section(Some(_))),
        Some(RowId::Shelf(_) | RowId::File(_) | RowId::MoreFiles(_) | RowId::Collection(_)) => false,
        _ => true,
    };
    let is_a_thing = chosen.is_some() && !is_a_place && is_an_own_place;
    let is_written = match chosen {
        Some(RowId::Review(week)) => screen.data.weeks.has_note(*week),
        Some(RowId::Budget(category)) => {
            let mut categories = screen.data.money.categories.iter();
            categories.any(|one| one.category == *category && one.budget.is_some())
        }
        Some(RowId::Need(..) | RowId::Waiting) => false,
        _ => true,
    };
    let item = match chosen {
        Some(RowId::Item(reference)) => screen.item(reference),
        _ => None,
    };
    let has_amount = screen.selected_habit().is_some_and(|(habit, _)| habit.daily.is_some());
    let is_countdown = matches!(chosen, Some(RowId::Countdown(_)));
    if let Some(works) = screen.works_on_board(act) {
        return works;
    }
    if let Some(works) = screen.works_on_the_path(act) {
        return works;
    }
    match act {
        Act::Shorter | Act::Open | Act::Fill if screen.selected_habit().is_some() => has_amount,
        Act::Fill => false,
        Act::TakeBreak => screen.is_on_review(),
        Act::PickUp if screen.is_on_money() => true,
        Act::AddList if screen.is_on_review() => screen.answer_to_plan().is_some(),
        Act::CloseDay => screen.is_on_cockpit() && !screen.is_closing(),
        Act::Finish | Act::Go(_) | Act::AddList | Act::AddFilter | Act::StopTimer => false,
        act if act.is_a_step() => false,
        Act::Toggle | Act::Open => chosen.is_some(),
        Act::ShowInList | Act::AddSubtask | Act::PutInList => is_a_task,
        Act::PickUp => entry.is_some() && screen.column() != Column::Lists,
        Act::NoDay if item.is_some() => screen.one_step_back().is_some(),
        Act::NoDay => entry.is_some_and(|entry| entry.day.is_some()),
        Act::Today => entry.is_some() || is_a_place,
        Act::Star if is_countdown => true,
        Act::Tomorrow | Act::Move | Act::Star | Act::Priority | Act::Tag => entry.is_some(),
        Act::Mark => entry.is_some() && screen.column() == Column::Tasks,
        Act::OpenFolder if screen.is_on_money() => true,
        Act::OpenFolder => screen.is_on_projects() && screen.project().is_some_and(Project::has_files),
        Act::Drop => is_a_thing && is_written,
        Act::Edit => {
            is_a_thing && !matches!(chosen, Some(RowId::Need(..) | RowId::Waiting | RowId::Attachment(_)))
        }
        Act::EditAll => {
            let has_fields = !matches!(
                chosen,
                Some(
                    RowId::Need(..)
                        | RowId::Waiting
                        | RowId::Folder(_)
                        | RowId::Group(_)
                        | RowId::Attachment(_)
                )
            );
            is_a_thing && has_fields
        }
        Act::Skip => entry.is_some_and(crate::screen::can_be_skipped),
        Act::Fold if screen.is_on_calendar() => screen.calendar.shows_hours(),
        Act::NextView if screen.is_on_tasks() => screen.tasks.which != Filter::Done,
        Act::ClearLeftovers => !screen.data.today.leftovers.is_empty(),
        Act::Rate => item.is_some(),
        Act::Target => matches!(chosen, Some(RowId::Measure(_) | RowId::MeasureDay(..))),
        Act::OpenLink => item.is_some_and(|item| item.link.is_some()),
        Act::Waiting => screen.waits.is_some(),
        Act::Undo => history.can_undo,
        Act::Redo => history.can_redo,
        _ => true,
    }
}

const OLD_NAME: &str = "focus";

fn from_keys(screen: &Screen, history: History) -> Vec<Command> {
    let marked = screen.tasks.marked.len();
    let chosen = match screen.selected() {
        _ if screen.is_on_tasks() && marked > 1 => counted(marked, "task"),
        Some(id) => screen.title_of(id),
        None => String::new(),
    };
    let mut commands: Vec<Command> = Vec::new();
    for shortcut in SHORTCUTS.iter().filter(|shortcut| !shortcut.shown.is_empty()) {
        let doing = Doing::Act(shortcut.act);
        let is_new = !commands.iter().any(|command| command.doing == doing);
        if !is_new || !screen.is_told(shortcut.told) || !works_here(screen, shortcut.act, history) {
            continue;
        }
        let does = screen.does(shortcut.act).unwrap_or(shortcut.does);
        let command = Command::new(capitalized(does), doing).with_key(shortcut.shown);
        let command = if shortcut.act == Act::Focus { command.also_found_by(OLD_NAME) } else { command };
        let is_about_the_chosen = is_about_the_chosen(shortcut.act);
        commands.push(command.about(if is_about_the_chosen { chosen.as_str() } else { "" }));
    }
    commands
}

fn arrangements(screen: &Screen) -> Vec<Command> {
    if !screen.is_on_tasks() {
        return Vec::new();
    }
    let (page, tasks) = (&screen.tasks, &screen.data.tasks);
    let (view, now) = (page.view(), page.arrangement(tasks));
    let title = page.which.title(tasks);
    let has_groups = |group: &Grouping| match view {
        TasksView::Matrix => false,
        TasksView::Board => *group != Grouping::None,
        TasksView::List | TasksView::Timeline => true,
    };
    let groups = Grouping::offered(&page.which, tasks).into_iter().filter(has_groups);
    let groups = groups
        .filter(|group| *group != now.group)
        .map(|group| Command::new(title_of_grouping(group), Doing::Group(group)).about(&title).with_key("S"));
    let sorts = Sorting::ALL.into_iter().filter(|sort| *sort != now.sort);
    let sorts =
        sorts.map(|sort| Command::new(title_of_sorting(sort), Doing::Sort(sort)).about(&title).with_key("S"));
    groups.chain(sorts).collect()
}

fn new_things() -> Vec<Command> {
    let mut made: Vec<&str> = Vec::new();
    let mut commands = Vec::new();
    for recipe in RECIPES.iter().filter(|recipe| recipe.makes != "list") {
        if made.contains(&recipe.makes) {
            continue;
        }
        made.push(recipe.makes);
        let word = if recipe.makes == "note" { "-" } else { recipe.word };
        let doing = Doing::New { word, form: recipe.form };
        let text = format!("New {}", recipe.makes);
        let command = Command::new(text, doing).about(recipe.example);
        commands.push(command.also_found_by(&format!("add {}", recipe.word)).with_key("a"));
    }
    commands
}

pub fn commands(screen: &Screen, history: History) -> Vec<Command> {
    let is_here = |page: Page| screen.page == page && !screen.is_focused;
    let pages = Page::ALL.into_iter().filter(|page| !is_here(*page)).map(|page| {
        let command = Command::new(page.name(), Doing::Page(page)).about("page");
        command.also_found_by("page").with_key(page.key())
    });
    let which = screen.tasks.which.title(&screen.data.tasks);
    let is_shown = |view: TasksView| screen.is_on_tasks() && screen.tasks.view() == view;
    let views =
        TasksView::ALL.into_iter().filter(|view| screen.tasks.which != Filter::Done && !is_shown(*view));
    let views = views.map(|view| {
        let command = Command::new(view.name(), Doing::TasksView(view)).also_found_by("view tasks board");
        command.about(format!("view of {which}")).with_key("v")
    });
    let is_shown = |view: CalendarView| screen.is_on_calendar() && screen.calendar.view() == view;
    let times = CalendarView::ALL.into_iter().filter(|view| !is_shown(*view)).map(|view| {
        let command = Command::new(view.name(), Doing::CalendarView(view)).also_found_by("view calendar");
        command.about("view of the Calendar").with_key("v")
    });
    let is_shown = |view: ProjectsView| screen.is_on_projects() && screen.tasks.views.projects() == view;
    let has_projects = !screen.data.projects.all.is_empty();
    let boards = ProjectsView::ALL.into_iter().filter(|view| has_projects && !is_shown(*view)).map(|view| {
        let words = match view {
            ProjectsView::Desk => "view projects folders files",
            ProjectsView::Board => "view projects board stages cards",
        };
        let command = Command::new(format!("{} of projects", view.name()), Doing::ProjectsView(view));
        command.also_found_by(words).about("view of Projects").with_key("v")
    });
    let is_shown = |view: GoalsView| screen.is_on_the_goals_page() && screen.goals_view() == view;
    let mountains = GoalsView::ALL.into_iter().filter(|view| !is_shown(*view)).map(|view| {
        let words = match view {
            GoalsView::Mountains => "view big goals years dreams",
            GoalsView::Goals => "view small goals habits countdowns",
        };
        let command = Command::new(view.name(), Doing::GoalsView(view));
        command.also_found_by(words).about("view of Goals").with_key("v")
    });
    let links = screen.owner_of_links().map(|_| {
        Command::new("Links", Doing::Links)
            .about("open, add or take away")
            .also_found_by("web address url site")
            .with_key("gx")
    });
    let ties = screen.list_under_the_cursor().map(|_| {
        Command::new("Tie to a big goal", Doing::TieToABigGoal).about("what it leads to").with_key("b")
    });
    let taken_up = (!screen.data.big_goals.let_go.is_empty()).then(|| {
        Command::new("Take up a big goal again", Doing::TakeUpAgain)
            .about("one of those you let go")
            .also_found_by("restore bring back dropped let go")
    });
    let is_calm = screen.tasks.views.is_calm();
    let calm = match is_calm {
        true => Command::new("Motion again", Doing::Calm(false)).about("animations play"),
        false => Command::new("Calm motion", Doing::Calm(true)).about("no animation on this device"),
    };
    let calm = calm.also_found_by("animation still calm motion");
    let statistics = (!screen.is_on_statistics()).then(|| {
        Command::new("Statistics", Doing::Statistics)
            .about("tasks, habits and Monk mode")
            .also_found_by("focus time finished kept")
    });
    let list = Command::new("New list", Doing::Act(Act::AddList)).also_found_by("add").with_key("o");
    let filter = Command::new("New filter", Doing::Act(Act::AddFilter)).also_found_by("add saved search");
    let filter = filter.with_key("O");
    let change = screen.tasks.which.own(&screen.data.tasks).filter(|_| screen.is_on_tasks()).map(|own| {
        let command = Command::new("Change the filter", Doing::ChangeFilter);
        command.about(&own.title).also_found_by("edit").with_key("e")
    });
    let shelves = Command::new("Show or hide smart lists", Doing::Shelves)
        .about("Today, Tomorrow, Tags and more")
        .also_found_by("today tomorrow next inbox all done tags beside");
    let obsidian = Command::new("Open Obsidian", Doing::Obsidian);
    let obsidian =
        obsidian.about("your notes, or the note of the project").also_found_by("vault notes knowledge");
    let attach = screen.project().filter(|_| screen.is_on_projects()).map(|project| {
        let command = Command::new("Attach a folder or a file", Doing::Attach);
        command.about(&project.title).also_found_by("add link files").with_key("+")
    });
    let round = (screen.is_on_health()).then(|| {
        Command::new("Measure all places", Doing::MeasureAll)
            .about("one after another")
            .also_found_by("tape round body")
            .with_key("o")
    });
    let measures = (screen.is_on_health()).then(|| {
        Command::new("Choose what to measure", Doing::Act(Act::AddFilter))
            .about("add a measure, or one of your own")
            .also_found_by("follow track hidden health")
            .with_key("O")
    });
    let manager = Command::new("Choose the file manager", Doing::Manager)
        .about("it opens the folders of your projects")
        .also_found_by("files folder tfm yazi dolphin");
    from_keys(screen, history)
        .into_iter()
        .chain(attach)
        .chain(round)
        .chain(measures)
        .chain(pages)
        .chain(views)
        .chain(times)
        .chain(boards)
        .chain(mountains)
        .chain(links)
        .chain(ties)
        .chain(taken_up)
        .chain([calm])
        .chain(statistics)
        .chain([list])
        .chain((!screen.is_on_health()).then_some(filter))
        .chain(change)
        .chain([shelves, obsidian, manager])
        .chain(arrangements(screen))
        .chain(new_things())
        .collect()
}
