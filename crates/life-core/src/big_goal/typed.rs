use super::days::{BEFORE_A_DAY, MOST_WORDS_OF_A_DAY, by_from_text, is_a_time};
use super::{BIG_GOAL, MILESTONE, State, Tied, own_list, put_steps, sign_for, tie};
use crate::capture::{Known, is_known_currency, with_symbol};
use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::money::{parse_amount, plain};
use crate::rank;
use crate::schema::slug;
use crate::tasks::Tasks;
use crate::text::{one_line, value_text, with_capital};
use jiff::civil::Date;

pub const MOST_TO_REACH: f64 = 1e12;
const CURRENCIES_IN_WORDS: [(&str, &[&str]); 4] = [
    ("USD", &["dollar", "dollars", "доллар", "доллара", "долларов"]),
    ("EUR", &["euro", "euros", "евро"]),
    ("GBP", &["pound", "pounds"]),
    ("UAH", &["hryvnia", "hryvnias", "гривна", "гривны", "гривен"]),
];
const GOES_ON: [&str; 26] = [
    "a", "across", "and", "around", "at", "by", "for", "from", "in", "is", "of", "on", "or", "over", "per",
    "the", "through", "to", "with", "without", "в", "за", "и", "на", "по", "с",
];
const NEVER_BEFORE_AN_AIM: [&str; 24] = [
    "after",
    "at",
    "before",
    "chapter",
    "every",
    "for",
    "from",
    "in",
    "level",
    "no",
    "number",
    "of",
    "part",
    "phase",
    "season",
    "top",
    "under",
    "version",
    "with",
    "within",
    "в",
    "за",
    "с",
    "через",
];
const NO_NUMBER: [&str; 6] = ["no number", "no", "none", "-", "нет", "без числа"];

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Aim {
    pub amount: f64,
    pub unit: String,
    pub is_money: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Plan {
    pub title: String,
    pub done_when: Option<String>,
    pub aim: Option<Aim>,
    pub by: Option<Date>,
    pub obstacle: Option<String>,
    pub why: Option<String>,
    pub accounts: Vec<String>,
    pub chosen_sign: Option<String>,
    whole_title: String,
}

fn amount_at(words: &[&str], from: usize) -> Option<(f64, usize)> {
    let is_digits = |word: &str| !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_digit());
    let first = words.get(from)?;
    if !first.starts_with(|letter: char| letter.is_ascii_digit()) {
        return None;
    }
    let (first, times) = match first.strip_suffix(['k', 'K', 'к', 'К']) {
        Some(short) => (short, 1000.0),
        None => (*first, 1.0),
    };
    let mut joined = first.to_owned();
    let mut used = 1;
    let may_go_on = first.len() <= 3 && is_digits(first) && times == 1.0;
    while let Some(next) =
        words.get(from + used).filter(|word| may_go_on && word.len() == 3 && is_digits(word))
    {
        joined += next;
        used += 1;
    }
    let amount = parse_amount(&joined).map(plain)?;
    Some((amount * times, used)).filter(|(amount, _)| *amount > 0.0)
}

fn currency_named(word: &str) -> Option<String> {
    if is_known_currency(word) {
        return Some(word.to_uppercase());
    }
    let word = word.to_lowercase();
    let named = CURRENCIES_IN_WORDS.iter().find(|(_, names)| names.contains(&word.as_str()));
    named.map(|(code, _)| (*code).to_owned())
}

struct Found {
    aim: Aim,
    at: usize,
    used: usize,
}

fn aims(words: &[&str]) -> Vec<Found> {
    let mut found = Vec::new();
    let mut at = 0;
    while at < words.len() {
        let next = aim_at(words, at);
        at += next.as_ref().map_or(1, |(_, used)| *used);
        found.extend(next.map(|(aim, used)| Found { aim, at: at - used, used }));
    }
    found.retain(|one| one.aim.amount <= MOST_TO_REACH);
    found
}

fn aim_at(words: &[&str], at: usize) -> Option<(Aim, usize)> {
    if let Some((amount, unit)) = with_symbol(words[at]) {
        return Some((Aim { amount: plain(amount), unit, is_money: true }, 1));
    }
    let (amount, used) = amount_at(words, at)?;
    let unit = words.get(at + used)?.trim_end_matches([',', '.', ';']);
    if let Some(unit) = currency_named(unit) {
        return Some((Aim { amount, unit, is_money: true }, used + 1));
    }
    let unit = unit.to_lowercase();
    let is_word = unit.starts_with(char::is_alphabetic) && !GOES_ON.contains(&unit.as_str());
    (is_word && !is_a_time(&[&unit])).then_some((Aim { amount, unit, is_money: false }, used + 1))
}

fn is_sure(words: &[&str], found: &Found) -> bool {
    let is_one_of = |at: Option<usize>, known: &[&str]| {
        at.is_some_and(|at| known.contains(&words[at].to_lowercase().as_str()))
    };
    let end = found.at + found.used;
    let is_named_before = !found.aim.is_money && is_one_of(found.at.checked_sub(1), &NEVER_BEFORE_AN_AIM);
    let is_whole =
        end == words.len() || words[end - 1].ends_with([',', ';']) || is_one_of(Some(end), &GOES_ON);
    is_whole && !is_named_before
}

pub fn aim_in(text: &str) -> Option<Aim> {
    let words: Vec<&str> = text.split_whitespace().collect();
    aims(&words).into_iter().find(|found| is_sure(&words, found)).map(|found| found.aim)
}

pub fn aim_typed(text: &str) -> Option<Aim> {
    let words: Vec<&str> = text.split_whitespace().collect();
    if let Some((aim, used)) = words.first().and_then(|_| aim_at(&words, 0)) {
        return (used == words.len() && aim.amount <= MOST_TO_REACH).then_some(aim);
    }
    let (amount, used) = amount_at(&words, 0)?;
    (used == words.len() && amount <= MOST_TO_REACH).then(|| Aim { amount, ..Aim::default() })
}

fn aim_of_a_title(title: &str) -> Option<(Aim, String)> {
    let words: Vec<&str> = title.split_whitespace().collect();
    let is_at_an_end = |found: &Found| found.at == 0 || found.at + found.used == words.len();
    let found = aims(&words).into_iter().find(|found| is_at_an_end(found) && is_sure(&words, found))?;
    let is_cut_off = found.aim.is_money && found.at > 1;
    let title = if is_cut_off { words[..found.at].join(" ") } else { words.join(" ") };
    Some((found.aim, title))
}

pub fn offered_by_a_title(title: &str) -> Option<String> {
    aim_of_a_title(title).map(|(aim, _)| value_text(aim.amount, &aim.unit))
}

impl Plan {
    pub fn read(text: &str, today: Date) -> Self {
        let text = one_line(text);
        let words: Vec<&str> = text.split(' ').collect();
        let marked = |at: usize| words[at].starts_with('@').then_some(at);
        let after_a_word = |at: usize| {
            (at + 1 < words.len() && BEFORE_A_DAY.contains(&words[at].to_lowercase().as_str()))
                .then_some(at + 1)
        };
        let dated = (1..words.len()).rev().take(MOST_WORDS_OF_A_DAY + 1).find_map(|at| {
            let from = after_a_word(at).or_else(|| marked(at))?;
            Some((at, by_from_text(&words[from..].join(" "), today)?))
        });
        let (title, by) = match dated {
            Some((at, by)) => (words[..at].join(" "), Some(by)),
            None => (text.clone(), None),
        };
        let whole_title = with_capital(&title);
        let (aim, title) = aim_of_a_title(&title).map_or((None, title), |(aim, title)| (Some(aim), title));
        Self { title: with_capital(&title), aim, by, whole_title, ..Self::default() }
    }

    pub fn finish_line(&mut self, typed: &str) {
        let typed = one_line(typed);
        if typed.is_empty() {
            return;
        }
        self.aim = aim_in(&typed);
        if self.aim.is_none() {
            self.title.clone_from(&self.whole_title);
        }
        self.done_when = Some(typed).filter(|typed| !NO_NUMBER.contains(&typed.to_lowercase().as_str()));
    }

    pub fn take_the_only_account(&mut self, known: &Known) {
        let Some(aim) = self.aim.as_ref().filter(|aim| aim.is_money) else { return };
        let mut savings = known.savings_in(&aim.unit);
        if let (Some(only), None) = (savings.next(), savings.next()) {
            self.accounts = vec![only.name.clone()];
        }
    }

    pub fn measure(&self, known: &Known) -> Option<String> {
        let aim = self.aim.as_ref().filter(|_| self.accounts.is_empty())?;
        Some(known.free_measure(&self.title, &aim.unit))
    }

    pub fn told_aim(&self) -> Option<String> {
        self.aim.as_ref().map(|aim| value_text(aim.amount, &aim.unit))
    }

    pub fn change(&self, known: &Known, today: Date) -> Option<Change> {
        let title = one_line(&self.title);
        if slug(&title).is_empty() {
            return None;
        }
        let (shape, hue) = known.look_of_a_new_big_goal();
        let mut fields = fields! {
            "title": title, "state": State::Active, "begin": today,
            "sign": self.sign(), "shape": shape, "hue": hue,
        };
        let texts = [("done_when", &self.done_when), ("obstacle", &self.obstacle), ("why", &self.why)];
        for (name, text) in texts {
            if let Some(text) = text.as_deref().map(one_line).filter(|text| !text.is_empty()) {
                fields.insert(name.to_owned(), Value::from(text));
            }
        }
        if let Some(by) = self.by {
            fields.extend(fields! { "by": by });
        }
        if let Some(aim) = &self.aim {
            fields.extend(self.counted(aim, known));
        }
        let is_free = |name: &String| !known.names_of_big_goals.contains(name);
        let numbered = (2..).map(|number| format!("{}-{number}", slug(&title)));
        let reference = std::iter::once(slug(&title)).chain(numbered).find(is_free)?;
        Some(Change::set(BIG_GOAL, reference, fields))
    }

    pub fn sign(&self) -> &str {
        self.chosen_sign.as_deref().unwrap_or_else(|| self.sign_from_the_name())
    }

    pub fn sign_from_the_name(&self) -> &'static str {
        sign_for(&self.title, self.aim.as_ref().is_some_and(|aim| aim.is_money))
    }

    pub fn changes(
        &self,
        known: &Known,
        tasks: &Tasks,
        today: Date,
        tied: Option<Tied<'_>>,
        first_steps: Vec<Change>,
    ) -> Option<Vec<Change>> {
        let goal = self.change(known, today)?;
        let Change::Set { reference: Some(reference), .. } = &goal else { return None };
        let tie = tied.map(|tied| tie(tied, reference));
        let place = match tied {
            _ if first_steps.is_empty() => None,
            Some(Tied::List(list)) => Some((list.to_owned(), Vec::new())),
            _ => Some(own_list(&one_line(&self.title), reference, tasks)?),
        };
        let steps = place.map(|place| put_steps(first_steps, place).changes).unwrap_or_default();
        Some(std::iter::once(goal).chain(tie).chain(steps).collect())
    }

    fn counted(&self, aim: &Aim, known: &Known) -> Fields {
        let mut fields = fields! { "target": aim.amount, "unit": aim.unit };
        match self.measure(known) {
            Some(measure) => fields.extend(fields! { "measure": measure }),
            None => fields.extend(fields! { "accounts": self.accounts }),
        }
        fields
    }
}

pub fn milestones_from_text(typed: &str, big_goal: &str, after: Option<&str>, today: Date) -> Vec<Change> {
    let mut titles: Vec<String> = Vec::new();
    for part in typed.split(',') {
        let is_close = part.starts_with(|letter: char| !letter.is_whitespace());
        let part = one_line(part);
        let continues = part.bytes().take_while(u8::is_ascii_digit).count() == 3;
        match titles.last_mut() {
            Some(last) if is_close && continues && last.ends_with(|letter: char| letter.is_ascii_digit()) => {
                *last = format!("{last} {part}");
            }
            _ if part.is_empty() => {}
            _ => titles.push(part),
        }
    }
    let ranks = rank::several(after, None, titles.iter().map(String::as_str));
    let milestone = |(typed, order): (String, String)| {
        let Plan { title, by, .. } = Plan { aim: None, ..without_an_aim(&typed, today) };
        let mut fields = fields! { "big_goal": big_goal, "title": title, "state": "open", "order": order };
        if let Some(by) = by {
            fields.extend(fields! { "by": by });
        }
        Change::create(MILESTONE, fields)
    };
    titles.into_iter().zip(ranks).map(milestone).collect()
}

fn without_an_aim(typed: &str, today: Date) -> Plan {
    let words: Vec<&str> = typed.split(' ').collect();
    let dated = (1..words.len().saturating_sub(1)).rev().take(MOST_WORDS_OF_A_DAY).find_map(|at| {
        let is_before = BEFORE_A_DAY.contains(&words[at].to_lowercase().as_str());
        Some((at, by_from_text(&words[at + 1..].join(" "), today).filter(|_| is_before)?))
    });
    let (title, by) = match dated {
        Some((at, by)) => (words[..at].join(" "), Some(by)),
        None => (typed.to_owned(), None),
    };
    Plan { title: with_capital(&title), by, ..Plan::default() }
}
