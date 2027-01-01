use super::Ui;
use super::row_for;
use super::whereabouts::topic_of;
use crate::ask::mention::Mentions;
use crate::ask::{AskWindow, NOT_SAVED, Tone, Undone};
use crate::key_row::How;
use crate::screen::{LEAST_FOR_A_SIGN, RowId, Sign};
use crate::theme::Palette;
use life_agent::agent::{Agent, Standing, ToolServer};
use life_agent::desk::{Desk, Note, Reply};
use life_agent::keys::Keys;
use life_agent::on_this_computer::{CAUTION_VARIABLE, DESK_VARIABLE};
use life_agent::preferences::Preferences;
use life_agent::session::{Ending, Link, Models, Report, Session, Trouble};
use life_agent::talk::memory::Memory;
use life_agent::talk::queue::{Mentioned, Request};
use life_agent::talk::repeat::Repeats;
use life_agent::talk::typed::Typed;
use life_agent::talk::undoing::Undoing;
use life_agent::talk::{Talk, new_request};
use life_core::need::NeedType;
use life_core::store::TakenBack;
use life_core::{Author, Change, Error, Origin};
use life_tools::before_and_after::BeforeAndAfter;
use life_tools::describe::before_and_after;
use life_tools::outside::IN_THE_CHAT;
use life_tools::person::Answer;
use opentui::prelude::*;
use serde_json::Value;
use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

const BETWEEN_PROVIDER_AND_MODEL: &str = " / ";
const TALK_FOLDER: &str = "assistant";
const BACK_IN_THE_LINE: &str = "What was not sent is in the line again";
const CUT_OFF: &str = "The last request was cut off";
const NOTHING_OF_IT_WAS_SAVED: &str = "Nothing of it was saved, and your words are in the line again";
const SOME_OF_IT_WAS_SAVED: &str = "Something of it was saved. Ctrl+Z takes it back";
const STOP_IT_FIRST: &str = "It is still at work. Ctrl+C stops it, then Ctrl+Z takes it back";
pub(super) const CHANGED_MEANWHILE: &str =
    "It changed while you looked, so nothing was saved yet. This is how it is now";
const TOOLS_ARGUMENT: &str = "tools";
const PULSE: Duration = Duration::from_millis(120);
const LONGEST_WAIT_FOR_A_LATE_CALL: Duration = Duration::from_secs(3);
const LONGEST_WAIT_FOR_A_STOP: Duration = Duration::from_secs(5);
const LEAST_BETWEEN_TWO_STOPS: Duration = Duration::from_secs(1);
const LONG_SILENCE: Duration = Duration::from_secs(60);
const LIT_FOR: Duration = Duration::from_secs(7);
const LIT_SOFTLY_FOR: Duration = Duration::from_secs(2);
const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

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
    pub(super) is_returned: Cell<bool>,
    pub(super) returned: RefCell<Vec<String>>,
    pub(super) repeats: RefCell<Repeats>,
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
        let mut repeats = Repeats::default();
        for exchange in memory.exchanges().iter().filter(|one| !one.is_finished && one.at_work.is_none()) {
            repeats.break_off(&exchange.said, &exchange.you);
        }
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
            is_returned: Cell::new(false),
            returned: RefCell::default(),
            repeats: RefCell::new(repeats),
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
            heard,
            tell,
        }
    }

    pub(super) fn is_asking(&self) -> bool {
        !self.proposals.borrow().is_empty()
    }

    fn agent(&self) -> Agent {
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

    pub(super) fn tell_what_was_cut_off(&self) {
        let talk = &self.0.talk;
        let taken = talk.talk.borrow_mut().take_what_was_cut_off();
        let cut_off = taken.unwrap_or_else(|error| {
            self.complain(&format!("Could not read the last talk: {error}"));
            Vec::new()
        });
        for exchange in cut_off {
            let said = &exchange.said;
            talk.repeats.borrow_mut().break_off(said, &exchange.you);
            let (shown, mentioned) =
                exchange.at_work.map(|at_work| (at_work.shown, at_work.mentioned)).unwrap_or_default();
            talk.mentions.borrow_mut().remember(mentioned);
            talk.window.begin(said, &exchange.you);
            talk.ended.set(Some(Ended::Failed));
            if !self.0.store.borrow().has_saved_for(said) {
                talk.window.tell(&format!("{CUT_OFF}\n{NOTHING_OF_IT_WAS_SAVED}"), Tone::Problem);
                self.give_back_words(vec![exchange.you]);
                continue;
            }
            talk.undoing.borrow_mut().saved(said);
            let told = if shown.is_empty() {
                format!("{CUT_OFF}\n{SOME_OF_IT_WAS_SAVED}")
            } else {
                CUT_OFF.to_owned()
            };
            talk.window.save(said, &shown);
            talk.window.tell(&told, Tone::Problem);
        }
        self.show_the_sign();
    }

    pub(super) fn correct_the_request(&self, words: &str) {
        let talk = &self.0.talk;
        talk.talk.borrow_mut().correct(words, talk.mentions.borrow().in_text(words));
        if let Some(said) = self.request_at_work() {
            talk.window.correct(&said, words);
        }
    }

    pub(super) fn preferences(&self) -> Preferences {
        self.0.talk.preferences.borrow().clone()
    }

    pub(super) fn keep_preferences(&self, preferences: &Preferences) {
        if *self.0.talk.preferences.borrow() != *preferences {
            self.0.talk.preferences.replace(preferences.clone());
            self.remember_choice();
            self.show_hints();
        }
    }

    pub(super) fn remember_choice(&self) {
        let saved = self.0.talk.preferences.borrow().save(&self.0.options.assistant.folder);
        if let Err(error) = saved {
            self.complain(&format!("Could not remember the choice: {error}"));
        }
    }

    pub(super) fn choose_model(&self, wanted: &str) {
        let talk = &self.0.talk;
        let setting = talk.models.borrow().as_ref().and_then(|models| {
            let known = models.choices.iter().any(|model| model.id == wanted);
            known.then(|| models.setting.clone())
        });
        let Some(setting) = setting else {
            talk.window
                .tell(&format!("There is no model {wanted}. Type /model to choose one"), Tone::Problem);
            return;
        };
        if let Some(line) = &*talk.line.borrow() {
            line.session.choose_model(&setting, wanted);
            talk.choices_without_an_answer.update(|open| open + 1);
            talk.is_ready.set(false);
        }
        let agent = talk.agent();
        talk.preferences.borrow_mut().prefer_model(agent, wanted);
        self.remember_choice();
    }

    pub(super) fn start_again(&self) {
        let never_sent = self.end_session();
        self.0.talk.window.clear();
        self.0.talk.undoing.borrow_mut().forget();
        self.0.talk.models.take();
        if self.give_back(never_sent) {
            self.0.talk.window.tell(BACK_IN_THE_LINE, Tone::Quiet);
        }
        self.show_hints();
    }

    fn end_session(&self) -> Vec<Request> {
        let talk = &self.0.talk;
        talk.conversation.set(talk.conversation.get() + 1);
        talk.line.take();
        talk.is_ready.set(false);
        talk.choices_without_an_answer.set(0);
        talk.stopped_at.set(None);
        talk.waits_for_a_call_since.set(None);
        let at_work = talk.talk.borrow().queue().at_work().cloned();
        let never_sent = talk.talk.borrow_mut().leave_the_session();
        if let Some(Request { said, shown, .. }) = at_work {
            talk.repeats.borrow_mut().break_off(&said, &shown);
            talk.window.finish(&said);
            self.keep_the_talk(&said);
        }
        self.show_the_queue();
        self.drop_proposals();
        self.enter(Phase::Resting);
        never_sent
    }

    fn end_session_after(&self, problem: &str, failed: Option<Request>) {
        let of_the_failed = failed.as_ref().map(|failed| failed.said.clone());
        let given_back = failed.into_iter().chain(self.end_session()).collect();
        let is_back = self.give_back(given_back);
        self.0.talk.offers_a_task.set(is_back);
        self.show_hints();
        let told = of_the_failed.as_ref().map(|said| self.told_of_the_line_again(said));
        let told = told.unwrap_or_else(|| BACK_IN_THE_LINE.to_owned());
        let text = if is_back { format!("{problem}\n{told}") } else { problem.to_owned() };
        match of_the_failed {
            Some(said) => self.0.talk.window.tell_of(&said, &text, Tone::Problem),
            None => self.0.talk.window.tell(&text, Tone::Problem),
        }
    }

    fn drop_proposals(&self) {
        for proposal in self.0.talk.proposals.take() {
            let _ = proposal.reply.send(&Answer::Refused(String::new()));
        }
        self.show_proposal();
    }

    pub(super) fn send(&self, shown: &str, message: &str, mentioned: Vec<Mentioned>, again: Vec<String>) {
        let said = new_request();
        self.0.talk.repeats.borrow_mut().ask_again(&said, again);
        self.0.talk.talk.borrow_mut().ask(Request {
            said,
            shown: shown.to_owned(),
            message: message.to_owned(),
            whereabouts: self.whereabouts(),
            topic: self.0.screen.with(topic_of),
            mentioned,
        });
        self.take_the_next_request();
    }

    fn take_the_next_request(&self) {
        let talk = &self.0.talk;
        let started = talk.talk.borrow_mut().start_next().cloned();
        if let Some(Request { said, shown, .. }) = started {
            talk.window.begin(&said, &shown);
            talk.window.set_to_work(&said);
        }
        self.show_the_queue();
        if talk.talk.borrow().queue().at_work().is_none() {
            talk.tell_the_desk_what_is_wanted();
            self.enter(Phase::Resting);
        } else if talk.line.borrow().is_none() {
            self.start_session();
        } else if talk.is_ready.get() {
            self.send_what_is_at_work();
        } else if !talk.is_busy() {
            self.enter(Phase::Starting);
        }
        self.show_status();
    }

    fn send_what_is_at_work(&self) {
        let talk = &self.0.talk;
        let said = {
            let talk = talk.talk.borrow();
            talk.queue().wanted().filter(|_| !talk.is_sent()).map(str::to_owned)
        };
        let Some(said) = said else { return };
        self.enter(Phase::Thinking);
        let now = self.0.app.now();
        let since = talk.waits_for_a_call_since.get().unwrap_or(now);
        let tell = self.teller();
        let may_begin =
            talk.line.borrow().as_ref().is_none_or(|line| {
                line.desk.begin_or_tell_once_quiet(&said, move || tell(Heard::NoCallIsOpen))
            });
        if !may_begin && now.duration_since(since) < LONGEST_WAIT_FOR_A_LATE_CALL {
            talk.waits_for_a_call_since.set(Some(since));
            return;
        }
        talk.waits_for_a_call_since.set(None);
        talk.last_heard.set(Some(now));
        talk.tell_the_desk_what_is_wanted();
        let with = talk.agent().hears_as(talk.models.borrow().as_ref());
        let prompt = talk.talk.borrow_mut().prompt(with.as_deref(), self.now().timestamp());
        let Some(prompt) = prompt else { return };
        let kept = talk.talk.borrow().keep_as_new(&said);
        self.complain_if_not_kept(kept);
        let is_sent = talk.line.borrow().as_ref().is_some_and(|line| line.session.prompt(&[prompt]));
        if !is_sent {
            self.hear_trouble(Trouble::Left(String::new()));
        }
    }

    fn keep_the_talk(&self, said: &str) {
        let kept = self.0.talk.talk.borrow().keep(said);
        self.complain_if_not_kept(kept);
    }

    fn complain_if_not_kept(&self, kept: life_core::Result<()>) {
        if let Err(error) = kept {
            self.complain(&format!("Could not keep this talk for later: {error}"));
        }
    }

    fn finish_the_request(&self, is_answered: bool) -> Option<Request> {
        let talk = &self.0.talk;
        let finished = talk.talk.borrow_mut().finish(is_answered);
        talk.stopped_at.set(None);
        talk.waits_for_a_call_since.set(None);
        talk.tell_the_desk_what_is_wanted();
        if let Some(finished) = &finished {
            match is_answered {
                true => talk.repeats.borrow_mut().answered(&finished.said),
                false => talk.repeats.borrow_mut().break_off(&finished.said, &finished.shown),
            }
            let ended = if is_answered { Ended::Answered } else { Ended::Failed };
            talk.ended.set((!talk.is_open.get()).then_some(ended));
            talk.window.finish(&finished.said);
            self.keep_the_talk(&finished.said);
        }
        finished
    }

    fn request_at_work(&self) -> Option<String> {
        self.0.talk.talk.borrow().queue().at_work().map(|request| request.said.clone())
    }

    pub(super) fn start_session(&self) {
        let talk = &self.0.talk;
        if talk.is_busy() {
            return;
        }
        self.enter(Phase::Starting);
        match self.connect() {
            Ok(line) => {
                talk.line.replace(Some(line));
            }
            Err(problem) => self.end_session_after(&problem, None),
        }
    }

    fn teller(&self) -> impl Fn(Heard) + Send + Clone + 'static {
        let talk = &self.0.talk;
        let (conversation, proxy, tell) = (talk.conversation.get(), self.0.app.proxy(), talk.tell.clone());
        move |heard| {
            let _ = tell.send((conversation, heard));
            let _ = proxy.send(Wake);
        }
    }

    fn connect(&self) -> Result<Line, String> {
        let talk = &self.0.talk;
        let (report, note) = (self.teller(), self.teller());
        self.open_line(
            talk.agent(),
            move |heard| report(Heard::Report(heard)),
            move |heard, reply| note(Heard::Note(heard, reply)),
        )
    }

    pub(super) fn open_line(
        &self,
        agent: Agent,
        report: impl Fn(Report) + Send + 'static,
        note: impl Fn(Note, Reply) + Send + Clone + 'static,
    ) -> Result<Line, String> {
        let talk = &self.0.talk;
        let desk = Desk::open(note).map_err(|error| format!("Life could not open its desk: {error}"))?;
        let mut environment = {
            let store = self.0.store.borrow();
            let root = std::path::absolute(store.root()).map_err(|error| error.to_string())?;
            vec![
                ("LIFE_DIR".to_owned(), root.display().to_string()),
                ("LIFE_DEVICE".to_owned(), store.device().to_owned()),
            ]
        };
        environment.push((DESK_VARIABLE.to_owned(), desk.socket().display().to_string()));
        if talk.preferences.borrow().asks_always {
            environment.push((CAUTION_VARIABLE.to_owned(), "1".to_owned()));
        }
        let tools = ToolServer {
            program: self.0.options.assistant.program.clone(),
            arguments: vec![TOOLS_ARGUMENT.to_owned()],
            environment,
        };
        let (link, opening) = (self.0.options.assistant.connect)(agent, &tools)?;
        Ok(Line { session: Session::open(link, opening, report), desk })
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
                self.finish_the_request(matches!(ending, Ending::Done | Ending::Declined));
                self.drop_proposals();
                let name = talk.agent().name();
                match ending {
                    Ending::Done => {}
                    Ending::Stopped => talk.window.tell("Stopped", Tone::Quiet),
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

    fn be_ready(&self) {
        if !self.0.talk.is_ready.replace(true) {
            self.take_the_next_request();
        }
    }

    fn prefer(&self, model: &str) -> bool {
        let talk = &self.0.talk;
        let (models, line) = (talk.models.borrow(), talk.line.borrow());
        let (Some(models), Some(line)) = (&*models, &*line) else { return false };
        let is_known = models.choices.iter().any(|known| known.id == model);
        if is_known {
            line.session.choose_model(&models.setting, model);
            talk.choices_without_an_answer.update(|open| open + 1);
        }
        is_known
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
            if let Some(Request { said, .. }) = &failed {
                let told = self.told_of_the_line_again(said);
                talk.window.tell_of(said, &format!("{text}\n{told}"), Tone::Problem);
            }
            let is_back = self.give_back(failed.into_iter().collect());
            talk.offers_a_task.set(is_back);
            self.show_hints();
            self.take_the_next_request();
        }
    }

    fn hear_note(&self, note: Note, reply: Reply) {
        let talk = &self.0.talk;
        match note {
            Note::Looked(what) => {
                if let Some(said) = self.request_at_work() {
                    talk.window.look_at(&said, &what);
                }
            }
            Note::Saved { said, shown } => {
                self.show_what_was_saved(&said, &shown);
                self.refresh();
                self.light_what_changed_for(&said);
            }
            Note::TookBack { said, told } => {
                self.remember_what_was_saved(&said, std::slice::from_ref(&told));
                talk.window.tell(&format!("✓ {told}"), Tone::Good);
                self.refresh();
            }
            Note::Opens { said, view } => {
                let answer = self.open_for_the_assistant(&said, &view);
                let _ = reply.send(&answer);
            }
            Note::Asks { said, .. } if talk.talk.borrow().queue().wanted() != Some(said.as_str()) => {
                let _ = reply.send(&Answer::Refused(String::new()));
            }
            Note::Asks { said, changes, shown } => {
                talk.proposals.borrow_mut().push_back(Proposal { said, changes, shown, reply });
                if talk.proposals.borrow().len() == 1 {
                    self.show_proposal();
                }
                if !talk.is_open.get() && self.size().0 < LEAST_FOR_A_SIGN {
                    let name = talk.agent().name();
                    self.say(&format!("{name} wants to save something. Press Ctrl+L to look"));
                }
                self.show_the_sign();
            }
        }
    }

    fn show_proposal(&self) {
        let talk = &self.0.talk;
        let proposals = talk.proposals.borrow();
        talk.window.show_card(proposals.front().map(|proposal| proposal.shown.as_slice()));
        drop(proposals);
        self.show_the_sign();
        self.show_hints();
    }

    pub(super) fn agree(&self) {
        let talk = &self.0.talk;
        if !talk.window.card.may_be_saved() {
            return;
        }
        let Some(proposal) = talk.proposals.borrow_mut().pop_front() else { return };
        let origin = Origin::of(IN_THE_CHAT).approved().said_in(Some(&proposal.said));
        let mut looks_different = None;
        let saved = self.0.store.borrow_mut().commit_from(Author::Llm, Some(origin), |store| {
            let now = before_and_after(&proposal.changes, store);
            if now != proposal.shown {
                looks_different = Some(now);
                return Err(Error::invalid(CHANGED_MEANWHILE));
            }
            Ok(proposal.changes.clone())
        });
        if let Some(shown) = looks_different {
            talk.window.tell(CHANGED_MEANWHILE, Tone::Problem);
            talk.proposals.borrow_mut().push_front(Proposal { shown, ..proposal });
            self.reload();
            self.show_proposal();
            return;
        }
        let answer = match saved {
            Ok(references) => {
                self.show_what_was_saved(&proposal.said, &proposal.shown);
                Answer::Saved(references)
            }
            Err(error) => {
                talk.window.tell(&format!("Not saved: {error}"), Tone::Problem);
                Answer::Failed(error.to_string())
            }
        };
        let _ = proposal.reply.send(&answer);
        self.reload();
        self.light_what_changed_for(&proposal.said);
        self.show_proposal();
    }

    fn show_what_was_saved(&self, said: &str, shown: &[BeforeAndAfter]) {
        self.0.talk.undoing.borrow_mut().saved(said);
        let for_an_assistant: Vec<String> = shown.iter().map(BeforeAndAfter::for_an_assistant).collect();
        self.0.talk.talk.borrow_mut().show_as_saved(said, shown);
        self.remember_what_was_saved(said, &for_an_assistant);
        self.0.talk.window.save(said, shown);
    }

    pub(super) fn light_what_changed_for(&self, said: &str) {
        let changed = self.0.store.borrow().changed_for(said);
        let mut rows: Vec<RowId> =
            changed.iter().filter_map(|(change, reference)| row_for(change, reference)).collect();
        rows.extend(changed.iter().filter_map(|(change, _)| budget_touched_by(change)).flatten());
        let turn = self.0.talk.turn_of_the_light.get() + 1;
        self.0.talk.turn_of_the_light.set(turn);
        self.0.screen.update(|screen| (screen.lit, screen.is_lit_softly) = (rows, false));
        for (after, is_over) in [(LIT_FOR, false), (LIT_FOR + LIT_SOFTLY_FOR, true)] {
            let ui = self.clone();
            self.0.app.set_timeout(after, move |_| {
                if ui.0.talk.turn_of_the_light.get() == turn {
                    ui.0.screen.update(|screen| {
                        screen.is_lit_softly = true;
                        if is_over {
                            screen.lit.clear();
                        }
                    });
                }
            });
        }
    }

    fn remember_what_was_saved(&self, said: &str, told: &[String]) {
        self.0.talk.talk.borrow_mut().saved(said, told);
        self.keep_the_talk(said);
    }

    pub(super) fn refuse(&self, said: &str) {
        let Some(proposal) = self.0.talk.proposals.borrow_mut().pop_front() else { return };
        if said.is_empty() {
            self.0.talk.window.tell(NOT_SAVED, Tone::Quiet);
        }
        let _ = proposal.reply.send(&Answer::Refused(said.to_owned()));
        self.show_proposal();
    }

    pub(super) fn stop_the_assistant(&self) {
        let talk = &self.0.talk;
        let now = self.0.app.now();
        match talk.stopped_at.get() {
            Some(stopped) if now.duration_since(stopped) >= LEAST_BETWEEN_TWO_STOPS => {
                self.close_an_agent_that_does_not_stop();
                return;
            }
            Some(_) => return,
            None => {}
        }
        let waiting = talk.talk.borrow_mut().stop();
        self.show_the_queue();
        let is_back = self.give_back(waiting);
        if is_back {
            talk.window.tell(BACK_IN_THE_LINE, Tone::Quiet);
        }
        if talk.phase.get() == Phase::Starting {
            self.end_session();
            talk.window.tell("Stopped", Tone::Quiet);
            return;
        }
        talk.tell_the_desk_what_is_wanted();
        if !talk.talk.borrow().is_sent() {
            self.finish_the_request(false);
            self.enter(Phase::Resting);
            talk.window.tell("Stopped", Tone::Quiet);
            return;
        }
        if let Some(line) = &*talk.line.borrow() {
            line.session.stop();
        }
        talk.stopped_at.set(Some(now));
        self.drop_proposals();
    }

    fn close_an_agent_that_does_not_stop(&self) {
        let name = self.0.talk.agent().name();
        self.end_session_after(
            &format!("{name} did not stop, so Life closed it. Your next message starts it again"),
            None,
        );
    }

    fn watch_the_waits(&self) {
        let talk = &self.0.talk;
        let now = self.0.app.now();
        let has_lasted = |since: Option<Instant>, most: Duration| {
            since.is_some_and(|since| now.duration_since(since) >= most)
        };
        if has_lasted(talk.stopped_at.get(), LONGEST_WAIT_FOR_A_STOP) {
            self.close_an_agent_that_does_not_stop();
        } else if has_lasted(talk.waits_for_a_call_since.get(), LONGEST_WAIT_FOR_A_LATE_CALL) {
            self.send_what_is_at_work();
        } else if !talk.proposals.borrow().is_empty() {
            talk.last_heard.set(Some(now));
        } else if has_lasted(talk.last_heard.get(), LONG_SILENCE) {
            talk.last_heard.set(None);
            let name = talk.agent().name();
            let text = format!("{name} has said nothing for a minute. Wait, or press Ctrl+C and ask again");
            talk.window.tell(&text, Tone::Quiet);
        }
    }

    fn enter_if_busy(&self, phase: Phase) {
        if self.0.talk.is_busy() {
            self.enter(phase);
        }
    }

    fn enter(&self, phase: Phase) {
        let talk = &self.0.talk;
        let was = talk.phase.replace(phase);
        if was != phase {
            self.show_hints();
        }
        if phase != Phase::Resting && was == Phase::Resting {
            talk.last_heard.set(Some(self.0.app.now()));
        }
        if phase != Phase::Resting && !talk.is_pulsing.replace(true) {
            self.pulse();
        }
    }

    fn pulse(&self) {
        let talk = &self.0.talk;
        self.show_the_sign();
        if !talk.is_busy() {
            talk.is_pulsing.set(false);
            return;
        }
        talk.frame.set((talk.frame.get() + 1) % FRAMES.len());
        self.watch_the_waits();
        self.show_status();
        let ui = self.clone();
        self.0.app.set_timeout(PULSE, move |_| ui.pulse());
    }

    pub(super) fn show_the_sign(&self) {
        let talk = &self.0.talk;
        let sign = match talk.ended.get() {
            _ if talk.is_open.get() => None,
            _ if talk.is_asking() => Some(Sign { text: "● waits for your yes".to_owned(), how: How::Warn }),
            _ if talk.is_busy() => {
                Some(Sign { text: format!("{} working", FRAMES[talk.frame.get()]), how: How::Told })
            }
            Some(Ended::Answered) => Some(Sign { text: "✓ answered".to_owned(), how: How::Good }),
            Some(Ended::Failed) => Some(Sign { text: "● did not finish".to_owned(), how: How::Warn }),
            None => None,
        };
        if self.0.screen.with(|screen| screen.sign != sign) {
            self.0.screen.update(|screen| screen.sign = sign);
        }
    }

    fn show_status(&self) {
        let talk = &self.0.talk;
        let at_work = talk.talk.borrow().queue().at_work().map(|request| request.said.clone());
        let does = match talk.phase.get() {
            _ if talk.stopped_at.get().is_some() => "stopping",
            Phase::Resting => return,
            Phase::Starting => "starting",
            Phase::Thinking | Phase::Writing => "working",
        };
        if let Some(said) = at_work {
            talk.window.show_work(&said, FRAMES[talk.frame.get()], does);
        }
    }

    pub(super) fn show_the_queue(&self) {
        let talk = self.0.talk.talk.borrow();
        let waiting = talk.queue().waiting().map(|request| (request.said.clone(), request.shown.clone()));
        self.0.talk.window.show_waiting(&waiting.collect::<Vec<_>>());
    }

    pub(super) fn take_from_the_queue(&self, said: Option<&str>) {
        let taken = {
            let mut talk = self.0.talk.talk.borrow_mut();
            let last = talk.queue().waiting().last().map(|request| request.said.clone());
            said.map(str::to_owned).or(last).and_then(|said| talk.take_from_the_queue(&said))
        };
        self.show_the_queue();
        self.give_back(taken.into_iter().collect());
        self.show_hints();
    }

    pub(super) fn step_through_requests(&self, is_done_again: bool) {
        let talk = &self.0.talk;
        let said = {
            let undoing = talk.undoing.borrow();
            let said = if is_done_again { undoing.to_do_again() } else { undoing.to_take_back() };
            said.map(str::to_owned)
        };
        let Some(said) = said else {
            talk.window.tell(&TakenBack { is_done_again, ..TakenBack::default() }.told(), Tone::Quiet);
            return;
        };
        if talk.talk.borrow().queue().at_work().is_some_and(|request| request.said == said) {
            talk.window.tell(STOP_IT_FIRST, Tone::Quiet);
            return;
        }
        let stepped = {
            let mut store = self.0.store.borrow_mut();
            if is_done_again { store.redo_said(&said) } else { store.undo_said(&said) }
        };
        match stepped {
            Ok(back) => {
                talk.undoing.borrow_mut().step(is_done_again);
                let undone = match (is_done_again, back.stays.is_empty()) {
                    (true, true) => Undone::No,
                    (false, true) => Undone::Wholly,
                    (_, false) => Undone::Partly,
                };
                talk.window.take_back(&said, undone, &back.told());
                self.reload();
                self.light_what_changed_for(&said);
                self.show_hints();
            }
            Err(error) => talk.window.tell(&error.not_saved(), Tone::Problem),
        }
    }

    pub(super) fn show_who_answers(&self) {
        let talk = &self.0.talk;
        let (agent, models) = (talk.agent(), talk.models.borrow());
        let preferences = talk.preferences.borrow();
        let chosen = preferences.model(agent).map(|chosen| {
            let known = models.as_ref().map(|models| models.current_name().to_owned());
            let name = known.unwrap_or_else(|| chosen.to_owned());
            let short = name.rsplit(BETWEEN_PROVIDER_AND_MODEL).next().unwrap_or(&name);
            format!(", {short}")
        });
        let goes = agent.where_words_go(models.as_ref(), preferences.address(agent));
        talk.window.show_who_answers(format!("{}{}, {goes}", agent.name(), chosen.unwrap_or_default()));
    }

    pub fn is_assistant_busy(&self) -> bool {
        self.0.talk.is_busy()
    }

    pub fn proposal(&self) -> Option<Vec<String>> {
        let proposals = self.0.talk.proposals.borrow();
        proposals.front().map(|proposal| proposal.shown.iter().map(BeforeAndAfter::in_one_line).collect())
    }
}

fn budget_touched_by(change: &Change) -> Option<[RowId; 2]> {
    match change {
        Change::Set { kind, fields, .. } if kind == "transaction" => {
            let category = fields.get("category")?.as_str()?.to_owned();
            Some([RowId::Need(NeedType::Budget, category.clone()), RowId::Budget(category)])
        }
        _ => None,
    }
}
