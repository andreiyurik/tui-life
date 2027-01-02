use crate::big_goal::{BIG_GOAL, BigGoals, Plan, by_told, free_look, unclear_day_at_the_end};
use crate::calendar::month_named;
use crate::countdown::CountdownType;
use crate::day_words;
use crate::event::{Change, Fields, Value};
use crate::fields;
use crate::goal::GoalNow;
use crate::health::Alarm;
use crate::library::{ItemType, is_web};
use crate::lifetime::{BORN, birth_date};
use crate::money::{
    AccountType, Book, NET_WORTH, Transaction, TransactionType, amount_text, capitalized, parse_amount, plain,
};
use crate::project::{PROJECT, Stage};
use crate::repeat::weekday_named;
use crate::schema::{self, MOST_DAYS_LONG, slug};
use crate::series::{Series, days_between};
use crate::tasks::List;
use crate::today::Priority;
pub use crate::vital::TAPE_MEASURES;
use crate::vital::{READINGS, Vital, converted_for, is_from_the_watch};
use jiff::civil::{Date, Time};
use rust_decimal::Decimal;
use std::collections::{BTreeMap, BTreeSet};
use task::{list, task_or_event};

mod alone;
mod countdown;
mod focus;
mod habit;
mod hour;
mod measured;
mod note;
mod project;
mod spent;
mod spoken;
mod task;

pub use alone::{task_as_written, understood_alone, understood_where_all_is_shown, without_the_last_dot};
pub use countdown::day_of_countdown;
pub use focus::KnownThing;
pub(crate) use focus::time_and_length_at_start;
pub use habit::KnownHabit;
pub use measured::is_a_body_word;
pub use note::{kept_note_without_a_list, kept_word_without_a_colon, starts_a_kept_note};
pub(crate) use task::clock_time;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureKind {
    Task,
    Event,
    Note,
    List,
    Project,
    Measure,
    Target,
    Book,
    Film,
    Article,
    Goal,
    BigGoal,
    Habit,
    Progress,
    Countdown,
    Expense,
    Income,
    Transfer,
    Balance,
    Budget,
    Bill,
    Rate,
    Setting,
    Focus,
}

impl CaptureKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Task => "task",
            Self::Event => "event",
            Self::Note => "note",
            Self::List => "list",
            Self::Project => "project",
            Self::Measure => "measurement",
            Self::Target => "target",
            Self::Book => "book",
            Self::Film => "film",
            Self::Article => "article",
            Self::Goal => "goal",
            Self::BigGoal => "big goal",
            Self::Habit => "habit",
            Self::Progress => "progress",
            Self::Countdown => "countdown",
            Self::Expense => "expense",
            Self::Income => "income",
            Self::Transfer => "transfer",
            Self::Balance => "balance",
            Self::Budget => "budget",
            Self::Bill => "bill",
            Self::Rate => "exchange rate",
            Self::Setting => "setting",
            Self::Focus => "Monk mode record",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub text: String,
    pub is_missing: bool,
}

impl Part {
    fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), is_missing: false }
    }

    fn missing(text: impl Into<String>) -> Self {
        Self { text: text.into(), is_missing: true }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Capture {
    pub kind: CaptureKind,
    pub summary: String,
    pub parts: Vec<Part>,
    pub when: Option<Date>,
    pub last_day: Option<Date>,
    pub repeats: bool,
    pub count: usize,
    pub changes: Vec<Change>,
    pub notes: Vec<String>,
    pub alarm: Option<Alarm>,
}

impl Capture {
    fn one(kind: CaptureKind, summary: String, when: Option<Date>, change: Change) -> Self {
        let parts = vec![Part::new(summary.clone())];
        Self {
            kind,
            summary,
            parts,
            when,
            last_day: None,
            repeats: false,
            count: 1,
            changes: vec![change],
            notes: Vec::new(),
            alarm: None,
        }
    }

    fn with_parts(self, parts: Vec<Part>) -> Self {
        Self { parts, ..self }
    }

    pub fn told(&self, today: Date) -> String {
        let named = |day: Date| match day {
            day if day == today => "today".to_owned(),
            day if today.tomorrow().is_ok_and(|tomorrow| day == tomorrow) => "tomorrow".to_owned(),
            day if day.year() != today.year() => day.strftime("%A %-d %B %Y").to_string(),
            day => day.strftime("%A %-d %B").to_string(),
        };
        let from = if self.repeats || self.last_day.is_some() { "from " } else { "" };
        let to = self.last_day.map(|day| format!(" to {}", named(day))).unwrap_or_default();
        let when = self.when.map(|day| format!(", {from}{}{to}", named(day))).unwrap_or_default();
        let kind = self.kind.name();
        match self.count {
            0 | 1 => format!("{kind}: {}{when}", self.summary),
            count => format!("{count} {kind}s: {}{when}", self.summary),
        }
    }
}

pub struct Recipe {
    pub word: &'static str,
    pub example: &'static str,
    pub makes: &'static str,
    pub form: Option<&'static str>,
}

const fn recipe(
    word: &'static str,
    example: &'static str,
    makes: &'static str,
    form: Option<&'static str>,
) -> Recipe {
    Recipe { word, example, makes, form }
}

pub const RECIPES: &[Recipe] = &[
    recipe("", "Call Anna tomorrow at 10", "task", None),
    recipe("", "9:30 Dentist @fri", "event", None),
    recipe("", "- An idea", "note", None),
    recipe("", "Write the report ~work #writing !high for 45m", "task", None),
    recipe("", "Water the plants every 3 days", "task", None),
    recipe("", "Call Olga at 15:00 remind 10m", "task", None),
    recipe("", "Trip to Lviv @01-05..01-09", "task", None),
    recipe("weight", "weight 82.4", "measurement", None),
    recipe("target", "target weight 78", "target", None),
    recipe("goal", "goal Spanish 0..500 words @06-01", "goal", Some("goal")),
    recipe("big goal", "big goal Buy a house 60000 usd by 2031", "big goal", Some("big_goal")),
    recipe("habit", "habit Train 3x, after work", "habit", Some("habit")),
    recipe("", "habit Water 8 glasses, in the morning", "habit", None),
    recipe("did", "did Water 3", "progress", None),
    recipe("countdown", "countdown Trip to Lisbon @05-12", "countdown", Some("countdown")),
    recipe("birthday", "birthday Anna 1996-04-03", "countdown", None),
    recipe("anniversary", "anniversary Together 2021-10-20", "countdown", None),
    recipe("since", "since Quit smoking 2026-02-20", "countdown", None),
    recipe("list", "list Work: To do, Waiting", "list", Some("list")),
    recipe("project", "project Blog ~/Documents/blog", "project", None),
    recipe("decision:", "decision: One page first ~work", "note", None),
    recipe("fact:", "fact: Olga makes the photos ~work", "note", None),
    recipe("", "coffee 4 usd #food", "expense", None),
    recipe("", "+2500 usd salary", "income", None),
    recipe("balance", "balance mono 12000 uah", "account", Some("account")),
    recipe("transfer", "transfer 500 @mono @savings", "transfer", None),
    recipe("budget", "budget food 400 usd", "budget", Some("budget")),
    recipe("bill", "bill Rent 800 usd monthly @01-05", "bill", Some("bill")),
    recipe("rate", "rate eur 1.08 usd", "exchange rate", None),
    recipe("book", "book Dune by Frank Herbert", "book", None),
    recipe("film", "film Stalker by Tarkovsky", "film", None),
    recipe("article", "article https://…", "article", None),
    recipe("focus", "focus 45m Write the report", "Monk mode record", Some("focus")),
];

pub const GOAL_WANTED: &str =
    "A goal needs what you want to reach and by when, like goal Spanish 0..500 words @06-01";
pub const BIG_GOAL_WANTED: &str = "A big goal needs only a name, like big goal Buy a house";
pub const BIRTH_DATE_WANTED: &str = "Write your birth date with its year, like born 1990-05-31";

fn is_part_of_a_date(word: &str) -> bool {
    let word = word.trim_end_matches(',').to_lowercase();
    let ordinal = ["st", "nd", "rd", "th"].iter().find_map(|ending| word.strip_suffix(ending));
    let digits = ordinal.unwrap_or(&word);
    let is_number = digits.starts_with(|letter: char| letter.is_ascii_digit())
        && digits.chars().all(|letter| letter.is_ascii_digit() || matches!(letter, '-' | '.' | '/'));
    is_number || month_named(&word).is_some()
}

pub fn is_unclear_birth_date(input: &str, today: Date) -> bool {
    let words: Vec<&str> = input.split_whitespace().collect();
    let Some((first, rest)) = words.split_first() else { return false };
    first.eq_ignore_ascii_case(BORN)
        && rest.iter().all(|word| is_part_of_a_date(word))
        && birth_date(&rest.join(" "), today).is_none()
}

pub fn refusal(input: &str, today: Date, known: &Known) -> Option<String> {
    refusal_for(input, None, today, known)
}

pub fn refusal_into(input: &str, target: &Target, today: Date, known: &Known) -> Option<String> {
    refusal_for(input, Some(target), today, known)
}

fn refusal_for(input: &str, target: Option<&Target>, today: Date, known: &Known) -> Option<String> {
    if is_unclear_birth_date(spoken::without_the_final_stop(input), today) {
        return Some(BIRTH_DATE_WANTED.to_owned());
    }
    let context = Context { today, planned: today, known, parent: None, target };
    if context.is_a_step() {
        return None;
    }
    let input = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if let note::Read::Refused(reason) = note::read(&input, context) {
        return Some(reason);
    }
    let input = spoken::as_typed(&input, context, read_typed);
    let counts = context.goals_it_counts_for(&input);
    let input = match counts.as_slice() {
        [] => input,
        [only] => only.line.clone(),
        several => return Some(told_to_choose(several)),
    };
    let line = Line::read(after_a_ready_word(&input, context), context);
    let is_goal_unfinished = is_goal(&line) && command(&line, context).is_none();
    if is_big_goal(&input) {
        return title_of_a_big_goal(&input).filter(String::is_empty).map(|_| BIG_GOAL_WANTED.to_owned());
    }
    is_goal_unfinished.then(|| goal_wanted(&line)).or_else(|| measured::refusal(&line, context))
}

fn goal_wanted(line: &Line<'_>) -> String {
    let has_a_range = line.words.iter().any(|word| word.contains(".."));
    match line.words.get(1) {
        Some(_) if !has_a_range => format!("{GOAL_WANTED}. Without a number: big {}", line.words.join(" ")),
        _ => GOAL_WANTED.to_owned(),
    }
}

fn is_goal(line: &Line<'_>) -> bool {
    line.words.first().is_some_and(|word| word.eq_ignore_ascii_case("goal"))
}

pub fn unfinished_goal(input: &str, today: Date, known: &Known) -> Option<Fields> {
    let context = Context { today, planned: today, known, parent: None, target: None };
    let input = input.split_whitespace().collect::<Vec<_>>().join(" ");
    let input = spoken::as_typed(&input, context, read_typed);
    let line = Line::read(after_a_ready_word(&input, context), context);
    if !is_goal(&line) || goal(&line.words[1..], &line, context).is_some() {
        return None;
    }
    let plan = GoalPlan::read(&line.words[1..], known);
    let mut fields = Fields::new();
    if !plan.measure.is_empty() {
        fields.extend(fields! { "title": plan.title, "measure": plan.measure });
    }
    if plan.has_range {
        fields.extend(fields! { "start": plan.start, "target": plan.target });
    }
    if plan.has_range && !plan.unit.is_empty() {
        fields.extend(fields! { "unit": plan.unit });
    }
    if let Some(due) = line.due_after(today) {
        fields.extend(fields! { "due": due });
    }
    Some(fields)
}

fn after_a_ready_word<'a>(input: &'a str, context: Context<'_>) -> &'a str {
    const THINGS_ON_ONE_PAGE: [(&str, CaptureKind); 3] =
        [("goal", CaptureKind::Goal), ("habit", CaptureKind::Habit), ("countdown", CaptureKind::Countdown)];
    const THINGS_ON_OTHER_PAGES: [&str; 4] = ["book", "film", "article", "project"];
    let Some((ready, rest)) = input.split_once(' ') else { return input };
    let ready = ready.to_lowercase();
    let typed = rest.split(' ').next().unwrap_or_default();
    let is_measure = measured::is_a_body_word;
    let kind_of =
        |word: &str| THINGS_ON_ONE_PAGE.iter().find(|(known, _)| *known == word).map(|(_, kind)| *kind);
    let read = |text: &str| command(&Line::read(text, context), context).map(|capture| capture.kind);
    if typed == ready && COMMANDS.contains(&typed) {
        return rest;
    }
    if is_measure(&ready) && is_measure(typed) {
        return rest;
    }
    if is_measure(&ready) && kind_of(typed).is_some() {
        let is_a_number = |word: &str| parse_amount(word).is_some();
        return if rest.split(' ').nth(1).is_some_and(is_a_number) { input } else { rest };
    }
    if THINGS_ON_OTHER_PAGES.contains(&ready.as_str()) && typed == "goal" {
        return if read(rest) == Some(CaptureKind::Goal) { rest } else { input };
    }
    match (kind_of(&ready), kind_of(typed)) {
        (Some(CaptureKind::Goal), Some(_)) if read(input).is_some() => input,
        (Some(_), Some(kind)) if read(rest) == Some(kind) => rest,
        _ => input,
    }
}

pub fn recipe_for(input: &str) -> Option<&'static Recipe> {
    let mut words = input.split_whitespace();
    let word = words.next()?.to_lowercase();
    if is_big_goal(input) {
        return RECIPES.iter().find(|recipe| recipe.word == BIG);
    }
    RECIPES.iter().find(|recipe| !recipe.word.is_empty() && recipe.word == word)
}

pub const BIG: &str = "big goal";

fn is_big_goal(input: &str) -> bool {
    let mut words = input.split_whitespace();
    BIG.split(' ').all(|wanted| words.next().is_some_and(|word| word.eq_ignore_ascii_case(wanted)))
}

pub fn title_of_a_big_goal(input: &str) -> Option<String> {
    let input = spoken::without_the_final_stop(input);
    is_big_goal(input).then(|| input.split_whitespace().skip(2).collect::<Vec<_>>().join(" "))
}

fn big_goal(input: &str, today: Date, known: &Known) -> Option<Capture> {
    let mut plan = Plan::read(&title_of_a_big_goal(input)?, today);
    plan.take_the_only_account(known);
    let change = plan.change(known, today)?;
    let counts = plan.told_aim().map(|aim| match plan.accounts.first() {
        Some(account) => {
            let title = known.account(account).map_or(account.as_str(), |account| account.title.as_str());
            format!("{aim} on {title}")
        }
        None => format!("counts to {aim}"),
    });
    let by = plan.by.map(by_told);
    let parts: Vec<String> = [Some(plan.title.clone()), counts, by].into_iter().flatten().collect();
    let capture = Capture::one(CaptureKind::BigGoal, parts.join(", "), None, change);
    let mut capture = capture.with_parts(parts.into_iter().map(Part::new).collect());
    capture.notes.extend(plan.by.is_none().then(|| unclear_day_at_the_end(input, today)).flatten());
    Some(capture)
}

const COMMANDS: &[&str] = &[
    "list",
    "project",
    "goal",
    "habit",
    "target",
    "balance",
    "transfer",
    "budget",
    "bill",
    "rate",
    "currency",
    "sex",
    "born",
    "focus",
    "did",
    "countdown",
    "birthday",
    "anniversary",
    "since",
];

pub(crate) const CURRENCIES: &[&str] = &[
    "USD", "EUR", "GBP", "UAH", "PLN", "CHF", "CZK", "SEK", "NOK", "DKK", "RON", "HUF", "TRY", "GEL", "KZT",
    "RUB", "CAD", "AUD", "NZD", "JPY", "CNY", "KRW", "INR", "BRL", "MXN", "ILS", "AED", "SGD", "HKD", "THB",
    "BTC", "ETH", "USDT", "USDC",
];

const SYMBOLS: &[(char, &str)] =
    &[('$', "USD"), ('€', "EUR"), ('£', "GBP"), ('₴', "UAH"), ('¥', "JPY"), ('₽', "RUB")];

const INCOMES: &[&str] = &[
    "salary",
    "wage",
    "wages",
    "paycheck",
    "income",
    "pension",
    "stipend",
    "dividends",
    "зарплата",
    "пенсия",
    "стипендия",
];
const TAXES: &[&str] = &["tax", "taxes", "налог"];

const NUMBERED_PARTS: &[&str] = &[
    "chapter",
    "section",
    "part",
    "paragraph",
    "version",
    "release",
    "v",
    "at",
    "to",
    "from",
    "until",
    "room",
    "bus",
    "flight",
    "platform",
    "gate",
    "page",
    "pages",
    "lesson",
    "unit",
    "day",
    "week",
    "level",
    "step",
    "task",
    "episode",
    "season",
    "exercise",
    "apartment",
    "number",
    "глава",
    "главу",
    "урок",
    "страница",
    "страницу",
    "комната",
    "автобус",
    "рейс",
    "день",
    "шаг",
    "серия",
    "серию",
    "часть",
    "в",
    "до",
    "к",
];

const UNITS: &[&str] = &["kg", "lb", "lbs", "g", "cm", "mm", "m", "in", "inch", "inches", "ft", "%"];
const RUSSIAN_UNITS: &[(&str, &str)] = &[
    ("кг", "kg"),
    ("г", "g"),
    ("см", "cm"),
    ("мм", "mm"),
    ("м", "m"),
    ("ммоль/л", "mmol/L"),
    ("мг/дл", "mg/dL"),
];
const NEVER_A_UNIT: &[&str] =
    &["s", "sec", "min", "h", "hr", "hrs", "am", "pm", "st", "nd", "rd", "th", "мин", "ч", "час"];
const LONGEST_MISTYPED_UNIT: usize = 3;
const MOST_WORDS_BEFORE_CENTS: usize = 2;

const MOST_WHOLE_DIGITS: usize = 9;
const YEARS_BETWEEN_LEAP_DAYS: i16 = 8;
const MOST_DAYS_GUESSED: i64 = 183;
const DAYS_SOON: i64 = 7;

#[derive(Clone, Debug, PartialEq)]
pub struct KnownAccount {
    pub name: String,
    pub title: String,
    pub currency: String,
    pub is_for_spending: bool,
    pub is_savings: bool,
    pub balance: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KnownBigGoal {
    pub reference: String,
    pub title: String,
    pub shape: String,
    pub hue: usize,
    pub measure: Option<String>,
    pub unit: String,
    pub is_ahead: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KnownMeasure {
    pub unit: Option<String>,
    pub latest: Option<f64>,
    pub day: Option<Date>,
    pub has_goal: bool,
    pub readings: BTreeMap<Date, Vec<f64>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct KnownGoal {
    pub reference: String,
    pub title: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Used {
    pub(crate) text: String,
    pub(crate) times: usize,
    pub(crate) category: Option<String>,
    pub(crate) was_spent: bool,
    account: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Known {
    pub currency: String,
    pub accounts: Vec<KnownAccount>,
    pub measures: BTreeMap<String, KnownMeasure>,
    pub goals: Vec<KnownGoal>,
    pub categories: BTreeMap<String, usize>,
    pub lists: Vec<List>,
    pub tags: BTreeMap<String, usize>,
    pub things: Vec<KnownThing>,
    pub habits: Vec<KnownHabit>,
    pub projects: BTreeSet<String>,
    pub big_goals: Vec<KnownBigGoal>,
    pub names_of_big_goals: BTreeSet<String>,
    pub now: Option<Time>,
    pub(crate) spending: BTreeMap<String, Used>,
    last_account: BTreeMap<String, String>,
    measured: BTreeMap<String, BTreeMap<Date, Vec<f64>>>,
}

impl Default for Known {
    fn default() -> Self {
        Self {
            currency: "USD".to_owned(),
            accounts: Vec::new(),
            measures: BTreeMap::new(),
            goals: Vec::new(),
            categories: BTreeMap::new(),
            lists: Vec::new(),
            tags: BTreeMap::new(),
            things: Vec::new(),
            habits: Vec::new(),
            projects: BTreeSet::new(),
            big_goals: Vec::new(),
            names_of_big_goals: BTreeSet::new(),
            now: None,
            spending: BTreeMap::new(),
            last_account: BTreeMap::new(),
            measured: BTreeMap::new(),
        }
    }
}

impl Known {
    pub fn of(book: &Book, measures: &BTreeMap<String, Series>, goals: &[GoalNow], today: Date) -> Self {
        let mut known = Self { currency: book.currency.clone(), ..Self::default() };
        for goal in goals.iter().filter(|goal| !goal.follows_money) {
            let unit = Some(goal.unit.clone()).filter(|unit| !unit.is_empty());
            let measure =
                KnownMeasure { unit, latest: Some(goal.current), has_goal: true, ..KnownMeasure::default() };
            known.measures.insert(goal.measure.clone(), measure);
        }
        for (name, series) in measures {
            let measure = known.measures.entry(name.clone()).or_default();
            measure.unit = series.unit.clone().or(measure.unit.take());
            let latest = series.latest(today);
            measure.latest = latest.map(|(_, value)| value).or(measure.latest);
            measure.day = latest.map(|(day, _)| day);
            if Vital::named(name).is_some() && !is_from_the_watch(name) {
                measure.readings = series.values.keys().map(|day| (*day, series.readings_on(*day))).collect();
            }
        }
        known.goals = goals
            .iter()
            .map(|goal| KnownGoal {
                reference: goal.reference.clone(),
                title: goal.title.clone(),
                name: format!("{}-{}", goal.measure, slug(&goal.title)),
            })
            .collect();
        known.accounts = book
            .accounts
            .iter()
            .filter(|account| account.is_open)
            .map(|account| KnownAccount {
                name: account.name.clone(),
                title: account.title.clone(),
                currency: account.currency.clone(),
                is_for_spending: account.account_type.is_for_spending(),
                is_savings: account.account_type == AccountType::Savings,
                balance: plain(account.balance_on(today)),
            })
            .collect();
        let is_transfer =
            |transaction: &Transaction| transaction.transaction_type == TransactionType::Transfer;
        for (_, transaction) in book.transactions.iter().filter(|(_, transaction)| !is_transfer(transaction))
        {
            let used = known.spending.entry(transaction.text.to_lowercase()).or_default();
            used.text.clone_from(&transaction.text);
            used.times += 1;
            used.was_spent |= transaction.transaction_type == TransactionType::Expense;
            if let Some(category) = &transaction.category {
                *known.categories.entry(category.clone()).or_default() += 1;
            }
            used.category = transaction.category.clone().or(used.category.take());
            used.account = transaction.account.clone().or(used.account.take());
            if let Some(account) = &transaction.account {
                known.last_account.insert(transaction.currency.clone(), account.clone());
            }
        }
        known
    }

    pub fn learn(&mut self, changes: &[Change]) {
        for change in changes {
            let Change::Set { kind, fields, .. } = change else { continue };
            let Some(reference) = change.reference() else { continue };
            match kind.as_str() {
                "list" => self.learn_list(reference, fields),
                "account" => self.learn_account(reference, fields),
                "measure" => self.learn_measure(fields),
                PROJECT => {
                    self.projects.insert(reference);
                }
                BIG_GOAL => self.learn_big_goal(reference, fields),
                _ => {}
            }
        }
    }

    pub fn look_of_a_new_big_goal(&self) -> (&'static str, usize) {
        let ahead = self.big_goals.iter().filter(|goal| goal.is_ahead);
        free_look(ahead.map(|goal| (goal.shape.as_str(), goal.hue)))
    }

    pub(crate) fn learn_the_numbers_of(&mut self, big_goals: &BigGoals) {
        for goal in &big_goals.all {
            let Some(name) = goal.measure.as_ref().filter(|_| goal.accounts.is_empty()) else { continue };
            let measure = self.measures.entry(name.clone()).or_default();
            measure.has_goal = true;
            let unit = Some(goal.unit.clone()).filter(|unit| !unit.is_empty());
            measure.unit = measure.unit.take().or(unit);
            measure.latest = measure.latest.or(goal.current);
        }
    }

    fn learn_big_goal(&mut self, reference: String, fields: &Fields) {
        let text = |name: &str| fields.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        let hue = fields.get("hue").and_then(Value::as_f64).unwrap_or_default() as usize;
        self.names_of_big_goals.insert(reference.clone());
        self.big_goals.push(KnownBigGoal {
            reference,
            title: text("title"),
            shape: text("shape"),
            hue,
            measure: Some(text("measure")).filter(|name| !name.is_empty()),
            unit: text("unit"),
            is_ahead: true,
        });
    }

    fn is_measure_taken(&self, name: &str) -> bool {
        name.is_empty()
            || name == NET_WORTH
            || name == PROJECT
            || COMMANDS.contains(&name)
            || Vital::typed(name).is_some()
            || is_from_the_watch(name)
            || self.measures.contains_key(name)
            || self.accounts.iter().any(|account| account.name == name)
            || self.big_goals.iter().any(|goal| goal.measure.as_deref() == Some(name))
    }

    pub fn free_measure(&self, title: &str, unit: &str) -> String {
        let (whole, unit) = (slug(title), (!is_known_currency(unit)).then(|| slug(unit)));
        let first = whole.split('-').next().unwrap_or_default();
        let short = unit.as_ref().filter(|unit| !unit.is_empty()).map(|unit| format!("{first}-{unit}"));
        let numbered = (2..).map(|number| format!("{whole}-{number}"));
        let mut names = unit.into_iter().chain(short).chain([whole.clone()]).chain(numbered);
        names.find(|name| !self.is_measure_taken(name)).unwrap_or_default()
    }

    fn goals_counted_in(&self, word: &str) -> Vec<&KnownBigGoal> {
        let word = slug(word);
        let is_owned = |goal: &KnownBigGoal| goal.measure.as_ref() == Some(&word);
        let is_of_something_else = self.measures.contains_key(&word) && !self.big_goals.iter().any(is_owned);
        if word.is_empty() || is_of_something_else || measured::is_a_body_word(&word) {
            return Vec::new();
        }
        let ahead = self.big_goals.iter().filter(|goal| goal.is_ahead && goal.measure.is_some());
        ahead.filter(|goal| is_owned(goal) || slug(&goal.unit) == word).collect()
    }

    pub fn savings_in<'a>(&'a self, currency: &'a str) -> impl Iterator<Item = &'a KnownAccount> {
        self.accounts.iter().filter(move |account| account.is_savings && account.currency == currency)
    }

    fn learn_list(&mut self, reference: String, fields: &Fields) {
        let known = self.lists.iter().position(|list| list.reference == reference);
        let before = known.and_then(|at| serde_json::to_value(&self.lists[at]).ok());
        let mut written = match before {
            Some(Value::Object(written)) => written,
            _ => Fields::new(),
        };
        written.extend(fields.clone());
        let Ok(list) = serde_json::from_value::<List>(Value::Object(written)) else { return };
        let list = List { reference, ..list };
        match known {
            Some(at) => self.lists[at] = list,
            None => self.lists.push(list),
        }
    }

    fn learn_measure(&mut self, fields: &Fields) {
        let text = |name: &str| fields.get(name).and_then(Value::as_str);
        let (Some(name), Some(day)) = (text("name"), text("day").and_then(|day| day.parse().ok())) else {
            return;
        };
        let several = fields.get(READINGS).and_then(Value::as_array);
        let several = several.map(|readings| readings.iter().filter_map(Value::as_f64).collect::<Vec<_>>());
        let single = || fields.get("value").and_then(Value::as_f64).map(|value| vec![value]);
        if let Some(readings) = several.or_else(single).filter(|_| Vital::named(name).is_some()) {
            self.measured.entry(name.to_owned()).or_default().insert(day, readings);
        }
    }

    fn readings_on(&self, name: &str, day: Date) -> Option<&[f64]> {
        let just_now = self.measured.get(name).and_then(|days| days.get(&day));
        just_now.or_else(|| self.measures.get(name)?.readings.get(&day)).map(Vec::as_slice)
    }

    fn learn_account(&mut self, name: String, fields: &Fields) {
        let text = |field: &str| fields.get(field).and_then(Value::as_str).map(str::to_owned);
        if self.accounts.iter().any(|account| account.name == name) {
            return;
        }
        if let (Some(title), Some(currency)) = (text("title"), text("currency")) {
            let guessed = guessed_type(&name);
            let is_for_spending = guessed.is_for_spending();
            let is_savings = guessed == AccountType::Savings;
            let account = KnownAccount { name, title, currency, is_for_spending, is_savings, balance: 0.0 };
            self.accounts.push(account);
        }
    }

    pub fn account(&self, typed: &str) -> Option<&KnownAccount> {
        let typed = slug(typed);
        if typed.is_empty() {
            return None;
        }
        let mut starting = self.accounts.iter().filter(|account| account.name.starts_with(&typed));
        self.accounts
            .iter()
            .find(|account| account.name == typed)
            .or_else(|| self.accounts.iter().find(|account| slug(&account.title) == typed))
            .or_else(|| starting.next().filter(|_| starting.next().is_none()))
    }

    fn thing(&self, title: &str) -> Option<&KnownThing> {
        let title = title.to_lowercase();
        let mut named = self.things.iter().filter(|thing| thing.title.to_lowercase() == title);
        named.next().filter(|_| named.next().is_none())
    }

    fn usual_account(&self, text: &str, currency: &str) -> Option<&KnownAccount> {
        let holds = |name: &String| {
            self.accounts.iter().find(|account| account.name == *name && account.currency == currency)
        };
        let mut candidates =
            self.accounts.iter().filter(|account| account.is_for_spending && account.currency == currency);
        let used = self.spending.get(&text.to_lowercase()).and_then(|used| used.account.as_ref());
        used.and_then(holds)
            .or_else(|| self.last_account.get(currency).and_then(holds))
            .or_else(|| candidates.next().filter(|_| candidates.next().is_none()))
    }

    fn was_used_for_money(&self, text: &str) -> bool {
        self.spending.get(&text.to_lowercase()).is_some_and(|used| used.was_spent || names_an_income(text))
    }

    fn usual_category(&self, text: &str) -> Option<String> {
        self.spending.get(&text.to_lowercase())?.category.clone()
    }

    pub(crate) fn goal(&self, tag: &str) -> Option<&KnownGoal> {
        let words = format!("-{}-", slug(tag));
        let holds = |goal: &&KnownGoal| format!("-{}-", goal.name).contains(&words);
        self.goals.iter().find(holds).filter(|_| words.len() > 2)
    }

    fn measure(&self, name: &str) -> Option<(f64, String)> {
        if let Some(account) = self.accounts.iter().find(|account| account.name == name) {
            return Some((account.balance, account.currency.clone()));
        }
        if name == NET_WORTH {
            return None;
        }
        let measure = self.measures.get(name)?;
        Some((measure.latest?, measure.unit.clone().or_else(|| usual_unit(name)).unwrap_or_default()))
    }
}

fn names_an_income(text: &str) -> bool {
    let text = text.to_lowercase();
    let mut words = text.split(' ');
    words.next().is_some_and(|first| INCOMES.contains(&first)) && !words.any(|word| TAXES.contains(&word))
}

fn usual_unit(name: &str) -> Option<String> {
    Vital::named(name).map(|vital| vital.unit.to_owned())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Target {
    pub day: Option<Date>,
    pub last_day: Option<Date>,
    pub time: Option<String>,
    pub minutes: Option<u32>,
    pub list: Option<String>,
    pub section: Option<String>,
    pub tags: Vec<String>,
    pub month: Option<String>,
    pub priority: Option<Priority>,
    pub is_top: bool,
    pub order: Option<String>,
    pub is_about_money: bool,
    pub is_about_library: bool,
    pub goal: Option<String>,
    pub is_about_projects: bool,
    pub is_about_health: bool,
    pub is_corrected: bool,
    pub is_a_step: bool,
    pub keeps_its_place: bool,
    pub names_its_measure: bool,
    pub now: Option<Time>,
    pub stage: Option<Stage>,
}

#[derive(Clone, Copy)]
struct Context<'a> {
    today: Date,
    planned: Date,
    known: &'a Known,
    parent: Option<&'a str>,
    target: Option<&'a Target>,
}

impl<'a> Context<'a> {
    fn into_target(target: &'a Target, today: Date, known: &'a Known) -> Self {
        Self { today, planned: target.day.unwrap_or(today), known, parent: None, target: Some(target) }
    }

    fn inside(parent: &'a str, today: Date, known: &'a Known) -> Self {
        Self { today, planned: today, known, parent: Some(parent), target: None }
    }

    fn gives_no_day(self) -> bool {
        self.parent.is_some() || self.target.is_some_and(|target| target.day.is_none())
    }

    fn is_a_step(self) -> bool {
        self.target.is_some_and(|target| target.is_a_step)
    }

    fn keeps_its_place(self) -> bool {
        self.target.is_some_and(|target| target.keeps_its_place)
    }

    fn goals_it_counts_for(self, input: &str) -> Vec<CountsFor> {
        let is_sure = self.parent.is_some() || self.target.is_some_and(|target| target.names_its_measure);
        if is_sure { Vec::new() } else { goals_it_counts_for(input, self.known) }
    }

    fn is_about_money(self) -> bool {
        self.target.is_some_and(|target| target.is_about_money)
    }

    fn is_about_library(self) -> bool {
        self.target.is_some_and(|target| target.is_about_library)
    }

    fn is_about_health(self) -> bool {
        self.target.is_some_and(|target| target.is_about_health)
    }

    fn now(self) -> Option<f64> {
        self.target.and_then(|target| target.now).or(self.known.now).map(measured::minutes_of)
    }

    fn happened(self) -> Date {
        self.planned.min(self.today)
    }
}

struct Line<'a> {
    words: Vec<&'a str>,
    tag: Option<&'a str>,
    day: Option<Date>,
    day_word: Option<&'a str>,
    last_day: Option<Date>,
    month: Option<String>,
    is_undated: bool,
    accounts: Vec<&'a KnownAccount>,
}

impl<'a> Line<'a> {
    fn read(input: &'a str, context: Context<'a>) -> Self {
        let mut line = Self {
            words: Vec::new(),
            tag: None,
            day: None,
            day_word: None,
            last_day: None,
            month: None,
            is_undated: false,
            accounts: Vec::new(),
        };
        let words: Vec<&str> = input.split(' ').collect();
        for (index, word) in words.iter().enumerate() {
            let is_last = index > 0 && index == words.len() - 1;
            let marked = word.strip_prefix('@').unwrap_or_default();
            if let Some(day) = named_day(&marked.to_lowercase(), context.today) {
                line.day = Some(day);
                line.day_word = Some(marked);
                line.last_day = None;
            } else if let Some((first, last)) = several_days(marked, context.today) {
                line.day = Some(first);
                line.last_day = Some(last).filter(|last| *last > first);
            } else if let Some(month) = month(marked) {
                line.month = Some(month);
            } else if marked.eq_ignore_ascii_case("someday") {
                line.is_undated = true;
            } else if let Some(account) = context.known.account(marked) {
                line.accounts.push(account);
            } else if is_last
                && line.day.is_none()
                && !day_words::is_never_before_a_day(words[index - 1])
                && matches!(word.to_lowercase().as_str(), "today" | "tomorrow" | "сегодня" | "завтра")
            {
                line.day = named_day(&word.to_lowercase(), context.today);
            } else {
                line.words.push(word);
            }
        }
        if let Some(index) = line.words.iter().position(|word| word.len() > 1 && word.starts_with('#')) {
            line.tag = Some(line.words[index]);
        }
        line
    }

    fn read_as_spent(input: &'a str, context: Context<'a>) -> Self {
        let mut line = Self::read(input, context);
        let today = context.today;
        let written = line.day_word.filter(|_| line.day.is_some_and(|day| day > today));
        if let Some(past) = written.and_then(|word| dated_of_spending(word, today)) {
            line.day = Some(past);
        }
        if line.day.is_none()
            && line.words.len() > 1
            && let Some((at, day)) = line.words.iter().enumerate().find_map(|(at, word)| {
                Some((at, spent_on(word, today).filter(|_| at > 0 || !word.starts_with('@'))?))
            })
        {
            line.words.remove(at);
            line.day = Some(day);
        }
        line
    }

    fn due_after(&self, today: Date) -> Option<Date> {
        let month = self.month.as_ref().and_then(|month| format!("{month}-01").parse::<Date>().ok());
        self.day.or_else(|| month.map(Date::last_of_month)).filter(|due| *due > today)
    }

    fn without_tag(&self) -> Vec<&'a str> {
        self.words.iter().filter(|word| Some(**word) != self.tag).copied().collect()
    }

    fn category(&self) -> Option<String> {
        self.tag.map(slug).filter(|tag| !tag.is_empty())
    }
}

pub fn parse(input: &str, today: Date, known: &Known) -> Option<Capture> {
    parse_for(input, today, today, known)
}

pub fn parse_for(input: &str, planned: Date, today: Date, known: &Known) -> Option<Capture> {
    parse_in(input, Context { today, planned, known, parent: None, target: None })
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadLines {
    pub captures: Vec<Capture>,
    pub refused: Vec<String>,
    pub hints: Vec<String>,
}

pub fn parse_lines<'a>(lines: impl IntoIterator<Item = &'a str>, today: Date, mut known: Known) -> ReadLines {
    let mut read = ReadLines::default();
    for line in lines {
        if let Some(capture) = parse(line, today, &known) {
            read.hints.extend(kept_note_without_a_list(line, &known));
            read.hints.extend(capture.notes.iter().cloned());
            read.hints.extend(capture.alarm.map(Alarm::told));
            known.learn(&capture.changes);
            read.captures.push(capture);
        } else {
            let reason = refusal(line, today, &known).unwrap_or_else(|| "The line is empty".to_owned());
            read.refused.push(format!("\"{line}\" was not saved. {reason}"));
        }
    }
    read
}

pub fn meant_for_the_body(input: &str, today: Date, known: &Known) -> Option<String> {
    let first = input.split_whitespace().next()?;
    let is_measured = |capture: &Capture| capture.kind == CaptureKind::Measure;
    if !measured::is_a_body_word(first) || parse(input, today, known).as_ref().is_some_and(is_measured) {
        return None;
    }
    let on_health = Target { day: Some(today), is_about_health: true, ..Target::default() };
    let meant = parse_into(input, &on_health, today, known).filter(is_measured)?;
    let line = measured::sure_line(&meant, today)?;
    parse(&line, today, known).filter(is_measured).map(|_| line)
}

pub fn parse_into(input: &str, target: &Target, today: Date, known: &Known) -> Option<Capture> {
    parse_in(input, Context::into_target(target, today, known))
}

pub fn parse_several<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    target: &Target,
    today: Date,
    known: &Known,
) -> Option<Capture> {
    task::several(lines, Context::into_target(target, today, known))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CountsFor {
    pub title: String,
    pub line: String,
}

pub fn goals_it_counts_for(input: &str, known: &Known) -> Vec<CountsFor> {
    let words: Vec<&str> = input.split_whitespace().collect();
    let (Some(word), Some(value)) = (words.first(), words.get(1)) else { return Vec::new() };
    let is_short = words.iter().filter(|word| !word.starts_with('@')).count() <= 3;
    let value = value.trim_end_matches(char::is_alphabetic);
    if !is_short || number(value).is_none() || COMMANDS.contains(&word.to_lowercase().as_str()) {
        return Vec::new();
    }
    let line = |goal: &KnownBigGoal| {
        let measure = goal.measure.as_deref().unwrap_or_default();
        [&[measure], &words[1..]].concat().join(" ")
    };
    let goals = known.goals_counted_in(word).into_iter();
    goals.map(|goal| CountsFor { title: goal.title.clone(), line: line(goal) }).collect()
}

fn told_to_choose(counts: &[CountsFor]) -> String {
    let titles: Vec<&str> = counts.iter().map(|one| one.title.as_str()).collect();
    let lines: Vec<&str> = counts.iter().map(|one| one.line.as_str()).collect();
    format!(
        "This number fits {} big goals: {}. Say which one: {}",
        counts.len(),
        titles.join(", "),
        lines.join(" or ")
    )
}

fn read_task(input: &str, context: Context<'_>) -> Option<Capture> {
    task_or_event(&Line::read(input, context), context)
}

fn said_task(input: &str, context: Context<'_>) -> Option<Capture> {
    let input = input.split_whitespace().collect::<Vec<_>>().join(" ");
    read_task(&spoken::as_typed(&input, context, read_task), context)
}

fn parse_in(input: &str, context: Context<'_>) -> Option<Capture> {
    if context.is_a_step() {
        return said_task(input, context);
    }
    if let Some(project) = project::with_a_place(input, context) {
        return Some(project);
    }
    let input = input.split_whitespace().collect::<Vec<_>>().join(" ");
    if input.is_empty() {
        return None;
    }
    match note::read(&input, context) {
        note::Read::Note(note) => return Some(*note),
        note::Read::Refused(_) => return None,
        note::Read::SomethingElse => {}
    }
    read_typed(&spoken::as_typed(&input, context, read_typed), context)
}

fn read_typed(input: &str, context: Context<'_>) -> Option<Capture> {
    let today = context.today;
    if is_unclear_birth_date(input, today) {
        return None;
    }
    if is_big_goal(input) {
        return big_goal(input, today, context.known);
    }
    let input = match context.goals_it_counts_for(input).as_slice() {
        [] => input.to_owned(),
        [only] => only.line.clone(),
        _ => return None,
    };
    let input = after_a_ready_word(&input, context);
    let line = Line::read(input, context);
    if measured::refusal(&line, context).is_some() {
        return None;
    }
    if is_goal(&line) {
        return command(&line, context);
    }
    if line.words.first().is_some_and(|word| COMMANDS.contains(&word.to_lowercase().as_str())) {
        return command(&line, context).or_else(|| task_or_event(&line, context));
    }
    measured::measure(&line, context)
        .or_else(|| library(input, context))
        .or_else(|| {
            let line = Line::read_as_spent(input, context);
            income(&line, context).or_else(|| expense(&line, context)).or_else(|| {
                let spent = spent::without_a_currency(&line, context)?;
                Some(flow(CaptureKind::Expense, spent.text, spent.amount, spent.currency, &line, context))
            })
        })
        .or_else(|| task_or_event(&line, context))
}

pub fn time_and_length(typed: &str) -> Option<(String, Option<u32>)> {
    let joined = typed.split_whitespace().collect::<String>();
    let is_bare_hour =
        !joined.is_empty() && joined.len() <= 2 && joined.bytes().all(|byte| byte.is_ascii_digit());
    task::span(&if is_bare_hour { format!("{joined}:00") } else { joined.replace("to", "-") })
}

pub fn parse_subtask(input: &str, parent: &str, today: Date, known: &Known) -> Option<Capture> {
    said_task(input, Context::inside(parent, today, known))
}

pub fn parse_subtasks<'a>(
    lines: impl IntoIterator<Item = &'a str>,
    parent: &str,
    today: Date,
    known: &Known,
) -> Option<Capture> {
    task::several(lines, Context::inside(parent, today, known))
}

fn command(line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let (word, rest) = line.words.split_first()?;
    match word.to_lowercase().as_str() {
        "list" => list(rest, context),
        "project" => project::project(line, context),
        "goal" => goal(rest, line, context),
        "habit" => habit::habit(rest, context),
        "did" => habit::did(rest, line, context),
        "countdown" => countdown::countdown(CountdownType::Day, rest, line, context),
        "birthday" => countdown::countdown(CountdownType::Birthday, rest, line, context),
        "anniversary" => countdown::countdown(CountdownType::Anniversary, rest, line, context),
        "since" => countdown::countdown(CountdownType::Since, rest, line, context),
        "target" => measured::target(rest, context.known),
        "balance" => balance(rest, line, context),
        "transfer" => transfer(rest, line, context),
        "budget" => budget(rest, context),
        "bill" => bill(line, context),
        "rate" => rate(rest, line, context),
        "focus" => focus::focus(rest, line, context),
        "currency" => match rest {
            [code] if is_known_currency(code) => Some(setting("currency", &code.to_uppercase())),
            _ => None,
        },
        "sex" => match rest {
            [sex @ ("male" | "female")] => Some(setting("sex", sex)),
            _ => None,
        },
        "born" => birth_date(&rest.join(" "), context.today).map(|born| {
            let summary = born.strftime("your birth date is %-d %B %Y").to_string();
            let parts = vec![Part::new(summary.clone())];
            Capture { summary, parts, ..setting(BORN, &born.to_string()) }
        }),
        _ => None,
    }
}

fn setting(name: &str, value: &str) -> Capture {
    let change = Change::create("setting", fields! { "name": name, "value": value });
    Capture::one(CaptureKind::Setting, format!("{name} is {value}"), None, change)
}

struct GoalPlan {
    title: String,
    measure: String,
    start: f64,
    target: f64,
    unit: String,
    has_range: bool,
}

impl GoalPlan {
    fn read(rest: &[&str], known: &Known) -> Self {
        let range = rest.iter().enumerate().find_map(|(index, word)| {
            let (start, target) = word.split_once("..")?;
            Some((index, number(start)?, number(target)?))
        });
        if let Some((index, start, target)) = range {
            let title = rest[..index].join(" ");
            let (measure, unit) = (slug(&title), rest[index + 1..].join(" "));
            let usual = known.measures.get(&measure).and_then(|measure| measure.unit.clone());
            let in_usual = usual.filter(|_| !unit.is_empty()).and_then(|usual| {
                let in_usual = |value: f64| converted_for(&measure, value, &unit, &usual);
                let (start, target) = (in_usual(start)?, in_usual(target)?);
                Some((start, target, usual))
            });
            let (start, target, unit) = in_usual.unwrap_or((start, target, unit));
            return Self { title, measure, start, target, unit, has_range: true };
        }
        let measured = || {
            let (name, value) = (slug(rest.first()?), number(rest.get(1)?)?);
            let (latest, unit) = known.measure(&name)?;
            let typed = rest.get(2).map_or(unit.as_str(), |typed| typed);
            let (value, unit) = match converted_for(&name, value, typed, &unit) {
                Some(value) => (value, unit),
                None => (value, typed.to_owned()),
            };
            (rest.len() <= 3).then_some((name, latest, value, unit))
        };
        if let Some((measure, start, target, unit)) = measured() {
            let title = format!("{} {} {unit}", capitalized(&measure), trimmed(target));
            return Self { title, measure, start, target, unit, has_range: true };
        }
        let title = rest.join(" ");
        let measure = slug(&title);
        Self { title, measure, start: 0.0, target: 100.0, unit: "%".to_owned(), has_range: false }
    }
}

fn goal(rest: &[&str], line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let due = line.due_after(context.today)?;
    let GoalPlan { title, measure, start, target, unit, .. } = GoalPlan::read(rest, context.known);
    if measure.is_empty() || start == target {
        return None;
    }
    let mut fields = fields! {
        "title": title, "measure": measure, "start": start, "target": target,
        "begin": context.today, "due": due, "state": "active",
    };
    if !unit.is_empty() {
        fields.extend(fields! { "unit": unit });
    }
    let by = due.strftime("%-d %B %Y");
    let summary = format!("{title}, from {} to {} {unit} by {by}", trimmed(start), trimmed(target));
    Some(Capture::one(CaptureKind::Goal, summary.replace("  ", " "), None, Change::create("goal", fields)))
}

pub fn times_a_week(times: f64) -> String {
    match trimmed(times).as_str() {
        "7" => "every day".to_owned(),
        "1" => "once a week".to_owned(),
        times => format!("{times} times a week"),
    }
}

fn library_word(word: &str) -> Option<ItemType> {
    match word {
        "book" => Some(ItemType::Book),
        "film" | "movie" => Some(ItemType::Film),
        "article" | "paper" => Some(ItemType::Article),
        _ => None,
    }
}

fn corrected_library_word(title: &str) -> Option<(ItemType, &str)> {
    let (word, rest) = title.split_once(' ')?;
    let goes_on_as_a_title = word == "paper" || ["of ", "by "].iter().any(|next| rest.starts_with(next));
    library_word(word).filter(|_| !goes_on_as_a_title).map(|item_type| (item_type, rest))
}

fn has_a_mark_of_a_task(input: &str, context: Context<'_>) -> bool {
    let line = Line::read(input, context);
    let has_a_day = line.day_word.is_some() || line.last_day.is_some() || line.month.is_some();
    has_a_day
        || line.is_undated
        || line.words.iter().enumerate().skip(1).any(|(at, word)| {
            let begins_a_name = |mark: char| {
                word.strip_prefix(mark).is_some_and(|name| name.starts_with(char::is_alphabetic))
            };
            let is_a_tag = at > 1 && begins_a_name('#');
            begins_a_name('~') || is_a_tag || task::priority(word).is_some()
        })
}

fn library(input: &str, context: Context<'_>) -> Option<Capture> {
    if has_a_mark_of_a_task(input, context) {
        return None;
    }
    let is_bare_link = |text: &str| is_web(text) && !text.contains(' ');
    let (item_type, title) = if context.is_about_library() && is_bare_link(input) {
        (ItemType::Article, input)
    } else {
        let (word, title) = input.split_once(' ')?;
        let item_type = library_word(&word.to_lowercase())?;
        corrected_library_word(title).unwrap_or((item_type, title))
    };
    let item_type = match item_type {
        ItemType::Book if is_bare_link(title) => ItemType::Article,
        _ => item_type,
    };
    let kind = match item_type {
        ItemType::Book => CaptureKind::Book,
        ItemType::Film => CaptureKind::Film,
        ItemType::Article => CaptureKind::Article,
    };
    let mut fields =
        fields! { "type": item_type.name(), "title": title, "state": "want", "added": context.today };
    if is_web(title) {
        fields.extend(fields! { "link": title });
    } else if let Some((title, by)) = title.rsplit_once(" by ") {
        fields.extend(fields! { "title": title, "by": by });
    }
    let made = Capture::one(kind, format!("{title} to the library"), None, Change::create("item", fields));
    Some(made.with_parts(vec![Part::new("to the library")]))
}

fn income(line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let words = line.without_tag();
    let (at, amount, symbol) = words.iter().enumerate().find_map(|(index, word)| {
        let typed = word.strip_prefix('+')?;
        let (amount, code) = with_symbol(typed)
            .map(|(amount, code)| (amount, Some(code)))
            .or_else(|| Some((decimal(typed)?, None)))?;
        Some((index, amount, code))
    })?;
    let code = words.get(at + 1).filter(|word| symbol.is_none() && is_known_currency(word));
    let next = words.get(at + 1).copied().unwrap_or_default();
    if spoken::is_a_part_of_a_number(next) || spoken::is_a_currency_in_words(next) {
        return None;
    }
    let is_marked = symbol.is_some() || code.is_some() || line.tag.is_some() || !line.accounts.is_empty();
    if !is_marked && at != 0 && at != words.len() - 1 {
        return None;
    }
    let after = at + 1 + usize::from(code.is_some());
    let text = [&words[..at], &words[after.min(words.len())..]].concat().join(" ");
    let text = if text.is_empty() { "Income".to_owned() } else { text };
    let currency = symbol.or_else(|| code.map(|code| code.to_uppercase()));
    Some(flow(CaptureKind::Income, text, amount, currency, line, context))
}

fn expense(line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let words = line.without_tag();
    let is_spending = |tag: String| context.known.categories.contains_key(&tag);
    let is_marked = !line.accounts.is_empty() || line.category().is_some_and(is_spending);
    let is_money = |text: &[&str], last: &str| {
        let names_a_part =
            text.last().is_some_and(|word| NUMBERED_PARTS.contains(&word.to_lowercase().as_str()));
        let is_a_price = has_cents(last) && !is_day_and_month(last) && text.len() <= MOST_WORDS_BEFORE_CENTS;
        let is_clear = is_marked
            || context.known.was_used_for_money(&text.join(" "))
            || (!names_a_part && (context.is_about_money() || is_a_price));
        is_clear && !task::carries_a_plan(line, context, is_a_price)
    };
    let (text, amount, currency) = match words.as_slice() {
        [.., before, amount, code]
            if is_known_currency(code) && spoken::goes_on_as_a_number(before, amount) =>
        {
            return None;
        }
        [text @ .., amount, code] if !text.is_empty() && is_known_currency(code) => {
            (text, decimal(amount)?, Some(code.to_uppercase()))
        }
        [amount, code, text @ ..]
            if !text.is_empty() && is_known_currency(code) && *code != "try" && decimal(amount).is_some() =>
        {
            (text, decimal(amount)?, Some(code.to_uppercase()))
        }
        [amount, text @ ..] if !text.is_empty() && with_symbol(amount).is_some() => {
            let (amount, currency) = with_symbol(amount)?;
            (text, amount, Some(currency))
        }
        [text @ .., last] if !text.is_empty() => match with_symbol(last) {
            Some((amount, currency)) => (text, amount, Some(currency)),
            None if is_money(text, last) => (text, decimal(last)?, None),
            None => return None,
        },
        _ => return None,
    };
    let text = text.join(" ");
    let kind = if names_an_income(&text) { CaptureKind::Income } else { CaptureKind::Expense };
    Some(flow(kind, text, amount, currency, line, context))
}

fn flow(
    kind: CaptureKind,
    text: String,
    amount: Decimal,
    currency: Option<String>,
    line: &Line<'_>,
    context: Context<'_>,
) -> Capture {
    let known = context.known;
    let named = line.accounts.first().copied();
    let currency = currency
        .or_else(|| named.map(|account| account.currency.clone()))
        .unwrap_or_else(|| known.currency.clone());
    let account = named.or_else(|| known.usual_account(&text, &currency));
    let is_expense = kind == CaptureKind::Expense;
    let category = line.category().or_else(|| known.usual_category(&text));
    let same_name = Some(slug(&text)).filter(|name| known.categories.contains_key(name));
    let category = category.or(same_name);
    let category = category.or_else(|| spent::usual_budget(&text, known).filter(|_| is_expense));
    let day = line.day.unwrap_or(context.happened());
    let mut fields = fields! {
        "type": kind.name(), "text": text, "amount": amount.to_string(), "currency": currency, "day": day,
    };
    let amount = format!("{} {currency}", amount_text(amount));
    let mut summary = format!("{text}, {amount}");
    let mut parts = vec![Part::new(amount)];
    if let Some(category) = category {
        summary = format!("{summary}, {category}");
        parts.push(Part::new(category.clone()));
        fields.extend(fields! { "category": category });
    } else if is_expense {
        summary = format!("{summary}, no category");
        parts.push(Part::missing("no category"));
    }
    if let Some(account) = account {
        let way = if kind == CaptureKind::Income { "to" } else { "from" };
        summary = format!("{summary}, {way} {}", account.title);
        parts.push(Part::new(format!("{way} {}", account.title)));
        fields.extend(fields! { "account": account.name });
    }
    Capture::one(kind, summary, Some(day), Change::create("transaction", fields)).with_parts(parts)
}

fn transfer(rest: &[&str], line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let [from, to] = line.accounts.as_slice() else { return None };
    let (amount, rest) = rest.split_first()?;
    let amount = decimal(amount)?;
    let received = match rest {
        [] => None,
        [code] if is_known_currency(code) && code.to_uppercase() == from.currency => None,
        [received] => Some(decimal(received)?),
        _ => return None,
    };
    if from.name == to.name {
        return None;
    }
    let day = line.day.unwrap_or(context.happened());
    let mut fields = fields! {
        "type": "transfer", "text": format!("{} to {}", from.title, to.title), "amount": amount.to_string(),
        "currency": from.currency, "day": day, "account": from.name, "to": to.name,
    };
    let mut summary =
        format!("{} {} from {} to {}", amount_text(amount), from.currency, from.title, to.title);
    if let Some(received) = received {
        fields.extend(fields! { "received": received.to_string() });
        summary = format!("{summary}, received {} {}", amount_text(received), to.currency);
    }
    Some(Capture::one(CaptureKind::Transfer, summary, Some(day), Change::create("transaction", fields)))
}

fn balance(rest: &[&str], line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let (rest, code) = match rest {
        [rest @ .., code] if is_known_currency(code) => (rest, Some(code.to_uppercase())),
        _ => (rest, None),
    };
    let (typed, words) = rest.split_last()?;
    let (amount, symbol) = match with_symbol(typed) {
        Some((amount, currency)) => (amount, Some(currency)),
        None => (signed(typed)?, None),
    };
    let currency = code.or(symbol);
    let day = line.day.unwrap_or(context.happened());
    let mut changes = Vec::new();
    let named = line.accounts.first().copied().filter(|_| words.is_empty());
    let known = named.or_else(|| context.known.account(&words.join(" ")));
    let (name, title, currency) = match known {
        Some(account) => {
            if currency.is_some_and(|currency| currency != account.currency) {
                return None;
            }
            (account.name.clone(), account.title.clone(), account.currency.clone())
        }
        None => {
            let (name, title) = (slug(&words.join(" ")), words.join(" "));
            if name.is_empty() {
                return None;
            }
            let currency = currency.unwrap_or_else(|| context.known.currency.clone());
            let account_type = guessed_type(&name);
            changes.push(Change::create(
                "account",
                fields! {
                    "name": name, "title": capitalized(&title), "type": account_type.name(),
                    "currency": currency, "state": "open",
                },
            ));
            (name, format!("new {} account {}", account_type.name(), capitalized(&title)), currency)
        }
    };
    changes.push(Change::create(
        "balance",
        fields! { "account": name, "day": day, "amount": amount.to_string() },
    ));
    let summary = format!("{title}, {} {currency}", amount_text(amount));
    Some(Capture {
        kind: CaptureKind::Balance,
        parts: vec![Part::new(summary.clone())],
        summary,
        when: Some(day),
        last_day: None,
        repeats: false,
        count: 1,
        changes,
        notes: Vec::new(),
        alarm: None,
    })
}

fn guessed_type(name: &str) -> AccountType {
    let has = |parts: &[&str]| parts.iter().any(|part| name.contains(part));
    match name {
        _ if has(&["cash", "wallet"]) => AccountType::Cash,
        _ if has(&["saving", "deposit"]) => AccountType::Savings,
        _ if has(&["invest", "broker", "crypto", "stock", "btc"]) => AccountType::Investment,
        _ if has(&["loan", "debt", "credit", "mortgage"]) => AccountType::Debt,
        _ if has(&["card"]) => AccountType::Card,
        _ => AccountType::Bank,
    }
}

fn amount_and_currency(words: &[&str], known: &Known) -> Option<(Decimal, String)> {
    match words {
        [amount] => with_symbol(amount).or_else(|| Some((decimal(amount)?, known.currency.clone()))),
        [amount, code] if is_known_currency(code) => Some((decimal(amount)?, code.to_uppercase())),
        _ => None,
    }
}

fn budget(rest: &[&str], context: Context<'_>) -> Option<Capture> {
    let (category, rest) = rest.split_first()?;
    let (amount, currency) = amount_and_currency(rest, context.known)?;
    let category = slug(category);
    if category.is_empty() {
        return None;
    }
    let summary = format!("{}, {} {currency} a month", capitalized(&category), amount_text(amount));
    let change = Change::create(
        "budget",
        fields! { "category": category, "amount": amount.to_string(), "currency": currency },
    );
    Some(Capture::one(CaptureKind::Budget, summary, None, change))
}

fn bill(line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let next = line.day?;
    let mut every = "month";
    let mut words = line.without_tag();
    words.remove(0);
    words.retain(|word| {
        let found = match word.to_lowercase().as_str() {
            "weekly" => "week",
            "monthly" => "month",
            "yearly" => "year",
            _ => return true,
        };
        every = found;
        false
    });
    let split = if words.last().is_some_and(|word| is_known_currency(word)) { 2 } else { 1 };
    let at = words.len().checked_sub(split).filter(|at| *at > 0)?;
    let (amount, currency) = amount_and_currency(&words[at..], context.known)?;
    let title = words[..at].join(" ");
    let mut fields = fields! {
        "title": title, "amount": amount.to_string(), "currency": currency, "every": every, "next": next,
        "state": "active",
    };
    if let Some(category) = line.category().or_else(|| context.known.usual_category(&title)) {
        fields.extend(fields! { "category": category });
    }
    let account = line.accounts.first().copied().or_else(|| context.known.usual_account(&title, &currency));
    if let Some(account) = account {
        fields.extend(fields! { "account": account.name });
    }
    let summary = format!("{title}, {} {currency} every {every}, next", amount_text(amount));
    Some(Capture::one(CaptureKind::Bill, summary, Some(next), Change::create("bill", fields)))
}

fn rate(rest: &[&str], line: &Line<'_>, context: Context<'_>) -> Option<Capture> {
    let (currency, rest) = rest.split_first()?;
    let (value, to) = amount_and_currency(rest, context.known)?;
    let currency = currency.to_uppercase();
    if !schema::is_currency(&currency) || currency == to {
        return None;
    }
    let day = line.day.unwrap_or(context.happened());
    let summary = format!("1 {currency} is {} {to}", value.normalize());
    let change = Change::create(
        "rate",
        fields! { "currency": currency, "to": to, "day": day, "value": value.to_string() },
    );
    Some(Capture::one(CaptureKind::Rate, summary, Some(day), change))
}

pub fn day_from_text(text: &str, today: Date) -> Option<Date> {
    let text = text.trim().to_lowercase();
    let text = text.strip_prefix('@').unwrap_or(&text);
    named_day(text, today).or_else(|| day_words::alone(text, today))
}

pub fn several_days(text: &str, today: Date) -> Option<(Date, Date)> {
    let typed = text.trim().to_lowercase();
    let (first, last) = typed.split_once("..")?;
    let first = named_day(first.trim(), today)?;
    let named = named_day(last.trim(), today).filter(|last| *last >= first);
    let last = named.or_else(|| {
        let guessed = named_day(last.trim(), first)?;
        (days_between(first, guessed) <= MOST_DAYS_GUESSED).then_some(guessed)
    })?;
    (days_between(first, last) <= MOST_DAYS_LONG).then_some((first, last))
}

fn named_day(word: &str, today: Date) -> Option<Date> {
    match word {
        "today" => Some(today),
        "tomorrow" => today.tomorrow().ok(),
        "yesterday" => today.yesterday().ok(),
        _ => match weekday_named(word) {
            Some(weekday) => today.nth_weekday(1, weekday).ok(),
            None => day_words::russian_day(word, today).or_else(|| dated(word, today)),
        },
    }
}

fn dated(word: &str, today: Date) -> Option<Date> {
    if word.len() == 10 {
        return word.parse().ok();
    }
    let (month, day) = month_and_day(word)?;
    let years = today.year()..=today.year().saturating_add(YEARS_BETWEEN_LEAP_DAYS);
    years.filter_map(|year| Date::new(year, month, day).ok()).find(|date| *date >= today)
}

fn dated_of_spending(word: &str, today: Date) -> Option<Date> {
    let is_soon = |day: &Date| days_between(today, *day) <= DAYS_SOON;
    dated(word, today).filter(is_soon).or_else(|| dated_before(word, today))
}

fn dated_before(word: &str, today: Date) -> Option<Date> {
    let (month, day) = month_and_day(word)?;
    let years = (today.year().saturating_sub(YEARS_BETWEEN_LEAP_DAYS)..=today.year()).rev();
    years.filter_map(|year| Date::new(year, month, day).ok()).find(|date| *date <= today)
}

fn spent_on(word: &str, today: Date) -> Option<Date> {
    let lower = word.to_lowercase();
    match lower.strip_prefix('@').unwrap_or(&lower) {
        "today" | "сегодня" => Some(today),
        "yesterday" | "вчера" => today.yesterday().ok(),
        marked if marked.len() < lower.len() => {
            let (day, month) = marked.split_once('-')?;
            dated_of_spending(&format!("{month}-{day}"), today)
        }
        _ => None,
    }
}

fn month_and_day(word: &str) -> Option<(i8, i8)> {
    let (month, day) = word.split_once('-')?;
    if month.len() > 2 || day.len() > 2 {
        return None;
    }
    Some((month.parse().ok()?, day.parse().ok()?))
}

fn month(word: &str) -> Option<String> {
    let is_month = word.len() == 7 && format!("{word}-01").parse::<Date>().is_ok();
    is_month.then(|| word.to_owned())
}

pub(crate) fn is_known_currency(code: &str) -> bool {
    CURRENCIES.contains(&code.to_uppercase().as_str())
}

pub(crate) fn with_symbol(word: &str) -> Option<(Decimal, String)> {
    SYMBOLS.iter().find_map(|(symbol, code)| {
        let amount = word.strip_prefix(*symbol).or_else(|| word.strip_suffix(*symbol))?;
        Some((decimal(amount)?, (*code).to_owned()))
    })
}

pub(crate) fn decimal(text: &str) -> Option<Decimal> {
    let is_plain = text.starts_with(|character: char| character.is_ascii_digit());
    is_plain
        .then(|| parse_amount(text))
        .flatten()
        .filter(|amount| !amount.is_zero() && amount.trunc().to_string().len() <= MOST_WHOLE_DIGITS)
}

fn has_cents(text: &str) -> bool {
    let cents = text.rsplit_once(['.', ',']).map(|(_, cents)| cents.len());
    cents == Some(2) && decimal(text).is_some()
}

fn is_day_and_month(text: &str) -> bool {
    let Some((day, month)) = text.split_once('.') else { return false };
    let within = |digits: &str, last: u8| digits.parse::<u8>().is_ok_and(|typed| (1..=last).contains(&typed));
    within(day, 31) && within(month, 12)
}

fn signed(text: &str) -> Option<Decimal> {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let amount =
        parse_amount(digits).filter(|_| digits.starts_with(|character: char| character.is_ascii_digit()))?;
    Some(if digits.len() < text.len() { -amount } else { amount })
}

fn number(text: &str) -> Option<f64> {
    let starts_well = text.starts_with(|character: char| character.is_ascii_digit() || character == '-');
    starts_well
        .then(|| text.replace(',', ".").parse::<f64>().ok())
        .flatten()
        .filter(|number| number.is_finite())
}

fn strip_prefix_ignoring_case<'a>(input: &'a str, prefix: &str) -> Option<&'a str> {
    let head = input.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| &input[prefix.len()..]).filter(|rest| !rest.is_empty())
}

pub fn trimmed(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".to_owned() } else { text.to_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::event::Fields;
    use crate::habit::DailyAmount;
    use crate::timer::Subject;
    use jiff::civil::date;
    use serde_json::Value;
    use serde_json::json;

    const SUNDAY: Date = date(2026, 12, 27);

    #[test]
    fn a_time_alone_is_typed_in_the_usual_ways() {
        let read = |typed: &str| time_and_length(typed);
        assert_eq!(read("9:30"), Some(("09:30".to_owned(), None)));
        assert_eq!(read(" 15 "), Some(("15:00".to_owned(), None)));
        assert_eq!(read("3pm"), Some(("15:00".to_owned(), None)));
        assert_eq!(read("15:00 - 16:30"), Some(("15:00".to_owned(), Some(90))));
        assert_eq!(read("15:00 to 16:30"), read("15:00-16:30"));
        for typed in ["", "noon", "25", "9:75"] {
            assert_eq!(read(typed), None, "{typed}");
        }
    }

    fn known() -> Known {
        let account = |name: &str, currency: &str, is_for_spending| KnownAccount {
            is_savings: false,
            name: name.to_owned(),
            title: capitalized(name),
            currency: currency.to_owned(),
            is_for_spending,
            balance: 4000.0,
        };
        let weight =
            KnownMeasure { unit: Some("kg".to_owned()), latest: Some(84.0), ..KnownMeasure::default() };
        let used = Used {
            text: "Coffee".to_owned(),
            times: 1,
            was_spent: true,
            category: Some("food".to_owned()),
            ..Used::default()
        };
        Known {
            accounts: vec![
                account("mono", "UAH", true),
                account("card", "USD", true),
                account("savings", "USD", false),
            ],
            measures: BTreeMap::from([("weight".to_owned(), weight)]),
            goals: vec![KnownGoal {
                reference: "g1".to_owned(),
                title: "Launch the product".to_owned(),
                name: "milestones-launch-the-product".to_owned(),
            }],
            spending: BTreeMap::from([("coffee".to_owned(), used)]),
            habits: vec![KnownHabit {
                reference: "h1".to_owned(),
                title: "Water".to_owned(),
                daily: Some(DailyAmount::new(8.0, "glasses", None)),
            }],
            ..Known::default()
        }
    }

    fn captured_with(input: &str, known: &Known) -> (CaptureKind, Fields) {
        let capture = parse(input, SUNDAY, known).unwrap_or_else(|| panic!("{input:?} was not understood"));
        for change in &capture.changes {
            let Change::Set { kind, fields, .. } = change else { panic!("a capture always sets") };
            assert_eq!(schema::problems(kind, fields), Vec::<String>::new(), "{input}");
        }
        let Some(Change::Set { fields, .. }) = capture.changes.into_iter().next_back() else {
            unreachable!()
        };
        (capture.kind, fields)
    }

    fn captured(input: &str) -> (CaptureKind, Fields) {
        captured_with(input, &Known::default())
    }

    fn text<'a>(fields: &'a Fields, name: &str) -> &'a str {
        fields.get(name).and_then(Value::as_str).unwrap_or_default()
    }

    #[test]
    fn plain_text_is_a_task_for_today() {
        let (kind, fields) = captured("Call the bank");
        assert_eq!(
            (kind, text(&fields, "text"), text(&fields, "day")),
            (CaptureKind::Task, "Call the bank", "2026-12-27")
        );
    }

    #[test]
    fn from_and_until_at_the_end_make_an_event() {
        for line in ["Meet the printer @fri 11:00-12:00", "Meet the printer 11:00-12:00 @fri"] {
            let (kind, fields) = captured(line);
            assert_eq!((kind, text(&fields, "text")), (CaptureKind::Event, "Meet the printer"), "{line}");
            assert_eq!((text(&fields, "time"), fields["minutes"].as_u64()), ("11:00", Some(60)), "{line}");
        }
    }

    #[test]
    fn a_leading_time_makes_an_event() {
        let (kind, fields) = captured("9:30 Dentist tomorrow");
        assert_eq!(kind, CaptureKind::Event);
        assert_eq!((text(&fields, "time"), text(&fields, "day")), ("09:30", "2026-12-28"));
        assert_eq!(text(&fields, "text"), "Dentist");
    }

    #[test]
    fn measures_accept_units_and_decimal_commas() {
        for input in ["weight 82.4", "Weight 82,4 kg", "weight 82.4kg"] {
            let (kind, fields) = captured(input);
            assert_eq!((kind, fields["value"].as_f64()), (CaptureKind::Measure, Some(82.4)), "{input}");
            assert_eq!(text(&fields, "unit"), "kg");
        }
        assert_eq!(captured("bodyfat 18").1["name"], "body-fat");
    }

    #[test]
    fn sentences_that_start_with_a_measure_stay_tasks() {
        assert_eq!(captured("weight training at the gym").0, CaptureKind::Task);
        assert_eq!(captured("chest day").0, CaptureKind::Task);
    }

    #[test]
    fn a_currency_makes_an_expense_and_a_whole_number_alone_does_not() {
        for input in ["coffee 4 usd", "coffee $4", "coffee 4$", "4 usd coffee", "$4 coffee", "4$ coffee"] {
            let (kind, fields) = captured(input);
            assert_eq!(
                (kind, text(&fields, "amount"), text(&fields, "currency")),
                (CaptureKind::Expense, "4", "USD")
            );
        }
        for input in ["Read chapter 4", "2 try again", "50 people for dinner"] {
            assert_eq!(captured(input).0, CaptureKind::Task, "{input}");
        }
        assert_eq!(captured("lunch 12,50 eur").1["amount"], "12.50");
    }

    #[test]
    fn cents_after_words_or_known_words_make_an_expense_in_the_usual_currency() {
        let known = known();
        for (input, amount) in [("coffee 4.50", "4.50"), ("Taxi 12,50", "12.50"), ("Coffee 4", "4")] {
            let (kind, fields) = captured_with(input, &known);
            assert_eq!(
                (kind, text(&fields, "amount"), text(&fields, "currency")),
                (CaptureKind::Expense, amount, "USD"),
                "{input}"
            );
        }
        for input in [
            "Read chapter 4",
            "Read chapter 4.50",
            "Install version 2.1",
            "Call 3 people",
            "4.50",
            "Taxi 12,5",
            "Android 16.1",
            "Update to Android 16.1",
            "Oleg 31.12",
            "Meeting with Oleg 31.12",
            "Write essay for IELTS 7.50",
        ] {
            assert_eq!(captured_with(input, &known).0, CaptureKind::Task, "{input}");
        }
    }

    #[test]
    fn a_line_with_a_plan_and_no_currency_is_never_an_expense() {
        let known = known();
        let read = |input: &str| captured_with(input, &known);
        let (kind, fields) = read("15:00 Dentist 4.5");
        assert_eq!((kind, text(&fields, "time")), (CaptureKind::Event, "15:00"));
        assert_eq!(read("10:30-11:15 Room 4.52").0, CaptureKind::Event);
        let (kind, fields) = read("! Call Anna 2.5");
        assert_eq!((kind, &fields["top"]), (CaptureKind::Task, &json!(true)));
        let (kind, fields) = read("Dentist 14.30 @2027-01-05");
        assert_eq!((kind, text(&fields, "day")), (CaptureKind::Task, "2027-01-05"));
        for input in [
            "! Coffee 4.50",
            "Coffee 4.50 !high",
            "Coffee 4.50 tomorrow",
            "Coffee 4.50 @2027-03",
            "Coffee 4.50 @someday",
            "every day Coffee 4.50",
            "Coffee ~work 4.50",
            "Coffee #launch 4.50",
        ] {
            assert_eq!(read(input).0, CaptureKind::Task, "{input}");
        }
        for (input, day) in [
            ("Coffee 4.50 @2026-12-26", "2026-12-26"),
            ("coffee 4.50 today", "2026-12-27"),
            ("coffee 4.50 @today", "2026-12-27"),
        ] {
            let (kind, fields) = read(input);
            assert_eq!((kind, text(&fields, "day")), (CaptureKind::Expense, day), "{input}");
            assert_eq!(
                (text(&fields, "text").to_lowercase().as_str(), text(&fields, "amount")),
                ("coffee", "4.50")
            );
        }
        for input in
            ["Read chapter 4 today", "Call 3 people today", "! Coffee 4.50 today", "Oleg 31.12 today"]
        {
            assert_eq!(read(input).0, CaptureKind::Task, "{input}");
        }
    }

    #[test]
    fn words_become_known_money_only_when_they_were_spent() {
        let mut known = known();
        let received = Used { was_spent: false, ..Used::default() };
        known.spending.insert("anna".to_owned(), received);
        assert_eq!(captured_with("Anna 5", &known).0, CaptureKind::Task);
        assert_eq!(captured_with("Anna 5 usd", &known).0, CaptureKind::Expense);
        known.spending.get_mut("anna").unwrap().was_spent = true;
        assert_eq!(captured_with("Anna 5", &known).0, CaptureKind::Expense);
    }

    #[test]
    fn an_expense_without_a_currency_is_in_the_main_one() {
        let mut known = known();
        known.categories = ["food", "eating-out", "car"].map(|name| (name.to_owned(), 0)).into();
        for (input, text_wanted, amount, category, day) in [
            ("lunch 12 yesterday", "lunch", "12", "eating-out", "2026-12-26"),
            ("обед 12 вчера", "обед", "12", "eating-out", "2026-12-26"),
            ("lunch 12 today", "lunch", "12", "eating-out", "2026-12-27"),
            ("coffee 4", "coffee", "4", "food", "2026-12-27"),
            ("coffee 4 today", "coffee", "4", "food", "2026-12-27"),
            ("groceries 60 @26-12", "groceries", "60", "food", "2026-12-26"),
            ("такси 300 сегодня", "такси", "300", "", "2026-12-27"),
            ("gift 30 yesterday", "gift", "30", "", "2026-12-26"),
            ("gift 30 today", "gift", "30", "", "2026-12-27"),
            ("-12", "Expense", "12", "", "2026-12-27"),
            ("-12 lunch yesterday", "lunch", "12", "eating-out", "2026-12-26"),
            ("spent 12", "Expense", "12", "", "2026-12-27"),
            ("Spent 12 on lunch yesterday", "lunch", "12", "eating-out", "2026-12-26"),
            ("spent 12 lunch", "lunch", "12", "eating-out", "2026-12-27"),
            ("потратил 12 на обед", "обед", "12", "eating-out", "2026-12-27"),
            ("потратила 12,50 на подарок вчера", "подарок", "12.50", "", "2026-12-26"),
            ("spent 12 eur on a book", "a book", "12", "", "2026-12-27"),
            ("car 40", "car", "40", "car", "2026-12-27"),
            ("eating out 25", "eating out", "25", "eating-out", "2026-12-27"),
        ] {
            let (kind, fields) = captured_with(input, &known);
            let read = (text(&fields, "text"), text(&fields, "amount"), text(&fields, "day"));
            assert_eq!((kind, read), (CaptureKind::Expense, (text_wanted, amount, day)), "{input}");
            assert_eq!(text(&fields, "category"), category, "{input}");
        }
        let told = |input: &str| parse(input, SUNDAY, &known).unwrap().summary;
        assert_eq!(told("gift 30 yesterday"), "gift, 30 USD, no category, from Card");
        assert_eq!(told("lunch 12 yesterday"), "lunch, 12 USD, eating-out, from Card");
        assert_eq!(captured("lunch 12 yesterday").1.get("category"), None);
    }

    #[test]
    fn ordinary_tasks_with_a_number_stay_tasks() {
        let mut known = known();
        known.categories = ["food", "eating-out", "car", "home"].map(|name| (name.to_owned(), 0)).into();
        for input in [
            "Read 20 pages",
            "Buy 2 lamps tomorrow",
            "Call 3 clients today",
            "Run 5 km",
            "Run 5 km today",
            "Run 5 today",
            "Ran 5 yesterday",
            "Read 12 pages yesterday",
            "Read 20 today",
            "Read chapter 4 today",
            "Lesson 4 today",
            "Room 101 today",
            "Bus 42 today",
            "Flight 815 yesterday",
            "Dentist 4 today",
            "Meeting 15 today",
            "Call Anna 12 yesterday",
            "Pay 12 tomorrow",
            "Lunch 12 tomorrow",
            "lunch 12",
            "Lunch with 3 friends today",
            "Swim 40 yesterday",
            "Write 500 words today",
            "Buy 6 eggs",
            "Buy 6 eggs today",
            "Learn 30 today",
            "Finish task 14 today",
            "Spent 3 hours on the report",
            "Spent 2 days in Rome",
            "Paid 3 bills",
            "Prepare 2 slides for monday",
            "Order 4 chairs today",
            "50 people for dinner today",
            "Windows 11 update today",
            "Прочитать 20 страниц",
            "Прочитать 20 сегодня",
            "Позвонить 3 клиентам сегодня",
            "Купить 2 лампы завтра",
            "Пробежал 5 вчера",
            "Урок 4 сегодня",
            "! Lunch 12 today",
            "Lunch 12 today at 13:00",
        ] {
            assert_eq!(captured_with(input, &known).0, CaptureKind::Task, "{input}");
        }
    }

    #[test]
    fn on_the_money_page_words_and_a_number_are_an_expense() {
        let target = Target { day: Some(SUNDAY), is_about_money: true, ..Target::default() };
        let kind = |input: &str| parse_into(input, &target, SUNDAY, &known()).unwrap().kind;
        assert_eq!(kind("lunch 12"), CaptureKind::Expense);
        assert_eq!(kind("salary 500"), CaptureKind::Income);
        assert_eq!(kind("weight 82"), CaptureKind::Measure);
        for input in
            ["Call the bank", "Call the bank at 5", "Read chapter 4", "15:00 Dentist 4", "! Lunch 12"]
        {
            assert!(matches!(kind(input), CaptureKind::Task | CaptureKind::Event), "{input}");
        }
        assert_eq!(captured("lunch 12").0, CaptureKind::Task);
    }

    #[test]
    fn a_mistyped_measurement_is_refused_with_the_reason_and_never_becomes_a_task() {
        let known = known();
        for input in ["neck 6j", "neck 6 j", "weight 82kgg", "waist 9o cm"] {
            assert_eq!(parse(input, SUNDAY, &known), None, "{input}");
            assert!(refusal(input, SUNDAY, &known).is_some(), "{input}");
            let read = parse_lines(["Call Anna", input, "Buy milk"], SUNDAY, known.clone());
            assert_eq!((read.captures.len(), read.refused.len()), (2, 1), "{input}");
            assert!(read.refused[0].starts_with(&format!("\"{input}\" was not saved. ")), "{input}");
        }
        assert_eq!(
            refusal("weight 6j", SUNDAY, &known).as_deref(),
            Some("6j is not a value in kg for weight. Type a number, like weight 84")
        );
        for input in ["weight 806", "hips 9897", "weight 8 kg"] {
            assert_eq!(parse(input, SUNDAY, &known), None, "{input}");
            assert!(refusal(input, SUNDAY, &known).unwrap().contains("is hard to believe. Type "), "{input}");
        }
        for input in ["weight 180 lb", "neck 38cm", "weight 82.4"] {
            assert_eq!(captured_with(input, &known).0, CaptureKind::Measure, "{input}");
        }
        for input in ["chest day", "arm 3 workouts", "weight training at the gym", "weight 82,4,1"] {
            assert_eq!(captured_with(input, &known).0, CaptureKind::Task, "{input}");
        }
    }

    #[test]
    fn ordinary_lines_that_start_with_a_measure_can_be_saved_as_tasks() {
        let mut known = known();
        let words =
            KnownMeasure { unit: Some("words".to_owned()), latest: Some(120.0), ..KnownMeasure::default() };
        known.measures.insert("spanish".to_owned(), words);
        known.measures.insert("piano".to_owned(), KnownMeasure::default());
        for input in [
            "Spanish 30 min",
            "Spanish 30min",
            "Spanish 2 hrs",
            "Spanish 3 new",
            "Piano 30 min",
            "chest 4x10",
            "chest 20 min",
            "arm 3rd day",
            "weight 80-82",
        ] {
            assert_eq!(refusal(input, SUNDAY, &known), None, "{input}");
            assert_eq!(captured_with(input, &known).0, CaptureKind::Task, "{input}");
        }
        assert!(refusal("Spanish 6j", SUNDAY, &known).is_some());
        assert_eq!(captured_with("Spanish 130 words", &known).0, CaptureKind::Measure);
    }

    #[test]
    fn units_typed_in_russian_are_the_usual_ones() {
        for (input, value, unit) in [
            ("waist 90 см", 90.0, "cm"),
            ("waist 90см", 90.0, "cm"),
            ("weight 82,4 кг", 82.4, "kg"),
            ("Weight 82 КГ", 82.0, "kg"),
        ] {
            let (kind, fields) = captured_with(input, &known());
            assert_eq!(
                (kind, fields["value"].as_f64(), text(&fields, "unit")),
                (CaptureKind::Measure, Some(value), unit),
                "{input}"
            );
        }
    }

    #[test]
    fn a_value_in_another_unit_is_converted_to_the_unit_of_the_values_before() {
        let mut known = known();
        for (name, unit) in [("weight", "kg"), ("waist", "cm"), ("run", "km")] {
            let measure =
                KnownMeasure { unit: Some(unit.to_owned()), latest: Some(80.0), ..KnownMeasure::default() };
            known.measures.insert(name.to_owned(), measure);
        }
        for (input, value, unit) in [
            ("weight 180 lb", 81.65, "kg"),
            ("weight 180lbs", 81.65, "kg"),
            ("waist 35 in", 88.9, "cm"),
            ("target weight 170 lb", 77.11, "kg"),
            ("run 5000 m", 5.0, "km"),
            ("weight 82", 82.0, "kg"),
        ] {
            let (_, fields) = captured_with(input, &known);
            assert_eq!((fields["value"].as_f64(), text(&fields, "unit")), (Some(value), unit), "{input}");
        }
        let refused = refusal("weight 80 cm", SUNDAY, &known).unwrap();
        assert!(refused.contains("is not a value in kg for weight"), "{refused}");
        assert!(refusal("weight 900 lb", SUNDAY, &known).unwrap().contains("hard to believe"));
        assert_eq!(text(&captured("weight 180 lb").1, "unit"), "lb");
    }

    #[test]
    fn an_expense_takes_a_past_day_named_in_words_or_by_its_date() {
        for (input, day) in [
            ("taxi 12.30 yesterday", "2026-12-26"),
            ("taxi 12.30 usd yesterday", "2026-12-26"),
            ("такси 12,30 вчера", "2026-12-26"),
            ("такси 12,30 usd сегодня", "2026-12-27"),
            ("taxi 12.30 today", "2026-12-27"),
            ("yesterday taxi 12.30", "2026-12-26"),
            ("taxi 12.30 @26-12", "2026-12-26"),
            ("taxi 12.30 usd @28-12", "2026-12-28"),
            ("taxi 12.30 usd @01-03", "2027-01-03"),
            ("taxi 12.30 usd @12-20", "2026-12-20"),
            ("taxi 12.30 usd @12-28", "2026-12-28"),
            ("taxi 12.30 @01-04", "2026-01-04"),
            ("taxi 12.30 @2026-12-01", "2026-12-01"),
        ] {
            let (kind, fields) = captured(input);
            assert_eq!((kind, text(&fields, "day")), (CaptureKind::Expense, day), "{input}");
            assert!(!text(&fields, "text").contains(' '), "{input}: {}", text(&fields, "text"));
        }
        assert_eq!(text(&captured("+500 usd Acme вчера").1, "day"), "2026-12-26");
        for task in
            ["Call Anna yesterday", "Read 12 pages yesterday", "Pay the rent @28-12", "taxi 12.30 @28-12"]
        {
            assert_eq!(captured(task).0, CaptureKind::Task, "{task}");
        }
    }

    #[test]
    fn a_goal_with_a_range_takes_the_unit_of_the_values_before() {
        let mut known = known();
        let weight =
            KnownMeasure { unit: Some("kg".to_owned()), latest: Some(82.0), ..KnownMeasure::default() };
        known.measures.insert("weight".to_owned(), weight);
        let (_, fields) = captured_with("goal Weight 180..165 lb @06-01", &known);
        let told = (fields["start"].as_f64(), fields["target"].as_f64(), text(&fields, "unit"));
        assert_eq!(told, (Some(81.65), Some(74.84), "kg"));
    }

    #[test]
    fn a_salary_is_income_without_a_plus() {
        for input in ["salary 500 usd", "Wages $500", "pension 300 eur", "salary 500.00", "зарплата 500 usd"]
        {
            assert_eq!(captured(input).0, CaptureKind::Income, "{input}");
        }
        for input in [
            "Pay wages 500 usd",
            "taxi for salary 5 usd",
            "Discuss salary 500 usd",
            "December salary $500",
            "income tax 500 usd",
            "salad 5 usd",
        ] {
            assert_eq!(captured(input).0, CaptureKind::Expense, "{input}");
        }
    }

    #[test]
    fn library_words_choose_the_type_and_keep_links() {
        assert_eq!(captured("book Dune").0, CaptureKind::Book);
        assert_eq!(captured("movie Arrival").0, CaptureKind::Film);
        let (kind, fields) = captured("article https://example.com/paper");
        assert_eq!((kind, text(&fields, "link")), (CaptureKind::Article, "https://example.com/paper"));
    }

    #[test]
    fn a_word_typed_after_the_same_ready_word_is_not_a_part_of_the_name() {
        let title = |input: &str| {
            let (kind, fields) = captured(input);
            (kind, text(&fields, "title").to_owned())
        };
        for (input, kind, wanted) in [
            ("goal goal Learn Spanish 0..500 words @2027-06-01", CaptureKind::Goal, "Learn Spanish"),
            ("goal Goal keeping 0..500 hours @2027-06-01", CaptureKind::Goal, "Goal keeping"),
            ("goal habit Learn words, after coffee", CaptureKind::Habit, "Learn words"),
            ("goal habit streak 0..100 days @2027-06-01", CaptureKind::Goal, "habit streak"),
            ("habit goal Spanish 0..500 words @2027-06-01", CaptureKind::Goal, "Spanish"),
            ("habit habit Read 3x", CaptureKind::Habit, "Read"),
            ("weight goal Spanish 0..500 words @2027-06-01", CaptureKind::Goal, "Spanish"),
            ("weight habit Read 3x", CaptureKind::Habit, "Read"),
            ("book goal Spanish 0..500 words @2027-06-01", CaptureKind::Goal, "Spanish"),
            ("project goal Spanish 0..500 words @2027-06-01", CaptureKind::Goal, "Spanish"),
            ("book goal setting for teams", CaptureKind::Book, "goal setting for teams"),
            ("countdown countdown Trip @05-12", CaptureKind::Countdown, "Trip"),
        ] {
            assert_eq!(title(input), (kind, wanted.to_owned()), "{input}");
        }
        let project = parse("project project Blog", SUNDAY, &known()).unwrap();
        assert_eq!((project.kind, project.summary.as_str()), (CaptureKind::Project, "Blog"));
        for input in ["weight weight 82", "waist weight 82"] {
            let (kind, fields) = captured(input);
            assert_eq!((kind, text(&fields, "name")), (CaptureKind::Measure, "weight"), "{input}");
        }
        assert!(refusal("weight weight 802", SUNDAY, &known()).is_some());
    }

    #[test]
    fn a_goal_without_a_day_is_never_a_task_and_what_is_known_is_kept_for_the_form() {
        let of = |input: &str| {
            assert_eq!(parse(input, SUNDAY, &known()), None, "{input}");
            let refused = refusal(input, SUNDAY, &known()).unwrap();
            assert!(refused.starts_with(GOAL_WANTED), "{input}: {refused}");
            unfinished_goal(input, SUNDAY, &known()).unwrap()
        };
        let run = of("goal Run 0..10 km");
        assert_eq!(
            run,
            fields! { "title": "Run", "measure": "run", "start": 0.0, "target": 10.0, "unit": "km" }
        );
        assert_eq!(text(&of("goal goal Learn to swim"), "title"), "Learn to swim");
        assert_eq!(text(&of("weight goal Learn to swim"), "title"), "Learn to swim");
        assert_eq!(text(&of("goal Выучить испанский 0..10"), "title"), "Выучить испанский");
        assert_eq!(text(&of("goal weight 78"), "measure"), "weight");
        assert_eq!(of("goal 0..10 km @2027-06-01").get("due"), Some(&json!("2027-06-01")));
        assert_eq!(of("goal"), Fields::new());
        assert_eq!(unfinished_goal("goal Spanish 0..500 words @2027-06-01", SUNDAY, &known()), None);
        assert_eq!(unfinished_goal("Call Anna", SUNDAY, &known()), None);
    }

    #[test]
    fn a_library_word_typed_after_a_ready_one_wins_and_a_bare_link_is_an_article() {
        let read = |input: &str| {
            let (kind, fields) = captured(input);
            (kind, text(&fields, "title").to_owned())
        };
        for (input, kind, title) in [
            ("book book Dune by Frank Herbert", CaptureKind::Book, "Dune"),
            ("book film Arrival", CaptureKind::Film, "Arrival"),
            ("film movie Arrival", CaptureKind::Film, "Arrival"),
            ("book article Deep work", CaptureKind::Article, "Deep work"),
            ("book Book of Sand", CaptureKind::Book, "Book of Sand"),
            ("book book of sand", CaptureKind::Book, "book of sand"),
            ("book Film Noir", CaptureKind::Book, "Film Noir"),
            ("book film", CaptureKind::Book, "film"),
            ("book paper towns", CaptureKind::Book, "paper towns"),
        ] {
            assert_eq!(read(input), (kind, title.to_owned()), "{input}");
        }
        let link = "https://doi.org/10.1/abc";
        let on_library = Target { day: Some(SUNDAY), is_about_library: true, ..Target::default() };
        for input in [format!("book {link}"), format!("book article {link}"), format!("film article {link}")]
        {
            let (kind, fields) = captured(&input);
            assert_eq!((kind, text(&fields, "link")), (CaptureKind::Article, link), "{input}");
        }
        assert_eq!(captured(&format!("film {link}")).0, CaptureKind::Film);
        assert_eq!(parse_into(link, &on_library, SUNDAY, &known()).unwrap().kind, CaptureKind::Article);
        assert_eq!(captured(link).0, CaptureKind::Task);
    }

    #[test]
    fn focus_time_is_linked_to_the_one_open_task_of_that_name() {
        let thing = |title: &str, reference: &str| KnownThing {
            title: title.to_owned(),
            subject: Subject::Entry(reference.to_owned()),
        };
        let known = Known {
            things: vec![
                thing("Write the report", "report"),
                thing("Call Anna", "one"),
                thing("Call Anna", "two"),
                KnownThing { title: "Read".to_owned(), subject: Subject::Habit("read".to_owned()) },
            ],
            ..known()
        };
        let told = |input: &str| {
            let (kind, fields) = captured_with(input, &known);
            assert_eq!(kind, CaptureKind::Focus, "{input}");
            let mut told: Vec<String> = Vec::new();
            for name in ["day", "time", "minutes", "entry", "habit", "note"] {
                told.extend(fields.get(name).map(|value| value.to_string().replace('"', "")));
            }
            told.join(" ")
        };
        assert_eq!(told("focus 45m write the report"), "2026-12-27 45 report");
        assert_eq!(told("focus 1h 30m Read @yesterday"), "2026-12-26 90 read");
        assert_eq!(told("Focus 45 min Call Anna yesterday"), "2026-12-26 45 Call Anna");
        assert_eq!(told("focus 9:00-9:50 Write the report @fri"), "2026-12-25 09:00 50 report");
        assert_eq!(told("focus 25m at 14:00 Sketches @12-20"), "2026-12-20 14:00 25 Sketches");
        assert_eq!(told("focus 25m 9:00 @01-15"), "2026-01-15 09:00 25");
        for input in ["focus on the report", "focus", "focus 45m Write the report tomorrow", "focus 3 things"]
        {
            assert_eq!(captured_with(input, &known).0, CaptureKind::Task, "{input}");
        }
        let said = |input: &str| parse(input, SUNDAY, &known).unwrap().told(SUNDAY);
        assert_eq!(said("focus 45m Read"), "Monk mode record: 45 min for your habit Read, today");
        assert_eq!(
            said("focus 45m Call Anna"),
            "Monk mode record: 45 min, Call Anna (no open task has this name), today"
        );
    }

    #[test]
    fn named_days_are_in_the_future() {
        assert_eq!(captured("Plan the week @mon").1["day"], "2026-12-28");
        assert_eq!(captured("Plan the week @sun").1["day"], "2027-01-03");
        assert_eq!(captured("Renew the domain @01-15").1["day"], "2027-01-15");
        assert_eq!(captured("Email me @work").1["text"], "Email me @work");
    }

    #[test]
    fn a_shown_day_is_used_for_plans_and_for_past_facts_unless_another_is_named() {
        let (friday, monday) = (date(2027, 1, 1), date(2026, 12, 21));
        let day_of = |input: &str, shown: Date| {
            let capture = parse_for(input, shown, SUNDAY, &known()).unwrap();
            let Change::Set { fields, .. } = capture.changes.last().unwrap() else { panic!("{input}") };
            fields["day"].as_str().unwrap().to_owned()
        };
        for input in ["Call Anna", "9:30 Dentist", "- An idea"] {
            assert_eq!(
                (day_of(input, friday), day_of(input, monday)),
                ("2027-01-01".into(), "2026-12-21".into())
            );
        }
        for input in ["coffee 4 usd", "weight 82", "+2500 usd salary"] {
            assert_eq!(
                (day_of(input, friday), day_of(input, monday)),
                ("2026-12-27".into(), "2026-12-21".into())
            );
        }
        for (typed, day) in [
            ("Call Anna friday", "2027-01-01"),
            ("Call Anna on friday", "2027-01-01"),
            ("Call Anna next friday", "2027-01-01"),
            ("Call Anna fri", "2027-01-01"),
            ("Call Anna 15 jan", "2027-01-15"),
            ("Call Anna jan 15", "2027-01-15"),
            ("Call Anna 15 jan 2028", "2028-01-15"),
            ("Call Anna monday 15:00", "2026-12-28"),
            ("Call Anna 15:00 monday", "2026-12-28"),
            ("Call Anna monday !2", "2026-12-28"),
            ("Позвонить Анне завтра", "2026-12-28"),
            ("Позвонить Анне сегодня", "2026-12-27"),
            ("Позвонить Анне в пятницу", "2027-01-01"),
            ("Позвонить Анне вт", "2026-12-29"),
        ] {
            assert_eq!(day_of(typed, monday), day, "{typed}");
        }
        for typed in
            ["Plan friday with Anna", "Friday", "Enjoy the sun", "Read about 15 jan events", "Buy sun cream"]
        {
            assert_eq!(day_of(typed, monday), monday.to_string(), "{typed}");
        }
        assert_eq!(day_of("Call Anna tomorrow", friday), "2026-12-28");
        assert_eq!(day_of("Call Anna @01-15", friday), "2027-01-15");
        assert_eq!(day_of("Birthday of Marta @02-29", friday), "2028-02-29");
        assert_eq!(day_of("Call Anna @02-30", friday), friday.to_string());
    }

    #[test]
    fn an_exclamation_mark_makes_a_task_the_top_one() {
        let (_, fields) = captured("! Ship it");
        assert_eq!((fields["top"].as_bool(), text(&fields, "text")), (Some(true), "Ship it"));
    }

    #[test]
    fn every_script_is_accepted_and_nothing_is_not() {
        assert_eq!(captured("Подзвонити мамі").0, CaptureKind::Task);
        assert_eq!(captured("– ідея").0, CaptureKind::Note);
        for input in ["", "   ", "!", "note "] {
            assert!(
                parse(input, SUNDAY, &Known::default()).is_none_or(|capture| capture.summary == "note"),
                "{input:?}"
            );
        }
    }

    #[test]
    fn expenses_remember_the_category_and_choose_the_account_by_currency() {
        let (_, fields) = captured_with("Coffee 4 usd", &known());
        assert_eq!((text(&fields, "category"), text(&fields, "account")), ("food", "card"));
        let (_, fields) = captured_with("Taxi 90 #transport @mono", &known());
        assert_eq!((text(&fields, "category"), text(&fields, "account")), ("transport", "mono"));
        assert_eq!((text(&fields, "currency"), text(&fields, "text")), ("UAH", "Taxi"));
        assert_eq!(captured_with("Read chapter 4", &known()).0, CaptureKind::Task);
    }

    #[test]
    fn a_plus_means_income_but_a_phone_number_does_not() {
        for input in ["+2500 usd salary", "salary +2500", "salary +$2500"] {
            let (kind, fields) = captured_with(input, &known());
            assert_eq!((kind, text(&fields, "amount")), (CaptureKind::Income, "2500"), "{input}");
            assert_eq!((text(&fields, "text"), text(&fields, "account")), ("salary", "card"), "{input}");
        }
        assert_eq!(captured("Call +380501234567").0, CaptureKind::Task);
        assert_eq!(captured("Call +1 555 1234 about rent").0, CaptureKind::Task);
    }

    #[test]
    fn a_balance_updates_a_known_account_or_opens_a_new_one() {
        let known = known();
        let changes = |input: &str| parse(input, SUNDAY, &known).unwrap().changes.len();
        assert_eq!(changes("balance mono 12,000"), 1);
        assert_eq!(captured_with("balance mono 12,000", &known).1["amount"], "12000");
        assert_eq!(changes("balance crypto wallet 300 usd"), 2);
        assert_eq!(captured_with("balance card -35.2", &known).1["amount"], "-35.2");
        assert_eq!(captured_with("balance the books", &known).0, CaptureKind::Task);
        assert_eq!(captured_with("balance mono 5 eur", &known).0, CaptureKind::Task);
    }

    #[test]
    fn transfers_name_two_accounts_and_may_exchange_money() {
        let (kind, fields) = captured_with("transfer 500 usd @card @savings", &known());
        assert_eq!(
            (kind, text(&fields, "account"), text(&fields, "to")),
            (CaptureKind::Transfer, "card", "savings")
        );
        let (_, fields) = captured_with("transfer 100 @card @mono 4100", &known());
        assert_eq!((text(&fields, "currency"), text(&fields, "received")), ("USD", "4100"));
    }

    #[test]
    fn goals_take_a_range_a_measure_or_become_a_percentage() {
        let (kind, fields) = captured("goal Learn Spanish 0..500 words @2027-06-01");
        assert_eq!((kind, text(&fields, "title")), (CaptureKind::Goal, "Learn Spanish"));
        assert_eq!((fields["target"].as_f64(), text(&fields, "unit")), (Some(500.0), "words"));
        let (_, fields) = captured_with("goal weight 78 @2027-03", &known());
        assert_eq!((fields["start"].as_f64(), text(&fields, "due")), (Some(84.0), "2027-03-31"));
        let (_, fields) = captured("goal Write a book @2027-06-01");
        assert_eq!((fields["target"].as_f64(), text(&fields, "unit")), (Some(100.0), "%"));
        assert_eq!(parse("goal planning with Ann", SUNDAY, &known()), None);
    }

    #[test]
    fn habits_take_a_frequency_and_a_cue() {
        let (_, fields) = captured("habit Train 3x, after work");
        assert_eq!((text(&fields, "title"), text(&fields, "cue")), ("Train", "after work"));
        assert_eq!(fields["per_week"], 3);
        assert_eq!(captured("habit Read").1["per_week"], 7);
    }

    #[test]
    fn a_habit_takes_an_amount_a_part_of_the_day_and_reminders() {
        for (line, told) in [
            ("habit Water 8 glasses, after waking up", "Water, 8 glasses, every day, after waking up"),
            ("habit Read 20 pages 5x", "Read, 20 pages, 5 times a week"),
            ("habit Read 20 pages 5 times a week", "Read, 20 pages, 5 times a week"),
            ("habit Read 20 pages, in bed", "Read, 20 pages, every day, in bed"),
            ("habit Stretch 10 min, in the morning", "Stretch, 10 min, every day, in the morning"),
            ("habit 8 glasses of water a day", "Water, 8 glasses, every day"),
            ("habit Water 2000 ml by 250", "Water, 2 000 ml by 250, every day"),
            ("habit Run 5km 3x", "Run, 5 km, 3 times a week"),
            ("habit Write 1h30m daily, evening", "Write, 90 min, every day, in the evening"),
            ("habit Drink 1,5 l", "Drink, 1.5 l, every day"),
            ("habit Stretch 3 times", "Stretch, 3 times, every day"),
            (
                "habit Pills, in the evening, with food, remind 21:00, 9:00",
                "Pills, every day, in the evening, with food, reminds at 09:00 and 21:00",
            ),
            ("habit Asleep by 23:00", "Asleep by 23:00, every day"),
            ("habit Practice 3D", "Practice 3D, every day"),
            ("habit 20 pages", "20 pages, every day"),
            ("habit Do 5", "Do 5, every day"),
            ("habit Train 3x,after work", "Train, 3 times a week, after work"),
        ] {
            assert_eq!(parse(line, SUNDAY, &Known::default()).unwrap().summary, told, "{line}");
        }
        let (_, fields) = captured("habit Water 8 glasses, in the morning, remind 9:00");
        assert_eq!((&fields["amount"], &fields["unit"]), (&json!(8), &json!("glasses")));
        assert_eq!((&fields["part_of_day"], &fields["remind"]), (&json!("morning"), &json!(["09:00"])));
        assert!(!fields.contains_key("portion") && !fields.contains_key("cue"));
    }

    #[test]
    fn days_that_matter_are_typed_with_the_word_for_them() {
        for (line, told) in [
            (
                "countdown Trip to Lisbon @05-12",
                "countdown: Trip to Lisbon in 136 days, Wednesday, 12 May 2027",
            ),
            ("countdown Exam tomorrow", "countdown: Exam tomorrow, Monday, 28 December 2026"),
            (
                "countdown Payday 01-10 every month remind 1d",
                "countdown: Payday in 14 days, Sunday, 10 January 2027, reminds 1 day before",
            ),
            ("birthday Anna 1996-04-03", "countdown: Anna turns 31 in 97 days, Saturday, 3 April 2027"),
            ("birthday Anna 3 April 1996", "countdown: Anna turns 31 in 97 days, Saturday, 3 April 2027"),
            ("birthday Anna @04-03", "countdown: Anna's birthday in 97 days, Saturday, 3 April 2027"),
            ("birthday Leo feb 29", "countdown: Leo's birthday in 63 days, Sunday, 28 February 2027"),
            (
                "anniversary Together 2021-10-20",
                "countdown: Together, 6 years in 297 days, Wednesday, 20 October 2027",
            ),
            (
                "since Quit smoking 2026-02-20",
                "countdown: Quit smoking: 310 days, 10 months, since 20 February 2026",
            ),
            ("since Moved in 02-20", "countdown: Moved in: 310 days, 10 months, since 20 February 2026"),
            ("since Quit sugar today", "countdown: Quit sugar: from today, since 27 December 2026"),
            ("since Quit sugar yesterday", "countdown: Quit sugar: 1 day, since 26 December 2026"),
            ("birthday present for Anna tomorrow", "task: birthday present for Anna, tomorrow"),
            ("birthday party @04-03", "task: birthday party, Saturday 3 April 2027"),
            ("since when is the shop closed", "task: since when is the shop closed, today"),
            ("countdown to launch", "task: countdown to launch, today"),
        ] {
            assert_eq!(parse(line, SUNDAY, &Known::default()).unwrap().told(SUNDAY), told, "{line}");
        }
        assert_eq!(text(&captured("birthday Anna @04-03").1, "day"), "04-03");
        assert_eq!(text(&captured("birthday Anna 1996-04-03").1, "day"), "1996-04-03");
    }

    #[test]
    fn progress_on_a_habit_is_typed_with_its_name_and_an_amount() {
        let habit = |title: &str, daily: Option<DailyAmount>| KnownHabit {
            reference: title.to_lowercase(),
            title: title.to_owned(),
            daily,
        };
        let habits = vec![
            habit("Water", Some(DailyAmount::new(8.0, "glasses", None))),
            habit("Stretch", Some(DailyAmount::new(30.0, "min", None))),
            habit("Train", None),
            habit("Read 20 pages", None),
        ];
        let known = Known { habits, ..Known::default() };
        for (line, told) in [
            ("did Water 3", "progress: Water, 3 glasses, today"),
            ("did water", "progress: Water, 1 glass, today"),
            ("did wat 2 glasses @yesterday", "progress: Water, 2 glasses, Saturday 26 December"),
            ("did Water all", "progress: Water, all of 8 glasses, today"),
            ("did Stretch 1h yesterday", "progress: Stretch, 60 min, Saturday 26 December"),
            ("did Stretch 10 min", "progress: Stretch, 10 min, today"),
            ("did train @fri", "progress: Train, done, Friday 25 December"),
            ("did read 20", "progress: Read 20 pages, done, today"),
            ("did Water 3 @tomorrow", "task: did Water 3, tomorrow"),
            ("did Laundry", "task: did Laundry, today"),
        ] {
            assert_eq!(parse(line, SUNDAY, &known).unwrap().told(SUNDAY), told, "{line}");
        }
        let changes = parse("did Water 3", SUNDAY, &known).unwrap().changes;
        let portion = fields! { "habit": "water", "day": SUNDAY, "amount": 3, "of": 8 };
        assert_eq!(changes, [Change::create("portion", portion)]);
    }

    #[test]
    fn money_plans_are_one_line_each() {
        let (_, fields) = captured("bill Rent 800 usd @01-05");
        assert_eq!((text(&fields, "every"), text(&fields, "next")), ("month", "2027-01-05"));
        assert_eq!(captured("bill Domain 12 yearly @03-01").1["every"], "year");
        assert_eq!(captured("budget eating-out 200").1["currency"], "USD");
        assert_eq!(captured("rate eur 1.08").1["to"], "USD");
        assert_eq!(captured("currency uah").0, CaptureKind::Setting);
        assert_eq!(captured_with("target weight 78", &known()).0, CaptureKind::Target);
    }

    #[test]
    fn tags_link_tasks_to_goals_and_stay_in_the_text_otherwise() {
        let (_, fields) = captured_with("Write the page #launch", &known());
        assert_eq!((text(&fields, "goal"), text(&fields, "text")), ("g1", "Write the page"));
        assert_eq!(captured_with("Fix issue #42", &known()).1["text"], "Fix issue #42");
        assert_eq!(captured("Renew the passport @2027-03").1["month"], "2027-03");
    }

    #[test]
    fn every_line_knows_what_the_lines_before_it_made() {
        let lines = [
            "list Work: To do, Waiting",
            "Write ~work/waiting",
            "Call ~work/later",
            "Send ~work/later",
            "balance spanish-bank 100 eur",
            "coffee 4 eur @spanish",
        ];
        let captures = parse_lines(lines, SUNDAY, Known::default()).captures;
        let changes: Vec<&Change> = captures.iter().flat_map(|capture| &capture.changes).collect();
        let sections = |change: &&Change| match change {
            Change::Set { kind, fields, .. } if kind == "list" => fields.get("sections").cloned(),
            _ => None,
        };
        let written: Vec<Value> = changes.iter().filter_map(sections).collect();
        assert_eq!(written, [json!(["To do", "Waiting"]), json!(["To do", "Waiting", "Later"])]);
        let last = captures.last().unwrap();
        assert!(
            matches!(&last.changes[..], [Change::Set { fields, .. }] if fields["account"] == "spanish-bank")
        );
        let read = parse_lines(["Call", " "], SUNDAY, Known::default());
        assert_eq!(
            (read.captures.len(), read.refused),
            (1, vec!["\" \" was not saved. The line is empty".to_owned()])
        );
    }

    #[test]
    fn a_birth_date_without_its_day_or_year_never_becomes_a_task() {
        let today = date(2026, 12, 27);
        let read = |line: &str| parse(line, today, &Known::default()).map(|capture| capture.kind);
        for line in
            ["born", "Born 1990", "born 31 may", "born May 31st", "born 31.13.1990", "born 2030-01-01"]
        {
            assert_eq!(read(line), None, "{line}");
            let read = parse_lines(["Buy milk", line], today, Known::default());
            assert_eq!(read.captures.len(), 1);
            assert_eq!(read.refused, [format!("\"{line}\" was not saved. {BIRTH_DATE_WANTED}")]);
        }
        for line in
            ["Born to run 2", "born in the USA 1984", "Born 3 kittens", "born 2 be wild", "born today"]
        {
            assert_eq!(read(line), Some(CaptureKind::Task), "{line}");
        }
        assert_eq!(read("born 31.05.1990"), Some(CaptureKind::Setting));
        assert_eq!(read("Born to run, a book for Anna"), Some(CaptureKind::Task));
        assert_eq!(read("Newborn 1990"), Some(CaptureKind::Task));
    }

    #[test]
    fn every_recipe_is_understood_as_what_it_promises() {
        for recipe in RECIPES {
            let example = recipe.example.replace("@01-05", "@2027-01-05").replace("@06-01", "@2027-06-01");
            let mut known = known();
            known.learn(&[crate::tasks::new_list("Work", &[])]);
            let kind = parse(&example, SUNDAY, &known).unwrap().kind.name();
            assert!(
                kind == recipe.makes || (kind, recipe.makes) == ("balance", "account"),
                "{example}: {kind}"
            );
        }
    }
}
