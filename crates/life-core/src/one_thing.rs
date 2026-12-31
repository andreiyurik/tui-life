use crate::action::move_this_one;
use crate::event::Change;
use crate::fields;
use crate::goal::GoalNow;
use crate::series::days_between;
use crate::snapshot::Snapshot;
use crate::today::{Entry, Priority};
use jiff::civil::Date;
use std::cmp::Reverse;
use std::collections::BTreeSet;

pub const MOST_OFFERED: usize = 3;
pub const ASKS_TODAY: &str = "What is the one thing today?";
pub const ASKS_NOW: &str = "What is the one thing now?";
pub const ASKS_TOMORROW: &str = "What is tomorrow's one thing?";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reason {
    Due,
    Late(i64),
    StepOfALateGoal,
    StepOfAStillGoal,
    Step,
    Waiting,
}

impl Reason {
    fn group(self) -> u8 {
        match self {
            Self::Due | Self::Late(_) => 0,
            Self::StepOfALateGoal | Self::StepOfAStillGoal => 1,
            Self::Step => 2,
            Self::Waiting => 3,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Candidate {
    pub task: Entry,
    pub reason: Reason,
}

impl Candidate {
    pub fn told(&self, data: &Snapshot, day: Date) -> String {
        let title = self.task.goal.as_deref().and_then(|goal| data.today.goal_title(goal));
        let goal = title.map(|title| format!("→ {title}"));
        let planned = self.task.day.filter(|planned| *planned > day);
        let planned = planned.map(|day| day.strftime("planned for %-d %b").to_string());
        let why = match self.reason {
            Reason::Due if day > data.today.day => Some("planned for tomorrow".to_owned()),
            Reason::Due => Some("planned for today".to_owned()),
            Reason::Late(days) => Some(late_told(days)),
            Reason::StepOfALateGoal => Some("goes slower".to_owned()),
            Reason::StepOfAStillGoal => {
                data.big_goals.of_task(&self.task).map(|goal| format!("a step to {}", goal.title))
            }
            Reason::Step => None,
            Reason::Waiting => Some("no day yet".to_owned()),
        };
        goal.into_iter().chain(planned).chain(why).collect::<Vec<_>>().join(", ")
    }
}

pub fn late_told(days: i64) -> String {
    if days == 1 { "from yesterday".to_owned() } else { format!("from {days} days ago") }
}

pub fn offered(data: &Snapshot, day: Date, set_aside: Option<&str>) -> Vec<Candidate> {
    candidates(&data.tasks.open, &data.today.goals, &data.big_goals.still_steps(), day, set_aside)
}

fn candidates(
    open: &[Entry],
    goals: &[GoalNow],
    still_steps: &[&str],
    day: Date,
    set_aside: Option<&str>,
) -> Vec<Candidate> {
    let goal_of = |task: &Entry| {
        let goal = task.goal.as_deref()?;
        goals.iter().find(|known| known.reference == goal)
    };
    let is_behind = |task: &Entry| goal_of(task).is_some_and(|goal| !goal.on_track());
    let reason_of = |task: &Entry| match task.final_day() {
        Some(last) if last < day => Reason::Late(days_between(last, day)),
        _ if task.is_on(day) => Reason::Due,
        _ if is_behind(task) => Reason::StepOfALateGoal,
        _ if still_steps.contains(&task.reference.as_str()) => Reason::StepOfAStillGoal,
        _ if goal_of(task).is_some() => Reason::Step,
        _ => Reason::Waiting,
    };
    let is_offered = |task: &&Entry| task.is_open_task() && !task.expected && task.stands_alone();
    let mut found: Vec<Candidate> = open
        .iter()
        .filter(is_offered)
        .map(|task| Candidate { task: task.clone(), reason: reason_of(task) })
        .filter(|one| one.reason != Reason::Waiting || one.task.day.is_none())
        .collect();
    found.sort_by_cached_key(|Candidate { task, reason }| {
        let planned = task.day.unwrap_or(day);
        (
            set_aside == Some(task.reference.as_str()),
            reason.group(),
            task.priority != Some(Priority::High),
            !is_behind(task),
            goal_of(task).is_none(),
            task.is_repeating(),
            Reverse(planned.min(day)),
            planned,
            task.order.clone(),
        )
    });
    let mut goals_named = BTreeSet::new();
    found.retain(|Candidate { task, reason }| {
        let is_one_of_many = matches!(reason, Reason::Step | Reason::StepOfALateGoal);
        !is_one_of_many || goals_named.insert(task.goal.clone())
    });
    found.truncate(MOST_OFFERED);
    found
}

pub fn choose(task: &Entry, day: Date, today: Date) -> Vec<Change> {
    if task.is_on(day) {
        return vec![Change::set("entry", &task.reference, fields! { "top": true })];
    }
    let mut changes = move_this_one(task, day, today);
    if let Some(Change::Set { fields, .. }) = changes.first_mut() {
        fields.extend(fields! { "top": true });
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Author;
    use crate::store::Store;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn stage(tasks: Vec<Change>) -> (tempfile::TempDir, Store) {
        let folder = tempfile::TempDir::new().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let goal = |name: &str, begin: Date| {
            Change::set(
                "goal",
                name,
                fields! { "title": name, "measure": name, "start": 0, "target": 100, "unit": "pages",
                "begin": begin, "due": date(2027, 1, 20), "state": "active" },
            )
        };
        let goals = vec![goal("behind", date(2026, 1, 1)), goal("new", TODAY)];
        store.commit(Author::Me, goals).unwrap();
        store.commit(Author::Me, tasks).unwrap();
        (folder, store)
    }

    fn task(text: &str, more: crate::Fields) -> Change {
        let mut fields = fields! { "type": "task", "text": text, "state": "open" };
        fields.extend(more);
        Change::set("entry", text, fields)
    }

    fn texts_offered(store: &Store, day: Date, set_aside: Option<&str>) -> Vec<(String, Reason)> {
        let found = offered(&Snapshot::of(store, TODAY, TODAY), day, set_aside);
        found.into_iter().map(|one| (one.task.text, one.reason)).collect()
    }

    #[test]
    fn what_is_due_or_late_comes_first_then_a_step_of_the_goal_that_is_behind() {
        let (_folder, store) = stage(vec![
            task("someday", fields! {}),
            task("far", fields! { "day": date(2027, 1, 9) }),
            task("a step", fields! { "goal": "new" }),
            task("another late step", fields! { "goal": "behind" }),
            task("late step", fields! { "goal": "behind", "priority": "high" }),
            task("late", fields! { "day": date(2026, 12, 24) }),
        ]);
        let shown = texts_offered(&store, TODAY, None);
        let wanted =
            [("late", Reason::Late(3)), ("late step", Reason::StepOfALateGoal), ("a step", Reason::Step)];
        assert_eq!(shown, wanted.map(|(text, reason)| (text.to_owned(), reason)));
    }

    #[test]
    fn at_most_three_are_offered_and_the_one_put_aside_comes_last() {
        let names = ["one", "two", "three", "four"];
        let (_folder, store) = stage(names.iter().map(|name| task(name, fields! { "day": TODAY })).collect());
        let shown = texts_offered(&store, TODAY, Some("one"));
        assert_eq!(shown.len(), MOST_OFFERED);
        assert!(shown.iter().all(|(text, reason)| text != "one" && *reason == Reason::Due));
    }

    #[test]
    fn an_old_task_never_stands_before_a_fresh_one() {
        let (_folder, store) = stage(vec![
            task("ancient", fields! { "day": date(2024, 1, 1) }),
            task("yesterday", fields! { "day": date(2026, 12, 26) }),
            task("today", fields! { "day": TODAY }),
        ]);
        let shown: Vec<String> =
            texts_offered(&store, TODAY, None).into_iter().map(|(text, _)| text).collect();
        assert_eq!(shown, ["today", "yesterday", "ancient"]);
    }

    #[test]
    fn choosing_a_task_of_several_days_never_moves_its_days() {
        let days = fields! { "day": date(2026, 12, 26), "last_day": date(2026, 12, 30) };
        let (_folder, mut store) = stage(vec![task("long", days)]);
        let chosen = Snapshot::of(&store, TODAY, TODAY).tasks.open.remove(0);
        store.commit(Author::Me, choose(&chosen, TODAY, TODAY)).unwrap();
        let after = Snapshot::of(&store, TODAY, TODAY).tasks.open.remove(0);
        assert_eq!((after.day, after.last_day, after.top), (chosen.day, chosen.last_day, true));
    }

    #[test]
    fn choosing_plans_the_task_for_the_day_and_gives_it_the_star() {
        let (_folder, mut store) = stage(vec![task("someday", fields! {})]);
        let day = date(2026, 12, 28);
        let chosen = Snapshot::of(&store, TODAY, TODAY).tasks.open.remove(0);
        store.commit(Author::Me, choose(&chosen, day, TODAY)).unwrap();
        let after = Snapshot::of(&store, TODAY, TODAY).tasks.open.remove(0);
        assert_eq!((after.day, after.top), (Some(day), true));
    }
}
