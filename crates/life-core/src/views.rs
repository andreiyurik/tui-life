use crate::arrange::{Arrangement, GroupKey, Grouping};
use crate::calendar::{Plan, PlanKind};
use crate::error::{Error, Result};
use crate::filter::Filter;
use crate::location::replace_file;
use crate::tasks::Tasks;
use crate::timeline::Scale;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const NOTHING_IN_GROUPS: &str = "everything";
const MOST_RECENT: usize = 40;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CalendarView {
    Day,
    #[default]
    #[serde(rename = "3 days")]
    ThreeDays,
    Week,
    Month,
    Year,
    Agenda,
}

impl CalendarView {
    pub const ALL: [Self; 6] =
        [Self::Day, Self::ThreeDays, Self::Week, Self::Month, Self::Year, Self::Agenda];

    pub fn name(self) -> &'static str {
        match self {
            Self::Day => "Day",
            Self::ThreeDays => "3 days",
            Self::Week => "Week",
            Self::Month => "Month",
            Self::Year => "Year",
            Self::Agenda => "Agenda",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub fn days_with_hours(self) -> Option<i32> {
        match self {
            Self::Day => Some(1),
            Self::ThreeDays => Some(3),
            Self::Week => Some(7),
            Self::Month | Self::Year | Self::Agenda => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TasksView {
    #[default]
    List,
    Board,
    Matrix,
    Timeline,
}

impl TasksView {
    pub const ALL: [Self; 4] = [Self::List, Self::Board, Self::Matrix, Self::Timeline];

    pub fn name(self) -> &'static str {
        match self {
            Self::List => "List",
            Self::Board => "Kanban",
            Self::Matrix => "Matrix",
            Self::Timeline => "Timeline",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    pub fn arranged(self, arrangement: Arrangement) -> Arrangement {
        let group = match (self, arrangement.group) {
            (Self::Board, Grouping::None) => Grouping::Date,
            (Self::Matrix, _) => Grouping::Matrix,
            (_, group) => group,
        };
        Arrangement { group, ..arrangement }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProjectsView {
    #[default]
    Desk,
    Board,
}

impl ProjectsView {
    pub const ALL: [Self; 2] = [Self::Desk, Self::Board];

    pub fn name(self) -> &'static str {
        match self {
            Self::Desk => "Desk",
            Self::Board => "Kanban",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }

    fn is_usual(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GoalsView {
    Mountains,
    Goals,
}

impl GoalsView {
    pub const ALL: [Self; 2] = [Self::Mountains, Self::Goals];

    pub fn name(self) -> &'static str {
        match self {
            Self::Mountains => "Mountains",
            Self::Goals => "Goals and habits",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct TimelineChoices {
    pub scale: Scale,
    pub shows_to_plan: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    Finished,
    Bills,
    Goals,
    Countdowns,
    Inbox,
    Focus,
    List(String),
}

impl Layer {
    fn holds(&self, plan: &Plan) -> bool {
        match self {
            Self::Finished => plan.done,
            Self::Bills => plan.kind == PlanKind::Bill,
            Self::Goals => plan.kind == PlanKind::Deadline,
            Self::Countdowns => plan.kind == PlanKind::Countdown,
            Self::Focus => false,
            Self::Inbox => plan.kind == PlanKind::Task && plan.list.is_none(),
            Self::List(list) => plan.list.as_ref() == Some(list),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CalendarChoices {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub view: Option<CalendarView>,
    #[serde(default)]
    pub shows_to_plan: bool,
    #[serde(default)]
    pub shows_focus: bool,
    #[serde(default)]
    pub hidden: BTreeSet<Layer>,
}

impl CalendarChoices {
    pub fn shows(&self, plan: &Plan) -> bool {
        !self.hidden.iter().any(|layer| layer.holds(plan))
    }

    pub fn has_on(&self, layer: &Layer) -> bool {
        if *layer == Layer::Focus { self.shows_focus } else { !self.hidden.contains(layer) }
    }

    pub fn turn(&mut self, layer: Layer) {
        if layer == Layer::Focus {
            self.shows_focus = !self.shows_focus;
        } else if !self.hidden.remove(&layer) {
            self.hidden.insert(layer);
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Showing {
    #[default]
    #[serde(rename = "always")]
    Always,
    #[serde(rename = "when not empty")]
    WhenNotEmpty,
    #[serde(rename = "never")]
    Never,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shelf {
    Smart(Filter),
    Tags,
}

impl Shelf {
    pub const TAGS: &str = "tags";

    fn name(&self) -> String {
        match self {
            Self::Smart(filter) => filter.name(),
            Self::Tags => Self::TAGS.to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
struct Saved {
    #[serde(default)]
    arranged: BTreeMap<String, Arrangement>,
    #[serde(default)]
    turned: BTreeMap<String, BTreeSet<String>>,
    #[serde(default)]
    folded_folders: BTreeSet<String>,
    #[serde(default)]
    folded_tasks: BTreeSet<String>,
    #[serde(default)]
    calendar: CalendarChoices,
    #[serde(default)]
    shown: BTreeMap<String, TasksView>,
    #[serde(default)]
    timeline: TimelineChoices,
    #[serde(default)]
    beside: BTreeMap<String, Showing>,
    #[serde(default)]
    recent: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    manager: Option<String>,
    #[serde(default, skip_serializing_if = "ProjectsView::is_usual")]
    projects: ProjectsView,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    goals: Option<GoalsView>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    is_calm: bool,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    celebrated: BTreeSet<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Views {
    folder: PathBuf,
    saved: Saved,
}

fn turn(names: &mut BTreeSet<String>, name: &str, is_in: bool) {
    if is_in {
        names.insert(name.to_owned());
    } else {
        names.remove(name);
    }
}

impl Views {
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        let folder = folder.into();
        let text = fs::read_to_string(folder.join("views.json")).unwrap_or_default();
        Self { folder, saved: serde_json::from_str(&text).unwrap_or_default() }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub fn save(&self) -> Result<()> {
        fs::create_dir_all(&self.folder).map_err(Error::io(&self.folder))?;
        let text = serde_json::to_string_pretty(&self.saved).map_err(Error::Encode)?;
        replace_file(&self.folder, "views.json", &text)
    }

    pub fn arrangement(&self, filter: &Filter, tasks: &Tasks) -> Arrangement {
        let usual = Arrangement::usual(filter, tasks);
        let Some(chosen) = self.saved.arranged.get(&filter.name()) else { return usual };
        let is_offered = Grouping::offered(filter, tasks).contains(&chosen.group);
        Arrangement { group: if is_offered { chosen.group } else { usual.group }, sort: chosen.sort }
    }

    pub fn arrange(&mut self, filter: &Filter, arrangement: Arrangement, tasks: &Tasks) {
        if arrangement == Arrangement::usual(filter, tasks) {
            self.saved.arranged.remove(&filter.name());
        } else {
            self.saved.arranged.insert(filter.name(), arrangement);
        }
    }

    pub fn shown(&self, filter: &Filter) -> TasksView {
        let chosen = self.saved.shown.get(&filter.name()).copied();
        chosen.filter(|_| *filter != Filter::Done).unwrap_or_default()
    }

    pub fn show(&mut self, filter: &Filter, view: TasksView) {
        if view == TasksView::default() {
            self.saved.shown.remove(&filter.name());
        } else {
            self.saved.shown.insert(filter.name(), view);
        }
    }

    pub fn timeline(&self) -> &TimelineChoices {
        &self.saved.timeline
    }

    pub fn timeline_mut(&mut self) -> &mut TimelineChoices {
        &mut self.saved.timeline
    }

    pub fn calendar(&self) -> &CalendarChoices {
        &self.saved.calendar
    }

    pub fn calendar_mut(&mut self) -> &mut CalendarChoices {
        &mut self.saved.calendar
    }

    pub fn showing(&self, shelf: &Shelf) -> Showing {
        self.saved.beside.get(&shelf.name()).copied().unwrap_or_default()
    }

    pub fn show_beside(&mut self, shelf: &Shelf, showing: Showing) {
        if showing == Showing::Always {
            self.saved.beside.remove(&shelf.name());
        } else {
            self.saved.beside.insert(shelf.name(), showing);
        }
    }

    pub fn hides_some(&self) -> bool {
        !self.saved.beside.is_empty()
    }

    pub fn projects(&self) -> ProjectsView {
        self.saved.projects
    }

    pub fn show_projects(&mut self, view: ProjectsView) {
        self.saved.projects = view;
    }

    pub fn goals(&self) -> Option<GoalsView> {
        self.saved.goals
    }

    pub fn show_goals(&mut self, view: GoalsView) {
        self.saved.goals = Some(view);
    }

    pub fn is_calm(&self) -> bool {
        self.saved.is_calm
    }

    pub fn move_calmly(&mut self, is_calm: bool) {
        self.saved.is_calm = is_calm;
    }

    pub fn has_celebrated(&self, big_goal: &str) -> bool {
        self.saved.celebrated.contains(big_goal)
    }

    pub fn celebrate(&mut self, big_goal: &str, is_celebrated: bool) {
        turn(&mut self.saved.celebrated, big_goal, is_celebrated);
    }

    pub fn manager(&self) -> Option<&str> {
        self.saved.manager.as_deref()
    }

    pub fn choose_manager(&mut self, program: Option<&str>) {
        self.saved.manager = program.map(str::to_owned);
    }

    pub fn recent(&self) -> &[String] {
        &self.saved.recent
    }

    pub fn chose(&mut self, name: String) {
        self.saved.recent.retain(|recent| *recent != name);
        self.saved.recent.insert(0, name);
        self.saved.recent.truncate(MOST_RECENT);
    }

    pub fn is_group_folded(&self, filter: &Filter, group: &GroupKey) -> bool {
        let is_turned = self.saved.turned.get(&filter.name()).is_some_and(|all| all.contains(&group.name()));
        group.name() != NOTHING_IN_GROUPS && is_turned != group.is_usually_folded()
    }

    pub fn fold_group(&mut self, filter: &Filter, group: &GroupKey, is_folded: bool) {
        let turned = self.saved.turned.entry(filter.name()).or_default();
        turn(turned, &group.name(), is_folded != group.is_usually_folded());
        self.saved.turned.retain(|_, turned| !turned.is_empty());
    }

    pub fn is_folder_folded(&self, folder: &str) -> bool {
        self.saved.folded_folders.contains(folder)
    }

    pub fn fold_folder(&mut self, folder: &str, is_folded: bool) {
        turn(&mut self.saved.folded_folders, folder, is_folded);
    }

    pub fn is_task_folded(&self, task: &str) -> bool {
        self.saved.folded_tasks.contains(task)
    }

    pub fn fold_task(&mut self, task: &str, is_folded: bool) {
        turn(&mut self.saved.folded_tasks, task, is_folded);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arrange::Sorting;

    #[test]
    fn a_smart_list_is_shown_always_when_not_empty_or_never() {
        let folder = tempfile::tempdir().unwrap();
        let mut views = Views::in_folder(folder.path());
        assert_eq!(
            (views.showing(&Shelf::Smart(Filter::Tomorrow)), views.hides_some()),
            (Showing::Always, false)
        );
        views.show_beside(&Shelf::Smart(Filter::Tomorrow), Showing::WhenNotEmpty);
        views.show_beside(&Shelf::Tags, Showing::Never);
        views.save().unwrap();
        let text = fs::read_to_string(folder.path().join("views.json")).unwrap();
        assert!(text.contains("\"tomorrow\": \"when not empty\""), "{text}");
        let mut views = Views::in_folder(folder.path());
        assert_eq!(views.showing(&Shelf::Smart(Filter::Tomorrow)), Showing::WhenNotEmpty);
        assert_eq!(views.showing(&Shelf::Tags), Showing::Never);
        views.show_beside(&Shelf::Smart(Filter::Tomorrow), Showing::Always);
        views.show_beside(&Shelf::Tags, Showing::Always);
        assert!(!views.hides_some());
    }

    #[test]
    fn choices_are_kept_for_each_list_and_only_when_they_differ_from_the_usual() {
        let folder = tempfile::tempdir().unwrap();
        let tasks = Tasks::default();
        let mut views = Views::in_folder(folder.path().join("new"));
        let (inbox, all) = (Filter::Inbox, Filter::All);
        let usual = views.arrangement(&inbox, &tasks);
        let by_title = Arrangement { group: Grouping::None, sort: Sorting::Title };
        views.arrange(&inbox, by_title, &tasks);
        views.fold_group(&inbox, &GroupKey::Finished, false);
        views.fold_group(&inbox, &GroupKey::Priority(None), true);
        views.fold_folder("House", true);
        views.fold_task("trip", true);
        views.save().unwrap();
        let views = Views::in_folder(folder.path().join("new"));
        assert_eq!(views.arrangement(&inbox, &tasks), by_title);
        assert_ne!(views.arrangement(&all, &tasks), by_title);
        assert!(!views.is_group_folded(&inbox, &GroupKey::Finished));
        assert!(views.is_group_folded(&inbox, &GroupKey::Priority(None)));
        assert!(views.is_group_folded(&all, &GroupKey::Finished), "finished tasks start folded");
        assert!(views.is_folder_folded("House") && views.is_task_folded("trip"));
        let mut again = views;
        again.arrange(&inbox, usual, &tasks);
        again.fold_group(&inbox, &GroupKey::Finished, true);
        again.fold_group(&inbox, &GroupKey::Priority(None), false);
        assert!(again.saved.arranged.is_empty() && again.saved.turned.is_empty());
    }

    #[test]
    fn a_grouping_that_makes_no_sense_any_more_is_left() {
        let mut views = Views::default();
        let work = Filter::List("work".to_owned());
        views.arrange(
            &work,
            Arrangement { group: Grouping::Section, sort: Sorting::Title },
            &Tasks::default(),
        );
        assert_eq!(
            views.arrangement(&work, &Tasks::default()),
            Arrangement { group: Grouping::None, sort: Sorting::Title }
        );
    }

    #[test]
    fn the_calendar_remembers_its_view_and_what_is_hidden() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("views.json"), "{ \"folded_folders\": [\"House\"] }").unwrap();
        let mut views = Views::in_folder(folder.path());
        assert_eq!((views.calendar(), views.is_folder_folded("House")), (&CalendarChoices::default(), true));
        let choices = views.calendar_mut();
        choices.view = Some(CalendarView::ThreeDays);
        choices.shows_to_plan = true;
        for layer in [Layer::List("work".to_owned()), Layer::Finished, Layer::Bills, Layer::Bills] {
            choices.turn(layer);
        }
        views.save().unwrap();
        let text = fs::read_to_string(folder.path().join("views.json")).unwrap();
        assert!(text.contains("\"3 days\"") && text.contains("\"list\": \"work\""), "{text}");
        let views = Views::in_folder(folder.path());
        assert_eq!(views.calendar().view, Some(CalendarView::ThreeDays));
        let hidden: Vec<&Layer> = views.calendar().hidden.iter().collect();
        assert_eq!(hidden, [&Layer::Finished, &Layer::List("work".to_owned())]);
        let mut choices = CalendarChoices::default();
        assert!(!choices.has_on(&Layer::Focus) && choices.has_on(&Layer::Bills));
        choices.turn(Layer::Focus);
        assert!(choices.has_on(&Layer::Focus) && choices.hidden.is_empty());
    }

    #[test]
    fn every_list_remembers_how_it_is_shown() {
        let folder = tempfile::tempdir().unwrap();
        let mut views = Views::in_folder(folder.path());
        let work = Filter::List("work".to_owned());
        assert_eq!(views.shown(&work), TasksView::List);
        views.show(&work, TasksView::Board);
        views.show(&Filter::Today, TasksView::Matrix);
        views.show(&Filter::Done, TasksView::Board);
        views.timeline_mut().scale = Scale::Months;
        views.save().unwrap();
        let mut views = Views::in_folder(folder.path());
        assert_eq!((views.shown(&work), views.shown(&Filter::Today)), (TasksView::Board, TasksView::Matrix));
        assert_eq!(views.shown(&Filter::Done), TasksView::List, "finished tasks are always a list");
        assert_eq!((views.shown(&Filter::All), views.timeline().scale), (TasksView::List, Scale::Months));
        views.show(&work, TasksView::List);
        assert_eq!(views.saved.shown.len(), 2);
        let names: Vec<&str> = TasksView::ALL.map(|view| view.next().name()).to_vec();
        assert_eq!(names, ["Kanban", "Matrix", "Timeline", "List"]);
    }

    #[test]
    fn the_projects_remember_the_desk_or_the_board() {
        let folder = tempfile::tempdir().unwrap();
        let mut views = Views::in_folder(folder.path());
        assert_eq!(views.projects(), ProjectsView::Desk);
        views.show_projects(views.projects().next());
        views.save().unwrap();
        let mut views = Views::in_folder(folder.path());
        assert_eq!((views.projects(), views.projects().name()), (ProjectsView::Board, "Kanban"));
        views.show_projects(views.projects().next());
        assert_eq!(views.saved, Saved::default());
    }

    #[test]
    fn what_was_chosen_last_comes_first_and_only_once() {
        let folder = tempfile::tempdir().unwrap();
        let mut views = Views::in_folder(folder.path());
        for name in ["entry a", "list work", "entry a"] {
            views.chose(name.to_owned());
        }
        views.save().unwrap();
        let mut views = Views::in_folder(folder.path());
        assert_eq!(views.recent(), ["entry a", "list work"]);
        for number in 0..2 * MOST_RECENT {
            views.chose(format!("entry {number}"));
        }
        assert_eq!((views.recent().len(), views.recent()[0].as_str()), (MOST_RECENT, "entry 79"));
    }

    #[test]
    fn a_board_always_has_columns_and_the_matrix_its_own_groups() {
        let flat = Arrangement { group: Grouping::None, sort: Sorting::Title };
        let grouped = TasksView::ALL.map(|view| view.arranged(flat).group);
        assert_eq!(grouped, [Grouping::None, Grouping::Date, Grouping::Matrix, Grouping::None]);
    }

    #[test]
    fn a_damaged_file_only_loses_the_choices() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("views.json"), "{").unwrap();
        assert_eq!(Views::in_folder(folder.path()).saved, Saved::default());
    }
}
