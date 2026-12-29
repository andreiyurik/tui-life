use crate::consent::{may_undo, needs_consent};
use crate::describe::describe;
use jiff::Timestamp;
use jiff::civil::Date;
use life_core::action::one_star_a_day;
use life_core::caller::Caller;
use life_core::need::counted;
use life_core::store::Reverted;
use life_core::text::one_line;
use life_core::waiting::{Answer, Asked, DAYS_TO_ANSWER, Question, Waiting, clock_of};
use life_core::{Author, Change, Error, Store};

pub const ANSWER_IN_LIFE: &str = "Answer in Life: ga";
const LAST_ONE_ONLY: &str = "That change is not the last one any more, so it stays. Tell the person: they can undo step by step with u.";
const WORD_IS_MISSING: &str =
    "undo needs `change`: the word after \"Undo:\" in the receipt of the change you want to take back.";

pub fn told(changes: &[Change], store: &Store) -> Vec<String> {
    changes.iter().map(|change| describe(change, store)).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToldNow {
    pub text: String,
    pub is_changed_since: bool,
}

pub fn told_now(question: &Question, store: &Store, today: Date) -> Vec<ToldNow> {
    let all = one_star_a_day(store, question.changes.clone(), today);
    let before = all.len() - question.changes.len();
    let line = |(at, change): (usize, &Change)| ToldNow {
        text: one_line(&describe(change, store)),
        is_changed_since: at.checked_sub(before).is_some_and(|at| question.is_changed_since(at, store)),
    };
    all.iter().enumerate().map(line).collect()
}

pub fn waits_instead(
    store: &Store,
    changes: &[Change],
    by: &str,
    asks_always: bool,
    now: Timestamp,
) -> life_core::Result<Option<Question>> {
    store.validate(changes)?;
    let today = now.to_zoned(jiff::tz::TimeZone::system()).date();
    let all = one_star_a_day(store, changes.to_vec(), today);
    if !asks_always && !needs_consent(&all, store) {
        return Ok(None);
    }
    let asked = Asked { by, told: told(&all, store), changes: changes.to_vec(), now };
    Waiting::beside(store).ask(store, asked).map(Some)
}

pub fn told_that_it_waits(question: &Question, caller: Caller) -> String {
    let references = question.references();
    let last = question.told.len().saturating_sub(references.len());
    let lines = question.told.iter().enumerate().map(|(at, told)| {
        let reference = at.checked_sub(last).and_then(|at| references.get(at));
        let makes = at.checked_sub(last).is_some_and(|at| question.is_new(at));
        match reference {
            Some(reference) if makes => format!("- {told} (will be ref {reference})"),
            Some(reference) => format!("- {told} (ref {reference})"),
            None => format!("- {told}"),
        }
    });
    let reference = &question.reference;
    let how = match caller {
        Caller::Command => format!("life waiting {reference}"),
        Caller::Tool => format!("waiting ref={reference}"),
    };
    format!(
        "Waits for the person, nothing is saved yet (waiting {reference}):\n{}\nTell them to open Life and press ga. Do not send it again. To see what became of it: {how}",
        lines.collect::<Vec<_>>().join("\n")
    )
}

fn ago(asked: Timestamp, now: Timestamp) -> String {
    let minutes = (now.as_second() - asked.as_second()).max(0) / 60;
    match minutes {
        0 => "just now".to_owned(),
        1..60 => format!("{} ago", counted(minutes, "minute")),
        60..1440 => format!("{} ago", counted(minutes / 60, "hour")),
        _ => format!("{} ago", counted(minutes / 1440, "day")),
    }
}

pub fn became(question: &Question, now: Timestamp) -> String {
    let told = match &question.answer {
        Some(Answer::Saved { at, refs, .. }) => {
            format!("saved at {}, refs {}", clock_of(*at, now), refs.join(", "))
        }
        Some(Answer::Refused { at, said }) if said.is_empty() => {
            format!("refused at {}, nothing was saved", clock_of(*at, now))
        }
        Some(Answer::Refused { at, said }) => {
            format!("refused at {}, nothing was saved. They say: {said}", clock_of(*at, now))
        }
        Some(Answer::Failed { why, .. }) => format!("not saved: {why}"),
        None if question.is_expired(now) => {
            format!("nobody answered in {DAYS_TO_ANSWER} days, nothing was saved")
        }
        None => format!("still waits, asked {}", ago(question.asked, now)),
    };
    format!("{}: {told}", question.reference)
}

pub fn all_that_waits(
    store: &Store,
    reference: Option<&str>,
    now: Timestamp,
) -> Result<Vec<Question>, String> {
    let waiting = Waiting::beside(store);
    match reference {
        Some(reference) => {
            let found = waiting.find(reference);
            Ok(vec![found.ok_or_else(|| format!("no change \"{reference}\" has asked the person"))?])
        }
        None => Ok(waiting.open(now)),
    }
}

pub fn undo_own(
    store: &mut Store,
    word: Option<&str>,
    needs_word: bool,
    is_approved: impl FnOnce(&str) -> bool,
) -> life_core::Result<Option<Reverted>> {
    let may = |store: &Store| {
        let Some((author, kinds)) = store.next_undo() else {
            return Err(Error::invalid("there is nothing to undo"));
        };
        let last = store.undo_word().unwrap_or_default();
        let refused = match (author, word) {
            (Author::Me, _) => "The last change was made by the person. They can press u to undo it.",
            _ if !may_undo(kinds) || is_approved(&last) || Waiting::beside(store).was_approved(&last) => {
                "The person approved that change. They can press u to undo it."
            }
            (_, Some(word)) if word != last => LAST_ONE_ONLY,
            (_, None) if needs_word => WORD_IS_MISSING,
            _ => return Ok(()),
        };
        Err(Error::invalid(refused))
    };
    store.undo_if(Author::Llm, may)
}
