use crate::caller::Caller;
use crate::clock::Stamp;
use crate::error::{Error, Result};
use crate::event::{Action, Author, Change, Fields, Origin, Value};
use crate::link::told_to_an_assistant;
use crate::location::{locked, replace_file};
use crate::need::counted;
use crate::private::Private;
use crate::series::readings_in;
use crate::store::Store;
use crate::text::{one_line, shortened};
use crate::vital::{Gathered, READINGS};
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan};
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeMap;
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
const LETTERS_IN_ONE_LINE: usize = 80;
const MOST_IN_ONE_LINE: usize = 3;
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
    Withdrawn {
        at: Timestamp,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum Answered {
    Done(Answer),
    Changed,
    Gone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Taken {
    pub question: Question,
    pub waited_already: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Question {
    form: String,
    #[serde(rename = "ref")]
    pub reference: String,
    pub asked: Timestamp,
    pub device: String,
    by: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    call: Option<String>,
    pub changes: Vec<Change>,
    pub told: Vec<String>,
    before: Vec<Option<Fields>>,
    pub answer: Option<Answer>,
}

#[derive(Clone, Debug)]
pub struct Asked<'a> {
    pub by: &'a str,
    pub call: Option<&'a str>,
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

fn beside_the_readings_now(asked: &Change, before: Option<&Fields>, store: &Store) -> Option<Change> {
    let Change::Set { kind, fields, .. } = asked else { return None };
    let text = |fields: &Fields, name: &str| fields.get(name).and_then(Value::as_str).map(str::to_owned);
    let name = text(fields, "name").filter(|_| kind == "measure")?;
    let unit = text(fields, "unit").unwrap_or_default();
    let gathered = Gathered::by(&name, &unit);
    let known = &store.record(kind, &asked.reference()?)?.fields;
    if gathered == Gathered::Last || text(known, "unit").unwrap_or_default() != unit {
        return None;
    }
    let before = before.map(readings_in).unwrap_or_default();
    let now = readings_in(known);
    let wanted = readings_in(fields);
    let added = wanted.strip_prefix(before.as_slice()).filter(|added| !added.is_empty())?;
    let all = [now.as_slice(), added].concat();
    let mut change = asked.clone();
    if let Change::Set { fields, .. } = &mut change {
        fields.insert("value".to_owned(), json!(gathered.of(&all)));
        fields.insert(READINGS.to_owned(), if all.len() > 1 { json!(all) } else { Value::Null });
    }
    (now != before).then_some(change)
}

impl Question {
    pub fn changes_now(&self, store: &Store) -> Vec<Change> {
        let changes = self.changes.iter().enumerate().map(|(at, asked)| {
            let before = self.before.get(at).and_then(Option::as_ref);
            beside_the_readings_now(asked, before, store).unwrap_or_else(|| asked.clone())
        });
        changes.collect()
    }

    pub fn is_open(&self, now: Timestamp) -> bool {
        self.answer.is_none() && !self.is_expired(now)
    }

    pub fn is_expired(&self, now: Timestamp) -> bool {
        let is_from_the_future = self.asked.saturating_sub(days(1)).is_ok_and(|earliest| earliest > now);
        is_from_the_future || self.asked.saturating_add(days(DAYS_TO_ANSWER)).is_ok_and(|end| end <= now)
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

    pub fn told_to_an_assistant(&self) -> Vec<String> {
        let taken_stars = self.told.len().saturating_sub(self.changes.len());
        let own = self.told_with_its_change().map(|(change, told)| told_to_an_assistant(change.kind(), told));
        self.told.iter().take(taken_stars).cloned().chain(own).collect()
    }

    pub(crate) fn before(&self) -> &[Option<Fields>] {
        &self.before
    }

    pub fn in_short(&self) -> String {
        let count = counted(self.changes.len() as i64, "change");
        format!("{} wants to save {count}", self.quoted_asker())
    }

    fn told_with_its_change(&self) -> impl Iterator<Item = (&Change, &str)> {
        let taken_stars = self.told.len().saturating_sub(self.changes.len());
        self.changes.iter().zip(self.told.iter().skip(taken_stars).map(String::as_str))
    }

    pub fn is_changed_since(&self, at: usize, store: &Store) -> bool {
        let before = self.before.get(at).cloned().flatten();
        self.changes.get(at).is_some_and(|change| values_now(change, store) != before)
    }

    pub fn is_gone(&self, at: usize, store: &Store) -> bool {
        let known = |change: &Change| store.record(change.kind(), &change.reference()?);
        !self.is_new(at) && self.changes.get(at).is_some_and(|change| known(change).is_none())
    }

    pub fn is_new(&self, at: usize) -> bool {
        self.before.get(at).is_some_and(Option::is_none)
    }

    pub fn references(&self) -> Vec<String> {
        self.changes.iter().filter_map(Change::reference).collect()
    }

    pub fn is_asked_by(&self, by: &str) -> bool {
        self.by == name_kept(by)
    }

    fn asks_for_the_same_as(&self, asked: &Asked<'_>) -> bool {
        let is_the_same_call = self.call.is_some() && self.call.as_deref() == asked.call;
        let names_every_record = asked.changes.iter().all(|change| change.reference().is_some());
        let may_be_the_same = is_the_same_call || self.answer.is_none() && names_every_record;
        may_be_the_same
            && self.is_asked_by(asked.by)
            && self.changes.len() == asked.changes.len()
            && self.changes.iter().zip(&asked.changes).all(|(kept, given)| is_the_same_change(kept, given))
    }

    pub fn save(
        &self,
        store: &mut Store,
        now: Timestamp,
        prepared: impl FnOnce(&Store, Vec<Change>) -> Result<Vec<Change>>,
    ) -> Answer {
        if let Err(error) = store.refresh() {
            return Answer::Failed { at: now, why: error.to_string() };
        }
        if let Some(saved) = saved_for(store, &self.reference) {
            return saved;
        }
        if let Some(at) = (0..self.changes.len()).find(|at| self.is_gone(*at, store)) {
            let gone = self.changes[at].reference().unwrap_or_default();
            let why = format!("{} {gone} is not there any more", self.changes[at].kind());
            return Answer::Failed { at: now, why };
        }
        let origin = Origin::of(&self.by).approved().answering(&self.reference);
        match store.commit_from(Author::Llm, Some(origin), |store| prepared(store, self.changes.clone())) {
            Ok(_) => {
                let undo = store.undo_word().unwrap_or_default();
                Answer::Saved { at: now, refs: self.references(), undo }
            }
            Err(error) => Answer::Failed { at: now, why: error.to_string() },
        }
    }
}

pub fn in_one_line(all: &[Question], caller: Caller) -> Option<String> {
    let changes: usize = all.iter().map(|question| question.changes.len()).sum();
    let by = match all {
        [] => return None,
        [one] => format!("{} (waiting {})", one.in_short(), one.reference),
        many => format!(
            "Assistants want to save {} in {} requests",
            counted(changes as i64, "change"),
            many.len()
        ),
    };
    let every = || all.iter().flat_map(Question::told_with_its_change);
    let is_of = |change: &Change, private| Private::of_kind(change.kind()) == Some(private);
    let is_open = |change: &Change| Private::of_kind(change.kind()).is_none() && change.kind() != "goal";
    let open: Vec<String> = every()
        .filter(|(change, _)| is_open(change))
        .map(|(change, told)| shortened(&told_to_an_assistant(change.kind(), told), LETTERS_IN_ONE_LINE))
        .collect();
    let more = open.len().saturating_sub(MOST_IN_ONE_LINE);
    let more = (more > 0).then(|| format!("{more} more"));
    let goals = every().filter(|(change, _)| change.kind() == "goal").count();
    let goals = (goals > 0).then(|| counted(goals as i64, "goal"));
    let hidden = Private::ALL.into_iter().filter_map(|private| {
        let count = every().filter(|(change, _)| is_of(change, private)).count();
        (count > 0).then(|| format!("{count} about {}", private.name()))
    });
    let told: Vec<String> =
        open.into_iter().take(MOST_IN_ONE_LINE).chain(more).chain(goals).chain(hidden).collect();
    let how = match all {
        [one] => caller.waiting(&one.reference),
        _ => caller.waiting(""),
    };
    Some(format!("{by}: {}. In full: {}", told.join("; "), how.trim_end()))
}

fn name_kept(by: &str) -> String {
    shortened(&one_line(by), LETTERS_OF_A_NAME)
}

fn is_the_same_change(kept: &Change, given: &Change) -> bool {
    let has_the_same_reference = given.reference().is_none_or(|given| kept.reference() == Some(given));
    match (kept, given) {
        (Change::Set { fields: kept_fields, .. }, Change::Set { fields, .. }) => {
            kept.kind() == given.kind() && has_the_same_reference && kept_fields == fields
        }
        _ => kept == given,
    }
}

fn saved_for(store: &Store, request: &str) -> Option<Answer> {
    let events = store.answers_to(request);
    let first = events.first()?;
    let references = events.iter().filter_map(|event| match &event.action {
        Action::Set { reference, .. } | Action::Drop { reference, .. } => Some(reference.clone()),
        Action::Undo { .. } => None,
    });
    Some(Answer::Saved {
        at: Timestamp::from_millisecond(first.id.millis).unwrap_or_default(),
        refs: references.collect(),
        undo: first.undo_key().short_code(),
    })
}

#[derive(Clone, Debug)]
pub struct Waiting {
    folder: PathBuf,
    saved: BTreeMap<String, Answer>,
}

impl Waiting {
    pub fn beside(store: &Store) -> Self {
        let requests = store.requests_answered().into_iter();
        let saved = requests.filter_map(|request| Some((request.to_owned(), saved_for(store, request)?)));
        Self { folder: store.root().join(FOLDER), saved: saved.collect() }
    }

    pub fn seen(store: &Store) -> Vec<(PathBuf, u64, SystemTime)> {
        let files = files_in(&store.root().join(FOLDER));
        let seen = files.into_iter().filter_map(|path| {
            let about = fs::metadata(&path).ok()?;
            Some((path, about.len(), about.modified().ok()?))
        });
        seen.collect()
    }

    fn read(&self, path: &Path) -> Option<Question> {
        let mut question: Question = serde_json::from_str(&fs::read_to_string(path).ok()?).ok()?;
        let is_its_name = path.file_stem().and_then(|stem| stem.to_str()) == Some(&question.reference);
        if question.answer.is_none() {
            question.answer = self.saved.get(&question.reference).cloned();
        }
        (question.form == FORM && is_its_name && !question.changes.is_empty()).then_some(question)
    }

    pub fn all(&self) -> Vec<Question> {
        let mut all: Vec<Question> =
            files_in(&self.folder).iter().filter_map(|path| self.read(path)).collect();
        all.sort_by(|one, other| (one.asked, &one.reference).cmp(&(other.asked, &other.reference)));
        all
    }

    pub fn open(&self, now: Timestamp) -> Vec<Question> {
        self.all().into_iter().filter(|question| question.is_open(now)).collect()
    }

    pub fn find(&self, reference: &str) -> Option<Question> {
        self.all().into_iter().find(|question| question.reference == reference.trim())
    }

    pub fn is_unreadable(&self, reference: &str) -> bool {
        let is_it = |path: &PathBuf| path.file_stem().is_some_and(|stem| stem == reference.trim());
        files_in(&self.folder).iter().any(|path| is_it(path) && self.read(path).is_none())
    }

    fn lock(&self) -> Result<fs::File> {
        locked(&self.folder.join(".lock"))
    }

    fn write(&self, question: &Question) -> Result<()> {
        let text = serde_json::to_string_pretty(question).map_err(Error::Encode)?;
        replace_file(&self.folder, &format!("{}.json", question.reference), &(text + "\n"))
    }

    pub fn ask(&self, store: &Store, asked: Asked<'_>) -> Result<Taken> {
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
        let mut lasting = all.iter().filter(|question| !question.is_expired(now));
        if let Some(same) = lasting.find(|question| question.asks_for_the_same_as(&asked)) {
            return Ok(Taken { question: same.clone(), waited_already: true });
        }
        let open: Vec<&Question> = all.iter().filter(|question| question.is_open(now)).collect();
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
            by: name_kept(asked.by),
            call: asked.call.map(str::to_owned),
            before: changes.iter().map(|change| values_now(change, store)).collect(),
            changes,
            told: asked.told,
            answer: None,
        };
        self.write(&question)?;
        Ok(Taken { question, waited_already: false })
    }

    pub fn answer(
        &self,
        shown: &Question,
        now: Timestamp,
        decide: impl FnOnce(&Question) -> Option<Answer>,
    ) -> Result<Answered> {
        let _lock = self.lock()?;
        let Some(mut question) = self.find(&shown.reference).filter(|question| question.is_open(now)) else {
            return Ok(Answered::Gone);
        };
        if question != *shown {
            return Ok(Answered::Changed);
        }
        let Some(answer) = decide(&question) else { return Ok(Answered::Changed) };
        question.answer = Some(answer.clone());
        self.write(&question)?;
        Ok(Answered::Done(answer))
    }

    pub fn ask_again(&self, reference: &str, now: Timestamp) -> Result<bool> {
        let _lock = self.lock()?;
        let refused = self.find(reference).filter(|question| {
            matches!(question.answer, Some(Answer::Refused { .. })) && !question.is_expired(now)
        });
        let Some(refused) = refused else { return Ok(false) };
        self.write(&Question { answer: None, ..refused })?;
        Ok(true)
    }

    pub fn withdraw(&self, reference: &str, by: &str, now: Timestamp) -> Result<Option<Question>> {
        let Some(shown) = self.find(reference).filter(|question| question.is_open(now)) else {
            return Ok(None);
        };
        if !shown.is_asked_by(by) {
            return Err(Error::invalid(format!(
                "{} asked for that, only they or the person can take it back",
                shown.quoted_asker()
            )));
        }
        match self.answer(&shown, now, |_| Some(Answer::Withdrawn { at: now }))? {
            Answered::Done(_) => Ok(Some(shown)),
            Answered::Changed | Answered::Gone => Ok(None),
        }
    }
}

fn files_in(folder: &Path) -> Vec<PathBuf> {
    let files = fs::read_dir(folder).into_iter().flatten().filter_map(std::result::Result::ok);
    let files = files.map(|file| file.path());
    let mut files: Vec<PathBuf> =
        files.filter(|path| path.extension().is_some_and(|extension| extension == "json")).collect();
    files.sort();
    files
}

pub fn clock_of(at: Timestamp, now: Timestamp) -> String {
    let (at, now) = (at.to_zoned(TimeZone::system()), now.to_zoned(TimeZone::system()));
    let is_today = at.date() == now.date();
    at.strftime(if is_today { "%H:%M" } else { "%H:%M on %Y-%m-%d" }).to_string()
}
