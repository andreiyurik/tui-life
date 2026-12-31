use crate::keys::{Forgotten, Keys, Secret};
use jiff::civil::Date;
use jiff::fmt::rfc2822;
use jiff::{SignedDuration, Timestamp, ToSpan, Zoned};
use life_core::store::device_of_the_watch;
use life_core::watch::{Kind, Reading, Span, names_and_types};
use life_core::{Author, Store};
use reqwest::header::{AUTHORIZATION, HeaderMap, HeaderValue, RETRY_AFTER};
use reqwest::redirect::Policy;
use reqwest::{Client, Method, Response, StatusCode};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::runtime::Builder;

pub const PLACE: &str = "personal.connectapi.garmin.com";
pub const KEY_PAGE: &str = "https://connect.garmin.com/app/settings/personalApiToken";
pub const DAYS_A_KEY_WORKS: [(&str, i32); 4] =
    [("30 days", 30), ("90 days", 90), ("180 days", 180), ("1 year", 365)];

const TOKEN_PATH: &str = "/personalapitoken-service/personal-api/personal-api-key/token";
const USER_AGENT: &str = "life";
const PATIENCE: Duration = Duration::from_secs(30);
const PAUSE: Duration = Duration::from_millis(300);
const STATE_FILE: &str = "garmin.json";
const STATE_LOCK: &str = ".garmin-state.lock";
const FETCH_LOCK: &str = ".garmin.lock";
const DAYS_READ_AGAIN: i32 = 14;
const DAYS_IN_A_STEP: i32 = 28;
const DAYS_OF_HISTORY: i32 = 365;
const DAYS_OF_WARNING: i32 = 7;
const ACTIVITIES_ON_A_PAGE: usize = 99;
const MOST_PAGES: usize = 40;
const LARGEST_ANSWER: usize = 32 * 1024 * 1024;
const USUAL_WAIT: SignedDuration = SignedDuration::from_hours(1);
const LONGEST_WAIT: SignedDuration = SignedDuration::from_hours(24);
const SHORTEST_BREAK: SignedDuration = SignedDuration::from_mins(1);
const LEAST_LIFE_OF_A_TOKEN: SignedDuration = SignedDuration::from_hours(23);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Reached {
    oldest: Date,
    newest: Date,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub is_connected: bool,
    pub is_refused: bool,
    pub key_ends: Option<Date>,
    pub problem: Option<String>,
    fetched: Option<Timestamp>,
    wait_until: Option<Timestamp>,
    history_from: Option<Date>,
    reached: BTreeMap<Kind, Reached>,
    key_number: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trouble {
    Silent,
    Refused,
    Closed,
    Broken,
    Wait(Timestamp),
    Locked,
    NotGiven(Kind),
    NotUnderstood(Kind),
    Changed(Kind),
    Half(Kind),
    TokenChanged,
    Disk(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fetched {
    pub values: usize,
    pub skipped: usize,
    pub troubles: Vec<Trouble>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    Done(Fetched),
    Busy,
    NotConnected,
}

pub struct Garmin {
    state_folder: PathBuf,
    root: PathBuf,
    device: String,
    keys: Arc<Keys>,
    address: String,
    pause: Duration,
    clock: Box<dyn Fn() -> Zoned + Send + Sync>,
}

struct Line<'a> {
    garmin: &'a Garmin,
    http: Client,
    key: Secret,
    token: HeaderValue,
    token_ends: Option<Timestamp>,
    is_renewed: bool,
}

impl State {
    pub fn numbers_from(&self) -> Option<Date> {
        self.reached.values().map(|reached| reached.newest).max()
    }

    pub fn is_filling_history(&self) -> bool {
        let is_partly = |reached: &Reached| self.history_from.is_some_and(|from| reached.oldest > from);
        self.is_connected && self.reached.values().any(is_partly)
    }

    pub fn is_due(&self, now: Timestamp, after: SignedDuration) -> bool {
        self.is_connected
            && !self.is_refused
            && self.wait_until.is_none_or(|until| until <= now)
            && self.fetched.is_none_or(|fetched| now.duration_since(fetched).abs() >= after)
    }

    pub fn key_ends_soon(&self, today: Date) -> Option<Date> {
        self.key_ends.filter(|end| self.is_connected && *end <= today.saturating_add(DAYS_OF_WARNING.days()))
    }

    pub fn waits_until(&self, now: Timestamp) -> Option<Timestamp> {
        self.wait_until.filter(|until| *until > now)
    }

    fn next_span(&self, kind: Kind, today: Date, is_recent_read: bool) -> Option<Span> {
        let step = |last: Date, least: Date| Span {
            first: last.saturating_sub((DAYS_IN_A_STEP - 1).days()).max(least),
            last,
        };
        let from = self.history_from?;
        match self.reached.get(&kind) {
            None => Some(step(today, from)),
            Some(reached) if !is_recent_read => {
                let again = reached.newest.min(today).saturating_sub((DAYS_READ_AGAIN - 1).days());
                let last = again.saturating_add((DAYS_IN_A_STEP - 1).days()).min(today);
                Some(Span { first: again, last })
            }
            Some(reached) if reached.newest < today => {
                let first = reached.newest.saturating_add(1.day());
                Some(Span { first, last: first.saturating_add((DAYS_IN_A_STEP - 1).days()).min(today) })
            }
            Some(reached) if reached.oldest > from => {
                Some(step(reached.oldest.saturating_sub(1.day()), from))
            }
            Some(_) => None,
        }
    }

    fn reach(&mut self, kind: Kind, span: Span) {
        let reached = self.reached.entry(kind).or_insert(Reached { oldest: span.first, newest: span.last });
        reached.oldest = reached.oldest.min(span.first);
        reached.newest = reached.newest.max(span.last);
    }
}

impl Trouble {
    fn stops_the_fetch(&self) -> bool {
        matches!(
            self,
            Self::Silent
                | Self::Refused
                | Self::Closed
                | Self::Wait(_)
                | Self::Locked
                | Self::TokenChanged
                | Self::Disk(_)
        )
    }

    pub fn told(&self, numbers_from: Option<Date>, now: &Zoned) -> String {
        let numbers = numbers_from
            .map_or_else(String::new, |day| format!(". Your numbers are from {}", day.strftime("%-d %b")));
        match self {
            Self::Silent => format!("Garmin did not answer{numbers}"),
            Self::Refused => {
                "Garmin does not accept this key. It may have ended or been deleted. Enter for a new one"
                    .to_owned()
            }
            Self::Closed => format!("Garmin did not let Life in. It tries again later{numbers}"),
            Self::Broken => format!("Garmin has a problem now{numbers}"),
            Self::Wait(until) => {
                let until = until.to_zoned(now.time_zone().clone());
                let form = if until.date() == now.date() { "%H:%M" } else { "%-d %b, %H:%M" };
                format!("Garmin asks to wait. Life tries again after {}", until.strftime(form))
            }
            Self::Locked => {
                "The password storage is locked or has no Garmin key. Unlock it and press r".to_owned()
            }
            Self::NotGiven(kind) => format!("Garmin does not give {} with this key", kind.title()),
            Self::NotUnderstood(kind) => format!(
                "Garmin did not understand Life's question about {}. Life may need an update",
                kind.title()
            ),
            Self::Changed(kind) => {
                format!("Garmin's answer about {} has changed. Life may need an update", kind.title())
            }
            Self::Half(kind) => {
                format!("Garmin's answer about {} broke off. Life asks again next time", kind.title())
            }
            Self::TokenChanged => {
                "Garmin's answer to the key has changed. Life may need an update".to_owned()
            }
            Self::Disk(problem) => problem.clone(),
        }
    }
}

fn seconds_to_wait(headers: &HeaderMap, now: Timestamp) -> Timestamp {
    let told = headers.get(RETRY_AFTER).and_then(|value| value.to_str().ok()).map(str::trim);
    let wait = told.and_then(|told| match told.parse::<i64>() {
        Ok(seconds) => Some(SignedDuration::from_secs(seconds)),
        Err(_) => Some(rfc2822::parse(told).ok()?.timestamp().duration_since(now)),
    });
    let wait = wait.unwrap_or(USUAL_WAIT).clamp(SHORTEST_BREAK, LONGEST_WAIT);
    now.checked_add(wait).unwrap_or(now)
}

fn bytes_of_base64(text: &str) -> Option<Vec<u8>> {
    let (mut bytes, mut kept, mut bits) = (Vec::new(), 0_u32, 0);
    for letter in text.trim_end_matches('=').bytes() {
        let value = match letter {
            b'A'..=b'Z' => letter - b'A',
            b'a'..=b'z' => letter - b'a' + 26,
            b'0'..=b'9' => letter - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        kept = (kept << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((kept >> bits) as u8);
            kept &= (1 << bits) - 1;
        }
    }
    Some(bytes)
}

fn end_of_token(token: &str) -> Option<Timestamp> {
    let body = bytes_of_base64(token.split('.').nth(1)?)?;
    let claims: Value = serde_json::from_slice(&body).ok()?;
    Timestamp::from_second(claims.get("exp")?.as_i64()?).ok()
}

async fn whole_body(mut answer: Response) -> Option<Vec<u8>> {
    let mut body = Vec::new();
    while let Some(part) = answer.chunk().await.ok()? {
        body.extend_from_slice(&part);
        if body.len() > LARGEST_ANSWER {
            return None;
        }
    }
    Some(body)
}

fn as_header(word: &str, secret: &str) -> Option<HeaderValue> {
    let mut value = HeaderValue::from_str(&format!("{word} {secret}")).ok()?;
    value.set_sensitive(true);
    Some(value)
}

fn token_in(answer: &str) -> Option<&str> {
    let token = answer.trim().trim_matches('"');
    let is_a_token = !token.is_empty()
        && token.bytes().all(|letter| letter.is_ascii_alphanumeric() || b"-_.=+/~".contains(&letter));
    is_a_token.then_some(token)
}

fn question(kind: Kind, span: Span, page: usize) -> String {
    let Span { first, last } = span;
    let between = format!("startDate={first}&endDate={last}");
    match kind {
        Kind::Sleep => format!("/sleep-service/sleep/dailySleepSummariesByDate?{between}"),
        Kind::Endurance => format!("/metrics-service/metrics/maxmet/daily/{first}/{last}"),
        Kind::Days => format!("/usersummary-service/v2/dailysummaries?{between}"),
        Kind::Hrv => format!("/hrv-service/hrv/daily/{first}/{last}"),
        Kind::Activities => {
            let start = page * ACTIVITIES_ON_A_PAGE;
            let part = format!("start={start}&limit={ACTIVITIES_ON_A_PAGE}");
            format!("/activitylist-service/activities/search/activities?{between}&{part}")
        }
    }
}

impl Line<'_> {
    async fn open(garmin: &Garmin, key: Secret) -> Result<Line<'_>, Trouble> {
        let http = Client::builder()
            .user_agent(USER_AGENT)
            .timeout(PATIENCE)
            .redirect(Policy::none())
            .https_only(garmin.address.starts_with("https://"))
            .build()
            .map_err(|_| Trouble::Silent)?;
        let token = HeaderValue::from_static("");
        let mut line = Line { garmin, http, key, token, token_ends: None, is_renewed: false };
        line.take_a_token().await?;
        Ok(line)
    }

    async fn take_a_token(&mut self) -> Result<(), Trouble> {
        let key = as_header("ApiKey", self.key.reveal()).ok_or(Trouble::Refused)?;
        let asked = self.http.request(Method::POST, format!("{}{TOKEN_PATH}", self.garmin.address));
        let answer = asked.header(AUTHORIZATION, key).send().await.map_err(|_| Trouble::Silent)?;
        match answer.status() {
            StatusCode::OK | StatusCode::CREATED => {}
            StatusCode::UNAUTHORIZED => return Err(Trouble::Refused),
            StatusCode::TOO_MANY_REQUESTS => return Err(self.wait(answer.headers())),
            status if status.is_client_error() => return Err(Trouble::Closed),
            _ => return Err(Trouble::Broken),
        }
        let text = answer.text().await.map_err(|_| Trouble::Silent)?;
        let token = token_in(&text).ok_or(Trouble::TokenChanged)?;
        self.token = as_header("Bearer", token).ok_or(Trouble::TokenChanged)?;
        self.token_ends = end_of_token(token);
        Ok(())
    }

    fn wait(&self, headers: &HeaderMap) -> Trouble {
        Trouble::Wait(seconds_to_wait(headers, self.garmin.now().timestamp()))
    }

    async fn ask(&mut self, kind: Kind, span: Span, page: usize) -> Result<Value, Trouble> {
        loop {
            tokio::time::sleep(self.garmin.pause).await;
            let request = self.http.get(format!("{}{}", self.garmin.address, question(kind, span, page)));
            let answer = request.header(AUTHORIZATION, self.token.clone()).send().await;
            let answer = answer.map_err(|_| Trouble::Silent)?;
            match answer.status() {
                StatusCode::NO_CONTENT => return Ok(Value::Null),
                StatusCode::OK => {
                    let body = whole_body(answer).await.ok_or(Trouble::Half(kind))?;
                    return serde_json::from_slice(&body).map_err(|_| Trouble::Half(kind));
                }
                StatusCode::UNAUTHORIZED if !self.is_renewed => {
                    self.is_renewed = true;
                    self.take_a_token().await?;
                }
                StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN | StatusCode::NOT_FOUND => {
                    return Err(Trouble::NotGiven(kind));
                }
                StatusCode::TOO_MANY_REQUESTS => return Err(self.wait(answer.headers())),
                status if status.is_client_error() => return Err(Trouble::NotUnderstood(kind)),
                _ => return Err(Trouble::Broken),
            }
        }
    }

    async fn read(&mut self, kind: Kind, span: Span, today: Date) -> Result<Reading, Trouble> {
        let mut reading = Reading::default();
        for page in 0..MOST_PAGES {
            let answer = self.ask(kind, span, page).await?;
            let count = reading.read(kind, &answer, span, today).map_err(|_| Trouble::Changed(kind))?;
            if kind != Kind::Activities || count < ACTIVITIES_ON_A_PAGE {
                break;
            }
        }
        Ok(reading)
    }
}

impl Garmin {
    pub fn new(state_folder: PathBuf, root: PathBuf, device: String, keys: Arc<Keys>) -> Self {
        Self {
            state_folder,
            root,
            device,
            keys,
            address: format!("https://{PLACE}"),
            pause: PAUSE,
            clock: Box::new(Zoned::now),
        }
    }

    pub fn at(self, address: &str, clock: impl Fn() -> Zoned + Send + Sync + 'static) -> Self {
        Self { address: address.to_owned(), pause: Duration::ZERO, clock: Box::new(clock), ..self }
    }

    fn now(&self) -> Zoned {
        (self.clock)()
    }

    pub fn state(&self) -> State {
        let text = fs::read_to_string(self.state_folder.join(STATE_FILE)).unwrap_or_default();
        serde_json::from_str(&text).unwrap_or_default()
    }

    fn lock(&self, name: &str) -> Result<File, Trouble> {
        let path = self.state_folder.join(name);
        let opened = fs::create_dir_all(&self.state_folder)
            .and_then(|()| OpenOptions::new().create(true).truncate(false).write(true).open(&path));
        opened.map_err(|error| Trouble::Disk(format!("{} cannot be written: {error}", path.display())))
    }

    fn write(&self, state: &State) -> Result<(), Trouble> {
        let path = self.state_folder.join(STATE_FILE);
        let fresh = self.state_folder.join(format!(".{STATE_FILE}.new"));
        let text = serde_json::to_string_pretty(state).unwrap_or_default();
        let written = fs::write(&fresh, text).and_then(|()| fs::rename(&fresh, &path));
        written.map_err(|error| Trouble::Disk(format!("{} cannot be written: {error}", path.display())))
    }

    fn change<T>(&self, change: impl FnOnce(&mut State) -> T) -> Result<T, Trouble> {
        let lock = self.lock(STATE_LOCK)?;
        lock.lock().map_err(|error| Trouble::Disk(format!("The Garmin file is locked: {error}")))?;
        let mut state = self.state();
        let told = change(&mut state);
        self.write(&state)?;
        Ok(told)
    }

    fn while_connected(&self, change: impl FnOnce(&mut State)) -> Result<bool, Trouble> {
        self.change(|state| {
            if state.is_connected {
                change(state);
            }
            state.is_connected
        })
    }

    pub fn connect(&self, key: Secret, days_it_works: i32) -> Result<(), String> {
        let now = self.now();
        let told = |trouble: Trouble| match trouble {
            Trouble::Refused | Trouble::Closed => {
                "Garmin does not accept this key. Copy the whole key and try again".to_owned()
            }
            Trouble::Silent => "Garmin did not answer. Look at the internet and try again".to_owned(),
            Trouble::Broken => "Garmin has a problem now. Try again later".to_owned(),
            other => other.told(None, &now),
        };
        let runtime =
            Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())?;
        let ends = runtime.block_on(async {
            let line = Line::open(self, key.clone()).await.map_err(told)?;
            Ok::<_, String>(line.token_ends)
        })?;
        self.keys.save(PLACE, key)?;
        let today = now.date();
        let saved = self.change(|state| {
            let old = std::mem::take(state);
            *state = State {
                is_connected: true,
                key_ends: Some(today.saturating_add(days_it_works.days())),
                history_from: old.history_from.or(Some(today.saturating_sub(DAYS_OF_HISTORY.days()))),
                reached: old.reached,
                key_number: old.key_number + 1,
                ..State::default()
            };
            state.note_end_of_token(ends, &now);
        });
        saved.map_err(|trouble| match self.keys.forget(PLACE) {
            Ok(_) => told(trouble),
            Err(problem) => format!("{}. {problem}", told(trouble)),
        })
    }

    pub fn disconnect(&self) -> Result<Forgotten, String> {
        let forgotten = self.keys.forget(PLACE)?;
        self.change(|state| *state = State { key_number: state.key_number + 1, ..State::default() })
            .map_err(|trouble| trouble.told(None, &self.now()))?;
        Ok(forgotten)
    }

    pub fn fetch(&self, mut saw: impl FnMut()) -> Outcome {
        let State { is_connected, key_number, .. } = self.state();
        if !is_connected {
            return Outcome::NotConnected;
        }
        let lock = match self.lock(FETCH_LOCK) {
            Ok(lock) => lock,
            Err(trouble) => {
                return self.end(Fetched { troubles: vec![trouble], ..Fetched::default() }, key_number);
            }
        };
        match lock.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Outcome::Busy,
            Err(TryLockError::Error(error)) => {
                let trouble = Trouble::Disk(format!("The Garmin file is locked: {error}"));
                return self.end(Fetched { troubles: vec![trouble], ..Fetched::default() }, key_number);
            }
        }
        let now = self.now().timestamp();
        if self.state().is_refused {
            return self.end(Fetched { troubles: vec![Trouble::Refused], ..Fetched::default() }, key_number);
        }
        if let Some(until) = self.state().waits_until(now) {
            return self
                .end(Fetched { troubles: vec![Trouble::Wait(until)], ..Fetched::default() }, key_number);
        }
        let mut fetched = Fetched::default();
        let runtime = match Builder::new_current_thread().enable_all().build() {
            Ok(runtime) => runtime,
            Err(error) => {
                fetched.troubles.push(Trouble::Disk(error.to_string()));
                return self.end(fetched, key_number);
            }
        };
        if let Err(trouble) = runtime.block_on(self.fetch_all(&mut fetched, &mut saw)) {
            fetched.troubles.push(trouble);
        }
        self.end(fetched, key_number)
    }

    async fn fetch_all(&self, fetched: &mut Fetched, saw: &mut impl FnMut()) -> Result<(), Trouble> {
        let key = self.keys.saved(PLACE).ok_or(Trouble::Locked)?;
        let mut line = Line::open(self, key).await?;
        self.while_connected(|state| state.note_end_of_token(line.token_ends, &self.now()))?;
        let mut store = Store::open(&self.root, &device_of_the_watch(&self.device))
            .map_err(|error| Trouble::Disk(error.to_string()))?;
        let mut left: Vec<Kind> = Kind::ALL.to_vec();
        let mut recent = BTreeSet::new();
        while !left.is_empty() {
            for kind in std::mem::take(&mut left) {
                let (state, today) = (self.state(), self.now().date());
                if !state.is_connected {
                    return Ok(());
                }
                let Some(span) = state.next_span(kind, today, recent.contains(&kind)) else { continue };
                recent.insert(kind);
                let reading = match line.read(kind, span, today).await {
                    Ok(reading) => reading,
                    Err(trouble) if trouble.stops_the_fetch() => return Err(trouble),
                    Err(trouble) => {
                        if !fetched.troubles.contains(&trouble) {
                            fetched.troubles.push(trouble);
                        }
                        continue;
                    }
                };
                left.push(kind);
                fetched.skipped += reading.skipped;
                let mut saved = Ok(0);
                let is_still_connected = self.while_connected(|state| {
                    saved = store
                        .refresh()
                        .and_then(|_| {
                            let changes = reading.changes(&store, &[kind], span);
                            let count = changes.len();
                            if count > 0 {
                                store.commit(Author::Me, changes)?;
                            }
                            Ok(count)
                        })
                        .map_err(|error| Trouble::Disk(error.not_saved()));
                    if saved.is_ok() {
                        state.reach(kind, span);
                    }
                })?;
                fetched.values += saved?;
                if !is_still_connected {
                    return Ok(());
                }
                saw();
            }
        }
        Ok(())
    }

    fn end(&self, fetched: Fetched, key_number: u64) -> Outcome {
        let now = self.now();
        let told = self.while_connected(|state| {
            if state.key_number != key_number {
                return;
            }
            let numbers_from = state.numbers_from();
            state.problem = fetched.troubles.first().map(|trouble| trouble.told(numbers_from, &now));
            state.is_refused = fetched.troubles.contains(&Trouble::Refused);
            state.wait_until = fetched.troubles.iter().find_map(|trouble| match trouble {
                Trouble::Wait(until) => Some(*until),
                _ => None,
            });
            if !fetched.troubles.iter().any(Trouble::stops_the_fetch) {
                state.fetched = Some(now.timestamp());
            }
        });
        match told {
            Ok(false) => Outcome::NotConnected,
            Ok(true) => Outcome::Done(fetched),
            Err(trouble) => Outcome::Done(Fetched { troubles: vec![trouble], ..fetched }),
        }
    }

    pub fn check(&self) -> Result<Vec<(&'static str, Vec<String>)>, String> {
        let now = self.now();
        let told = |trouble: Trouble| trouble.told(None, &now);
        if !self.state().is_connected {
            return Err("Garmin is not connected. Open Health in Life and press Enter on Garmin".to_owned());
        }
        let key = self.keys.saved(PLACE).ok_or(Trouble::Locked).map_err(told)?;
        let runtime =
            Builder::new_current_thread().enable_all().build().map_err(|error| error.to_string())?;
        let last = now.date();
        let span = Span { first: last.saturating_sub((DAYS_READ_AGAIN - 1).days()), last };
        runtime.block_on(async {
            let mut line = Line::open(self, key).await.map_err(told)?;
            let mut lines = Vec::new();
            for kind in Kind::ALL {
                let found = match line.ask(kind, span, 0).await {
                    Ok(answer) => {
                        let is_read = Reading::default().read(kind, &answer, span, last).is_ok();
                        let mut found = names_and_types(&answer);
                        found.push(
                            if is_read { "Life can read it" } else { "Life cannot read it" }.to_owned(),
                        );
                        found
                    }
                    Err(trouble) if trouble.stops_the_fetch() => return Err(told(trouble)),
                    Err(trouble) => vec![told(trouble)],
                };
                lines.push((kind.title(), found));
            }
            Ok(lines)
        })
    }
}

impl State {
    fn note_end_of_token(&mut self, ends: Option<Timestamp>, now: &Zoned) {
        let Some(ends) = ends.filter(|ends| ends.duration_since(now.timestamp()) < LEAST_LIFE_OF_A_TOKEN)
        else {
            return;
        };
        let ends = ends.to_zoned(now.time_zone().clone()).date();
        self.key_ends = Some(self.key_ends.map_or(ends, |known| known.min(ends)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 29);

    fn spans_of(state: &mut State) -> Vec<Span> {
        let mut spans = Vec::new();
        while let Some(span) = state.next_span(Kind::Sleep, TODAY, !spans.is_empty()) {
            state.reach(Kind::Sleep, span);
            spans.push(span);
        }
        spans
    }

    #[test]
    fn the_first_fetch_takes_every_day_of_a_year_once_and_the_newest_first() {
        let from = TODAY.saturating_sub(DAYS_OF_HISTORY.days());
        let mut state = State { history_from: Some(from), ..State::default() };
        let spans = spans_of(&mut state);
        assert_eq!((spans[0].last, spans.last().unwrap().first), (TODAY, from));
        for pair in spans.windows(2) {
            assert_eq!(pair[0].first, pair[1].last.tomorrow().unwrap());
        }
        assert!(spans.iter().all(|span| span.first.until(span.last).unwrap().get_days() < DAYS_IN_A_STEP));
        let again = spans_of(&mut state);
        assert_eq!(again, [Span { first: date(2026, 12, 16), last: TODAY }]);
    }

    #[test]
    fn after_two_months_away_no_day_is_missing() {
        let newest = date(2026, 10, 20);
        let mut state = State { history_from: Some(date(2026, 1, 1)), ..State::default() };
        state.reach(Kind::Sleep, Span { first: date(2026, 1, 1), last: newest });
        let spans = spans_of(&mut state);
        assert_eq!((spans[0].first, spans.last().unwrap().last), (date(2026, 10, 7), TODAY));
        for pair in spans.windows(2) {
            assert_eq!(pair[1].first, pair[0].last.tomorrow().unwrap());
        }
    }

    #[test]
    fn the_wait_is_read_as_seconds_or_as_a_date_and_has_an_end() {
        let now: Timestamp = "2026-12-29T07:40:00Z".parse().unwrap();
        for (told, minutes) in [
            (Some("1800"), 30),
            (Some("Tue, 29 Dec 2026 08:40:00 GMT"), 60),
            (Some("soon"), 60),
            (None, 60),
            (Some("99999999"), 24 * 60),
            (Some("-5"), 1),
        ] {
            let mut headers = HeaderMap::new();
            if let Some(told) = told {
                headers.insert(RETRY_AFTER, told.parse().unwrap());
            }
            let wait = seconds_to_wait(&headers, now).duration_since(now);
            assert_eq!(wait.as_mins(), minutes, "{told:?}");
        }
    }
}
