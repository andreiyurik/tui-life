use jiff::civil::Date;
use life_core::capture::trimmed;
use life_core::lifetime::{HOW_TO_START, Plan};
use life_core::remind::reminders_told;
use life_core::text::length_text;
use life_core::today::{Entry, EntryState, EntryType};
use life_core::{Snapshot, Store};
use std::fmt::Write;

pub fn lifetime(store: &Store, today: Date) -> String {
    let plan = Plan::of(store);
    let Some(life) = plan.lifetime(today) else { return HOW_TO_START.to_owned() };
    format!(
        "Day {} of {}, {:.1}% lived\n{} days left until {}, {} of them free\n{} weeks and {} summers left",
        life.day_number,
        life.total_days,
        life.lived() * 100.0,
        life.days_left,
        life.end,
        life.free_days_left(),
        life.days_left / 7,
        life.summers_left(),
    )
}

pub fn markdown(snapshot: &Snapshot) -> String {
    let today = &snapshot.today;
    let mut text = format!("# {}\n", today.day.strftime("%A, %-d %B %Y"));
    section(&mut text, "Needs you", snapshot.needs.iter().map(|need| format!("- {}", need.text)));
    section(&mut text, "Today", today.entries.iter().map(|entry| entry_lines(entry, snapshot)));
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
            let amount = habit.progress_on(today.day).map(|amount| format!("{amount} today, "));
            format!(
                "- [{mark}] {}: {}{} of {} this week, strength {:.0}% (ref {})",
                habit.title,
                amount.unwrap_or_default(),
                habit.done_this_week,
                habit.per_week,
                habit.strength * 100.0,
                habit.reference
            )
        }),
    );
    section(
        &mut text,
        "Days that matter",
        snapshot.countdowns.shown_today().map(|day| format!("- {} (ref {})", day.told, day.reference)),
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

fn entry_lines(entry: &Entry, snapshot: &Snapshot) -> String {
    let subtasks = entry.subtasks.iter().map(|subtask| format!("  {}", entry_line(subtask, snapshot)));
    std::iter::once(entry_line(entry, snapshot)).chain(subtasks).collect::<Vec<_>>().join("\n")
}

fn entry_line(entry: &Entry, snapshot: &Snapshot) -> String {
    let mark = match (entry.entry_type, entry.state) {
        (EntryType::Note, _) => "",
        (_, EntryState::Done) => "[x] ",
        _ => "[ ] ",
    };
    let time = entry.time.as_ref().map(|time| format!("{time} ")).unwrap_or_default();
    let mut facts = vec![format!("ref {}", entry.reference)];
    if entry.top {
        facts.push("most important".to_owned());
    }
    facts.extend(entry.priority.map(|priority| format!("{} priority", priority.name())));
    facts.extend(entry.minutes.map(length_text));
    facts.extend(snapshot.tasks.place_of(entry).map(|place| format!("in {place}")));
    facts.extend(entry.repeat.as_ref().map(ToString::to_string));
    if !entry.remind.is_empty() && entry.state == EntryState::Open {
        facts.push(format!("reminds {}", reminders_told(&entry.remind)));
    }
    facts.extend(entry.tags.iter().map(|tag| format!("#{tag}")));
    format!("- {mark}{time}{} ({})", entry.text, facts.join(", "))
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
