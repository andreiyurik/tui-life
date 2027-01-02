use crate::birth::{ASKED, Birth, BirthQuestion, Born};
use crate::link::Laptop;
use crate::moment::{Moment, NowPage, PlaceFound, Sky};
use crate::panel::{DataHealth, DayPage, EntryLine, Panel, Shelf};
use crate::typing::{Understanding, is_unfinished_command, understand, whole};
use jiff::Zoned;
use jiff::civil::Date;
use life_core::action;
use life_core::big_goal::{BIG_GOAL, BigGoal, Draft, Question, State, finish_milestone, put_in_state};
use life_core::capture::{CaptureKind, Target, parse_for, parse_into, refusal};
use life_core::event::Value;
use life_core::health::Alarm;
use life_core::journal::Journal;
use life_core::money::capitalized;
use life_core::place::{Cities, NOTHING_FOUND, Place};
use life_core::store::Reverted;
use life_core::today::{Entry, EntryState, EntryType, find_entry};
use life_core::{Author, Change, Origin, Snapshot, Store, demo, fields, habit, one_thing};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Debug, PartialEq, uniffi::Error)]
pub enum LifeError {
    Refused { reason: String },
}

impl LifeError {
    pub(crate) fn new(reason: impl fmt::Display) -> Self {
        Self::Refused { reason: reason.to_string() }
    }
}

impl fmt::Display for LifeError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Refused { reason } = self;
        formatter.write_str(reason)
    }
}

impl std::error::Error for LifeError {}

impl From<life_core::Error> for LifeError {
    fn from(error: life_core::Error) -> Self {
        Self::new(error)
    }
}

pub(crate) const THIS: &str = "phone";
const UNDONE: &str = "Undone";
const NEEDS_A_NAME: &str = "A name with a letter or a digit is enough";

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum StepBack {
    Nothing,
    Undo { change: String },
    Redo { change: String },
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Said {
    pub text: String,
    pub back: StepBack,
}

impl Said {
    pub(crate) fn without_a_change(text: String) -> Self {
        Self { text, back: StepBack::Nothing }
    }
}

pub(crate) type Answered = Result<Said, LifeError>;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Measured {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Reminder {
    pub lines: Vec<String>,
}

pub(crate) struct Desk {
    pub(crate) store: Store,
    today: Date,
    seen: Option<(Date, Snapshot)>,
    state: PathBuf,
    sky: Sky,
    draft: Draft,
}

impl Desk {
    pub(crate) fn data(&mut self, today: Date) -> Result<&Snapshot, LifeError> {
        self.today = today;
        let is_current = !self.store.refresh()? && self.seen.as_ref().is_some_and(|(day, _)| *day == today);
        if !is_current {
            self.seen = None;
        }
        let Self { store, seen, .. } = self;
        Ok(&seen.get_or_insert_with(|| (today, Snapshot::of(store, today, today))).1)
    }

    pub(crate) fn save(&mut self, changes: Vec<Change>, text: String) -> Answered {
        self.save_for(None, changes, text)
    }

    pub(crate) fn save_for(&mut self, said: Option<&str>, changes: Vec<Change>, text: String) -> Answered {
        if changes.is_empty() {
            return Ok(Said::without_a_change(text));
        }
        self.store.commit_from(Author::Me, said.map(|said| Origin::default().said_in(Some(said))), |_| {
            Ok(changes)
        })?;
        self.seen = None;
        Ok(Said { text, back: self.undo_of_the_last_change() })
    }

    fn undo_of_the_last_change(&self) -> StepBack {
        self.store.undo_word().map_or(StepBack::Nothing, |change| StepBack::Undo { change })
    }

    fn big_goal(&mut self, reference: &str, today: Date) -> Result<BigGoal, LifeError> {
        let goal = self.data(today)?.big_goals.get(reference).cloned();
        goal.ok_or_else(|| LifeError::new("This goal is no longer here"))
    }

    fn birth(&mut self, today: Date) -> Result<Birth, LifeError> {
        let draft = self.draft.clone();
        Ok(Birth::of(&draft, self.data(today)?))
    }

    fn refuse_in_the_birth(&mut self, question: Question, problem: Option<String>) -> Result<(), LifeError> {
        let Some(problem) = problem else { return Ok(()) };
        self.draft.go_to(question);
        Err(LifeError::new(problem))
    }

    fn check_the_birth(&mut self, today: Date, questions: &[Question]) -> Result<(), LifeError> {
        for question in questions {
            let problem = match question {
                Question::What if !self.draft.has_a_name() => Some(NEEDS_A_NAME.to_owned()),
                Question::ByWhen => self.draft.unclear_day(today),
                Question::FirstStep => {
                    let draft = self.draft.clone();
                    draft.unclear_step(&self.data(today)?.known, today)
                }
                _ => None,
            };
            self.refuse_in_the_birth(*question, problem)?;
        }
        Ok(())
    }

    fn entry(&self, reference: &str) -> Result<Entry, LifeError> {
        find_entry(&self.store, reference, self.today)
            .ok_or_else(|| LifeError::new("This line is no longer here"))
    }
}

fn told(verb: &str, reverted: &Reverted) -> String {
    format!("{verb}: {}", subject_of(reverted))
}

fn subject_of(reverted: &Reverted) -> String {
    let owner = reverted.text.split('/').next().unwrap_or_default();
    let subject = match reverted.kind.as_str() {
        "measure" | "balance" => capitalized(owner),
        "review" => "your week".to_owned(),
        _ => reverted.text.clone(),
    };
    match reverted.count {
        0 | 1 => subject,
        count => format!("{subject} and {} more", count - 1),
    }
}

#[derive(uniffi::Object)]
pub struct Life {
    desk: Mutex<Desk>,
}

impl Life {
    pub(crate) fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn is_still_last(asked: Option<String>, last: Option<String>) -> life_core::Result<()> {
    match asked.is_none() || asked == last {
        true => Ok(()),
        false => {
            Err(life_core::Error::invalid("Something newer is saved. Undo in More takes back the newest"))
        }
    }
}

fn already(is_done: bool, what: &str) -> String {
    format!("{}: {what}", if is_done { "Already done" } else { "Already open" })
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[uniffi::export]
impl Life {
    #[uniffi::constructor]
    pub fn open(folder: String, device: String) -> Result<Arc<Self>, LifeError> {
        let store = Store::open(folder, &device)?;
        let desk = Desk {
            store,
            today: Zoned::now().date(),
            seen: None,
            state: PathBuf::new(),
            sky: Sky::default(),
            draft: Draft::default(),
        };
        Ok(Arc::new(Self { desk: Mutex::new(desk) }))
    }

    pub fn keep_state_in(&self, folder: String, table_of_zones: String, old_zones: String) {
        let mut desk = self.desk();
        desk.state = PathBuf::from(folder);
        desk.sky = Sky { cities: Cities::read(&table_of_zones, &old_zones), typed: Place::load(&desk.state) };
        desk.draft = Draft::kept_in(&desk.state);
    }

    pub fn fill_with_samples(&self, today: Date) -> Result<(), LifeError> {
        let mut desk = self.desk();
        if desk.store.event_count() > 0 {
            return Err(LifeError::new("Sample data goes only into an empty folder"));
        }
        demo::fill(&mut desk.store, today)?;
        desk.seen = None;
        Ok(())
    }

    pub fn put_right_after_a_wrong_clock(&self) -> Result<Option<String>, LifeError> {
        let mut desk = self.desk();
        let back = desk.store.put_right_after_a_wrong_clock()?;
        desk.seen = None;
        Ok(back.map(|back| back.told(THIS)))
    }

    pub fn panel(&self, today: Date) -> Result<Panel, LifeError> {
        let mut desk = self.desk();
        desk.data(today)?;
        let health = DataHealth::of(&desk.store);
        let is_empty = desk.store.event_count() == 0;
        Ok(Panel::of(desk.data(today)?, health, is_empty))
    }

    pub fn now(&self, moment: Moment) -> Result<NowPage, LifeError> {
        let mut desk = self.desk();
        desk.data(moment.day)?;
        let Desk { seen, sky, .. } = &*desk;
        let data = seen.as_ref().map(|(_, data)| data);
        data.map(|data| NowPage::of(&moment, sky, data)).ok_or_else(|| LifeError::new("Nothing is read yet"))
    }

    pub fn day(&self, day: Date, moment: Moment) -> Result<DayPage, LifeError> {
        let mut desk = self.desk();
        let today = moment.day;
        desk.data(today)?;
        let journal = Journal::of(&desk.store, day, today);
        let golden = desk.sky.golden_hours_on(day, &moment);
        Ok(DayPage::of(day, &journal.entries, golden, desk.data(today)?))
    }

    pub fn find_places(&self, typed: String) -> Vec<PlaceFound> {
        self.desk().sky.cities.find(&typed).into_iter().map(PlaceFound::from).collect()
    }

    pub fn choose_place(&self, typed: String) -> Answered {
        let mut desk = self.desk();
        let found = desk.sky.cities.find(&typed).into_iter().next();
        let place = found.map(|found| found.place).ok_or_else(|| LifeError::new(NOTHING_FOUND))?;
        Place::keep(&desk.state, Some(&place))?;
        let said = Said::without_a_change(format!("Sun times for {place}"));
        desk.sky.typed = Some(place);
        Ok(said)
    }

    pub fn choose_one_thing(&self, reference: String, today: Date) -> Answered {
        let mut desk = self.desk();
        let main = desk.data(today)?.today.main_thing().filter(|main| main.is_open_task());
        let before = main.map(|main| main.reference.clone()).filter(|main| *main != reference);
        let entry = desk.entry(&reference)?;
        let mut changes = one_thing::choose(&entry, today, today);
        changes.extend(before.map(|main| Change::set("entry", main, fields! { "top": false })));
        desk.save(changes, format!("The one thing: {}", entry.text))
    }

    pub fn mark_milestone(&self, goal: String, milestone: String, is_done: bool, today: Date) -> Answered {
        let mut desk = self.desk();
        let goal = desk.big_goal(&goal, today)?;
        let milestone = goal
            .milestones
            .iter()
            .find(|known| known.reference == milestone && !known.is_passed_by_itself)
            .ok_or_else(|| LifeError::new("The number passes this one by itself"))?;
        if milestone.is_done == is_done {
            return Ok(Said::without_a_change(already(is_done, &milestone.title)));
        }
        let verb = if is_done { "Passed" } else { "Open again" };
        let change = finish_milestone(milestone, is_done);
        desk.save(vec![change], format!("{verb}: {}", milestone.title))
    }

    pub fn reach_big_goal(&self, goal: String, today: Date) -> Answered {
        let mut desk = self.desk();
        let goal = desk.big_goal(&goal, today)?;
        let text = format!("Reached: {}", goal.title);
        let changes = match goal.state {
            State::Reached => Vec::new(),
            _ => vec![put_in_state(&goal, State::Reached, today)],
        };
        desk.save(changes, text)
    }

    pub fn add_step(&self, goal: String, text: String, today: Date) -> Answered {
        let mut desk = self.desk();
        let goal = desk.big_goal(&goal, today)?;
        let data = desk.data(today)?;
        let step = Target { is_a_step: true, ..Target::default() };
        let capture = parse_into(&text, &step, today, &data.known)
            .filter(|_| !is_unfinished_command(&text))
            .ok_or_else(|| LifeError::new("Type the smallest thing you can do"))?;
        let steps = goal
            .with_steps(capture.changes, data)
            .ok_or_else(|| LifeError::new("This step has no place yet. Rename the goal"))?;
        let text = match steps.go_elsewhere {
            true => format!("Added, in a list that does not lead to {}", goal.title),
            false => format!("Next step: {}", capture.summary),
        };
        desk.save(steps.changes, text)
    }

    pub fn birth(&self, today: Date) -> Result<Birth, LifeError> {
        self.desk().birth(today)
    }

    pub fn answer_birth(
        &self,
        question: BirthQuestion,
        text: String,
        today: Date,
    ) -> Result<Birth, LifeError> {
        let mut desk = self.desk();
        desk.draft.answer(question.into(), &text);
        desk.birth(today)
    }

    pub fn choose_sign(&self, sign: String, today: Date) -> Result<Birth, LifeError> {
        let mut desk = self.desk();
        desk.draft.sign = Some(sign);
        desk.birth(today)
    }

    pub fn go_on_with_birth(&self, today: Date) -> Result<Birth, LifeError> {
        let mut desk = self.desk();
        let at = desk.draft.at;
        desk.check_the_birth(today, &[at])?;
        desk.draft.goes_on(&ASKED, today);
        desk.draft.keep_in(&desk.state)?;
        desk.birth(today)
    }

    pub fn go_back_in_birth(&self, today: Date) -> Result<Birth, LifeError> {
        let mut desk = self.desk();
        if let Some(before) = desk.draft.at.before(&ASKED) {
            desk.draft.go_to(before);
        }
        desk.draft.keep_in(&desk.state)?;
        desk.birth(today)
    }

    pub fn keep_birth(&self) -> Result<(), LifeError> {
        let desk = self.desk();
        Ok(desk.draft.keep_in(&desk.state)?)
    }

    pub fn begin_big_goal(&self, today: Date) -> Result<Born, LifeError> {
        let mut desk = self.desk();
        desk.check_the_birth(today, &ASKED)?;
        let draft = desk.draft.clone();
        let changes = draft
            .changes(desk.data(today)?)
            .ok_or_else(|| LifeError::new("This goal could not be read. Change its name"))?;
        let made = changes.iter().find_map(|change| match change {
            Change::Set { kind, reference, .. } if kind == BIG_GOAL => reference.clone(),
            _ => None,
        });
        let goal = made.ok_or_else(|| LifeError::new(NEEDS_A_NAME))?;
        desk.save(changes, "New goal".to_owned())?;
        desk.draft = Draft::default();
        Draft::forget_in(&desk.state)?;
        Ok(Born { goal, change: desk.store.undo_word() })
    }

    pub fn understand(&self, text: String, planned: Date, today: Date) -> Result<Understanding, LifeError> {
        let mut desk = self.desk();
        Ok(understand(&text, planned, today, &desk.data(today)?.known))
    }

    pub fn add(&self, text: String, planned: Date, today: Date) -> Answered {
        let mut desk = self.desk();
        let known = &desk.data(today)?.known;
        let mut capture = parse_for(&text, planned, today, known)
            .filter(|_| !is_unfinished_command(&text))
            .ok_or_else(|| {
            let reason = refusal(&text, today, known).filter(|_| !is_unfinished_command(&text));
            LifeError::new(reason.unwrap_or_else(|| "Type what to add".to_owned()))
        })?;
        capture.summary = whole(&capture.summary).to_owned();
        let more = capture.notes.iter().cloned().chain(capture.alarm.map(Alarm::told));
        let said =
            more.fold(format!("Added {}", capture.told(today)), |said, more| format!("{said}. {more}"));
        desk.save(capture.changes, said)
    }

    pub fn entry(&self, reference: String, today: Date) -> Result<EntryLine, LifeError> {
        let mut desk = self.desk();
        desk.data(today)?;
        let entry = desk.entry(&reference)?;
        Ok(EntryLine::of(&entry, desk.data(today)?))
    }

    pub fn mark_entry(&self, reference: String, is_done: bool, today: Date) -> Answered {
        let mut desk = self.desk();
        let is_left_over = desk.data(today)?.today.leftovers.iter().any(|left| left.reference == reference);
        let entry = desk.entry(&reference)?;
        if entry.entry_type != EntryType::Note && (entry.state == EntryState::Done) == is_done {
            return Ok(Said::without_a_change(already(is_done, &entry.text)));
        }
        let changes = match is_left_over {
            true => action::finish_leftover(&entry, today),
            false => action::finish_or_reopen(&entry, today),
        };
        if changes.is_empty() && action::is_too_early(&entry, today) {
            return Err(LifeError::new("This one can be finished on its day"));
        }
        if changes.is_empty() {
            return Err(LifeError::new("A note has nothing to finish"));
        }
        let verb = if is_done { "Finished" } else { "Open again" };
        desk.save(changes, format!("{verb}: {}", entry.text))
    }

    pub fn move_entry(&self, reference: String, day: Date, today: Date) -> Answered {
        let mut desk = self.desk();
        desk.data(today)?;
        let when = match day {
            _ if day == today => "today".to_owned(),
            _ if today.tomorrow().is_ok_and(|tomorrow| tomorrow == day) => "tomorrow".to_owned(),
            _ if day.year() != today.year() => day.strftime("%A %-d %B %Y").to_string(),
            _ => day.strftime("%A %-d %B").to_string(),
        };
        let entry = desk.entry(&reference)?;
        desk.save(action::move_this_one(&entry, day, today), format!("Moved to {when}: {}", entry.text))
    }

    pub fn rename_entry(&self, reference: String, text: String) -> Answered {
        let mut desk = self.desk();
        let text = one_line(&text);
        if text.is_empty() {
            return Err(LifeError::new("The text is empty"));
        }
        desk.entry(&reference)?;
        let said = format!("Saved: {text}");
        desk.save(vec![Change::set("entry", &reference, fields! { "text": text })], said)
    }

    pub fn drop_entry(&self, reference: String) -> Answered {
        let mut desk = self.desk();
        let entry = desk.entry(&reference)?;
        let changes = action::let_go(&desk.store, &entry);
        desk.save(changes, format!("Dropped: {}", entry.text))
    }

    pub fn press_habit(&self, habit: String, was_done: bool, today: Date) -> Answered {
        let mut desk = self.desk();
        let find = |data: &Snapshot| data.today.habit(&habit).cloned();
        let gone = || LifeError::new("This habit is no longer here");
        let pressed = find(desk.data(today)?).ok_or_else(gone)?;
        if pressed.progress_on(today).is_none() && pressed.done_today != was_done {
            return Ok(Said::without_a_change(already(pressed.done_today, &pressed.title)));
        }
        let changes = habit::press(&desk.store, &pressed, today);
        if changes.is_empty() {
            return Ok(Said::without_a_change(format!("Done with focus time: {}", pressed.title)));
        }
        let said = desk.save(changes, pressed.title)?;
        let now = find(desk.data(today)?).ok_or_else(gone)?;
        let text = match now.progress_on(today) {
            Some(progress) => format!("{}: {progress}", now.title),
            None => format!("{}: {}", if now.done_today { "Done" } else { "Not done" }, now.title),
        };
        Ok(Said { text, ..said })
    }

    pub fn reach_goal(&self, goal: String, today: Date) -> Answered {
        let mut desk = self.desk();
        let goals = &desk.data(today)?.today.goals;
        let title = goals
            .iter()
            .find(|known| known.reference == goal && known.is_reached())
            .map(|known| known.title.clone())
            .ok_or_else(|| LifeError::new("This goal is not reached yet"))?;
        let reached = Change::set("goal", goal, fields! { "state": "reached" });
        desk.save(vec![reached], format!("Reached: {title}. Well done"))
    }

    pub fn pay(&self, bill: String, due: Date, today: Date) -> Answered {
        let mut desk = self.desk();
        let bills = &desk.data(today)?.money.bills;
        let bill = bills
            .iter()
            .find(|known| known.reference == bill && known.next == due)
            .cloned()
            .ok_or_else(|| LifeError::new("This payment is already done"))?;
        let next = bill.after_payment().strftime("%-d %B %Y");
        desk.save(action::pay(&bill, today), format!("Paid {}, next on {next}", bill.title))
    }

    pub fn put_item(&self, item: String, shelf: Shelf, today: Date) -> Answered {
        let mut desk = self.desk();
        let items = &desk.data(today)?.library.items;
        let item = items
            .iter()
            .find(|known| known.reference == item)
            .cloned()
            .ok_or_else(|| LifeError::new("This is no longer in the library"))?;
        if item.state == shelf.into() {
            return Err(LifeError::new(format!("{} is already there", item.title)));
        }
        let verb = match shelf {
            Shelf::Want => "Back on the list",
            Shelf::Now => "Started",
            Shelf::Done => "Finished",
        };
        desk.save(vec![action::put_item(&item, shelf.into(), today)], format!("{verb}: {}", item.title))
    }

    pub fn measure(&self, values: Vec<Measured>, today: Date) -> Answered {
        let mut desk = self.desk();
        let known = &desk.data(today)?.known;
        let mut changes = Vec::new();
        let mut said = Vec::new();
        for Measured { name, value } in values.iter().filter(|measured| !measured.value.trim().is_empty()) {
            let line = format!("{name} {}", value.trim());
            let on_health = Target { day: Some(today), is_about_health: true, ..Target::default() };
            let capture = parse_into(&line, &on_health, today, known)
                .filter(|capture| capture.kind == CaptureKind::Measure)
                .ok_or_else(|| LifeError::new(format!("{} is not a number for {name}", value.trim())))?;
            changes.extend(capture.changes);
            said.push(capture.summary);
        }
        if changes.is_empty() {
            return Err(LifeError::new("Type at least one measurement"));
        }
        desk.save(changes, format!("Added {}", said.join(", ")))
    }

    pub fn write_review(&self, week: Date, went_well: String, change: String, focus: String) -> Answered {
        let answers = [one_line(&went_well), one_line(&change), one_line(&focus)];
        if answers.iter().all(String::is_empty) {
            return Err(LifeError::new("Answer at least one question"));
        }
        let [went_well, change, focus] =
            answers.map(|answer| if answer.is_empty() { Value::Null } else { Value::from(answer) });
        let mut fields = fields! { "week": week };
        fields.extend(fields! { "went_well": went_well, "change": change, "focus": focus });
        self.desk().save(vec![Change::create("review", fields)], "Saved your week".to_owned())
    }

    pub fn undo(&self, change: Option<String>) -> Answered {
        let mut desk = self.desk();
        desk.seen = None;
        let reverted = desk.store.undo_if(Author::Me, |store| is_still_last(change, store.undo_word()))?;
        let reverted = reverted.ok_or_else(|| LifeError::new("Nothing to undo"))?;
        let back = desk.store.redo_word().map_or(StepBack::Nothing, |change| StepBack::Redo { change });
        Ok(Said { text: told(UNDONE, &reverted), back })
    }

    pub fn redo(&self, change: String) -> Answered {
        let mut desk = self.desk();
        desk.seen = None;
        let reverted =
            desk.store.redo_if(Author::Me, |store| is_still_last(Some(change), store.redo_word()))?;
        let reverted = reverted.ok_or_else(|| LifeError::new("Nothing to redo"))?;
        Ok(Said { text: told("Redone", &reverted), back: desk.undo_of_the_last_change() })
    }

    pub fn waiting(&self, laptop: Laptop, today: Date) -> Result<Vec<String>, LifeError> {
        let mut desk = self.desk();
        desk.data(today)?;
        let known = laptop.has.and_then(|stamp| stamp.parse().ok());
        let unsent = desk.store.changes_after(known.as_ref());
        let told = unsent.iter().map(|unsent| match unsent.is_undo {
            true => told(UNDONE, &unsent.change),
            false => capitalized(&subject_of(&unsent.change)),
        });
        Ok(told.collect())
    }

    pub fn reminder(&self, today: Date) -> Result<Option<Reminder>, LifeError> {
        let mut desk = self.desk();
        let needs = desk.data(today)?.needs.iter().filter(|need| need.deserves_notification());
        let lines: Vec<String> = needs.map(|need| need.text.clone()).collect();
        Ok((!lines.is_empty()).then_some(Reminder { lines }))
    }
}
