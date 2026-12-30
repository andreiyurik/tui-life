use crate::dial::Dial;
use crate::page::Page;
use crate::raster::Gallery;
use crate::screen::{RowId, Screen};
use jiff::civil::{Date, Time};
use jiff::{Timestamp, ToSpan};
use life_core::goal::GoalNow;
use life_core::light_of_day::LightOfDay;
use life_core::one_thing::{self, Candidate, Reason};
use life_core::text::short_length;
use life_core::today::{Entry, EntryState, EntryType};
use std::cell::Cell;

pub const DAY_STARTS: i32 = 6 * 60;
pub const DAY_ENDS: i32 = 24 * 60;
const EVENING: i32 = 18 * 60;
const LATE: i32 = 22 * 60;
const SHORTEST_DRAWN: i32 = 20;
const HOUR: i32 = 60;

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

#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub reference: Option<String>,
    pub title: String,
    pub is_event: bool,
    pub from: i32,
    pub to: i32,
    pub drawn_to: i32,
    pub is_over: bool,
}

impl Planned {
    pub fn is_on_the_dial(&self) -> bool {
        self.drawn_to > DAY_STARTS
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Told {
    pub reference: Option<String>,
    pub title: String,
    pub when: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct DayLeft {
    pub now: i32,
    pub left: i32,
    pub free: i32,
    pub planned: Vec<Planned>,
}

pub fn share_of_day(minute: i32) -> f32 {
    ((minute - DAY_STARTS) as f32 / (DAY_ENDS - DAY_STARTS) as f32).clamp(0.0, 1.0)
}

fn minute_of(time: Time) -> i32 {
    i32::from(time.hour()) * HOUR + i32::from(time.minute())
}

fn is_ended((from, to): (i32, i32), now: i32) -> bool {
    to < now || (from < to && to == now)
}

fn is_drawn(entry: &Entry) -> bool {
    match entry.entry_type {
        EntryType::Event => entry.state != EntryState::Dropped,
        EntryType::Task => entry.minutes.is_some() && entry.state == EntryState::Open,
        EntryType::Note => false,
    }
}

impl DayLeft {
    pub fn of(entries: &[Entry], last_night: &[Entry], now: Time) -> Self {
        let now = minute_of(now);
        let counted_from = now.max(DAY_STARTS);
        let mut planned: Vec<Planned> = Vec::new();
        let mut taken: Vec<(i32, i32)> = Vec::new();
        let today = entries.iter().map(|entry| (entry, 0));
        let all = last_night.iter().map(|entry| (entry, DAY_ENDS)).chain(today);
        for (entry, earlier) in all.filter(|(entry, _)| is_drawn(entry)) {
            let Some(from) = entry.starts_at().map(|start| minute_of(start) - earlier) else { continue };
            let to = from + entry.minutes.unwrap_or(0) as i32;
            let is_over = is_ended((from, to), now) || entry.state == EntryState::Done;
            if !is_over {
                taken.push((from.max(counted_from), to.clamp(counted_from, DAY_ENDS)));
            }
            let drawn_to = to.max(from + SHORTEST_DRAWN).min(DAY_ENDS);
            planned.push(Planned {
                reference: (earlier == 0).then(|| entry.reference.clone()),
                title: entry.text.clone(),
                is_event: entry.entry_type == EntryType::Event,
                from,
                to,
                drawn_to,
                is_over,
            });
        }
        planned.sort_by_key(|one| (one.from, one.to));
        taken.sort_unstable();
        let mut reached = counted_from;
        let mut busy = 0;
        for (from, to) in taken {
            busy += (to - from.max(reached)).max(0);
            reached = reached.max(to);
        }
        let left = DAY_ENDS - counted_from;
        Self { now, left, free: left - busy, planned }
    }

    pub fn is_before(&self) -> bool {
        self.now < DAY_STARTS
    }

    pub fn is_evening(&self) -> bool {
        self.now >= EVENING
    }

    pub fn in_large(&self) -> String {
        match (self.left / HOUR, self.left % HOUR) {
            (0, minutes) => format!("{minutes}m"),
            (hours, minutes) => format!("{hours}h {minutes:02}m"),
        }
    }

    pub fn hours_and_minutes(&self) -> (String, String) {
        match (self.left / HOUR, self.left % HOUR) {
            (0, minutes) => (format!("{minutes}m"), String::new()),
            (hours, 0) => (format!("{hours}h"), String::new()),
            (hours, minutes) => (format!("{hours}h"), format!("{minutes:02}m")),
        }
    }

    pub fn what_is_left(&self) -> &'static str {
        if self.is_before() { "ahead, from 6 in the morning" } else { "left of today" }
    }

    pub fn how_free(&self) -> String {
        match self.free {
            _ if self.now >= LATE => "the rest can wait".to_owned(),
            free if free == self.left => "all of it free".to_owned(),
            0 => "all of it planned".to_owned(),
            free => format!("{} of it free", short_length(free as u32)),
        }
    }

    pub fn next(&self) -> Vec<Vec<Told>> {
        let told = |one: &Planned| Told {
            reference: one.reference.clone(),
            title: one.title.clone(),
            when: match one.from {
                from if from > self.now => format!("in {}", short_length((from - self.now) as u32)),
                _ if one.to > one.from => {
                    format!("until {:02}:{:02}", one.to % DAY_ENDS / HOUR, one.to % HOUR)
                }
                _ => "now".to_owned(),
            },
        };
        let events = || self.planned.iter().filter(|one| one.is_event && !one.is_over);
        let running = events().find(|one| one.from <= self.now);
        let coming = events().find(|one| one.from > self.now);
        match (running, coming) {
            (Some(running), Some(coming)) => {
                let alone = if coming.from < running.to { coming } else { running };
                vec![vec![told(running), told(coming)], vec![told(alone)]]
            }
            (running, coming) => running.or(coming).map(|one| vec![told(one)]).into_iter().collect(),
        }
    }
}

pub fn reason_told(screen: &Screen, candidate: &Candidate) -> String {
    let title = candidate.task.goal.as_deref().and_then(|goal| screen.data.today.goal_title(goal));
    let goal = title.map(|title| format!("→ {title}"));
    let day = candidate.task.day.filter(|day| *day > screen.day_to_choose_for());
    let planned = day.map(|day| day.strftime("planned for %-d %b").to_string());
    let why = match candidate.reason {
        Reason::Due if screen.is_closing() => Some("planned for tomorrow".to_owned()),
        Reason::Due => Some("planned for today".to_owned()),
        Reason::Late(1) => Some("from yesterday".to_owned()),
        Reason::Late(days) => Some(format!("from {days} days ago")),
        Reason::StepOfALateGoal => Some("goes slower".to_owned()),
        Reason::StepOfAStillGoal => {
            screen.data.big_goals.of_task(&candidate.task).map(|goal| format!("a step to {}", goal.title))
        }
        Reason::Step => None,
        Reason::Waiting => Some("no day yet".to_owned()),
    };
    goal.into_iter().chain(planned).chain(why).collect::<Vec<_>>().join(", ")
}

impl Screen {
    pub fn is_on_cockpit(&self) -> bool {
        self.page == Page::Cockpit && !self.is_focused
    }

    pub fn is_over_already(&self, entry: &Entry) -> bool {
        let start = entry.starts_at().map(minute_of);
        let span = start.map(|start| (start, start + entry.minutes.unwrap_or(0) as i32));
        let is_event = entry.entry_type == EntryType::Event;
        self.is_on_cockpit()
            && is_event
            && span.is_some_and(|span| is_ended(span, minute_of(self.now.time())))
    }

    pub fn day_left(&self) -> DayLeft {
        let today = &self.data.today;
        DayLeft::of(&today.entries, &today.from_last_night, self.now.time())
    }

    pub fn is_light_open(&self) -> bool {
        self.is_on_cockpit() && self.cockpit.is_light_open && self.cockpit.light.is_some()
    }

    pub fn main_thing(&self) -> Option<&Entry> {
        let mut tops = self.data.today.entries.iter().filter(|entry| entry.top);
        let is_task = |entry: &&Entry| entry.entry_type == EntryType::Task;
        tops.clone().find(|entry| entry.is_open_task()).or_else(|| tops.find(is_task))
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
        let (open, goals) = (&self.data.tasks.open, &self.data.today.goals);
        let set_aside = self.cockpit.set_aside.as_ref().filter(|(day, _)| *day == self.data.today.day);
        let set_aside = set_aside.map(|(_, task)| task.as_str());
        let mut found = one_thing::candidates(
            open,
            goals,
            &self.data.big_goals.still_steps(),
            self.day_to_choose_for(),
            set_aside,
        );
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

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::time;

    fn event(name: &str, at: &str, minutes: u32) -> Entry {
        let text = format!(
            r#"{{"ref":"{name}","type":"event","text":"{name}","state":"open","time":"{at}","minutes":{minutes}}}"#
        );
        serde_json::from_str(&text).unwrap()
    }

    fn at(entries: &[Entry], last_night: &[Entry], hour: i8, minute: i8) -> DayLeft {
        DayLeft::of(entries, last_night, time(hour, minute, 0, 0))
    }

    fn told(day: &DayLeft) -> Vec<String> {
        let line = |events: Vec<Told>| {
            let parts = events.into_iter().map(|one| format!("{} {}", one.title, one.when));
            parts.collect::<Vec<_>>().join(", ")
        };
        day.next().into_iter().map(line).collect()
    }

    #[test]
    fn what_is_left_and_free_is_counted_without_counting_an_hour_twice() {
        let entries = [event("past", "10:00", 60), event("dinner", "18:00", 120), event("call", "19:00", 90)];
        let day = at(&entries, &[], 14, 20);
        assert_eq!((day.left, day.free), (580, 430));
        assert_eq!(day.in_large(), "9h 40m");
        assert_eq!(day.hours_and_minutes(), ("9h".to_owned(), "40m".to_owned()));
        assert_eq!(day.how_free(), "7h10m of it free");
        assert_eq!(told(&day), ["dinner in 3h40m"]);
        assert_eq!(day.planned.iter().map(|one| one.is_over).collect::<Vec<_>>(), [true, false, false]);
    }

    #[test]
    fn an_event_that_goes_on_is_told_with_its_end_and_never_hides_the_next_one() {
        let dinner = [event("dinner", "18:00", 120)];
        let day = at(&dinner, &[], 19, 0);
        assert_eq!((told(&day), day.free), (vec!["dinner until 20:00".to_owned()], 240));
        let long = [event("conference", "09:00", 720), event("dinner", "20:00", 60)];
        assert_eq!(
            told(&at(&long, &[], 18, 52)),
            ["conference until 21:00, dinner in 1h08m", "dinner in 1h08m"]
        );
        let apart = [event("lunch", "12:00", 60), event("dinner", "20:00", 60)];
        assert_eq!(told(&at(&apart, &[], 12, 30))[1], "lunch until 13:00");
        assert_eq!(told(&at(&[event("bell", "12:00", 0)], &[], 12, 0)), ["bell now"]);
    }

    #[test]
    fn the_night_knows_what_comes_before_six_and_what_went_on_since_yesterday() {
        let early = [event("flight", "05:00", 30), event("dentist", "11:00", 30)];
        let day = at(&early, &[], 2, 48);
        assert_eq!(told(&day), ["flight in 2h12m"]);
        assert_eq!((day.left, day.free), (18 * 60, 18 * 60 - 30));
        assert_eq!(day.planned.iter().filter(|one| one.is_on_the_dial()).count(), 1);
        let party = [event("party", "22:00", 360)];
        assert_eq!(told(&at(&[], &party, 2, 48)), ["party until 04:00"]);
        assert_eq!(at(&party, &[], 23, 0).free, 0);
        assert_eq!(told(&at(&party, &[], 23, 0)), ["party until 04:00"]);
        assert!(told(&at(&[], &party, 4, 0)).is_empty());
    }

    #[test]
    fn the_night_and_the_late_evening_are_told_calmly() {
        let night = at(&[], &[], 3, 15);
        assert_eq!((night.left, night.in_large().as_str()), (18 * 60, "18h 00m"));
        assert_eq!(night.hours_and_minutes(), ("18h".to_owned(), String::new()));
        assert_eq!((night.what_is_left(), share_of_day(night.now)), ("ahead, from 6 in the morning", 0.0));
        let late = at(&[], &[], 23, 10);
        assert_eq!((late.in_large().as_str(), late.how_free().as_str()), ("50m", "the rest can wait"));
        assert_eq!(at(&[], &[], 6, 0).how_free(), "all of it free");
    }
}
