use crate::arrange::{Arrangement, GroupKey, Grouping};
use crate::calendar::{Plan, PlanKind};
use crate::error::{Error, Result};
use crate::filter::Filter;
use crate::location::replace_file;
use crate::tasks::Tasks;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

const NOTHING_IN_GROUPS: &str = "everything";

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

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layer {
    Finished,
    Bills,
    Goals,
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

    pub fn calendar(&self) -> &CalendarChoices {
        &self.saved.calendar
    }

    pub fn calendar_mut(&mut self) -> &mut CalendarChoices {
        &mut self.saved.calendar
    }

    pub fn is_group_folded(&self, filter: &Filter, group: &GroupKey) -> bool {
        let is_turned = self.saved.turned.get(&filter.name()).is_some_and(|all| all.contains(&group.name()));
        group.name() != NOTHING_IN_GROUPS && is_turned != (*group == GroupKey::Finished)
    }

    pub fn fold_group(&mut self, filter: &Filter, group: &GroupKey, is_folded: bool) {
        let turned = self.saved.turned.entry(filter.name()).or_default();
        turn(turned, &group.name(), is_folded != (*group == GroupKey::Finished));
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
    fn a_damaged_file_only_loses_the_choices() {
        let folder = tempfile::tempdir().unwrap();
        fs::write(folder.path().join("views.json"), "{").unwrap();
        assert_eq!(Views::in_folder(folder.path()).saved, Saved::default());
    }
}
