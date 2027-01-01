use serde::{Deserialize, Serialize};
use std::collections::VecDeque;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mentioned {
    pub shown: String,
    pub kind: String,
    pub reference: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub said: String,
    pub shown: String,
    pub message: String,
    pub whereabouts: String,
    pub topic: Option<&'static str>,
    pub mentioned: Vec<Mentioned>,
    pub earlier: Vec<String>,
}

impl Request {
    pub fn all_saids(&self) -> Vec<String> {
        self.earlier.iter().chain([&self.said]).cloned().collect()
    }
}

#[derive(Debug, Default)]
pub struct Queue {
    at_work: Option<Request>,
    is_stopped: bool,
    waiting: VecDeque<Request>,
}

impl Queue {
    pub fn add(&mut self, request: Request) {
        self.waiting.push_back(request);
    }

    pub fn start_next(&mut self) -> Option<&Request> {
        if self.at_work.is_some() {
            return None;
        }
        self.at_work = self.waiting.pop_front();
        self.at_work.as_ref()
    }

    pub fn at_work(&self) -> Option<&Request> {
        self.at_work.as_ref()
    }

    pub fn wanted(&self) -> Option<&str> {
        self.at_work.as_ref().filter(|_| !self.is_stopped).map(|request| request.said.as_str())
    }

    pub fn stop(&mut self) {
        self.is_stopped = self.at_work.is_some();
    }

    pub fn finish(&mut self) -> Option<Request> {
        self.is_stopped = false;
        self.at_work.take()
    }

    pub fn waiting(&self) -> impl ExactSizeIterator<Item = &Request> {
        self.waiting.iter()
    }

    pub fn remove(&mut self, said: &str) -> Option<Request> {
        let at = self.waiting.iter().position(|request| request.said == said)?;
        self.waiting.remove(at)
    }

    pub fn take_waiting(&mut self) -> Vec<Request> {
        self.waiting.drain(..).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Is {
        Waiting,
        Working,
        Stopped,
    }

    fn named(said: &str) -> Request {
        Request { said: said.to_owned(), ..Request::default() }
    }

    fn saids<'a>(requests: impl IntoIterator<Item = &'a Request>) -> Vec<String> {
        requests.into_iter().map(|request| request.said.clone()).collect()
    }

    #[test]
    fn only_one_request_is_at_work_and_the_others_follow_in_their_order() {
        let mut queue = Queue::default();
        for said in ["one", "two", "three"] {
            queue.add(named(said));
        }
        assert_eq!(queue.start_next().unwrap().said, "one");
        assert!(queue.start_next().is_none());
        assert_eq!(saids(queue.waiting()), ["two", "three"]);
        queue.stop();
        assert_eq!((queue.wanted(), queue.at_work().unwrap().said.as_str()), (None, "one"));
        assert!(queue.start_next().is_none(), "a stopped request holds the place until it has ended");
        queue.finish();
        assert_eq!(queue.start_next().unwrap().said, "two");
        assert_eq!(queue.wanted(), Some("two"));
        assert!(queue.remove("two").is_none(), "what is at work can only be stopped");
        assert!(queue.remove("three").is_some());
        queue.finish();
        assert!(queue.start_next().is_none() && queue.at_work().is_none());
    }

    #[test]
    fn the_queue_follows_a_simple_model_in_any_order() {
        let mut seed: u64 = 5;
        let mut random = |most: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % most
        };
        let mut queue = Queue::default();
        let mut model: Vec<(String, Is)> = Vec::new();
        for step in 0..20_000 {
            let in_state =
                |model: &[(String, Is)], state: fn(Is) -> bool| model.iter().position(|(_, is)| state(*is));
            let busy = in_state(&model, |is| is != Is::Waiting);
            match random(8) {
                0..3 => {
                    queue.add(named(&step.to_string()));
                    model.push((step.to_string(), Is::Waiting));
                }
                3 | 4 => {
                    let next = in_state(&model, |is| is == Is::Waiting).filter(|_| busy.is_none());
                    let started = queue.start_next().map(|request| request.said.clone());
                    assert_eq!(started, next.map(|at| model[at].0.clone()), "step {step}");
                    if let Some(at) = next {
                        model[at].1 = Is::Working;
                    }
                }
                5 => {
                    let finished = queue.finish().map(|request| request.said);
                    assert_eq!(finished, busy.map(|at| model.remove(at).0), "step {step}");
                }
                6 => {
                    queue.stop();
                    if let Some(at) = busy {
                        model[at].1 = Is::Stopped;
                    }
                }
                _ if random(20) == 0 => {
                    let taken = saids(&queue.take_waiting());
                    let waiting = model.iter().filter(|(_, is)| *is == Is::Waiting);
                    assert_eq!(taken, waiting.map(|(said, _)| said.clone()).collect::<Vec<_>>());
                    model.retain(|(_, is)| *is != Is::Waiting);
                }
                _ if !model.is_empty() => {
                    let at = random(model.len());
                    let is_waiting = model[at].1 == Is::Waiting;
                    let removed = queue.remove(&model[at].0);
                    assert_eq!(removed.is_some(), is_waiting, "step {step}");
                    if is_waiting {
                        model.remove(at);
                    }
                }
                _ => {}
            }
            let of = |wanted: Is| model.iter().filter(move |(_, is)| *is == wanted).map(|(said, _)| said);
            assert_eq!(queue.wanted(), of(Is::Working).next().map(String::as_str), "step {step}");
            assert_eq!(saids(queue.waiting()), of(Is::Waiting).cloned().collect::<Vec<_>>(), "step {step}");
        }
    }
}
