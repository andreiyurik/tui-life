use crate::consent::{may_undo, needs_consent, never_from_an_assistant};
use crate::describe::describe;
use jiff::civil::Date;
use jiff::{SignedDuration, Timestamp};
use life_core::action::one_star_a_day;
use life_core::caller::Caller;
use life_core::need::counted;
use life_core::store::Reverted;
use life_core::text::{one_line, shortened};
use life_core::waiting::{
    Answer, Asked, DAYS_TO_ANSWER, ON_THE_COMMAND_LINE, Question, Taken, Waiting, clock_of,
};
use life_core::{Author, Change, Error, Origin, Store};

pub const ANSWER_IN_LIFE: &str = "Answer in Life: ga";
const LAST_ONE_ONLY: &str = "That change is not the last one any more, so it stays. Tell the person: they can undo step by step with u.";
const WORD_IS_MISSING: &str =
    "undo needs a word: the one after \"Undo:\" in the receipt of the change you want to take back.";
const OF_ANOTHER: &str = "Another assistant made that change, or an older Life that did not write down which one. The person can press u to undo it.";
const GONE: &str = "This is not there any more and cannot be changed";
pub const IN_THE_CHAT: &str = "the assistant in Life";
const ONE_SITTING: SignedDuration = SignedDuration::from_mins(10);
const ROOM_IS_TAKEN: &str = "other changes took the room for small ones";
const LETTERS_OF_A_LINE: usize = 300;
const MOST_LINES_OF_ONE: usize = 12;
const MOST_LINES_OF_EACH: usize = 2;

pub fn told(changes: &[Change], store: &Store) -> Vec<String> {
    changes.iter().map(|change| describe(change, store)).collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ToldNow {
    pub text: String,
    pub is_changed_since: bool,
}

pub fn as_it_would_be_saved(question: &Question, store: &Store, today: Date) -> Vec<Change> {
    one_star_a_day(store, question.changes_now(store), today)
}

pub fn told_now(question: &Question, store: &Store, today: Date) -> Vec<ToldNow> {
    let all = as_it_would_be_saved(question, store, today);
    let before = all.len() - question.changes.len();
    let line = |(at, change): (usize, &Change)| {
        let own = at.checked_sub(before);
        let is_gone = own.is_some_and(|at| question.is_gone(at, store));
        let told = own.and_then(|at| question.told.get(question.told.len() - question.changes.len() + at));
        let text = match told.filter(|_| is_gone) {
            Some(told) => format!("{GONE}: {told}"),
            None => describe(change, store),
        };
        ToldNow {
            text: one_line(&text),
            is_changed_since: !is_gone && own.is_some_and(|at| question.is_changed_since(at, store)),
        }
    };
    all.iter().enumerate().map(line).collect()
}

pub fn own_name(claimed: &str) -> String {
    let name = one_line(claimed);
    let is_taken =
        [IN_THE_CHAT, ON_THE_COMMAND_LINE].iter().any(|own| own.to_lowercase() == name.to_lowercase());
    if is_taken { format!("an app that calls itself {name}") } else { name }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Client<'a> {
    pub name: &'a str,
    pub call: Option<&'a str>,
    pub said: Option<&'a str>,
}

impl<'a> Client<'a> {
    pub fn named(name: &'a str) -> Self {
        Self { name, ..Self::default() }
    }

    pub fn saved_without_a_yes(&self, store: &Store) -> usize {
        match self.said {
            Some(said) => store.count_saved_without_a_yes(said),
            None => store.count_saved_lately_without_a_yes(self.name, ONE_SITTING),
        }
    }

    pub fn origin(&self) -> Origin {
        Origin::of(self.name).said_in(self.said)
    }
}

pub fn told_exactly(
    question: &Question,
    shown: &[ToldNow],
    store: &Store,
    today: Date,
) -> Option<Vec<Change>> {
    let says_the_same = told_now(question, store, today) == shown;
    says_the_same.then(|| as_it_would_be_saved(question, store, today))
}

pub enum Judged {
    Waits(Box<Taken>),
    Small(Vec<Change>),
}

pub fn judged(
    store: &Store,
    changes: &[Change],
    client: Client<'_>,
    asks_always: bool,
    (now, today): (Timestamp, Date),
) -> life_core::Result<Judged> {
    store.validate(changes)?;
    never_from_an_assistant(changes)?;
    let all = one_star_a_day(store, changes.to_vec(), today);
    if !asks_always && !needs_consent(&all, store, client.saved_without_a_yes(store)) {
        return Ok(Judged::Small(all));
    }
    let Client { name: by, call, .. } = client;
    let asked = Asked { by, call, told: told(&all, store), changes: changes.to_vec(), now };
    Waiting::beside(store).ask(store, asked).map(|taken| Judged::Waits(Box::new(taken)))
}

pub fn save_while_small(
    store: &mut Store,
    changes: &[Change],
    client: Client<'_>,
    is_wanted: impl FnOnce() -> life_core::Result<()>,
) -> life_core::Result<Option<Vec<String>>> {
    let mut is_too_late = false;
    let saved = store.commit_from(Author::Llm, Some(client.origin()), |store| {
        is_wanted()?;
        is_too_late = needs_consent(changes, store, client.saved_without_a_yes(store));
        if is_too_late { Err(Error::invalid(ROOM_IS_TAKEN)) } else { Ok(changes.to_vec()) }
    });
    if is_too_late { Ok(None) } else { saved.map(Some) }
}

pub fn told_that_it_waits(taken: &Taken, caller: Caller) -> String {
    let question = &taken.question;
    let references = question.references();
    let told = question.told_to_an_assistant();
    let last = told.len().saturating_sub(references.len());
    let lines = told.iter().enumerate().map(|(at, told)| {
        let reference = at.checked_sub(last).and_then(|at| references.get(at));
        let makes = at.checked_sub(last).is_some_and(|at| question.is_new(at));
        match reference {
            Some(reference) if makes => format!("- {told} (will be ref {reference})"),
            Some(reference) => format!("- {told} (ref {reference})"),
            None => format!("- {told}"),
        }
    });
    let reference = &question.reference;
    let [how, withdraw] = [caller.waiting(reference), caller.undo(reference)];
    let begins = match (&question.answer, taken.waited_already) {
        (Some(_), _) => "This request was sent before and is answered already",
        (None, true) => "Waits for the person as before, the same request counts once, nothing is saved yet",
        (None, false) => "Waits for the person, nothing is saved yet",
    };
    format!(
        "{begins} (waiting {reference}):\n{}\nTell them to open Life and press ga. Do not send it again. To see what became of it: {how}. To withdraw it: {withdraw}",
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

fn is_taken_back(question: &Question, store: &Store) -> bool {
    let events = store.answers_to(&question.reference);
    !events.is_empty() && events.iter().all(|event| store.is_undone(event))
}

pub fn became(question: &Question, store: &Store, now: Timestamp) -> String {
    let told = match &question.answer {
        Some(Answer::Saved { at, refs, .. }) => {
            let since =
                if is_taken_back(question, store) { ", and taken back by the person since" } else { "" };
            format!("saved at {}, refs {}{since}", clock_of(*at, now), refs.join(", "))
        }
        Some(Answer::Refused { at, said }) if said.is_empty() => {
            format!("refused at {}, nothing was saved", clock_of(*at, now))
        }
        Some(Answer::Refused { at, said }) => {
            format!("refused at {}, nothing was saved. They say: {said}", clock_of(*at, now))
        }
        Some(Answer::Failed { why, .. }) => format!("not saved: {why}"),
        Some(Answer::Withdrawn { at }) => format!("withdrawn at {}, nothing was saved", clock_of(*at, now)),
        None if question.is_expired(now) => {
            format!("nobody answered in {DAYS_TO_ANSWER} days, nothing was saved")
        }
        None => format!("still waits, asked {}", ago(question.asked, now)),
    };
    format!("{}: {told}", question.reference)
}

pub fn with_what_was_asked(question: &Question, most: usize) -> String {
    let told = question.told_to_an_assistant();
    let lines = told.iter().take(most).map(|line| format!("- {}", shortened(line, LETTERS_OF_A_LINE)));
    let more = told.len().saturating_sub(most);
    let more = (more > 0).then(|| format!("- and {more} more"));
    lines.chain(more).collect::<Vec<_>>().join("\n")
}

pub fn told_of_waiting(
    store: &Store,
    reference: Option<&str>,
    now: Timestamp,
) -> Result<Option<String>, String> {
    let all = all_that_waits(store, reference, now)?;
    let most = if reference.is_some() { MOST_LINES_OF_ONE } else { MOST_LINES_OF_EACH };
    let told = all
        .iter()
        .map(|question| format!("{}\n{}", became(question, store, now), with_what_was_asked(question, most)));
    let told = told.collect::<Vec<_>>().join("\n");
    Ok((!told.is_empty()).then_some(told))
}

pub fn all_that_waits(
    store: &Store,
    reference: Option<&str>,
    now: Timestamp,
) -> Result<Vec<Question>, String> {
    let waiting = Waiting::beside(store);
    let Some(reference) = reference else { return Ok(waiting.open(now)) };
    match waiting.find(reference) {
        Some(found) => Ok(vec![found]),
        None if waiting.is_unreadable(reference) => {
            Err(format!("the request \"{reference}\" is damaged and cannot be read, send it again"))
        }
        None => Err(format!("no change \"{reference}\" has asked the person")),
    }
}

pub fn undo_own(
    store: &mut Store,
    word: Option<&str>,
    client: Client<'_>,
    needs_word: bool,
    now: Timestamp,
    is_wanted: impl Fn() -> life_core::Result<()>,
) -> life_core::Result<String> {
    is_wanted()?;
    if let Some(word) = word {
        store.refresh()?;
        if let Some(question) = Waiting::beside(store).withdraw(word, client.name, now)? {
            let asked = with_what_was_asked(&question, MOST_LINES_OF_EACH);
            return Ok(format!("Withdrawn, the person is not asked any more:\n{asked}"));
        }
    }
    let may = |store: &Store| {
        is_wanted()?;
        let Some((author, kinds)) = store.next_undo() else {
            return Err(Error::invalid("there is nothing to undo"));
        };
        let last = store.undo_word().unwrap_or_default();
        let origin = store.next_undo_origin();
        let refused = match (author, word) {
            (Author::Me, _) => "The last change was made by the person. They can press u to undo it.",
            _ if !may_undo(kinds) || origin.is_some_and(|origin| origin.approved) => {
                "The person approved that change. They can press u to undo it."
            }
            _ if origin.is_none_or(|origin| origin.from != client.name) => OF_ANOTHER,
            (_, Some(word)) if word != last => LAST_ONE_ONLY,
            (_, None) if needs_word => WORD_IS_MISSING,
            _ => return Ok(()),
        };
        Err(Error::invalid(refused))
    };
    let reverted = store.undo_from(Author::Llm, Some(client.origin()), may)?;
    Ok(reverted.map_or_else(String::new, |reverted| told_undone(&reverted)))
}

pub fn told_undone(reverted: &Reverted) -> String {
    let more = if reverted.count > 1 { format!(" and {} more", reverted.count - 1) } else { String::new() };
    format!("{} ({}){more}", reverted.text, reverted.kind)
}
