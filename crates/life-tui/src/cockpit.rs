use crate::dial::Dial;
use crate::page::Page;
use crate::raster::Gallery;
use crate::screen::{RowId, Screen};
use jiff::ToSpan;
use jiff::civil::{Date, Time};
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
}

#[derive(Default)]
pub struct CockpitPage {
    pub dials: Gallery<Dial>,
    pub is_closing: bool,
    pub set_aside: Option<String>,
    pub shows_the_one_thing: Cell<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Closing {
    Things(usize),
    Choosing,
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Planned {
    pub reference: String,
    pub from: i32,
    pub to: i32,
    pub is_over: bool,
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

fn is_drawn(entry: &Entry) -> bool {
    match entry.entry_type {
        EntryType::Event => entry.state != EntryState::Dropped,
        EntryType::Task => entry.minutes.is_some() && entry.state == EntryState::Open,
        EntryType::Note => false,
    }
}

impl DayLeft {
    pub fn of(entries: &[Entry], now: Time) -> Self {
        let now = minute_of(now);
        let counted_from = now.max(DAY_STARTS);
        let mut planned: Vec<Planned> = Vec::new();
        let mut taken: Vec<(i32, i32)> = Vec::new();
        for entry in entries.iter().filter(|entry| is_drawn(entry)) {
            let Some(from) = entry.starts_at().map(minute_of) else { continue };
            let length = entry.minutes.unwrap_or(0) as i32;
            let to = (from + length).min(DAY_ENDS);
            let is_over = to < now || (length > 0 && to == now) || entry.state == EntryState::Done;
            if !is_over {
                taken.push((from.max(counted_from), to));
            }
            let drawn_to = to.max(from + SHORTEST_DRAWN).min(DAY_ENDS);
            if drawn_to > DAY_STARTS {
                planned.push(Planned { reference: entry.reference.clone(), from, to: drawn_to, is_over });
            }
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

    pub fn in_large(&self, has_room: bool) -> String {
        let (hours, minutes) = (self.left / HOUR, self.left % HOUR);
        match hours {
            0 => format!("{minutes}m"),
            _ if has_room => format!("{hours}h {minutes:02}m"),
            _ if minutes == 0 => format!("{hours}h"),
            10.. => format!("{hours}h{minutes:02}"),
            _ => format!("{hours}h {minutes:02}"),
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

    pub fn next<'a>(&self, entries: &'a [Entry]) -> Option<(&'a Entry, String)> {
        let coming = self.planned.iter().filter(|one| !one.is_over);
        let mut events = coming.filter_map(|one| {
            let entry = entries.iter().find(|entry| entry.reference == one.reference)?;
            (entry.entry_type == EntryType::Event).then_some((one, entry))
        });
        let (one, entry) = events.next()?;
        let when = match entry.ends_at().filter(|_| one.from <= self.now) {
            Some(end) => format!("until {end}"),
            None if one.from <= self.now => "now".to_owned(),
            None => format!("in {}", short_length((one.from - self.now) as u32)),
        };
        Some((entry, when))
    }
}

pub fn reason_told(screen: &Screen, candidate: &Candidate) -> String {
    let title = candidate.task.goal.as_deref().and_then(|goal| screen.data.today.goal_title(goal));
    let goal = title.map(|title| format!("→ {title}"));
    let why = match candidate.reason {
        Reason::Due if screen.cockpit.is_closing => Some("planned for tomorrow".to_owned()),
        Reason::Due => Some("planned for today".to_owned()),
        Reason::Late(1) => Some("from yesterday".to_owned()),
        Reason::Late(days) => Some(format!("from {days} days ago")),
        Reason::StepOfALateGoal => Some("behind its pace".to_owned()),
        Reason::Step => None,
        Reason::Waiting => Some("no day yet".to_owned()),
    };
    goal.into_iter().chain(why).collect::<Vec<_>>().join(", ")
}

impl Screen {
    pub fn is_on_cockpit(&self) -> bool {
        self.page == Page::Cockpit && !self.is_focused
    }

    pub fn is_over_already(&self, entry: &Entry) -> bool {
        let end = entry.starts_at().map(|start| minute_of(start) + entry.minutes.unwrap_or(0) as i32);
        let is_event = entry.entry_type == EntryType::Event;
        self.is_on_cockpit() && is_event && end.is_some_and(|end| end <= minute_of(self.now.time()))
    }

    pub fn day_left(&self) -> DayLeft {
        DayLeft::of(&self.data.today.entries, self.now.time())
    }

    pub fn main_thing(&self) -> Option<&Entry> {
        let mut tops = self.data.today.entries.iter().filter(|entry| entry.top);
        let is_task = |entry: &&Entry| entry.entry_type == EntryType::Task;
        tops.clone().find(|entry| entry.is_open_task()).or_else(|| tops.find(is_task))
    }

    fn day_to_choose_for(&self) -> Date {
        let today = self.data.today.day;
        if self.cockpit.is_closing { today.saturating_add(1.day()) } else { today }
    }

    pub fn is_tomorrow_chosen(&self) -> Option<&Entry> {
        let tomorrow = self.data.today.day.saturating_add(1.day());
        self.data.tasks.open.iter().find(|task| task.top && task.day == Some(tomorrow))
    }

    pub fn candidates(&self) -> Vec<Candidate> {
        let (open, goals) = (&self.data.tasks.open, &self.data.today.goals);
        one_thing::candidates(open, goals, self.day_to_choose_for(), self.cockpit.set_aside.as_deref())
    }

    pub fn is_offering(&self) -> bool {
        match self.closing() {
            Some(closing) => closing == Closing::Choosing,
            None => self.main_thing().is_none(),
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
        if !self.cockpit.is_closing {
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
        let is_closed = is_all_done && self.is_tomorrow_chosen().is_some();
        is_time && !is_closed && !self.cockpit.is_closing && !self.data.tasks.open.is_empty()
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
                ("dd", "drop"),
                ("j k", "another one"),
                ("u", "undo"),
                ("Esc", "later"),
            ],
            Closing::Choosing if self.selected().is_some() => {
                vec![("!", "choose"), ("j k", "another one"), ("a", "add"), ("u", "undo"), ("Esc", "not now")]
            }
            Closing::Choosing => vec![("a", "add"), ("u", "undo"), ("Esc", "back")],
            Closing::Closed => vec![("Esc", "back"), ("u", "undo")],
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

    #[test]
    fn what_is_left_and_free_is_counted_without_counting_an_hour_twice() {
        let entries = [event("past", "10:00", 60), event("dinner", "18:00", 120), event("call", "19:00", 90)];
        let day = DayLeft::of(&entries, time(14, 20, 0, 0));
        assert_eq!((day.left, day.free), (580, 430));
        assert_eq!((day.in_large(true), day.in_large(false)), ("9h 40m".to_owned(), "9h 40".to_owned()));
        assert_eq!(day.how_free(), "7h10m of it free");
        assert_eq!(day.next(&entries).unwrap().1, "in 3h40m");
        assert_eq!(day.planned.iter().map(|one| one.is_over).collect::<Vec<_>>(), [true, false, false]);
    }

    #[test]
    fn an_event_that_goes_on_is_told_with_its_end() {
        let entries = [event("dinner", "18:00", 120)];
        let day = DayLeft::of(&entries, time(19, 0, 0, 0));
        assert_eq!((day.next(&entries).unwrap().1.as_str(), day.free), ("until 20:00", 240));
    }

    #[test]
    fn the_night_and_the_late_evening_are_told_calmly() {
        let at = |hour, minute| DayLeft::of(&[], time(hour, minute, 0, 0));
        let night = at(3, 15);
        assert_eq!((night.left, night.in_large(true).as_str()), (18 * 60, "18h 00m"));
        assert_eq!(night.in_large(false), "18h");
        assert_eq!((night.what_is_left(), share_of_day(night.now)), ("ahead, from 6 in the morning", 0.0));
        let late = at(23, 10);
        assert_eq!((late.in_large(true).as_str(), late.how_free().as_str()), ("50m", "the rest can wait"));
        assert_eq!(at(6, 0).how_free(), "all of it free");
    }
}
