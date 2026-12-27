use life_core::Snapshot;
use life_core::capture::trimmed;
use life_core::today::{Entry, EntryState, EntryType};
use std::fmt::Write;

pub fn markdown(snapshot: &Snapshot) -> String {
    let today = &snapshot.today;
    let mut text = format!("# {}\n", today.day.strftime("%A, %-d %B %Y"));
    section(&mut text, "Needs you", snapshot.needs.iter().map(|need| format!("- {}", need.text)));
    section(&mut text, "Today", today.entries.iter().map(entry_line));
    section(
        &mut text,
        "Left from earlier",
        today.leftovers.iter().map(|entry| {
            let day = entry.day.map(|day| day.to_string()).or(entry.month.clone()).unwrap_or_default();
            format!("- [ ] {} (from {day}, ref {})", entry.text, entry.reference)
        }),
    );
    section(
        &mut text,
        "Goals",
        today.goals.iter().map(|goal| {
            let pace = if goal.on_track() { "on track" } else { "behind" };
            format!(
                "- {}: {} of {} {}, {:.0}% done, {:.0}% expected, {pace}, {} days left (ref {})",
                goal.title,
                trimmed(goal.current),
                trimmed(goal.target),
                goal.unit,
                goal.progress * 100.0,
                goal.expected * 100.0,
                goal.days_left,
                goal.reference
            )
        }),
    );
    section(
        &mut text,
        "Habits",
        today.habits.iter().map(|habit| {
            let mark = if habit.done_today { "x" } else { " " };
            format!(
                "- [{mark}] {}: {} of {} this week, strength {:.0}% (ref {})",
                habit.title,
                habit.done_this_week,
                habit.per_week,
                habit.strength * 100.0,
                habit.reference
            )
        }),
    );
    section(
        &mut text,
        "Reading and watching now",
        today.reading.iter().map(|item| match &item.by {
            Some(by) => format!("- {} by {by}", item.title),
            None => format!("- {}", item.title),
        }),
    );
    section(
        &mut text,
        "Spent today",
        today.spent.iter().map(|(currency, amount)| format!("- {amount} {currency}")),
    );
    text
}

fn entry_line(entry: &Entry) -> String {
    let mark = match (entry.entry_type, entry.state) {
        (EntryType::Note, _) => "",
        (_, EntryState::Done) => "[x] ",
        _ => "[ ] ",
    };
    let time = entry.time.as_ref().map(|time| format!("{time} ")).unwrap_or_default();
    let top = if entry.top { ", most important" } else { "" };
    format!("- {mark}{time}{} (ref {}{top})", entry.text, entry.reference)
}

fn section(text: &mut String, title: &str, lines: impl Iterator<Item = String>) {
    let mut lines = lines.peekable();
    if lines.peek().is_some() {
        let _ = writeln!(text, "\n## {title}\n");
        for line in lines {
            let _ = writeln!(text, "{line}");
        }
    }
}
