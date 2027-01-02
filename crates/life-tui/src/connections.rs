use crate::sheet::{Field, Item, Row, Spot, Tone};
use life_agent::agent::{Agent, Standing};
use life_agent::destination::Destination;
use life_agent::keys::Secret;
use life_agent::preferences::{Preferences, USUAL_API};
use life_agent::provider::place_of;
use life_agent::session::{Models, Trouble};
use opentui::input::KeyEvent;
use std::collections::BTreeMap;

const MODELS_SHOWN: usize = 10;
const SERVICES: &[(&str, &str)] =
    &[("OpenAI", USUAL_API), ("OpenRouter", "https://openrouter.ai/api/v1"), ("Another", "")];
const CAUTION: usize = Agent::ALL.len();
const FROM_THE_PHONE: usize = CAUTION + 1;
const ABOUT_YOU: usize = FROM_THE_PHONE + 1;
const FOCUS_TIMER: usize = ABOUT_YOU + 1;
const FILE_MANAGER: usize = FOCUS_TIMER + 1;
const DAYS: usize = FILE_MANAGER + 1;
const PLACE: usize = DAYS + 1;
const LAST: usize = PLACE + 1;
const FRAMES: &[&str] = &["⠋", "⠙", "⠹", "⠸", "⠼", "⠴", "⠦", "⠧", "⠇", "⠏"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wish {
    Nothing,
    PassOn,
    Leave,
    GoOn,
    SetupAgain,
    AboutYou,
    FocusTimer,
    FileManager,
    Days,
    Place,
    RestartTheAssistant,
    LookForKey(String),
    ForgetKey(String),
    Connect(Agent, Option<(String, Secret)>),
    StopConnecting,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Editing {
    pub place: (usize, usize),
    pub text: String,
    pub is_secret: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Blank {
    Service,
    Address,
    Key,
}

#[derive(Clone, Debug, PartialEq)]
enum Progress {
    Filling,
    AskedToStay,
    Connecting(usize),
    Failed(String),
}

const HOW_TO_GO_BACK: &str = "Enter goes on, Esc goes back";

#[derive(Clone, Debug)]
struct Details {
    agent: Agent,
    at: usize,
    service: usize,
    address: String,
    key: String,
    edition: usize,
    saved_key: Option<String>,
    needs_key: bool,
    progress: Progress,
}

#[derive(Clone, Debug)]
struct Choosing {
    agent: Agent,
    models: Models,
    filter: String,
    at: usize,
}

#[derive(Clone, Debug)]
enum View {
    List,
    Details(Details),
    Models(Choosing),
}

pub struct Connections {
    pub preferences: Preferences,
    standing: BTreeMap<Agent, Standing>,
    is_part_of_setup: bool,
    at: usize,
    view: View,
    news: String,
    before_trying: Option<Preferences>,
    running: Option<(Agent, Models)>,
}

pub fn where_and_for_what(agent: Agent, goes: &Destination) -> (String, &'static str) {
    let price = match (agent, goes) {
        (Agent::Claude, _) => ", by plan or key",
        (Agent::ClaudeApi, _) => ", you pay by use",
        (Agent::Local, Destination::StaysHere) => ", free",
        (Agent::OpenCode | Agent::Api, Destination::Goes(_)) => ", free or paid",
        _ => "",
    };
    (goes.to_string(), price)
}

fn about(agent: Agent, goes: &Destination) -> String {
    let (what, caution) = match agent {
        Agent::Claude => {
            ("Uses the Claude Code app you are signed in to, with the plan or the key you use there.", "")
        }
        Agent::OpenCode => ("Uses the OpenCode app and the services you connected there.", ""),
        Agent::ClaudeApi => ("Uses a key from platform.claude.com, and you pay for what you use.", ""),
        Agent::Api => ("Works with any service that speaks the OpenAI protocol.", ""),
        Agent::Local => (
            "Uses Ollama, LM Studio or llama.cpp.",
            " Small models make more mistakes and can be slow without a strong graphics card.",
        ),
    };
    format!("{what} Each request, with the data it looks at, {goes}.{caution}")
}

impl Details {
    fn new(agent: Agent, preferences: &Preferences) -> Self {
        let address = preferences.address(agent).unwrap_or_default().to_owned();
        let known = SERVICES.iter().position(|(_, known)| *known == address);
        Self {
            agent,
            at: 0,
            service: known.unwrap_or(SERVICES.len() - 1),
            address,
            key: String::new(),
            edition: 0,
            saved_key: None,
            needs_key: false,
            progress: Progress::Filling,
        }
    }

    fn blanks(&self) -> Vec<Blank> {
        let is_another = self.service == SERVICES.len() - 1;
        match self.agent {
            Agent::Claude | Agent::OpenCode => Vec::new(),
            Agent::ClaudeApi => vec![Blank::Key],
            Agent::Api if is_another => vec![Blank::Service, Blank::Address, Blank::Key],
            Agent::Api => vec![Blank::Service, Blank::Key],
            Agent::Local if self.needs_key || self.saved_key.is_some() => vec![Blank::Address, Blank::Key],
            Agent::Local => vec![Blank::Address],
        }
    }

    fn blank(&self) -> Option<Blank> {
        self.blanks().get(self.at).copied()
    }

    fn place(&self) -> Option<String> {
        place_of(self.agent, Some(&self.address))
    }

    fn step(&mut self, by: isize) {
        let count = self.blanks().len().max(1) as isize;
        self.at = (self.at as isize + by).rem_euclid(count) as usize;
    }

    fn choose_service(&mut self, service: usize) -> Wish {
        let service = service.min(SERVICES.len() - 1);
        if service == self.service {
            return Wish::Nothing;
        }
        self.service = service;
        SERVICES[service].1.clone_into(&mut self.address);
        self.key.clear();
        self.saved_key = None;
        self.progress = Progress::Filling;
        self.look_for_key()
    }

    fn look_for_key(&self) -> Wish {
        self.place().map_or(Wish::Nothing, Wish::LookForKey)
    }

    fn goes(&self, saved: &Preferences, running: Option<&Models>) -> Destination {
        let mut wanted = saved.clone();
        let is_changed = saved.address(self.agent).unwrap_or_default() != self.address;
        if is_changed || self.agent == Agent::Api {
            wanted.prefer_address(self.agent, &self.address);
        }
        Destination::of(self.agent, running.filter(|_| !is_changed), &wanted)
    }

    fn rows(&self, goes: &Destination) -> Vec<Row> {
        let mut rows = vec![
            Row::Title(self.agent.name().to_owned()),
            Row::Words(about(self.agent, goes), Tone::Quiet),
            Row::Space,
        ];
        let blanks = self.blanks();
        for (index, blank) in blanks.iter().enumerate() {
            let is_active = index == self.at;
            let field = |label: &str, value: &str, ghost: String, is_secret: bool| {
                Row::Field(Field {
                    index,
                    label: label.to_owned(),
                    value: value.to_owned(),
                    ghost,
                    is_active,
                    is_secret,
                })
            };
            rows.push(match blank {
                Blank::Service => Row::Picks {
                    index,
                    label: "Service".to_owned(),
                    options: SERVICES.iter().map(|(name, _)| (*name).to_owned()).collect(),
                    chosen: self.service,
                    is_active,
                },
                Blank::Address if self.agent == Agent::Local => {
                    field("Address", &self.address, "found automatically".to_owned(), false)
                }
                Blank::Address => field("Address", &self.address, "https://…/v1".to_owned(), false),
                Blank::Key => {
                    let is_trying = matches!(self.progress, Progress::Connecting(_));
                    let ghost = match &self.saved_key {
                        Some(hint) if is_trying => hint.clone(),
                        Some(hint) => format!("{hint} is saved"),
                        None => "paste your key".to_owned(),
                    };
                    field("Key", &self.key, ghost, true)
                }
            });
        }
        if !blanks.is_empty() {
            rows.push(Row::Space);
        }
        if blanks.contains(&Blank::Key) {
            let safe = "The key is kept in this computer's password storage, never in your data files.";
            rows.extend([Row::Words(safe.to_owned(), Tone::Quiet), Row::Space]);
        }
        match &self.progress {
            Progress::Filling => {}
            Progress::AskedToStay => {
                rows.extend([Row::Words(HOW_TO_GO_BACK.to_owned(), Tone::Plain), Row::Space]);
            }
            Progress::Connecting(frame) => {
                let sign = FRAMES[frame % FRAMES.len()];
                rows.extend([Row::Words(format!("{sign} Connecting…"), Tone::Accent), Row::Space]);
            }
            Progress::Failed(problem) => {
                rows.extend([Row::Words(problem.clone(), Tone::Warn), Row::Space]);
            }
        }
        rows.push(Row::Buttons {
            next: "Connect".to_owned(),
            next_key: self.key_to_connect(),
            back: "Back".to_owned(),
        });
        rows
    }

    fn key_to_connect(&self) -> &'static str {
        if self.at + 1 >= self.blanks().len() { "Enter" } else { "PgDn" }
    }

    fn connect(&mut self) -> Wish {
        if matches!(self.progress, Progress::Connecting(_)) {
            return Wish::Nothing;
        }
        let key = Secret::new(&self.key);
        if self.agent == Agent::Api && self.address.trim().is_empty() {
            self.progress = Progress::Failed("Write the address of the service first.".to_owned());
            return Wish::Nothing;
        }
        let key = match (key, self.place()) {
            (Some(key), Some(place)) => {
                self.saved_key = Some(key.hint());
                self.key.clear();
                self.edition += 1;
                Some((place, key))
            }
            (Some(_), None) => {
                self.progress = Progress::Failed("Write the address the key belongs to.".to_owned());
                return Wish::Nothing;
            }
            (None, _) => None,
        };
        self.progress = Progress::Connecting(0);
        Wish::Connect(self.agent, key)
    }

    fn connects_on(&self, key: &KeyEvent) -> bool {
        key.matches("pagedown") || (key.matches("return") && self.key_to_connect() == "Enter")
    }

    fn steer(&mut self, key: &KeyEvent) -> Wish {
        let blank = self.blank();
        match () {
            () if key.matches("return") => self.step(1),
            () if key.matches("tab") || key.matches("down") => self.step(1),
            () if key.matches("shift+tab") || key.matches("up") => self.step(-1),
            () if blank == Some(Blank::Service) => {
                let by = match () {
                    () if key.matches("right") || key.matches("l") || key.matches("space") => 1,
                    () if key.matches("left") || key.matches("h") => SERVICES.len() - 1,
                    () => return Wish::Nothing,
                };
                return self.choose_service((self.service + by) % SERVICES.len());
            }
            () if key.matches("ctrl+d") && blank == Some(Blank::Key) && self.key.is_empty() => {
                return self.place().map_or(Wish::Nothing, Wish::ForgetKey);
            }
            () => return if blank.is_some() { Wish::PassOn } else { Wish::Nothing },
        }
        Wish::Nothing
    }
}

impl Choosing {
    fn fitting(&self) -> Vec<usize> {
        let words = self.filter.to_lowercase();
        let holds = |text: &str| words.split_whitespace().all(|word| text.contains(word));
        let models = self.models.choices.iter().enumerate();
        models
            .filter(|(_, model)| holds(&format!("{} {}", model.id, model.name).to_lowercase()))
            .map(|(index, _)| index)
            .collect()
    }

    fn rows(&self) -> Vec<Row> {
        let fitting = self.fitting();
        let mut rows = vec![
            Row::Title("Which model should answer?".to_owned()),
            Row::Words(
                format!(
                    "{} is connected. {} to choose from.",
                    self.agent.name(),
                    counted(self.models.choices.len())
                ),
                Tone::Good,
            ),
            Row::Space,
            Row::Field(Field {
                index: 0,
                label: "Find".to_owned(),
                value: self.filter.clone(),
                ghost: "type a part of the name".to_owned(),
                is_active: true,
                is_secret: false,
            }),
            Row::Space,
        ];
        let first = self.at.saturating_sub(MODELS_SHOWN - 1);
        for (row, index) in fitting.iter().enumerate().skip(first).take(MODELS_SHOWN) {
            let model = &self.models.choices[*index];
            rows.push(Row::Item(Item {
                is_a_tick: false,
                index: row,
                mark: Some(model.id == self.models.current),
                name: model.name.clone(),
                note: String::new(),
                aside: model.note.clone(),
                tone: Tone::Quiet,
                is_active: row == self.at,
            }));
        }
        match fitting.len() {
            0 => rows.push(Row::Words("No model has this name.".to_owned(), Tone::Warn)),
            count if count > MODELS_SHOWN => {
                rows.push(Row::Words(format!("{} of {count}", self.at + 1), Tone::Quiet));
            }
            _ => {}
        }
        rows
    }
}

fn counted(models: usize) -> String {
    if models == 1 { "1 model".to_owned() } else { format!("{models} models") }
}

impl Connections {
    pub fn new(preferences: Preferences, is_part_of_setup: bool) -> Self {
        let agent = preferences.agent();
        Self {
            preferences,
            standing: BTreeMap::new(),
            is_part_of_setup,
            at: if is_part_of_setup {
                LAST
            } else {
                Agent::ALL.iter().position(|known| *known == agent).unwrap_or(0)
            },
            view: View::List,
            news: String::new(),
            before_trying: None,
            running: None,
        }
    }

    pub fn knowing(self, agent: Agent, models: Option<Models>) -> Self {
        Self { running: models.map(|models| (agent, models)), ..self }
    }

    fn models_of(&self, agent: Agent) -> Option<&Models> {
        self.running.as_ref().filter(|(running, _)| *running == agent).map(|(_, models)| models)
    }

    fn goes(&self, agent: Agent) -> Destination {
        Destination::of(agent, self.models_of(agent), &self.preferences)
    }

    pub fn is_connecting(&self) -> bool {
        matches!(&self.view, View::Details(Details { progress: Progress::Connecting(_), .. }))
    }

    pub fn hear_standing(&mut self, agent: Agent, standing: Standing) {
        self.standing.insert(agent, standing);
    }

    pub fn hear_saved_key(&mut self, place: &str, hint: Option<String>) {
        if let View::Details(details) = &mut self.view
            && details.place().as_deref() == Some(place)
        {
            details.saved_key = hint;
        }
    }

    pub fn hear_forgotten(&mut self, place: &str, forgotten: Result<(), String>, left: Option<String>) {
        if let View::Details(details) = &mut self.view
            && details.place().as_deref() == Some(place)
        {
            details.saved_key = left;
            if !matches!(details.progress, Progress::Connecting(_)) {
                details.progress = forgotten.map_or_else(Progress::Failed, |()| Progress::Filling);
            }
        }
    }

    pub fn pulse(&mut self) {
        if let View::Details(Details { progress: Progress::Connecting(frame), .. }) = &mut self.view {
            *frame += 1;
        }
    }

    fn go_back(&mut self) -> Wish {
        let was_connecting = self.is_connecting();
        if let Some(before) = self.before_trying.take() {
            self.preferences = before;
        }
        self.view = View::List;
        if was_connecting { Wish::StopConnecting } else { Wish::Nothing }
    }

    fn connect(&mut self) -> Wish {
        let View::Details(details) = &mut self.view else { return Wish::Nothing };
        let wish = details.connect();
        if matches!(wish, Wish::Connect(..)) && matches!(details.agent, Agent::Api | Agent::Local) {
            self.before_trying.get_or_insert_with(|| self.preferences.clone());
            let address = details.address.trim();
            if self.preferences.address(details.agent).unwrap_or_default() != address {
                self.running = None;
            }
            self.preferences.prefer_address(details.agent, address);
        }
        wish
    }

    pub fn failed(&mut self, trouble: &Trouble) {
        let View::Details(details) = &mut self.view else { return };
        let text = match trouble {
            Trouble::NeedsLogin if details.agent.is_own_program() => {
                format!("{} needs you to log in. {}", details.agent.name(), details.agent.how_to_log_in())
            }
            Trouble::NeedsLogin => {
                details.needs_key = true;
                let key = details.blanks().iter().position(|blank| *blank == Blank::Key);
                details.at = key.unwrap_or(details.at);
                "A key is needed here.".to_owned()
            }
            Trouble::Problem(problem) => problem.clone(),
            Trouble::Left(last) if last.is_empty() => format!("{} stopped.", details.agent.name()),
            Trouble::Left(last) => format!("{} stopped: {last}", details.agent.name()),
        };
        details.progress = Progress::Failed(text);
    }

    pub fn connected(&mut self, models: Option<Models>) -> Wish {
        let View::Details(details) = &self.view else { return Wish::Nothing };
        let agent = details.agent;
        let Some(models) = models.filter(|models| !models.choices.is_empty()) else {
            self.running = None;
            return self.use_from_now(agent, None);
        };
        let preferred = self.preferences.model(agent).unwrap_or(&models.current).to_owned();
        let at = models.choices.iter().position(|model| model.id == preferred).unwrap_or(0);
        self.view = View::Models(Choosing { agent, models, filter: String::new(), at });
        Wish::Nothing
    }

    fn use_from_now(&mut self, agent: Agent, model: Option<(String, String)>) -> Wish {
        self.before_trying = None;
        self.preferences.prefer_agent(agent);
        self.news = format!("{} answers from now on.", agent.name());
        if let Some((id, name)) = model {
            self.preferences.prefer_model(agent, &id);
            self.news = format!("{} answers from now on, with {name}.", agent.name());
        }
        self.standing.insert(agent, Standing::Ready("connected".to_owned()));
        self.view = View::List;
        self.at = if self.is_part_of_setup { LAST } else { self.index_of(agent) };
        Wish::RestartTheAssistant
    }

    fn index_of(&self, agent: Agent) -> usize {
        Agent::ALL.iter().position(|known| *known == agent).unwrap_or(0)
    }

    fn choose_model(&mut self) -> Wish {
        let View::Models(choosing) = &self.view else { return Wish::Nothing };
        let Some(index) = choosing.fitting().get(choosing.at).copied() else { return Wish::Nothing };
        let model = &choosing.models.choices[index];
        let (agent, chosen) = (choosing.agent, (model.id.clone(), model.name.clone()));
        let models = Models { current: model.id.clone(), ..choosing.models.clone() };
        self.running = Some((agent, models));
        self.use_from_now(agent, Some(chosen))
    }

    pub fn open_agent(&mut self, agent: Agent) -> Wish {
        self.open(self.index_of(agent))
    }

    fn open(&mut self, index: usize) -> Wish {
        self.at = index;
        self.news.clear();
        let Some(agent) = Agent::ALL.get(index).copied() else {
            return match index {
                CAUTION => {
                    self.preferences.asks_always = !self.preferences.asks_always;
                    Wish::RestartTheAssistant
                }
                FROM_THE_PHONE => {
                    self.preferences.take_the_next_limit_a_day();
                    Wish::Nothing
                }
                ABOUT_YOU => Wish::AboutYou,
                FOCUS_TIMER => Wish::FocusTimer,
                FILE_MANAGER => Wish::FileManager,
                DAYS => Wish::Days,
                PLACE => Wish::Place,
                _ if self.is_part_of_setup => Wish::GoOn,
                _ => Wish::SetupAgain,
            };
        };
        let mut details = Details::new(agent, &self.preferences);
        if let Some(missing) = agent.missing() {
            details.progress = Progress::Failed(missing);
        } else if agent.is_own_program() {
            self.view = View::Details(details);
            return self.connect();
        }
        let wish = details.look_for_key();
        self.view = View::Details(details);
        wish
    }

    fn step(&mut self, by: usize) {
        self.at = (self.at + by) % (LAST + 1);
        while self.is_part_of_setup && (FROM_THE_PHONE..LAST).contains(&self.at) {
            self.at = (self.at + by) % (LAST + 1);
        }
    }

    pub fn steer(&mut self, key: &KeyEvent) -> Wish {
        let leaves = key.matches("escape") || key.matches("ctrl+c") || key.matches("pageup");
        match &mut self.view {
            View::List => match () {
                () if leaves || (key.matches("q") && !self.is_part_of_setup) => return Wish::Leave,
                () if key.matches("pagedown") && self.is_part_of_setup => return Wish::GoOn,
                () if key.matches("return") || key.matches("space") || key.matches("l") => {
                    return self.open(self.at);
                }
                () if key.matches("down") || key.matches("j") || key.matches("tab") => {
                    self.step(1);
                }
                () if key.matches("up") || key.matches("k") || key.matches("shift+tab") => {
                    self.step(LAST);
                }
                () => {}
            },
            View::Details(_) if leaves => return self.go_back(),
            View::Details(details) if details.connects_on(key) => return self.connect(),
            View::Details(details) => return details.steer(key),
            View::Models(choosing) if leaves && choosing.agent.is_own_program() => return self.go_back(),
            View::Models(choosing) if leaves => {
                let details = Details::new(choosing.agent, &self.preferences);
                let wish = details.look_for_key();
                self.view = View::Details(details);
                return wish;
            }
            View::Models(_) if key.matches("return") => return self.choose_model(),
            View::Models(choosing) => {
                let count = choosing.fitting().len().max(1);
                match () {
                    () if key.matches("down") || key.matches("tab") || key.matches("ctrl+n") => {
                        choosing.at = (choosing.at + 1) % count;
                    }
                    () if key.matches("up") || key.matches("shift+tab") || key.matches("ctrl+p") => {
                        choosing.at = (choosing.at + count - 1) % count;
                    }
                    () => return Wish::PassOn,
                }
            }
        }
        Wish::Nothing
    }

    pub fn click(&mut self, spot: Spot) -> Wish {
        match (&mut self.view, spot) {
            (View::List, Spot::Item(index)) => return self.open(index),
            (View::Details(details), Spot::Field(index)) => details.at = index,
            (View::Details(details), Spot::Pick(index, option)) => {
                details.at = index;
                return details.choose_service(option);
            }
            (View::Details(_), Spot::Next) => return self.connect(),
            (View::Details(_), Spot::Back) => return self.go_back(),
            (View::Models(choosing), Spot::Item(row)) => {
                choosing.at = row;
                return self.choose_model();
            }
            _ => {}
        }
        Wish::Nothing
    }

    pub fn keeps_what_is_typed(&mut self) -> bool {
        match &mut self.view {
            View::List => false,
            View::Models(choosing) => !choosing.filter.trim().is_empty(),
            View::Details(details) => {
                let saved = self.preferences.address(details.agent).unwrap_or_default();
                let is_offered = SERVICES.iter().any(|(_, address)| *address == details.address);
                let is_new_address = details.address.trim() != saved && !is_offered;
                let has_typed = is_new_address || !details.key.trim().is_empty();
                if has_typed && !matches!(details.progress, Progress::Connecting(_)) {
                    details.progress = Progress::AskedToStay;
                }
                has_typed
            }
        }
    }

    pub fn typed(&mut self, text: &str) {
        match &mut self.view {
            View::List => {}
            View::Details(details) => {
                match details.blank() {
                    Some(Blank::Address) => text.clone_into(&mut details.address),
                    Some(Blank::Key) => text.clone_into(&mut details.key),
                    _ => return,
                }
                if matches!(details.progress, Progress::Failed(_) | Progress::AskedToStay) {
                    details.progress = Progress::Filling;
                }
            }
            View::Models(choosing) if choosing.filter != text => {
                text.clone_into(&mut choosing.filter);
                choosing.at = 0;
            }
            View::Models(_) => {}
        }
    }

    pub fn editing(&self) -> Option<Editing> {
        match &self.view {
            View::List => None,
            View::Details(details) => {
                let (text, is_secret) = match details.blank()? {
                    Blank::Service => return None,
                    Blank::Address => (&details.address, false),
                    Blank::Key => (&details.key, true),
                };
                let place =
                    (1 + details.service, details.edition * 16 + details.blanks().len() * 4 + details.at);
                Some(Editing { place, text: text.clone(), is_secret })
            }
            View::Models(choosing) => {
                Some(Editing { place: (9, 0), text: choosing.filter.clone(), is_secret: false })
            }
        }
    }

    pub fn rows(&self) -> Vec<Row> {
        match &self.view {
            View::List => self.list(),
            View::Details(details) => {
                details.rows(&details.goes(&self.preferences, self.models_of(details.agent)))
            }
            View::Models(choosing) => choosing.rows(),
        }
    }

    pub fn hints(&self) -> Vec<(&'static str, &'static str)> {
        match &self.view {
            View::List if self.is_part_of_setup => {
                vec![("j k", "choose"), ("Enter", "open"), ("PgDn", "go on"), ("Esc", "back")]
            }
            View::List => vec![("j k", "choose"), ("Enter", "open"), ("Esc", "close")],
            View::Details(details) => {
                let enter = if details.key_to_connect() == "Enter" { "connect" } else { "next" };
                let mut hints = vec![("Enter", enter), ("Esc", "back")];
                match details.blank() {
                    Some(Blank::Service) => hints.insert(0, ("h l", "choose")),
                    Some(Blank::Key) if details.saved_key.is_some() && details.key.is_empty() => {
                        hints.push(("Ctrl+D", "forget the saved key"));
                    }
                    _ => {}
                }
                hints
            }
            View::Models(_) => vec![("↑ ↓", "choose"), ("Enter", "use it"), ("Esc", "back")],
        }
    }

    fn last_row(&self, name: &str, note: &str) -> Row {
        Row::Item(Item {
            index: LAST,
            name: name.to_owned(),
            note: note.to_owned(),
            is_active: self.at == LAST,
            ..Item::default()
        })
    }

    fn list(&self) -> Vec<Row> {
        let chosen = self.preferences.agent();
        let mut rows = vec![
            Row::Title("Who answers when you press c?".to_owned()),
            Row::Words(
                "Whoever you choose sees your data only through Life's own tools, and asks you before a change that matters."
                    .to_owned(),
                Tone::Quiet,
            ),
            Row::Space,
        ];
        if self.is_part_of_setup {
            rows.push(if self.preferences.is_chosen() {
                self.last_row("Go on", "you can change this later: press s")
            } else {
                self.last_row("Skip", "press s to choose one later")
            });
            rows.push(Row::Space);
        }
        for (index, agent) in Agent::ALL.into_iter().enumerate() {
            let (aside, tone) = match self.standing.get(&agent) {
                Some(Standing::Ready(text)) => (format!("✓ {text}"), Tone::Good),
                Some(Standing::Missing(text)) => (text.clone(), Tone::Quiet),
                None => ("…".to_owned(), Tone::Quiet),
            };
            let (goes, price) = where_and_for_what(agent, &self.goes(agent));
            rows.push(Row::Item(Item {
                is_a_tick: false,
                index,
                mark: Some(agent == chosen && self.preferences.is_chosen()),
                name: agent.name().to_owned(),
                note: [&goes, price].concat(),
                aside,
                tone,
                is_active: index == self.at,
            }));
        }
        let asks = self.preferences.asks_always;
        rows.push(Row::Space);
        rows.push(Row::Item(Item {
            is_a_tick: false,
            index: CAUTION,
            name: "Ask before every change".to_owned(),
            note: if asks { "" } else { "now small additions are saved at once" }.to_owned(),
            aside: if asks { "on" } else { "off" }.to_owned(),
            tone: if asks { Tone::Good } else { Tone::Quiet },
            is_active: self.at == CAUTION,
            mark: None,
        }));
        if !self.is_part_of_setup {
            rows.push(Row::Item(Item {
                index: FROM_THE_PHONE,
                name: "Requests from your phone".to_owned(),
                note: "the most in a day, a model on this computer has no limit".to_owned(),
                aside: format!("{} a day", self.preferences.from_the_phone_a_day()),
                is_active: self.at == FROM_THE_PHONE,
                ..Item::default()
            }));
            rows.push(Row::Item(Item {
                index: ABOUT_YOU,
                name: "About you".to_owned(),
                note: "a note that goes along with each request, also /about".to_owned(),
                is_active: self.at == ABOUT_YOU,
                ..Item::default()
            }));
            rows.push(Row::Item(Item {
                index: FOCUS_TIMER,
                name: "Monk mode timer".to_owned(),
                note: "lengths of rounds and breaks, also s in Monk mode".to_owned(),
                is_active: self.at == FOCUS_TIMER,
                ..Item::default()
            }));
            rows.push(Row::Item(Item {
                index: FILE_MANAGER,
                name: "File manager".to_owned(),
                note: "opens the folders of your projects, also S in Projects".to_owned(),
                is_active: self.at == FILE_MANAGER,
                ..Item::default()
            }));
            rows.push(Row::Item(Item {
                index: DAYS,
                name: "Days of your life".to_owned(),
                note: "your birth date and an average day, for life status and a bar".to_owned(),
                is_active: self.at == DAYS,
                ..Item::default()
            }));
            rows.push(Row::Item(Item {
                index: PLACE,
                name: "Your place".to_owned(),
                note: "for sunrise and golden hour, kept on this computer".to_owned(),
                is_active: self.at == PLACE,
                ..Item::default()
            }));
        }
        if !self.is_part_of_setup {
            rows.push(self.last_row("First setup", "answer the first questions again"));
        }
        rows.push(Row::Space);
        if !self.news.is_empty() {
            rows.push(Row::Words(self.news.clone(), Tone::Good));
        } else if let Some(agent) = Agent::ALL.get(self.at) {
            rows.push(Row::Words(about(*agent, &self.goes(*agent)), Tone::Plain));
        }
        rows
    }
}
