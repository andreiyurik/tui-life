pub mod memory;
pub mod note;
pub mod queue;
pub mod repeat;
pub mod typed;
pub mod undoing;

use jiff::Timestamp;
use life_core::Result;
use life_core::caller::Caller;
use life_core::guide;
use life_tools::before_and_after::BeforeAndAfter;
use memory::{AtWork, Exchange, Memory};
use queue::{Mentioned, Queue, Request};
use std::collections::BTreeSet;
use std::hash::{BuildHasher, RandomState};

#[derive(Debug, Default)]
pub struct Talk {
    queue: Queue,
    memory: Memory,
    topics_told: BTreeSet<&'static str>,
    is_told_of_before: bool,
    is_sent: bool,
}

pub fn new_request() -> String {
    format!("{:016x}", RandomState::new().hash_one(std::time::SystemTime::now()))
}

fn explained(topic: &str) -> Option<String> {
    let text = guide::topic(Caller::Tool, topic).ok()?;
    Some(format!("[Life explains this page]\n{}\n[End of the explanation]", text.trim()))
}

impl Talk {
    pub fn with(memory: Memory) -> Self {
        Self { memory, ..Self::default() }
    }

    pub fn queue(&self) -> &Queue {
        &self.queue
    }

    pub fn memory(&self) -> &Memory {
        &self.memory
    }

    pub fn ask(&mut self, request: Request) {
        self.queue.add(request);
    }

    pub fn start_next(&mut self) -> Option<&Request> {
        let started = self.queue.start_next();
        self.is_sent = self.is_sent && started.is_none();
        started
    }

    pub fn is_sent(&self) -> bool {
        self.is_sent
    }

    pub fn prompt(&mut self, with: Option<&str>, note: Option<String>, at: Timestamp) -> Option<String> {
        let request = self.queue.at_work().filter(|_| !self.is_sent)?.clone();
        self.is_sent = true;
        let is_first = !std::mem::replace(&mut self.is_told_of_before, true);
        let before = with.filter(|_| is_first).and_then(|with| self.memory.told_before(&request.said, with));
        let topic = request.topic.filter(|topic| self.topics_told.insert(topic)).and_then(explained);
        self.memory.add(Exchange {
            said: request.said,
            at,
            with: with.unwrap_or_default().to_owned(),
            you: request.shown,
            answer: String::new(),
            saved: Vec::new(),
            is_finished: false,
            at_work: Some(AtWork::on(request.mentioned, request.earlier)),
            is_forgotten: false,
        });
        let parts = [before, note, Some(request.whereabouts), topic, Some(request.message)];
        let parts: Vec<String> = parts.into_iter().flatten().filter(|part| !part.is_empty()).collect();
        Some(parts.join("\n\n"))
    }

    fn exchange_at_work(&mut self) -> Option<&mut Exchange> {
        self.memory.of(&self.queue.at_work()?.said)
    }

    pub fn hear(&mut self, text: &str) {
        if let Some(exchange) = self.exchange_at_work() {
            exchange.hear(text);
        }
    }

    pub fn correct(&mut self, words: &str, mentioned: Vec<Mentioned>) {
        if let Some(exchange) = self.exchange_at_work() {
            exchange.you = format!("{}\n{words}", exchange.you);
            if let Some(at_work) = &mut exchange.at_work {
                at_work.mentioned.extend(mentioned);
            }
        }
    }

    pub fn saved(&mut self, said: &str, told: &[String]) {
        if let Some(exchange) = self.memory.of(said) {
            exchange.saved.extend_from_slice(told);
        }
    }

    pub fn show_as_saved(&mut self, said: &str, shown: &[BeforeAndAfter]) {
        if let Some(at_work) = self.memory.of(said).and_then(|exchange| exchange.at_work.as_mut()) {
            at_work.shown.extend_from_slice(shown);
        }
    }

    pub fn take_what_was_cut_off(&mut self) -> Result<Vec<Exchange>> {
        self.memory.take_what_was_cut_off()
    }

    pub fn keep_as_new(&self, said: &str) -> Result<()> {
        self.memory.write_first(said)
    }

    pub fn keep(&self, said: &str) -> Result<()> {
        self.memory.write_again(said)
    }

    pub fn stop(&mut self) -> Vec<Request> {
        self.queue.stop();
        self.queue.take_waiting()
    }

    pub fn take_from_the_queue(&mut self, said: &str) -> Option<Request> {
        self.queue.remove(said)
    }

    pub fn failed(&self) -> Option<Request> {
        self.queue.at_work().filter(|_| self.is_sent && self.queue.wanted().is_some()).cloned()
    }

    pub fn finish(&mut self, is_answered: bool) -> Option<Request> {
        let was_sent = std::mem::take(&mut self.is_sent);
        let is_whole = was_sent && is_answered && self.queue.wanted().is_some();
        if let Some(exchange) = self.exchange_at_work() {
            exchange.is_finished |= is_whole;
            exchange.at_work = None;
        }
        self.queue.finish()
    }

    pub fn leave_the_session(&mut self) -> Vec<Request> {
        let was_sent = std::mem::take(&mut self.is_sent);
        self.topics_told.clear();
        self.is_told_of_before = false;
        if let Some(exchange) = self.exchange_at_work() {
            exchange.at_work = None;
        }
        let never_sent = self.queue.finish().filter(|_| !was_sent);
        never_sent.into_iter().chain(self.queue.take_waiting()).collect()
    }

    pub fn forget(&mut self) -> Result<()> {
        self.memory.forget()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    fn request(said: &str, topic: Option<&'static str>) -> Request {
        Request {
            said: said.to_owned(),
            shown: format!("ask {said}"),
            message: format!("do {said}"),
            whereabouts: "[It is Sunday]".to_owned(),
            topic,
            mentioned: Vec::new(),
            earlier: Vec::new(),
        }
    }

    fn prompt(talk: &mut Talk, said: &str) -> String {
        talk.ask(request(said, Some("money")));
        assert_eq!(talk.start_next().unwrap().said, said);
        let text = talk.prompt(Some("claude"), None, Timestamp::UNIX_EPOCH).unwrap();
        talk.keep_as_new(said).unwrap();
        text
    }

    fn finish(talk: &mut Talk) {
        let said = talk.finish(true).unwrap().said;
        talk.keep(&said).unwrap();
    }

    #[test]
    fn no_two_requests_share_a_name() {
        let names: BTreeSet<String> = (0..10_000).map(|_| new_request()).collect();
        assert_eq!(names.len(), 10_000);
    }

    #[test]
    fn a_new_session_hears_once_what_was_said_before() {
        const BEFORE: &str = "[What was said before";
        let folder = TempDir::new().unwrap();
        let mut talk = Talk::with(Memory::in_folder(folder.path()));
        assert!(!prompt(&mut talk, "one").contains(BEFORE));
        talk.hear("It is ");
        talk.hear("done");
        talk.saved("one", &["New task: Call Anna".to_owned()]);
        finish(&mut talk);
        let second = prompt(&mut talk, "two");
        assert!(!second.contains(BEFORE), "the session knows it already: {second}");
        finish(&mut talk);
        for mut talk in [Talk::with(Memory::in_folder(folder.path())), {
            talk.leave_the_session();
            talk
        }] {
            let first = prompt(&mut talk, "three");
            for told in ["ask one", "You answered: It is done", "New task: Call Anna", "ask two"] {
                assert!(first.contains(told), "no {told} in {first}");
            }
            assert!(!first.contains("They said: ask three") && first.ends_with("do three"), "{first}");
            finish(&mut talk);
            assert!(!prompt(&mut talk, "four").contains(BEFORE));
        }
    }

    #[test]
    fn a_page_is_explained_once_in_a_session_by_the_request_that_is_really_sent() {
        const EXPLAINED: &str = "[Life explains this page]";
        let mut talk = Talk::default();
        talk.ask(request("one", None));
        talk.ask(request("two", Some("money")));
        talk.start_next();
        assert!(!talk.prompt(Some("claude"), None, Timestamp::UNIX_EPOCH).unwrap().contains(EXPLAINED));
        talk.stop();
        talk.finish(true);
        assert!(prompt(&mut talk, "three").contains(EXPLAINED));
        talk.finish(true);
        assert!(!prompt(&mut talk, "four").contains(EXPLAINED));
        talk.leave_the_session();
        assert!(prompt(&mut talk, "five").contains(EXPLAINED));
    }

    #[test]
    fn a_session_that_ends_gives_back_only_what_it_never_got() {
        let shown = |requests: Vec<Request>| requests.into_iter().map(|one| one.said).collect::<Vec<_>>();
        let mut talk = Talk::default();
        talk.ask(request("one", None));
        talk.start_next();
        talk.ask(request("two", None));
        assert_eq!(shown(talk.leave_the_session()), ["one", "two"]);
        prompt(&mut talk, "three");
        assert!(talk.prompt(Some("claude"), None, Timestamp::UNIX_EPOCH).is_none(), "sent twice");
        talk.ask(request("four", None));
        assert_eq!(shown(talk.leave_the_session()), ["four"]);
        let cut = talk.memory().exchanges().last().unwrap();
        assert_eq!((cut.said.as_str(), cut.is_finished), ("three", false));
        assert!(talk.queue().at_work().is_none());
    }

    #[test]
    fn what_one_window_forgot_no_other_window_tells() {
        let folder = TempDir::new().unwrap();
        let mut left = Talk::with(Memory::in_folder(folder.path()));
        prompt(&mut left, "one");
        finish(&mut left);
        let mut right = Talk::with(Memory::in_folder(folder.path()));
        prompt(&mut right, "two");
        right.leave_the_session();
        left.forget().unwrap();
        right.keep("two").unwrap();
        assert!(Memory::in_folder(folder.path()).exchanges().is_empty(), "the erased talk was written again");
        let first = prompt(&mut right, "three");
        assert!(!first.contains("ask one") && !first.contains("ask two"), "{first}");
        right.leave_the_session();
        assert!(prompt(&mut right, "four").contains("ask three"));
    }

    #[test]
    fn nothing_is_told_while_it_is_unknown_who_hears_it() {
        let mut talk = Talk::default();
        for _ in 0..2 {
            talk.ask(request("one", None));
            talk.start_next();
            let text = talk.prompt(None, None, Timestamp::UNIX_EPOCH).unwrap();
            assert!(!text.contains("What was said before"), "{text}");
            talk.leave_the_session();
        }
    }

    #[test]
    fn a_stopped_or_failed_answer_is_kept_as_cut_off() {
        for (is_stopped, is_answered) in [(true, true), (false, false), (false, true)] {
            let mut talk = Talk::default();
            prompt(&mut talk, "one");
            talk.ask(request("two", None));
            if is_stopped {
                assert_eq!(talk.stop().into_iter().map(|request| request.said).collect::<Vec<_>>(), ["two"]);
            }
            talk.finish(is_answered);
            assert_eq!(talk.memory().exchanges()[0].is_finished, !is_stopped && is_answered);
        }
    }

    #[test]
    fn a_correction_stays_with_the_request_it_corrects() {
        let mut talk = Talk::default();
        prompt(&mut talk, "one");
        talk.correct("it was five", Vec::new());
        assert_eq!(talk.memory().exchanges()[0].you, "ask one\nit was five");
    }
}
