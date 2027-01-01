use super::Ui;
use life_agent::talk::queue::Request;
use life_agent::talk::repeat::only_the_rest;

const IS_IN_THE_LINE_AGAIN: &str = "Your words are in the line again";
const MOST_NAMES: usize = 4;

impl Ui {
    fn saids_of(&self, text: &str) -> Vec<String> {
        let talk = &self.0.talk;
        let mut saids = talk.repeats.borrow().of(text);
        if self.is_a_returned_line() {
            saids.extend(talk.returned.borrow().iter().cloned());
        }
        saids.sort();
        saids.dedup();
        saids
    }

    fn is_a_returned_line(&self) -> bool {
        self.0.talk.is_returned.get() && !self.0.talk.typed.borrow().is_walking()
    }

    fn keep_only_saved(&self, mut saids: Vec<String>) -> Vec<String> {
        let store = self.0.store.borrow();
        saids.retain(|said| !store.still_saved_for(said).is_empty());
        saids
    }

    pub(in crate::ui) fn is_partly_saved(&self, text: &str) -> bool {
        !self.keep_only_saved(self.saids_of(text)).is_empty()
    }

    pub(in crate::ui) fn is_for_the_assistant_again(&self, text: &str) -> bool {
        self.is_a_returned_line() || self.is_partly_saved(text)
    }

    pub(in crate::ui) fn forget_what_was_returned(&self) {
        self.0.talk.is_returned.set(false);
        self.0.talk.returned.borrow_mut().clear();
    }

    pub(in crate::ui) fn send_the_rest(&self, text: &str, message: &str) {
        let talk = &self.0.talk;
        let saids = self.saids_of(text);
        let message = {
            let store = self.0.store.borrow();
            let saved: Vec<_> = saids.iter().flat_map(|said| store.still_saved_for(said)).collect();
            only_the_rest(&saved, message)
        };
        let mentioned = talk.mentions.borrow().in_text(text);
        self.write_in_the_line("");
        self.keep_the_line();
        self.send(text, &message, mentioned, saids);
    }

    pub(in crate::ui) fn give_back(&self, requests: Vec<Request>) -> bool {
        let talk = &self.0.talk;
        for request in &requests {
            let mut repeats = talk.repeats.borrow_mut();
            repeats.break_off(&request.said, &request.shown);
            talk.returned.borrow_mut().extend(repeats.all_with(&request.said));
        }
        self.give_back_words(requests.into_iter().map(|request| request.shown).collect())
    }

    pub(in crate::ui) fn give_back_words(&self, mut words: Vec<String>) -> bool {
        if words.is_empty() {
            return false;
        }
        let typed = self.0.talk.window.input.text();
        words.extend((!typed.is_empty()).then_some(typed));
        self.0.talk.is_returned.set(true);
        self.write_in_the_line(&words.join("\n"));
        true
    }

    pub(in crate::ui) fn told_of_the_line_again(&self, said: &str) -> String {
        let saids = self.keep_only_saved(self.0.talk.repeats.borrow().all_with(said));
        if saids.is_empty() {
            return format!("{IS_IN_THE_LINE_AGAIN}. Nothing of it was saved");
        }
        let names = self.0.talk.window.names_saved_for(&saids);
        let more = names.len().saturating_sub(MOST_NAMES);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        let names = names.into_iter().take(MOST_NAMES).collect::<Vec<_>>().join(", ");
        format!("Saved already: {names}{more}. {IS_IN_THE_LINE_AGAIN}, and Enter asks only for the rest")
    }
}
