use super::{Capture, CaptureKind, Known, Target, parse_into};
use crate::event::Change;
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
const JOINING: &[&str] = &["and", "then", "also", "и", "потом", "ещё"];
const MOST_WORDS: usize = 12;

pub fn understood_alone(text: &str, today: Date, known: &Known) -> Option<Capture> {
    let text = text.trim();
    let words: Vec<String> = text.split_whitespace().map(str::to_lowercase).collect();
    let first = words.first()?.trim_matches(|letter: char| !letter.is_alphanumeric());
    let is_for_the_assistant = ASKING.contains(&first) || asks_for_more(&words);
    if text.contains(['?', '\n', '@']) || words.len() > MOST_WORDS || is_for_the_assistant {
        return None;
    }
    let capture = parse_into(text, &Target::default(), today, known)?;
    is_sure(&capture, &words, text).then_some(capture)
}

fn asks_for_more(words: &[String]) -> bool {
    words.windows(2).any(|pair| {
        let is_joined = JOINING.contains(&pair[0].as_str()) || pair[0].ends_with([',', ';', '.']);
        is_joined && ASKING.contains(&pair[1].trim_matches(|letter: char| !letter.is_alphanumeric()))
    })
}

fn is_sure(capture: &Capture, words: &[String], text: &str) -> bool {
    let follows = |known: &[&str]| words.get(1).is_some_and(|word| known.contains(&word.as_str()));
    match capture.kind {
        CaptureKind::Task | CaptureKind::Event => has_signs(capture, text),
        CaptureKind::Expense | CaptureKind::Income => {
            let has_more = text.contains(", ") || words.iter().any(|word| word == "and" || word == "и");
            capture.count <= 1 && !has_more
        }
        CaptureKind::Measure | CaptureKind::Progress => true,
        CaptureKind::Book | CaptureKind::Film | CaptureKind::Article => {
            words.len() > 1 && !follows(NOT_A_TITLE) && capture.when.is_none()
        }
        _ => false,
    }
}

fn has_signs(capture: &Capture, text: &str) -> bool {
    let is_marked = text.split_whitespace().any(|word| word.len() > 1 && word.starts_with(['~', '#']));
    let has_hour = capture.changes.iter().any(|change| match change {
        Change::Set { fields, .. } => fields.get("time").is_some_and(|time| !time.is_null()),
        _ => false,
    });
    is_marked || capture.when.is_some() || has_hour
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
        for (text, kind) in [
            ("coffee 4.50 usd", CaptureKind::Expense),
            ("кофе 4.50 usd", CaptureKind::Expense),
            ("Lunch with Marta was 24 usd", CaptureKind::Expense),
            ("weight 82.4", CaptureKind::Measure),
            ("book Dune", CaptureKind::Book),
            ("Call Anna tomorrow", CaptureKind::Task),
            ("Call Anna and Marta tomorrow", CaptureKind::Task),
            ("Позвонить Анне завтра", CaptureKind::Task),
            ("Buy film #shopping", CaptureKind::Task),
            ("Fix the door ~home", CaptureKind::Task),
        ] {
            assert_eq!(read(text), Some(kind), "{text}");
        }
    }

    #[test]
    fn everything_that_asks_tells_or_holds_two_things_goes_to_the_assistant() {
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
            "book a table for Friday",
            "book the dentist",
            "Remind me to call Anna tomorrow",
            "Call Anna tomorrow\nBuy milk tomorrow",
            "Talk with @Anna tomorrow",
            "I am tired of it and would like to sleep more, so let us plan less tomorrow",
        ] {
            assert_eq!(read(text), None, "{text}");
        }
    }
}
