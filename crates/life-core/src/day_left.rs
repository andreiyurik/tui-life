use crate::hours::minute_of;
use crate::text::short_length;
use crate::today::{Entry, EntryState, EntryType};
use jiff::civil::Time;

pub const DAY_STARTS: i32 = 6 * 60;
pub const DAY_ENDS: i32 = 24 * 60;
const EVENING: i32 = 18 * 60;
const LATE: i32 = 22 * 60;
const SHORTEST_DRAWN: i32 = 20;
const HOUR: i32 = 60;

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
    pub at: i32,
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

fn is_ended((from, to): (i32, i32), now: i32) -> bool {
    to < now || (from < to && to == now)
}

pub fn is_event_over(entry: &Entry, now: Time) -> bool {
    let start = entry.starts_at().map(|start| minute_of(start) as i32);
    let span = start.map(|start| (start, start + entry.minutes.unwrap_or(0) as i32));
    entry.entry_type == EntryType::Event && span.is_some_and(|span| is_ended(span, minute_of(now) as i32))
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
        let now = minute_of(now) as i32;
        let counted_from = now.max(DAY_STARTS);
        let mut planned: Vec<Planned> = Vec::new();
        let mut taken: Vec<(i32, i32)> = Vec::new();
        let today = entries.iter().map(|entry| (entry, 0));
        let all = last_night.iter().map(|entry| (entry, DAY_ENDS)).chain(today);
        for (entry, earlier) in all.filter(|(entry, _)| is_drawn(entry)) {
            let Some(from) = entry.starts_at().map(|start| minute_of(start) as i32 - earlier) else {
                continue;
            };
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
            at: one.from.rem_euclid(DAY_ENDS),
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
