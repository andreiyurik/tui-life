use crate::clock::Stamp;
use crate::error::{Error, Result};
use crate::event::{Author, Change, Fields, Value};
use crate::location::{locked, replace_file};
use crate::need::counted;
use crate::store::Store;
use crate::text::{one_line, shortened};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const FORM: &str = "life.waiting/1";
const FOLDER: &str = "waiting";
pub const DAYS_TO_ANSWER: i64 = 7;
const DAYS_KEPT: i64 = 30;
pub const MOST_WAITING: usize = 20;
const LETTERS_OF_A_NAME: usize = 40;
const STAMPS_OF_A_QUESTION: u32 = 100_000;
pub const ON_THE_COMMAND_LINE: &str = "an assistant on the command line";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "is", rename_all = "lowercase")]
pub enum Answer {
    Saved {
        at: Timestamp,
        refs: Vec<String>,
        #[serde(default)]
        undo: String,
    },
    Refused {
        at: Timestamp,
        #[serde(default)]
        said: String,
    },
    Failed {
        at: Timestamp,
        why: String,
    },
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    form: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub asked: Timestamp,
    pub device: String,
    by: String,
    pub changes: Vec<Change>,
    pub told: Vec<String>,
    before: Vec<Option<Fields>>,
    pub answer: Option<Answer>,
}

#[derive(Clone, Debug)]
pub struct Asked<'a> {
    pub by: &'a str,
    pub changes: Vec<Change>,
    pub told: Vec<String>,
    pub now: Timestamp,
}

fn days(count: i64) -> jiff::Span {
    (count * 24).hours()
}

fn values_now(change: &Change, store: &Store) -> Option<Fields> {
    let known = &store.record(change.kind(), &change.reference()?)?.fields;
    Some(match change {
        Change::Drop { .. } => known.clone(),
        Change::Set { fields, .. } => fields
            .keys()
            .map(|name| (name.clone(), known.get(name).cloned().unwrap_or(Value::Null)))
            .collect(),
    })
}

impl Question {
    pub fn is_open(&self, now: Timestamp) -> bool {
        self.answer.is_none() && !self.is_expired(now)
    }

    pub fn is_expired(&self, now: Timestamp) -> bool {
        self.asked.saturating_add(days(DAYS_TO_ANSWER)).is_ok_and(|end| end <= now)
    }

    fn is_forgotten(&self, now: Timestamp) -> bool {
        self.asked.saturating_add(days(DAYS_KEPT)).is_ok_and(|end| end <= now)
    }

    pub fn asker(&self) -> String {
        let name = shortened(&one_line(&self.by), LETTERS_OF_A_NAME);
        if name.trim().is_empty() { "an app without a name".to_owned() } else { name }
    }

    pub fn quoted_asker(&self) -> String {
        match self.asker() {
            name if name == ON_THE_COMMAND_LINE => name,
            name => format!("\"{}\"", name.replace('"', "'")),
        }
    }

    pub fn in_short(&self) -> String {
        let count = counted(self.changes.len() as i64, "change");
        format!("{} wants to save {count}", self.quoted_asker())
    }

    pub fn is_changed_since(&self, at: usize, store: &Store) -> bool {
        let before = self.before.get(at).cloned().flatten();
        self.changes.get(at).is_some_and(|change| values_now(change, store) != before)
    }

    pub fn is_new(&self, at: usize) -> bool {
        self.before.get(at).is_some_and(Option::is_none)
    }

    pub fn references(&self) -> Vec<String> {
        self.changes.iter().filter_map(Change::reference).collect()
    }

    fn is_saved_already(&self, store: &Store) -> bool {
        let holds = |change: &Change| match change {
            Change::Drop { .. } => values_now(change, store).is_none(),
            Change::Set { fields, .. } => values_now(change, store).as_ref() == Some(fields),
        };
        let makes = |change: &Change| matches!(change, Change::Set { .. });
        self.changes.iter().any(makes) && self.changes.iter().all(holds)
    }

    pub fn save(
        &self,
        store: &mut Store,
        now: Timestamp,
        prepared: impl FnOnce(&Store, Vec<Change>) -> Vec<Change>,
    ) -> Answer {
        if let Err(error) = store.refresh() {
            return Answer::Failed { at: now, why: error.to_string() };
        }
        if self.is_saved_already(store) {
            return Answer::Saved { at: now, refs: self.references(), undo: String::new() };
        }
        let changes = prepared(store, self.changes.clone());
        match store.commit(Author::Llm, changes) {
            Ok(_) => {
                let undo = store.undo_word().unwrap_or_default();
                Answer::Saved { at: now, refs: self.references(), undo }
            }
            Err(error) => Answer::Failed { at: now, why: error.to_string() },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Waiting {
    folder: PathBuf,
}

impl Waiting {
    pub fn beside(store: &Store) -> Self {
        Self { folder: store.root().join(FOLDER) }
    }

    pub fn changed_at(&self) -> Option<SystemTime> {
        fs::metadata(&self.folder).ok()?.modified().ok()
    }

    fn read(path: &Path) -> Option<Question> {
        let question: Question = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
        let is_its_name = path.file_stem().and_then(|stem| stem.to_str()) == Some(&question.reference);
        (question.form == FORM && is_its_name && !question.changes.is_empty()).then_some(question)
    }

    pub fn all(&self) -> Vec<Question> {
        let files = fs::read_dir(&self.folder).into_iter().flatten().filter_map(std::result::Result::ok);
        let files = files.map(|file| file.path());
        let files = files.filter(|path| path.extension().is_some_and(|extension| extension == "json"));
        let mut all: Vec<Question> = files.filter_map(|path| Self::read(&path)).collect();
        all.sort_by(|one, other| (one.asked, &one.reference).cmp(&(other.asked, &other.reference)));
        all
    }

    pub fn open(&self, now: Timestamp) -> Vec<Question> {
        self.all().into_iter().filter(|question| question.is_open(now)).collect()
    }

    pub fn find(&self, reference: &str) -> Option<Question> {
        self.all().into_iter().find(|question| question.reference == reference.trim())
    }

    pub fn was_approved(&self, undo_word: &str) -> bool {
        let is_it = |question: &Question| matches!(&question.answer, Some(Answer::Saved { undo, .. }) if undo == undo_word);
        self.all().iter().any(is_it)
    }

    fn lock(&self) -> Result<fs::File> {
        locked(&self.folder.join(".lock"))
    }

    fn write(&self, question: &Question) -> Result<()> {
        let text = serde_json::to_string_pretty(question).map_err(Error::Encode)?;
        replace_file(&self.folder, &format!("{}.json", question.reference), &(text + "\n"))
    }

    pub fn ask(&self, store: &Store, asked: Asked<'_>) -> Result<Question> {
        fs::create_dir_all(&self.folder).map_err(Error::io(&self.folder))?;
        let _lock = self.lock()?;
        let (now, all) = (asked.now, self.all());
        for forgotten in all.iter().filter(|question| question.is_forgotten(now)) {
            let path = self.folder.join(format!("{}.json", forgotten.reference));
            match fs::remove_file(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => return Err(Error::io(path)(error)),
                _ => {}
            }
        }
        let open: Vec<&Question> = all.iter().filter(|question| question.is_open(now)).collect();
        if let Some(same) = open.iter().find(|question| question.told == asked.told) {
            return Ok((*same).clone());
        }
        if open.len() >= MOST_WAITING {
            return Err(Error::invalid(format!(
                "{MOST_WAITING} changes wait already. Ask the person to look at them first"
            )));
        }
        let code = |count: u32| {
            let device = format!("waiting-{}", store.device());
            Stamp { millis: now.as_millisecond(), count, device }.short_code()
        };
        let is_free = |reference: &String| all.iter().all(|question| question.reference != *reference);
        let first = (0..).step_by(STAMPS_OF_A_QUESTION as usize).find(|first| is_free(&code(*first)));
        let first = first.unwrap_or_default();
        let named = |(change, count): (Change, u32)| match change {
            Change::Set { kind, reference: None, fields } => {
                let change = Change::Set { kind, reference: None, fields };
                let reference = change.reference().unwrap_or_else(|| code(count));
                match change {
                    Change::Set { kind, fields, .. } => Change::set(&kind, reference, fields),
                    dropped => dropped,
                }
            }
            named => named,
        };
        let changes: Vec<Change> = asked.changes.into_iter().zip(first + 1..).map(named).collect();
        let question = Question {
            form: FORM.to_owned(),
            reference: code(first),
            asked: now,
            device: store.device().to_owned(),
            by: shortened(&one_line(asked.by), LETTERS_OF_A_NAME),
            before: changes.iter().map(|change| values_now(change, store)).collect(),
            changes,
            told: asked.told,
            answer: None,
        };
        self.write(&question)?;
        Ok(question)
    }

    pub fn answer(
        &self,
        reference: &str,
        now: Timestamp,
        decide: impl FnOnce(&Question) -> Answer,
    ) -> Result<Option<Answer>> {
        let _lock = self.lock()?;
        let Some(mut question) = self.find(reference).filter(|question| question.is_open(now)) else {
            return Ok(None);
        };
        let answer = decide(&question);
        question.answer = Some(answer.clone());
        self.write(&question)?;
        Ok(Some(answer))
    }
}

pub fn clock_of(at: Timestamp, now: Timestamp) -> String {
    let (at, now) = (at.to_zoned(TimeZone::system()), now.to_zoned(TimeZone::system()));
    let is_today = at.date() == now.date();
    at.strftime(if is_today { "%H:%M" } else { "%H:%M on %Y-%m-%d" }).to_string()
}
