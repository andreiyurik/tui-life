use crate::birth::{ASKED, Birth, BirthQuestion, Born};
use crate::moment::{Moment, NowPage, PlaceFound, Sky};
use crate::panel::{DayPage, Panel, Shelf};
use crate::typing::{Understanding, is_unfinished_command, understand, whole};
use jiff::Zoned;
use jiff::civil::Date;
use life_core::action;
use life_core::big_goal::{BIG_GOAL, BigGoal, Draft, Question, finish_milestone};
use life_core::capture::{CaptureKind, Target, parse_for, parse_into, refusal};
use life_core::event::Value;
use life_core::health::Alarm;
use life_core::journal::Journal;
use life_core::money::capitalized;
use life_core::place::{Cities, NOTHING_FOUND, Place};
use life_core::store::Reverted;
use life_core::today::{Entry, find_entry};
use life_core::{Author, Change, Snapshot, Store, demo, fields, habit, one_thing};
use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

#[derive(Debug, PartialEq, uniffi::Error)]
pub enum LifeError {
    Refused { reason: String },
}

impl LifeError {
    fn new(reason: impl fmt::Display) -> Self {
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

const NEEDS_A_NAME: &str = "A name with a letter or a digit is enough";

type Said = Result<String, LifeError>;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Measured {
    pub name: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Reminder {
    pub lines: Vec<String>,
}

struct Desk {
    store: Store,
    today: Date,
    seen: Option<(Date, Snapshot)>,
    state: PathBuf,
    sky: Sky,
    draft: Draft,
}

impl Desk {
    fn data(&mut self, today: Date) -> Result<&Snapshot, LifeError> {
        self.today = today;
        let is_current = !self.store.refresh()? && self.seen.as_ref().is_some_and(|(day, _)| *day == today);
        if !is_current {
            self.seen = None;
        }
        let Self { store, seen, .. } = self;
        Ok(&seen.get_or_insert_with(|| (today, Snapshot::of(store, today, today))).1)
    }

    fn save(&mut self, changes: Vec<Change>) -> Result<(), LifeError> {
        self.store.commit(Author::Me, changes)?;
        self.seen = None;
        Ok(())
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

    fn told(&self, verb: &str, reverted: &Reverted) -> String {
        let owner = reverted.text.split('/').next().unwrap_or_default();
        let subject = match reverted.kind.as_str() {
            "measure" | "balance" => capitalized(owner),
            "review" => "your week".to_owned(),
            _ => reverted.text.clone(),
        };
        match reverted.count {
            0 | 1 => format!("{verb}: {subject}"),
            count => format!("{verb}: {subject} and {} more", count - 1),
        }
    }
}

#[derive(uniffi::Object)]
pub struct Life {
    desk: Mutex<Desk>,
}

impl Life {
    fn desk(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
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

    pub fn panel(&self, today: Date) -> Result<Panel, LifeError> {
        let mut desk = self.desk();
        desk.data(today)?;
        let (unreadable, is_empty) = (desk.store.issues().len(), desk.store.event_count() == 0);
        Ok(Panel::of(desk.data(today)?, unreadable, is_empty))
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

    pub fn choose_place(&self, typed: String) -> Said {
        let mut desk = self.desk();
        let found = desk.sky.cities.find(&typed).into_iter().next();
        let place = found.map(|found| found.place).ok_or_else(|| LifeError::new(NOTHING_FOUND))?;
        Place::keep(&desk.state, Some(&place))?;
        let said = format!("Sun times for {place}");
        desk.sky.typed = Some(place);
        Ok(said)
    }

    pub fn choose_one_thing(&self, reference: String, today: Date) -> Said {
        let mut desk = self.desk();
        let main = desk.data(today)?.today.main_thing().filter(|main| main.is_open_task());
        let before = main.map(|main| main.reference.clone()).filter(|main| *main != reference);
        let entry = desk.entry(&reference)?;
        let mut changes = one_thing::choose(&entry, today, today);
        changes.extend(before.map(|main| Change::set("entry", main, fields! { "top": false })));
        desk.save(changes)?;
        Ok(format!("The one thing: {}", entry.text))
    }

    pub fn finish_milestone(&self, goal: String, milestone: String, today: Date) -> Said {
        let mut desk = self.desk();
        let goal = desk.big_goal(&goal, today)?;
        let milestone = goal
            .milestones
            .iter()
            .find(|known| known.reference == milestone && !known.is_passed_by_itself)
            .ok_or_else(|| LifeError::new("The number passes this one by itself"))?;
        desk.save(vec![finish_milestone(milestone, !milestone.is_done)])?;
        Ok(format!("{}: {}", if milestone.is_done { "Open again" } else { "Passed" }, milestone.title))
    }

    pub fn add_step(&self, goal: String, text: String, today: Date) -> Said {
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
        desk.save(steps.changes)?;
        Ok(match steps.go_elsewhere {
            true => format!("Added, in a list that does not lead to {}", goal.title),
            false => format!("Next step: {}", capture.summary),
        })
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

    pub fn go_back_in_birth(&self, today: Date) -> Result<Option<Birth>, LifeError> {
        let mut desk = self.desk();
        let Some(before) = desk.draft.at.before(&ASKED) else {
            desk.draft.keep_in(&desk.state)?;
            return Ok(None);
        };
        desk.draft.go_to(before);
        desk.draft.keep_in(&desk.state)?;
        desk.birth(today).map(Some)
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
        desk.save(changes)?;
        desk.draft = Draft::default();
        Draft::forget_in(&desk.state)?;
        let title = desk.big_goal(&goal, today)?.title;
        Ok(Born { goal, said: format!("New goal: {title}") })
    }

    pub fn understand(&self, text: String, planned: Date, today: Date) -> Result<Understanding, LifeError> {
        let mut desk = self.desk();
        Ok(understand(&text, planned, today, &desk.data(today)?.known))
    }

    pub fn add(&self, text: String, planned: Date, today: Date) -> Said {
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
        desk.save(capture.changes)?;
        Ok(said)
    }

    pub fn finish_or_reopen(&self, reference: String, today: Date) -> Said {
        let mut desk = self.desk();
        desk.data(today)?;
        let entry = desk.entry(&reference)?;
        let changes = action::finish_or_reopen(&entry, today);
        if changes.is_empty() && action::is_too_early(&entry, today) {
            return Err(LifeError::new("This one can be finished on its day"));
        }
        if changes.is_empty() {
            return Err(LifeError::new("A note has nothing to finish"));
        }
        let is_done = entry.state == life_core::today::EntryState::Done;
        desk.save(changes)?;
        Ok(format!("{}: {}", if is_done { "Open again" } else { "Finished" }, entry.text))
    }

    pub fn finish_leftover(&self, reference: String, today: Date) -> Said {
        let mut desk = self.desk();
        desk.data(today)?;
        let entry = desk.entry(&reference)?;
        desk.save(action::finish_leftover(&entry, today))?;
        Ok(format!("Finished: {}", entry.text))
    }

    pub fn move_entry(&self, reference: String, day: Date, today: Date) -> Said {
        let mut desk = self.desk();
        desk.data(today)?;
        let when = match day {
            _ if day == today => "today".to_owned(),
            _ if today.tomorrow().is_ok_and(|tomorrow| tomorrow == day) => "tomorrow".to_owned(),
            _ if day.year() != today.year() => day.strftime("%A %-d %B %Y").to_string(),
            _ => day.strftime("%A %-d %B").to_string(),
        };
        let entry = desk.entry(&reference)?;
        desk.save(action::move_this_one(&entry, day, today))?;
        Ok(format!("Moved to {when}: {}", entry.text))
    }

    pub fn rename_entry(&self, reference: String, text: String) -> Said {
        let mut desk = self.desk();
        let text = one_line(&text);
        if text.is_empty() {
            return Err(LifeError::new("The text is empty"));
        }
        desk.entry(&reference)?;
        desk.save(vec![Change::set("entry", &reference, fields! { "text": text })])?;
        Ok(format!("Saved: {text}"))
    }

    pub fn drop_entry(&self, reference: String) -> Said {
        let mut desk = self.desk();
        let entry = desk.entry(&reference)?;
        let changes = action::let_go(&desk.store, &entry);
        desk.save(changes)?;
        Ok(format!("Dropped: {}", entry.text))
    }

    pub fn check_or_uncheck(&self, habit: String, today: Date) -> Said {
        let mut desk = self.desk();
        let habits = &desk.data(today)?.today.habits;
        let habit = habits
            .iter()
            .find(|known| known.reference == habit)
            .cloned()
            .ok_or_else(|| LifeError::new("This habit is no longer here"))?;
        let changes = action::check_or_uncheck(&desk.store, &habit, today);
        if changes.is_empty() {
            return Ok(format!("Done with focus time: {}", habit.title));
        }
        desk.save(changes)?;
        Ok(format!("{}: {}", if habit.done_today { "Not done today" } else { "Done today" }, habit.title))
    }

    pub fn press_habit(&self, habit: String, today: Date) -> Said {
        let mut desk = self.desk();
        let find = |data: &Snapshot| data.today.habit(&habit).cloned();
        let gone = || LifeError::new("This habit is no longer here");
        let pressed = find(desk.data(today)?).ok_or_else(gone)?;
        let changes = habit::press(&desk.store, &pressed, today);
        if changes.is_empty() {
            return Ok(format!("Done with focus time: {}", pressed.title));
        }
        desk.save(changes)?;
        let now = find(desk.data(today)?).ok_or_else(gone)?;
        Ok(match now.progress_on(today) {
            Some(progress) => format!("{}: {progress}", now.title),
            None => format!("{}: {}", if now.done_today { "Done" } else { "Not done" }, now.title),
        })
    }

    pub fn reach_goal(&self, goal: String, today: Date) -> Said {
        let mut desk = self.desk();
        let goals = &desk.data(today)?.today.goals;
        let title = goals
            .iter()
            .find(|known| known.reference == goal && known.is_reached())
            .map(|known| known.title.clone())
            .ok_or_else(|| LifeError::new("This goal is not reached yet"))?;
        desk.save(vec![Change::set("goal", goal, fields! { "state": "reached" })])?;
        Ok(format!("Reached: {title}. Well done"))
    }

    pub fn pay(&self, bill: String, due: Date, today: Date) -> Said {
        let mut desk = self.desk();
        let bills = &desk.data(today)?.money.bills;
        let bill = bills
            .iter()
            .find(|known| known.reference == bill && known.next == due)
            .cloned()
            .ok_or_else(|| LifeError::new("This payment is already done"))?;
        desk.save(action::pay(&bill, today))?;
        Ok(format!("Paid {}, next on {}", bill.title, bill.after_payment().strftime("%-d %B %Y")))
    }

    pub fn put_item(&self, item: String, shelf: Shelf, today: Date) -> Said {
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
        desk.save(vec![action::put_item(&item, shelf.into(), today)])?;
        let verb = match shelf {
            Shelf::Want => "Back on the list",
            Shelf::Now => "Started",
            Shelf::Done => "Finished",
        };
        Ok(format!("{verb}: {}", item.title))
    }

    pub fn measure(&self, values: Vec<Measured>, today: Date) -> Said {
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
        desk.save(changes)?;
        Ok(format!("Added {}", said.join(", ")))
    }

    pub fn write_review(
        &self,
        week: Date,
        went_well: String,
        change: String,
        focus: String,
    ) -> Result<String, LifeError> {
        let answers = [one_line(&went_well), one_line(&change), one_line(&focus)];
        if answers.iter().all(String::is_empty) {
            return Err(LifeError::new("Answer at least one question"));
        }
        let [went_well, change, focus] =
            answers.map(|answer| if answer.is_empty() { Value::Null } else { Value::from(answer) });
        let mut fields = fields! { "week": week };
        fields.extend(fields! { "went_well": went_well, "change": change, "focus": focus });
        self.desk().save(vec![Change::create("review", fields)])?;
        Ok("Saved your week".to_owned())
    }

    pub fn undo(&self) -> Result<Option<String>, LifeError> {
        let mut desk = self.desk();
        desk.seen = None;
        let reverted = desk.store.undo(Author::Me)?;
        Ok(reverted.map(|reverted| desk.told("Undone", &reverted)))
    }

    pub fn redo(&self) -> Result<Option<String>, LifeError> {
        let mut desk = self.desk();
        desk.seen = None;
        let reverted = desk.store.redo(Author::Me)?;
        Ok(reverted.map(|reverted| desk.told("Redone", &reverted)))
    }

    pub fn reminder(&self, today: Date) -> Result<Option<Reminder>, LifeError> {
        let mut desk = self.desk();
        let needs = desk.data(today)?.needs.iter().filter(|need| need.deserves_notification());
        let lines: Vec<String> = needs.map(|need| need.text.clone()).collect();
        Ok((!lines.is_empty()).then_some(Reminder { lines }))
    }
}
