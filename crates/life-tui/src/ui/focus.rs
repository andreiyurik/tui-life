use super::{Typing, Ui};
use crate::choices::{Choice, Maker, Pick};
use crate::focus::{FocusView, RhythmPart, Stage};
use crate::keys::Act;
use crate::page::Page;
use crate::screen::{RowId, Screen};
use jiff::civil::Date;
use jiff::{Timestamp, Zoned};
use life_core::focus::{self, Period, name_of};
use life_core::schema::minutes_from_text;
use life_core::store::Reverted;
use life_core::text::length_text;
use life_core::timer::{Kept, News, Outcome, Phase, Rhythm, STEP_MINUTES, Step, Subject, Timer};
use life_core::{Author, Change, fields};
use std::collections::BTreeSet;

const TOO_SHORT: &str = "Less than 2 minutes, so it is not saved";
const HINT_FOR_A_LENGTH: &str = "Enter picks, or type minutes like 40, or 1h30m";

const LENGTHS_THAT_FIT: &str = "A length is 1 minute to 24 hours";

fn is_a_number(typed: &str) -> bool {
    typed.parse::<u32>().is_ok()
}

fn length_typed(typed: &str) -> Option<u32> {
    if is_a_number(typed) { minutes_from_text(&format!("{typed}m")) } else { minutes_from_text(typed) }
}

#[derive(Clone, Debug)]
pub(super) struct Finished {
    subject: Subject,
    before: Timer,
    after: Timer,
    at: Timestamp,
}

fn finishes(changes: &[Change], subject: &Subject) -> bool {
    changes.iter().any(|change| {
        let Change::Set { kind, reference, fields } = change else { return false };
        let text = |name: &str| fields.get(name).and_then(|value| value.as_str());
        match subject {
            Subject::Entry(task) => {
                kind == "entry"
                    && reference.as_ref() == Some(task)
                    && matches!(text("state"), Some("done" | "dropped"))
            }
            Subject::Habit(habit) => {
                kind == "check"
                    && text("habit") == Some(habit)
                    && fields.get("done").and_then(|done| done.as_bool()) == Some(true)
            }
        }
    })
}

impl Ui {
    fn stage(&self) -> Stage {
        self.0.screen.with(|screen| screen.focus.stage())
    }

    fn name_of(&self, subject: &Subject) -> String {
        let (kind, reference) = subject.kind_and_reference();
        name_of(&self.0.store.borrow(), kind, reference)
    }

    fn learn_timer(&self, timer: Timer) {
        self.0.timer_version.set(self.0.options.keeper.version());
        let now = self.now();
        self.0.screen.update(|screen| {
            screen.focus.timer = timer;
            screen.focus.look_at_the_clock(&now);
        });
        self.settle_focus();
        self.tick_again();
    }

    pub(super) fn settle_focus(&self) {
        let (subject, guest) =
            self.0.screen.with(|screen| (screen.focus.subject().cloned(), screen.needs_a_guest()));
        let title = subject.map(|subject| self.name_of(&subject));
        let guest = guest.and_then(|guest| self.entry_now(&guest));
        self.0.screen.update(|screen| {
            screen.focus.task_title = title;
            screen.invite(guest);
            screen.settle_focus();
        });
    }

    fn turn_timer(
        &self,
        changes: Vec<Change>,
        turn: impl FnOnce(&mut Timer, &Zoned, &Rhythm, &str) -> Outcome,
    ) -> Result<(Vec<String>, Outcome), String> {
        let now = self.now();
        let rhythm = self.0.screen.with(|screen| *screen.rhythm());
        let device = self.0.store.borrow().device().to_owned();
        let (done, timer) = self.0.options.keeper.change(|timer| {
            let outcome = turn(timer, &now, &rhythm, &device);
            let mut changes = changes;
            changes.extend(focus::changes(&outcome, &self.0.store.borrow()));
            if changes.is_empty() {
                return Ok((Vec::new(), outcome));
            }
            let saved = self.0.store.borrow_mut().commit(Author::Me, changes);
            Ok((saved.map_err(|error| error.not_saved())?, outcome))
        })?;
        self.learn_timer(timer);
        if !done.0.is_empty() {
            self.reload();
        }
        Ok(done)
    }

    pub(super) fn watch_timer(&self) {
        if self.0.options.keeper.version() != self.0.timer_version.get() {
            self.learn_timer(self.0.options.keeper.read());
        }
        let now = self.now();
        let at = now.timestamp();
        let (timer, rhythm) = self.0.screen.with(|screen| (screen.focus.timer.clone(), *screen.rhythm()));
        let Some(run) = &timer.running else { return };
        let mut seen = timer.clone();
        let outcome = seen.look(&now, &rhythm, self.0.store.borrow().device());
        let is_the_same = outcome == Outcome::default() && seen.is_the_same_but_seen(&timer);
        if !is_the_same || timer.needs_a_sign_of_life(at) {
            let turned =
                self.turn_timer(Vec::new(), |timer, now, rhythm, device| timer.look(now, rhythm, device));
            match turned {
                Ok((_, outcome)) => self.tell_news(&outcome),
                Err(error) => self.complain(&error),
            }
        } else if !run.is_paused() {
            self.0.screen.update(|screen| screen.focus.look_at_the_clock(&now));
        }
        self.ask_when_unsure();
    }

    fn tick_again(&self) {
        if let Some(tick) = self.0.tick.take() {
            self.0.app.cancel_timer(tick);
        }
        let now = self.now().timestamp();
        let Some(delay) = self.0.screen.with(|screen| screen.focus.until_the_next_second(now)) else {
            return;
        };
        let ui = self.clone();
        let tick = self.0.app.set_timeout(delay, move |_| {
            ui.0.tick.take();
            ui.refresh();
            if ui.0.tick.get().is_none() {
                ui.tick_again();
            }
        });
        self.0.tick.set(Some(tick));
    }

    pub(super) fn show_sign_of_life(&self) {
        let at = self.now().timestamp();
        if self.0.screen.with(|screen| screen.focus.until_the_next_second(at).is_some()) {
            let told = self.0.options.keeper.change(|timer| {
                timer.was_seen_at(at);
                Ok(())
            });
            if let Err(error) = told {
                self.complain(&error);
            }
        }
    }

    pub(super) fn commit_and_tell_timer(&self, changes: Vec<Change>) -> Option<Result<Vec<String>, String>> {
        let subject = self.0.screen.with(|screen| screen.focus.subject().cloned())?;
        if !finishes(&changes, &subject) {
            return None;
        }
        let count = changes.len();
        let before = self.0.screen.with(|screen| screen.focus.timer.clone());
        let step = Step::Finished(subject.clone());
        let turned =
            self.turn_timer(changes, |timer, now, rhythm, device| timer.step(step, now, rhythm, device));
        Some(turned.map(|(mut references, outcome)| {
            let after = self.0.screen.with(|screen| screen.focus.timer.clone());
            let at = self.now().timestamp();
            *self.0.finished.borrow_mut() = Some(Finished { subject, before, after, at });
            references.truncate(count);
            let minutes =
                outcome.piece().map(|piece| format!("{} of Monk mode saved", length_text(piece.minutes)));
            let is_too_short = outcome.news.contains(&News::TooShort);
            *self.0.focus_note.borrow_mut() = minutes.or(is_too_short.then(|| TOO_SHORT.to_owned()));
            references
        }))
    }

    pub(super) fn bring_back_in_focus(&self, reverted: &Reverted, forward: bool) {
        let subject = match reverted.kind.as_str() {
            "entry" => Subject::Entry(reverted.reference.clone()),
            "check" | "portion" => {
                let habit = self.0.screen.with(|screen| {
                    let mut habits = screen.data.today.habits.iter();
                    habits.find(|habit| habit.title == reverted.text).map(|habit| habit.reference.clone())
                });
                let Some(habit) = habit else { return };
                Subject::Habit(habit)
            }
            _ => return,
        };
        let finished = self.0.finished.borrow().clone().filter(|finished| finished.subject == subject);
        if let Some(Finished { before, after, at, .. }) = finished {
            let now = self.now().timestamp();
            let turned = self.0.options.keeper.change(|timer| {
                if forward && timer.running.as_ref().is_some_and(|run| run.subject.as_ref() == Some(&subject))
                {
                    *timer = after;
                } else if !forward && timer.is_the_same_but_seen(&after) {
                    *timer = before.with_time_left_out(at, now);
                }
                Ok(())
            });
            match turned {
                Ok(((), timer)) => self.learn_timer(timer),
                Err(error) => self.complain(&error),
            }
        }
        let can_be_chosen = self.0.screen.with(|screen| {
            let row = screen.row_of(&subject);
            screen.is_on_timer()
                && !screen.focus.stage().holds_its_task()
                && row.is_some_and(|id| screen.day_row(&id).is_some_and(|row| row.is_open()))
        });
        if can_be_chosen && !forward {
            self.0.screen.update(|screen| screen.sweep = None);
            self.put_in_focus(Some(subject));
            self.settle_focus();
        }
        if forward {
            self.leave_the_finished_one();
        }
    }

    pub(super) fn say_done(&self, text: &str) {
        match self.0.focus_note.take() {
            Some(note) => self.say(&format!("{text}. {note}")),
            None => self.say(text),
        }
    }

    pub(super) fn finish_in_focus(&self, subject: Subject) {
        self.step_timer(Step::Finished(subject));
    }

    fn told_saved(&self, outcome: &Outcome) -> Option<String> {
        let Some(piece) = outcome.piece() else {
            return outcome.news.contains(&News::TooShort).then(|| TOO_SHORT.to_owned());
        };
        let minutes = length_text(piece.minutes);
        Some(match &piece.subject {
            Some(subject) => format!("Saved {minutes} on {}", self.name_of(subject)),
            None => format!("Saved {minutes} of Monk mode"),
        })
    }

    fn step_timer(&self, step: Step) {
        let turned =
            self.turn_timer(Vec::new(), |timer, now, rhythm, device| timer.step(step, now, rhythm, device));
        match turned {
            Ok((_, outcome)) => {
                if let Some(saved) = self.told_saved(&outcome) {
                    let undo = if outcome.piece().is_some() { ". u takes it back" } else { "" };
                    self.say(&format!("{saved}{undo}"));
                }
            }
            Err(error) => self.complain(&error),
        }
    }

    fn tell_news(&self, outcome: &Outcome) {
        let (title, rhythm) = self.0.screen.with(|screen| {
            (screen.focus.task_title.clone().unwrap_or_else(|| "No task".to_owned()), *screen.rhythm())
        });
        let next_break = || {
            let (phase, minutes) = self.0.screen.with(|screen| match screen.focus.run() {
                Some(run) if !run.phase.is_work() => (run.phase, rhythm_break(&rhythm, run.phase)),
                _ => screen.focus.timer.next_break(&rhythm, screen.focus.at),
            });
            let name = if phase == Phase::LongBreak { "long break" } else { "break" };
            format!("{name} of {}", length_text(minutes))
        };
        for news in &outcome.news {
            match news {
                News::RoundIsOver => {
                    let next = if rhythm.goes_on { "Now a" } else { "Time for a" };
                    let next = format!("{next} {}", next_break());
                    self.notify("The round is over", &format!("{title}. {next}"));
                    self.say(&format!("The round is over. {next}"));
                }
                News::BreakIsOver => {
                    let next =
                        if rhythm.goes_on { "The next round has begun" } else { "Ready for the next round?" };
                    self.notify("The break is over", &format!("{title}. {next}"));
                    self.say(&format!("The break is over. {next}"));
                }
                News::EndedOutOfSight => {
                    let ended = "the round ended while Life was away";
                    let saved = self.told_saved(outcome).map(|saved| format!("{saved}, {ended}"));
                    self.say(&saved.unwrap_or_else(|| ended.to_owned()));
                }
                News::TooShort => self.say(TOO_SHORT),
                News::Unsure => {}
            }
        }
    }

    fn notify(&self, title: &str, text: &str) {
        (self.0.options.notify)(title, text);
    }

    fn ask_when_unsure(&self) {
        let unsure = self.0.screen.with(|screen| screen.focus.run()?.unsure_since);
        if unsure.is_some() && self.0.asked_about.get() != unsure && self.is_calm() {
            self.ask_how_long();
        }
    }

    fn ask_how_long(&self) {
        let now = self.now();
        let asked = self.0.screen.with(|screen| {
            let run = screen.focus.run()?;
            Some((run.unsure_since?, run.untold_minutes(now.timestamp())?, screen.focus.task_title.clone()))
        });
        let Some((since, (until_then, everything), title)) = asked else { return };
        self.0.asked_about.set(Some(since));
        let last_seen = since.to_zoned(now.time_zone().clone());
        let when = if last_seen.date() == now.date() { "%H:%M" } else { "%a %-d %b, %H:%M" };
        let maker: Maker = Box::new(|typed| {
            let minutes = length_typed(typed);
            let keep = |minutes| Choice::new(length_text(minutes), Pick::Keep(Kept::Minutes(minutes)));
            minutes.map(keep).map(|choice| choice.exact(is_a_number(typed))).into_iter().collect()
        });
        let about = title.map(|title| format!(" on {title}")).unwrap_or_default();
        self.choose(
            &format!("How long did you work{about}?"),
            Vec::new(),
            vec![
                Choice::new(
                    format!("Until Life was away, {}", last_seen.strftime(when)),
                    Pick::Keep(Kept::UntilOutOfSight),
                )
                .aside(length_text(until_then)),
                Choice::new("All the time until now", Pick::Keep(Kept::Everything))
                    .aside(length_text(everything)),
            ],
            Some(maker),
        );
        self.hint_in_chooser(HINT_FOR_A_LENGTH);
        self.say_when_nothing_fits(LENGTHS_THAT_FIT);
    }

    pub(super) fn keep_time(&self, kept: Kept) {
        self.step_timer(Step::Keep(kept));
        if self.stage() == Stage::Paused {
            self.say("Kept, and paused. In Monk mode Enter goes on and 0 stops and saves it");
        }
    }

    pub(super) fn show_timer(&self) {
        self.forget_half_a_command();
        let is_new = !self.0.screen.with(Screen::is_on_timer);
        self.0.screen.update(|screen| {
            if is_new {
                screen.message = None;
            }
            screen.is_focused = true;
            screen.focus.view = FocusView::Timer;
            screen.focus.is_from_timer = true;
        });
        self.settle_focus();
        if is_new {
            self.leave_the_finished_one();
            self.reveal();
        }
        if self.stage() == Stage::Unsure {
            self.ask_how_long();
        }
    }

    pub(super) fn open_focus(&self) {
        let asked = self.0.screen.with(Screen::thing_to_focus);
        if let Some(why) =
            self.0.screen.with(Screen::why_not_in_focus).filter(|_| self.stage() == Stage::Rest)
        {
            self.say(why);
            return;
        }
        self.show_timer();
        let (stage, running) =
            self.0.screen.with(|screen| (screen.focus.stage(), screen.focus.subject().cloned()));
        match asked {
            None => {}
            Some(_) if stage == Stage::Unsure => {}
            Some(asked) if stage.holds_its_task() => {
                if running.as_ref() != Some(&asked) {
                    self.choose_subject(Some(asked));
                }
            }
            Some(asked) => self.put_in_focus(Some(asked)),
        }
    }

    fn put_in_focus(&self, subject: Option<Subject>) {
        let guest = match &subject {
            Some(Subject::Entry(task)) => self.entry_now(task),
            _ => None,
        };
        self.0.screen.update(|screen| screen.put_in_focus(subject.as_ref(), guest));
    }

    pub(super) fn leave_focus(&self) {
        self.0.screen.update(|screen| {
            let chosen = screen.focus.chosen.clone();
            screen.is_focused = false;
            if matches!(screen.page, Page::Cockpit | Page::Journal)
                && let Some(chosen) = chosen.filter(|chosen| screen.rows().contains(chosen))
            {
                screen.select(chosen);
            }
            screen.choose_something();
        });
        self.reveal();
    }

    pub(super) fn choose_subject(&self, preferred: Option<Subject>) {
        let (choices, current) = self.0.screen.with(|screen| {
            let current = match screen.focus.stage().holds_its_task() {
                true => screen.focus.subject().cloned(),
                false => screen.focus.chosen.as_ref().and_then(|id| screen.subject_of(id)),
            };
            let mut things: Vec<(Subject, String, &'static str)> = Vec::new();
            for id in screen.rows() {
                let is_open = screen.day_row(&id).is_some_and(|row| row.is_open());
                let is_wanted = |subject: &Subject| is_open || current.as_ref() == Some(subject);
                if let Some(subject) = screen.subject_of(&id).filter(is_wanted) {
                    let aside = if matches!(subject, Subject::Habit(_)) { "habit" } else { "today" };
                    things.push((subject, screen.title_of(&id), aside));
                }
            }
            let known = screen.data.known.things.iter();
            things.extend(known.map(|thing| {
                let aside = if matches!(thing.subject, Subject::Habit(_)) { "habit" } else { "" };
                (thing.subject.clone(), thing.title.clone(), aside)
            }));
            let mut seen = BTreeSet::new();
            things.retain(|(subject, ..)| seen.insert(subject.clone()));
            let mut choices = vec![Choice::new("No task", Pick::Focus(None)).current(current.is_none())];
            choices.extend(things.into_iter().map(|(subject, title, aside)| {
                let is_current = current.as_ref() == Some(&subject);
                Choice::new(title, Pick::Focus(Some(subject))).aside(aside).current(is_current)
            }));
            (choices, current)
        });
        self.choose("What are you working on?", Vec::new(), choices, None);
        self.stand_in_chooser(&Pick::Focus(preferred.or(current)));
    }

    pub(super) fn work_on(&self, subject: Option<Subject>) {
        let (stage, running) =
            self.0.screen.with(|screen| (screen.focus.stage(), screen.focus.subject().cloned()));
        if !stage.holds_its_task() {
            self.put_in_focus(subject);
        } else if running != subject {
            self.step_timer(Step::Switch(subject));
        }
    }

    fn turn_stopwatch(&self) {
        let turned = self.0.options.keeper.change(|timer| {
            timer.is_stopwatch = !timer.is_stopwatch;
            Ok(())
        });
        match turned {
            Ok(((), timer)) => self.learn_timer(timer),
            Err(error) => self.complain(&error),
        }
    }

    fn leave_the_finished_one(&self) {
        if self.0.screen.with(Screen::holds_a_finished_one) {
            self.0.screen.update(Screen::offer_the_next);
        }
    }

    fn subject_here(&self) -> Option<Subject> {
        self.0.screen.with(|screen| {
            let id = screen.focus.chosen.as_ref().filter(|id| !screen.is_finished(id))?;
            screen.subject_of(id)
        })
    }

    pub(super) fn act_on_focus(&self, act: Act) -> bool {
        if matches!(act, Act::Help | Act::Close | Act::Quit | Act::Go(_) | Act::Undo | Act::Redo) {
            return false;
        }
        self.watch_timer();
        if self.is_choosing() {
            return true;
        }
        if self.0.screen.with(Screen::is_on_statistics) {
            self.act_on_statistics(act)
        } else {
            self.act_on_timer(act)
        }
    }

    fn act_on_timer(&self, act: Act) -> bool {
        let stage = self.stage();
        if act == Act::Open {
            self.leave_the_finished_one();
        }
        match act {
            Act::Open | Act::StopTimer | Act::TakeBreak if stage == Stage::Unsure => self.ask_how_long(),
            Act::Open => self.step_timer(match stage {
                Stage::Rest => Step::Start(self.subject_here()),
                Stage::Work | Stage::Break | Stage::Unsure => Step::Pause,
                Stage::Paused | Stage::BreakPaused => Step::GoOn(None),
                Stage::Waiting => Step::GoOn(self.subject_here()),
                Stage::RoundOver => Step::Break,
                Stage::BreakOver => Step::NextRound(self.subject_here()),
            }),
            Act::StopTimer if stage == Stage::Rest => self.say("Nothing runs now. Enter starts a round"),
            Act::StopTimer => self.step_timer(Step::Stop),
            Act::TakeBreak if stage.is_break() => self.say("This is a break already"),
            Act::TakeBreak => self.step_timer(Step::Break),
            Act::Skip if stage.is_break() || stage == Stage::RoundOver => {
                self.step_timer(Step::NextRound(self.next_subject(stage)));
            }
            Act::Skip if stage != Stage::Rest => self.say("There is no break to skip"),
            Act::Longer | Act::Shorter if self.0.screen.with(|screen| screen.focus.is_stopwatch()) => {
                self.say("A stopwatch has no end to move");
            }
            Act::Longer => self.step_timer(Step::Longer(STEP_MINUTES)),
            Act::Shorter => self.step_timer(Step::Longer(-STEP_MINUTES)),
            Act::NextView if stage == Stage::Rest => self.turn_stopwatch(),
            Act::NextView => self.say("Stop the timer first, then v changes between rounds and a stopwatch"),
            Act::NextPane => self.open_statistics(Period::Week, self.today()),
            Act::PreviousPane => self.show_look(FocusView::FocusTime),
            Act::Focus => self.choose_subject(None),
            Act::Settings => self.choose_rhythm(None),
            Act::Down | Act::Up | Act::First | Act::Last | Act::Left | Act::Right
                if stage.holds_its_task() =>
            {
                self.say("The timer runs. f changes what you work on");
            }
            Act::Toggle if self.0.screen.with(Screen::is_only_offered) => {
                let has_next = self.0.screen.with(|screen| screen.first_open().is_some());
                self.say(if has_next { "Enter starts it" } else { "Everything here is done already" });
            }
            Act::Toggle if self.selected().is_none() => {
                self.say("There is no task here. f chooses one");
            }
            _ => return false,
        }
        true
    }

    fn next_subject(&self, stage: Stage) -> Option<Subject> {
        match stage {
            Stage::RoundOver => self.0.screen.with(|screen| screen.focus.subject().cloned()),
            _ => self.subject_here(),
        }
    }

    pub(super) fn show_look(&self, look: FocusView) {
        self.forget_half_a_command();
        self.0.screen.update(|screen| {
            if !screen.is_focused {
                screen.is_focused = true;
                screen.focus.is_from_timer = false;
                screen.message = None;
            }
            screen.focus.view = look;
            screen.choose_something();
        });
        self.reveal();
    }

    pub(super) fn open_statistics(&self, period: Period, day: Date) {
        self.show_look(FocusView::Everything);
        self.look_at(period, day);
    }

    pub(super) fn leave_statistics(&self) {
        if self.0.screen.with(|screen| screen.focus.is_from_timer) {
            self.show_timer();
        } else {
            self.leave_focus();
        }
    }

    fn act_on_statistics(&self, act: Act) -> bool {
        let has_records = self.0.screen.with(Screen::is_on_focus_time);
        match act {
            Act::NextPane if !has_records => self.show_look(FocusView::FocusTime),
            Act::PreviousPane if has_records => self.show_look(FocusView::Everything),
            Act::NextPane | Act::PreviousPane | Act::Focus => self.show_timer(),
            Act::Arrange if !has_records => {
                self.0.screen.update(|screen| screen.focus.sorting = screen.focus.sorting.next());
            }
            Act::Add if !has_records => return false,
            Act::Open if !has_records => self.show_look(FocusView::FocusTime),
            Act::Toggle | Act::Edit | Act::EditAll | Act::Drop | Act::Down | Act::Up if !has_records => {
                self.say("Nothing to change here. Tab shows the records of your time in Monk mode");
            }
            Act::Left | Act::PreviousPeriod => self.step_statistics(-1),
            Act::Right | Act::NextPeriod => self.step_statistics(1),
            Act::NextView => {
                let (period, day) = self.0.screen.with(|screen| (screen.focus.period, screen.focus.day));
                self.look_at(period.beside(1), day);
            }
            Act::Today => {
                self.jump();
                let period = self.0.screen.with(|screen| screen.focus.period);
                self.look_at(period, self.today());
            }
            Act::Arrange => self.0.screen.update(|screen| screen.focus.split = screen.focus.split.next()),
            Act::Add => self.open_capture(Typing::New, "focus "),
            Act::Open | Act::Toggle | Act::Edit | Act::EditAll => match self.selected() {
                Some(RowId::Session(record)) => self.open_form("focus", Some(record)),
                _ => self.say("There is no record here. a adds one"),
            },
            Act::Settings => self.choose_rhythm(None),
            Act::StopTimer | Act::TakeBreak | Act::Skip | Act::Longer | Act::Shorter => {
                return self.act_on_timer(act);
            }
            _ => return false,
        }
        true
    }

    fn step_statistics(&self, by: i64) {
        let (period, day) = self.0.screen.with(|screen| (screen.focus.period, screen.focus.day));
        let next = period.step(period.first(day), by);
        if next > self.today() {
            self.say("There is nothing later yet");
        } else {
            self.look_at(period, next);
        }
    }

    pub(super) fn look_at(&self, period: Period, day: Date) {
        let day = day.min(self.today());
        self.0.screen.update(|screen| {
            screen.focus.period = period;
            screen.focus.day = day;
            screen.focus.record = None;
            screen.choose_something();
        });
    }

    pub(super) fn choose_rhythm(&self, stand_on: Option<RhythmPart>) {
        let rhythm = self.0.screen.with(|screen| *screen.rhythm());
        let choice = |part: RhythmPart| {
            let pick = match part {
                RhythmPart::GoesOn => {
                    let next = if rhythm.goes_on { focus::BY_HAND } else { focus::BY_ITSELF };
                    Pick::RhythmValue(part, next.to_owned())
                }
                _ => Pick::Rhythm(part),
            };
            Choice::new(part.title(), pick).aside(part.told(&rhythm))
        };
        self.choose("Monk mode timer", Vec::new(), RhythmPart::ALL.map(choice).into(), None);
        self.hint_in_chooser("Enter changes it, Esc closes");
        let at = RhythmPart::ALL.iter().position(|part| Some(*part) == stand_on);
        self.stand_in_chooser(&choice(RhythmPart::ALL[at.unwrap_or(0)]).pick);
    }

    pub(super) fn choose_rhythm_value(&self, part: RhythmPart) {
        let rhythm = self.0.screen.with(|screen| *screen.rhythm());
        let told = part.told(&rhythm);
        let choices = part.usual_values().iter().map(|value| {
            let name = part.name_of_value(*value);
            Choice::new(name.clone(), Pick::RhythmValue(part, part.saved_value(*value))).current(name == told)
        });
        let maker: Maker = Box::new(move |typed| {
            let value = if part == RhythmPart::Rounds { typed.parse().ok() } else { length_typed(typed) };
            let own = |value| {
                Choice::new(part.name_of_value(value), Pick::RhythmValue(part, part.saved_value(value)))
            };
            value.map(own).map(|choice| choice.exact(is_a_number(typed))).into_iter().collect()
        });
        self.choose(part.title(), Vec::new(), choices.collect(), Some(maker));
        self.say_when_nothing_fits(match part {
            RhythmPart::Rounds => "Type a whole number",
            _ => LENGTHS_THAT_FIT,
        });
        self.hint_in_chooser(match part {
            RhythmPart::Rounds => "Enter picks, or type a number",
            _ => HINT_FOR_A_LENGTH,
        });
    }

    pub(super) fn change_rhythm(&self, part: RhythmPart, value: String) {
        let name = part.setting();
        let saved = self.commit(vec![Change::set("setting", name, fields! { "name": name, "value": value })]);
        if saved.is_some() {
            self.choose_rhythm(Some(part));
        }
    }

    pub(super) fn is_on_focus_statistics(&self) -> bool {
        self.0.screen.with(Screen::is_on_statistics)
    }

    pub(super) fn holds_a_task(&self) -> bool {
        self.0.screen.with(|screen| screen.is_on_timer() && screen.focus.stage().holds_its_task())
    }

    pub(super) fn offer_to_switch(&self, id: &RowId) {
        let subject = self.0.screen.with(|screen| screen.subject_of(id));
        self.choose_subject(subject);
    }
}

fn rhythm_break(rhythm: &Rhythm, phase: Phase) -> u32 {
    if phase == Phase::LongBreak { rhythm.long_break } else { rhythm.short_break }
}
