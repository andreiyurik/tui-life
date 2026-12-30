use crate::capture::{CURRENCIES, Capture, CaptureKind, Known, KnownAccount, day_from_text, parse, trimmed};
use crate::event::Value;
use crate::fields;
use crate::health::{WEIGHT, believable_range};
use crate::lifetime::{BORN, birth_date};
use crate::money::plain;
use crate::schema::{is_currency, slug};
use crate::store::{Record, Store};
use crate::text::with_capital;
use crate::tracked::{ENDURANCE, OwnMeasure, shown};
use crate::vital::{HBA1C, LDL, PRESSURE, SLEEP, STRENGTH, WAIST};
use crate::{Change, Fields, Snapshot};
use jiff::ToSpan;
use jiff::civil::Date;
use rust_decimal::Decimal;
use std::collections::BTreeMap;

const DAYS_FOR_A_GOAL: i64 = 90;
const TIMES_A_WEEK: &str = "7";
const SHARE_DONE: &str = "%";
const ALL_DONE: f64 = 100.0;

const CURRENCY_OF_COUNTRY: &[(&str, &str)] = &[
    ("US", "USD"),
    ("GB", "GBP"),
    ("UA", "UAH"),
    ("PL", "PLN"),
    ("CH", "CHF"),
    ("CZ", "CZK"),
    ("SE", "SEK"),
    ("NO", "NOK"),
    ("DK", "DKK"),
    ("RO", "RON"),
    ("HU", "HUF"),
    ("TR", "TRY"),
    ("GE", "GEL"),
    ("KZ", "KZT"),
    ("RU", "RUB"),
    ("CA", "CAD"),
    ("AU", "AUD"),
    ("NZ", "NZD"),
    ("JP", "JPY"),
    ("CN", "CNY"),
    ("KR", "KRW"),
    ("IN", "INR"),
    ("BR", "BRL"),
    ("MX", "MXN"),
    ("IL", "ILS"),
    ("AE", "AED"),
    ("SG", "SGD"),
    ("HK", "HKD"),
    ("TH", "THB"),
];
const EURO_COUNTRIES: &[&str] = &[
    "AT", "BE", "BG", "CY", "DE", "EE", "ES", "FI", "FR", "GR", "HR", "IE", "IT", "LT", "LU", "LV", "ME",
    "MT", "NL", "PT", "SI", "SK",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Topic {
    Goal,
    Habit,
    Follow,
    Health,
    BirthDate,
    Currency,
    Accounts,
    Bills,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Ask {
    BigGoal,
    Goal,
    Unit,
    Start,
    Target,
    Due,
    Habit,
    PerWeek,
    Cue,
    Weight,
    WantedWeight,
    Height,
    Waist,
    Neck,
    Hips,
    Sex,
    OwnMeasure,
    BirthDate,
    Currency,
}

#[derive(Clone, Copy, Debug)]
pub struct Blank {
    pub ask: Ask,
    pub label: &'static str,
    pub help: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub enum Shape {
    Blanks(&'static [Blank]),
    Lines { example: &'static str },
    Ticks,
}

#[derive(Clone, Copy, Debug)]
pub struct Tick {
    pub name: &'static str,
    pub about: &'static str,
    things: &'static [&'static str],
    is_usual: bool,
}

const fn tick(
    name: &'static str,
    about: &'static str,
    things: &'static [&'static str],
    is_usual: bool,
) -> Tick {
    Tick { name, about, things, is_usual }
}

const WAIST_TICK: usize = 0;
const WEIGHT_TICK: usize = 5;
const TAPE_FAT_TICK: usize = 8;

pub const TICKS: &[Tick] = &[
    tick("Waist and height", "Tells more about the risk than weight alone", &[WAIST], true),
    tick("Endurance", "People with better endurance live longer", &[ENDURANCE], true),
    tick("Strength", "Two days a week add to brisk minutes", &[STRENGTH], true),
    tick("Sleep", "The same hours matter, not only how long", &[SLEEP], true),
    tick("Blood pressure", "High pressure mostly has no signs", &[PRESSURE], true),
    tick("Weight", "One day says little. Look at the weeks", &[WEIGHT], true),
    tick("Blood tests", "Your doctor says when to test", &[LDL, HBA1C], false),
    tick("Body shape", "Chest, arm, hips, thigh. For looks", &["chest", "arm", "hips", "thigh"], false),
    tick("Fat from the tape", "Needs neck, waist, height. About, not exact", &["neck"], false),
];

#[derive(Clone, Copy, Debug)]
pub struct Question {
    pub topic: Topic,
    pub name: &'static str,
    pub title: &'static str,
    pub about: &'static str,
    pub shape: Shape,
}

const fn blank(ask: Ask, label: &'static str, help: &'static str) -> Blank {
    Blank { ask, label, help }
}

pub const QUESTIONS: &[Question] = &[
    Question {
        topic: Topic::Goal,
        name: "Goal",
        title: "What do you most want to reach?",
        about: "A big goal takes years, and its mountain asks the rest at the end. A small one takes months.",
        shape: Shape::Blanks(&[
            blank(
                Ask::BigGoal,
                "Big goal",
                "Like Buy a house, Ride across all Japan. Tab goes on to a small one",
            ),
            blank(Ask::Goal, "Small goal", "For the next months: Learn Spanish, Run 10 km, Launch the shop"),
            blank(Ask::Unit, "Count it in", "words, km, clients. Leave it empty to count percent done"),
            blank(Ask::Start, "Where you are now", "A number, such as 0"),
            blank(Ask::Target, "Where you want to be", "A number, such as 500"),
            blank(Ask::Due, "By when", "A day: 2027-06-01, 06-01 or fri"),
        ]),
    },
    Question {
        topic: Topic::Habit,
        name: "Habit",
        title: "What will you do regularly to get there?",
        about: "A small step tied to something that already happens is the easiest to keep.",
        shape: Shape::Blanks(&[
            blank(Ask::Habit, "Habit", "For example: Learn 20 words"),
            blank(Ask::PerWeek, "Times a week", "A number from 1 to 7"),
            blank(Ask::Cue, "After or when", "Something that already happens, like: after breakfast"),
        ]),
    },
    Question {
        topic: Topic::Follow,
        name: "Health",
        title: "What do you want to follow?",
        about: "This list is chosen by evidence. Enter takes it. A Garmin watch is connected later, on the page Health.",
        shape: Shape::Ticks,
    },
    Question {
        topic: Topic::Health,
        name: "Body",
        title: "Where is your body now?",
        about: "Fill in only what you know. Life reminds you to measure again.",
        shape: Shape::Blanks(&[
            blank(Ask::Weight, "Weight, kg", "For example 82.4"),
            blank(Ask::WantedWeight, "Weight you want, kg", "For example 78"),
            blank(Ask::Height, "Height, cm", "For example 180"),
            blank(Ask::Waist, "Waist, cm", "Halfway between the lowest rib and the hip bone"),
            blank(Ask::Neck, "Neck, cm", "Just below the larynx"),
            blank(Ask::Hips, "Hips, cm", "At the widest place. Only women's body fat needs it"),
            blank(Ask::Sex, "Sex", "male or female, for body fat from the tape. Or leave it empty"),
            blank(
                Ask::OwnMeasure,
                "Your own",
                "Anything you want to follow, like grip 48 kg. Or leave it empty",
            ),
        ]),
    },
    Question {
        topic: Topic::BirthDate,
        name: "Birth date",
        title: "When were you born?",
        about: "Shows your weeks in Review.",
        shape: Shape::Blanks(&[blank(
            Ask::BirthDate,
            "Birth date",
            "With the year, like 1990-05-31 or 31.05.1990",
        )]),
    },
    Question {
        topic: Topic::Currency,
        name: "Currency",
        title: "Which currency do you count in?",
        about: "Totals and budgets are shown in it. Every account can still have its own currency.",
        shape: Shape::Blanks(&[blank(Ask::Currency, "Currency", "A code such as USD, EUR, UAH or PLN")]),
    },
    Question {
        topic: Topic::Accounts,
        name: "Accounts",
        title: "Where is your money now?",
        about: "One line for each account, cash or debt: a name and how much is there.",
        shape: Shape::Lines { example: "mono 12000 uah" },
    },
    Question {
        topic: Topic::Bills,
        name: "Bills",
        title: "What do you pay regularly?",
        about: "Rent, internet, subscriptions. Life shows them in the calendar and reminds you before the day.",
        shape: Shape::Lines { example: "Rent 800 usd monthly @01-05" },
    },
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub ask: Option<Ask>,
    pub text: String,
}

impl Problem {
    fn at(ask: Ask, text: &str) -> Self {
        Self { ask: Some(ask), text: text.to_owned() }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Line {
    typed: String,
    capture: Capture,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answers {
    today: Date,
    known: Known,
    kept_big_goal: String,
    blanks: BTreeMap<Ask, String>,
    lines: BTreeMap<Topic, Vec<Line>>,
    ticks: Vec<bool>,
    ticked_before: Vec<bool>,
}

pub fn currency_of_locale(locale: &str) -> Option<&'static str> {
    let country = locale.split_once('_')?.1.get(..2)?;
    if EURO_COUNTRIES.contains(&country) {
        return Some("EUR");
    }
    CURRENCY_OF_COUNTRY.iter().find(|(known, _)| *known == country).map(|(_, currency)| *currency)
}

impl Answers {
    pub fn new(store: &Store, snapshot: &Snapshot, today: Date, usual_currency: Option<&str>) -> Self {
        let mut blanks = BTreeMap::from([
            (Ask::PerWeek, TIMES_A_WEEK.to_owned()),
            (Ask::Due, today.saturating_add(DAYS_FOR_A_GOAL.days()).to_string()),
        ]);
        let text = |kind: &str, reference: &str| {
            let record = store.record(kind, reference)?;
            record.fields.get("value")?.as_str().map(str::to_owned)
        };
        let number = |record: Option<&Record>| {
            record.and_then(|record| record.fields.get("value")?.as_f64()).map(trimmed)
        };
        let has_money = !snapshot.money.accounts.is_empty();
        let currency = text("setting", "currency")
            .or_else(|| has_money.then(|| snapshot.known.currency.clone()))
            .or_else(|| usual_currency.map(str::to_owned));
        let known_ones = [
            (Ask::Currency, currency),
            (Ask::Sex, text("setting", "sex")),
            (Ask::BirthDate, text("setting", BORN)),
            (Ask::WantedWeight, number(store.record("target", "weight"))),
            (Ask::Height, latest(snapshot, "height")),
        ];
        blanks.extend(known_ones.into_iter().filter_map(|(ask, value)| Some((ask, value?))));
        let tracked = &snapshot.health.wellbeing.tracked;
        let is_followed = |tick: &Tick| match tick.is_usual {
            true => tick.things.iter().any(|thing| !tracked.is_hidden(thing)),
            false => tick.things.iter().any(|thing| {
                snapshot.health.has_values(thing) && !tracked.is_hidden(thing) || tracked.is_chosen(thing)
            }),
        };
        let ticks: Vec<bool> = TICKS.iter().map(is_followed).collect();
        Self {
            today,
            known: snapshot.known.clone(),
            kept_big_goal: String::new(),
            blanks,
            lines: BTreeMap::new(),
            ticked_before: ticks.clone(),
            ticks,
        }
    }

    pub fn keeping_the_big_goal(mut self, name: &str) -> Self {
        self.fill(Ask::BigGoal, name);
        self.blank(Ask::BigGoal).to_owned().clone_into(&mut self.kept_big_goal);
        self
    }

    pub fn new_big_goal(&self) -> Option<&str> {
        Some(self.blank(Ask::BigGoal)).filter(|name| !name.is_empty() && *name != self.kept_big_goal)
    }

    pub fn has_no_small_goal(&self) -> bool {
        self.goal().is_ok_and(|changes| changes.is_empty())
    }

    pub fn blank(&self, ask: Ask) -> &str {
        self.blanks.get(&ask).map_or("", String::as_str)
    }

    pub fn fill(&mut self, ask: Ask, text: &str) {
        self.blanks.insert(ask, text.split_whitespace().collect::<Vec<_>>().join(" "));
    }

    pub fn is_ticked(&self, at: usize) -> bool {
        self.ticks.get(at).copied().unwrap_or_default()
    }

    pub fn turn_tick(&mut self, at: usize) {
        if let Some(tick) = self.ticks.get_mut(at) {
            *tick = !*tick;
        }
    }

    pub fn is_asked(&self, ask: Ask) -> bool {
        match ask {
            Ask::Weight | Ask::WantedWeight => self.is_ticked(WEIGHT_TICK),
            Ask::Waist => self.is_ticked(WAIST_TICK) || self.is_ticked(TAPE_FAT_TICK),
            Ask::Neck | Ask::Hips => self.is_ticked(TAPE_FAT_TICK),
            _ => true,
        }
    }

    fn followed(&self) -> Vec<Change> {
        let changed = TICKS.iter().enumerate().filter(|(at, _)| self.ticks[*at] != self.ticked_before[*at]);
        changed
            .flat_map(|(at, tick)| tick.things.iter().map(move |thing| shown(thing, self.ticks[at])))
            .collect()
    }

    pub fn told_lines(&self, topic: Topic) -> Vec<String> {
        self.lines_about(topic).map(|line| Self::told(topic, line)).collect()
    }

    pub fn preview(&self, topic: Topic, text: &str) -> Option<String> {
        self.read_line(topic, text).map(|line| Self::told(topic, &line))
    }

    fn told(topic: Topic, line: &Line) -> String {
        let Capture { summary, when, .. } = &line.capture;
        let day = when.filter(|_| topic == Topic::Bills);
        let day = day.map_or_else(String::new, |day| day.strftime(" %-d %B %Y").to_string());
        with_capital(&format!("{}{day}", summary.strip_prefix("new ").unwrap_or(summary)))
    }

    pub fn add_line(&mut self, topic: Topic, text: &str) -> bool {
        let Some(line) = self.read_line(topic, text) else { return false };
        self.lines.entry(topic).or_default().push(line);
        true
    }

    pub fn take_line(&mut self, topic: Topic, index: usize) -> Option<String> {
        let lines = self.lines.get_mut(&topic)?;
        (index < lines.len()).then(|| lines.remove(index).typed)
    }

    pub fn missing_rate(&self) -> Option<(String, String)> {
        let main = self.currency();
        let captures = || self.lines_about(Topic::Accounts).map(|line| &line.capture);
        let rated = |currency: &str| {
            let mut rates = captures().filter(|capture| capture.kind == CaptureKind::Rate);
            rates.any(|rate| field(rate, "currency") == Some(currency) || field(rate, "to") == Some(currency))
        };
        let foreign = captures()
            .filter(|capture| capture.kind == CaptureKind::Balance)
            .filter_map(|capture| field(capture, "currency"))
            .find(|currency| *currency != main && !rated(currency))?
            .to_owned();
        Some((foreign, main))
    }

    pub fn is_answered(&self, topic: Topic) -> bool {
        match topic {
            Topic::Accounts | Topic::Bills => self.lines_about(topic).next().is_some(),
            Topic::Goal if self.new_big_goal().is_some() => true,
            topic => self.changes_about(topic).is_ok_and(|changes| !changes.is_empty()),
        }
    }

    pub fn is_untouched(&self, topic: Topic) -> bool {
        self.check(topic).is_ok() && !self.is_answered(topic)
    }

    pub fn summary(&self, topic: Topic) -> Option<String> {
        if !self.is_answered(topic) {
            return None;
        }
        let ask = |ask: Ask| Some(self.blank(ask)).filter(|text| !text.is_empty());
        let named = |found: Ask, name: &str| ask(found).map(|value| format!("{name} {value}"));
        let parts: Vec<Option<String>> = match topic {
            Topic::Goal => {
                let big = self.new_big_goal().map(|name| format!("big goal {name}"));
                if self.has_no_small_goal() {
                    return big.map(|big| with_capital(&big));
                }
                let target = match (ask(Ask::Target), ask(Ask::Unit)) {
                    (Some(target), unit) => {
                        let start = ask(Ask::Start).unwrap_or("0");
                        format!("{start} → {target} {}", unit.unwrap_or_default()).trim_end().to_owned()
                    }
                    _ => "counted in percent".to_owned(),
                };
                let due = day_from_text(self.blank(Ask::Due), self.today);
                let due = due.map(|due| due.strftime("by %-d %B %Y").to_string());
                vec![big, ask(Ask::Goal).map(str::to_owned), Some(target), due]
            }
            Topic::Habit => {
                let often = match self.blank(Ask::PerWeek) {
                    TIMES_A_WEEK => "every day".to_owned(),
                    "1" => "once a week".to_owned(),
                    times => format!("{times} times a week"),
                };
                vec![ask(Ask::Habit).map(str::to_owned), Some(often), ask(Ask::Cue).map(str::to_owned)]
            }
            Topic::Health => vec![
                named(Ask::Weight, "weight"),
                named(Ask::WantedWeight, "wanted weight"),
                named(Ask::Height, "height"),
                named(Ask::Waist, "waist"),
                named(Ask::Neck, "neck"),
                named(Ask::Hips, "hips"),
                ask(Ask::Sex).map(str::to_owned),
                ask(Ask::OwnMeasure).map(str::to_owned),
            ],
            Topic::Follow => {
                let on = TICKS.iter().enumerate().filter(|(at, _)| self.is_ticked(*at));
                on.map(|(_, tick)| Some(tick.name.to_lowercase())).collect()
            }
            Topic::BirthDate => {
                let born = birth_date(self.blank(Ask::BirthDate), self.today);
                vec![born.map(|born| born.strftime("%-d %B %Y").to_string())]
            }
            Topic::Currency => vec![Some(self.currency())],
            Topic::Accounts | Topic::Bills => {
                self.lines_about(topic).map(|line| Some(Self::told(topic, line))).collect()
            }
        };
        Some(parts.into_iter().flatten().collect::<Vec<_>>().join(", ")).filter(|text| !text.is_empty())
    }

    pub fn check(&self, topic: Topic) -> Result<(), Problem> {
        self.changes_about(topic).map(|_| ())
    }

    pub fn changes(&self, store: &Store) -> Vec<Change> {
        let all = QUESTIONS.iter().filter_map(|question| self.changes_about(question.topic).ok()).flatten();
        all.filter(|change| is_new(change, store)).collect()
    }

    fn lines_about(&self, topic: Topic) -> impl Iterator<Item = &Line> {
        self.lines.get(&topic).into_iter().flatten()
    }

    fn currency(&self) -> String {
        let typed = self.blank(Ask::Currency).to_uppercase();
        if is_currency(&typed) { typed } else { self.known.currency.clone() }
    }

    fn known_now(&self) -> Known {
        let mut known = self.known.clone();
        known.currency = self.currency();
        let opened = self.lines_about(Topic::Accounts).filter_map(|line| account_in(&line.capture));
        known.accounts.extend(opened);
        known
    }

    fn read_line(&self, topic: Topic, text: &str) -> Option<Line> {
        let typed = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let first = typed.split(' ').next().unwrap_or_default().to_lowercase();
        let (word, wanted) = match topic {
            Topic::Accounts if first == "rate" => ("", CaptureKind::Rate),
            Topic::Accounts => ("balance ", CaptureKind::Balance),
            _ => ("bill ", CaptureKind::Bill),
        };
        let line = if first == word.trim() { typed.clone() } else { format!("{word}{typed}") };
        let capture = parse(&line, self.today, &self.known_now())?;
        (capture.kind == wanted).then_some(Line { typed, capture })
    }

    fn changes_about(&self, topic: Topic) -> Result<Vec<Change>, Problem> {
        match topic {
            Topic::Goal => self.goal(),
            Topic::Habit => self.habit(),
            Topic::Follow => Ok(self.followed()),
            Topic::Health => self.health(),
            Topic::BirthDate => self.birth_date(),
            Topic::Currency => self.main_currency(),
            Topic::Accounts | Topic::Bills => {
                Ok(self.lines_about(topic).flat_map(|line| line.capture.changes.clone()).collect())
            }
        }
    }

    fn goal(&self) -> Result<Vec<Change>, Problem> {
        if let Some(name) = self.new_big_goal() {
            named(Ask::BigGoal, name)?;
        }
        let title = self.blank(Ask::Goal);
        if title.is_empty() {
            let is_begun =
                [Ask::Unit, Ask::Start, Ask::Target].iter().any(|ask| !self.blank(*ask).is_empty());
            return if is_begun {
                Err(Problem::at(Ask::Goal, "Give the goal a name"))
            } else {
                Ok(Vec::new())
            };
        }
        let start = self.number(Ask::Start, (f64::MIN, f64::MAX))?.unwrap_or(0.0);
        let (unit, target) = match self.number(Ask::Target, (f64::MIN, f64::MAX))? {
            Some(target) => (self.blank(Ask::Unit), target),
            None if self.blank(Ask::Unit).is_empty() => (SHARE_DONE, ALL_DONE),
            None => return Err(Problem::at(Ask::Target, "Write the number you want to reach")),
        };
        if start == target {
            return Err(Problem::at(Ask::Target, "This must differ from where you are now"));
        }
        let due = day_from_text(self.blank(Ask::Due), self.today)
            .ok_or_else(|| Problem::at(Ask::Due, "Write a day like 2027-06-01 or 06-01"))?;
        if due <= self.today {
            return Err(Problem::at(Ask::Due, "Choose a day after today"));
        }
        let name = named(Ask::Goal, title)?;
        let mut fields = fields! {
            "title": title, "measure": name, "start": start, "target": target, "begin": self.today,
            "due": due, "state": "active",
        };
        if !unit.is_empty() {
            fields.extend(fields! { "unit": unit });
        }
        Ok(vec![Change::set("goal", name, fields)])
    }

    fn habit(&self) -> Result<Vec<Change>, Problem> {
        let title = self.blank(Ask::Habit);
        if title.is_empty() {
            let is_begun = !self.blank(Ask::Cue).is_empty();
            return if is_begun {
                Err(Problem::at(Ask::Habit, "Give the habit a name"))
            } else {
                Ok(Vec::new())
            };
        }
        let per_week = self
            .number(Ask::PerWeek, (1.0, 7.0))?
            .ok_or_else(|| Problem::at(Ask::PerWeek, "Write a number from 1 to 7"))?;
        let mut fields =
            fields! { "title": title, "per_week": per_week, "since": self.today, "state": "active" };
        if !self.blank(Ask::Cue).is_empty() {
            fields.extend(fields! { "cue": self.blank(Ask::Cue) });
        }
        if self.goal().is_ok_and(|goal| !goal.is_empty()) {
            fields.extend(fields! { "goal": slug(self.blank(Ask::Goal)) });
        }
        Ok(vec![Change::set("habit", named(Ask::Habit, title)?, fields)])
    }

    fn health(&self) -> Result<Vec<Change>, Problem> {
        const MEASURED: &[(Ask, &str, &str)] = &[
            (Ask::Weight, WEIGHT, "kg"),
            (Ask::Height, "height", "cm"),
            (Ask::Waist, "waist", "cm"),
            (Ask::Neck, "neck", "cm"),
            (Ask::Hips, "hips", "cm"),
        ];
        let believable = |name, unit| believable_range(name, unit).unwrap_or((0.0, f64::MAX));
        let mut changes = Vec::new();
        for (ask, name, unit) in MEASURED {
            if self.is_asked(*ask)
                && let Some(value) = self.number(*ask, believable(name, unit))?
            {
                let is_known =
                    self.known.measures.get(*name).is_some_and(|known| known.latest == Some(value));
                if *ask != Ask::Height || !is_known {
                    let fields = fields! { "name": name, "day": self.today, "value": value, "unit": unit };
                    changes.push(Change::create("measure", fields));
                }
            }
        }
        if let Some(value) = self.number(Ask::WantedWeight, believable(WEIGHT, "kg"))? {
            changes
                .push(Change::create("target", fields! { "name": "weight", "value": value, "unit": "kg" }));
        }
        match (self.blank(Ask::Sex), sex_named(self.blank(Ask::Sex))) {
            ("", _) => {}
            (_, Some(sex)) => changes.push(setting("sex", sex)),
            _ => return Err(Problem::at(Ask::Sex, "Write male or female, or leave it empty")),
        }
        if !self.blank(Ask::OwnMeasure).is_empty() {
            let typed = OwnMeasure::read(self.blank(Ask::OwnMeasure)).ok_or_else(|| {
                Problem::at(Ask::OwnMeasure, "Write a short name, a number and a unit: grip 48 kg")
            })?;
            if typed.is_known_already() {
                return Err(Problem::at(
                    Ask::OwnMeasure,
                    "Life already knows this one. It is in the list before",
                ));
            }
            changes.extend(typed.changes(self.today));
        }
        Ok(changes)
    }

    fn birth_date(&self) -> Result<Vec<Change>, Problem> {
        let typed = self.blank(Ask::BirthDate);
        if typed.is_empty() {
            return Ok(Vec::new());
        }
        let born = birth_date(typed, self.today).ok_or_else(|| {
            Problem::at(Ask::BirthDate, "Write a past day with its year, like 1990-05-31 or 31.05.1990")
        })?;
        Ok(vec![setting(BORN, &born.to_string())])
    }

    fn main_currency(&self) -> Result<Vec<Change>, Problem> {
        let currency = self.blank(Ask::Currency).to_uppercase();
        match currency.as_str() {
            "" => Ok(Vec::new()),
            code if CURRENCIES.contains(&code) => Ok(vec![setting("currency", code)]),
            _ => Err(Problem::at(Ask::Currency, "Write a currency code such as USD, EUR or UAH")),
        }
    }

    fn number(&self, ask: Ask, (least, most): (f64, f64)) -> Result<Option<f64>, Problem> {
        let typed = self.blank(ask);
        if typed.is_empty() {
            return Ok(None);
        }
        let digits = typed.replace(',', ".").replace(' ', "");
        let number = digits.parse::<f64>().ok().filter(|number| number.is_finite());
        match number {
            None => Err(Problem::at(ask, "Write only a number here")),
            Some(number) if (least..=most).contains(&number) => Ok(Some(number)),
            Some(_) => {
                let range = format!("This should be between {} and {}", trimmed(least), trimmed(most));
                Err(Problem::at(ask, &range))
            }
        }
    }
}

fn latest(snapshot: &Snapshot, measure: &str) -> Option<String> {
    snapshot.known.measures.get(measure)?.latest.map(trimmed)
}

pub fn sex_named(typed: &str) -> Option<&'static str> {
    match typed.to_lowercase().as_str() {
        "male" | "m" | "man" => Some("male"),
        "female" | "f" | "woman" => Some("female"),
        _ => None,
    }
}

fn setting(name: &str, value: &str) -> Change {
    Change::create("setting", fields! { "name": name, "value": value })
}

fn named(ask: Ask, title: &str) -> Result<String, Problem> {
    let name = slug(title);
    if name.is_empty() { Err(Problem::at(ask, "Use letters or numbers in the name")) } else { Ok(name) }
}

fn field<'a>(capture: &'a Capture, name: &str) -> Option<&'a str> {
    capture.changes.iter().find_map(|change| match change {
        Change::Set { fields, .. } => fields.get(name)?.as_str(),
        Change::Drop { .. } => None,
    })
}

fn account_in(capture: &Capture) -> Option<KnownAccount> {
    let text = |name: &str| field(capture, name).map(str::to_owned);
    let account_type = field(capture, "type")?;
    Some(KnownAccount {
        name: text("name")?,
        title: text("title")?,
        currency: text("currency")?,
        is_for_spending: matches!(account_type, "bank" | "cash" | "card"),
        is_savings: account_type == "savings",
        balance: plain(text("amount")?.parse::<Decimal>().ok()?),
    })
}

fn is_new(change: &Change, store: &Store) -> bool {
    let Change::Set { kind, fields, .. } = change else { return true };
    let known = change.reference().and_then(|reference| store.record(kind, &reference));
    let differs =
        |known: &Fields| fields.iter().any(|(name, value)| known.get(name).unwrap_or(&Value::Null) != value);
    known.is_none_or(|known| differs(&known.fields))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Author;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    struct Home {
        _folder: tempfile::TempDir,
        store: Store,
    }

    impl Home {
        fn empty() -> Self {
            let folder = tempfile::tempdir().unwrap();
            let store = Store::open(folder.path(), "desktop").unwrap();
            Self { _folder: folder, store }
        }

        fn shown(&self) -> Snapshot {
            Snapshot::of(&self.store, TODAY, TODAY)
        }

        fn answers(&self) -> Answers {
            Answers::new(&self.store, &self.shown(), TODAY, Some("USD"))
        }

        fn save(&mut self, answers: &Answers) -> usize {
            let changes = answers.changes(&self.store);
            let count = changes.len();
            self.store.commit(Author::Me, changes).unwrap();
            count
        }
    }

    fn filled(home: &Home, blanks: &[(Ask, &str)]) -> Answers {
        let mut answers = home.answers();
        for (ask, text) in blanks {
            answers.fill(*ask, text);
        }
        answers
    }

    #[test]
    fn skipping_every_question_saves_only_the_currency_that_was_shown() {
        let mut home = Home::empty();
        let answers = home.answers();
        assert_eq!(answers.blank(Ask::Currency), "USD");
        assert_eq!(home.save(&answers), 1);
        assert_eq!(home.shown().money.currency, "USD");
    }

    #[test]
    fn a_goal_and_its_habit_are_saved_together_and_linked() {
        let mut home = Home::empty();
        let answers = filled(
            &home,
            &[
                (Ask::Goal, "Learn  Spanish"),
                (Ask::Unit, "words"),
                (Ask::Target, "500"),
                (Ask::Habit, "Learn 20 words"),
                (Ask::PerWeek, "5"),
                (Ask::Cue, "after breakfast"),
            ],
        );
        home.save(&answers);
        let shown = home.shown();
        let goal = &shown.today.goals[0];
        assert_eq!((goal.title.as_str(), goal.target, goal.unit.as_str()), ("Learn Spanish", 500.0, "words"));
        let habit = home.store.record("habit", "learn-20-words").unwrap();
        assert_eq!(
            (&habit.fields["goal"], &habit.fields["per_week"]),
            (&goal.reference.clone().into(), &5.0.into())
        );
    }

    #[test]
    fn a_goal_without_numbers_is_counted_in_percent() {
        let mut home = Home::empty();
        let answers = filled(&home, &[(Ask::Goal, "Launch the shop")]);
        home.save(&answers);
        let goal = &home.shown().today.goals[0];
        assert_eq!((goal.target, goal.unit.as_str()), (100.0, "%"));
    }

    #[test]
    fn problems_name_the_blank_to_correct() {
        let home = Home::empty();
        for (topic, blanks, wrong) in [
            (Topic::Goal, vec![(Ask::Target, "5")], Ask::Goal),
            (Topic::Goal, vec![(Ask::Goal, "Run"), (Ask::Unit, "km")], Ask::Target),
            (Topic::Goal, vec![(Ask::Goal, "Run"), (Ask::Target, "ten")], Ask::Target),
            (Topic::Goal, vec![(Ask::Goal, "Run"), (Ask::Target, "0")], Ask::Target),
            (Topic::Goal, vec![(Ask::Goal, "Run"), (Ask::Due, "2026-01-01")], Ask::Due),
            (Topic::Goal, vec![(Ask::Goal, "!!!")], Ask::Goal),
            (Topic::Habit, vec![(Ask::Cue, "after work")], Ask::Habit),
            (Topic::Habit, vec![(Ask::Habit, "Read"), (Ask::PerWeek, "9")], Ask::PerWeek),
            (Topic::Health, vec![(Ask::Height, "1.8")], Ask::Height),
            (Topic::Health, vec![(Ask::Sex, "x")], Ask::Sex),
            (Topic::BirthDate, vec![(Ask::BirthDate, "1990")], Ask::BirthDate),
            (Topic::BirthDate, vec![(Ask::BirthDate, "2030-01-01")], Ask::BirthDate),
            (Topic::Currency, vec![(Ask::Currency, "dollars")], Ask::Currency),
        ] {
            let answers = filled(&home, &blanks);
            assert_eq!(answers.check(topic).unwrap_err().ask, Some(wrong), "{blanks:?}");
        }
    }

    #[test]
    fn measurements_give_a_target_and_an_estimate_of_body_fat() {
        let mut home = Home::empty();
        let mut answers = filled(
            &home,
            &[
                (Ask::Weight, "82,4"),
                (Ask::WantedWeight, "78"),
                (Ask::Height, "180"),
                (Ask::Waist, "88"),
                (Ask::Neck, "38"),
                (Ask::Sex, "M"),
            ],
        );
        assert!(!answers.is_asked(Ask::Neck));
        answers.turn_tick(TAPE_FAT_TICK);
        home.save(&answers);
        let health = home.shown().health;
        let weight = health.weight.unwrap();
        assert_eq!((weight.value, weight.target), (82.4, Some(78.0)));
        assert!(health.body_fat.is_some() && health.body_fat_is_calculated);
    }

    #[test]
    fn only_the_ticks_that_were_changed_are_saved() {
        let mut home = Home::empty();
        let mut answers = filled(&home, &[]);
        assert!(answers.followed().is_empty());
        answers.turn_tick(WEIGHT_TICK);
        answers.turn_tick(6);
        assert!(!answers.is_asked(Ask::Weight) && !answers.is_asked(Ask::WantedWeight));
        home.save(&answers);
        let health = home.shown().health;
        assert!(!health.is_shown("weight") && health.is_shown("ldl") && health.is_shown("hba1c"));
        let again = filled(&home, &[]);
        assert!(!again.is_ticked(WEIGHT_TICK) && again.is_ticked(6) && again.followed().is_empty());
    }

    #[test]
    fn accounts_and_bills_are_typed_as_short_lines() {
        let mut home = Home::empty();
        let mut answers = filled(&home, &[(Ask::Currency, "eur")]);
        assert!(answers.add_line(Topic::Accounts, "mono 12000 uah"));
        assert!(answers.add_line(Topic::Accounts, "cash 300"));
        assert!(!answers.add_line(Topic::Accounts, "nothing here"));
        assert!(answers.add_line(Topic::Bills, "Rent 800 monthly @01-05 @cash"));
        assert!(!answers.add_line(Topic::Bills, "Rent 800"));
        assert_eq!(
            answers.told_lines(Topic::Accounts),
            ["Bank account Mono, 12 000 UAH", "Cash account Cash, 300 EUR"]
        );
        assert_eq!(answers.told_lines(Topic::Bills), ["Rent, 800 EUR every month, next 5 January 2027"]);
        home.save(&answers);
        let money = home.shown().money;
        let accounts: Vec<(&str, &str)> =
            money.accounts.iter().map(|account| (account.name.as_str(), account.currency.as_str())).collect();
        assert_eq!(accounts, [("mono", "UAH"), ("cash", "EUR")]);
        assert_eq!(
            (money.bills[0].currency.as_str(), money.bills[0].account.as_deref()),
            ("EUR", Some("cash"))
        );
    }

    #[test]
    fn every_answer_is_told_back_in_a_few_words() {
        let home = Home::empty();
        let mut answers = filled(
            &home,
            &[
                (Ask::Goal, "Learn Spanish"),
                (Ask::Target, "500"),
                (Ask::Unit, "words"),
                (Ask::Due, "2027-06-01"),
                (Ask::Habit, "Read"),
                (Ask::PerWeek, "5"),
                (Ask::Weight, "82.4"),
                (Ask::Sex, "male"),
            ],
        );
        answers.add_line(Topic::Accounts, "mono 12000 uah");
        let told = [Topic::Goal, Topic::Habit, Topic::Health, Topic::Currency, Topic::Accounts, Topic::Bills];
        assert_eq!(
            told.map(|topic| answers.summary(topic).unwrap_or_default()),
            [
                "Learn Spanish, 0 → 500 words, by 1 June 2027",
                "Read, 5 times a week",
                "weight 82.4, male",
                "USD",
                "Bank account Mono, 12 000 UAH",
                "",
            ]
        );
        assert!(answers.is_untouched(Topic::Bills) && !answers.is_untouched(Topic::Goal));
    }

    #[test]
    fn a_birth_date_is_saved_as_the_setting_that_counts_the_weeks() {
        let mut home = Home::empty();
        let answers = filled(&home, &[(Ask::BirthDate, "31.05.1990")]);
        assert_eq!(answers.summary(Topic::BirthDate).as_deref(), Some("31 May 1990"));
        home.save(&answers);
        assert_eq!(crate::lifetime::Plan::of(&home.store).born, Some(date(1990, 5, 31)));
        let again = home.answers();
        assert_eq!((again.blank(Ask::BirthDate), again.changes(&home.store)), ("1990-05-31", Vec::new()));
    }

    #[test]
    fn a_foreign_account_asks_for_its_rate_once() {
        let home = Home::empty();
        let mut answers = home.answers();
        answers.add_line(Topic::Accounts, "bank 900");
        assert_eq!(answers.missing_rate(), None);
        answers.add_line(Topic::Accounts, "mono 12000 uah");
        assert_eq!(answers.missing_rate(), Some(("UAH".to_owned(), "USD".to_owned())));
        assert!(answers.add_line(Topic::Accounts, "rate uah 0.024 usd"));
        assert_eq!(answers.missing_rate(), None);
    }

    #[test]
    fn a_line_can_be_taken_back_and_corrected() {
        let home = Home::empty();
        let mut answers = home.answers();
        answers.add_line(Topic::Accounts, "mono 12000 uah");
        assert_eq!(answers.take_line(Topic::Accounts, 0).as_deref(), Some("mono 12000 uah"));
        assert_eq!(answers.take_line(Topic::Accounts, 0), None);
        assert!(!answers.is_answered(Topic::Accounts));
    }

    #[test]
    fn answering_again_saves_only_what_changed() {
        let mut home = Home::empty();
        let blanks = [(Ask::Goal, "Run"), (Ask::Weight, "82"), (Ask::Height, "180"), (Ask::Sex, "male")];
        let answers = filled(&home, &blanks);
        assert_eq!(home.save(&answers), 5);
        assert_eq!(home.save(&answers), 0);
        let again = home.answers();
        assert_eq!((again.blank(Ask::Sex), again.blank(Ask::Height)), ("male", "180"));
        assert_eq!(again.changes(&home.store), Vec::new());
    }

    #[test]
    fn one_undo_takes_the_whole_setup_back() {
        let mut home = Home::empty();
        let answers = filled(&home, &[(Ask::Goal, "Run"), (Ask::Weight, "82")]);
        home.save(&answers);
        home.store.undo(Author::Me).unwrap();
        let shown = home.shown();
        assert!(shown.today.goals.is_empty() && shown.health.weight.is_none());
    }

    #[test]
    fn the_usual_currency_comes_from_the_country_of_the_locale() {
        for (locale, currency) in [
            ("uk_UA.UTF-8", Some("UAH")),
            ("en_US", Some("USD")),
            ("de_DE@euro", Some("EUR")),
            ("C.UTF-8", None),
            ("en", None),
        ] {
            assert_eq!(currency_of_locale(locale), currency, "{locale}");
        }
    }
}
