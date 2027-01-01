use super::hour::{self, is_before_a_time};
use super::spent::is_a_thing_to_do;
use super::task::span;
use super::{Capture, CaptureKind, Context, capitalized, decimal};
use crate::day_words::{self, DayInWords};
use crate::event::Change;
use jiff::civil::Date;

pub(super) type Reader = fn(&str, Context<'_>) -> Option<Capture>;

const ENDS_OF_A_SENTENCE: [char; 4] = ['.', '?', '!', '…'];
const SHORTENED: [&str; 22] = [
    "dr", "mr", "mrs", "ms", "prof", "st", "jr", "sr", "vs", "etc", "inc", "ltd", "co", "vol", "approx",
    "ул", "др", "пр", "им", "стр", "ред", "гл",
];
const LONGEST_PART_OF_INITIALS: usize = 2;
const HOURS: [(&str, u32); 24] = [
    ("one", 1),
    ("two", 2),
    ("three", 3),
    ("four", 4),
    ("five", 5),
    ("six", 6),
    ("seven", 7),
    ("eight", 8),
    ("nine", 9),
    ("ten", 10),
    ("eleven", 11),
    ("twelve", 12),
    ("час", 1),
    ("два", 2),
    ("три", 3),
    ("четыре", 4),
    ("пять", 5),
    ("шесть", 6),
    ("семь", 7),
    ("восемь", 8),
    ("девять", 9),
    ("десять", 10),
    ("одиннадцать", 11),
    ("двенадцать", 12),
];
const MINUTES_AFTER_AN_HOUR: [&str; 20] = [
    "oh",
    "five",
    "ten",
    "fifteen",
    "twenty",
    "twenty-five",
    "thirty",
    "thirty-five",
    "forty",
    "forty-five",
    "fifty",
    "fifty-five",
    "пять",
    "десять",
    "пятнадцать",
    "двадцать",
    "тридцать",
    "сорок",
    "пятьдесят",
    "ноль",
];
const AN_HOUR_OR_PER_HOUR: &str = "час";
const TAKES_AT_ITSELF: [&str; 8] = ["look", "looking", "aim", "good", "bad", "stare", "laugh", "shoot"];
const DOLLARS: &str = "USD";
const ALSO_CALLED_DOLLARS: [&str; 5] = ["CAD", "AUD", "NZD", "SGD", "HKD"];
const CURRENCIES_IN_WORDS: [(&str, &[&str]); 11] = [
    (DOLLARS, &["dollar", "dollars", "доллар", "доллара", "долларов"]),
    ("EUR", &["euro", "euros", "евро"]),
    ("UAH", &["hryvnia", "hryvnias", "гривна", "гривны", "гривен"]),
    ("PLN", &["zloty", "zlotys", "злотый", "злотых"]),
    ("RUB", &["ruble", "rubles", "rouble", "roubles", "рубль", "рубля", "рублей", "руб"]),
    ("JPY", &["yen", "иена", "иены", "иен"]),
    ("CNY", &["yuan", "юань", "юаня", "юаней"]),
    ("KZT", &["tenge", "тенге"]),
    ("GEL", &["lari", "лари"]),
    ("ILS", &["shekel", "shekels", "шекель", "шекеля", "шекелей"]),
    ("HUF", &["forint", "forints", "форинт", "форинта", "форинтов"]),
];
const MOST_WORDS_OF_A_PURCHASE: usize = 4;
const NOT_A_PURCHASE: [&str; 50] = [
    "about",
    "ask",
    "borrow",
    "bring",
    "change",
    "charge",
    "collect",
    "cost",
    "costs",
    "donate",
    "earn",
    "exchange",
    "find",
    "for",
    "give",
    "i",
    "invoice",
    "is",
    "lend",
    "less",
    "me",
    "more",
    "need",
    "needs",
    "over",
    "owe",
    "owes",
    "raise",
    "return",
    "save",
    "than",
    "to",
    "transfer",
    "under",
    "was",
    "win",
    "withdraw",
    "worth",
    "you",
    "больше",
    "должен",
    "должна",
    "дороже",
    "за",
    "меньше",
    "мне",
    "на",
    "по",
    "стоит",
    "у",
];
const CLEAR_DAYS: [&str; 5] = ["today", "tomorrow", "сегодня", "завтра", "послезавтра"];
const LEADS_A_DAY: [&str; 7] = ["on", "в", "во", "in", "через", "day", "the"];
const GOES_ON_AFTER_A_DAY: [&str; 30] = [
    "never",
    "is",
    "was",
    "will",
    "has",
    "isn't",
    "with",
    "and",
    "or",
    "of",
    "in",
    "until",
    "не",
    "и",
    "или",
    "с",
    "со",
    "morning",
    "afternoon",
    "evening",
    "night",
    "nights",
    "утром",
    "днём",
    "днем",
    "вечером",
    "ночью",
    "утра",
    "вечера",
    "ночи",
];

pub(super) fn as_typed(said: &str, context: Context<'_>, read: Reader) -> String {
    let mut line = without_the_final_stop(said).to_owned();
    let steps =
        [with_the_day_at_the_end, with_hours_in_digits, with_codes_of_currencies, without_loose_commas];
    for step in steps {
        if let Some(clearer) = step(&line, context, read) {
            line = clearer;
        }
    }
    line
}

pub(super) fn without_the_final_stop(said: &str) -> &str {
    let Some(line) = said.trim_end().strip_suffix('.') else { return said };
    let mut words: Vec<&str> = line.split_whitespace().collect();
    let Some(last) = words.pop() else { return said };
    let is_one_sentence = words
        .iter()
        .all(|word| !word.ends_with(ENDS_OF_A_SENTENCE) || is_shortened(word.trim_end_matches('.')));
    let keeps_it = last.ends_with(ENDS_OF_A_SENTENCE) || last.contains("://") || is_shortened(last);
    if is_one_sentence && !keeps_it { line } else { said }
}

fn is_shortened(word: &str) -> bool {
    let word = word.trim_start_matches(|letter: char| !letter.is_alphanumeric()).to_lowercase();
    let mut parts = word.split('.');
    let is_initials = parts.all(|part| {
        part.chars().all(char::is_alphabetic)
            && (1..=LONGEST_PART_OF_INITIALS).contains(&part.chars().count())
    });
    let is_one_letter = word.chars().count() == 1;
    SHORTENED.contains(&word.as_str()) || (is_initials && (is_one_letter || word.contains('.')))
}

fn title_of(capture: &Capture) -> Option<&str> {
    let Some(Change::Set { fields, .. }) = capture.changes.last() else { return None };
    fields.get("text").and_then(|text| text.as_str())
}

fn bare(word: &str) -> String {
    word.trim_end_matches(',').to_lowercase()
}

fn keeps_the_words_of(title: &str, said: &[&str]) -> bool {
    let mut said = said.iter();
    title.split(' ').all(|word| said.any(|other| bare(other) == bare(word)))
}

fn says_less(clearer: &Capture, before: Option<&Capture>, said: &[&str]) -> bool {
    let (Some(title), Some(before)) = (title_of(clearer), before.and_then(title_of)) else { return false };
    title.split(' ').count() < before.split(' ').count() && keeps_the_words_of(title, said)
}

fn hour_in_digits(words: &[&str], at: usize) -> Option<String> {
    let (said, before) = (bare(words.get(at)?), words.get(at.checked_sub(1)?)?);
    let (_, hour) = HOURS.iter().find(|(name, _)| *name == said)?;
    let further_before = at.checked_sub(2).map(|at| bare(words[at]));
    let belongs_to_the_word = match further_before.as_deref() {
        Some(word) if said == AN_HOUR_OR_PER_HOUR => !CLEAR_DAYS.contains(&word),
        Some(word) => TAKES_AT_ITSELF.contains(&word),
        None => false,
    };
    let has_minutes =
        words.get(at + 1).is_some_and(|next| MINUTES_AFTER_AN_HOUR.contains(&bare(next).as_str()));
    let comma = if words[at].ends_with(',') { "," } else { "" };
    (!has_minutes && is_before_a_time(before) && !belongs_to_the_word).then(|| format!("{hour}{comma}"))
}

fn with_hours_in_digits(line: &str, context: Context<'_>, read: Reader) -> Option<String> {
    let words: Vec<&str> = line.split(' ').collect();
    let at = (1..words.len()).rev().find(|at| hour_in_digits(&words, *at).is_some())?;
    let hour = hour_in_digits(&words, at)?;
    let clearer = [&words[..at], &[hour.as_str()], &words[at + 1..]].concat().join(" ");
    let before = read(line, context);
    says_less(&read(&clearer, context)?, before.as_ref(), &words).then_some(clearer)
}

fn currency_called(word: &str, context: Context<'_>) -> Option<&'static str> {
    let word = bare(word);
    let (code, _) = CURRENCIES_IN_WORDS.iter().find(|(_, names)| names.contains(&word.as_str()))?;
    let own = ALSO_CALLED_DOLLARS.iter().find(|own| **own == context.known.currency);
    Some(own.filter(|_| *code == DOLLARS).copied().unwrap_or(code))
}

fn with_codes_of_currencies(line: &str, context: Context<'_>, read: Reader) -> Option<String> {
    let mut words: Vec<&str> = line.split(' ').collect();
    let at = (1..words.len()).find(|at| {
        let amount = words[at - 1].trim_start_matches('+');
        decimal(amount).is_some() && currency_called(words[*at], context).is_some()
    })?;
    words[at] = currency_called(words[at], context)?;
    let clearer = words.join(" ");
    is_clearly_money(&read(&clearer, context)?, context).then_some(clearer)
}

fn is_clearly_money(capture: &Capture, context: Context<'_>) -> bool {
    match capture.kind {
        CaptureKind::Expense => {
            let text: Vec<String> = title_of(capture).unwrap_or_default().split(' ').map(bare).collect();
            let is_a_purchase = !is_a_thing_to_do(&text[0])
                && !text.iter().any(|word| NOT_A_PURCHASE.contains(&word.as_str()));
            is_a_purchase
                && text.len() <= MOST_WORDS_OF_A_PURCHASE
                && capture.when.is_none_or(|day| day <= context.today)
        }
        CaptureKind::Income
        | CaptureKind::Transfer
        | CaptureKind::Balance
        | CaptureKind::Budget
        | CaptureKind::Bill
        | CaptureKind::Rate
        | CaptureKind::BigGoal => true,
        _ => false,
    }
}

fn without_loose_commas(line: &str, context: Context<'_>, read: Reader) -> Option<String> {
    let words: Vec<&str> = line.split(' ').collect();
    if !words.iter().any(|word| word.ends_with(',')) {
        return None;
    }
    if let Some((name, value)) = line.split_once(", ").filter(|(name, _)| !name.contains(' ')) {
        let measured = format!("{name} {value}");
        if read(&measured, context).is_some_and(|read| read.kind == CaptureKind::Measure) {
            return Some(measured);
        }
    }
    let before = read(line, context)?;
    let has_no_commas_from = |at: usize| {
        let rest = words[at..].iter().map(|word| word.trim_end_matches(','));
        words[..at].iter().copied().chain(rest).collect::<Vec<_>>().join(" ")
    };
    let commas = (0..words.len() - 1).rev().filter(|at| words[*at].ends_with(','));
    let found = commas.map(has_no_commas_from).find(|clearer| {
        read(clearer, context).is_some_and(|clearer| says_less(&clearer, Some(&before), &words))
    });
    let line = found.clone().unwrap_or_else(|| line.to_owned());
    without_the_comma_of_the_title(&line, context, read).or(found)
}

fn without_the_comma_of_the_title(line: &str, context: Context<'_>, read: Reader) -> Option<String> {
    let before = read(line, context)?;
    let title = title_of(&before)?;
    let last = title.rsplit(' ').next().filter(|last| last.len() > 1 && last.ends_with(','))?;
    let words: Vec<&str> = line.split(' ').collect();
    let at = words.iter().rposition(|word| *word == last).filter(|at| at + 1 < words.len())?;
    if words[at + 1].starts_with(['~', '#', '!']) {
        return None;
    }
    let clearer = [&words[..at], &[last.trim_end_matches(',')], &words[at + 1..]].concat().join(" ");
    let read = read(&clearer, context)?;
    let is_the_same = read.kind == before.kind
        && read.when == before.when
        && title_of(&read) == Some(title.trim_end_matches(','));
    is_the_same.then_some(clearer)
}

struct DayFirst {
    day: Date,
    time: String,
    used: usize,
}

fn day_first(words: &[&str], today: Date) -> Option<DayFirst> {
    let bare_words: Vec<&str> = words.iter().map(|word| word.trim_end_matches(',')).collect();
    let DayInWords { day, used, .. } = day_words::read(None, &bare_words, today)?;
    let in_digits = hour_in_digits(words, used + 1);
    let mut after = bare_words.get(used..)?.to_vec();
    if let Some(hour) = &in_digits {
        after[1] = hour.trim_end_matches(',');
    }
    let is_led = after.first().is_some_and(|word| is_before_a_time(word));
    let spanned = || span(after.get(usize::from(is_led))?).map(|_| 1 + usize::from(is_led));
    let length = hour::read(&after).map(|hour| hour.used).or_else(spanned).unwrap_or_default();
    let first = words[0].trim_end_matches(',').to_lowercase();
    let is_clear = CLEAR_DAYS.contains(&first.as_str()) || LEADS_A_DAY.contains(&first.as_str());
    (is_clear || length > 0).then(|| {
        let time = after[..length].join(" ");
        let needs_at = length > 0 && !is_led;
        DayFirst { day, time: if needs_at { format!("at {time}") } else { time }, used: used + length }
    })
}

fn with_the_day_at_the_end(line: &str, context: Context<'_>, read: Reader) -> Option<String> {
    let words: Vec<&str> = line.split(' ').collect();
    let DayFirst { day, time, used } = day_first(&words, context.today)?;
    let rest = words.get(used..)?;
    let first = rest.first()?;
    let goes_on = GOES_ON_AFTER_A_DAY.contains(&bare(first).as_str());
    if goes_on || !first.starts_with(char::is_alphabetic) || is_an_ordinal_after_the(rest) {
        return None;
    }
    let has_another_day = read(line, context).is_some_and(|before| {
        matches!(before.kind, CaptureKind::Task | CaptureKind::Event)
            && before.when.is_some_and(|day| day != context.planned)
    });
    if has_another_day {
        return None;
    }
    let is_capital = words[0].starts_with(char::is_uppercase) && !first.contains(char::is_uppercase);
    let first = if is_capital { capitalized(first) } else { (*first).to_owned() };
    let day = format!("@{day}");
    let parts = [&[first.as_str()], &rest[1..], &[time.as_str(), day.as_str()]].concat();
    let clearer = parts.into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" ");
    let capture = read(&clearer, context)?;
    let is_planned = matches!(
        capture.kind,
        CaptureKind::Task | CaptureKind::Event | CaptureKind::Expense | CaptureKind::Income
    );
    let title = title_of(&capture)?;
    let begins_the_same = title.split(' ').next().is_some_and(|word| bare(word) == bare(rest[0]));
    (is_planned && begins_the_same && keeps_the_words_of(title, rest)).then_some(clearer)
}

fn is_an_ordinal_after_the(rest: &[&str]) -> bool {
    rest[0].eq_ignore_ascii_case("the")
        && rest.get(1).is_some_and(|word| word.starts_with(|letter: char| letter.is_ascii_digit()))
}

#[cfg(test)]
mod tests {
    use super::super::{Known, parse, parse_in, parse_subtask, read_typed, refusal};
    use super::*;
    use jiff::civil::date;

    const SUNDAY: Date = date(2026, 12, 27);

    fn field(capture: &Capture, name: &str) -> String {
        let Some(Change::Set { fields, .. }) = capture.changes.last() else { unreachable!() };
        fields.get(name).and_then(|value| value.as_str()).unwrap_or_default().to_owned()
    }

    fn read(line: &str) -> Capture {
        parse(line, SUNDAY, &Known::default()).unwrap_or_else(|| panic!("{line:?} was not understood"))
    }

    fn planned(line: &str) -> (String, String, String) {
        let capture = read(line);
        assert!(matches!(capture.kind, CaptureKind::Task), "{line}: {:?}", capture.kind);
        (field(&capture, "text"), field(&capture, "day"), field(&capture, "time"))
    }

    fn paid(line: &str) -> (String, String, String, String) {
        let capture = read(line);
        assert!(matches!(capture.kind, CaptureKind::Expense | CaptureKind::Income), "{line}: {capture:?}");
        let [text, amount, currency, day] =
            ["text", "amount", "currency", "day"].map(|name| field(&capture, name));
        (text, amount, currency, day)
    }

    #[test]
    fn a_spoken_task_keeps_its_day_and_time() {
        for (said, text, day, time) in [
            ("Call Anna tomorrow.", "Call Anna", 28, ""),
            ("Call Anna tomorrow at 10.", "Call Anna", 28, "10:00"),
            ("Call Anna Monday at 3 PM.", "Call Anna", 28, "15:00"),
            ("Call Anna, tomorrow at 10 a.m.", "Call Anna", 28, "10:00"),
            ("Call Anna, tomorrow, at 10.", "Call Anna", 28, "10:00"),
            ("Call Anna on Friday, 3 PM.", "Call Anna", 32, "15:00"),
            ("Call Anna tomorrow at ten.", "Call Anna", 28, "10:00"),
            ("Call Anna at ten tomorrow", "Call Anna", 28, "10:00"),
            ("Call Anna at ten in the morning", "Call Anna", 27, "10:00"),
            ("Call Anna, tomorrow at ten", "Call Anna", 28, "10:00"),
            ("Позвонить Анне завтра в десять.", "Позвонить Анне", 28, "10:00"),
            ("Позвонить Анне завтра в семь вечера.", "Позвонить Анне", 28, "19:00"),
            ("Обед завтра в час.", "Обед", 28, "13:00"),
            ("Meet Dr. Smith tomorrow.", "Meet Dr. Smith", 28, ""),
            ("Buy milk, bread, tomorrow.", "Buy milk, bread", 28, ""),
            ("Buy milk, bread tomorrow, at 10.", "Buy milk, bread", 28, "10:00"),
            ("Tomorrow call Anna", "Call Anna", 28, ""),
            ("Tomorrow, call Anna.", "Call Anna", 28, ""),
            ("Tomorrow at 10 call Anna", "Call Anna", 28, "10:00"),
            ("Tomorrow at ten, call Anna.", "Call Anna", 28, "10:00"),
            ("tomorrow call Anna at ten", "call Anna", 28, "10:00"),
            ("Завтра позвонить Анне", "Позвонить Анне", 28, ""),
            ("Завтра в 10 позвонить маме.", "Позвонить маме", 28, "10:00"),
            ("Завтра в десять утра позвонить маме.", "Позвонить маме", 28, "10:00"),
            ("В пятницу сдать отчёт.", "Сдать отчёт", 32, ""),
            ("Через 3 дня сдать отчёт", "Сдать отчёт", 30, ""),
            ("On Friday pay the rent.", "Pay the rent", 32, ""),
            ("Friday at 15:00 dentist", "Dentist", 32, "15:00"),
            ("In 3 days water the plants", "Water the plants", 30, ""),
            ("Day after tomorrow visit Olga", "Visit Olga", 29, ""),
            ("Tomorrow at ten thirty call Anna.", "At ten thirty call Anna", 28, ""),
            ("Завтра в десять тридцать позвонить Анне", "В десять тридцать позвонить Анне", 28, ""),
            ("Tomorrow book a table", "Book a table", 28, ""),
        ] {
            let day = SUNDAY.saturating_add(jiff::Span::new().days(day - 27)).to_string();
            assert_eq!(planned(said), (text.to_owned(), day, time.to_owned()), "{said}");
        }
    }

    #[test]
    fn a_spoken_sum_is_money_and_a_spoken_value_is_a_measurement() {
        for (said, text, amount, currency, day) in [
            ("Coffee, 4 USD.", "Coffee", "4", "USD", "2026-12-27"),
            ("Coffee 4 dollars", "Coffee", "4", "USD", "2026-12-27"),
            ("Coffee, 4.50 dollars.", "Coffee", "4.50", "USD", "2026-12-27"),
            ("Coffee, $4.", "Coffee", "4", "USD", "2026-12-27"),
            ("кофе 4 доллара", "кофе", "4", "USD", "2026-12-27"),
            ("Обед, 12 евро.", "Обед", "12", "EUR", "2026-12-27"),
            ("Taxi 300 рублей вчера.", "Taxi", "300", "RUB", "2026-12-26"),
            ("Paid 20 dollars for lunch.", "lunch", "20", "USD", "2026-12-27"),
            ("Salary 2500 dollars.", "Salary", "2500", "USD", "2026-12-27"),
            ("Tomorrow coffee 4 usd", "Coffee", "4", "USD", "2026-12-28"),
        ] {
            let wanted = [text, amount, currency, day].map(str::to_owned);
            assert_eq!(<[String; 4]>::from(paid(said)), wanted, "{said}");
        }
        for said in [
            "Weight 82.4.",
            "Вес 82,4.",
            "Weight, 82.4.",
            "Weight 82.4 kg.",
            "Weight 82.4 kilograms.",
            "Вес 82,4 килограмма.",
        ] {
            assert_eq!(read(said).kind, CaptureKind::Measure, "{said}");
        }
        let canadian = Known { currency: "CAD".to_owned(), ..Known::default() };
        let capture = parse("Coffee 4 dollars", SUNDAY, &canadian).unwrap();
        assert_eq!(field(&capture, "currency"), "CAD");
        let reason = refusal("Weight 8240.", SUNDAY, &Known::default());
        assert_eq!(reason, refusal("Weight 8240", SUNDAY, &Known::default()));
        assert!(reason.is_some());
    }

    #[test]
    fn words_that_only_look_like_a_day_an_hour_or_a_sum_stay_as_they_are() {
        for title in [
            "Read Tomorrow and Tomorrow",
            "Tomorrow and Tomorrow",
            "Tomorrow never dies",
            "Tomorrow morning call Anna",
            "Monday blues playlist",
            "Friday Night Lights",
            "Monday morning routine",
            "On Friday the 13th",
            "On Friday night watch a film",
            "Today in history",
            "5 мая парад",
            "Завтра не опаздывать",
            "Weight of the world",
            "Meet at ten",
            "Call Anna tomorrow at ten thirty",
            "Meet at ten Downing Street",
            "Look at two tomorrow pictures",
            "Проехать 80 км в час",
            "Two at ten",
            "Ask Anna for 20 dollars",
            "Give Anna 20 dollars",
            "Anna owes me 20 dollars",
            "Вернуть Анне 20 евро",
            "Win 100 dollars",
            "A Fistful of Dollars",
            "Lose 5 pounds",
            "Call Dr.",
            "Buy milk etc.",
            "Visit the U.S.",
            "Meet John D.",
            "Wait for it...",
            "Is it tomorrow?",
            "Call Anna tomorrow!",
            "Call Anna. Then write to Bob tomorrow.",
            "Call Anna! Then write to Bob.",
            "Read v1.2",
            "Buy milk,",
            "Read https://example.com/a.",
        ] {
            assert_eq!(planned(title), (title.to_owned(), SUNDAY.to_string(), String::new()), "{title}");
        }
        assert_eq!(planned("Read v1.2.").0, "Read v1.2");
        assert_eq!(planned("Call Anna.").0, "Call Anna");
        let note = read("- Anna likes tea.");
        assert_eq!((note.kind, field(&note, "text").as_str()), (CaptureKind::Note, "Anna likes tea."));
    }

    #[test]
    fn a_subtask_is_read_like_any_other_line() {
        let part = parse_subtask("Call Anna, tomorrow at ten.", "t1", SUNDAY, &Known::default()).unwrap();
        let fields = ["text", "day", "time"].map(|name| field(&part, name));
        assert_eq!(fields, ["Call Anna", "2026-12-28", "10:00"]);
    }

    #[test]
    fn a_line_without_a_day_a_sum_or_a_last_stop_is_read_exactly_as_before() {
        const WORDS: [&str; 44] = [
            "Call",
            "Anna",
            "milk,",
            "and",
            "at",
            "ten",
            "в",
            "десять",
            "час",
            "the",
            "Dr.",
            "v1.2",
            "12",
            "82.4",
            "weight",
            "Weight",
            "book",
            "film",
            "goal",
            "habit",
            "list",
            "on",
            "in",
            "for",
            "Coffee,",
            "coffee",
            "4.50",
            "dollars",
            "евро",
            "~work",
            "#calls",
            "!high",
            "...",
            "why?",
            "now!",
            "a",
            "I",
            "one,",
            "to",
            "Meet",
            "купить",
            "water",
            "every",
            "morning",
        ];
        let known = Known::default();
        let context = Context { today: SUNDAY, planned: SUNDAY, known: &known, parent: None, target: None };
        let mut seed: u64 = 7;
        let mut next = |most: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) as usize % most
        };
        let mut compared = 0;
        for _ in 0..40_000 {
            let words: Vec<&str> = (0..=next(6)).map(|_| WORDS[next(WORDS.len())]).collect();
            let has_a_sum = words
                .windows(2)
                .any(|pair| decimal(pair[0]).is_some() && ["dollars", "евро"].contains(&pair[1]));
            let line = words.join(" ");
            if has_a_sum || line.ends_with('.') || line.contains("in the morning") {
                continue;
            }
            let before = read_typed(&line, context);
            if before.as_ref().is_some_and(|before| before.kind == CaptureKind::Expense) {
                continue;
            }
            assert_eq!(parse_in(&line, context), before, "{line}");
            compared += 1;
        }
        assert!(compared > 20_000, "{compared}");
    }
}
