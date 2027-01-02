use super::{
    Agreed, Answered, Asked, CardState, Carried, Decision, Hold, KEPT_FOR, MOST_IN_ONE_TALK, MOST_NAMED,
    Stage, Standing, Told, id_of_other_words, is_an_id, is_too_long, new_id,
};
use jiff::{SignedDuration, Timestamp};
use life_core::location::{locked, private_folder, read_private, remove_if_there, write_private};
use life_core::{Error, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::ErrorKind;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const A_STOP_IS_KEPT_FOR: SignedDuration = SignedDuration::from_hours(8 * 24);
const NOT_KNOWN_THERE: u64 = 0;
const LOCK: &str = ".lock";
const STANDING: &str = ".standing";
const ENDING: &str = ".json";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub asked: Asked,
    #[serde(default)]
    pub may_be_with: Option<String>,
    #[serde(default)]
    pub last: Option<Answered>,
    #[serde(default)]
    pub decisions: BTreeMap<String, bool>,
    #[serde(default)]
    pub agreed: Option<String>,
    #[serde(default)]
    pub is_stopping: bool,
    #[serde(default)]
    pub is_thrown_away: bool,
    #[serde(default)]
    pub is_lost: bool,
    #[serde(default)]
    is_becoming_a_task: bool,
}

#[derive(Serialize, Deserialize)]
struct StandingOf {
    laptop: String,
    standing: Standing,
}

#[derive(Clone, Debug)]
pub struct Pocket {
    folder: PathBuf,
    changes: Arc<AtomicU64>,
}

impl Kept {
    fn new(asked: Asked) -> Self {
        Self {
            asked,
            may_be_with: None,
            last: None,
            decisions: BTreeMap::new(),
            agreed: None,
            is_stopping: false,
            is_thrown_away: false,
            is_lost: false,
            is_becoming_a_task: false,
        }
    }

    pub fn stage(&self) -> Option<Stage> {
        self.last.as_ref().map(|last| last.stage)
    }

    pub fn waits_for_a_yes(&self) -> bool {
        !self.is_becoming_a_task && self.has_an_open_card()
    }

    fn has_an_open_card(&self) -> bool {
        self.last.as_ref().is_some_and(|last| {
            let mut open = last.cards.iter().filter(|card| card.state == CardState::Open);
            open.any(|card| !self.decisions.contains_key(&card.fingerprint))
        })
    }

    pub fn is_over(&self) -> bool {
        self.last.as_ref().is_some_and(Answered::is_over)
    }

    pub fn is_too_old(&self, now: Timestamp) -> bool {
        !self.is_over() && self.has_lasted(now)
    }

    fn age(&self, now: Timestamp) -> SignedDuration {
        now.duration_since(self.asked.said_at.timestamp())
    }

    fn has_lasted(&self, now: Timestamp) -> bool {
        self.age(now) > KEPT_FOR
    }

    fn is_given_up(&self, now: Timestamp) -> bool {
        self.is_stopping || self.is_becoming_a_task || self.has_lasted(now)
    }

    fn saved(&self) -> usize {
        self.last.as_ref().map_or(0, |last| {
            let cards = last.cards.iter().filter(|card| card.state == CardState::Saved);
            last.saved.len() + last.facts.len() + cards.count()
        })
    }

    pub fn is_left_with_another(&self, laptop: Option<&str>) -> bool {
        self.may_be_with.is_some() && self.may_be_with.as_deref() != laptop && !self.is_over()
    }

    fn is_not_known_there(&self) -> bool {
        self.last.as_ref().is_some_and(|last| last.revision == NOT_KNOWN_THERE)
    }

    pub fn is_undelivered(&self) -> bool {
        self.may_be_with.is_none()
    }

    fn refuse_what_is_open(&mut self) {
        let cards = self.last.iter().flat_map(|last| &last.cards);
        for card in cards.filter(|card| card.state == CardState::Open) {
            self.decisions.insert(card.fingerprint.clone(), false);
        }
    }

    fn is_out_of_reach(&self, laptop: Option<&str>, now: Timestamp) -> bool {
        self.is_lost || self.is_too_old(now) || self.is_left_with_another(laptop)
    }

    pub fn may_become_a_task_once_taken_back(&self) -> bool {
        matches!(self.stage(), None | Some(Stage::Waiting)) && !self.is_stopping && !self.is_thrown_away
    }

    pub fn is_on_the_way_to_be_a_task(&self) -> bool {
        self.is_becoming_a_task && !self.is_thrown_away
    }

    pub fn may_be_kept_as_a_task(&self, laptop: Option<&str>, now: Timestamp) -> bool {
        self.is_undelivered() || self.is_over() || self.is_out_of_reach(laptop, now)
    }

    pub fn may_be_asked_again(&self, laptop: Option<&str>, now: Timestamp) -> bool {
        let has_failed = self.is_over() && self.stage() != Some(Stage::Done);
        !self.has_lasted(now) && (has_failed || self.is_out_of_reach(laptop, now))
    }

    fn hear(&mut self, answered: Answered) {
        if answered.hold != Some(Hold::GoesElsewhere) {
            self.agreed = None;
        }
        self.decisions.retain(|fingerprint, _| {
            let mut open = answered.cards.iter().filter(|card| card.state == CardState::Open);
            open.any(|card| card.fingerprint == *fingerprint)
        });
        let saved_before = self.saved();
        self.last = Some(answered);
        self.is_stopping &= !self.is_over();
        self.is_becoming_a_task &= self.saved() == 0 && self.stage() != Some(Stage::Done);
        self.is_thrown_away &= self.saved() <= saved_before;
    }
}

impl Pocket {
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        Self { folder: folder.into(), changes: Arc::default() }
    }

    fn lock(&self) -> Result<File> {
        private_folder(&self.folder)?;
        locked(&self.folder.join(LOCK))
    }

    pub fn changes(&self) -> u64 {
        self.changes.load(Ordering::SeqCst)
    }

    pub fn end_a_wait(&self) {
        self.has_news_for_the_laptop();
    }

    fn has_news_for_the_laptop(&self) {
        self.changes.fetch_add(1, Ordering::SeqCst);
    }

    fn write(&self, kept: &Kept) -> Result<()> {
        write_private(&self.folder, &format!("{}{ENDING}", kept.asked.id), kept)
    }

    fn remove(&self, id: &str) -> Result<()> {
        remove_if_there(&self.folder.join(format!("{id}{ENDING}")))
    }

    pub fn all(&self) -> Result<Vec<Kept>> {
        let entries = match fs::read_dir(&self.folder) {
            Ok(entries) => entries,
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(source) => return Err(Error::Io { path: self.folder.clone(), source }),
        };
        let names = entries.filter_map(|entry| entry.ok()?.file_name().into_string().ok());
        let ids = names.filter_map(|name| name.strip_suffix(ENDING).map(str::to_owned));
        let mut all: Vec<Kept> = ids.filter_map(|id| self.find(&id).ok().flatten()).collect();
        all.sort_by(|one, other| {
            let by = |kept: &Kept| (kept.asked.said_at.timestamp(), kept.asked.id.clone());
            by(one).cmp(&by(other))
        });
        Ok(all)
    }

    pub fn find(&self, id: &str) -> Result<Option<Kept>> {
        if !is_an_id(id) {
            return Ok(None);
        }
        read_private(&self.folder.join(format!("{id}{ENDING}")))
    }

    pub fn ask(&self, mut asked: Asked) -> Result<()> {
        asked.words = asked.words.trim().to_owned();
        if !is_an_id(&asked.id) {
            return Err(Error::invalid("A request needs an id"));
        }
        if asked.words.is_empty() {
            return Err(Error::invalid("Say or write what to do"));
        }
        if is_too_long(&asked.words) {
            return Err(Error::invalid("Too long for one request. Say it in parts"));
        }
        let _lock = self.lock()?;
        asked.id = self.id_for(&asked.id, &asked.words)?;
        if self.find(&asked.id)?.is_some() {
            return Ok(());
        }
        self.write_anew(asked)
    }

    pub fn has_asked(&self, id: &str, words: &str) -> Result<bool> {
        Ok(self.find(&self.id_for(id, words.trim())?)?.is_some())
    }

    fn id_for(&self, id: &str, words: &str) -> Result<String> {
        let has_other_words = self.find(id)?.is_some_and(|kept| kept.asked.words != words);
        Ok(if has_other_words { id_of_other_words(id, words) } else { id.to_owned() })
    }

    fn write_anew(&self, asked: Asked) -> Result<()> {
        self.write(&Kept::new(asked))?;
        self.has_news_for_the_laptop();
        Ok(())
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut Kept)) -> Result<Option<Kept>> {
        let _lock = self.lock()?;
        let Some(mut kept) = self.find(id)? else { return Ok(None) };
        let before = kept.clone();
        change(&mut kept);
        if kept != before {
            self.write(&kept)?;
            self.has_news_for_the_laptop();
        }
        Ok(Some(kept))
    }

    pub fn decide(&self, id: &str, card: &str, is_yes: bool, saw_whole: bool) -> Result<bool> {
        if is_yes && !saw_whole {
            return Ok(false);
        }
        let mut is_taken = false;
        self.change(id, |kept| {
            let cards = kept.last.iter().flat_map(|last| &last.cards);
            let mut open = cards.filter(|known| known.state == CardState::Open && !kept.is_becoming_a_task);
            if open.any(|known| known.fingerprint == card) && !kept.decisions.contains_key(card) {
                kept.decisions.insert(card.to_owned(), is_yes);
                is_taken = true;
            }
        })?;
        Ok(is_taken)
    }

    pub fn agree_to_go(&self, id: &str, goes: &str) -> Result<()> {
        self.change(id, |kept| {
            let is_asked = |last: &Answered| last.hold == Some(Hold::GoesElsewhere) && last.goes == goes;
            if kept.last.as_ref().is_some_and(is_asked) {
                kept.agreed = Some(goes.to_owned());
                goes.clone_into(&mut kept.asked.goes);
            }
        })?;
        Ok(())
    }

    pub fn ask_again(&self, id: &str, goes: &str) -> Result<Option<String>> {
        let _lock = self.lock()?;
        let Some(kept) = self.find(id)? else { return Ok(None) };
        let again = new_id();
        self.write_anew(Asked { id: again.clone(), goes: goes.to_owned(), ..kept.asked })?;
        self.remove(id)?;
        Ok(Some(again))
    }

    pub fn begin_to_keep_as_a_task(
        &self,
        id: &str,
        laptop: Option<&str>,
        now: Timestamp,
    ) -> Result<Option<Asked>> {
        let kept = self.change(id, |kept| {
            let may = kept.may_be_kept_as_a_task(laptop, now) || kept.may_become_a_task_once_taken_back();
            kept.is_becoming_a_task |= !kept.is_thrown_away && may;
        })?;
        let is_free = |kept: &Kept| kept.is_becoming_a_task && kept.may_be_kept_as_a_task(laptop, now);
        Ok(kept.filter(is_free).map(|kept| kept.asked))
    }

    pub fn lose_what_was_never_answered(&self) -> Result<()> {
        let _lock = self.lock()?;
        for mut kept in self.all()?.into_iter().filter(|kept| !kept.is_undelivered() && kept.last.is_none()) {
            kept.is_lost = true;
            self.write(&kept)?;
        }
        Ok(())
    }

    pub fn take_back(&self, id: &str) -> Result<()> {
        self.leave(id, false)
    }

    pub fn hide(&self, id: &str, is_hidden: bool) -> Result<bool> {
        Ok(self.change(id, |kept| kept.is_thrown_away = is_hidden)?.is_some())
    }

    pub fn throw_away(&self, id: &str) -> Result<()> {
        self.leave(id, true)
    }

    fn leave(&self, id: &str, is_thrown_away: bool) -> Result<()> {
        let _lock = self.lock()?;
        let Some(mut kept) = self.find(id)? else { return Ok(()) };
        if kept.is_undelivered() || (is_thrown_away && (kept.is_over() || kept.is_lost)) {
            return self.remove(id);
        }
        kept.is_stopping = !kept.is_over();
        kept.is_thrown_away = is_thrown_away;
        kept.is_becoming_a_task = false;
        kept.refuse_what_is_open();
        self.has_news_for_the_laptop();
        self.write(&kept)
    }

    pub fn carry(&self, laptop: &str, now: Timestamp, waits: bool) -> Result<Carried> {
        let _lock = self.lock()?;
        let mut carried = Carried { standing: self.standing(laptop), waits, ..Carried::default() };
        let all = self.all()?;
        let first_named = all.len().saturating_sub(MOST_NAMED);
        for (place, mut kept) in all.into_iter().enumerate() {
            let id = kept.asked.id.clone();
            let is_elsewhere = kept.may_be_with.as_deref().is_some_and(|known| known != laptop);
            let is_given_up = kept.is_given_up(now);
            if is_elsewhere || kept.is_lost || (is_given_up && kept.is_undelivered()) {
                continue;
            }
            if kept.is_over() && (place < first_named || kept.has_lasted(now)) {
                continue;
            }
            if is_given_up && !kept.is_over() && carried.stop.len() < MOST_IN_ONE_TALK {
                carried.stop.push(id.clone());
            }
            if kept.is_not_known_there() {
                continue;
            }
            if let Some(last) = &kept.last {
                carried.seen.insert(id.clone(), last.revision);
            } else if !is_given_up && carried.asked.len() < MOST_IN_ONE_TALK {
                carried.asked.push(kept.asked.clone());
                if kept.may_be_with.is_none() {
                    kept.may_be_with = Some(laptop.to_owned());
                    self.write(&kept)?;
                }
            }
            if is_given_up {
                continue;
            }
            let decided = kept.decisions.iter();
            carried.decisions.extend(decided.map(|(card, is_yes)| Decision {
                id: id.clone(),
                card: card.clone(),
                is_yes: *is_yes,
                saw_whole: true,
            }));
            if carried.agreed.len() < MOST_IN_ONE_TALK {
                carried.agreed.extend(kept.agreed.clone().map(|goes| Agreed { id, goes }));
            }
        }
        Ok(carried)
    }

    pub fn hear(&self, laptop: &str, told: Told) -> Result<()> {
        let _lock = self.lock()?;
        write_private(
            &self.folder,
            STANDING,
            &StandingOf { laptop: laptop.to_owned(), standing: told.standing },
        )?;
        let is_from = |kept: &Kept| kept.may_be_with.as_deref() == Some(laptop);
        for answered in told.answers {
            let Some(mut kept) = self.find(&answered.id)?.filter(is_from) else { continue };
            let was_left = kept.is_stopping;
            kept.hear(answered);
            if was_left && kept.is_thrown_away && kept.is_over() {
                self.remove(&kept.asked.id)?;
            } else {
                self.write(&kept)?;
            }
        }
        for id in told.unknown {
            let Some(mut kept) = self.find(&id)?.filter(is_from) else { continue };
            match &mut kept.last {
                Some(last) if last.is_over() => last.revision = NOT_KNOWN_THERE,
                _ => kept.is_lost = true,
            }
            self.write(&kept)?;
        }
        Ok(())
    }

    pub fn standing(&self, laptop: &str) -> Option<Standing> {
        let known: Option<StandingOf> = read_private(&self.folder.join(STANDING)).ok().flatten();
        known.filter(|known| known.laptop == laptop).map(|known| known.standing)
    }

    pub fn tidy(&self, now: Timestamp) -> Result<()> {
        let _lock = self.lock()?;
        for kept in
            self.all()?.iter().filter(|kept| kept.has_lasted(now) && !kept.is_on_the_way_to_be_a_task())
        {
            if kept.is_over() || (kept.is_thrown_away && kept.age(now) > A_STOP_IS_KEPT_FOR) {
                let _ = self.remove(&kept.asked.id);
            }
        }
        Ok(())
    }
}
