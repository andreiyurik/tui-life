use crate::ask::Tone;
use crate::ui::Ui;
use life_agent::answerer::{Answerer, News, Staying};
use life_tools::before_and_after::BeforeAndAfter;
use std::cell::{Cell, RefCell};
use std::sync::mpsc::channel;

const FROM_THE_PHONE: &str = "Asked on your phone";

struct Wake;

struct Saved {
    id: String,
    words: String,
    shown: Vec<BeforeAndAfter>,
}

#[derive(Default)]
pub(super) struct Phone {
    staying: RefCell<Option<Staying>>,
    is_at_work: Cell<bool>,
    saved: RefCell<Vec<Saved>>,
}

impl Phone {
    pub(super) fn is_at_work(&self) -> bool {
        self.is_at_work.get()
    }
}

impl Ui {
    pub fn answer_the_phone(&self, answerer: Answerer) {
        let (tell, heard) = channel();
        let ui = self.clone();
        self.0.app.on_message(move |_, _: &Wake| {
            while let Ok(news) = heard.try_recv() {
                ui.hear_of_the_phone(news);
            }
        });
        let proxy = self.0.app.proxy();
        let staying = answerer.stay(move |news| {
            if tell.send(news).is_ok() {
                let _ = proxy.send(Wake);
            }
        });
        self.0.talk.phone.staying.replace(Some(staying));
    }

    pub fn stop_answering_the_phone(&self) {
        self.0.talk.phone.staying.take();
    }

    fn hear_of_the_phone(&self, news: News) {
        let talk = &self.0.talk;
        match news {
            News::Began { .. } => {
                talk.phone.is_at_work.set(true);
                self.begin_to_pulse();
            }
            News::Saved { id, words, shown } => {
                talk.phone.saved.borrow_mut().push(Saved { id, words, shown });
                self.reload();
                if !talk.is_open.get() && !talk.is_busy() {
                    self.show_what_the_phone_saved();
                }
            }
            News::Ended { .. } => {
                talk.phone.is_at_work.set(false);
                self.show_the_sign();
            }
        }
    }

    pub(in crate::ui) fn show_what_the_phone_saved(&self) {
        let talk = &self.0.talk;
        for Saved { id, words, shown } in talk.phone.saved.take() {
            if !talk.window.has_turn(&id) {
                talk.window.begin(&id, &words);
                talk.window.tell_of(&id, FROM_THE_PHONE, Tone::Quiet);
            }
            talk.window.save(&id, &shown);
            talk.undoing.borrow_mut().saved(&id);
        }
    }
}
