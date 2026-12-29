use crate::panel::{DayPage, Panel, Shelf};
use crate::typing::{Understanding, is_unfinished_command, understand, whole};
use jiff::Zoned;
use jiff::civil::Date;
use life_core::action;
use life_core::capture::{CaptureKind, Target, parse_for, parse_into, refusal};
use life_core::event::Value;
use life_core::health::Alarm;
use life_core::journal::Journal;
use life_core::money::capitalized;
use life_core::store::Reverted;
use life_core::today::{Entry, find_entry};
use life_core::{Author, Change, Snapshot, Store, demo, fields};
use std::fmt;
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
        Ok(Arc::new(Self { desk: Mutex::new(Desk { store, today: Zoned::now().date(), seen: None }) }))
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

    pub fn day(&self, day: Date, today: Date) -> Result<DayPage, LifeError> {
        let mut desk = self.desk();
        desk.data(today)?;
        let journal = Journal::of(&desk.store, day, today);
        Ok(DayPage::of(day, &journal.entries, desk.data(today)?))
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
