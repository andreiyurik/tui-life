use super::spoken::is_a_currency_in_words;
use super::{
    Capture, CaptureKind, Known, SYMBOLS, Target, is_known_currency, parse_for, parse_into, recipe_for,
};
use crate::event::Change;
use crate::fields;
use jiff::civil::Date;

const ASKING: &[&str] = &[
    "add",
    "arrange",
    "ask",
    "can",
    "cancel",
    "change",
    "check",
    "compare",
    "could",
    "count",
    "create",
    "delete",
    "describe",
    "did",
    "do",
    "does",
    "drop",
    "explain",
    "find",
    "give",
    "has",
    "have",
    "help",
    "how",
    "is",
    "list",
    "make",
    "mark",
    "move",
    "open",
    "plan",
    "please",
    "postpone",
    "put",
    "remind",
    "remove",
    "rename",
    "replace",
    "reschedule",
    "set",
    "shift",
    "should",
    "show",
    "sort",
    "split",
    "suggest",
    "sum",
    "summarize",
    "summarise",
    "swap",
    "take",
    "tell",
    "turn",
    "undo",
    "was",
    "were",
    "what",
    "when",
    "where",
    "which",
    "who",
    "whose",
    "why",
    "will",
    "would",
    "добавь",
    "дай",
    "есть",
    "запиши",
    "зачем",
    "измени",
    "как",
    "какая",
    "какие",
    "какой",
    "какую",
    "когда",
    "кто",
    "куда",
    "можешь",
    "найди",
    "напомни",
    "отложи",
    "отмени",
    "открой",
    "отметь",
    "переименуй",
    "перенеси",
    "покажи",
    "помоги",
    "поменяй",
    "посчитай",
    "почему",
    "поставь",
    "предложи",
    "придумай",
    "разбей",
    "расскажи",
    "сделай",
    "скажи",
    "сколько",
    "создай",
    "составь",
    "спланируй",
    "сравни",
    "убери",
    "удали",
    "что",
    "чем",
];
const NOT_A_TITLE: &[&str] = &["a", "an", "the", "my", "our", "for", "me", "us", "it", "at"];
const TELLING: &[&str] = &[
    "about",
    "actually",
    "almost",
    "also",
    "although",
    "am",
    "and",
    "another",
    "are",
    "as",
    "be",
    "because",
    "been",
    "before",
    "borrow",
    "borrowed",
    "but",
    "cost",
    "costs",
    "debt",
    "debts",
    "didnt",
    "doesnt",
    "dont",
    "cant",
    "wont",
    "each",
    "else",
    "every",
    "except",
    "forget",
    "forgot",
    "gave",
    "get",
    "gets",
    "gone",
    "got",
    "had",
    "he",
    "her",
    "hers",
    "him",
    "his",
    "i",
    "if",
    "instead",
    "it",
    "its",
    "just",
    "lend",
    "lent",
    "less",
    "let",
    "loan",
    "lost",
    "maybe",
    "me",
    "mine",
    "more",
    "must",
    "my",
    "need",
    "needs",
    "neither",
    "never",
    "no",
    "nobody",
    "none",
    "nor",
    "not",
    "nothing",
    "or",
    "our",
    "ours",
    "owe",
    "owed",
    "owes",
    "owing",
    "paid",
    "pay",
    "pays",
    "perhaps",
    "plus",
    "received",
    "refund",
    "refunded",
    "return",
    "returned",
    "said",
    "same",
    "save",
    "says",
    "sent",
    "she",
    "since",
    "so",
    "spend",
    "spent",
    "stop",
    "than",
    "that",
    "their",
    "them",
    "then",
    "there",
    "these",
    "they",
    "think",
    "this",
    "those",
    "though",
    "unless",
    "until",
    "us",
    "versus",
    "vs",
    "want",
    "wanted",
    "wants",
    "we",
    "while",
    "without",
    "won",
    "wrong",
    "yet",
    "you",
    "your",
    "а",
    "без",
    "был",
    "была",
    "были",
    "было",
    "быть",
    "вам",
    "вас",
    "весь",
    "вместо",
    "вы",
    "должен",
    "должна",
    "должны",
    "долг",
    "долги",
    "его",
    "ее",
    "если",
    "ей",
    "ему",
    "ещё",
    "еще",
    "её",
    "забудь",
    "забыл",
    "забыла",
    "и",
    "или",
    "им",
    "их",
    "каждый",
    "купил",
    "купила",
    "либо",
    "мне",
    "моя",
    "мой",
    "мои",
    "мы",
    "надо",
    "нам",
    "нас",
    "не",
    "нельзя",
    "нет",
    "ни",
    "никогда",
    "ничего",
    "но",
    "нужно",
    "он",
    "она",
    "они",
    "плюс",
    "пока",
    "потом",
    "потому",
    "почти",
    "при",
    "себе",
    "так",
    "также",
    "там",
    "тебе",
    "то",
    "тоже",
    "только",
    "ты",
    "у",
    "уже",
    "хватит",
    "хочу",
    "чтобы",
    "это",
    "этот",
    "я",
    "skip",
    "skipped",
    "skipping",
    "ignore",
    "ignored",
    "ignoring",
    "mistake",
    "mistakenly",
    "regret",
    "regretted",
    "wrongly",
    "reimburse",
    "reimbursed",
    "repay",
    "repaid",
    "payback",
    "transfer",
    "transferred",
    "transferring",
    "receive",
    "зря",
];
const TELLING_BEGINS: &[&str] = &[
    "вернул",
    "верни",
    "взял",
    "возвра",
    "дал",
    "занял",
    "заняла",
    "заплат",
    "должн",
    "одолж",
    "оплат",
    "отдал",
    "отдать",
    "перевел",
    "перевёл",
    "плачу",
    "получил",
    "потерял",
    "потрат",
    "прислал",
    "спиши",
    "стоил",
    "стоит",
    "сохран",
    "пропус",
    "пропущ",
    "игнор",
    "ошиб",
    "ошибоч",
    "жале",
    "жаль",
    "вернут",
    "вернё",
    "верне",
    "отдаю",
    "скинул",
    "скинь",
    "скинут",
    "скину",
    "перевод",
    "перевест",
    "переведи",
    "переслал",
    "получен",
    "получу",
    "получи",
    "присла",
    "пришл",
];
const EVERY: &[&str] = &["every", "each", "каждый", "каждую", "каждое", "каждые"];
const REMIND: &[&str] = &["remind", "напомни", "напомнить"];
const JOINS: &[char] = &['?', ';', '+', '@', '&', '|', '=', '(', ')', '[', ']', '{', '}', '"', '«', '»', '…'];
const MOST_WORDS: usize = 12;

pub fn without_the_last_dot(text: &str) -> &str {
    let text = text.trim_end();
    text.strip_suffix('.').filter(|rest| !rest.ends_with('.')).unwrap_or(text)
}

pub fn task_as_written(words: &str, day: Date) -> Capture {
    let change =
        Change::create("entry", fields! { "type": "task", "text": words, "state": "open", "day": day });
    Capture::one(CaptureKind::Task, words.to_owned(), Some(day), change)
}

pub fn understood_alone(text: &str, today: Date, known: &Known) -> Option<Capture> {
    let text = text.trim();
    let words = words_of(text);
    if !is_one_plain_line(&words, text) {
        return None;
    }
    let capture = parse_into(text, &Target::default(), today, known)?;
    let is_simple = capture.alarm.is_none() && !capture.repeats;
    (is_simple && is_sure(&capture, &words, text, capture.when.is_some())).then_some(capture)
}

pub fn understood_where_all_is_shown(
    text: &str,
    planned: Date,
    today: Date,
    known: &Known,
) -> Option<Capture> {
    let text = text.trim();
    if let Some(capture) = understood_alone(text, today, known).filter(|_| planned == today) {
        return Some(capture);
    }
    let capture = parse_for(text, planned, today, known)?;
    if is_made_by_its_own_word(&capture, text) {
        return Some(capture);
    }
    let without_days: Vec<&str> = text.split(' ').filter(|word| !word.starts_with('@')).collect();
    let words = words_of(text);
    let is_read = |word: &String| is_a_part_of(&capture, word);
    let unread: Vec<String> = words.iter().filter(|word| !is_read(word)).cloned().collect();
    let has_a_day =
        || parse_into(text, &Target::default(), today, known).is_some_and(|said| said.when.is_some());
    let is_understood = is_one_plain_line(&unread, &without_days.join(" "))
        && !capture.changes.iter().filter_map(name_of).any(|name| name.contains('@'))
        && is_sure(&capture, &words, text, planned != today || has_a_day());
    is_understood.then_some(capture)
}

fn words_of(text: &str) -> Vec<String> {
    text.split_whitespace().map(bare).collect()
}

fn is_one_plain_line(words: &[String], text: &str) -> bool {
    !words.is_empty()
        && words.len() <= MOST_WORDS
        && !holds_several(text)
        && !words.iter().any(|word| tells(word))
}

fn is_a_part_of(capture: &Capture, word: &str) -> bool {
    let reminds = || {
        capture.changes.iter().any(|change| match change {
            Change::Set { fields, .. } => fields.get("remind").is_some_and(|remind| !remind.is_null()),
            _ => false,
        })
    };
    (EVERY.contains(&word) && capture.repeats) || (REMIND.contains(&word) && reminds())
}

fn is_made_by_its_own_word(capture: &Capture, text: &str) -> bool {
    let is_asked = text.contains('?');
    match capture.kind {
        CaptureKind::Note => !is_asked,
        CaptureKind::Article => text.contains("://"),
        CaptureKind::Task
        | CaptureKind::Event
        | CaptureKind::Expense
        | CaptureKind::Income
        | CaptureKind::Measure
        | CaptureKind::Book
        | CaptureKind::Film => false,
        _ => !is_asked && text.split_whitespace().count() > 1 && recipe_for(text).is_some(),
    }
}

fn bare(word: &str) -> String {
    let word = word.to_lowercase().replace('’', "'");
    word.trim_matches(|letter: char| !letter.is_alphanumeric()).to_owned()
}

fn holds_several(text: &str) -> bool {
    let after_a_sign_of_income = text.strip_prefix('+').unwrap_or(text);
    let letters: Vec<char> = after_a_sign_of_income.chars().collect();
    let is_digit = |at: Option<usize>| at.and_then(|at| letters.get(at)).is_some_and(char::is_ascii_digit);
    letters.iter().enumerate().any(|(at, letter)| match letter {
        ',' | '.' | ':' | '/' => !(is_digit(at.checked_sub(1)) && is_digit(Some(at + 1))),
        '-' | '–' | '—' | '−' => letters.get(at + 1).is_none_or(|next| next.is_whitespace()),
        letter => letter.is_control() || JOINS.contains(letter),
    })
}

fn tells(word: &str) -> bool {
    let (begin, end) = word.split_once('\'').unwrap_or((word, ""));
    let is_listed = [ASKING, TELLING].iter().any(|list| list.contains(&begin));
    let is_drawn_together = ["t", "m", "re", "ve", "ll", "d"].contains(&end);
    is_listed || is_drawn_together || TELLING_BEGINS.iter().any(|told| word.starts_with(told))
}

fn is_sure(capture: &Capture, words: &[String], text: &str, has_a_day: bool) -> bool {
    let follows = |known: &[&str]| words.get(1).is_some_and(|word| known.contains(&word.as_str()));
    if capture.changes.is_empty() {
        return false;
    }
    match capture.kind {
        CaptureKind::Task | CaptureKind::Event => {
            is_one_entry(&capture.changes) && (has_a_day || has_signs(capture, text)) && !names_money(text)
        }
        CaptureKind::Expense | CaptureKind::Income => {
            capture.changes.len() == 1 && capture.changes.iter().all(is_named_without_a_number)
        }
        CaptureKind::Measure | CaptureKind::Progress => says_everything_once(words),
        CaptureKind::Book | CaptureKind::Film | CaptureKind::Article => {
            capture.changes.len() == 1 && words.len() > 1 && !follows(NOT_A_TITLE) && capture.when.is_none()
        }
        _ => false,
    }
}

fn is_named_without_a_number(change: &Change) -> bool {
    name_of(change).is_some_and(|name| !name.is_empty() && !name.contains(|letter: char| letter.is_numeric()))
}

fn name_of(change: &Change) -> Option<&str> {
    let Change::Set { fields, .. } = change else { return None };
    fields.get("text").and_then(|text| text.as_str())
}

fn names_money(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    let is_a_number = |word: &str| word.starts_with(|letter: char| letter.is_ascii_digit());
    let is_next_to_its_currency = words.windows(2).any(|pair| {
        (is_a_number(pair[0]) && is_money(pair[1])) || (is_a_number(pair[1]) && is_money(pair[0]))
    });
    is_next_to_its_currency || SYMBOLS.iter().any(|(symbol, _)| text.contains(*symbol))
}

fn is_money(word: &str) -> bool {
    is_known_currency(word) || is_a_currency_in_words(word)
}

fn says_everything_once(words: &[String]) -> bool {
    let names: Vec<&String> =
        words.iter().filter(|word| word.contains(|letter: char| letter.is_alphabetic())).collect();
    names.iter().enumerate().all(|(at, name)| !names[..at].contains(name))
}

fn is_one_entry(changes: &[Change]) -> bool {
    let is_entry = |change: &&Change| matches!(change, Change::Set { kind, .. } if kind == "entry");
    changes.iter().filter(is_entry).count() == 1
}

fn has_signs(capture: &Capture, text: &str) -> bool {
    let is_marked = text.split_whitespace().any(|word| word.len() > 1 && word.starts_with(['~', '#']));
    let has_hour = capture.changes.iter().any(|change| match change {
        Change::Set { fields, .. } => fields.get("time").is_some_and(|time| !time.is_null()),
        _ => false,
    });
    is_marked || has_hour
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    fn read(text: &str) -> Option<CaptureKind> {
        let known = Known { categories: [("food".to_owned(), 3)].into(), ..Known::default() };
        understood_alone(text, date(2026, 12, 27), &known).map(|capture| capture.kind)
    }

    #[test]
    fn a_plain_line_with_a_sum_a_measure_or_a_day_needs_no_assistant() {
        let mut wrong = Vec::new();
        for (text, kind) in [
            ("coffee 4.50 usd", CaptureKind::Expense),
            ("кофе 4.50 usd", CaptureKind::Expense),
            ("Lunch with Marta 24 usd", CaptureKind::Expense),
            ("McDonald's 12.40 usd yesterday", CaptureKind::Expense),
            ("weight 82 fat 20", CaptureKind::Measure),
            ("bp 124/79", CaptureKind::Measure),
            ("weight 82.4", CaptureKind::Measure),
            ("book Dune", CaptureKind::Book),
            ("Call Anna tomorrow", CaptureKind::Task),
            ("Позвонить Анне завтра", CaptureKind::Task),
            ("Buy film #shopping", CaptureKind::Task),
            ("Fix the door ~home", CaptureKind::Task),
        ] {
            wrong.extend((read(text) != Some(kind)).then(|| (text, read(text))));
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn everything_that_asks_tells_or_holds_two_things_goes_to_the_assistant() {
        let mut wrong = Vec::new();
        for text in [
            "",
            "Call Anna",
            "Move the dentist to Friday",
            "Перенеси зубного на пятницу",
            "What do I do tomorrow",
            "call Anna tomorrow?",
            "delete coffee 4 usd",
            "coffee 4 usd and move the dentist to Friday",
            "Кофе 4 usd, перенеси зубного на пятницу",
            "Call Anna tomorrow, then move the dentist",
            "Lunch with Marta was 24 usd",
            "Call Anna and Marta tomorrow",
            "don't save coffee 4 usd",
            "don’t save coffee 4 usd",
            "dont save coffee 4 usd",
            "not coffee 4 usd",
            "no coffee 4 usd",
            "never call Anna tomorrow",
            "не записывай кофе 4 usd",
            "Не звонить Анне завтра",
            "кофе не 4 usd",
            "I owe Marta 20 usd",
            "Marta owes me 20 usd",
            "Marta gave me 20 usd",
            "lent Marta 20 usd",
            "Я должен Марте 20 usd",
            "Одолжил Марте 20 usd",
            "Марта вернула 20 usd",
            "coffee 4 usd; taxi 5 usd",
            "coffee 4 usd;taxi 5 usd",
            "coffee 4 usd,taxi 5 usd",
            "coffee 4 usd, taxi 5 usd",
            "coffee 4 usd + tea 3 usd",
            "coffee 4 usd+tea 3 usd",
            "coffee 4 usd taxi 5 usd",
            "coffee 4 usd - tea 3 usd",
            "coffee 4 usd / tea 3 usd",
            "coffee 4 usd. tea 3 usd",
            "Call Anna tomorrow; Buy milk",
            "Anna 20 usd #calls ~home tomorrow because of the cake",
            "skip coffee 4 usd",
            "ignore coffee 4 usd",
            "regret coffee 4 usd",
            "пропустить кофе 4 usd",
            "ошибочно кофе 4 usd",
            "зря кофе 4 usd",
            "reimburse Anna 20 usd",
            "refund Anna 20 usd",
            "вернуть Марте 20 usd",
            "transfer Anna 20 usd",
            "скинул Пете 500 rub",
            "перевод Ане 1000 rub",
            "received 500 usd",
            "Петя скинул 500 rub",
            "получила 500 rub",
            "weight 82 or 83",
            "weight 82 weight 83",
            "weight 82 83",
            "weight 82 usd 3",
            "pressure 184/100",
            "book a table for Friday",
            "book the dentist",
            "Remind me to call Anna tomorrow",
            "Call Anna tomorrow\nBuy milk tomorrow",
            "Talk with @Anna tomorrow",
            "I am tired of it and would like to sleep more, so let us plan less tomorrow",
        ] {
            wrong.extend(read(text).map(|kind| (text, kind)));
        }
        assert!(wrong.is_empty(), "{wrong:?}");
    }

    #[test]
    fn where_all_is_shown_the_lines_of_life_itself_are_understood_too_and_two_things_never_are() {
        let today = date(2026, 12, 27);
        let known = Known { categories: [("food".to_owned(), 3)].into(), ..Known::default() };
        let read = |text: &str, planned| {
            understood_where_all_is_shown(text, planned, today, &known).map(|capture| capture.kind)
        };
        let of_known_things = ["did", "decision:", "fact:", "transfer"];
        let mut wrong: Vec<(&str, Option<CaptureKind>)> = Vec::new();
        for recipe in super::super::RECIPES {
            let is_of_known_things = of_known_things.contains(&recipe.word);
            let kind = read(recipe.example, today);
            wrong.extend((kind.is_none() && !is_of_known_things).then_some((recipe.example, kind)));
        }
        for text in [
            "spent 20 on lunch and 5 on the bus",
            "lunch 20 usd and bus 5 usd",
            "lunch 20 usd bus 5 usd",
            "did not buy the coffee 4.50",
            "how much did I spend this week?",
            "move my dentist to Friday and remind me to pay rent",
            "remind me to pay rent tomorrow",
            "every man for himself tomorrow",
            "goal for today?",
            "Call Anna tomorrow\nBuy milk tomorrow",
            "Buy milk",
        ] {
            wrong.extend(read(text, today).map(|kind| (text, Some(kind))));
        }
        assert!(wrong.is_empty(), "{wrong:?}");
        assert_eq!(read("Buy milk", date(2026, 12, 29)), Some(CaptureKind::Task));
    }
}
