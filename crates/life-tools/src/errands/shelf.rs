use super::card::Card;
use super::{
    Answered, Asked, CardState, Carried, Hold, KEPT_FOR, MOST_WAITING, Stage, Standing, Told, is_an_id,
    is_too_long,
};
use crate::before_and_after::BeforeAndAfter;
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use life_core::location::{locked, private_folder, read_private, remove_if_there, write_private};
use life_core::{Change, Error, Result};
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

const LOCK: &str = ".lock";
const SEAT: &str = ".answering";
const VERSION: &str = ".version";
const STANDING: &str = ".standing";
const ROOT: &str = ".root";
const ENDING: &str = ".json";
const AN_ID_IS_KEPT_FOR: SignedDuration = SignedDuration::from_hours(37 * 24);
const FARTHEST_AHEAD: SignedDuration = SignedDuration::from_hours(24);
const ENOUGH_BYTES_AT_ONCE: usize = 1024 * 1024;
const MOST_BYTES_OF_ONE_PART: usize = 512 * 1024;
const MOST_CARDS: usize = 20;
const MOST_FACTS: usize = 50;
const MORE_WAS_SAVED: &str = "More was saved than fits here: see it on the laptop";
const MOST_KEPT: usize = 1_000;
const TOO_LONG: &str = "This is too long for one request. Say it in parts";
const TOO_MANY: &str = "Too many requests wait on the laptop already";
const CLOCK_AHEAD: &str =
    "The clock of the phone is more than a day ahead of the laptop. Check the date on both";
const NOT_READABLE: &str = "The laptop could not read this request any more";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Errand {
    pub asked: Asked,
    pub from: String,
    pub received: Timestamp,
    pub stage: Stage,
    #[serde(default)]
    pub begun_on: Option<Date>,
    #[serde(default)]
    pub with: String,
    #[serde(default)]
    pub hold: Option<Hold>,
    #[serde(default)]
    pub goes: String,
    #[serde(default)]
    pub text: String,
    #[serde(default)]
    pub looked: u32,
    #[serde(default)]
    pub facts: Vec<String>,
    #[serde(default)]
    pub saved: Vec<BeforeAndAfter>,
    #[serde(default)]
    pub cards: Vec<Card>,
    #[serde(default)]
    pub problem: String,
    #[serde(default)]
    pub is_stop_wanted: bool,
    #[serde(default)]
    pub revision: u64,
}

impl Errand {
    fn new(from: &str, asked: Asked, received: Timestamp) -> Self {
        Self {
            asked,
            from: from.to_owned(),
            received,
            stage: Stage::Waiting,
            begun_on: None,
            with: String::new(),
            hold: None,
            goes: String::new(),
            text: String::new(),
            looked: 0,
            facts: Vec::new(),
            saved: Vec::new(),
            cards: Vec::new(),
            problem: String::new(),
            is_stop_wanted: false,
            revision: 1,
        }
    }

    fn stopped_before_it_came(from: &str, id: &str, now: Timestamp) -> Self {
        let said_at = now.to_zoned(jiff::tz::TimeZone::UTC);
        let asked = Asked { id: id.to_owned(), words: String::new(), said_at, goes: String::new() };
        Self { stage: Stage::Stopped, ..Self::new(from, asked, now) }
    }

    pub fn answered(&self) -> Answered {
        Answered {
            id: self.asked.id.clone(),
            revision: self.revision,
            stage: self.stage,
            hold: self.hold.filter(|_| self.stage == Stage::Waiting),
            goes: self.goes.clone(),
            text: self.text.clone(),
            looked: self.looked,
            facts: self.facts.clone(),
            saved: self.saved.clone(),
            cards: self.cards.iter().map(Card::as_shown).collect(),
            problem: self.problem.clone(),
        }
    }

    pub fn ask(&mut self, changes: Vec<Change>, shown: Vec<BeforeAndAfter>) -> bool {
        self.cards.push(Card::new(&self.asked.id, self.cards.len(), changes, shown));
        let fits = self.cards.len() <= MOST_CARDS && fits(&self.cards);
        if !fits {
            self.cards.pop();
        }
        fits
    }

    pub fn note_what_was_saved(&mut self, shown: &[BeforeAndAfter]) {
        let before = self.saved.len();
        self.saved.extend_from_slice(shown);
        if !fits(&self.saved) {
            self.saved.truncate(before);
            self.note(MORE_WAS_SAVED.to_owned());
        }
    }

    pub fn note(&mut self, fact: String) {
        if self.facts.len() < MOST_FACTS && !self.facts.contains(&fact) {
            self.facts.push(fact);
        }
    }

    pub fn refuse_what_is_open(&mut self) {
        let open =
            self.cards.iter_mut().filter(|card| card.state == CardState::Open && card.decision.is_none());
        open.for_each(|card| card.decision = Some(false));
    }

    fn become_gone(&mut self) {
        self.asked.words.clear();
        self.text.clear();
        self.facts.clear();
        self.saved.clear();
        self.cards.clear();
        self.problem.clear();
        self.stage = Stage::Gone;
    }
}

#[derive(Clone, Debug)]
pub struct Shelf {
    folder: PathBuf,
    clock: fn() -> Timestamp,
}

pub struct Seat(#[allow(dead_code)] File);

fn refused(id: &str, problem: &str) -> Answered {
    let problem = problem.to_owned();
    Answered { id: id.to_owned(), stage: Stage::Failed, problem, ..Answered::default() }
}

fn fits(part: &impl Serialize) -> bool {
    serde_json::to_vec(part).is_ok_and(|written| written.len() <= MOST_BYTES_OF_ONE_PART)
}

fn is_a_key(name: &str) -> bool {
    !name.is_empty() && name.bytes().all(|byte| byte.is_ascii_alphanumeric())
}

fn folder_problem(path: &Path) -> impl FnOnce(std::io::Error) -> Error {
    let path = path.to_owned();
    move |source| Error::Io { path, source }
}

impl Shelf {
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), clock: Timestamp::now }
    }

    pub fn with_clock(self, clock: fn() -> Timestamp) -> Self {
        Self { clock, ..self }
    }

    pub fn keep_to(&self, root: &Path) -> Result<()> {
        let _lock = self.lock()?;
        let root = std::path::absolute(root).map_err(folder_problem(root))?;
        write_private(&self.folder, ROOT, &root)
    }

    pub fn belongs_to(&self, root: &Path) -> bool {
        let known: Option<PathBuf> = read_private(&self.folder.join(ROOT)).ok().flatten();
        known.is_some() && known == std::path::absolute(root).ok()
    }

    fn lock(&self) -> Result<File> {
        private_folder(&self.folder)?;
        locked(&self.folder.join(LOCK))
    }

    fn place(&self, from: &str, id: &str) -> Option<PathBuf> {
        (is_a_key(from) && is_an_id(id)).then(|| self.folder.join(from).join(format!("{id}{ENDING}")))
    }

    fn read(&self, from: &str, id: &str) -> Result<Option<Errand>> {
        self.place(from, id).map_or(Ok(None), |path| read_private(&path))
    }

    fn write(&self, errand: &Errand) -> Result<()> {
        let folder = self.folder.join(&errand.from);
        private_folder(&folder)?;
        write_private(&folder, &format!("{}{ENDING}", errand.asked.id), errand)?;
        self.tell_it_changed()
    }

    fn tell_it_changed(&self) -> Result<()> {
        write_private(&self.folder, VERSION, &(self.version() + 1))
    }

    pub fn version(&self) -> u64 {
        read_private(&self.folder.join(VERSION)).ok().flatten().unwrap_or_default()
    }

    fn folders(&self) -> Result<Vec<String>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(folder_problem(&self.folder)(error)),
        };
        let names = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
        Ok(names.filter(|name| is_a_key(name)).collect())
    }

    pub fn all(&self) -> Result<Vec<Errand>> {
        let mut all = Vec::new();
        for from in self.folders()? {
            all.extend(self.all_from(&from)?);
        }
        all.sort_by(|one: &Errand, other| {
            (one.received, &one.asked.said_at, &one.asked.id).cmp(&(
                other.received,
                &other.asked.said_at,
                &other.asked.id,
            ))
        });
        Ok(all)
    }

    fn has_room_for(&self, from: &str) -> bool {
        let kept = fs::read_dir(self.folder.join(from)).map_or(0, Iterator::count);
        kept < MOST_KEPT
    }

    fn all_from(&self, from: &str) -> Result<Vec<Errand>> {
        let folder = self.folder.join(from);
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(error) => return Err(folder_problem(&folder)(error)),
        };
        let names = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
        let ids = names.filter_map(|name| name.strip_suffix(ENDING).map(str::to_owned));
        Ok(ids.filter_map(|id| self.read(from, &id).ok().flatten()).collect())
    }

    pub fn change<T>(
        &self,
        from: &str,
        id: &str,
        change: impl FnOnce(&mut Errand) -> T,
    ) -> Result<Option<T>> {
        let _lock = self.lock()?;
        let Some(mut errand) = self.read(from, id)? else { return Ok(None) };
        let before = errand.clone();
        let told = change(&mut errand);
        if errand != before {
            errand.revision = before.revision + 1;
            self.write(&errand)?;
        }
        Ok(Some(told))
    }

    pub fn take(&self, from: &str, carried: &Carried) -> Result<Vec<Answered>> {
        let _lock = self.lock()?;
        let mut refusals = Vec::new();
        let brings_any = !carried.asked.is_empty();
        let waiting = if brings_any { self.all_from(from)? } else { Vec::new() };
        let mut waiting = waiting.iter().filter(|errand| errand.stage == Stage::Waiting).count();
        for asked in &carried.asked {
            match self.read(from, &asked.id) {
                Ok(Some(_)) => continue,
                Ok(None) => {}
                Err(_) => {
                    refusals.push(Answered { stage: Stage::CutOff, ..refused(&asked.id, NOT_READABLE) });
                    continue;
                }
            }
            let now = (self.clock)();
            let age = now.duration_since(asked.said_at.timestamp());
            let problem = match () {
                () if is_too_long(&asked.words) => Some(TOO_LONG),
                () if age < -FARTHEST_AHEAD => Some(CLOCK_AHEAD),
                () if waiting >= MOST_WAITING || !self.has_room_for(from) => Some(TOO_MANY),
                () => None,
            };
            if let Some(problem) = problem {
                refusals.push(refused(&asked.id, problem));
            } else if age > KEPT_FOR {
                refusals.push(Answered { stage: Stage::Gone, ..refused(&asked.id, "") });
            } else {
                self.write(&Errand::new(from, asked.clone(), now))?;
                waiting += 1;
            }
        }
        for id in &carried.stop {
            self.stop(from, id)?;
        }
        for decision in carried.decisions.iter().filter(|decision| decision.saw_whole || !decision.is_yes) {
            self.alter(from, &decision.id, |errand| {
                let cards = errand.cards.iter_mut();
                let mut open = cards.filter(|card| card.state == CardState::Open && card.decision.is_none());
                if let Some(card) = open.find(|card| card.fingerprint == decision.card) {
                    card.decision = Some(decision.is_yes);
                }
            })?;
        }
        for agreed in &carried.agreed {
            self.alter(from, &agreed.id, |errand| {
                if errand.hold == Some(Hold::GoesElsewhere) && errand.goes == agreed.goes {
                    errand.asked.goes.clone_from(&agreed.goes);
                    errand.hold = None;
                }
            })?;
        }
        Ok(refusals)
    }

    fn alter(&self, from: &str, id: &str, change: impl FnOnce(&mut Errand)) -> Result<()> {
        let Ok(Some(mut errand)) = self.read(from, id) else { return Ok(()) };
        let before = errand.clone();
        change(&mut errand);
        if errand != before {
            errand.revision = before.revision + 1;
            self.write(&errand)?;
        }
        Ok(())
    }

    fn stop(&self, from: &str, id: &str) -> Result<()> {
        if matches!(self.read(from, id), Ok(None)) {
            if !self.has_room_for(from) {
                return Ok(());
            }
            return self.write(&Errand::stopped_before_it_came(from, id, (self.clock)()));
        }
        self.alter(from, id, |errand| match errand.stage {
            Stage::Waiting => errand.stage = Stage::Stopped,
            Stage::Working => errand.is_stop_wanted = true,
            _ => {}
        })
    }

    pub fn told(&self, from: &str, carried: &Carried, refusals: &[Answered]) -> Result<Told> {
        let mut told = Told { standing: self.standing(), ..Told::default() };
        let named = carried.asked.iter().map(|asked| &asked.id);
        let named = named.chain(&carried.stop).filter(|id| !carried.seen.contains_key(*id));
        let mut bytes = 0;
        for (id, seen) in
            named.map(|id| (id, None)).chain(carried.seen.iter().map(|(id, at)| (id, Some(*at))))
        {
            if let Some(refusal) = refusals.iter().find(|refusal| refusal.id == *id) {
                told.answers.push(refusal.clone());
                continue;
            }
            match self.read(from, id) {
                Ok(Some(errand)) if seen == Some(errand.revision) => {}
                Ok(Some(_)) if bytes > ENOUGH_BYTES_AT_ONCE => {}
                Ok(Some(errand)) => {
                    let answered = errand.answered();
                    bytes += serde_json::to_vec(&answered).map_or(0, |written| written.len());
                    told.answers.push(answered);
                }
                Ok(None) => told.unknown.push(id.clone()),
                Err(_) => {}
            }
        }
        Ok(told)
    }

    pub fn put_standing(&self, standing: &Standing) -> Result<()> {
        let _lock = self.lock()?;
        let known: Option<Standing> = read_private(&self.folder.join(STANDING)).ok().flatten();
        if known.as_ref() != Some(standing) {
            write_private(&self.folder, STANDING, standing)?;
            self.tell_it_changed()?;
        }
        Ok(())
    }

    pub fn standing(&self) -> Standing {
        let known: Option<Standing> = read_private(&self.folder.join(STANDING)).ok().flatten();
        Standing { is_open: self.is_somebody_answering(), ..known.unwrap_or_default() }
    }

    fn seat(&self) -> Result<File> {
        let path = self.folder.join(SEAT);
        let options = OpenOptions::new().create(true).write(true).truncate(false).open(&path);
        options.map_err(folder_problem(&path))
    }

    pub fn take_the_seat(&self) -> Result<Option<Seat>> {
        private_folder(&self.folder)?;
        let file = self.seat()?;
        Ok(file.try_lock().is_ok().then_some(Seat(file)))
    }

    fn is_somebody_answering(&self) -> bool {
        File::open(self.folder.join(SEAT)).is_ok_and(|seat| seat.try_lock_shared().is_err())
    }

    pub fn begun_on(&self, day: Date) -> Result<u32> {
        let begun = self.all()?.into_iter().filter(|errand| errand.begun_on == Some(day)).count();
        Ok(u32::try_from(begun).unwrap_or(u32::MAX))
    }

    pub fn forget(&self, from: &str) -> Result<()> {
        if !is_a_key(from) {
            return Ok(());
        }
        let _lock = self.lock()?;
        let folder = self.folder.join(from);
        match fs::remove_dir_all(&folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
            removed => removed.map_err(folder_problem(&folder)).and_then(|()| self.tell_it_changed()),
        }
    }

    pub fn keep_only(&self, is_known: impl Fn(&str) -> bool) -> Result<()> {
        for from in self.folders()?.into_iter().filter(|from| !is_known(from)) {
            self.forget(&from)?;
        }
        Ok(())
    }

    pub fn tidy(&self) -> Result<()> {
        let now = (self.clock)();
        for errand in self.all()? {
            let age = now.duration_since(errand.received);
            if age > AN_ID_IS_KEPT_FOR {
                let _lock = self.lock()?;
                if let Some(path) = self.place(&errand.from, &errand.asked.id) {
                    remove_if_there(&path)?;
                }
            } else if age > KEPT_FOR && errand.stage != Stage::Gone && errand.stage != Stage::Working {
                self.change(&errand.from, &errand.asked.id, Errand::become_gone)?;
            }
        }
        Ok(())
    }
}
