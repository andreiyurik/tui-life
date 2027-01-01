use super::Ui;
use super::talk::Line;
use crate::about_you::{EXAMPLE, NoteSheet};
use crate::connections::{Connections, Editing, Wish};
use crate::keys::on_us_layout;
use crate::page::Page;
use crate::setup::{Move, Setup};
use crate::sheet::{Page as SheetPage, Sheet, Spot};
use crate::theme::Palette;
use crate::watching::{KeyStep, KeyWindow};
use life_agent::agent::{Agent, Standing};
use life_agent::keys::Secret;
use life_agent::session::{Report, Trouble};
use life_core::files::text_of_path;
use life_core::setup::{Answers, currency_of_locale};
use life_core::{Author, Snapshot};
use opentui::prelude::*;
use std::cell::{Cell, RefCell};
use std::env;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

const REVEAL: Duration = Duration::from_millis(220);
const PULSE: Duration = Duration::from_millis(120);
const LOCALES: &[&str] = &["LC_ALL", "LC_MONETARY", "LANG"];

struct Wake;

enum News {
    Standing(Agent, Standing),
    SavedKey(String, Option<String>),
    KeyForgotten(String, Result<(), String>, Option<String>),
    KeySaved(u64, Agent, Result<(), String>),
    Report(u64, Report),
}

pub(super) enum Content {
    Setup(Box<Setup>),
    Settings(Box<Connections>),
    Key(Box<KeyWindow>),
    AboutYou(Box<NoteSheet>),
}

pub(super) struct Overlay {
    sheet: Custom<Sheet>,
    pub(super) input: Input,
    pub(super) secret: Input,
    pub(super) pad: Textarea,
    pub(super) content: RefCell<Option<Content>>,
    pub(super) is_from_the_window: Cell<bool>,
    editing: RefCell<Option<(usize, usize)>>,
    trial: RefCell<Option<Line>>,
    trial_number: Cell<u64>,
    is_pulsing: Cell<bool>,
    heard: Receiver<News>,
    tell: Sender<News>,
}

impl Overlay {
    pub(super) fn new(app: &App, palette: Palette) -> Self {
        let (tell, heard) = channel();
        let full = Length::percent(100.0);
        let field = || Input::new(app).absolute().height(1).scroll_margin(0.0).visible(false);
        let (input, secret) = (field(), field());
        let sheet = Custom::new(app, Sheet::new(palette)).absolute().size(full, full).visible(false);
        let pad = Textarea::new(app).wrap(WrapMode::Word).absolute().placeholder(EXAMPLE).visible(false);
        app.root().add(&secret).add(&sheet).add(&input).add(&pad);
        Self {
            sheet,
            input,
            secret,
            pad,
            content: RefCell::default(),
            is_from_the_window: Cell::new(false),
            editing: RefCell::default(),
            trial: RefCell::default(),
            trial_number: Cell::new(0),
            is_pulsing: Cell::new(false),
            heard,
            tell,
        }
    }

    pub(super) fn is_open(&self) -> bool {
        self.content.borrow().is_some()
    }

    pub(super) fn apply_palette(&self, palette: Palette) {
        self.sheet.update(|sheet| sheet.palette = palette);
        for input in [&self.input, &self.secret] {
            input
                .colors(palette.bright.color(), Color::TRANSPARENT)
                .focused_colors(palette.bright.color(), Color::TRANSPARENT)
                .cursor_color(palette.accent.color());
        }
        self.pad
            .colors(palette.bright.color(), Color::TRANSPARENT)
            .focused_colors(palette.bright.color(), Color::TRANSPARENT)
            .placeholder_color(palette.muted.color())
            .cursor_color(palette.accent.color());
    }
}

impl Content {
    fn connections(&mut self) -> Option<&mut Connections> {
        match self {
            Self::Setup(setup) => Some(&mut setup.connections),
            Self::Settings(connections) => Some(connections),
            Self::Key(_) | Self::AboutYou(_) => None,
        }
    }

    fn page(&self) -> SheetPage {
        match self {
            Self::Setup(setup) => setup.page(),
            Self::Settings(connections) => SheetPage {
                heading: "Settings",
                rows: connections.rows(),
                hints: connections.hints(),
                ..SheetPage::default()
            },
            Self::Key(window) => window.page(),
            Self::AboutYou(note) => note.page(),
        }
    }

    fn editing(&self) -> Option<Editing> {
        match self {
            Self::Setup(setup) => setup.editing(),
            Self::Settings(connections) => connections.editing(),
            Self::Key(window) => window.editing(),
            Self::AboutYou(_) => None,
        }
    }

    fn keeps_what_is_typed(&mut self) -> bool {
        match self {
            Self::Setup(setup) => setup.keeps_what_is_typed(),
            Self::Settings(connections) => connections.keeps_what_is_typed(),
            Self::Key(window) => window.keeps_what_is_typed(),
            Self::AboutYou(_) => false,
        }
    }

    fn typed(&mut self, text: &str) {
        match self {
            Self::Setup(setup) => setup.typed(text),
            Self::Settings(connections) => connections.typed(text),
            Self::Key(window) => window.typed(text),
            Self::AboutYou(note) => note.typed(text),
        }
    }

    fn steer(&mut self, key: &KeyEvent) -> Move {
        match self {
            Self::Setup(setup) => setup.steer(key),
            Self::Settings(connections) => heeded(connections.steer(key)),
            Self::Key(window) => Move::Key(window.steer(key)),
            Self::AboutYou(note) => note.steer(key),
        }
    }

    fn click(&mut self, spot: Spot) -> Move {
        match self {
            Self::Setup(setup) => setup.click(spot),
            Self::Settings(connections) => heeded(connections.click(spot)),
            Self::Key(window) => Move::Key(window.click(spot)),
            Self::AboutYou(note) => note.click(spot),
        }
    }
}

fn heeded(wish: Wish) -> Move {
    match wish {
        Wish::Nothing | Wish::GoOn => Move::Stay,
        Wish::PassOn => Move::PassOn,
        Wish::Leave => Move::Leave,
        wish => Move::Assistant(wish),
    }
}

impl Ui {
    pub(super) fn listen_to_sheet(&self) {
        let overlay = &self.0.overlay;
        let ui = self.clone();
        self.0.app.on_key_capture(move |cx, key| {
            let is_covered = ui.0.talk.is_open.get();
            if ui.0.overlay.is_open() && !is_covered && ui.steer_sheet(&on_us_layout(key)) {
                cx.stop_propagation();
                cx.prevent_default();
            }
        });
        for input in [&overlay.input, &overlay.secret] {
            let ui = self.clone();
            input.on_change(move |_, text| {
                if let Some(content) = &mut *ui.0.overlay.content.borrow_mut() {
                    content.typed(text);
                }
                ui.show_sheet();
            });
        }
        let ui = self.clone();
        overlay.pad.on_change(move |_, _| {
            if let Some(Content::AboutYou(note)) = &mut *ui.0.overlay.content.borrow_mut() {
                note.typed(&ui.0.overlay.pad.text());
            }
            ui.show_sheet();
        });
        let ui = self.clone();
        overlay.sheet.on_mouse(move |_, event| {
            if event.kind == MouseEventKind::Down(MouseButton::Left) {
                let spot = ui.0.overlay.sheet.with(|sheet| sheet.hit(i32::from(event.x), i32::from(event.y)));
                if let Some(spot) = spot {
                    let next = ui.0.overlay.content.borrow_mut().as_mut().map(|content| content.click(spot));
                    ui.follow(next.unwrap_or(Move::Stay));
                }
            }
        });
        let ui = self.clone();
        self.0.app.on_message(move |_, _: &Wake| {
            ui.hear_sheet();
            ui.keep_the_keys_in_the_window();
        });
    }

    pub fn open_setup(&self) {
        let now = (self.0.options.clock)();
        let answers = {
            let store = self.0.store.borrow();
            let locale = LOCALES.iter().find_map(|name| env::var(name).ok().filter(|text| !text.is_empty()));
            let currency = locale.as_deref().and_then(currency_of_locale);
            Answers::new(&store, &Snapshot::of(&store, now.date(), now.date()), now.date(), currency)
                .keeping_the_big_goal(
                    &self.0.screen.with(|screen| screen.mountains.kept.clone()).unwrap_or_default(),
                )
        };
        let connections = self.connections(true);
        let folder = {
            let store = self.0.store.borrow();
            let is_empty = store.event_count() == 0 && store.issues().is_empty();
            is_empty.then(|| text_of_path(store.root(), &self.0.options.outside.home))
        };
        self.open_sheet(Content::Setup(Box::new(Setup::new(answers, connections, folder))));
    }

    fn connections(&self, is_part_of_setup: bool) -> Connections {
        let preferences = self.preferences();
        let (agent, models) = (preferences.agent(), self.0.talk.models.borrow().clone());
        Connections::new(preferences, is_part_of_setup).knowing(agent, models)
    }

    pub(super) fn open_settings(&self) {
        self.open_sheet(Content::Settings(Box::new(self.connections(false))));
    }

    pub(super) fn open_settings_of(&self, agent: Agent) {
        let mut connections = self.connections(false);
        let wish = connections.open_agent(agent);
        self.open_sheet(Content::Settings(Box::new(connections)));
        self.follow(heeded(wish));
    }

    pub(super) fn open_the_key_window(&self) {
        self.open_sheet(Content::Key(Box::default()));
    }

    pub(super) fn close_the_key_window(&self) {
        if matches!(&*self.0.overlay.content.borrow(), Some(Content::Key(_))) {
            self.close_sheet();
        }
    }

    pub(super) fn tell_the_key_window(&self, problem: &str) -> bool {
        let is_open = match &mut *self.0.overlay.content.borrow_mut() {
            Some(Content::Key(window)) => {
                window.failed(problem);
                true
            }
            _ => false,
        };
        self.show_sheet();
        is_open
    }

    pub(super) fn open_sheet(&self, content: Content) {
        self.forget_half_a_command();
        if !self.save_the_note() {
            self.show_sheet();
            return;
        }
        let overlay = &self.0.overlay;
        overlay.is_from_the_window.set(false);
        overlay.pad.visible(false);
        overlay.content.replace(Some(content));
        overlay.editing.take();
        overlay.sheet.visible(true);
        self.0.app.blur();
        self.show_sheet();
        self.reveal_sheet();
        self.find_out_who_is_here();
    }

    pub(super) fn find_out_who_is_here(&self) {
        for agent in Agent::ALL {
            let standing = self.0.options.assistant.standing.clone();
            self.find_out(move || News::Standing(agent, standing(agent)));
        }
    }

    pub(super) fn keep_the_sheet_open(&self) -> bool {
        let mut content = self.0.overlay.content.borrow_mut();
        let is_kept = content.as_mut().is_some_and(Content::keeps_what_is_typed);
        drop(content);
        if is_kept {
            self.show_sheet();
        }
        is_kept
    }

    pub(super) fn close_sheet(&self) {
        self.end_trial();
        let overlay = &self.0.overlay;
        overlay.content.take();
        overlay.editing.take();
        overlay.sheet.visible(false);
        overlay.pad.visible(false);
        for input in [&overlay.input, &overlay.secret] {
            input.visible(false);
            input.set_value("");
        }
        self.0.app.blur();
        self.reveal();
    }

    fn find_out(&self, work: impl FnOnce() -> News + Send + 'static) {
        let (proxy, tell) = (self.0.app.proxy(), self.0.overlay.tell.clone());
        thread::spawn(move || {
            let _ = tell.send(work());
            let _ = proxy.send(Wake);
        });
    }

    fn steer_sheet(&self, key: &KeyEvent) -> bool {
        let next = self.0.overlay.content.borrow_mut().as_mut().map(|content| content.steer(key));
        match next {
            None | Some(Move::PassOn | Move::Key(KeyStep::PassOn)) => false,
            Some(next) => {
                self.follow(next);
                true
            }
        }
    }

    fn follow(&self, next: Move) {
        let preferences = self
            .0
            .overlay
            .content
            .borrow_mut()
            .as_mut()
            .and_then(|content| Some(content.connections()?.preferences.clone()));
        if let Some(preferences) = preferences {
            self.keep_preferences(&preferences);
        }
        match next {
            Move::Leave => {
                let was_setup = matches!(&*self.0.overlay.content.borrow(), Some(Content::Setup(_)));
                self.close_sheet_and_go_back();
                if was_setup {
                    self.say("You can set everything up later: press s");
                }
                return;
            }
            Move::Key(KeyStep::Leave) => return self.close_sheet(),
            Move::Key(KeyStep::OpenKeyPage) => self.open_the_key_page(),
            Move::Key(KeyStep::Connect(key, days)) => self.check_the_key(key, days),
            Move::Finish => return self.finish_setup(),
            Move::Assistant(wish) => self.grant(wish),
            Move::KeepTheNote => return self.save_the_note_and_close(),
            Move::DiscardTheNote => return self.discard_what_changed_in_the_note(),
            Move::Stay | Move::PassOn | Move::Key(KeyStep::Stay | KeyStep::PassOn) => {}
        }
        self.show_sheet();
    }

    fn finish_setup(&self) {
        let (changes, big_goal) = match &*self.0.overlay.content.borrow() {
            Some(Content::Setup(setup)) => {
                (setup.changes(&self.0.store.borrow()), setup.new_big_goal().map(str::to_owned))
            }
            _ => return,
        };
        let is_empty = changes.is_empty();
        let saved = self.0.store.borrow_mut().commit(Author::Me, changes);
        if let Err(error) = saved {
            if let Some(Content::Setup(setup)) = &mut *self.0.overlay.content.borrow_mut() {
                setup.tell_not_saved(&error.not_saved());
            }
            self.show_sheet();
            return;
        }
        self.close_sheet();
        self.reload();
        if let Some(name) = big_goal {
            self.go(Page::Goals);
            self.go_on_with_the_name(&name);
            return;
        }
        self.go(Page::Cockpit);
        self.say(if is_empty {
            "Nothing new to save. Press a to add anything"
        } else {
            "Saved. Press a to add anything, ? to see all keys, u to take the setup back"
        });
    }

    fn grant(&self, wish: Wish) {
        let keys = self.0.options.assistant.keys.clone();
        match wish {
            Wish::SetupAgain => self.open_setup(),
            Wish::AboutYou => self.open_the_note(),
            Wish::FocusTimer => {
                self.close_sheet();
                self.choose_rhythm(None);
            }
            Wish::FileManager => {
                self.close_sheet();
                self.choose_manager();
            }
            Wish::Days => {
                self.close_sheet();
                self.choose_days(None);
            }
            Wish::Place => {
                self.close_sheet();
                self.choose_a_place();
            }
            Wish::RestartTheAssistant => {
                self.end_trial();
                self.start_again();
                if self.0.overlay.is_from_the_window.get() && self.preferences().is_chosen() {
                    self.close_sheet_and_go_back();
                }
            }
            Wish::LookForKey(place) => self.find_out(move || {
                let hint = keys.find(&place).as_ref().map(Secret::hint);
                News::SavedKey(place, hint)
            }),
            Wish::ForgetKey(place) => self.find_out(move || {
                let forgotten = keys.forget_the_shown(&place);
                let left = keys.find(&place).as_ref().map(Secret::hint);
                News::KeyForgotten(place, forgotten, left)
            }),
            Wish::Connect(agent, key) => {
                self.end_trial();
                let number = self.0.overlay.trial_number.get();
                match key {
                    Some((place, key)) => {
                        self.find_out(move || News::KeySaved(number, agent, keys.save(&place, key)));
                    }
                    None => self.try_agent(agent),
                }
                if !self.0.overlay.is_pulsing.replace(true) {
                    self.pulse_sheet();
                }
            }
            Wish::StopConnecting => self.end_trial(),
            Wish::Nothing | Wish::PassOn | Wish::Leave | Wish::GoOn => {}
        }
    }

    fn end_trial(&self) {
        let overlay = &self.0.overlay;
        overlay.trial_number.set(overlay.trial_number.get() + 1);
        overlay.trial.take();
    }

    fn try_agent(&self, agent: Agent) {
        let overlay = &self.0.overlay;
        let (proxy, tell, number) = (self.0.app.proxy(), overlay.tell.clone(), overlay.trial_number.get());
        let report = move |report| {
            let _ = tell.send(News::Report(number, report));
            let _ = proxy.send(Wake);
        };
        let trial = self.open_line(agent, report, |_, _| {});
        match trial {
            Ok(line) => {
                overlay.trial.replace(Some(line));
            }
            Err(problem) => self.fail_trial(&Trouble::Problem(problem)),
        }
    }

    fn fail_trial(&self, trouble: &Trouble) {
        self.end_trial();
        self.tell_connections(|connections| connections.failed(trouble));
    }

    fn hear_sheet(&self) {
        while let Ok(news) = self.0.overlay.heard.try_recv() {
            let now = self.0.overlay.trial_number.get();
            match news {
                News::Standing(agent, standing) => {
                    self.0.talk.window.who.update(|who| who.hear(agent, standing.clone()));
                    self.show_hints();
                    self.tell_connections(|connections| connections.hear_standing(agent, standing));
                }
                News::SavedKey(place, hint) => {
                    self.tell_connections(|connections| connections.hear_saved_key(&place, hint));
                }
                News::KeyForgotten(place, forgotten, left) => {
                    self.tell_connections(|connections| connections.hear_forgotten(&place, forgotten, left));
                }
                News::KeySaved(number, agent, saved) if number == now => match saved {
                    Ok(()) => self.try_agent(agent),
                    Err(problem) => self.fail_trial(&Trouble::Problem(problem)),
                },
                News::Report(number, Report::Ready(models)) if number == now => {
                    self.end_trial();
                    let wish = self
                        .0
                        .overlay
                        .content
                        .borrow_mut()
                        .as_mut()
                        .and_then(|content| Some(content.connections()?.connected(models)));
                    self.follow(wish.map_or(Move::Stay, heeded));
                }
                News::Report(number, Report::Failed(trouble)) if number == now => self.fail_trial(&trouble),
                News::KeySaved(..) | News::Report(..) => {}
            }
        }
        self.show_sheet();
    }

    fn tell_connections(&self, tell: impl FnOnce(&mut Connections)) {
        if let Some(connections) = self.0.overlay.content.borrow_mut().as_mut().and_then(Content::connections)
        {
            tell(connections);
        }
    }

    fn pulse_sheet(&self) {
        let is_connecting = {
            let mut content = self.0.overlay.content.borrow_mut();
            let connections = content.as_mut().and_then(Content::connections);
            connections.is_some_and(|connections| {
                connections.pulse();
                connections.is_connecting()
            })
        };
        if !is_connecting {
            self.0.overlay.is_pulsing.set(false);
            return;
        }
        self.show_sheet();
        let ui = self.clone();
        self.0.app.set_timeout(PULSE, move |_| ui.pulse_sheet());
    }

    pub(super) fn show_sheet(&self) {
        let overlay = &self.0.overlay;
        let (page, editing) = match &*overlay.content.borrow() {
            Some(content) => (content.page(), content.editing()),
            None => return,
        };
        overlay.sheet.update(|sheet| sheet.show(page));
        let place = editing.as_ref().map(|editing| editing.place);
        if overlay.editing.replace(place) != place {
            let is_secret = editing.as_ref().is_some_and(|editing| editing.is_secret);
            overlay.input.visible(editing.is_some() && !is_secret);
            overlay.secret.visible(is_secret);
            match &editing {
                Some(editing) => {
                    let input = if is_secret { &overlay.secret } else { &overlay.input };
                    input.set_value(&editing.text);
                    input.focus();
                }
                None => self.0.app.blur(),
            }
        }
        self.place_sheet();
    }

    pub(super) fn place_sheet(&self) {
        let overlay = &self.0.overlay;
        if !overlay.is_open() {
            return;
        }
        if let Some(area) = overlay.sheet.with(|sheet| sheet.place_of_the_pad(self.0.app.size())) {
            let pad = overlay.pad.width(area.width as u32).height(area.height as u32);
            pad.position(Edge::Left, area.x as u32).position(Edge::Top, area.y as u32);
        }
        let place = overlay.sheet.with(|sheet| sheet.place_of_input(self.0.app.size()));
        if let Some(area) = place {
            for input in [&overlay.input, &overlay.secret] {
                input
                    .width(area.width as u32)
                    .position(Edge::Left, area.x as u32)
                    .position(Edge::Top, area.y as u32);
            }
        }
    }

    fn reveal_sheet(&self) {
        let sheet = self.0.overlay.sheet.clone();
        sheet.update(|sheet| sheet.reveal = 0.0);
        let mut passed = Duration::ZERO;
        self.0.app.animate(move |_, step| {
            passed += step;
            let progress = passed.as_secs_f32() / REVEAL.as_secs_f32();
            sheet.update(|sheet| sheet.reveal = progress.min(1.0));
            progress < 1.0
        });
    }

    pub fn sheet(&self) -> Option<SheetPage> {
        self.0.overlay.is_open().then(|| self.0.overlay.sheet.with(|sheet| sheet.page().clone()))
    }

    pub fn sheet_spot(&self, x: u16, y: u16) -> Option<Spot> {
        self.0.overlay.sheet.with(|sheet| sheet.hit(i32::from(x), i32::from(y)))
    }
}
