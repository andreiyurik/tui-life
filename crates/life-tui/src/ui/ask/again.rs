use super::Ui;
use life_agent::talk::queue::Request;
use life_agent::talk::repeat::Edited;
use life_core::Change;
use life_core::event::Action;
use life_tools::before_and_after::Length;
use life_tools::describe::before_and_after;

const IS_IN_THE_LINE_AGAIN: &str = "Your words are in the line again";
const MOST_NAMES: usize = 4;

impl Ui {
    fn line_now(&self) -> String {
        self.0.talk.window.input.text()
    }

    pub(in crate::ui) fn is_a_returned_line(&self) -> bool {
        self.0.talk.returned.borrow().is_some()
    }

    fn edited(&self) -> Edited {
        let returned = self.0.talk.returned.borrow();
        returned.as_ref().map_or(Edited::Nowhere, |back| back.edited_as(&self.line_now()))
    }

    fn earlier(&self) -> Vec<String> {
        self.0.talk.returned.borrow().as_ref().map(|back| back.saids.clone()).unwrap_or_default()
    }

    fn is_anything_saved_for(&self, saids: &[String]) -> bool {
        let store = self.0.store.borrow();
        saids.iter().any(|said| !store.still_saved_for(said).is_empty())
    }

    pub(in crate::ui) fn is_partly_saved(&self) -> bool {
        self.is_anything_saved_for(&self.earlier())
    }

    pub(in crate::ui) fn what_is_left_to_ask(&self) -> &'static str {
        match self.edited() {
            Edited::Nowhere => "ask for the rest",
            Edited::AddedTo => "ask for the rest and the new words",
            Edited::Rewritten => "ask",
        }
    }

    pub(in crate::ui) fn let_the_returned_line_go(&self) {
        self.0.talk.offers_a_task.set(false);
        if self.0.talk.returned.take().is_some() {
            self.tell_what_is_saved_now();
        }
    }

    pub(in crate::ui) fn forget_what_was_saved_before(&self) {
        if let Some(returned) = &mut *self.0.talk.returned.borrow_mut() {
            returned.saids.clear();
        }
    }

    pub(in crate::ui) fn send_with_what_is_saved(&self, text: &str, message: &str) {
        let earlier = self.earlier();
        let message = match &*self.0.talk.returned.borrow() {
            Some(returned) => {
                let store = self.0.store.borrow();
                let saved: Vec<_> = earlier.iter().flat_map(|said| store.still_saved_for(said)).collect();
                returned.with_what_is_saved(&saved, text, message)
            }
            None => message.to_owned(),
        };
        let mentioned = self.0.talk.mentions.borrow().in_text(text);
        self.write_in_the_line("");
        self.keep_the_line();
        self.send(text, &message, mentioned, earlier);
    }

    pub(in crate::ui) fn give_back(&self, requests: Vec<Request>) -> bool {
        let saids = requests.iter().flat_map(Request::all_saids).collect();
        self.give_back_words(requests.into_iter().map(|request| request.shown).collect(), saids)
    }

    pub(in crate::ui) fn give_back_words(&self, words: Vec<String>, saids: Vec<String>) -> bool {
        if words.is_empty() {
            return false;
        }
        let typed = self.line_now();
        let typed_too = (!typed.is_empty()).then_some(&typed);
        let whole = words.iter().chain(typed_too).cloned().collect::<Vec<_>>().join("\n");
        let before = self.0.talk.returned.take().unwrap_or_default();
        self.0.talk.returned.replace(Some(before.with(&typed, words, saids)));
        self.write_in_the_line(&whole);
        true
    }

    fn names_saved_for(&self, saids: &[String]) -> Vec<String> {
        let store = self.0.store.borrow();
        let (mut names, mut deleted): (Vec<String>, usize) = (Vec::new(), 0);
        for action in saids.iter().flat_map(|said| store.still_saved_for(said)) {
            match action {
                Action::Set { kind, reference, fields } => {
                    let change = Change::set(kind, reference.clone(), fields.clone());
                    let shown = before_and_after(&[change], &store);
                    names.extend(shown.iter().map(|change| change.in_two_columns(Length::Short).name));
                }
                Action::Drop { .. } => deleted += 1,
                Action::Undo { .. } => {}
            }
        }
        let mut told: Vec<String> = Vec::new();
        for name in names {
            if !told.contains(&name) {
                told.push(name);
            }
        }
        match deleted {
            0 => {}
            1 => told.push("one deletion".to_owned()),
            more => told.push(format!("{more} deletions")),
        }
        told
    }

    fn told_of_a_returned_request(&self, saids: &[String]) -> String {
        let names = self.names_saved_for(saids);
        let is_in_the_line = saids.last().is_some_and(|said| self.earlier().contains(said));
        let more = names.len().saturating_sub(MOST_NAMES);
        let more = if more > 0 { format!(" and {more} more") } else { String::new() };
        let saved = names.iter().take(MOST_NAMES).cloned().collect::<Vec<_>>().join(", ");
        match (names.is_empty(), is_in_the_line) {
            (true, true) => format!("{IS_IN_THE_LINE_AGAIN}. Nothing of it is saved"),
            (true, false) => "Nothing of it is saved".to_owned(),
            (false, false) => format!("Saved already: {saved}{more}"),
            (false, true) => {
                let asks = match self.edited() {
                    Edited::Nowhere => {
                        format!("{IS_IN_THE_LINE_AGAIN}, and Enter asks only for the rest")
                    }
                    Edited::AddedTo => {
                        format!("{IS_IN_THE_LINE_AGAIN}. Enter asks for the rest and the new words")
                    }
                    Edited::Rewritten => "Enter asks for what the line says now".to_owned(),
                };
                format!("Saved already: {saved}{more}. {asks}")
            }
        }
    }

    pub(in crate::ui) fn tell_what_is_saved_now(&self) {
        self.0.talk.window.tell_of_returned_requests(|saids| self.told_of_a_returned_request(saids));
    }

    pub(in crate::ui) fn show_what_came_back_with_the_draft(&self) {
        let saids = self.earlier();
        let Some(last) = saids.last().filter(|_| self.is_anything_saved_for(&saids)) else { return };
        let window = &self.0.talk.window;
        window.begin(last, self.line_now().trim());
        window.came_back(last, saids.clone());
        self.tell_what_is_saved_now();
    }
}
