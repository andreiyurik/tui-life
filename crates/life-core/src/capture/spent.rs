use super::{
    Context, Known, Line, MOST_WORDS_BEFORE_CENTS, NUMBERED_PARTS, decimal, is_day_and_month,
    is_known_currency, spoken, task, with_symbol,
};
use crate::schema::{minutes_from_text, slug};
use rust_decimal::Decimal;

const SPENT: &[&str] = &[
    "spent",
    "paid",
    "потратил",
    "потратила",
    "потратили",
    "потрачено",
    "заплатил",
    "заплатила",
    "заплатили",
];
const LEADS_TO_WHAT: &[&str] = &["on", "for", "at", "in", "на", "за", "в"];
const MEALS: &[&str] = &[
    "lunch",
    "dinner",
    "breakfast",
    "brunch",
    "coffee",
    "cafe",
    "restaurant",
    "pizza",
    "sushi",
    "takeaway",
    "takeout",
    "snack",
    "snacks",
    "обед",
    "ужин",
    "завтрак",
    "кофе",
    "кафе",
    "ресторан",
    "пицца",
    "суши",
    "перекус",
];
const PROVISIONS: &[&str] = &[
    "groceries",
    "grocery",
    "supermarket",
    "food",
    "bread",
    "milk",
    "продукты",
    "супермаркет",
    "еда",
    "хлеб",
    "молоко",
];
const OFTEN_PAID: &[&str] = &[
    "groceries",
    "supermarket",
    "taxi",
    "uber",
    "parking",
    "fuel",
    "petrol",
    "haircut",
    "pharmacy",
    "продукты",
    "супермаркет",
    "такси",
    "метро",
    "проезд",
    "бензин",
    "парковка",
    "стрижка",
    "аптека",
];
const PLACES_TO_EAT: &[&str] =
    &["eating-out", "restaurants", "restaurant", "cafes", "cafe", "кафе", "рестораны"];
const FOOD: &[&str] = &["food", "groceries", "еда", "продукты"];
const THINGS_TO_DO: &[&str] = &[
    "add", "answer", "ate", "book", "bought", "buy", "call", "called", "check", "clean", "close", "cook",
    "count", "did", "do", "drank", "drink", "eat", "finish", "fix", "get", "go", "learn", "learned", "lift",
    "make", "meet", "met", "open", "order", "pay", "plan", "play", "practice", "print", "ran", "read",
    "review", "run", "send", "sent", "sleep", "slept", "solve", "start", "study", "swam", "swim", "take",
    "talk", "train", "try", "visit", "wake", "walk", "walked", "watch", "watched", "woke", "work", "worked",
    "write", "wrote",
];
const RUSSIAN_ENDINGS_OF_VERBS: &[&str] =
    &["ть", "ться", "ти", "тись", "чь", "ал", "ил", "ел", "ала", "ила", "ела"];
const COUNTED_IN: &[&str] = &[
    "kg",
    "lb",
    "lbs",
    "g",
    "km",
    "cm",
    "mm",
    "m",
    "%",
    "days",
    "nights",
    "weeks",
    "кг",
    "г",
    "км",
    "дней",
    "дня",
    "час",
    "часа",
    "часов",
    "мин",
    "минут",
    "минуты",
];
const LATEST_HOUR: u32 = 24;

pub(super) struct Spent {
    pub text: String,
    pub amount: Decimal,
    pub currency: Option<String>,
}

fn is_one_of(words: &[&str], wanted: &[&str]) -> bool {
    words.iter().any(|word| wanted.contains(&word.to_lowercase().as_str()))
}

pub(super) fn is_a_thing_to_do(word: &str) -> bool {
    let word = word.to_lowercase();
    THINGS_TO_DO.contains(&word.as_str())
        || RUSSIAN_ENDINGS_OF_VERBS.iter().any(|ending| word.ends_with(ending))
}

pub(super) fn usual_budget(text: &str, known: &Known) -> Option<String> {
    let words: Vec<&str> = text.split(' ').collect();
    let first_known = |names: &[&str]| {
        names.iter().find(|name| known.categories.contains_key(**name)).map(|name| (*name).to_owned())
    };
    match () {
        () if is_one_of(&words, MEALS) => first_known(PLACES_TO_EAT).or_else(|| first_known(FOOD)),
        () if is_one_of(&words, PROVISIONS) => first_known(FOOD),
        () => None,
    }
}

fn after_a_word_for_spending(words: &[&str], context: Context<'_>) -> Option<Spent> {
    let (first, rest) = words.split_first()?;
    let is_said = SPENT.contains(&first.to_lowercase().as_str());
    let (typed, rest) = match first.strip_prefix(['-', '−']) {
        Some(typed) => (typed, rest),
        None if is_said => {
            let (typed, rest) = rest.split_first()?;
            (*typed, rest)
        }
        None => return None,
    };
    let (amount, symbol) = match with_symbol(typed) {
        Some((amount, code)) => (amount, Some(code)),
        None => (decimal(typed)?, None),
    };
    let code = rest.first().filter(|word| symbol.is_none() && is_known_currency(word));
    let rest = &rest[usize::from(code.is_some())..];
    let next = rest.first().copied().unwrap_or_default();
    let is_led = LEADS_TO_WHAT.contains(&next.to_lowercase().as_str());
    if spoken::is_a_part_of_a_number(next) {
        return None;
    }
    let is_a_length = minutes_from_text(&format!("1{next}")).is_some() || is_one_of(&[next], COUNTED_IN);
    if !next.is_empty() && !is_led && is_a_length {
        return None;
    }
    let text = &rest[usize::from(is_led)..];
    let is_clear = !is_said
        || is_led
        || code.is_some()
        || symbol.is_some()
        || text.is_empty()
        || is_usually_paid(text, context);
    let text = if text.is_empty() { "Expense".to_owned() } else { text.join(" ") };
    let currency = symbol.or_else(|| code.map(|code| code.to_uppercase()));
    is_clear.then_some(Spent { text, amount, currency })
}

fn is_usually_paid(text: &[&str], context: Context<'_>) -> bool {
    let name = text.join(" ");
    let is_known =
        context.known.categories.contains_key(&slug(&name)) || context.known.was_used_for_money(&name);
    is_known || (text.len() <= MOST_WORDS_BEFORE_CENTS && is_one_of(text, &[MEALS, OFTEN_PAID].concat()))
}

fn name_and_number(line: &Line<'_>, words: &[&str], context: Context<'_>) -> Option<Spent> {
    let (last, text) = words.split_last().filter(|(_, text)| !text.is_empty())?;
    let amount = decimal(last).filter(|_| !is_day_and_month(last))?;
    if spoken::is_a_part_of_a_number(text[text.len() - 1]) {
        return None;
    }
    let name = text.join(" ");
    let known = context.known;
    let is_known = known.categories.contains_key(&slug(&name))
        || known.was_used_for_money(&name)
        || line.category().is_some_and(|tag| known.categories.contains_key(&tag));
    let is_doubtful = text.len() > MOST_WORDS_BEFORE_CENTS
        || is_one_of(&text[text.len() - 1..], NUMBERED_PARTS)
        || is_a_thing_to_do(text[0]);
    let is_spent = match line.day {
        _ if is_known => true,
        _ if is_doubtful => false,
        Some(day) if day < context.today => true,
        Some(day) if day == context.today => {
            is_usually_paid(text, context) || amount > Decimal::from(LATEST_HOUR)
        }
        _ => false,
    };
    is_spent.then_some(Spent { text: name, amount, currency: None })
}

pub(super) fn without_a_currency(line: &Line<'_>, context: Context<'_>) -> Option<Spent> {
    if context.parent.is_some() || task::carries_a_plan(line, context, true) {
        return None;
    }
    let words = line.without_tag();
    if words.iter().any(|word| spoken::is_a_currency_in_words(word)) {
        return None;
    }
    after_a_word_for_spending(&words, context).or_else(|| name_and_number(line, &words, context))
}
