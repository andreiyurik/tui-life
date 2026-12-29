use super::{BIG_GOAL, MILESTONE, State, sign_for};
use crate::big_goal::free_look;
use crate::calendar::month_named;
use crate::capture::{Known, day_from_text, is_known_currency, with_symbol};
use crate::day_words;
use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::money::{parse_amount, plain};
use crate::rank;
use crate::schema::slug;
use crate::text::{one_line, value_text, with_capital};
use jiff::civil::Date;

const BEFORE_A_DAY: [&str; 4] = ["by", "до", "к", "until"];
const MOST_WORDS_OF_A_DAY: usize = 3;
const FURTHEST_YEARS: i16 = 80;

pub fn by_from_text(text: &str, today: Date) -> Option<Date> {
    let text = one_line(text).to_lowercase();
    let text =
        BEFORE_A_DAY.iter().find_map(|word| text.strip_prefix(word)?.strip_prefix(' ')).unwrap_or(&text);
    let text = text.strip_prefix('@').unwrap_or(text);
    let year = |word: &str| {
        let is_year = word.len() == 4 && word.bytes().all(|byte| byte.is_ascii_digit());
        word.parse::<i16>().ok().filter(|_| is_year)
    };
    let last_of = |year: i16, month: i8| Date::new(year, month, 1).ok().map(Date::last_of_month);
    let words: Vec<&str> = text.split(' ').collect();
    let day = match words.as_slice() {
        [one] => year(one).and_then(|year| last_of(year, 12)).or_else(|| {
            let (year_word, month) = one.split_once('-')?;
            last_of(year(year_word)?, month.parse().ok()?)
        }),
        [month, other] => {
            month_in_words(month).zip(year(other)).and_then(|(month, year)| last_of(year, month))
        }
        _ => None,
    };
    let alone = || {
        let [month] = words.as_slice() else { return None };
        let month = month_in_words(month)?;
        (today.year()..=today.year() + 1).filter_map(|year| last_of(year, month)).find(|day| *day > today)
    };
    let day = day.or_else(alone).or_else(|| day_from_text(text, today))?;
    (day > today && day.year() <= today.year() + FURTHEST_YEARS).then_some(day)
}

fn month_in_words(word: &str) -> Option<i8> {
    const RUSSIAN: [&str; 12] =
        ["янв", "фев", "мар", "апр", "ма", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"];
    let word = word.trim_end_matches(['.', ',']);
    let is_word = word.chars().count() >= 3 && word.chars().all(char::is_alphabetic);
    let russian = || RUSSIAN.iter().position(|month| word.starts_with(month));
    let named = month_named(word).or_else(|| day_words::month(word));
    named.or_else(|| i8::try_from(russian()? + 1).ok()).filter(|_| is_word)
}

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

pub fn aim_in(text: &str) -> Option<(Aim, String)> {
    let words: Vec<&str> = text.split_whitespace().collect();
    let without = |at: usize, used: usize| {
        let kept = words.iter().enumerate().filter(|(index, _)| !(at..at + used).contains(index));
        kept.map(|(_, word)| *word).collect::<Vec<_>>().join(" ")
    };
    for (at, word) in words.iter().enumerate() {
        if let Some((amount, currency)) = with_symbol(word) {
            let aim = Aim { amount: plain(amount), unit: currency, is_money: true };
            return Some((aim, without(at, 1)));
        }
        let Some((amount, used)) = amount_at(&words, at) else { continue };
        let Some(unit) = words.get(at + used).filter(|unit| unit.starts_with(char::is_alphabetic)) else {
            continue;
        };
        if is_known_currency(unit) {
            let aim = Aim { amount, unit: unit.to_uppercase(), is_money: true };
            return Some((aim, without(at, used + 1)));
        }
        let unit = unit.trim_end_matches([',', '.']).to_lowercase();
        return Some((Aim { amount, unit, is_money: false }, words.join(" ")));
    }
    None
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
        let (aim, title) = match aim_in(&title) {
            Some((aim, rest)) if !rest.is_empty() => (Some(aim), rest),
            _ => (None, title),
        };
        Self { title: with_capital(&title), aim, by, ..Self::default() }
    }

    pub fn finish_line(&mut self, typed: &str) {
        let typed = one_line(typed);
        self.done_when = (!typed.is_empty()).then(|| typed.clone());
        if let Some((aim, _)) = aim_in(&typed) {
            self.aim = Some(aim);
        }
    }

    pub fn take_the_only_account(&mut self, known: &Known) {
        let Some(aim) = self.aim.as_ref().filter(|aim| aim.is_money) else { return };
        let mut savings = known.savings_in(&aim.unit);
        if let (Some(only), None) = (savings.next(), savings.next()) {
            self.accounts = vec![only.name.clone()];
        }
    }

    pub fn measure(&self) -> Option<String> {
        let aim = self.aim.as_ref().filter(|_| self.accounts.is_empty())?;
        Some(slug(if aim.is_money { &self.title } else { &aim.unit }))
    }

    pub fn told_aim(&self) -> Option<String> {
        self.aim.as_ref().map(|aim| value_text(aim.amount, &aim.unit))
    }

    pub fn change(&self, known: &Known, today: Date) -> Option<Change> {
        let title = one_line(&self.title);
        if slug(&title).is_empty() {
            return None;
        }
        let taken =
            known.big_goals.iter().filter(|goal| goal.is_ahead).map(|goal| (goal.shape.as_str(), goal.hue));
        let (shape, hue) = free_look(taken);
        let mut fields = fields! {
            "title": title, "state": State::Active, "begin": today,
            "sign": sign_for(&title), "shape": shape, "hue": hue,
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
        let is_free = |name: &String| known.big_goals.iter().all(|goal| goal.reference != *name);
        let numbered = (2..).map(|number| format!("{}-{number}", slug(&title)));
        let reference = std::iter::once(slug(&title)).chain(numbered).find(is_free)?;
        Some(Change::set(BIG_GOAL, reference, fields))
    }

    fn counted(&self, aim: &Aim, known: &Known) -> Fields {
        let mut fields = fields! { "target": aim.amount, "unit": aim.unit };
        let now = match self.measure() {
            Some(measure) => {
                let now = known.measures.get(&measure).and_then(|known| known.latest);
                fields.extend(fields! { "measure": measure });
                now
            }
            None => {
                fields.extend(fields! { "accounts": self.accounts });
                None
            }
        };
        if let Some(now) = now.filter(|now| *now > aim.amount) {
            fields.extend(fields! { "start": now });
        }
        fields
    }
}

pub fn milestones_from_text(typed: &str, big_goal: &str, after: Option<&str>, today: Date) -> Vec<Change> {
    let mut titles: Vec<String> = Vec::new();
    for part in typed.split(',') {
        let part = one_line(part);
        let continues = part.len() == 3 && part.bytes().all(|byte| byte.is_ascii_digit());
        match titles.last_mut() {
            Some(last) if continues && last.ends_with(|letter: char| letter.is_ascii_digit()) => {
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
