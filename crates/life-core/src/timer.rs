use crate::error::{Error, Result};
use crate::location::{locked, replace_file};
use crate::occurrence::occurrence_ref;
use crate::schema::MOST_MINUTES;
use crate::today::Entry;
use jiff::civil::DateTime;
use jiff::{SignedDuration, Timestamp, Zoned};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::SystemTime;

const FILE: &str = "focus.json";
pub const LEAST_MINUTES: u32 = 2;
pub const STEP_MINUTES: i64 = 5;
const LONGEST_ROUND: SignedDuration = SignedDuration::from_mins(4 * 60);
const SHORTEST_ROUND: SignedDuration = SignedDuration::from_mins(STEP_MINUTES);
const OUT_OF_SIGHT: SignedDuration = SignedDuration::from_secs(150);
const TIME_BETWEEN_SIGNS_OF_LIFE: SignedDuration = SignedDuration::from_secs(60);
const CLOCK_TOLERANCE: SignedDuration = SignedDuration::from_secs(2);
const LONG_PAUSE: SignedDuration = SignedDuration::from_mins(30);
const ROUNDS_REMEMBERED: SignedDuration = SignedDuration::from_hours(2);

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Subject {
    Entry(String),
    Habit(String),
}

impl Subject {
    pub fn of(entry: &Entry) -> Self {
        let day = entry.day.filter(|_| entry.is_repeating());
        Self::Entry(day.map_or_else(|| entry.reference.clone(), |day| occurrence_ref(&entry.reference, day)))
    }

    pub fn kind_and_reference(&self) -> (&'static str, &str) {
        match self {
            Self::Entry(reference) => ("entry", reference),
            Self::Habit(reference) => ("habit", reference),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rhythm {
    pub round: u32,
    pub short_break: u32,
    pub long_break: u32,
    pub rounds: u32,
    pub goes_on: bool,
}

impl Default for Rhythm {
    fn default() -> Self {
        Self { round: 25, short_break: 5, long_break: 15, rounds: 4, goes_on: false }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    Round,
    Stopwatch,
    Break,
    LongBreak,
}

impl Phase {
    pub fn is_work(self) -> bool {
        matches!(self, Self::Round | Self::Stopwatch)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub phase: Phase,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned: Option<SignedDuration>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub subject: Option<Subject>,
    counted: SignedDuration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    since: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    paused: Option<Timestamp>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    part_began: Option<Timestamp>,
    part_from: SignedDuration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    part_before: Option<String>,
    #[serde(default)]
    is_counted: bool,
    #[serde(default)]
    is_told: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unsure_since: Option<Timestamp>,
    seen: Timestamp,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Piece {
    pub reference: String,
    pub began: DateTime,
    pub minutes: u32,
    pub subject: Option<Subject>,
    pub is_round: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Saved {
    Piece(Piece),
    WholeRound(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum News {
    RoundIsOver,
    BreakIsOver,
    EndedOutOfSight,
    TooShort,
    Unsure,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    pub saved: Vec<Saved>,
    pub news: Vec<News>,
}

impl Outcome {
    pub fn piece(&self) -> Option<&Piece> {
        self.saved.iter().rev().find_map(|saved| match saved {
            Saved::Piece(piece) => Some(piece),
            Saved::WholeRound(_) => None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kept {
    UntilOutOfSight,
    Everything,
    Minutes(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    Start(Option<Subject>),
    Pause,
    GoOn(Option<Subject>),
    Stop,
    Break,
    NextRound(Option<Subject>),
    Longer(i64),
    Switch(Option<Subject>),
    Finished(Subject),
    Keep(Kept),
}

fn whole_minutes(time: SignedDuration) -> i64 {
    (time.as_secs() + 30).div_euclid(60)
}

fn minutes(count: u32) -> SignedDuration {
    SignedDuration::from_mins(i64::from(count))
}

impl Run {
    fn new(phase: Phase, planned: Option<SignedDuration>, subject: Option<Subject>, at: Timestamp) -> Self {
        Self {
            phase,
            planned,
            subject,
            counted: SignedDuration::ZERO,
            since: Some(at),
            paused: None,
            part_began: Some(at),
            part_from: SignedDuration::ZERO,
            part_before: None,
            is_counted: false,
            is_told: false,
            unsure_since: None,
            seen: at,
        }
    }

    pub fn is_paused(&self) -> bool {
        self.since.is_none()
    }

    pub fn waits_for_a_subject(&self) -> bool {
        self.phase == Phase::Round && self.is_paused() && self.part_began.is_none() && self.subject.is_none()
    }

    pub fn passed(&self, now: Timestamp) -> SignedDuration {
        let running = self.since.map_or(SignedDuration::ZERO, |since| now.duration_since(since));
        self.counted + running.max(SignedDuration::ZERO)
    }

    pub fn left(&self, now: Timestamp) -> Option<SignedDuration> {
        self.planned.map(|planned| planned - self.passed(now))
    }

    pub fn is_over(&self, now: Timestamp) -> bool {
        self.left(now).is_some_and(|left| left <= SignedDuration::ZERO)
    }

    pub fn share_passed(&self, now: Timestamp) -> Option<f64> {
        let planned = self.planned?.as_secs_f64();
        Some(if planned > 0.0 { (self.passed(now).as_secs_f64() / planned).clamp(0.0, 1.0) } else { 1.0 })
    }

    pub fn minutes_on_subject(&self, now: Timestamp) -> u32 {
        let spent = whole_minutes(self.passed(now)) - whole_minutes(self.part_from);
        if self.phase.is_work() { u32::try_from(spent).unwrap_or_default() } else { 0 }
    }

    pub fn ends_at(&self, now: Timestamp) -> Option<Timestamp> {
        self.since?;
        now.checked_add(self.left(now)?).ok()
    }

    pub fn untold_minutes(&self, now: Timestamp) -> Option<(u32, u32)> {
        let from = self.unsure_since?;
        let all = self.passed(now) + now.duration_since(from).max(SignedDuration::ZERO) - self.part_from;
        let count = |time: SignedDuration| u32::try_from(whole_minutes(time)).unwrap_or_default();
        Some((count(self.passed(now) - self.part_from), count(all)))
    }

    fn pause(&mut self, at: Timestamp) {
        self.counted = self.passed(at);
        self.since = None;
        self.paused = Some(at);
    }

    fn shift(&mut self, by: SignedDuration) {
        let moments = [&mut self.since, &mut self.paused, &mut self.part_began, &mut self.unsure_since];
        for moment in moments.into_iter().flatten() {
            *moment = moment.saturating_add(by).unwrap_or(*moment);
        }
        self.seen = self.seen.saturating_add(by).unwrap_or(self.seen);
    }

    fn close_part(&mut self, now: &Zoned, device: &str, outcome: &mut Outcome) {
        let at = now.timestamp();
        let passed = self.passed(at);
        let is_round = self.phase == Phase::Round && self.is_over(at) && !self.is_counted;
        let began = self.part_began.take();
        let spent = passed - self.part_from;
        let whole = whole_minutes(passed) - whole_minutes(self.part_from);
        self.part_from = passed;
        if !self.phase.is_work() {
            return;
        }
        if let Some(began) = began.filter(|_| spent >= minutes(LEAST_MINUTES)) {
            let began = began.to_zoned(now.time_zone().clone()).datetime();
            let reference = format!("{}-{device}", began.strftime("%Y-%m-%d-%H%M%S"));
            self.part_before = Some(reference.clone());
            self.is_counted |= is_round;
            outcome.saved.push(Saved::Piece(Piece {
                reference,
                began,
                minutes: u32::try_from(whole).unwrap_or_default().clamp(LEAST_MINUTES, MOST_MINUTES),
                subject: self.subject.clone(),
                is_round,
            }));
            return;
        }
        if is_round && let Some(before) = self.part_before.take() {
            self.is_counted = true;
            outcome.saved.push(Saved::WholeRound(before));
        }
        if spent > SignedDuration::ZERO {
            outcome.news.push(News::TooShort);
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Timer {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub running: Option<Run>,
    #[serde(default)]
    rounds: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_round: Option<Timestamp>,
    #[serde(default)]
    pub is_stopwatch: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    next_minutes: Option<u32>,
}

impl Timer {
    pub fn rounds_done(&self, now: Timestamp) -> u32 {
        let is_recent = |last: Timestamp| now.duration_since(last) < ROUNDS_REMEMBERED;
        let is_going_on = self.running.is_some() || self.last_round.is_some_and(is_recent);
        if is_going_on { self.rounds } else { 0 }
    }

    pub fn next_round(&self, rhythm: &Rhythm) -> u32 {
        self.next_minutes.unwrap_or(rhythm.round)
    }

    pub fn next_break(&self, rhythm: &Rhythm, now: Timestamp) -> (Phase, u32) {
        let is_round_over =
            self.running.as_ref().is_some_and(|run| run.phase == Phase::Round && run.is_over(now));
        let rounds = self.rounds_done(now) + u32::from(is_round_over);
        if rounds > 0 && rounds.is_multiple_of(rhythm.rounds.max(1)) {
            (Phase::LongBreak, rhythm.long_break)
        } else {
            (Phase::Break, rhythm.short_break)
        }
    }

    fn begin_round(&mut self, subject: Option<Subject>, at: Timestamp, rhythm: &Rhythm) {
        let rounds = self.rounds_done(at);
        self.rounds = if rounds >= rhythm.rounds { 0 } else { rounds };
        let planned = minutes(self.next_minutes.take().unwrap_or(rhythm.round));
        self.running = Some(if self.is_stopwatch {
            Run::new(Phase::Stopwatch, None, subject, at)
        } else {
            Run::new(Phase::Round, Some(planned), subject, at)
        });
    }

    fn begin_break(&mut self, subject: Option<Subject>, at: Timestamp, rhythm: &Rhythm) {
        let (phase, length) = self.next_break(rhythm, at);
        self.running = Some(Run::new(phase, Some(minutes(length)), subject, at));
    }

    fn close(&mut self, now: &Zoned, device: &str, outcome: &mut Outcome) -> Option<Subject> {
        let at = now.timestamp();
        let mut run = self.running.take()?;
        if run.phase == Phase::LongBreak {
            self.rounds = 0;
        }
        if run.phase == Phase::Round && run.is_over(at) {
            self.count_round(at);
        }
        run.close_part(now, device, outcome);
        run.subject
    }

    fn count_round(&mut self, at: Timestamp) {
        self.rounds += 1;
        self.last_round = Some(at);
    }

    pub fn look(&mut self, now: &Zoned, rhythm: &Rhythm, device: &str) -> Outcome {
        let at = now.timestamp();
        let mut outcome = Outcome::default();
        let Some(run) = &mut self.running else { return outcome };
        let gap = at.duration_since(run.seen);
        if gap < -CLOCK_TOLERANCE {
            run.shift(gap);
            self.last_round = self.last_round.map(|last| last.saturating_add(gap).unwrap_or(last));
        }
        let Some(run) = &mut self.running else { return outcome };
        let was_out_of_sight = gap > OUT_OF_SIGHT;
        let last_seen = run.seen;
        run.seen = at.max(last_seen);
        if gap < -CLOCK_TOLERANCE {
            run.seen = at;
        }
        if run.is_paused() {
            return outcome;
        }
        if was_out_of_sight && run.phase == Phase::Stopwatch {
            run.pause(last_seen);
            run.unsure_since = Some(last_seen);
            outcome.news.push(News::Unsure);
            return outcome;
        }
        if !run.is_over(at) {
            return outcome;
        }
        let ended = run.ends_at(at).unwrap_or(at);
        if was_out_of_sight {
            let end = ended.max(last_seen);
            if run.phase.is_work() {
                outcome.news.push(News::EndedOutOfSight);
            }
            self.close(&end.to_zoned(now.time_zone().clone()), device, &mut outcome);
            return outcome;
        }
        if run.is_told {
            return outcome;
        }
        run.is_told = true;
        let is_work = run.phase.is_work();
        outcome.news.push(if is_work { News::RoundIsOver } else { News::BreakIsOver });
        if rhythm.goes_on {
            let end = ended.to_zoned(now.time_zone().clone());
            let subject = self.close(&end, device, &mut outcome);
            if is_work {
                self.begin_break(subject, ended, rhythm);
            } else {
                self.begin_round(subject, ended, rhythm);
            }
            if let Some(run) = &mut self.running {
                run.seen = at;
            }
        }
        outcome
    }

    pub fn needs_a_sign_of_life(&self, now: Timestamp) -> bool {
        self.running
            .as_ref()
            .is_some_and(|run| !run.is_paused() && now.duration_since(run.seen) >= TIME_BETWEEN_SIGNS_OF_LIFE)
    }

    pub fn was_seen_at(&mut self, moment: Timestamp) {
        if let Some(run) = &mut self.running {
            run.seen = run.seen.max(moment);
        }
    }

    pub fn with_time_left_out(&self, from: Timestamp, now: Timestamp) -> Self {
        let mut timer = self.clone();
        if let Some(run) = &mut timer.running {
            if run.since.is_some() {
                run.counted = run.passed(from);
                run.since = Some(now);
            }
            run.seen = now;
        }
        timer
    }

    pub fn is_the_same_but_seen(&self, other: &Self) -> bool {
        let mut mine = self.clone();
        if let (Some(mine), Some(other)) = (&mut mine.running, &other.running) {
            mine.seen = other.seen;
        }
        mine == *other
    }

    pub fn step(&mut self, step: Step, now: &Zoned, rhythm: &Rhythm, device: &str) -> Outcome {
        let at = now.timestamp();
        let mut outcome = Outcome::default();
        match step {
            Step::Start(subject) if self.running.is_none() => self.begin_round(subject, at, rhythm),
            Step::Start(_) => {}
            Step::Stop => {
                self.close(now, device, &mut outcome);
                self.next_minutes = None;
            }
            Step::Break => {
                let subject = self.close(now, device, &mut outcome);
                self.begin_break(subject, at, rhythm);
            }
            Step::NextRound(subject) => {
                self.close(now, device, &mut outcome);
                self.begin_round(subject, at, rhythm);
            }
            Step::Finished(subject) => {
                let Some(run) = self.running.as_mut().filter(|run| run.subject.as_ref() == Some(&subject))
                else {
                    return outcome;
                };
                if run.phase == Phase::Round && !run.is_over(at) {
                    run.close_part(now, device, &mut outcome);
                    run.pause(at);
                    run.subject = None;
                } else if run.phase.is_work() {
                    self.close(now, device, &mut outcome);
                } else {
                    run.subject = None;
                }
            }
            Step::Longer(by) => self.change_length(by, at, rhythm),
            Step::Pause | Step::GoOn(_) | Step::Switch(_) | Step::Keep(_) => {
                if let Some(run) = &mut self.running {
                    run.step(step, now, device, &mut outcome);
                }
            }
        }
        if let Some(run) = &mut self.running {
            run.seen = at;
        }
        outcome
    }

    fn change_length(&mut self, by: i64, at: Timestamp, rhythm: &Rhythm) {
        let changed = |planned: SignedDuration| {
            let least = SHORTEST_ROUND.min(planned);
            (planned + SignedDuration::from_mins(by)).clamp(least, LONGEST_ROUND.max(planned))
        };
        match &mut self.running {
            Some(run) => {
                run.planned = run.planned.map(changed);
                run.is_told = run.is_told && run.is_over(at);
            }
            None => {
                let next = changed(minutes(self.next_round(rhythm))).as_mins();
                self.next_minutes = u32::try_from(next).ok().filter(|next| *next != rhythm.round);
            }
        }
    }
}

impl Run {
    fn step(&mut self, step: Step, now: &Zoned, device: &str, outcome: &mut Outcome) {
        let at = now.timestamp();
        match step {
            Step::Pause if !self.is_paused() => self.pause(at),
            Step::GoOn(subject) if self.is_paused() && self.unsure_since.is_none() => {
                let was_long = self.paused.is_some_and(|paused| at.duration_since(paused) >= LONG_PAUSE);
                let spent = self.counted - self.part_from;
                if was_long && self.phase.is_work() && spent >= minutes(LEAST_MINUTES) {
                    self.close_part(now, device, outcome);
                }
                if self.part_began.is_none() {
                    self.part_began = Some(at);
                    self.subject = self.subject.take().or(subject);
                }
                self.since = Some(at);
                self.paused = None;
            }
            Step::Switch(subject) if subject != self.subject => {
                let spent = self.passed(at) - self.part_from;
                if self.phase.is_work() && spent >= minutes(LEAST_MINUTES) {
                    self.close_part(now, device, outcome);
                    self.part_began = self.since.map(|_| at);
                }
                self.subject = subject;
            }
            Step::Keep(kept) => {
                let Some(from) = self.unsure_since.take() else { return };
                match kept {
                    Kept::UntilOutOfSight => {}
                    Kept::Everything => {
                        self.since = Some(from);
                        self.paused = None;
                    }
                    Kept::Minutes(count) => {
                        let most = self.counted + at.duration_since(from).max(SignedDuration::ZERO);
                        self.counted = (self.part_from + minutes(count)).min(most);
                    }
                }
            }
            _ => {}
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Keeper {
    folder: PathBuf,
}

impl Keeper {
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into() }
    }

    fn path(&self) -> PathBuf {
        self.folder.join(FILE)
    }

    pub fn version(&self) -> Option<(SystemTime, u64)> {
        let metadata = fs::metadata(self.path()).ok()?;
        Some((metadata.modified().ok()?, metadata.len()))
    }

    pub fn read(&self) -> Timer {
        let text = fs::read_to_string(self.path()).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    pub fn change<T>(
        &self,
        change: impl FnOnce(&mut Timer) -> std::result::Result<T, String>,
    ) -> std::result::Result<(T, Timer), String> {
        let told = |error: Error| error.to_string();
        fs::create_dir_all(&self.folder).map_err(Error::io(&self.folder)).map_err(told)?;
        let _lock = locked(&self.folder.join(".focus.lock")).map_err(told)?;
        let before = self.read();
        let mut timer = before.clone();
        let result = change(&mut timer)?;
        if timer != before {
            self.write(&timer).map_err(told)?;
        }
        Ok((result, timer))
    }

    fn write(&self, timer: &Timer) -> Result<()> {
        replace_file(&self.folder, FILE, &serde_json::to_string_pretty(timer).map_err(Error::Encode)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::ToSpan;
    use jiff::civil::date;
    use jiff::tz::TimeZone;

    const RHYTHM: Rhythm = Rhythm { round: 25, short_break: 5, long_break: 15, rounds: 4, goes_on: false };
    const BY_ITSELF: Rhythm = Rhythm { goes_on: true, ..RHYTHM };

    struct Desk {
        timer: Timer,
        now: Zoned,
        rhythm: Rhythm,
    }

    impl Desk {
        fn at(hour: i8, minute: i8) -> Self {
            let now = date(2026, 12, 27).at(hour, minute, 0, 0).to_zoned(TimeZone::UTC).unwrap();
            Self { timer: Timer::default(), now, rhythm: RHYTHM }
        }

        fn started() -> Self {
            let mut desk = Self::at(9, 0);
            desk.step(Step::Start(task("report")));
            desk
        }

        fn step(&mut self, step: Step) -> Outcome {
            self.timer.step(step, &self.now, &self.rhythm, "desktop")
        }

        fn look(&mut self) -> Outcome {
            self.timer.look(&self.now, &self.rhythm, "desktop")
        }

        fn wait(&mut self, minutes: i64, seconds: i64) -> Outcome {
            let mut all = Outcome::default();
            for _ in 0..minutes * 60 + seconds {
                self.now = self.now.saturating_add(1.second());
                let outcome = self.look();
                all.saved.extend(outcome.saved);
                all.news.extend(outcome.news);
            }
            all
        }

        fn leave(&mut self, minutes: i64) -> Outcome {
            self.now = self.now.saturating_add(minutes.minutes());
            self.look()
        }

        fn left(&self) -> i64 {
            self.timer.running.as_ref().unwrap().left(self.now.timestamp()).unwrap().as_secs()
        }

        fn passed(&self) -> i64 {
            self.timer.running.as_ref().unwrap().passed(self.now.timestamp()).as_secs()
        }

        fn phase(&self) -> Option<Phase> {
            self.timer.running.as_ref().map(|run| run.phase)
        }

        fn rounds(&self) -> u32 {
            self.timer.rounds_done(self.now.timestamp())
        }
    }

    fn task(reference: &str) -> Option<Subject> {
        Some(Subject::Entry(reference.to_owned()))
    }

    fn told(outcome: &Outcome) -> Vec<String> {
        let one = |saved: &Saved| match saved {
            Saved::Piece(piece) => {
                let subject =
                    piece.subject.as_ref().map_or("nothing", |subject| subject.kind_and_reference().1);
                let round = if piece.is_round { " round" } else { "" };
                format!("{} {} min on {subject}{round}", piece.began.strftime("%d %H:%M"), piece.minutes)
            }
            Saved::WholeRound(reference) => format!("round of {reference}"),
        };
        outcome.saved.iter().map(one).collect()
    }

    #[test]
    fn a_round_is_told_once_and_counts_on_until_the_break_is_taken() {
        let mut desk = Desk::started();
        assert_eq!(desk.wait(24, 59), Outcome::default());
        assert_eq!(desk.left(), 1);
        assert_eq!(desk.wait(0, 1).news, [News::RoundIsOver]);
        assert_eq!(desk.wait(3, 0), Outcome::default());
        assert_eq!((desk.left(), desk.rounds()), (-180, 0));
        let outcome = desk.step(Step::Break);
        assert_eq!(told(&outcome), ["27 09:00 28 min on report round"]);
        assert_eq!((desk.phase(), desk.left(), desk.rounds()), (Some(Phase::Break), 300, 1));
        assert_eq!(desk.wait(5, 0).news, [News::BreakIsOver]);
        assert_eq!(told(&desk.step(Step::NextRound(task("report")))), [""; 0]);
        assert_eq!((desk.phase(), desk.left()), (Some(Phase::Round), 1500));
    }

    #[test]
    fn a_longer_break_comes_after_four_rounds_and_then_the_marks_start_again() {
        let mut desk = Desk::started();
        for round in 1..=4 {
            desk.wait(25, 0);
            desk.step(Step::Break);
            let expected = if round == 4 { Phase::LongBreak } else { Phase::Break };
            assert_eq!((desk.phase(), desk.rounds()), (Some(expected), round));
            desk.wait(1, 0);
            desk.step(Step::NextRound(None));
        }
        assert_eq!((desk.phase(), desk.rounds()), (Some(Phase::Round), 0));
        desk.step(Step::Stop);
        let mut desk = Desk::started();
        desk.wait(25, 0);
        desk.step(Step::Stop);
        assert_eq!(desk.rounds(), 1);
        desk.now = desk.now.saturating_add(3.hours());
        assert_eq!(desk.rounds(), 0, "a set of rounds is forgotten after a long time away");
    }

    #[test]
    fn a_pause_does_not_count_and_a_long_one_begins_a_new_piece() {
        let mut desk = Desk::started();
        desk.wait(10, 0);
        desk.step(Step::Pause);
        desk.wait(20, 0);
        assert_eq!(desk.left(), 15 * 60);
        assert_eq!(desk.step(Step::GoOn(None)), Outcome::default());
        desk.wait(5, 0);
        desk.step(Step::Pause);
        assert_eq!(desk.leave(600), Outcome::default());
        assert_eq!(told(&desk.step(Step::GoOn(None))), ["27 09:00 15 min on report"]);
        assert_eq!(desk.left(), 10 * 60);
        desk.wait(10, 0);
        assert_eq!(told(&desk.step(Step::Stop)), ["27 19:35 10 min on report round"]);
    }

    #[test]
    fn another_task_in_the_middle_splits_the_time_and_no_minute_is_lost_or_doubled() {
        let mut desk = Desk::started();
        desk.wait(10, 30);
        assert_eq!(told(&desk.step(Step::Switch(task("letter")))), ["27 09:00 11 min on report"]);
        desk.wait(14, 30);
        assert_eq!(told(&desk.step(Step::Break)), ["27 09:10 14 min on letter round"]);
        assert_eq!(desk.rounds(), 1);

        let mut desk = Desk::started();
        desk.wait(1, 0);
        assert_eq!(desk.step(Step::Switch(task("letter"))), Outcome::default());
        desk.wait(24, 0);
        assert_eq!(told(&desk.step(Step::Stop)), ["27 09:00 25 min on letter round"]);
    }

    #[test]
    fn a_round_that_ends_just_after_a_change_of_task_is_still_one_round() {
        let mut desk = Desk::started();
        desk.wait(24, 0);
        desk.step(Step::Switch(task("letter")));
        desk.wait(1, 0);
        let outcome = desk.step(Step::Stop);
        assert_eq!(told(&outcome), ["round of 2026-12-27-090000-desktop"]);
        assert_eq!((outcome.news, desk.rounds()), (vec![News::TooShort], 1));

        let mut desk = Desk::started();
        desk.wait(26, 0);
        assert_eq!(told(&desk.step(Step::Switch(task("letter")))), ["27 09:00 26 min on report round"]);
        desk.wait(5, 0);
        assert_eq!(told(&desk.step(Step::Stop)), ["27 09:26 5 min on letter"]);
        assert_eq!(desk.rounds(), 1);
    }

    #[test]
    fn finishing_the_task_saves_its_time_and_the_rest_of_the_round_waits_for_the_next_one() {
        let mut desk = Desk::started();
        desk.wait(10, 0);
        assert_eq!(told(&desk.step(Step::Finished(Subject::Entry("other".to_owned())))), [""; 0]);
        let report = Subject::Entry("report".to_owned());
        assert_eq!(told(&desk.step(Step::Finished(report.clone()))), ["27 09:00 10 min on report"]);
        assert!(desk.timer.running.as_ref().unwrap().waits_for_a_subject());
        desk.leave(60);
        assert_eq!(desk.step(Step::GoOn(task("letter"))), Outcome::default());
        desk.wait(15, 0);
        assert_eq!(told(&desk.step(Step::Break)), ["27 10:10 15 min on letter round"]);

        let mut desk = Desk::started();
        desk.wait(27, 0);
        assert_eq!(told(&desk.step(Step::Finished(report.clone()))), ["27 09:00 27 min on report round"]);
        assert_eq!((desk.phase(), desk.rounds()), (None, 1));

        let mut desk = Desk::started();
        desk.wait(1, 0);
        assert_eq!(desk.step(Step::Finished(report)).news, [News::TooShort]);
        assert_eq!(desk.left(), 24 * 60);
    }

    #[test]
    fn less_than_two_minutes_is_not_saved() {
        let mut desk = Desk::started();
        desk.wait(1, 59);
        assert_eq!(desk.step(Step::Stop), Outcome { saved: Vec::new(), news: vec![News::TooShort] });
        let mut desk = Desk::started();
        desk.wait(2, 0);
        assert_eq!(told(&desk.step(Step::Stop)), ["27 09:00 2 min on report"]);
        assert_eq!(desk.step(Step::Stop), Outcome::default());
    }

    #[test]
    fn a_round_that_ends_while_life_is_closed_counts_as_planned() {
        let mut desk = Desk::started();
        desk.wait(5, 0);
        let outcome = desk.leave(600);
        assert_eq!(told(&outcome), ["27 09:00 25 min on report round"]);
        assert_eq!((outcome.news, desk.phase()), (vec![News::EndedOutOfSight], None));
        assert_eq!(desk.rounds(), 0, "that was hours ago");

        let mut desk = Desk::started();
        desk.wait(28, 0);
        assert_eq!(told(&desk.leave(600)), ["27 09:00 28 min on report round"]);

        let mut desk = Desk::started();
        desk.wait(5, 0);
        assert_eq!(desk.leave(10), Outcome::default());
        assert_eq!(desk.left(), 10 * 60, "a round goes on while Life is closed");

        let mut desk = Desk::started();
        desk.rhythm = BY_ITSELF;
        desk.wait(5, 0);
        assert_eq!((desk.leave(600).saved.len(), desk.phase()), (1, None), "nothing goes on by itself");
    }

    #[test]
    fn a_break_that_ends_while_life_is_closed_is_over() {
        let mut desk = Desk::started();
        desk.wait(25, 0);
        desk.step(Step::Break);
        assert_eq!((desk.leave(60), desk.phase()), (Outcome::default(), None));
        assert_eq!(desk.rounds(), 1);
    }

    #[test]
    fn a_stopwatch_asks_how_much_to_keep_after_the_computer_slept() {
        let slept = || {
            let mut desk = Desk::at(9, 0);
            desk.timer.is_stopwatch = true;
            desk.step(Step::Start(task("report")));
            desk.wait(40, 0);
            assert_eq!(desk.leave(200).news, [News::Unsure]);
            assert_eq!(desk.leave(10), Outcome::default(), "asked once");
            let run = desk.timer.running.clone().unwrap();
            assert_eq!(run.untold_minutes(desk.now.timestamp()), Some((40, 250)));
            desk
        };
        let mut desk = slept();
        desk.step(Step::Keep(Kept::UntilOutOfSight));
        assert_eq!(told(&desk.step(Step::Stop)), ["27 09:00 40 min on report"]);
        let mut desk = slept();
        desk.step(Step::Keep(Kept::Everything));
        assert_eq!(desk.look(), Outcome::default());
        desk.wait(5, 0);
        assert_eq!(told(&desk.step(Step::Stop)), ["27 09:00 255 min on report"]);
        let mut desk = slept();
        desk.step(Step::Keep(Kept::Minutes(90)));
        assert_eq!(told(&desk.step(Step::Stop)), ["27 09:00 90 min on report"]);
        let mut desk = slept();
        desk.step(Step::Keep(Kept::Minutes(1000)));
        assert_eq!(told(&desk.step(Step::Stop)), ["27 09:00 250 min on report"]);
    }

    #[test]
    fn a_clock_that_is_set_back_or_a_change_of_the_time_zone_does_not_move_the_timer() {
        let mut desk = Desk::started();
        desk.wait(10, 0);
        desk.now = desk.now.saturating_sub(1.hour());
        assert_eq!(desk.look(), Outcome::default());
        assert_eq!(desk.left(), 15 * 60);
        desk.wait(5, 0);
        assert_eq!(desk.left(), 10 * 60);
        desk.now = desk.now.with_time_zone(TimeZone::fixed(jiff::tz::offset(3)));
        desk.look();
        assert_eq!(desk.left(), 10 * 60);
        assert_eq!(told(&desk.step(Step::Stop)), ["27 11:00 15 min on report"]);
    }

    #[test]
    fn the_shown_time_comes_from_moments_and_not_from_the_number_of_looks() {
        let mut desk = Desk::started();
        for _ in 0..500 {
            desk.look();
        }
        assert_eq!(desk.passed(), 0);
        desk.now = desk.now.saturating_add(7.minutes());
        assert_eq!(desk.passed(), 7 * 60);
    }

    #[test]
    fn a_round_over_midnight_belongs_to_the_day_it_began() {
        let mut desk = Desk::at(23, 50);
        desk.step(Step::Start(None));
        desk.wait(25, 0);
        assert_eq!(told(&desk.step(Step::Stop)), ["27 23:50 25 min on nothing round"]);
    }

    #[test]
    fn a_round_is_made_longer_and_shorter_by_five_minutes() {
        let mut desk = Desk::started();
        desk.wait(25, 0);
        desk.step(Step::Longer(STEP_MINUTES));
        assert_eq!(desk.left(), 5 * 60);
        assert_eq!(desk.wait(5, 0).news, [News::RoundIsOver], "told again at the new end");
        let mut desk = Desk::started();
        for _ in 0..9 {
            desk.step(Step::Longer(-STEP_MINUTES));
        }
        assert_eq!(desk.left(), 5 * 60);
        let mut desk = Desk::at(9, 0);
        desk.step(Step::Longer(STEP_MINUTES));
        assert_eq!(desk.timer.next_round(&RHYTHM), 30);
        desk.step(Step::Start(None));
        assert_eq!((desk.left(), desk.timer.next_round(&RHYTHM)), (30 * 60, 25), "only the next one");
    }

    #[test]
    fn rounds_and_breaks_follow_each_other_when_that_is_wanted_and_do_not_drift() {
        let mut desk = Desk::started();
        desk.rhythm = BY_ITSELF;
        let outcome = desk.wait(25 + 5 + 25, 0);
        assert_eq!(outcome.news, [News::RoundIsOver, News::BreakIsOver, News::RoundIsOver]);
        assert_eq!(told(&outcome), ["27 09:00 25 min on report round", "27 09:30 25 min on report round"]);
        assert_eq!((desk.phase(), desk.left(), desk.rounds()), (Some(Phase::Break), 300, 2));
    }

    #[test]
    fn what_runs_survives_a_restart_and_two_windows_do_not_save_a_round_twice() {
        let folder = tempfile::tempdir().unwrap();
        let mut desk = Desk::at(9, 0);
        let keepers = [Keeper::in_folder(folder.path()), Keeper::in_folder(folder.path())];
        let act = |keeper: &Keeper, step: Step, now: &Zoned| {
            keeper.change(|timer| Ok(timer.step(step, now, &RHYTHM, "desktop"))).unwrap().0
        };
        act(&keepers[0], Step::Start(task("report")), &desk.now);
        desk.now = desk.now.saturating_add(20.minutes());
        assert_eq!(keepers[1].read().running.unwrap().left(desk.now.timestamp()).unwrap().as_mins(), 5);
        assert!(keepers[0].version().is_some());
        let outcomes = keepers.each_ref().map(|keeper| act(keeper, Step::Stop, &desk.now));
        assert_eq!(outcomes.map(|outcome| outcome.saved.len()), [1, 0]);
        let failed = keepers[0].change(|timer| {
            timer.step(Step::Start(None), &desk.now, &RHYTHM, "desktop");
            Err::<(), _>("could not be saved".to_owned())
        });
        assert!(failed.is_err() && keepers[1].read().running.is_none());
    }
}
