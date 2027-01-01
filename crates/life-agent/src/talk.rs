pub mod memory;
pub mod queue;

use jiff::Timestamp;
use life_core::Result;
use life_core::caller::Caller;
use life_core::guide;
use memory::{Exchange, Memory};
use queue::{Queue, Request};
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

    pub fn prompt(&mut self, with: &str, at: Timestamp) -> Option<String> {
        let request = self.queue.at_work().filter(|_| !self.is_sent)?.clone();
        self.is_sent = true;
        let is_first = !std::mem::replace(&mut self.is_told_of_before, true);
        let before = is_first.then(|| self.memory.told_before(&request.said, with)).flatten();
        let topic = request.topic.filter(|topic| self.topics_told.insert(topic)).and_then(explained);
        self.memory.add(Exchange {
            said: request.said,
            at,
            with: with.to_owned(),
            you: request.shown,
            answer: String::new(),
            saved: Vec::new(),
            is_finished: false,
        });
        let parts = [before, Some(request.whereabouts), topic, Some(request.message)];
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

    pub fn correct(&mut self, words: &str) {
        if let Some(exchange) = self.exchange_at_work() {
            exchange.you = format!("{}\n{words}", exchange.you);
        }
    }

    pub fn saved(&mut self, said: &str, told: &[String]) {
        if let Some(exchange) = self.memory.of(said) {
            exchange.saved.extend_from_slice(told);
        }
    }

    pub fn keep(&self, said: &str) -> Result<()> {
        self.memory.write(said)
    }

    pub fn stop(&mut self) {
        self.queue.stop();
        self.queue.take_waiting();
    }

    pub fn finish(&mut self) -> Option<Request> {
        let was_sent = std::mem::take(&mut self.is_sent);
        if let Some(exchange) = self.exchange_at_work().filter(|_| was_sent) {
            exchange.is_finished = true;
        }
        self.queue.finish()
    }

    pub fn leave_the_session(&mut self) -> Vec<Request> {
        let was_sent = std::mem::take(&mut self.is_sent);
        self.topics_told.clear();
        self.is_told_of_before = false;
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
        }
    }

    fn prompt(talk: &mut Talk, said: &str) -> String {
        talk.ask(request(said, Some("money")));
        assert_eq!(talk.start_next().unwrap().said, said);
        let text = talk.prompt("claude", Timestamp::UNIX_EPOCH).unwrap();
        talk.keep(said).unwrap();
        text
    }

    fn finish(talk: &mut Talk) {
        let said = talk.finish().unwrap().said;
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
        assert!(!talk.prompt("claude", Timestamp::UNIX_EPOCH).unwrap().contains(EXPLAINED));
        talk.stop();
        talk.finish();
        assert!(prompt(&mut talk, "three").contains(EXPLAINED));
        talk.finish();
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
        assert!(talk.prompt("claude", Timestamp::UNIX_EPOCH).is_none(), "sent twice");
        talk.ask(request("four", None));
        assert_eq!(shown(talk.leave_the_session()), ["four"]);
        let cut = talk.memory().exchanges().last().unwrap();
        assert_eq!((cut.said.as_str(), cut.is_finished), ("three", false));
        assert!(talk.queue().at_work().is_none());
    }

    #[test]
    fn a_correction_stays_with_the_request_it_corrects() {
        let mut talk = Talk::default();
        prompt(&mut talk, "one");
        talk.correct("it was five");
        assert_eq!(talk.memory().exchanges()[0].you, "ask one\nit was five");
    }
}
