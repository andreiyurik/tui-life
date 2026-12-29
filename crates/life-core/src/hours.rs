use crate::calendar::{Calendar, Plan};
use jiff::civil::{Date, Time};
use serde::Serialize;

pub const DAY_LONG: u32 = 24 * 60;
pub const MORNING: u32 = 7 * 60;
pub const EVENING: u32 = 21 * 60;
pub const STEP: u32 = 15;
pub const UNKNOWN_LENGTH: u32 = 30;
pub const LEAST_FREE: u32 = 15;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Stretch {
    pub from: u32,
    pub to: u32,
}

impl Stretch {
    pub fn new(from: u32, to: u32) -> Self {
        Self { from, to }
    }

    pub fn minutes(self) -> u32 {
        self.to.saturating_sub(self.from)
    }

    pub fn meets(self, other: Self) -> bool {
        self.from < other.to && other.from < self.to
    }

    pub fn within(self, other: Self) -> Option<Self> {
        let shared = Self { from: self.from.max(other.from), to: self.to.min(other.to) };
        (shared.from < shared.to).then_some(shared)
    }

    pub fn told(self) -> String {
        format!("{}–{}", clock(self.from), clock(self.to))
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct FreeTime {
    pub from: String,
    pub until: String,
    pub minutes: u32,
}

pub fn minute_of(time: Time) -> u32 {
    (i32::from(time.hour()) * 60 + i32::from(time.minute())) as u32
}

pub fn minute_in(text: &str) -> Option<u32> {
    text.parse::<Time>().ok().map(minute_of)
}

pub fn clock(minute: u32) -> String {
    let minute = minute.min(DAY_LONG);
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

pub fn clock_time(minute: u32) -> String {
    clock(minute % DAY_LONG)
}

pub fn snapped(minute: i64, step: u32) -> u32 {
    let step = i64::from(step.max(1));
    let nearest = (minute.max(0) + step / 2) / step * step;
    nearest.min(i64::from(DAY_LONG)) as u32
}

pub fn moved_by(day: Date, minute: u32, by: i64) -> Option<(Date, u32)> {
    let total = i64::from(minute) + by;
    let days = total.div_euclid(i64::from(DAY_LONG));
    let day = day.checked_add(jiff::Span::new().try_days(days).ok()?).ok()?;
    Some((day, total.rem_euclid(i64::from(DAY_LONG)) as u32))
}

impl Plan {
    pub fn starts(&self) -> Option<u32> {
        minute_in(self.time.as_deref().filter(|_| self.last_day.is_none())?)
    }

    pub fn stretch(&self) -> Option<Stretch> {
        let from = self.starts()?;
        Some(Stretch::new(from, from + self.minutes.unwrap_or(UNKNOWN_LENGTH)))
    }
}

pub fn blocks_on(calendar: &Calendar, day: Date) -> Vec<(&Plan, Stretch)> {
    let whole = Stretch::new(0, DAY_LONG);
    let own = calendar.on(day).iter().filter_map(|plan| Some((plan, plan.stretch()?.within(whole)?)));
    let before = day.yesterday().map_or(&[][..], |before| calendar.on(before));
    let running = before.iter().filter_map(|plan| {
        let stretch = plan.stretch().filter(|stretch| plan.minutes.is_some() && stretch.to > DAY_LONG)?;
        Some((plan, Stretch::new(0, stretch.to - DAY_LONG)))
    });
    let mut found: Vec<(&Plan, Stretch)> = running.chain(own).collect();
    found.sort_by_key(|(_, stretch)| (stretch.from, std::cmp::Reverse(stretch.to)));
    found
}

pub fn free_between(taken: impl IntoIterator<Item = Stretch>, within: Stretch, least: u32) -> Vec<Stretch> {
    let mut taken: Vec<Stretch> = taken.into_iter().filter_map(|taken| taken.within(within)).collect();
    taken.sort();
    let mut free = Vec::new();
    let mut from = within.from;
    for stretch in taken {
        free.push(Stretch::new(from, stretch.from.max(from)));
        from = from.max(stretch.to);
    }
    free.push(Stretch::new(from, within.to.max(from)));
    free.retain(|stretch| stretch.minutes() >= least);
    free
}

fn daily_hours(plan: &Plan) -> Option<Stretch> {
    plan.last_day?;
    let from = minute_in(plan.time.as_deref()?)?;
    Some(Stretch::new(from, from + plan.minutes.unwrap_or(UNKNOWN_LENGTH)))
}

pub fn hours_on(calendar: &Calendar, day: Date) -> Vec<(&Plan, Stretch)> {
    let of_several_days = calendar.on(day).iter().filter_map(|plan| Some((plan, daily_hours(plan)?)));
    let mut hours: Vec<(&Plan, Stretch)> = blocks_on(calendar, day);
    hours.extend(of_several_days);
    hours.retain(|(plan, _)| !plan.done);
    hours.sort_by_key(|(_, stretch)| (stretch.from, std::cmp::Reverse(stretch.to)));
    hours
}

pub fn free_on(calendar: &Calendar, day: Date) -> Vec<FreeTime> {
    let taken = hours_on(calendar, day).into_iter().map(|(_, stretch)| stretch);
    let free = free_between(taken, Stretch::new(MORNING, EVENING), LEAST_FREE);
    free.into_iter()
        .map(|stretch| FreeTime {
            from: clock(stretch.from),
            until: clock(stretch.to),
            minutes: stretch.minutes(),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Author, Change, Snapshot, Store, fields};
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn calendar(entries: &[(&str, &str, Option<u32>, &str)]) -> Calendar {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        let entry = |(text, time, minutes, state): &(&str, &str, Option<u32>, &str)| {
            let mut fields = fields! {
                "type": "task", "text": text, "day": TODAY, "time": time, "state": state,
            };
            if let Some(minutes) = minutes {
                fields.extend(fields! { "minutes": minutes });
            }
            Change::create("entry", fields)
        };
        store.commit(Author::Me, entries.iter().map(entry).collect()).unwrap();
        Snapshot::of(&store, TODAY, TODAY).calendar
    }

    #[test]
    fn free_times_are_what_is_left_between_things_that_overlap_or_touch() {
        let taken = [(540, 600), (570, 660), (660, 700), (200, 430), (1250, 1500), (705, 710)];
        let free = free_between(
            taken.map(|(from, to)| Stretch::new(from, to)),
            Stretch::new(MORNING, EVENING),
            LEAST_FREE,
        );
        assert_eq!(free, [Stretch::new(430, 540), Stretch::new(710, 1250)]);
        let whole = free_between([], Stretch::new(MORNING, EVENING), LEAST_FREE);
        assert_eq!(whole, [Stretch::new(MORNING, EVENING)]);
        let full = free_between([Stretch::new(0, DAY_LONG)], Stretch::new(MORNING, EVENING), LEAST_FREE);
        assert_eq!(full, []);
    }

    #[test]
    fn a_block_that_runs_past_midnight_ends_on_the_next_day() {
        let calendar = calendar(&[("Fly", "23:45", Some(60), "open"), ("Pack", "23:50", None, "open")]);
        let shown = |day: Date| -> Vec<(String, Stretch)> {
            let blocks = blocks_on(&calendar, day).into_iter();
            blocks.map(|(plan, stretch)| (plan.text.clone(), stretch)).collect()
        };
        assert_eq!(
            shown(TODAY),
            [
                ("Fly".to_owned(), Stretch::new(1425, DAY_LONG)),
                ("Pack".to_owned(), Stretch::new(1430, DAY_LONG))
            ]
        );
        assert_eq!(shown(date(2026, 12, 28)), [("Fly".to_owned(), Stretch::new(0, 45))]);
    }

    #[test]
    fn free_time_counts_a_thing_without_a_length_as_half_an_hour_and_skips_finished_ones() {
        let calendar = calendar(&[
            ("Call", "09:00", None, "open"),
            ("Write", "10:00", Some(90), "open"),
            ("Read", "12:00", Some(90), "done"),
        ]);
        let free: Vec<(String, String, u32)> =
            free_on(&calendar, TODAY).into_iter().map(|free| (free.from, free.until, free.minutes)).collect();
        assert_eq!(
            free,
            [
                ("07:00".into(), "09:00".into(), 120),
                ("09:30".into(), "10:00".into(), 30),
                ("11:30".into(), "21:00".into(), 570),
            ]
        );
    }

    #[test]
    fn minutes_snap_to_quarters_and_cross_midnight() {
        assert_eq!(
            [0, 7, 8, 22, 23, 1435, 2000, -5].map(|minute| snapped(minute, STEP)),
            [0, 0, 15, 15, 30, 1440, 1440, 0]
        );
        assert_eq!(moved_by(TODAY, 1425, 15), Some((date(2026, 12, 28), 0)));
        assert_eq!(moved_by(TODAY, 0, -15), Some((date(2026, 12, 26), 1425)));
        assert_eq!(moved_by(TODAY, 600, 45), Some((TODAY, 645)));
        assert_eq!((clock(DAY_LONG), clock_time(DAY_LONG)), ("24:00".to_owned(), "00:00".to_owned()));
    }
}
