use crate::list::nested;
use crate::screen::{DayRow, RowId, Screen, counted};
use jiff::civil::Date;
use jiff::tz::Offset;
use jiff::{SignedDuration, Timestamp, Zoned};
use life_core::focus::{self, Period, Progress, Session, Statistics};
use life_core::text::{length_text, short_length};
use life_core::timer::{Phase, Rhythm, Run, Subject, Timer};
use life_core::today::{Entry, EntryState, EntryType};
use std::time::Duration;

const SECOND: Duration = Duration::from_secs(1);
const AFTER_THE_SECOND: Duration = Duration::from_millis(2);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusView {
    Timer,
    Everything,
    FocusTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sorting {
    Lists,
    Tags,
    Priorities,
}

impl Sorting {
    pub const ALL: [Self; 3] = [Self::Lists, Self::Tags, Self::Priorities];

    pub fn title(self) -> &'static str {
        match self {
            Self::Lists => "By list",
            Self::Tags => "By tag",
            Self::Priorities => "By priority",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Split {
    Tasks,
    Lists,
    Tags,
}

impl Split {
    pub const ALL: [Self; 3] = [Self::Tasks, Self::Lists, Self::Tags];

    pub fn title(self) -> &'static str {
        match self {
            Self::Tasks => "By task",
            Self::Lists => "By list",
            Self::Tags => "By tag",
        }
    }

    pub fn next(self) -> Self {
        Self::ALL[(self as usize + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RhythmPart {
    Round,
    Break,
    LongBreak,
    Rounds,
    GoesOn,
}

impl RhythmPart {
    pub const ALL: [Self; 5] = [Self::Round, Self::Break, Self::LongBreak, Self::Rounds, Self::GoesOn];

    pub fn title(self) -> &'static str {
        match self {
            Self::Round => "A round",
            Self::Break => "A break",
            Self::LongBreak => "The long break",
            Self::Rounds => "Rounds before the long break",
            Self::GoesOn => "The next one starts by itself",
        }
    }

    pub fn setting(self) -> &'static str {
        match self {
            Self::Round => focus::ROUND,
            Self::Break => focus::BREAK,
            Self::LongBreak => focus::LONG_BREAK,
            Self::Rounds => focus::ROUNDS,
            Self::GoesOn => focus::NEXT,
        }
    }

    pub fn usual_values(self) -> &'static [u32] {
        match self {
            Self::Round => &[15, 20, 25, 30, 45, 50, 60, 90],
            Self::Break => &[3, 5, 10, 15],
            Self::LongBreak => &[10, 15, 20, 30, 45],
            Self::Rounds => &[2, 3, 4, 5, 6],
            Self::GoesOn => &[],
        }
    }

    pub fn name_of_value(self, value: u32) -> String {
        if self == Self::Rounds { value.to_string() } else { length_text(value) }
    }

    pub fn saved_value(self, value: u32) -> String {
        if self == Self::Rounds { value.to_string() } else { short_length(value) }
    }

    pub fn told(self, rhythm: &Rhythm) -> String {
        match self {
            Self::Round => length_text(rhythm.round),
            Self::Break => length_text(rhythm.short_break),
            Self::LongBreak => length_text(rhythm.long_break),
            Self::Rounds => rhythm.rounds.to_string(),
            Self::GoesOn => if rhythm.goes_on { "yes" } else { "no" }.to_owned(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Rest,
    Work,
    Paused,
    RoundOver,
    Waiting,
    Unsure,
    Break,
    BreakPaused,
    BreakOver,
}

impl Stage {
    pub fn is_break(self) -> bool {
        matches!(self, Self::Break | Self::BreakPaused | Self::BreakOver)
    }

    pub fn is_over(self) -> bool {
        matches!(self, Self::RoundOver | Self::BreakOver)
    }

    pub fn holds_its_task(self) -> bool {
        matches!(self, Self::Work | Self::Paused | Self::RoundOver | Self::Unsure)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FocusPage {
    pub view: FocusView,
    pub timer: Timer,
    pub at: Timestamp,
    pub offset: Offset,
    pub task_title: Option<String>,
    pub guest: Option<Entry>,
    pub chosen: Option<RowId>,
    pub is_without_a_task: bool,
    pub is_offered: bool,
    pub record: Option<RowId>,
    pub period: Period,
    pub day: Date,
    pub split: Split,
    pub sorting: Sorting,
    pub is_from_timer: bool,
}

impl FocusPage {
    pub fn new(day: Date) -> Self {
        Self {
            view: FocusView::Timer,
            timer: Timer::default(),
            at: Timestamp::UNIX_EPOCH,
            offset: Offset::UTC,
            task_title: None,
            guest: None,
            chosen: None,
            is_without_a_task: false,
            is_offered: false,
            record: None,
            period: Period::Week,
            day,
            split: Split::Tasks,
            sorting: Sorting::Lists,
            is_from_timer: false,
        }
    }

    pub fn look_at_the_clock(&mut self, now: &Zoned) {
        self.at = now.timestamp();
        self.offset = now.offset();
    }

    pub fn run(&self) -> Option<&Run> {
        self.timer.running.as_ref()
    }

    pub fn subject(&self) -> Option<&Subject> {
        self.run()?.subject.as_ref()
    }

    pub fn stage(&self) -> Stage {
        let Some(run) = self.run() else { return Stage::Rest };
        let is_over = run.is_over(self.at);
        match (run.phase.is_work(), run.is_paused()) {
            _ if run.unsure_since.is_some() => Stage::Unsure,
            _ if run.waits_for_a_subject() && !is_over => Stage::Waiting,
            (true, _) if is_over => Stage::RoundOver,
            (true, true) => Stage::Paused,
            (true, false) => Stage::Work,
            (false, _) if is_over => Stage::BreakOver,
            (false, true) => Stage::BreakPaused,
            (false, false) => Stage::Break,
        }
    }

    pub fn is_stopwatch(&self) -> bool {
        self.run().map_or(self.timer.is_stopwatch, |run| run.phase == Phase::Stopwatch)
    }

    pub fn time_text(&self, rhythm: &Rhythm) -> String {
        let Some(run) = self.run() else {
            let minutes = if self.timer.is_stopwatch { 0 } else { self.timer.next_round(rhythm) };
            return clock_text(i64::from(minutes) * 60);
        };
        match run.left(self.at) {
            None => clock_text(run.passed(self.at).as_secs()),
            Some(left) if left > SignedDuration::ZERO => clock_text(whole_seconds_up(left)),
            Some(left) => format!("+{}", clock_text(-left.as_secs())),
        }
    }

    pub fn sign(&self, rhythm: &Rhythm) -> Option<String> {
        let mark = match self.stage() {
            Stage::Rest => return None,
            Stage::Work | Stage::RoundOver => "●",
            Stage::Break | Stage::BreakOver => "○",
            Stage::Paused | Stage::Waiting | Stage::BreakPaused => "‖",
            Stage::Unsure => return Some("● how long?".to_owned()),
        };
        Some(format!("{mark} {}", self.time_text(rhythm)))
    }

    pub fn until_the_next_second(&self, now: Timestamp) -> Option<Duration> {
        let run = self.run().filter(|run| !run.is_paused())?;
        let part = Duration::from_nanos(u64::try_from(run.passed(now).subsec_nanos()).unwrap_or_default());
        Some(SECOND.saturating_sub(part) + AFTER_THE_SECOND)
    }
}

fn whole_seconds_up(time: SignedDuration) -> i64 {
    time.as_secs() + i64::from(time.subsec_nanos() > 0)
}

fn clock_text(seconds: i64) -> String {
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{seconds:02}")
    } else {
        format!("{minutes:02}:{seconds:02}")
    }
}

pub fn progress_lines(progress: Progress, rhythm: &Rhythm) -> Vec<String> {
    if progress.is_empty() {
        return Vec::new();
    }
    let to_go = match progress.rounds_to_go(rhythm) {
        Some(rounds @ 1..) => Some(format!("{} to go", counted(rounds as usize, "round"))),
        _ => None,
    };
    let in_all = progress.in_all.map(|all| format!("{} on all its days", length_text(all)));
    [Some(progress.told()), to_go, in_all].into_iter().flatten().collect()
}

pub fn progress_told(progress: Progress, rhythm: &Rhythm) -> Option<String> {
    Some(progress_lines(progress, rhythm).join(", ")).filter(|told| !told.is_empty())
}

impl Screen {
    pub fn is_on_timer(&self) -> bool {
        self.is_focused && self.focus.view == FocusView::Timer
    }

    pub fn is_on_statistics(&self) -> bool {
        self.is_focused && self.focus.view != FocusView::Timer
    }

    pub fn is_on_focus_time(&self) -> bool {
        self.is_focused && self.focus.view == FocusView::FocusTime
    }

    pub fn everything(&self) -> life_core::statistics::Statistics {
        life_core::statistics::Statistics::of(&self.data, self.focus.period, self.focus.day, self.now)
    }

    pub fn rhythm(&self) -> &Rhythm {
        &self.data.focus.rhythm
    }

    pub fn statistics(&self) -> Statistics {
        self.data.focus.statistics(self.focus.period, self.focus.day, self.now)
    }

    pub fn sessions_shown(&self) -> impl Iterator<Item = &Session> {
        let (period, day) = (self.focus.period, self.focus.day);
        self.data.focus.between(period.first(day), period.last(day)).rev()
    }

    pub fn selected_in_focus(&self) -> Option<&RowId> {
        match self.focus.view {
            FocusView::Everything => None,
            FocusView::FocusTime => self.focus.record.as_ref(),
            FocusView::Timer => self.focus.chosen.as_ref(),
        }
    }

    pub fn select_in_focus(&mut self, id: Option<RowId>) {
        match self.focus.view {
            FocusView::Everything => {}
            FocusView::FocusTime => self.focus.record = id,
            FocusView::Timer if self.focus.stage().holds_its_task() => {}
            FocusView::Timer => {
                self.focus.is_without_a_task = false;
                self.focus.is_offered = false;
                self.focus.chosen = id;
            }
        }
    }

    pub fn panes_in_focus(&self) -> Vec<Vec<RowId>> {
        match self.focus.view {
            FocusView::Everything => return Vec::new(),
            FocusView::FocusTime => {
                let sessions = self.sessions_shown();
                return vec![sessions.map(|session| RowId::Session(session.reference.clone())).collect()];
            }
            FocusView::Timer => {}
        }
        let can_be_chosen = |id: &RowId| {
            let is_open = self.day_row(id).is_some_and(DayRow::is_open);
            (is_open && self.subject_of(id).is_some()) || self.focus.chosen.as_ref() == Some(id)
        };
        let panes = self.things_in_focus().into_iter();
        panes.map(|pane| pane.into_iter().filter(&can_be_chosen).collect()).collect()
    }

    fn things_in_focus(&self) -> [Vec<RowId>; 3] {
        let today = &self.data.today;
        let row = |entry: &Entry| RowId::Entry(entry.reference.clone());
        let entries = today.entries.iter().flat_map(|entry| std::iter::once(entry).chain(nested(entry)));
        let leftovers = today.leftovers.iter().map(|entry| RowId::Leftover(entry.reference.clone()));
        let day: Vec<RowId> = entries.map(row).chain(leftovers).collect();
        let guest = self.focus.guest.iter().map(row).filter(|guest| !day.contains(guest)).collect();
        let habits = today.habits.iter().map(|habit| RowId::Habit(habit.reference.clone())).collect();
        [guest, day, habits]
    }

    pub fn subject_of(&self, id: &RowId) -> Option<Subject> {
        match self.day_row(id)? {
            DayRow::Entry(entry) | DayRow::Leftover(entry) if entry.entry_type == EntryType::Note => None,
            DayRow::Entry(entry) | DayRow::Leftover(entry) => Some(Subject::of(entry)),
            DayRow::Habit(habit) => Some(Subject::Habit(habit.reference.clone())),
        }
    }

    pub fn why_not_in_focus(&self) -> Option<&'static str> {
        let id = self.selected()?;
        match self.day_row(id)? {
            _ if self.is_focused => None,
            DayRow::Entry(entry) if entry.entry_type == EntryType::Note => {
                Some("A note takes no time. Choose a task, then f times it")
            }
            DayRow::Habit(_) if matches!(id, RowId::HabitDay(..)) => None,
            row if !row.is_open() => Some("This one is done. Space opens it again, or choose another one"),
            _ => None,
        }
    }

    pub fn has_things_for_focus(&self) -> bool {
        let today = &self.data.today;
        !today.entries.is_empty() || !today.leftovers.is_empty() || !today.habits.is_empty()
    }

    pub fn thing_to_focus(&self) -> Option<Subject> {
        if self.is_on_board() {
            let step = self.project()?.next_step.clone()?;
            return self.subject_of(&RowId::Entry(step));
        }
        let id = self.selected()?;
        self.day_row(id).filter(|row| row.is_open())?;
        self.subject_of(id)
    }

    pub fn row_of(&self, subject: &Subject) -> Option<RowId> {
        self.things_in_focus().into_iter().flatten().find(|id| self.subject_of(id).as_ref() == Some(subject))
    }

    pub fn needs_a_guest(&self) -> Option<String> {
        if !self.is_focused {
            return None;
        }
        let subject = self.focus.subject().filter(|_| self.focus.stage().holds_its_task());
        if let Some(Subject::Entry(task)) = subject {
            return Some(task.clone());
        }
        let guest = self.focus.guest.as_ref()?;
        let is_shown = self.focus.chosen == Some(RowId::Entry(guest.reference.clone()));
        is_shown.then(|| Subject::of(guest).kind_and_reference().1.to_owned())
    }

    pub fn invite(&mut self, guest: Option<Entry>) {
        let row = |guest: &Entry| RowId::Entry(guest.reference.clone());
        let was_shown = self.focus.guest.take().is_some_and(|guest| self.focus.chosen == Some(row(&guest)));
        let rows: Vec<RowId> = self.things_in_focus().into_iter().flatten().collect();
        let is_here = |guest: &Entry| rows.iter().any(|id| self.entry_named_by(id) == Some(&guest.reference));
        self.focus.guest = guest.filter(|guest| !is_here(guest));
        if let Some(guest) = self.focus.guest.as_ref().filter(|_| was_shown) {
            self.focus.chosen = Some(row(guest));
        }
    }

    pub fn put_in_focus(&mut self, subject: Option<&Subject>, guest: Option<Entry>) {
        self.invite(guest);
        self.focus.is_without_a_task = subject.is_none();
        self.focus.is_offered = false;
        self.focus.chosen = subject.and_then(|subject| self.row_of(subject));
    }

    pub fn settle_focus(&mut self) {
        if !self.is_on_timer() {
            return;
        }
        if self.focus.stage().holds_its_task() {
            let subject = self.focus.subject().cloned();
            self.focus.chosen = subject.and_then(|subject| self.row_of(&subject));
            self.focus.is_offered = false;
            return;
        }
        let rows = self.rows();
        if self.focus.is_without_a_task {
            self.focus.chosen = None;
        } else if self.focus.chosen.as_ref().is_none_or(|id| !rows.contains(id)) {
            self.focus.chosen = self.first_open();
        }
    }

    pub fn is_only_offered(&self) -> bool {
        self.is_on_timer() && self.focus.is_offered
    }

    pub fn holds_a_finished_one(&self) -> bool {
        self.is_on_timer()
            && !self.focus.stage().holds_its_task()
            && self.focus.chosen.as_ref().is_some_and(|id| self.is_finished(id))
    }

    pub fn offer_the_next(&mut self) {
        self.sweep = None;
        self.focus.is_offered = true;
        if let Some(next) = self.first_open() {
            self.focus.chosen = Some(next);
        }
    }

    pub fn progress_of(&self, id: &RowId) -> Progress {
        match self.day_row(id) {
            Some(DayRow::Entry(entry) | DayRow::Leftover(entry)) => self.progress_on(entry),
            Some(DayRow::Habit(habit)) => {
                let subject = Subject::Habit(habit.reference.clone());
                self.with_running(self.data.focus.on_habit(&habit.reference), &subject)
            }
            None => Progress::default(),
        }
    }

    pub fn progress_on(&self, entry: &Entry) -> Progress {
        self.with_running(self.data.focus.on_entry(entry), &Subject::of(entry))
    }

    fn with_running(&self, mut progress: Progress, subject: &Subject) -> Progress {
        if let Some(run) = self.focus.run().filter(|run| run.subject.as_ref() == Some(subject)) {
            let now = run.minutes_on_subject(self.focus.at);
            progress.done += now;
            progress.in_all = progress.in_all.map(|all| all + now);
        }
        progress
    }

    pub fn is_finished(&self, id: &RowId) -> bool {
        match self.day_row(id) {
            Some(DayRow::Entry(entry)) => entry.state == EntryState::Done,
            Some(row) => !row.is_open(),
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_shown_with_hours_only_when_there_are_some() {
        assert_eq!(
            [0, 59, 1500, 3600, 4333].map(clock_text),
            ["00:00", "00:59", "25:00", "1:00:00", "1:12:13"]
        );
        assert_eq!(whole_seconds_up(SignedDuration::from_millis(1_499_200)), 1500);
        assert_eq!(whole_seconds_up(SignedDuration::from_secs(1499)), 1499);
    }

    #[test]
    fn progress_is_told_with_the_rounds_that_are_left() {
        let told = |done, planned, in_all| {
            progress_told(Progress { done, planned, in_all }, &Rhythm::default()).unwrap_or_default()
        };
        assert_eq!(told(50, Some(90), None), "50 min of 1 h 30 min, 2 rounds to go");
        assert_eq!(told(80, Some(90), None), "1 h 20 min of 1 h 30 min, 1 round to go");
        assert_eq!(told(100, Some(90), None), "1 h 40 min of 1 h 30 min");
        assert_eq!(told(25, None, Some(150)), "25 min so far, 2 h 30 min on all its days");
        assert_eq!(told(0, Some(90), None), "");
    }
}
