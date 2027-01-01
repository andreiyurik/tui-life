use super::Ui;
use crate::card::Pressed;
use crate::chat::{ChatPanel, Tone, width_in};
use crate::keys::on_us_layout;
use crate::orders::{self, Order};
use crate::page::Page;
use crate::screen::{RowId, Screen};
use crate::suggestions::SuggestionList;
use crate::theme::Palette;
use life_agent::agent::{Agent, Standing, ToolServer};
use life_agent::desk::{Desk, Note, Reply};
use life_agent::keys::Keys;
use life_agent::on_this_computer::{CAUTION_VARIABLE, DESK_VARIABLE};
use life_agent::preferences::Preferences;
use life_agent::session::{Ending, Link, Models, Report, Session, Trouble};
use life_agent::talk::memory::Memory;
use life_agent::talk::queue::Request;
use life_agent::talk::{Talk, new_request};
use life_core::filter::Filter;
use life_core::views::TasksView;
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
const CHANGED_MEANWHILE: &str =
    "It changed while you looked, so nothing was saved yet. This is how it is now";
const TOOLS_ARGUMENT: &str = "tools";
const PULSE: Duration = Duration::from_millis(120);
const LONGEST_WAIT_FOR_A_LATE_CALL: Duration = Duration::from_secs(3);
const LONGEST_WAIT_FOR_A_STOP: Duration = Duration::from_secs(5);
const LEAST_BETWEEN_TWO_STOPS: Duration = Duration::from_secs(1);
const LONG_SILENCE: Duration = Duration::from_secs(60);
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

pub(super) struct Chat {
    pub(super) panel: ChatPanel,
    is_open: Cell<bool>,
    phase: Cell<Phase>,
    frame: Cell<usize>,
    is_pulsing: Cell<bool>,
    conversation: Cell<u64>,
    line: RefCell<Option<Line>>,
    is_ready: Cell<bool>,
    choices_without_an_answer: Cell<usize>,
    stopped_at: Cell<Option<Instant>>,
    waits_for_a_call_since: Cell<Option<Instant>>,
    last_heard: Cell<Option<Instant>>,
    models: RefCell<Option<Models>>,
    talk: RefCell<Talk>,
    proposals: RefCell<VecDeque<Proposal>>,
    preferences: RefCell<Preferences>,
    heard: Receiver<(u64, Heard)>,
    tell: Sender<(u64, Heard)>,
}

impl Chat {
    pub(super) fn new(app: &App, palette: Palette, folder: &Path, is_demo: bool) -> Self {
        let (tell, heard) = channel();
        let memory = if is_demo { Memory::default() } else { Memory::in_folder(folder.join(TALK_FOLDER)) };
        Self {
            panel: ChatPanel::new(app, palette),
            is_open: Cell::new(false),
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
            proposals: RefCell::default(),
            preferences: RefCell::new(Preferences::load(folder)),
            heard,
            tell,
        }
    }

    pub(super) fn view(&self) -> &View {
        &self.panel.panel
    }

    pub(super) fn has_focus(&self) -> bool {
        self.panel.input.is_focused()
    }

    pub(super) fn is_open(&self) -> bool {
        self.is_open.get()
    }

    pub(super) fn apply_palette(&self, palette: Palette) {
        self.panel.apply_palette(palette);
    }

    pub(super) fn place(&self, window: (i32, i32)) -> i32 {
        if !self.is_open() {
            return window.0;
        }
        self.panel.place(window);
        let left = window.0 - width_in(window.0);
        if left > 0 { left } else { window.0 }
    }

    fn agent(&self) -> Agent {
        self.preferences.borrow().agent()
    }

    fn is_busy(&self) -> bool {
        self.phase.get() != Phase::Resting
    }

    fn tell_the_desk_what_is_wanted(&self) {
        if let Some(line) = &*self.line.borrow() {
            line.desk.work_for(self.talk.borrow().queue().wanted());
        }
    }
}

impl Ui {
    pub(super) fn listen_to_chat(&self) {
        let chat = &self.0.chat;
        chat.panel.input.bind("alt+enter", EditorAction::Newline).bind("shift+enter", EditorAction::Newline);
        let ui = self.clone();
        chat.panel.input.on_key(move |cx, key| {
            if ui.steer_chat(&on_us_layout(key)) {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        let ui = self.clone();
        chat.panel.input.on_change(move |_, text| ui.suggest_orders(text));
        let ui = self.clone();
        chat.panel.panel.on_mouse(move |_, event| {
            if event.kind == MouseEventKind::Down(MouseButton::Left) && !ui.is_typing() {
                ui.focus_chat();
            }
        });
        let ui = self.clone();
        chat.panel.card.on_press(move |pressed| match pressed {
            Pressed::Save => ui.agree(),
            Pressed::Refuse => ui.refuse(""),
        });
        let ui = self.clone();
        self.0.app.on_message(move |_, _: &Wake| ui.hear());
        self.show_chat_state();
    }

    pub(super) fn open_chat(&self) {
        if !self.0.chat.is_open.replace(true) {
            self.0.chat.panel.card.begin_to_read_again();
        }
        self.0.chat.panel.panel.visible(true);
        self.place_windows();
        self.focus_chat();
    }

    pub(super) fn close_chat(&self) {
        self.0.chat.is_open.set(false);
        self.0.chat.panel.panel.visible(false);
        self.place_windows();
    }

    pub(super) fn focus_chat(&self) {
        self.0.chat.panel.input.focus();
        self.show_chat_state();
    }

    pub(super) fn leave_chat(&self) {
        self.0.app.blur();
        let window = i32::from(self.0.app.size().0);
        if width_in(window) == window {
            self.close_chat();
        }
        self.show_chat_state();
    }

    fn steer_chat(&self, key: &KeyEvent) -> bool {
        let chat = &self.0.chat;
        let list = &chat.panel.list;
        let has_choice = list.with(|list| !list.is_empty());
        let is_asking = !chat.proposals.borrow().is_empty();
        let text = chat.panel.input.text();
        match () {
            () if key.matches("ctrl+k") && text.is_empty() => self.open_finder(),
            () if key.matches("ctrl+c") && chat.is_busy() => self.stop_chat(),
            () if key.matches("ctrl+c") && !text.is_empty() => self.write_in_chat(""),
            () if key.matches("escape") && is_asking => self.refuse(""),
            () if key.matches("escape") || key.matches("ctrl+c") => self.leave_chat(),
            () if key.matches("return") && list.with(SuggestionList::is_chosen) => self.accept_order(),
            () if key.matches("return") && is_asking && text.trim().is_empty() => self.agree(),
            () if key.matches("return") => self.submit_chat(&text),
            () if key.matches("tab") => {
                if has_choice {
                    self.accept_order();
                } else if is_asking {
                    chat.panel.card.show_whole_or_short();
                }
            }
            () if has_choice && (key.matches("down") || key.matches("ctrl+n")) => {
                list.update(|list| list.step(1));
            }
            () if has_choice && (key.matches("up") || key.matches("ctrl+p")) => {
                list.update(|list| list.step(-1));
            }
            () if key.matches("pageup") => chat.panel.scroll(ScrollAction::PageUp),
            () if key.matches("pagedown") => chat.panel.scroll(ScrollAction::PageDown),
            () => return false,
        }
        true
    }

    fn write_in_chat(&self, text: &str) {
        self.0.chat.panel.input.set_text(text);
        self.suggest_orders(text);
    }

    fn suggest_orders(&self, text: &str) {
        let completion = orders::suggest(text, self.0.chat.models.borrow().as_ref());
        self.0.chat.panel.offer(completion);
        self.place_windows();
    }

    fn accept_order(&self) {
        let chat = &self.0.chat;
        let text = chat.panel.input.text();
        if let Some(completed) = chat.panel.list.with(|list| list.accepted(&text)) {
            self.write_in_chat(&completed);
        }
    }

    fn submit_chat(&self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let order = orders::read(text);
        if order.is_none() && text.starts_with('/') {
            self.0.chat.panel.show_hint("No such command. Type / to see them all");
            return;
        }
        self.write_in_chat("");
        match order {
            None if !self.0.chat.proposals.borrow().is_empty() => {
                self.0.chat.panel.add_mine(text);
                self.0.chat.talk.borrow_mut().correct(text);
                self.refuse(text);
            }
            None => self.send(text, text),
            Some(Order::Ask(message)) => self.send(text, message),
            Some(Order::StartAgain) => {
                self.start_again();
                let forgotten = self.0.chat.talk.borrow_mut().forget();
                if let Err(error) = forgotten {
                    self.complain(&format!("Could not delete the earlier talk: {error}"));
                }
            }
            Some(Order::Settings) => self.open_settings(),
            Some(Order::Agent(Some(agent))) => {
                let mut preferences = self.0.chat.preferences.borrow_mut();
                preferences.prefer_agent(agent);
                drop(preferences);
                self.remember_choice();
                self.start_again();
            }
            Some(Order::Agent(None)) => self.write_in_chat("/agent "),
            Some(Order::Model(Some(model))) => self.choose_model(&model),
            Some(Order::Model(None)) => {
                if self.0.chat.line.borrow().is_none() {
                    self.start_session();
                }
                self.write_in_chat("/model ");
            }
        }
    }

    pub(super) fn preferences(&self) -> Preferences {
        self.0.chat.preferences.borrow().clone()
    }

    pub(super) fn keep_preferences(&self, preferences: &Preferences) {
        if *self.0.chat.preferences.borrow() != *preferences {
            self.0.chat.preferences.replace(preferences.clone());
            self.remember_choice();
            self.show_chat_state();
        }
    }

    fn remember_choice(&self) {
        let saved = self.0.chat.preferences.borrow().save(&self.0.options.assistant.folder);
        if let Err(error) = saved {
            self.complain(&format!("Could not remember the choice: {error}"));
        }
    }

    fn choose_model(&self, wanted: &str) {
        let chat = &self.0.chat;
        let setting = chat.models.borrow().as_ref().and_then(|models| {
            let known = models.choices.iter().any(|model| model.id == wanted);
            known.then(|| models.setting.clone())
        });
        let Some(setting) = setting else {
            chat.panel
                .add_fact(&format!("There is no model {wanted}. Type /model to choose one"), Tone::Problem);
            return;
        };
        if let Some(line) = &*chat.line.borrow() {
            line.session.choose_model(&setting, wanted);
            chat.choices_without_an_answer.update(|open| open + 1);
            chat.is_ready.set(false);
        }
        let agent = chat.agent();
        chat.preferences.borrow_mut().prefer_model(agent, wanted);
        self.remember_choice();
    }

    pub(super) fn start_again(&self) {
        let never_sent = self.end_session();
        self.0.chat.panel.clear();
        self.0.chat.models.take();
        if self.give_back(never_sent) {
            self.0.chat.panel.add_fact(BACK_IN_THE_LINE, Tone::Quiet);
        }
        self.show_chat_state();
    }

    fn end_session(&self) -> Vec<Request> {
        let chat = &self.0.chat;
        chat.conversation.set(chat.conversation.get() + 1);
        chat.line.take();
        chat.is_ready.set(false);
        chat.choices_without_an_answer.set(0);
        chat.stopped_at.set(None);
        chat.waits_for_a_call_since.set(None);
        let never_sent = chat.talk.borrow_mut().leave_the_session();
        self.drop_proposals();
        self.enter(Phase::Resting);
        never_sent
    }

    fn end_session_after(&self, problem: &str) {
        let never_sent = self.end_session();
        let is_back = self.give_back(never_sent);
        let text = if is_back { format!("{problem}\n{BACK_IN_THE_LINE}") } else { problem.to_owned() };
        self.0.chat.panel.add_fact(&text, Tone::Problem);
    }

    fn give_back(&self, never_sent: Vec<Request>) -> bool {
        if never_sent.is_empty() {
            return false;
        }
        let typed = self.0.chat.panel.input.text();
        let words = never_sent.into_iter().map(|request| request.shown);
        let words: Vec<String> = words.chain((!typed.is_empty()).then_some(typed)).collect();
        self.write_in_chat(&words.join("\n"));
        true
    }

    fn drop_proposals(&self) {
        for proposal in self.0.chat.proposals.take() {
            let _ = proposal.reply.send(&Answer::Refused(String::new()));
        }
        self.show_proposal();
    }

    fn send(&self, shown: &str, message: &str) {
        self.0.chat.talk.borrow_mut().ask(Request {
            said: new_request(),
            shown: shown.to_owned(),
            message: message.to_owned(),
            whereabouts: self.whereabouts(),
            topic: self.0.screen.with(topic_of),
        });
        self.take_the_next_request();
    }

    fn take_the_next_request(&self) {
        let chat = &self.0.chat;
        let started = chat.talk.borrow_mut().start_next().map(|request| request.shown.clone());
        if let Some(shown) = started {
            chat.panel.add_mine(&shown);
        }
        if chat.talk.borrow().queue().at_work().is_none() {
            chat.tell_the_desk_what_is_wanted();
            self.enter(Phase::Resting);
        } else if chat.line.borrow().is_none() {
            self.start_session();
        } else if chat.is_ready.get() {
            self.send_what_is_at_work();
        } else if !chat.is_busy() {
            self.enter(Phase::Starting);
        }
        self.show_status();
    }

    fn send_what_is_at_work(&self) {
        let chat = &self.0.chat;
        let talk = chat.talk.borrow();
        let said = talk.queue().wanted().filter(|_| !talk.is_sent()).map(str::to_owned);
        drop(talk);
        let Some(said) = said else { return };
        self.enter(Phase::Thinking);
        let now = self.0.app.now();
        let since = chat.waits_for_a_call_since.get().unwrap_or(now);
        let tell = self.teller();
        let may_begin =
            chat.line.borrow().as_ref().is_none_or(|line| {
                line.desk.begin_or_tell_once_quiet(&said, move || tell(Heard::NoCallIsOpen))
            });
        if !may_begin && now.duration_since(since) < LONGEST_WAIT_FOR_A_LATE_CALL {
            chat.waits_for_a_call_since.set(Some(since));
            return;
        }
        chat.waits_for_a_call_since.set(None);
        chat.last_heard.set(Some(now));
        chat.tell_the_desk_what_is_wanted();
        let with = chat.agent().hears_as(chat.models.borrow().as_ref());
        let prompt = chat.talk.borrow_mut().prompt(with.as_deref(), self.now().timestamp());
        let Some(prompt) = prompt else { return };
        let kept = chat.talk.borrow().keep_as_new(&said);
        self.complain_if_not_kept(kept);
        let is_sent = chat.line.borrow().as_ref().is_some_and(|line| line.session.prompt(&[prompt]));
        if !is_sent {
            self.hear_trouble(Trouble::Left(String::new()));
        }
    }

    fn keep_the_talk(&self, said: &str) {
        let kept = self.0.chat.talk.borrow().keep(said);
        self.complain_if_not_kept(kept);
    }

    fn complain_if_not_kept(&self, kept: life_core::Result<()>) {
        if let Err(error) = kept {
            self.complain(&format!("Could not keep this talk for later: {error}"));
        }
    }

    fn finish_the_request(&self, is_answered: bool) {
        let chat = &self.0.chat;
        let finished = chat.talk.borrow_mut().finish(is_answered);
        chat.stopped_at.set(None);
        chat.waits_for_a_call_since.set(None);
        chat.tell_the_desk_what_is_wanted();
        if let Some(finished) = finished {
            self.keep_the_talk(&finished.said);
        }
    }

    pub fn whereabouts(&self) -> String {
        self.0.screen.with(|screen| {
            let task = screen.selected().and_then(|id| screen.entry_named_by(id));
            let task = task.map(|task| RowId::Entry(task.to_owned()));
            let project = match screen.selected() {
                Some(RowId::File(path)) => screen
                    .project_with(path)
                    .map(|project| RowId::Project(project.list.clone()))
                    .or_else(|| screen.chosen_row()),
                Some(RowId::MoreFiles(_)) => screen.chosen_row(),
                _ => None,
            };
            let is_a_file = |id: &&RowId| matches!(id, RowId::File(_) | RowId::MoreFiles(_));
            let shown_by_name = screen.selected().filter(|id| !is_a_file(id));
            let selected =
                task.as_ref().or(project.as_ref()).or(shown_by_name).map_or_else(String::new, |id| {
                    format!(" Selected line: {} \"{}\"{}.", noun(id), screen.title_of(id), reference(id))
                });
            let marked = screen.tasks.marked_in_order().join(", ");
            let marked = if marked.is_empty() { marked } else { format!(" Marked tasks: ref {marked}.") };
            let shown_day = &screen.data.journal.day;
            let page = match screen.page {
                Page::Journal => format!("Journal, showing {shown_day}"),
                Page::Tasks => format!("Tasks, showing {}", screen.tasks.which.name()),
                Page::Calendar => {
                    let page = &screen.calendar;
                    let days = page.visible_days();
                    let (first, last) = (days[0], days[days.len() - 1]);
                    let (view, chosen) = (page.view().name(), page.day);
                    format!("Calendar, view {view}, showing {first} to {last}, chosen day {chosen}")
                }
                page => page.name().to_owned(),
            };
            let time = screen.now.strftime("%A %Y-%m-%d, %H:%M");
            format!("[It is {time}. Page: {page}.{selected}{marked}]")
        })
    }

    fn start_session(&self) {
        let chat = &self.0.chat;
        if chat.is_busy() {
            return;
        }
        self.enter(Phase::Starting);
        match self.connect() {
            Ok(line) => {
                chat.line.replace(Some(line));
            }
            Err(problem) => self.end_session_after(&problem),
        }
    }

    fn teller(&self) -> impl Fn(Heard) + Send + Clone + 'static {
        let chat = &self.0.chat;
        let (conversation, proxy, tell) = (chat.conversation.get(), self.0.app.proxy(), chat.tell.clone());
        move |heard| {
            let _ = tell.send((conversation, heard));
            let _ = proxy.send(Wake);
        }
    }

    fn connect(&self) -> Result<Line, String> {
        let chat = &self.0.chat;
        let (report, note) = (self.teller(), self.teller());
        self.open_line(
            chat.agent(),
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
        let chat = &self.0.chat;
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
        if chat.preferences.borrow().asks_always {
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
        while let Ok((conversation, heard)) = self.0.chat.heard.try_recv() {
            if conversation != self.0.chat.conversation.get() {
                continue;
            }
            self.0.chat.last_heard.set(Some(self.0.app.now()));
            match heard {
                Heard::NoCallIsOpen if self.0.chat.is_ready.get() => self.send_what_is_at_work(),
                Heard::NoCallIsOpen => {}
                Heard::Report(report) => self.hear_report(report),
                Heard::Note(note, reply) => self.hear_note(note, reply),
            }
        }
    }

    fn hear_report(&self, report: Report) {
        let chat = &self.0.chat;
        match report {
            Report::Ready(models) => {
                let preferred = chat.preferences.borrow().model(chat.agent()).map(str::to_owned);
                let current = models.as_ref().map(|models| models.current.clone());
                chat.models.replace(models);
                let preferred = preferred.filter(|preferred| Some(preferred) != current.as_ref());
                let is_choosing = preferred.is_some_and(|preferred| self.prefer(&preferred));
                self.suggest_orders(&chat.panel.input.text());
                if !is_choosing {
                    self.be_ready();
                }
            }
            Report::Thinking => self.enter_if_busy(Phase::Thinking),
            Report::Said(text) => {
                chat.talk.borrow_mut().hear(&text);
                chat.panel.append_theirs(&text);
                self.enter_if_busy(Phase::Writing);
            }
            Report::Barred(tool) => {
                let text = format!("{} tried to use {tool}. It may only use Life", chat.agent().name());
                chat.panel.add_fact(&text, Tone::Problem);
            }
            Report::Models(models) => {
                chat.models.replace(Some(models));
                self.show_chat_state();
            }
            Report::ModelChosen(models) => {
                match models {
                    Some(models) => drop(chat.models.replace(Some(models))),
                    None => {
                        if let Some(models) = &mut *chat.models.borrow_mut() {
                            models.current.clear();
                        }
                    }
                }
                self.show_chat_state();
                self.hear_that_a_choice_was_answered();
            }
            Report::ModelRefused(problem) => {
                chat.panel.add_fact(&format!("The model stays as it was: {problem}"), Tone::Problem);
                self.hear_that_a_choice_was_answered();
            }
            Report::Finished(ending) => {
                chat.panel.end_theirs();
                self.finish_the_request(matches!(ending, Ending::Done | Ending::Declined));
                self.drop_proposals();
                let name = chat.agent().name();
                match ending {
                    Ending::Done => {}
                    Ending::Stopped => chat.panel.add_fact("Stopped", Tone::Quiet),
                    Ending::CutShort => {
                        chat.panel.add_fact("The answer was cut short. Ask to go on", Tone::Quiet);
                    }
                    Ending::Declined => {
                        chat.panel.add_fact(&format!("{name} declined to answer this"), Tone::Problem);
                    }
                }
                self.take_the_next_request();
            }
            Report::Failed(trouble) => self.hear_trouble(trouble),
        }
    }

    fn hear_that_a_choice_was_answered(&self) {
        let open = &self.0.chat.choices_without_an_answer;
        open.set(open.get().saturating_sub(1));
        if open.get() == 0 {
            self.be_ready();
        }
    }

    fn be_ready(&self) {
        if !self.0.chat.is_ready.replace(true) {
            self.take_the_next_request();
        }
    }

    fn prefer(&self, model: &str) -> bool {
        let chat = &self.0.chat;
        let (models, line) = (chat.models.borrow(), chat.line.borrow());
        let (Some(models), Some(line)) = (&*models, &*line) else { return false };
        let is_known = models.choices.iter().any(|known| known.id == model);
        if is_known {
            line.session.choose_model(&models.setting, model);
            chat.choices_without_an_answer.update(|open| open + 1);
        }
        is_known
    }

    fn hear_trouble(&self, trouble: Trouble) {
        let chat = &self.0.chat;
        let agent = chat.agent();
        let was_starting = chat.phase.get() == Phase::Starting;
        let was_busy = chat.is_busy();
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
            self.end_session_after(&text);
        } else if is_over {
            self.end_session();
        } else if was_busy {
            self.finish_the_request(false);
            self.drop_proposals();
            chat.panel.add_fact(&text, Tone::Problem);
            self.take_the_next_request();
        }
    }

    fn hear_note(&self, note: Note, reply: Reply) {
        let chat = &self.0.chat;
        match note {
            Note::Looked(what) => chat.panel.add_looked(&what),
            Note::Saved { said, shown } => {
                self.show_what_was_saved(&said, &shown);
                self.refresh();
            }
            Note::TookBack { said, told } => {
                self.remember_what_was_saved(&said, std::slice::from_ref(&told));
                chat.panel.add_fact(&format!("✓ {told}"), Tone::Good);
                self.refresh();
            }
            Note::Asks { said, .. } if chat.talk.borrow().queue().wanted() != Some(said.as_str()) => {
                let _ = reply.send(&Answer::Refused(String::new()));
            }
            Note::Asks { said, changes, shown } => {
                chat.panel.end_theirs();
                chat.proposals.borrow_mut().push_back(Proposal { said, changes, shown, reply });
                if chat.proposals.borrow().len() == 1 {
                    self.show_proposal();
                }
                if !chat.has_focus() {
                    self.say(&format!("{} wants to save something. Press c to look", chat.agent().name()));
                }
            }
        }
    }

    fn show_proposal(&self) {
        let chat = &self.0.chat;
        let proposals = chat.proposals.borrow();
        chat.panel.show_card(proposals.front().map(|proposal| proposal.shown.as_slice()));
        drop(proposals);
        self.show_chat_state();
    }

    fn agree(&self) {
        let chat = &self.0.chat;
        if !chat.panel.card.may_be_saved() {
            return;
        }
        let Some(proposal) = chat.proposals.borrow_mut().pop_front() else { return };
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
            chat.panel.add_fact(CHANGED_MEANWHILE, Tone::Problem);
            chat.proposals.borrow_mut().push_front(Proposal { shown, ..proposal });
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
                chat.panel.add_fact(&format!("Not saved: {error}"), Tone::Problem);
                Answer::Failed(error.to_string())
            }
        };
        let _ = proposal.reply.send(&answer);
        self.reload();
        self.show_proposal();
    }

    fn show_what_was_saved(&self, said: &str, shown: &[BeforeAndAfter]) {
        let for_an_assistant: Vec<String> = shown.iter().map(BeforeAndAfter::for_an_assistant).collect();
        self.remember_what_was_saved(said, &for_an_assistant);
        let told = shown.iter().map(|change| format!("✓ {}", change.in_one_line()));
        self.0.chat.panel.add_fact(&told.collect::<Vec<_>>().join("\n"), Tone::Good);
    }

    fn remember_what_was_saved(&self, said: &str, told: &[String]) {
        self.0.chat.talk.borrow_mut().saved(said, told);
        self.keep_the_talk(said);
    }

    fn refuse(&self, said: &str) {
        let Some(proposal) = self.0.chat.proposals.borrow_mut().pop_front() else { return };
        if said.is_empty() {
            self.0.chat.panel.add_fact("Not saved", Tone::Quiet);
        }
        let _ = proposal.reply.send(&Answer::Refused(said.to_owned()));
        self.show_proposal();
    }

    fn stop_chat(&self) {
        let chat = &self.0.chat;
        let now = self.0.app.now();
        match chat.stopped_at.get() {
            Some(stopped) if now.duration_since(stopped) >= LEAST_BETWEEN_TWO_STOPS => {
                self.close_an_agent_that_does_not_stop();
                return;
            }
            Some(_) => return,
            None => {}
        }
        let waiting = chat.talk.borrow_mut().stop();
        let is_back = self.give_back(waiting);
        if is_back {
            chat.panel.add_fact(BACK_IN_THE_LINE, Tone::Quiet);
        }
        if chat.phase.get() == Phase::Starting {
            self.end_session();
            chat.panel.add_fact("Stopped", Tone::Quiet);
            return;
        }
        chat.tell_the_desk_what_is_wanted();
        if !chat.talk.borrow().is_sent() {
            self.finish_the_request(false);
            self.enter(Phase::Resting);
            chat.panel.add_fact("Stopped", Tone::Quiet);
            return;
        }
        if let Some(line) = &*chat.line.borrow() {
            line.session.stop();
        }
        chat.stopped_at.set(Some(now));
        self.drop_proposals();
    }

    fn close_an_agent_that_does_not_stop(&self) {
        let name = self.0.chat.agent().name();
        self.end_session_after(&format!(
            "{name} did not stop, so Life closed it. Your next message starts it again"
        ));
    }

    fn watch_the_waits(&self) {
        let chat = &self.0.chat;
        let now = self.0.app.now();
        let has_lasted = |since: Option<Instant>, most: Duration| {
            since.is_some_and(|since| now.duration_since(since) >= most)
        };
        if has_lasted(chat.stopped_at.get(), LONGEST_WAIT_FOR_A_STOP) {
            self.close_an_agent_that_does_not_stop();
        } else if has_lasted(chat.waits_for_a_call_since.get(), LONGEST_WAIT_FOR_A_LATE_CALL) {
            self.send_what_is_at_work();
        } else if !chat.proposals.borrow().is_empty() {
            chat.last_heard.set(Some(now));
        } else if has_lasted(chat.last_heard.get(), LONG_SILENCE) {
            chat.last_heard.set(None);
            let name = chat.agent().name();
            let text = format!("{name} has said nothing for a minute. Wait, or press Ctrl+C and ask again");
            chat.panel.add_fact(&text, Tone::Quiet);
        }
    }

    fn enter_if_busy(&self, phase: Phase) {
        if self.0.chat.is_busy() {
            self.enter(phase);
        }
    }

    fn enter(&self, phase: Phase) {
        let chat = &self.0.chat;
        let was = chat.phase.replace(phase);
        if was != phase {
            self.show_chat_state();
        }
        if phase != Phase::Resting && was == Phase::Resting {
            chat.last_heard.set(Some(self.0.app.now()));
        }
        if phase != Phase::Resting && !chat.is_pulsing.replace(true) {
            self.pulse();
        }
    }

    fn pulse(&self) {
        let chat = &self.0.chat;
        if !chat.is_busy() {
            chat.is_pulsing.set(false);
            return;
        }
        chat.frame.set((chat.frame.get() + 1) % FRAMES.len());
        self.watch_the_waits();
        self.show_status();
        let ui = self.clone();
        self.0.app.set_timeout(PULSE, move |_| ui.pulse());
    }

    fn show_status(&self) {
        let chat = &self.0.chat;
        if !chat.proposals.borrow().is_empty() {
            chat.panel.show_status("waits for you", true);
            return;
        }
        let does = match chat.phase.get() {
            Phase::Resting => {
                chat.panel.show_status("", false);
                return;
            }
            _ if chat.stopped_at.get().is_some() => "stopping",
            Phase::Starting => "starting",
            Phase::Thinking => "thinking",
            Phase::Writing => "writing",
        };
        let waiting = match chat.talk.borrow().queue().waiting().len() {
            0 => String::new(),
            1 => ", 1 waits".to_owned(),
            count => format!(", {count} wait"),
        };
        chat.panel.show_status(&format!("{} {does}{waiting}", FRAMES[chat.frame.get()]), false);
    }

    fn show_chat_state(&self) {
        let chat = &self.0.chat;
        let model = chat.models.borrow().as_ref().map(|models| {
            let name = models.current_name();
            name.rsplit(BETWEEN_PROVIDER_AND_MODEL).next().unwrap_or(name).to_owned()
        });
        chat.panel.show_agent(chat.agent().name(), &model.unwrap_or_default());
        chat.panel.show_focus(chat.has_focus());
        self.show_status();
        chat.panel.show_hint(match (chat.has_focus(), chat.is_busy()) {
            (false, _) => "c type   Esc close",
            (true, true) => "Ctrl+C stop   Esc to the page",
            (true, false) => "Enter send   / commands   Esc to the page",
        });
    }
}

fn topic_of(screen: &Screen) -> Option<&'static str> {
    Some(match screen.page {
        Page::Tasks if screen.tasks.view() == TasksView::Matrix => "matrix",
        Page::Tasks if matches!(screen.tasks.which, Filter::Own(_)) => "filters",
        Page::Tasks => "tasks",
        Page::Calendar => "time",
        Page::Goals | Page::Health => "habits",
        Page::Money => "money",
        Page::Review => "review",
        Page::Projects => "projects",
        Page::Cockpit | Page::Journal | Page::Library => return None,
    })
}

fn noun(id: &RowId) -> &'static str {
    match id {
        RowId::Calendar => "day",
        RowId::Entry(_) | RowId::Leftover(_) | RowId::Candidate(_) | RowId::Detail(_) => "entry",
        RowId::List(Filter::Own(_)) => "filter",
        RowId::List(_) => "list",
        RowId::Folder(_) => "folder of lists",
        RowId::Group(_) => "group of tasks",
        RowId::Habit(_) | RowId::HabitDay(..) => "habit",
        RowId::Countdown(_) => "countdown",
        RowId::Shelf(_) => "folded line",
        RowId::Waiting => "change that waits for the person",
        RowId::Need(..) => "what needs attention",
        RowId::Goal(_) => "goal",
        RowId::BigGoal(_) => "big goal",
        RowId::Milestone(_) => "milestone",
        RowId::Measure(_) | RowId::MeasureDay(..) => "measure",
        RowId::Account(_) => "account",
        RowId::Bill(_) => "bill",
        RowId::Budget(_) => "budget",
        RowId::Transaction(_) => "transaction",
        RowId::Session(_) => "focus record",
        RowId::Item(_) => "item",
        RowId::Review(_) => "review",
        RowId::Project(_) => "project",
        RowId::Attachment(_) => "attachment",
        RowId::File(_) | RowId::MoreFiles(_) => "file",
        RowId::Collection(_) => "files of all projects",
    }
}

fn reference(id: &RowId) -> String {
    match id {
        RowId::List(Filter::List(own) | Filter::Own(own)) => format!(", ref {own}"),
        RowId::MeasureDay(name, day) => format!(", ref {name}/{day}"),
        RowId::HabitDay(habit, day) => format!(", ref {habit}, day {day}"),
        RowId::Calendar
        | RowId::Waiting
        | RowId::Shelf(_)
        | RowId::List(_)
        | RowId::Folder(_)
        | RowId::Group(_)
        | RowId::File(_)
        | RowId::MoreFiles(_)
        | RowId::Collection(_)
        | RowId::Detail(_) => String::new(),
        RowId::Need(_, about) if about.is_empty() => String::new(),
        RowId::Need(_, about) => format!(", about {about}"),
        RowId::Review(week) => format!(", ref {week}"),
        RowId::Entry(reference)
        | RowId::Leftover(reference)
        | RowId::Candidate(reference)
        | RowId::Habit(reference)
        | RowId::Countdown(reference)
        | RowId::Goal(reference)
        | RowId::BigGoal(reference)
        | RowId::Milestone(reference)
        | RowId::Measure(reference)
        | RowId::Account(reference)
        | RowId::Bill(reference)
        | RowId::Budget(reference)
        | RowId::Transaction(reference)
        | RowId::Session(reference)
        | RowId::Item(reference)
        | RowId::Project(reference)
        | RowId::Attachment(reference) => format!(", ref {reference}"),
    }
}

impl Ui {
    pub fn chat_text(&self) -> String {
        self.0.chat.panel.input.text()
    }

    pub fn is_chat_busy(&self) -> bool {
        self.0.chat.is_busy()
    }

    pub fn proposal(&self) -> Option<Vec<String>> {
        self.0
            .chat
            .proposals
            .borrow()
            .front()
            .map(|proposal| proposal.shown.iter().map(BeforeAndAfter::in_one_line).collect())
    }

    pub(super) fn leave_chat_for(&self, screen: &Custom<Screen>) {
        if self.0.chat.has_focus() && screen.is_visible() {
            self.leave_chat();
        }
    }
}
