use super::Ui;
use crate::choices::{Choice, Pick};
use crate::watching::{WatchShown, WatchWish};
use jiff::{SignedDuration, Timestamp};
use life_agent::garmin::{Garmin, KEY_PAGE, Outcome};
use life_agent::keys::{Forgotten, Secret};
use opentui::prelude::*;
use std::cell::{Cell, RefCell};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;

const OLD_WHEN_LIFE_OPENS: SignedDuration = SignedDuration::from_hours(1);
const OLD_WHEN_HEALTH_OPENS: SignedDuration = SignedDuration::from_hours(6);
const BREAK_BETWEEN_FETCHES: SignedDuration = SignedDuration::from_mins(1);
const NO_WATCH_IN_THE_DEMO: &str = "The demo has no watch. Start Life without --demo to connect one";

struct Wake;

enum News {
    Step,
    End(Outcome),
    KeyChecked(Result<(), String>),
}

pub(super) struct Watching {
    garmin: Option<Arc<Garmin>>,
    heard: Receiver<News>,
    tell: Sender<News>,
    is_fetching: Cell<bool>,
    is_by_hand: Cell<bool>,
    asked_at: Cell<Option<Timestamp>>,
    last_problem: RefCell<Option<String>>,
}

impl Watching {
    pub(super) fn new(garmin: Option<Arc<Garmin>>) -> Self {
        let (tell, heard) = channel();
        Self {
            garmin,
            heard,
            tell,
            is_fetching: Cell::new(false),
            is_by_hand: Cell::new(false),
            asked_at: Cell::new(None),
            last_problem: RefCell::default(),
        }
    }
}

impl Ui {
    pub(super) fn listen_to_the_watch(&self) {
        let ui = self.clone();
        self.0.app.on_message(move |_, _: &Wake| ui.hear_of_the_watch());
    }

    pub(super) fn begin_with_the_watch(&self) {
        let Some(garmin) = &self.0.watching.garmin else { return };
        let state = garmin.state();
        self.0.watching.last_problem.replace(state.problem.clone());
        self.show_the_watch();
        let today = (self.0.options.clock)().date();
        if let Some(end) = state.key_ends_soon(today).filter(|_| !state.is_refused) {
            self.say(&format!(
                "Your Garmin key ends on {}. Make a new one in Health",
                end.strftime("%-d %b")
            ));
        }
        self.fetch_if_older_than(OLD_WHEN_LIFE_OPENS);
    }

    pub(super) fn look_at_the_watch_again(&self) {
        self.fetch_if_older_than(OLD_WHEN_HEALTH_OPENS);
    }

    fn fetch_if_older_than(&self, age: SignedDuration) {
        let Some(garmin) = &self.0.watching.garmin else { return };
        let now = (self.0.options.clock)().timestamp();
        if !self.has_just_asked(now) && garmin.state().is_due(now, age) {
            self.start_to_fetch(false);
        }
    }

    fn has_just_asked(&self, now: Timestamp) -> bool {
        let asked = self.0.watching.asked_at.get();
        asked.is_some_and(|asked| now.duration_since(asked).abs() < BREAK_BETWEEN_FETCHES)
    }

    fn show_the_watch(&self) {
        let Some(garmin) = &self.0.watching.garmin else { return };
        let state = garmin.state();
        let now = (self.0.options.clock)();
        let shown = WatchShown::of(&state, self.0.watching.is_fetching.get(), &now);
        self.0.screen.update(|screen| screen.health.watch = shown);
    }

    fn in_the_background(&self, work: impl FnOnce(&dyn Fn(News)) + Send + 'static) {
        let (proxy, tell) = (self.0.app.proxy(), self.0.watching.tell.clone());
        thread::spawn(move || {
            work(&|news| {
                let _ = tell.send(news);
                let _ = proxy.send(Wake);
            });
        });
    }

    fn start_to_fetch(&self, is_by_hand: bool) {
        let watching = &self.0.watching;
        let Some(garmin) = watching.garmin.clone() else { return };
        watching.is_by_hand.set(is_by_hand);
        watching.asked_at.set(Some((self.0.options.clock)().timestamp()));
        watching.is_fetching.set(true);
        self.show_the_watch();
        self.in_the_background(move |tell| {
            let outcome = garmin.fetch(|| tell(News::Step));
            tell(News::End(outcome));
        });
    }

    fn hear_of_the_watch(&self) {
        while let Ok(news) = self.0.watching.heard.try_recv() {
            match news {
                News::Step => self.refresh(),
                News::End(outcome) => {
                    self.0.watching.is_fetching.set(false);
                    self.refresh();
                    self.tell_how_the_fetch_ended(&outcome);
                }
                News::KeyChecked(Ok(())) => {
                    self.close_the_key_window();
                    self.say("Garmin is connected. The last year comes in now");
                    self.start_to_fetch(false);
                }
                News::KeyChecked(Err(problem)) => {
                    if !self.tell_the_key_window(&problem) {
                        self.say(&problem);
                    }
                }
            }
        }
        self.show_the_watch();
    }

    fn tell_how_the_fetch_ended(&self, outcome: &Outcome) {
        let watching = &self.0.watching;
        let problem = watching.garmin.as_ref().and_then(|garmin| garmin.state().problem);
        let is_told = watching.last_problem.replace(problem.clone()) == problem;
        let is_by_hand = watching.is_by_hand.get();
        match (outcome, problem) {
            (Outcome::NotConnected, _) => {}
            (Outcome::Busy, _) if is_by_hand => self.say("Another window of Life is fetching now"),
            (Outcome::Done(_), Some(problem)) if is_by_hand || !is_told => self.say(&problem),
            (Outcome::Done(fetched), None) if is_by_hand => {
                let count = fetched.values;
                let mut said = match count {
                    0 => "Nothing new from Garmin".to_owned(),
                    1 => "1 new value from Garmin".to_owned(),
                    _ => format!("{count} new values from Garmin"),
                };
                if fetched.skipped > 0 {
                    said.push_str(&format!(". {} hard to believe and left out", fetched.skipped));
                }
                self.say(&said);
            }
            _ => {}
        }
    }

    pub(super) fn open_the_watch(&self) {
        let Some(garmin) = &self.0.watching.garmin else { return self.say(NO_WATCH_IN_THE_DEMO) };
        if !garmin.state().is_connected {
            return self.open_the_key_window();
        }
        let choices = [
            ("Fetch now", WatchWish::Fetch, "The last two weeks again"),
            ("New key", WatchWish::NewKey, "When the old one ends"),
            ("Disconnect", WatchWish::Disconnect, "Forgets the key, keeps your numbers"),
        ];
        let choices = choices.map(|(title, wish, about)| Choice::new(title, Pick::Watch(wish)).aside(about));
        self.choose("Garmin", Vec::new(), choices.into(), None);
    }

    pub(super) fn fetch_from_the_watch(&self) {
        let Some(garmin) = &self.0.watching.garmin else { return self.say(NO_WATCH_IN_THE_DEMO) };
        if !garmin.state().is_connected {
            return self.open_the_key_window();
        }
        if self.0.watching.is_fetching.get() {
            return self.say("Life is fetching from Garmin now");
        }
        if self.has_just_asked((self.0.options.clock)().timestamp()) {
            return self.say("Life asked Garmin less than a minute ago");
        }
        self.start_to_fetch(true);
    }

    pub(super) fn grant_to_the_watch(&self, wish: WatchWish) {
        match wish {
            WatchWish::Fetch => self.fetch_from_the_watch(),
            WatchWish::NewKey => self.open_the_key_window(),
            WatchWish::Disconnect => {
                let Some(garmin) = &self.0.watching.garmin else { return };
                match garmin.disconnect() {
                    Ok(Forgotten::NotSeen) => self.say(
                        "Disconnected. Your numbers stay. The key was not seen in the password storage: it may be locked, look there too",
                    ),
                    Ok(Forgotten::Gone) => {
                        self.say("Disconnected. Your numbers stay. Delete the key in Garmin Connect too");
                    }
                    Err(problem) => self.say(&problem),
                }
                self.show_the_watch();
            }
        }
    }

    pub(super) fn open_the_key_page(&self) {
        if let Err(error) = (self.0.options.open_link)(KEY_PAGE) {
            self.tell_the_key_window(&format!("The browser did not open: {error}. The page is {KEY_PAGE}"));
        }
    }

    pub(super) fn check_the_key(&self, key: Secret, days_it_works: i32) {
        let Some(garmin) = self.0.watching.garmin.clone() else { return };
        self.in_the_background(move |tell| tell(News::KeyChecked(garmin.connect(key, days_it_works))));
    }
}
