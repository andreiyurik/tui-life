use crate::capture::trimmed;
use crate::money::amount_text;
use jiff::civil::Date;
use rust_decimal::Decimal;
use std::fmt::Write as _;
use std::ops::RangeInclusive;

pub fn value_text(value: f64, unit: &str) -> String {
    let text = if value.abs() >= 1000.0 {
        Decimal::from_f64_retain(value).map_or_else(|| trimmed(value), amount_text)
    } else {
        trimmed(value)
    };
    format!("{text} {unit}").trim_end().to_owned()
}

pub fn length_text(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

pub fn short_length(minutes: u32) -> String {
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes}m"),
        (hours, 0) => format!("{hours}h"),
        (hours, minutes) => format!("{hours}h{minutes:02}m"),
    }
}

pub fn days_told(first: Date, last: Date) -> String {
    let is_one_month = first.month() == last.month();
    let first = first.strftime(if is_one_month { "%-d" } else { "%-d %B" });
    format!("{first} to {}", last.strftime("%-d %B"))
}

pub fn with_capital(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

pub fn signed(value: f64) -> String {
    let text = trimmed((value * 10.0).round() / 10.0);
    if value > 0.0 && text != "0" { format!("+{text}") } else { text }
}

pub fn signed_amount(amount: Decimal) -> String {
    let text = amount_text(amount);
    if amount > Decimal::ZERO && text != "0" { format!("+{text}") } else { text }
}

pub fn merged(before: &str, mine: &str, theirs: &str) -> String {
    if theirs == before || theirs == mine {
        return mine.to_owned();
    }
    if mine == before {
        return theirs.to_owned();
    }
    let is_new = |line: &&str| {
        !line.trim().is_empty() && !before.lines().chain(mine.lines()).any(|known| known == *line)
    };
    let added = theirs.lines().filter(is_new);
    std::iter::once(mine.trim_end()).chain(added).collect::<Vec<_>>().join("\n")
}

const INVISIBLE: [RangeInclusive<char>; 13] = [
    '\u{ad}'..='\u{ad}',
    '\u{34f}'..='\u{34f}',
    '\u{61c}'..='\u{61c}',
    '\u{17b4}'..='\u{17b5}',
    '\u{200b}'..='\u{200b}',
    '\u{200e}'..='\u{200f}',
    '\u{202a}'..='\u{202e}',
    '\u{2060}'..='\u{206f}',
    '\u{3164}'..='\u{3164}',
    '\u{feff}'..='\u{feff}',
    '\u{ffa0}'..='\u{ffa0}',
    '\u{fff9}'..='\u{fffb}',
    '\u{e0000}'..='\u{e007f}',
];
const FLAGS_WRITTEN_WITH_TAGS: [&str; 3] = [
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}",
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0073}\u{e0063}\u{e0074}\u{e007f}",
    "\u{1f3f4}\u{e0067}\u{e0062}\u{e0077}\u{e006c}\u{e0073}\u{e007f}",
];
const OTHER_LINE_ENDS: [char; 3] = ['\u{2028}', '\u{2029}', '\u{85}'];

pub(crate) fn is_unprintable(letter: char) -> bool {
    letter.is_control()
        || OTHER_LINE_ENDS.contains(&letter)
        || INVISIBLE.iter().any(|marks| marks.contains(&letter))
}

pub fn with_plain_ends(text: &str) -> String {
    text.replace("\r\n", "\n").replace(['\r', '\u{2028}', '\u{2029}', '\u{85}'], "\n")
}

fn is_a_choice_of_look(letter: char) -> bool {
    matches!(letter, '\u{180b}'..='\u{180d}' | '\u{180f}' | '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}')
}

fn is_a_joiner(letter: char) -> bool {
    matches!(letter, '\u{200c}' | '\u{200d}')
}

fn is_mongolian(letter: char) -> bool {
    matches!(letter, '\u{1820}'..='\u{1878}')
}

fn is_seen(letter: char) -> bool {
    !letter.is_whitespace()
        && !is_unprintable(letter)
        && !is_a_choice_of_look(letter)
        && !is_a_joiner(letter)
        && !matches!(letter, '\u{115f}' | '\u{1160}' | '\u{180e}')
}

fn has_a_place(before: Option<char>, letter: char, after: Option<char>) -> bool {
    let after_a_seen_one = before.is_some_and(is_seen);
    match letter {
        '\u{180b}'..='\u{180d}' | '\u{180f}' => before.is_some_and(is_mongolian),
        '\u{180e}' => {
            before.is_some_and(|before| is_mongolian(before) || is_a_choice_of_look(before))
                && after.is_some_and(is_mongolian)
        }
        '\u{e0100}'..='\u{e01ef}' => before.is_some_and(is_ideographic),
        '\u{fe00}'..='\u{fe0f}' => {
            after_a_seen_one && !before.is_some_and(|letter| letter.is_ascii_alphabetic())
        }
        '\u{200c}' | '\u{200d}' => !before.is_some_and(is_a_joiner),
        '\u{115f}' => matches!(after, Some('\u{1161}'..='\u{11a7}' | '\u{d7b0}'..='\u{d7c6}')),
        '\u{1160}' => matches!(before, Some('\u{1100}'..='\u{115e}' | '\u{a960}'..='\u{a97c}')),
        _ => !is_unprintable(letter),
    }
}

fn is_ideographic(letter: char) -> bool {
    matches!(letter, '\u{3400}'..='\u{9fff}' | '\u{f900}'..='\u{faff}' | '\u{20000}'..='\u{3ffff}')
}

fn told_with(text: &str, mut replace: impl FnMut(&mut String, char)) -> String {
    let mut told = String::with_capacity(text.len());
    let mut rest = text;
    let mut before = None;
    while let Some(letter) = rest.chars().next() {
        let flag = FLAGS_WRITTEN_WITH_TAGS.into_iter().find(|flag| rest.starts_with(flag));
        let has_a_place = has_a_place(before, letter, rest.chars().nth(1));
        match flag {
            Some(flag) => told.push_str(flag),
            None if has_a_place => told.push(letter),
            None => replace(&mut told, letter),
        }
        if flag.is_some() || letter.is_control() || has_a_place {
            before = Some(letter);
        }
        rest = &rest[flag.map_or(letter.len_utf8(), str::len)..];
    }
    told
}

pub fn without_controls(text: &str) -> String {
    told_with(text, |told, letter| match letter {
        '\n' | '\t' => told.push(letter),
        '\r' => told.push(' '),
        letter if OTHER_LINE_ENDS.contains(&letter) => told.push(' '),
        _ => {}
    })
}

pub fn without_brackets(text: &str) -> String {
    text.replace('[', "(").replace(']', ")")
}

pub fn with_escaped_controls(json: &str) -> String {
    told_with(json, |told, letter| match letter {
        '\n' => told.push(letter),
        _ => {
            for unit in letter.encode_utf16(&mut [0; 2]) {
                let _ = write!(told, "\\u{unit:04x}");
            }
        }
    })
}

pub fn one_line(text: &str) -> String {
    without_controls(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn shortened(text: &str, most: usize) -> String {
    let text = one_line(text);
    if text.chars().count() <= most {
        return text;
    }
    let kept: String = text.chars().take(most.saturating_sub(1)).collect();
    format!("{}…", kept.trim_end())
}

pub fn with_facts(words: &str, facts: Vec<String>) -> String {
    let words = one_line(words);
    if facts.is_empty() {
        return words;
    }
    let facts: Vec<String> =
        facts.iter().map(|fact| one_line(fact).replace('(', "[").replace(')', "]")).collect();
    format!("{words} ({})", facts.join(", "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn invisible_letters_are_taken_out_and_emoji_and_scripts_stay() {
        for hidden in [
            '\u{200b}',
            '\u{2060}',
            '\u{2064}',
            '\u{feff}',
            '\u{ad}',
            '\u{e0001}',
            '\u{e0041}',
            '\u{e007f}',
            '\u{202e}',
            '\u{200f}',
            '\u{206a}',
            '\u{206f}',
            '\u{180e}',
            '\u{180b}',
            '\u{34f}',
            '\u{115f}',
            '\u{1160}',
            '\u{3164}',
            '\u{ffa0}',
            '\u{fff9}',
            '\u{fffb}',
            '\u{fe00}',
            '\u{e0100}',
            '\u{e01ef}',
        ] {
            assert_eq!(one_line(&format!("Call{hidden} An{hidden}na")), "Call Anna", "{hidden:?}");
            let told = with_escaped_controls(&format!("\"An{hidden}na\""));
            assert!(!told.contains(hidden), "{told}");
            assert_eq!(serde_json::from_str::<String>(&told).unwrap(), format!("An{hidden}na"));
        }
        let england = "\u{1f3f4}\u{e0067}\u{e0062}\u{e0065}\u{e006e}\u{e0067}\u{e007f}";
        for kept in [
            "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}",
            "\u{2764}\u{fe0f}",
            "\u{1f44d}\u{1f3fd}",
            "\u{1f1fa}\u{1f1e6}",
            england,
            "\u{1f3f4}\u{200d}\u{2620}\u{fe0f}",
            "می\u{200c}خواهم",
            "क्\u{200d}ष",
            "שלום",
            "Ёлка, naïve, 東京",
            "한국어 안녕하세요",
            "\u{1112}\u{1161}\u{11ab}",
            "\u{1100}\u{1160}\u{11ab}",
            "\u{115f}\u{1161}",
            "ᠮᠣᠩᠭᠣᠯ",
            "ᠬᠠᠷ\u{180e}ᠠ",
            "ᠭ\u{180b}ᠠ",
            "葛\u{e0100}城",
            "1\u{fe0f}\u{20e3}",
            "\u{1f441}\u{fe0f}\u{200d}\u{1f5e8}\u{fe0f}",
        ] {
            assert_eq!(one_line(kept), kept);
            assert_eq!(with_escaped_controls(kept), kept);
        }
        for (run, told) in [
            ("\u{2764}\u{fe0f}\u{fe01}\u{fe02}!", "\u{2764}\u{fe0f}!"),
            ("葛\u{e0100}\u{e0101}\u{e0102}城", "葛\u{e0100}城"),
            ("\u{fe0f}\u{e0101}Call \u{fe0f}Anna", "Call Anna"),
            ("\u{2764}\u{200b}\u{fe0f}\u{200b}\u{fe01}", "\u{2764}\u{fe0f}"),
            ("می\u{200c}\u{200d}\u{200c}خواهم", "می\u{200c}خواهم"),
            ("ᠭ\u{180b}\u{180c}\u{180d}ᠠ", "ᠭ\u{180b}ᠠ"),
            ("한\u{115f}\u{1160}\u{3164}국", "한국"),
        ] {
            assert_eq!(one_line(run), told, "{run:?}");
            let escaped = with_escaped_controls(&format!("\"{run}\""));
            assert_eq!(serde_json::from_str::<String>(&escaped).unwrap(), run);
            assert!(escaped.contains("\\u"), "{escaped}");
        }
        let smuggled = format!("{england}\u{e0070}\u{e0061}\u{e0079} \u{1f3f4}\u{e0067}\u{e0070}");
        assert_eq!(one_line(&smuggled), format!("{england} \u{1f3f4}"));
    }

    #[test]
    fn two_people_who_write_at_once_both_keep_their_lines() {
        let before = "Milk\nBread";
        assert_eq!(merged(before, "Milk\nBread\nTea", before), "Milk\nBread\nTea");
        assert_eq!(merged(before, before, "Milk\nBread\nJam"), "Milk\nBread\nJam");
        assert_eq!(merged(before, "Milk\nRye bread", "Milk\nBread\nJam"), "Milk\nRye bread\nJam");
        assert_eq!(merged("", "Mine", "Theirs"), "Mine\nTheirs");
        assert_eq!(merged("", "Same", "Same"), "Same");
    }

    #[test]
    fn a_change_shows_its_direction_unless_it_rounds_to_nothing() {
        assert_eq!([signed(0.52), signed(-1.0), signed(0.01)], ["+0.5", "-1", "0"]);
        assert_eq!([signed_amount(Decimal::from(1200)), signed_amount(Decimal::from(-3))], ["+1 200", "-3"]);
    }

    #[test]
    fn a_length_is_told_in_hours_and_minutes() {
        assert_eq!([45, 60, 95].map(length_text), ["45 min", "1 h", "1 h 35 min"]);
        assert_eq!([45, 60, 65].map(short_length), ["45m", "1h", "1h05m"]);
    }

    #[test]
    fn a_large_value_is_grouped_and_a_missing_unit_leaves_no_space() {
        assert_eq!([value_text(12_000.0, "USD"), value_text(82.4, "")], ["12 000 USD", "82.4"]);
    }
}
