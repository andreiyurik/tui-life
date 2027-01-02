use crate::life::{Answered, Life, LifeError, Said, told_as_added};
use crate::link::{Link, LinkError};
use crate::moment::Moment;
use crate::typing::{Suggested, example_for, is_unfinished_command, suggestions};
use jiff::Timestamp;
use jiff::civil::Date;
use life_core::Change;
use life_core::action::one_star_a_day;
use life_core::capture::{
    Capture, CaptureKind, parse_for, task_as_written, understood_where_all_is_shown, without_the_last_dot,
};
use life_core::store::Store;
use life_sync::{Device, Error, OpenPost};
use life_tools::before_and_after::{
    self as shown, BeforeAndAfter, Length, answers_to, question_about, sums_together, told_as_declined,
};
use life_tools::describe::before_and_after;
use life_tools::errands::pocket::{Kept, Pocket};
use life_tools::errands::{self, Answered as Told, Hold, Stage};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

const KEPT_AS_A_TASK: &str = "Kept as a task";
const A_TASK_COMES: &str = "It becomes a task once the laptop has let it go";
const NOT_ANY_MORE: &str = "This request is no longer here";
const STILL_WITH_THE_LAPTOP: &str = "The laptop may still be doing this. Take it back first";
const STOP_IT_FIRST: &str = "Your laptop is still working on this. Stop it first";
const CHANGED_MEANWHILE: &str = "It changed while you looked. This is how it is now";

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct RowShown {
    pub quiet: String,
    pub told: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct ChangeShown {
    pub name: String,
    pub rows: Vec<RowShown>,
    pub is_deleted: bool,
}

impl ChangeShown {
    fn of(change: &BeforeAndAfter) -> Self {
        let whole = change.in_two_columns(Length::Whole);
        let rows = whole.rows.into_iter().map(|row| RowShown { quiet: row.quiet, told: row.told });
        Self { name: whole.name, rows: rows.collect(), is_deleted: change.does == shown::Does::Deletes }
    }

    fn all(changes: &[BeforeAndAfter]) -> Vec<Self> {
        changes.iter().map(Self::of).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CameFrom {
    Write,
    Speak,
    Voice,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Reading {
    pub understood: Option<Vec<ChangeShown>>,
    pub is_a_plain_task: bool,
    pub kind: String,
    pub is_unfinished: bool,
    pub has_several_sums: bool,
    pub hint: Option<String>,
    pub suggestions: Vec<Suggested>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum CardState {
    Open,
    YesIsOnItsWay,
    NoIsOnItsWay,
    Saved,
    Refused,
    ReplacedByANewerOne,
    Failed,
    Unknown,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct CardToAnswer {
    pub card: String,
    pub question: String,
    pub yes: String,
    pub no: String,
    pub changes: Vec<ChangeShown>,
    pub sums_together: Option<String>,
    pub state: CardState,
    pub problem: String,
    pub declined: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Enum)]
pub enum RequestState {
    WaitsForTheLaptop,
    WaitsForLifeToOpen,
    WaitsForItsTurn,
    NobodyIsChosen,
    LimitOfTheDay { most: Option<i32> },
    GoesElsewhere { goes: String },
    WaitsForSomethingNew,
    Working,
    WaitsForYourYes,
    Stopping,
    Done,
    Failed,
    Stopped,
    CutOff,
    TooOld,
    LeftWithAnotherLaptop,
    Lost,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, uniffi::Enum)]
pub enum UndoState {
    Nothing,
    StillComing,
    Undo,
    Redo,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct AskedLine {
    pub id: String,
    pub words: String,
    pub said_at: String,
    pub planned: Option<Date>,
    pub state: RequestState,
    pub answer: String,
    pub looked: i32,
    pub saved: Vec<ChangeShown>,
    pub facts: Vec<String>,
    pub cards: Vec<CardToAnswer>,
    pub problem: String,
    pub undo: UndoState,
    pub is_undo_on_its_way: bool,
    pub becomes_a_task: bool,
    pub may_hide: bool,
    pub may_take_back: bool,
    pub may_ask_again: bool,
    pub may_keep_as_task: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Destination {
    pub laptop: String,
    pub is_open: bool,
    pub who: Option<String>,
    pub goes: String,
    pub has_note: bool,
    pub used_today: i32,
    pub most_a_day: Option<i32>,
}

struct Understood {
    capture: Capture,
    changes: Vec<Change>,
    shown: Vec<BeforeAndAfter>,
    is_a_plain_task: bool,
}

#[derive(uniffi::Object)]
pub struct Assistant {
    life: Arc<Life>,
    link: Arc<Link>,
    pocket: Pocket,
    held: Mutex<Option<Arc<OpenPost>>>,
    times_left: AtomicU64,
}

fn as_written(words: &str, came_from: CameFrom) -> &str {
    if came_from == CameFrom::Voice { without_the_last_dot(words) } else { words }
}

fn numbers_in(words: &str) -> usize {
    words.split_whitespace().filter(|word| word.contains(|letter: char| letter.is_ascii_digit())).count()
}

#[uniffi::export]
pub fn new_id_of_a_request() -> String {
    errands::new_id()
}

fn smaller(number: u32) -> i32 {
    i32::try_from(number).unwrap_or(i32::MAX)
}

fn card_of(kept: &Kept, card: &errands::CardShown) -> CardToAnswer {
    let (yes, no) = answers_to(&card.shown);
    let state = match card.state {
        errands::CardState::Open => match kept.decisions.get(&card.fingerprint) {
            Some(true) => CardState::YesIsOnItsWay,
            Some(false) => CardState::NoIsOnItsWay,
            None if kept.is_on_the_way_to_be_a_task() => CardState::NoIsOnItsWay,
            None => CardState::Open,
        },
        errands::CardState::Saved => CardState::Saved,
        errands::CardState::Refused => CardState::Refused,
        errands::CardState::Replaced => CardState::ReplacedByANewerOne,
        errands::CardState::Failed => CardState::Failed,
        errands::CardState::Unknown => CardState::Unknown,
    };
    CardToAnswer {
        card: card.fingerprint.clone(),
        question: question_about(&card.shown),
        yes: yes.to_owned(),
        no: no.to_owned(),
        changes: ChangeShown::all(&card.shown),
        sums_together: sums_together(&card.shown),
        state,
        problem: card.problem.clone(),
        declined: told_as_declined(&card.shown),
    }
}

fn tasks(words: &str, day: Date) -> Vec<Change> {
    let lines = words.lines().map(str::trim).filter(|line| !line.is_empty());
    lines.flat_map(|line| task_as_written(line, day).changes).collect()
}

fn is_one_line_without_a_number(words: &str) -> bool {
    !words.trim().is_empty() && words.trim().lines().count() == 1 && numbers_in(words) == 0
}

impl Assistant {
    fn laptop(&self) -> Result<Option<String>, LinkError> {
        Ok(self.link.device()?.map(|device| device.id.to_string()))
    }

    fn goes(&self, laptop: Option<&str>) -> String {
        let standing = laptop.and_then(|laptop| self.pocket.standing(laptop));
        standing.map(|standing| standing.goes).unwrap_or_default()
    }

    fn state_of(&self, kept: &Kept, laptop: Option<&str>, now: Timestamp) -> RequestState {
        let standing = laptop.and_then(|laptop| self.pocket.standing(laptop)).unwrap_or_default();
        let last = kept.last.as_ref();
        match kept.stage() {
            _ if kept.is_too_old(now) => RequestState::TooOld,
            _ if kept.is_left_with_another(laptop) => RequestState::LeftWithAnotherLaptop,
            _ if kept.is_lost => RequestState::Lost,
            _ if kept.waits_for_a_yes() => RequestState::WaitsForYourYes,
            _ if kept.is_stopping => RequestState::Stopping,
            _ if kept.is_on_the_way_to_be_a_task() && !kept.is_over() => RequestState::Stopping,
            None => RequestState::WaitsForTheLaptop,
            Some(Stage::Waiting) => match last.and_then(|last| last.hold) {
                _ if !standing.is_open => RequestState::WaitsForLifeToOpen,
                Some(Hold::NobodyChosen) => RequestState::NobodyIsChosen,
                Some(Hold::LimitOfTheDay) => {
                    RequestState::LimitOfTheDay { most: standing.most_a_day.map(smaller) }
                }
                Some(Hold::GoesElsewhere) if kept.agreed.is_none() => RequestState::GoesElsewhere {
                    goes: last.map(|last| last.goes.clone()).unwrap_or_default(),
                },
                Some(Hold::Unknown) => RequestState::WaitsForSomethingNew,
                Some(Hold::GoesElsewhere) | None => RequestState::WaitsForItsTurn,
            },
            Some(Stage::Working) => RequestState::Working,
            Some(Stage::Done) => RequestState::Done,
            Some(Stage::Failed) => RequestState::Failed,
            Some(Stage::Stopped) => RequestState::Stopped,
            Some(Stage::CutOff) => RequestState::CutOff,
            Some(Stage::Gone) => RequestState::TooOld,
            Some(Stage::Unknown) => RequestState::WaitsForSomethingNew,
        }
    }

    fn line(&self, kept: Kept, store: &Store, device: Option<&Device>, now: Timestamp) -> AskedLine {
        let laptop = device.map(|device| device.id.to_string());
        let laptop = laptop.as_deref();
        let state = self.state_of(&kept, laptop, now);
        let told = kept.last.clone().unwrap_or_else(|| Told { id: kept.asked.id.clone(), ..Told::default() });
        let has_saved =
            !told.saved.is_empty() || told.cards.iter().any(|card| card.state == errands::CardState::Saved);
        let undo = match () {
            () if store.has_saved_for(&told.id) => UndoState::Undo,
            () if store.has_taken_back_for(&told.id) => UndoState::Redo,
            () if has_saved => UndoState::StillComing,
            () => UndoState::Nothing,
        };
        let is_untouched = undo == UndoState::Nothing && told.facts.is_empty();
        let is_answered_first = matches!(state, RequestState::Stopping | RequestState::WaitsForYourYes);
        let may_be_stopped = !kept.is_over() && !kept.is_stopping && !kept.is_lost && !kept.is_too_old(now);
        let may_take_back = may_be_stopped && !is_answered_first;
        let may_keep_as_task =
            matches!(state, RequestState::WaitsForTheLaptop | RequestState::WaitsForLifeToOpen)
                || kept.may_be_kept_as_a_task(laptop, now);
        AskedLine {
            planned: kept.asked.planned,
            said_at: kept.asked.said_at.strftime("%Y-%m-%dT%H:%M").to_string(),
            state,
            answer: told.text,
            looked: smaller(told.looked),
            saved: ChangeShown::all(&told.saved),
            facts: told.facts,
            cards: kept.last.iter().flat_map(|last| &last.cards).map(|card| card_of(&kept, card)).collect(),
            problem: told.problem,
            undo,
            is_undo_on_its_way: device
                .is_some_and(|device| store.has_a_step_back_after(&told.id, device.has.as_ref())),
            becomes_a_task: kept.is_on_the_way_to_be_a_task(),
            may_hide: !may_take_back && !is_answered_first,
            may_take_back,
            may_ask_again: kept.may_be_asked_again(laptop, now),
            may_keep_as_task: is_untouched && may_keep_as_task,
            words: kept.asked.words,
            id: told.id,
        }
    }

    fn step_through(&self, id: &str, is_done_again: bool) -> Answered {
        let kept = self.pocket.find(id)?.ok_or_else(|| LifeError::new(NOT_ANY_MORE))?;
        if kept.stage() == Some(Stage::Working) {
            return Err(LifeError::new(STOP_IT_FIRST));
        }
        let store = &mut self.life.desk().store;
        let back = if is_done_again { store.redo_said(id)? } else { store.undo_said(id)? };
        Ok(Said::without_a_change(back.told()))
    }

    fn understood(
        &self,
        words: &str,
        came_from: CameFrom,
        planned: Date,
        today: Date,
    ) -> Result<Option<Understood>, LifeError> {
        let words = as_written(words, came_from);
        if is_unfinished_command(words) {
            return Ok(None);
        }
        let mut desk = self.life.desk();
        let known = &desk.data(today)?.known;
        let may_be_a_plain_task = came_from == CameFrom::Write && is_one_line_without_a_number(words);
        let plain = may_be_a_plain_task.then(|| task_as_written(words.trim(), planned));
        let capture = understood_where_all_is_shown(words, planned, today, known);
        let Some(capture) = capture.or_else(|| plain.clone()) else { return Ok(None) };
        let changes = one_star_a_day(&desk.store, capture.changes.clone(), today);
        let shown = before_and_after(&changes, &desk.store);
        let is_a_plain_task =
            plain.is_some_and(|plain| before_and_after(&plain.changes, &desk.store) == shown);
        Ok(Some(Understood { capture, changes, shown, is_a_plain_task }))
    }

    fn keep_what_the_laptop_let_go(&self, today: Date) -> Result<(), LifeError> {
        for kept in self.pocket.all()?.iter().filter(|kept| kept.is_on_the_way_to_be_a_task()) {
            self.keep_as_task(kept.asked.id.clone(), today)?;
        }
        Ok(())
    }
}

#[uniffi::export]
impl Assistant {
    #[uniffi::constructor]
    pub fn of(life: Arc<Life>, link: Arc<Link>) -> Arc<Self> {
        let pocket = link.pocket.clone();
        Arc::new(Self { life, link, pocket, held: Mutex::default(), times_left: AtomicU64::new(0) })
    }

    pub fn understand(
        &self,
        words: String,
        came_from: CameFrom,
        planned: Date,
        today: Date,
    ) -> Result<Reading, LifeError> {
        let understood = self.understood(&words, came_from, planned, today)?;
        let words = as_written(&words, came_from);
        let mut desk = self.life.desk();
        let known = &desk.data(today)?.known;
        let guessed = parse_for(words, planned, today, known).map(|capture| capture.kind);
        let kind = understood.as_ref().map(|understood| understood.capture.kind).or(guessed);
        let is_about_money = matches!(kind, Some(CaptureKind::Expense | CaptureKind::Income));
        Ok(Reading {
            is_unfinished: is_unfinished_command(words),
            has_several_sums: understood.is_none() && is_about_money && numbers_in(words) > 1,
            kind: kind.map(|kind| kind.name().to_owned()).unwrap_or_default(),
            hint: example_for(words, guessed),
            suggestions: suggestions(words, today, known),
            is_a_plain_task: understood.as_ref().is_some_and(|understood| understood.is_a_plain_task),
            understood: understood.map(|understood| ChangeShown::all(&understood.shown)),
        })
    }

    pub fn save_as_understood(
        &self,
        words: String,
        came_from: CameFrom,
        planned: Date,
        seen: Vec<ChangeShown>,
        today: Date,
    ) -> Answered {
        let understood = self.understood(&words, came_from, planned, today)?;
        let Understood { capture, changes, shown, .. } =
            understood.ok_or_else(|| LifeError::new(CHANGED_MEANWHILE))?;
        if ChangeShown::all(&shown) != seen {
            return Err(LifeError::new(CHANGED_MEANWHILE));
        }
        self.life.desk().save_for(Some(&errands::new_id()), changes, told_as_added(&capture, today))
    }

    pub fn save_as_a_task(&self, words: String, planned: Date) -> Answered {
        let changes = tasks(&words, planned);
        self.life.desk().save_for(Some(&errands::new_id()), changes, KEPT_AS_A_TASK.to_owned())
    }

    pub fn has_asked(&self, id: String, words: String) -> Result<bool, LifeError> {
        Ok(self.pocket.has_asked(&id, &words)?)
    }

    pub fn destination(&self) -> Result<Option<Destination>, LinkError> {
        let Some(device) = self.link.device()? else { return Ok(None) };
        let standing = self.pocket.standing(&device.id.to_string()).unwrap_or_default();
        Ok(Some(Destination {
            laptop: device.name,
            is_open: standing.is_open,
            who: standing.who,
            goes: standing.goes,
            has_note: standing.has_note,
            used_today: smaller(standing.used_today),
            most_a_day: standing.most_a_day.map(smaller),
        }))
    }

    pub fn ask(
        &self,
        id: String,
        words: String,
        planned: Option<Date>,
        goes: String,
        moment: Moment,
    ) -> Result<(), LifeError> {
        let said_at = Timestamp::now().to_zoned(moment.zone());
        Ok(self.pocket.ask(errands::Asked { id, words, said_at, goes, planned })?)
    }

    pub fn lines(&self, today: jiff::civil::Date) -> Result<Vec<AskedLine>, LifeError> {
        let device = self.link.device().map_err(LifeError::new)?;
        let now = Timestamp::now();
        self.pocket.tidy(now)?;
        let mut desk = self.life.desk();
        desk.data(today)?;
        let kept = self.pocket.all()?.into_iter().filter(|kept| !kept.is_thrown_away);
        Ok(kept.map(|kept| self.line(kept, &desk.store, device.as_ref(), now)).collect())
    }

    pub fn answer_card(
        &self,
        id: String,
        card: String,
        is_yes: bool,
        saw_whole: bool,
    ) -> Result<bool, LifeError> {
        Ok(self.pocket.decide(&id, &card, is_yes, saw_whole)?)
    }

    pub fn let_it_go_there(&self, id: String, goes: String) -> Result<(), LifeError> {
        Ok(self.pocket.agree_to_go(&id, &goes)?)
    }

    pub fn take_back(&self, id: String) -> Result<(), LifeError> {
        Ok(self.pocket.take_back(&id)?)
    }

    pub fn hide(&self, id: String, is_hidden: bool) -> Result<(), LifeError> {
        let is_here = self.pocket.hide(&id, is_hidden)?;
        is_here.then_some(()).ok_or_else(|| LifeError::new(NOT_ANY_MORE))
    }

    pub fn ask_again(&self, id: String) -> Result<String, LifeError> {
        let laptop = self.laptop().map_err(LifeError::new)?;
        let kept = self.pocket.find(&id)?.ok_or_else(|| LifeError::new(NOT_ANY_MORE))?;
        if !kept.may_be_asked_again(laptop.as_deref(), Timestamp::now()) {
            return Err(LifeError::new(STILL_WITH_THE_LAPTOP));
        }
        let again = self.pocket.ask_again(&id, &self.goes(laptop.as_deref()))?;
        again.ok_or_else(|| LifeError::new(NOT_ANY_MORE))
    }

    pub fn keep_as_task(&self, id: String, today: Date) -> Answered {
        let laptop = self.laptop().map_err(LifeError::new)?;
        let asked = self.pocket.begin_to_keep_as_a_task(&id, laptop.as_deref(), Timestamp::now())?;
        let Some(asked) = asked else {
            let is_on_its_way = self.pocket.find(&id)?.is_some_and(|kept| kept.is_on_the_way_to_be_a_task());
            return match is_on_its_way {
                true => Ok(Said::without_a_change(A_TASK_COMES.to_owned())),
                false => Err(LifeError::new(STILL_WITH_THE_LAPTOP)),
            };
        };
        let mut desk = self.life.desk();
        desk.store.refresh()?;
        let is_kept = desk.store.has_saved_for(&id);
        let changes = if is_kept { Vec::new() } else { tasks(&asked.words, asked.planned.unwrap_or(today)) };
        let said = desk.save_for(Some(&id), changes, KEPT_AS_A_TASK.to_owned())?;
        self.pocket.throw_away(&id)?;
        Ok(said)
    }

    pub fn undo(&self, id: String) -> Answered {
        self.step_through(&id, false)
    }

    pub fn redo(&self, id: String) -> Answered {
        self.step_through(&id, true)
    }

    pub fn talk(&self, waits: bool, today: Date) -> Result<bool, LinkError> {
        let talked = self.talk_with_the_laptop(waits);
        let kept = self.keep_what_the_laptop_let_go(today);
        let has_reached = talked?;
        kept.map(|()| has_reached).map_err(|LifeError::Refused { reason }| LinkError::Broken { reason })
    }

    pub fn leave(&self) {
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        self.times_left.fetch_add(1, Ordering::SeqCst);
        self.pocket.end_a_wait();
        let post = held.take();
        drop(held);
        drop(post);
    }
}

impl Assistant {
    fn talk_with_the_laptop(&self, waits: bool) -> Result<bool, LinkError> {
        let Some(device) = self.link.device()? else {
            self.leave();
            return Ok(false);
        };
        let held = self.held.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let times_left = self.times_left.load(Ordering::SeqCst);
        let post = held.map_or_else(|| self.link.post(), Ok)?;
        let talked = post.wait_for(async |post| post.talk(&device, &self.pocket, waits).await);
        let mut held = self.held.lock().unwrap_or_else(PoisonError::into_inner);
        let keeps = waits && talked.is_ok() && times_left == self.times_left.load(Ordering::SeqCst);
        *held = keeps.then_some(post);
        drop(held);
        match talked {
            Ok(()) => Ok(true),
            Err(Error::Forgotten(_)) => Ok(false),
            Err(error) => Err(error.into()),
        }
    }
}
