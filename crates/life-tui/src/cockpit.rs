use crate::dial::Dial;
use crate::page::Page;
use crate::raster::Gallery;
use crate::screen::{RowId, Screen};
use jiff::civil::Date;
use jiff::{Timestamp, ToSpan};
use life_core::day_left::{self, DayLeft};
use life_core::goal::GoalNow;
use life_core::light_of_day::LightOfDay;
use life_core::one_thing::{self, Candidate};
use life_core::today::Entry;
use std::cell::Cell;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OnCockpit {
    Calendar,
    Goal(String),
    Choose(String),
    Focus,
    Done,
    Another,
    Try(&'static str),
    StepTo(String),
    Ask(&'static str),
}

#[derive(Default)]
pub struct CockpitPage {
    pub dials: Gallery<Dial>,
    pub closing_day: Option<Date>,
    pub closed_on: Option<Date>,
    pub set_aside: Option<(Date, String)>,
    pub shows_the_one_thing: Cell<bool>,
    pub light: Option<LightOfDay>,
    pub moment: Timestamp,
    pub is_light_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    Things(usize),
    Choosing,
    Closed,
}

impl Screen {
    pub fn is_on_cockpit(&self) -> bool {
        self.page == Page::Cockpit && !self.is_focused
    }

    pub fn is_over_already(&self, entry: &Entry) -> bool {
        self.is_on_cockpit() && day_left::is_event_over(entry, self.now.time())
    }

    pub fn day_left(&self) -> DayLeft {
        let today = &self.data.today;
        DayLeft::of(&today.entries, &today.from_last_night, self.now.time())
    }

    pub fn is_light_open(&self) -> bool {
        self.is_on_cockpit() && self.cockpit.is_light_open && self.cockpit.light.is_some()
    }

    pub fn main_thing(&self) -> Option<&Entry> {
        self.data.today.main_thing()
    }

    pub fn is_closing(&self) -> bool {
        self.cockpit.closing_day == Some(self.data.today.day)
    }

    pub fn stop_closing(&mut self) {
        if self.is_closing() && self.things_left().is_empty() {
            self.cockpit.closed_on = Some(self.data.today.day);
        }
        self.cockpit.closing_day = None;
    }

    pub fn is_day_closed(&self) -> bool {
        let was_closed = self.cockpit.closed_on == Some(self.data.today.day);
        let is_ready_for_tomorrow = self.day_left().is_evening() && self.is_tomorrow_chosen().is_some();
        !self.is_closing() && self.things_left().is_empty() && (was_closed || is_ready_for_tomorrow)
    }

    pub fn asks_for_the_one_on(&self) -> Option<Date> {
        (self.is_on_cockpit() && self.is_offering()).then(|| self.day_to_choose_for())
    }

    pub fn day_to_choose_for(&self) -> Date {
        let today = self.data.today.day;
        if self.is_closing() { today.saturating_add(1.day()) } else { today }
    }

    pub fn is_tomorrow_chosen(&self) -> Option<&Entry> {
        let tomorrow = self.data.today.day.saturating_add(1.day());
        self.data.tasks.open.iter().find(|task| task.top && task.day == Some(tomorrow))
    }

    pub fn candidates(&self) -> Vec<Candidate> {
        let set_aside = self.cockpit.set_aside.as_ref().filter(|(day, _)| *day == self.data.today.day);
        let set_aside = set_aside.map(|(_, task)| task.as_str());
        let mut found = one_thing::offered(&self.data, self.day_to_choose_for(), set_aside);
        if self.is_replacing() {
            found.retain(|one| Some(one.task.reference.as_str()) != set_aside);
        }
        found
    }

    pub fn is_replacing(&self) -> bool {
        let set_aside = self.cockpit.set_aside.as_ref().filter(|(day, _)| *day == self.data.today.day);
        let main = self.main_thing().map(|main| &main.reference);
        !self.is_closing() && set_aside.is_some_and(|(_, task)| Some(task) == main)
    }

    pub fn replaced(&self) -> Option<String> {
        let main = self.main_thing().filter(|main| self.is_replacing() && main.is_open_task())?;
        Some(main.reference.clone())
    }

    pub fn keep_the_main_one(&mut self) {
        if self.is_replacing() {
            self.cockpit.set_aside = None;
        }
    }

    pub fn is_day_open(&self) -> bool {
        let has_something = !self.data.tasks.open.is_empty() || !self.data.today.entries.is_empty();
        has_something && !self.is_closing() && !self.is_day_closed()
    }

    pub fn goal_without_a_step(&self) -> Option<&GoalNow> {
        let has_a_step = |goal: &GoalNow| {
            let is_a_step = |task: &Entry| task.goal.as_deref() == Some(goal.reference.as_str());
            self.data.tasks.open.iter().any(is_a_step) || !self.lists_of(&goal.reference).is_empty()
        };
        self.data.today.goals.iter().find(|goal| !has_a_step(goal) && self.reached(&goal.reference).is_none())
    }

    pub fn is_almost_new(&self) -> bool {
        let data = &self.data;
        data.entries.is_empty()
            && data.today.goals.is_empty()
            && data.today.habits.is_empty()
            && data.money.accounts.is_empty()
            && data.health.weight.is_none()
            && data.money.transactions.is_empty()
            && data.library.items.is_empty()
    }

    pub fn is_offering(&self) -> bool {
        match self.closing() {
            Some(closing) => closing == Closing::Choosing,
            None => (self.main_thing().is_none() || self.is_replacing()) && !self.is_day_closed(),
        }
    }

    pub fn things_left(&self) -> Vec<RowId> {
        let today = &self.data.today;
        let open = today.entries.iter().filter(|entry| entry.is_open_task());
        let open = open.map(|entry| RowId::Entry(entry.reference.clone()));
        let late = today.leftovers.iter().map(|entry| RowId::Leftover(entry.reference.clone()));
        open.chain(late).collect()
    }

    pub fn closing(&self) -> Option<Closing> {
        if !self.is_closing() {
            return None;
        }
        Some(match self.things_left().len() {
            0 if self.is_tomorrow_chosen().is_some() => Closing::Closed,
            0 => Closing::Choosing,
            count => Closing::Things(count),
        })
    }

    pub fn can_close_the_day(&self) -> bool {
        let is_all_done = self.things_left().is_empty();
        let has_done_something = self.data.today.tasks_done_and_total().1 > 0;
        let is_time = self.day_left().is_evening() || (is_all_done && has_done_something);
        is_time && !self.is_day_closed() && !self.is_closing() && !self.data.tasks.open.is_empty()
    }

    fn candidate_rows(&self) -> Vec<RowId> {
        let rows = self.candidates().into_iter().map(|one| RowId::Candidate(one.task.reference));
        rows.collect()
    }

    pub fn panes_in_cockpit(&self, others: Vec<Vec<RowId>>) -> Vec<Vec<RowId>> {
        match self.closing() {
            Some(Closing::Things(_)) => vec![self.things_left()],
            Some(Closing::Choosing) => vec![self.candidate_rows()],
            None if self.is_offering() => std::iter::once(self.candidate_rows()).chain(others).collect(),
            Some(Closing::Closed) | None => others,
        }
    }

    pub fn hints_while_closing(&self, closing: Closing) -> Vec<(&'static str, &'static str)> {
        match closing {
            Closing::Things(_) => vec![
                ("Space", "done"),
                (">", "tomorrow"),
                ("m", "other day"),
                match self.selected_entry() {
                    Some(entry) if entry.is_repeating() => ("n", "skip once"),
                    _ => ("dd", "drop"),
                },
                ("j k", "another one"),
                ("u", "undo"),
                ("Esc", "later"),
            ],
            Closing::Choosing if self.selected().is_some() => {
                vec![("!", "choose"), ("j k", "another one"), ("a", "add"), ("u", "undo"), ("Esc", "not now")]
            }
            Closing::Choosing => vec![("a", "add"), ("u", "undo"), ("Esc", "back")],
            Closing::Closed => vec![("?", "all keys"), ("a", "add"), ("u", "undo")],
        }
    }
}
