use crate::capture::trimmed;
use crate::money::amount_text;
use jiff::civil::Date;
use rust_decimal::Decimal;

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

#[cfg(test)]
mod tests {
    use super::*;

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
