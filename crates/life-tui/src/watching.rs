use crate::connections::Editing;
use crate::sheet::{Field, Item, Page, Row, Spot, Tone};
use jiff::Zoned;
use life_agent::garmin::{DAYS_A_KEY_WORKS, State};
use life_agent::keys::Secret;
use opentui::prelude::KeyEvent;

const KEY_PAGE: usize = 0;
const KEY: usize = 1;
const WORKS: usize = 2;
const PLACE_OF_KEY: usize = 20;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WatchShown {
    pub is_connected: bool,
    pub is_fetching: bool,
    pub short: String,
    pub words: String,
    pub is_a_problem: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchWish {
    Fetch,
    NewKey,
    Disconnect,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyStep {
    Stay,
    PassOn,
    Leave,
    OpenKeyPage,
    Connect(Secret, i32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Progress {
    Filling,
    AskedToStay,
    Checking,
    Failed(String),
}

pub struct KeyWindow {
    key: String,
    works: usize,
    at: usize,
    edition: usize,
    progress: Progress,
}

impl WatchShown {
    pub fn of(state: &State, is_fetching: bool, now: &Zoned) -> Self {
        let numbers = state.numbers_from();
        let up_to = numbers.map(|day| {
            if day == now.date() { "today".to_owned() } else { day.strftime("%-d %b").to_string() }
        });
        let ends = state.key_ends_soon(now.date()).map(|end| end.strftime("%-d %b").to_string());
        let short = match (&ends, &up_to) {
            _ if state.is_refused => "new key".to_owned(),
            (Some(end), _) => format!("ends {end}"),
            (None, Some(day)) => day.clone(),
            (None, None) => "no data".to_owned(),
        };
        let mut words = Vec::new();
        match (&state.problem, &up_to) {
            _ if is_fetching && state.is_filling_history() => {
                words.push("Fetching the last year. The page fills by itself".to_owned());
            }
            _ if is_fetching => words.push("Fetching".to_owned()),
            (Some(problem), _) => words.push(problem.clone()),
            (None, Some(day)) => words.push(format!("Your numbers are up to {day}")),
            (None, None) => words.push("Garmin has no numbers for these days".to_owned()),
        }
        if let Some(end) = ends.as_ref().filter(|_| !state.is_refused) {
            words.push(format!("Your Garmin key ends on {end}. Enter for a new one"));
        }
        Self {
            is_connected: state.is_connected,
            is_fetching,
            short,
            words: words.join(". "),
            is_a_problem: !is_fetching && (state.problem.is_some() || ends.is_some()),
        }
    }
}

impl Default for KeyWindow {
    fn default() -> Self {
        Self {
            key: String::new(),
            works: DAYS_A_KEY_WORKS.len() - 1,
            at: KEY_PAGE,
            edition: 0,
            progress: Progress::Filling,
        }
    }
}

impl KeyWindow {
    pub fn page(&self) -> Page {
        let enter = if self.at == KEY_PAGE { "open the page" } else { "check and save" };
        let mut hints = vec![("Enter", enter), ("Tab", "next"), ("Esc", "not now")];
        if self.at == WORKS {
            hints.insert(0, ("h l", "choose"));
        }
        Page { heading: "Connect Garmin", rows: self.rows(), hints, ..Page::default() }
    }

    fn rows(&self) -> Vec<Row> {
        let words = |text: &str, tone| Row::Words(text.to_owned(), tone);
        let mut rows = vec![
            words(
                "Life reads sleep, endurance, activities, pulse and steps. It only reads. You make a key yourself in Garmin Connect. It is not your password.",
                Tone::Plain,
            ),
            Row::Space,
            Row::Item(Item {
                index: KEY_PAGE,
                name: "Open Garmin Connect in your browser".to_owned(),
                is_active: self.at == KEY_PAGE,
                ..Item::default()
            }),
            words("There: Create Key, read the terms, choose how long it works, Create.", Tone::Plain),
            words("Garmin shows the key only once: copy it and paste it here.", Tone::Plain),
            Row::Space,
            Row::Field(Field {
                index: KEY,
                label: "Key".to_owned(),
                value: self.key.clone(),
                ghost: "paste your key".to_owned(),
                is_active: self.at == KEY,
                is_secret: true,
            }),
            Row::Picks {
                index: WORKS,
                label: "Key works".to_owned(),
                options: DAYS_A_KEY_WORKS.iter().map(|(name, _)| (*name).to_owned()).collect(),
                chosen: self.works,
                is_active: self.at == WORKS,
            },
            Row::Space,
        ];
        let told = match &self.progress {
            Progress::Filling => None,
            Progress::AskedToStay => Some(("Enter goes on, Esc closes and forgets the key", Tone::Plain)),
            Progress::Checking => Some(("Asking Garmin about the key", Tone::Accent)),
            Progress::Failed(problem) => Some((problem.as_str(), Tone::Warn)),
        };
        if let Some((text, tone)) = told {
            rows.extend([words(text, tone), Row::Space]);
        }
        rows.extend([
            words("Then the last year comes in by itself.", Tone::Quiet),
            Row::Buttons {
                next: "Check and save".to_owned(),
                next_key: if self.at == KEY_PAGE { "PgDn" } else { "Enter" },
                back: "Not now".to_owned(),
            },
            Row::Space,
            words(
                "The key goes into the password storage of this computer, not into your notes and not to your other devices. If you ask your assistant about your health, it reads these numbers too.",
                Tone::Quiet,
            ),
        ]);
        rows
    }

    pub fn editing(&self) -> Option<Editing> {
        (self.at == KEY).then(|| Editing {
            place: (PLACE_OF_KEY, self.edition),
            text: self.key.clone(),
            is_secret: true,
        })
    }

    pub fn typed(&mut self, text: &str) {
        if self.at == KEY && self.key != text {
            text.clone_into(&mut self.key);
            if self.progress != Progress::Checking {
                self.progress = Progress::Filling;
            }
        }
    }

    pub fn keeps_what_is_typed(&mut self) -> bool {
        let has_typed = !self.key.trim().is_empty();
        if has_typed && self.progress != Progress::Checking {
            self.progress = Progress::AskedToStay;
        }
        has_typed
    }

    pub fn failed(&mut self, problem: &str) {
        self.progress = Progress::Failed(problem.to_owned());
        self.at = KEY;
        self.edition += 1;
    }

    fn connect(&mut self) -> KeyStep {
        if self.progress == Progress::Checking {
            return KeyStep::Stay;
        }
        self.edition += 1;
        let Some(key) = Secret::new(&std::mem::take(&mut self.key)) else {
            self.at = KEY;
            self.progress = Progress::Failed("Paste the key first".to_owned());
            return KeyStep::Stay;
        };
        self.progress = Progress::Checking;
        KeyStep::Connect(key, DAYS_A_KEY_WORKS[self.works].1)
    }

    fn open_the_page(&mut self) -> KeyStep {
        self.at = KEY;
        KeyStep::OpenKeyPage
    }

    fn step(&mut self, by: usize) -> KeyStep {
        self.at = (self.at + by) % (WORKS + 1);
        KeyStep::Stay
    }

    fn choose(&mut self, by: usize) -> KeyStep {
        self.works = (self.works + by) % DAYS_A_KEY_WORKS.len();
        KeyStep::Stay
    }

    pub fn steer(&mut self, key: &KeyEvent) -> KeyStep {
        let is = |names: &[&str]| names.iter().any(|name| key.matches(*name));
        match () {
            () if is(&["escape", "ctrl+c"]) => KeyStep::Leave,
            () if is(&["pagedown"]) => self.connect(),
            () if is(&["return"]) && self.at == KEY_PAGE => self.open_the_page(),
            () if is(&["return"]) => self.connect(),
            () if is(&["tab", "down"]) => self.step(1),
            () if is(&["shift+tab", "up"]) => self.step(WORKS),
            () if self.at == KEY => KeyStep::PassOn,
            () if is(&["j"]) => self.step(1),
            () if is(&["k"]) => self.step(WORKS),
            () if self.at == WORKS && is(&["l", "right", "space"]) => self.choose(1),
            () if self.at == WORKS && is(&["h", "left"]) => self.choose(DAYS_A_KEY_WORKS.len() - 1),
            () => KeyStep::Stay,
        }
    }

    pub fn click(&mut self, spot: Spot) -> KeyStep {
        match spot {
            Spot::Item(_) => return self.open_the_page(),
            Spot::Field(index) => self.at = index,
            Spot::Pick(index, option) => {
                self.at = index;
                self.works = option;
            }
            Spot::Next => return self.connect(),
            Spot::Back => return KeyStep::Leave,
            Spot::Step(_) | Spot::Line(_) => {}
        }
        KeyStep::Stay
    }
}
