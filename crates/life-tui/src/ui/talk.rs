mod approval;
mod phone;
mod requests;
mod session;
mod signs;

use super::Ui;
use crate::ask::mention::Mentions;
use crate::ask::{AskWindow, Tone};
use crate::theme::Palette;
use life_agent::agent::{Agent, Standing, ToolServer};
use life_agent::desk::{Desk, Note, Reply};
use life_agent::keys::Keys;
use life_agent::preferences::Preferences;
use life_agent::session::{Ending, Link, Models, Report, Session, Trouble};
use life_agent::talk::Talk;
use life_agent::talk::memory::Memory;
use life_agent::talk::repeat::Returned;
use life_agent::talk::typed::Typed;
use life_agent::talk::undoing::Undoing;
use life_core::Change;
use life_tools::before_and_after::BeforeAndAfter;
use opentui::prelude::*;
use phone::Phone;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const TALK_FOLDER: &str = "assistant";
pub(super) const CHANGED_MEANWHILE: &str =
    "It changed while you looked, so nothing was saved yet. This is how it is now";
const LONGEST_WAIT_FOR_A_LATE_CALL: Duration = Duration::from_secs(3);

pub type Connect = Box<dyn Fn(Agent, &ToolServer) -> Result<(Link, Value), String>>;
pub type Stand = Arc<dyn Fn(Agent) -> Standing + Send + Sync>;

pub struct Assistant {
    pub connect: Connect,
    pub standing: Stand,
    pub keys: Arc<Keys>,
    pub program: PathBuf,
    pub folder: PathBuf,
}

struct Wake;

enum Heard {
    Report(Report),
    Note(Note, Reply),
    NoCallIsOpen,
}

pub(super) struct Line {
    session: Session,
    desk: Desk,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Written {
    #[default]
    ByHand,
    TooFastForAHand,
    BeforeTheCard,
    BySomethingElse,
    BySpeech,
}

struct Proposal {
    said: String,
    changes: Vec<Change>,
    shown: Vec<BeforeAndAfter>,
    reply: Reply,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Resting,
    Starting,
    Thinking,
    Writing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Ended {
    Answered,
    Failed,
}

pub(super) struct Talking {
    pub(super) window: AskWindow,
    pub(super) is_open: Cell<bool>,
    pub(super) is_strip: Cell<bool>,
    pub(super) came_from: RefCell<Option<AnyWidget>>,
    pub(super) tip: Cell<Option<usize>>,
    pub(super) ended: Cell<Option<Ended>>,
    pub(super) typed: RefCell<Typed>,
    pub(super) turn_of_the_draft: Cell<u64>,
    turn_of_the_light: Cell<u64>,
    pub(super) mentions: RefCell<Mentions>,
    pub(super) offers_a_task: Cell<bool>,
    pub(super) returned: RefCell<Option<Returned>>,
    pub(super) is_the_note_sent: Cell<bool>,
    pub(super) written: Cell<Written>,
    pub(super) wants_an_answer: Cell<bool>,
    pub(super) choice_shown_at: Cell<Option<Instant>>,
    phase: Cell<Phase>,
    frame: Cell<usize>,
    is_pulsing: Cell<bool>,
    conversation: Cell<u64>,
    pub(super) line: RefCell<Option<Line>>,
    is_ready: Cell<bool>,
    choices_without_an_answer: Cell<usize>,
    stopped_at: Cell<Option<Instant>>,
    waits_for_a_call_since: Cell<Option<Instant>>,
    last_heard: Cell<Option<Instant>>,
    pub(super) models: RefCell<Option<Models>>,
    pub(super) talk: RefCell<Talk>,
    pub(super) undoing: RefCell<Undoing>,
    proposals: RefCell<VecDeque<Proposal>>,
    pub(super) preferences: RefCell<Preferences>,
    phone: Phone,
    heard: Receiver<(u64, Heard)>,
    tell: Sender<(u64, Heard)>,
}

impl Talking {
    pub(super) fn new(app: &App, palette: Palette, folder: &Path, is_demo: bool) -> Self {
        let (tell, heard) = channel();
        let own = folder.join(TALK_FOLDER);
        let (memory, typed) = match is_demo {
            true => (Memory::default(), Typed::default()),
            false => (Memory::in_folder(&own), Typed::in_folder(&own)),
        };
        Self {
            window: AskWindow::new(app, palette),
            is_open: Cell::new(false),
            is_strip: Cell::new(false),
            came_from: RefCell::default(),
            tip: Cell::new(None),
            ended: Cell::new(None),
            typed: RefCell::new(typed),
            turn_of_the_draft: Cell::new(0),
            turn_of_the_light: Cell::new(0),
            mentions: RefCell::default(),
            offers_a_task: Cell::new(false),
            returned: RefCell::default(),
            is_the_note_sent: Cell::new(false),
            written: Cell::default(),
            wants_an_answer: Cell::new(false),
            choice_shown_at: Cell::new(None),
            phase: Cell::new(Phase::Resting),
            frame: Cell::new(0),
            is_pulsing: Cell::new(false),
            conversation: Cell::new(0),
            line: RefCell::default(),
            is_ready: Cell::new(false),
            choices_without_an_answer: Cell::new(0),
            stopped_at: Cell::new(None),
            waits_for_a_call_since: Cell::new(None),
            last_heard: Cell::new(None),
            models: RefCell::default(),
            talk: RefCell::new(Talk::with(memory)),
            undoing: RefCell::default(),
            proposals: RefCell::default(),
            preferences: RefCell::new(Preferences::load(folder)),
            phone: Phone::default(),
            heard,
            tell,
        }
    }

    pub(super) fn cards(&self) -> usize {
        self.proposals.borrow().len()
    }

    pub(super) fn is_asking(&self) -> bool {
        !self.proposals.borrow().is_empty()
    }

    pub(super) fn agent(&self) -> Agent {
        self.preferences.borrow().agent()
    }

    pub(super) fn is_busy(&self) -> bool {
        self.phase.get() != Phase::Resting
    }

    fn tell_the_desk_what_is_wanted(&self) {
        if let Some(line) = &*self.line.borrow() {
            line.desk.work_for(self.talk.borrow().queue().wanted());
        }
    }
}

impl Ui {
    pub(super) fn listen_to_the_assistant(&self) {
        let ui = self.clone();
        self.0.app.on_message(move |_, _: &Wake| ui.hear());
    }

    fn hear(&self) {
        while let Ok((conversation, heard)) = self.0.talk.heard.try_recv() {
            if conversation != self.0.talk.conversation.get() {
                continue;
            }
            self.0.talk.last_heard.set(Some(self.0.app.now()));
            match heard {
                Heard::NoCallIsOpen if self.0.talk.is_ready.get() => self.send_what_is_at_work(),
                Heard::NoCallIsOpen => {}
                Heard::Report(report) => self.hear_report(report),
                Heard::Note(note, reply) => self.hear_note(note, reply),
            }
        }
    }

    fn hear_report(&self, report: Report) {
        let talk = &self.0.talk;
        match report {
            Report::Ready(models) => {
                let preferred = talk.preferences.borrow().model(talk.agent()).map(str::to_owned);
                let current = models.as_ref().map(|models| models.current.clone());
                talk.models.replace(models);
                self.show_hints();
                let preferred = preferred.filter(|preferred| Some(preferred) != current.as_ref());
                let is_choosing = preferred.is_some_and(|preferred| self.prefer(&preferred));
                self.suggest_in_the_window();
                if !is_choosing {
                    self.be_ready();
                }
            }
            Report::Thinking => self.enter_if_busy(Phase::Thinking),
            Report::Said(text) => {
                talk.talk.borrow_mut().hear(&text);
                if let Some(said) = self.request_at_work() {
                    talk.window.hear(&said, &text);
                }
                self.enter_if_busy(Phase::Writing);
            }
            Report::Barred(tool) => {
                let text = format!("{} tried to use {tool}. It may only use Life", talk.agent().name());
                talk.window.tell(&text, Tone::Problem);
            }
            Report::Models(models) => {
                talk.models.replace(Some(models));
                self.show_hints();
            }
            Report::ModelChosen(models) => {
                match models {
                    Some(models) => drop(talk.models.replace(Some(models))),
                    None => {
                        if let Some(models) = &mut *talk.models.borrow_mut() {
                            models.current.clear();
                        }
                    }
                }
                self.show_hints();
                self.hear_that_a_choice_was_answered();
            }
            Report::ModelRefused(problem) => {
                talk.window.tell(&format!("The model stays as it was: {problem}"), Tone::Problem);
                self.hear_that_a_choice_was_answered();
            }
            Report::Finished(ending) => {
                let was_told_to_stop = talk.stopped_at.get().is_some();
                let finished = self.finish_the_request(matches!(ending, Ending::Done | Ending::Declined));
                self.drop_proposals();
                let name = talk.agent().name();
                match ending {
                    Ending::Done if !was_told_to_stop => {}
                    Ending::Done | Ending::Stopped => {
                        talk.window.tell_it_stopped(finished.as_ref().map(|finished| finished.said.as_str()));
                    }
                    Ending::CutShort => {
                        talk.window.tell("The answer was cut short. Ask to go on", Tone::Quiet);
                    }
                    Ending::Declined => {
                        talk.window.tell(&format!("{name} declined to answer this"), Tone::Problem);
                    }
                }
                self.take_the_next_request();
            }
            Report::Failed(trouble) => self.hear_trouble(trouble),
        }
    }

    fn hear_that_a_choice_was_answered(&self) {
        let open = &self.0.talk.choices_without_an_answer;
        open.set(open.get().saturating_sub(1));
        if open.get() == 0 {
            self.be_ready();
        }
    }

    fn hear_trouble(&self, trouble: Trouble) {
        let talk = &self.0.talk;
        let agent = talk.agent();
        let was_starting = talk.phase.get() == Phase::Starting;
        let was_busy = talk.is_busy();
        let (text, is_over) = match trouble {
            Trouble::NeedsLogin => {
                (format!("{} needs you to log in. {}", agent.name(), agent.how_to_log_in()), true)
            }
            Trouble::Problem(problem) => (format!("{}: {problem}", agent.name()), was_starting),
            Trouble::Left(last) if last.is_empty() => {
                (format!("{} stopped. Your next message starts it again", agent.name()), true)
            }
            Trouble::Left(last) => (format!("{} stopped: {last}", agent.name()), true),
        };
        if is_over && was_busy {
            let failed = talk.talk.borrow().failed();
            self.end_session_after(&text, failed);
        } else if is_over {
            self.end_session();
        } else if was_busy {
            let failed = self.finish_the_request(false);
            self.drop_proposals();
            if let Some(failed) = &failed {
                talk.window.tell_of(&failed.said, &text, Tone::Problem);
                talk.window.came_back(&failed.said, failed.all_saids());
            }
            let is_back = self.give_back(failed.into_iter().collect());
            self.tell_what_is_saved_now();
            talk.offers_a_task.set(is_back);
            self.show_hints();
            self.take_the_next_request();
        }
    }
}
