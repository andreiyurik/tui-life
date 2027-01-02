pub mod card;
pub mod pocket;
pub mod shelf;

use crate::before_and_after::BeforeAndAfter;
use jiff::civil::Date;
use jiff::fmt::temporal::Pieces;
use jiff::tz::{Offset, TimeZone};
use jiff::{SignedDuration, Timestamp, Zoned};
use serde::de::Error as _;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;
use std::hash::{BuildHasher, DefaultHasher, Hash, Hasher, RandomState};

pub const MOST_LETTERS: usize = 4_000;
pub const MOST_IN_ONE_TALK: usize = 20;
pub const MOST_LINES: usize = 200;
pub const MOST_NAMED: usize = 500;
const MOST_LETTERS_OF_A_PLACE: usize = 200;
pub const MOST_WAITING: usize = 50;
pub const KEPT_FOR: SignedDuration = SignedDuration::from_hours(7 * 24);
const LETTERS_OF_AN_ID: usize = 32;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Asked {
    pub id: String,
    pub words: String,
    #[serde(deserialize_with = "moment")]
    pub said_at: Zoned,
    #[serde(default)]
    pub goes: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub planned: Option<Date>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    pub id: String,
    pub card: String,
    pub is_yes: bool,
    #[serde(default)]
    pub saw_whole: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Agreed {
    pub id: String,
    pub goes: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Carried {
    pub asked: Vec<Asked>,
    pub decisions: Vec<Decision>,
    pub stop: Vec<String>,
    pub agreed: Vec<Agreed>,
    pub seen: BTreeMap<String, u64>,
    pub standing: Option<Standing>,
    pub waits: bool,
}

impl Carried {
    pub fn within_bounds(mut self) -> Self {
        let is_short = |goes: &str| goes.chars().count() <= MOST_LETTERS_OF_A_PLACE;
        self.asked.retain(|asked| is_an_id(&asked.id) && is_short(&asked.goes));
        self.asked.truncate(MOST_IN_ONE_TALK);
        self.decisions.retain(|decision| is_an_id(&decision.id));
        self.decisions.truncate(MOST_NAMED);
        self.stop.retain(|id| is_an_id(id));
        self.stop.truncate(MOST_IN_ONE_TALK);
        self.agreed.retain(|agreed| is_an_id(&agreed.id) && is_short(&agreed.goes));
        self.agreed.truncate(MOST_IN_ONE_TALK);
        self.seen = self.seen.into_iter().filter(|(id, _)| is_an_id(id)).take(MOST_NAMED).collect();
        self
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Standing {
    pub is_open: bool,
    pub who: Option<String>,
    pub goes: String,
    pub has_note: bool,
    pub used_today: u32,
    pub most_a_day: Option<u32>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Told {
    pub standing: Standing,
    pub answers: Vec<Answered>,
    pub unknown: Vec<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Stage {
    Waiting,
    Working,
    Done,
    Failed,
    Stopped,
    CutOff,
    Gone,
    #[default]
    #[serde(other)]
    Unknown,
}

impl Stage {
    pub fn is_over(self) -> bool {
        !matches!(self, Self::Waiting | Self::Working | Self::Unknown)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Hold {
    NobodyChosen,
    LimitOfTheDay,
    GoesElsewhere,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CardState {
    Open,
    Saved,
    Refused,
    Replaced,
    Failed,
    #[serde(other)]
    Unknown,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CardShown {
    pub fingerprint: String,
    pub shown: Vec<BeforeAndAfter>,
    pub state: CardState,
    #[serde(default)]
    pub problem: String,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Answered {
    pub id: String,
    pub revision: u64,
    pub stage: Stage,
    pub hold: Option<Hold>,
    pub goes: String,
    pub text: String,
    pub looked: u32,
    pub facts: Vec<String>,
    pub saved: Vec<BeforeAndAfter>,
    pub cards: Vec<CardShown>,
    pub problem: String,
}

impl Answered {
    pub fn is_over(&self) -> bool {
        self.stage.is_over() && !self.asks()
    }

    pub fn asks(&self) -> bool {
        self.cards.iter().any(|card| card.state == CardState::Open)
    }
}

fn moment<'de, D: Deserializer<'de>>(from: D) -> Result<Zoned, D::Error> {
    let text = String::deserialize(from)?;
    text.parse().or_else(|_| without_its_zone(&text)).map_err(D::Error::custom)
}

fn without_its_zone(text: &str) -> Result<Zoned, jiff::Error> {
    let time = text.split('[').next().unwrap_or_default();
    let at: Timestamp = time.parse()?;
    let offset = Pieces::parse(time)?.to_numeric_offset().unwrap_or(Offset::UTC);
    Ok(at.to_zoned(TimeZone::fixed(offset)))
}

pub fn is_too_long(words: &str) -> bool {
    words.chars().count() > MOST_LETTERS || words.lines().count() > MOST_LINES
}

pub fn new_id() -> String {
    let random = |salt: u8| RandomState::new().hash_one((salt, std::time::SystemTime::now()));
    format!("{:016x}{:016x}", random(1), random(2))
}

pub fn id_of_other_words(id: &str, words: &str) -> String {
    let half = |salt: u8| {
        let mut hasher = DefaultHasher::new();
        (salt, id, words).hash(&mut hasher);
        hasher.finish()
    };
    format!("{:016x}{:016x}", half(1), half(2))
}

pub fn is_an_id(text: &str) -> bool {
    text.len() == LETTERS_OF_AN_ID && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}
