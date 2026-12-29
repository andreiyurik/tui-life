use crate::capture::{
    CURRENCIES, Known, KnownAccount, KnownHabit, KnownThing, RECIPES, day_from_text, decimal,
    meant_for_the_body, several_days, time_and_length_at_start, trimmed,
};
use crate::habit::DailyAmount;
use crate::layout::on_us_layout;
use crate::repeat::{Repeat, weekday_named};
use crate::schema::{minutes_from_text, slug};
use crate::series::days_between;
use crate::timer::Subject;
use crate::today::Priority;
use crate::vital::{self, VITALS, Vital, is_from_the_watch};
use jiff::ToSpan;
use jiff::civil::Date;

pub const MOST_SHOWN: usize = 6;
const LEAST_FOR_FIRST_WORD: usize = 2;
const LEAST_FOR_LAST_WORD: usize = 3;
const PERIODS: &[(&str, &str)] =
    &[("monthly", "every month"), ("weekly", "every week"), ("yearly", "every year")];
const REPEATS: &[(&str, &str)] = &[
    ("day", "every day"),
    ("weekday", "Monday to Friday"),
    ("week", "once a week"),
    ("month", "once a month"),
    ("2 weeks", "every other week"),
    ("last fri", "the last Friday of the month"),
    ("mon", "every Monday"),
    ("tue", "every Tuesday"),
    ("wed", "every Wednesday"),
    ("thu", "every Thursday"),
    ("fri", "every Friday"),
    ("sat", "every Saturday"),
    ("sun", "every Sunday"),
    ("weekend", "Saturday and Sunday"),
    ("year", "once a year"),
];
const MONTH_DAYS: &[(&str, &str)] = &[
    ("1", "on the 1st"),
    ("5", "on the 5th"),
    ("15", "on the 15th"),
    ("last day", "the 28th, 30th or 31st"),
    ("last fri", "the last Friday"),
];
const REMINDERS: &[(&str, &str)] = &[
    ("10m", "10 minutes before"),
    ("1h", "an hour before"),
    ("1d", "a day before"),
    ("9:00", "at 9:00 that day"),
    ("on time", "when it starts"),
];
const LENGTHS: &[(&str, &str)] = &[
    ("25m", "one round"),
    ("45m", "45 minutes"),
    ("1h", "one hour"),
    ("1h30m", "an hour and a half"),
    ("9:00-9:45", "with the time it began"),
];
const PHRASES: &[&str] = &["every", "remind"];
const FREE_TEXT: &[&str] =
    &["goal", "habit", "book", "film", "movie", "article", "paper", "note", "-", "–", "target"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Suggestion {
    pub text: String,
    pub about: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Completion {
    pub start: usize,
    pub suggestions: Vec<Suggestion>,
}

impl Completion {
    pub fn is_empty(&self) -> bool {
        self.suggestions.is_empty()
    }

    pub fn apply(&self, input: &str, index: usize) -> Option<String> {
        let suggestion = self.suggestions.get(index)?;
        Some(format!("{}{} ", input.get(..self.start)?, suggestion.text))
    }
}

struct Choices {
    least: usize,
    suggestions: Vec<Suggestion>,
}

impl Choices {
    fn from(least: usize, suggestions: impl IntoIterator<Item = Suggestion>) -> Self {
        Self { least, suggestions: suggestions.into_iter().collect() }
    }
}

fn suggestion(text: impl Into<String>, about: impl Into<String>) -> Suggestion {
    Suggestion { text: text.into(), about: about.into() }
}

pub fn every_command() -> Completion {
    let suggestions = RECIPES
        .iter()
        .filter(|recipe| !recipe.word.is_empty())
        .map(|recipe| suggestion(recipe.word, recipe.example))
        .collect();
    Completion { start: 0, suggestions }
}

pub fn complete(input: &str, today: Date, known: &Known) -> Completion {
    if let Some(line) = retyped(input, known) {
        return Completion { start: 0, suggestions: vec![line] };
    }
    if let Some(line) = meant_for_the_body(input.trim_end(), today, known) {
        return Completion { start: 0, suggestions: vec![suggestion(line, "as a value of your body")] };
    }
    if let Some(completion) = retyped_phrase(input, today, known) {
        return completion;
    }
    if let Some(completion) = names_after_focus(input, known).or_else(|| names_after_did(input, known)) {
        return completion;
    }
    let start = input.rfind(' ').map_or(0, |space| space + 1);
    let before: Vec<&str> = input[..start].split_whitespace().collect();
    let typed = &input[start..];
    let intended = on_us_layout(typed);
    let mut suggestions = matching(&before, typed, today, known);
    suggestions.retain(|suggestion| !suggestion.text.eq_ignore_ascii_case(typed));
    if suggestions.is_empty() && intended != typed {
        suggestions = matching(&before, &intended, today, known);
    }
    if start > 0 && !suggestions.is_empty() {
        return Completion { start, suggestions };
    }
    let mut paid = phrases(input, known);
    if paid.is_empty() {
        paid = phrases(&on_us_layout(input), known);
    }
    for phrase in paid {
        if !suggestions.iter().any(|suggestion| suggestion.text.eq_ignore_ascii_case(&phrase.text)) {
            suggestions.push(phrase);
        }
    }
    suggestions.truncate(MOST_SHOWN);
    Completion { start: 0, suggestions }
}

fn retyped(input: &str, known: &Known) -> Option<Suggestion> {
    let mut words = input.split(' ');
    let first = words.next()?;
    let command = on_us_layout(first).to_lowercase();
    let is_wrong_layout =
        command != first.to_lowercase() && first_words(known).any(|word| word.text == command);
    is_wrong_layout.then(|| {
        let rest = words.map(|word| intended_word(word, known));
        let line = std::iter::once(command).chain(rest).collect::<Vec<_>>().join(" ");
        suggestion(line.trim_end(), "typed on the Russian layout")
    })
}

fn names_after_focus(input: &str, known: &Known) -> Option<Completion> {
    let words: Vec<&str> = input.split(' ').collect();
    let (first, rest) = words.split_first().filter(|(first, _)| first.eq_ignore_ascii_case("focus"))?;
    let (_, _, used) = time_and_length_at_start(rest).filter(|(_, _, used)| *used < rest.len())?;
    let start = first.len() + rest[..used].iter().map(|word| word.len() + 1).sum::<usize>() + 1;
    let typed = input[start..].to_lowercase();
    if typed.contains('@') {
        return None;
    }
    let about = |thing: &KnownThing| match thing.subject {
        Subject::Entry(_) => "open task",
        Subject::Habit(_) => "habit",
    };
    names_begun(
        start,
        &typed,
        known.things.iter().map(|thing| (thing.title.as_str(), about(thing).to_owned())),
    )
}

fn names_after_did(input: &str, known: &Known) -> Option<Completion> {
    let (first, typed) = input.split_once(' ').filter(|(first, _)| first.eq_ignore_ascii_case("did"))?;
    if typed.contains('@') {
        return None;
    }
    let about = |habit: &KnownHabit| habit.daily.as_ref().map_or("habit".to_owned(), DailyAmount::told);
    let names = known.habits.iter().map(|habit| (habit.title.as_str(), about(habit)));
    names_begun(first.len() + 1, &typed.to_lowercase(), names)
}

fn names_begun<'a>(
    start: usize,
    typed: &str,
    names: impl Iterator<Item = (&'a str, String)>,
) -> Option<Completion> {
    let intended = on_us_layout(typed);
    let begins = |title: &str, typed: &str| {
        let title = title.to_lowercase();
        title != typed && (title.starts_with(typed) || title.contains(&format!(" {typed}")))
    };
    let mut suggestions: Vec<Suggestion> = Vec::new();
    for (title, about) in names {
        let fits = begins(title, typed) || begins(title, &intended);
        if fits && !suggestions.iter().any(|known| known.text == title) {
            suggestions.push(suggestion(title, about));
        }
    }
    suggestions.truncate(MOST_SHOWN);
    (!suggestions.is_empty()).then_some(Completion { start, suggestions })
}

fn retyped_phrase(input: &str, today: Date, known: &Known) -> Option<Completion> {
    let is_mistyped = |word: &str| {
        let intended = on_us_layout(word).to_lowercase();
        PHRASES.contains(&intended.as_str()) && intended != word.to_lowercase()
    };
    let mut starts = input.match_indices(' ').map(|(space, _)| space + 1);
    let start = starts.rfind(|start| input[*start..].split(' ').next().is_some_and(is_mistyped))?;
    let phrase = on_us_layout(&input[start..]);
    let intended = complete(&format!("{}{phrase}", &input[..start]), today, known);
    let kept = phrase.get(..intended.start.checked_sub(start)?)?;
    let suggestions = intended
        .suggestions
        .into_iter()
        .map(|more| Suggestion { text: format!("{kept}{}", more.text), ..more })
        .collect();
    Some(Completion { start, suggestions })
}

fn intended_word(typed: &str, known: &Known) -> String {
    let intended = on_us_layout(typed);
    let name = intended.trim_start_matches(['@', '#']).to_lowercase();
    let is_known = is_amount(&intended)
        || minutes_from_text(&intended).is_some()
        || is_measure(&name, known)
        || day_from_text(&name, Date::constant(2000, 1, 1)).is_some()
        || CURRENCIES.iter().any(|code| code.eq_ignore_ascii_case(&name))
        || PERIODS.iter().any(|(period, _)| *period == name)
        || known.categories.contains_key(&name)
        || known.accounts.iter().any(|account| account.name == name);
    if is_known { intended } else { typed.to_owned() }
}

fn matching(before: &[&str], typed: &str, today: Date, known: &Known) -> Vec<Suggestion> {
    let choices = choices(before, typed, today, known);
    let typed = typed.to_lowercase();
    if typed.chars().count() < choices.least {
        return Vec::new();
    }
    let fits = |suggestion: &Suggestion| suggestion.text.to_lowercase().starts_with(&typed);
    choices.suggestions.into_iter().filter(fits).take(MOST_SHOWN).collect()
}

fn choices(before: &[&str], typed: &str, today: Date, known: &Known) -> Choices {
    if let Some(choices) = phrase_choices(before, typed, today) {
        return choices;
    }
    let Some((command, rest)) = before.split_first() else {
        return match typed.chars().next() {
            Some('#' | '@' | '!') => Choices::from(0, []),
            Some('~') => Choices::from(0, places(known)),
            _ => Choices::from(LEAST_FOR_FIRST_WORD, first_words(known)),
        };
    };
    let command = command.to_lowercase();
    let has_amount = before.iter().any(|word| is_amount(word));
    let is_after_amount = before.last().is_some_and(|word| is_amount(word));
    match (typed.chars().next(), command.as_str()) {
        (Some('#'), _) if has_amount => Choices::from(0, categories(known, "#")),
        (Some('#'), _) => Choices::from(0, goal_tags(known).chain(task_tags(known))),
        (Some('~'), _) => Choices::from(0, places(known)),
        (Some('!'), _) => Choices::from(0, priorities()),
        (Some('@'), _) if typed.contains("..") => Choices::from(0, last_days(typed, today)),
        (_, "transfer") if has_amount => Choices::from(0, marked_accounts(before, known)),
        (Some('@'), "focus" | "did" | "since") => Choices::from(0, days_before(today)),
        (_, "focus") if rest.is_empty() => Choices::from(0, LENGTHS.iter().map(told)),
        (Some('@'), "bill" | "goal" | "countdown") => Choices::from(0, days(today)),
        (Some('@'), _) if has_amount => Choices::from(0, marked_accounts(before, known).chain(days(today))),
        (Some('@'), _) => Choices::from(0, days(today).chain([suggestion("@someday", "without a date")])),
        (_, "target") if rest.is_empty() => Choices::from(0, measures(known)),
        (_, "goal") if rest.is_empty() => {
            Choices::from(LEAST_FOR_FIRST_WORD, measures(known).chain(accounts(known)))
        }
        (_, "balance") if rest.is_empty() => Choices::from(0, accounts(known)),
        (_, "budget") if rest.is_empty() => Choices::from(0, categories(known, "")),
        (_, "rate" | "currency") if rest.is_empty() => currencies(typed, known),
        (_, "sex") if rest.is_empty() => {
            Choices::from(0, ["male", "female"].map(|sex| suggestion(sex, "for the body fat formula")))
        }
        (_, "bill") if has_amount && !is_after_amount => Choices::from(0, periods(before)),
        (_, "balance" | "budget" | "bill" | "rate") if is_after_amount => currencies(typed, known),
        (_, command) if is_after_amount && !FREE_TEXT.contains(&command) && !is_measure(command, known) => {
            Choices { least: 1, ..currencies(typed, known) }
        }
        (_, "focus" | "did" | "since" | "birthday" | "anniversary") => Choices::from(LEAST_FOR_LAST_WORD, []),
        (_, command) => {
            let phrases = phrase_starts().filter(|_| is_about_a_task(command));
            Choices::from(LEAST_FOR_LAST_WORD, days(today).take(2).map(without_mark).chain(phrases))
        }
    }
}

fn is_about_a_task(first_word: &str) -> bool {
    !FREE_TEXT.contains(&first_word) && !RECIPES.iter().any(|recipe| recipe.word == first_word)
}

fn told((text, about): &(&str, &str)) -> Suggestion {
    suggestion(*text, *about)
}

fn phrase_starts() -> impl Iterator<Item = Suggestion> {
    let repeats = REPEATS.iter().take(4).map(|(text, about)| suggestion(format!("every {text}"), *about));
    let reminders = REMINDERS.iter().map(|(text, about)| suggestion(format!("remind {text}"), *about));
    repeats.chain(reminders)
}

fn phrase_choices(before: &[&str], typed: &str, today: Date) -> Option<Choices> {
    if typed.starts_with(['#', '~', '!', '@']) || !is_about_a_task(&before.first()?.to_lowercase()) {
        return None;
    }
    let is = |word: &&str, wanted: &str| word.eq_ignore_ascii_case(wanted);
    let at = before.iter().rposition(|word| is(word, "every") || is(word, "remind"))?;
    let (first, phrase) = before[at..].split_first()?;
    if is(first, "remind") {
        return (at > 0 && phrase.is_empty()).then(|| Choices::from(0, REMINDERS.iter().map(told)));
    }
    let last = phrase.last().map(|word| word.to_lowercase()).unwrap_or_default();
    match phrase {
        [] => return Some(Choices::from(0, REPEATS.iter().map(told))),
        [_] if last.parse::<u32>().is_ok() => {
            let units = ["days", "weeks", "months", "years"];
            return Some(Choices::from(
                0,
                units.map(|unit| suggestion(unit, format!("every {last} {unit}"))),
            ));
        }
        [.., period, _] if last == "on" => match period.to_lowercase().as_str() {
            "month" | "months" => return Some(Choices::from(0, MONTH_DAYS.iter().map(told))),
            "week" | "weeks" => {
                let weekdays = REPEATS.iter().filter(|(day, _)| weekday_named(day).is_some());
                return Some(Choices::from(0, weekdays.map(told)));
            }
            _ => {}
        },
        _ if last == "until" => return Some(Choices::from(0, days(today).skip(2).map(without_mark))),
        _ => {}
    }
    let rule = Repeat::parse_on(&before[at..].join(" "), today)?;
    let mut more = Vec::new();
    match last.as_str() {
        "month" | "months" => {
            more.extend([("on 5", "on the 5th"), ("on last day", "the 28th, 30th or 31st")]);
        }
        "weeks" => more.push(("on mon", "on Mondays")),
        _ => {}
    }
    if rule.can_follow_finishing() && !rule.is_after_finishing() {
        more.push(("after finishing", "counted from the day you did it"));
    }
    if rule.is_endless() {
        more.extend([("until", "ends on a day"), ("10 times", "ends after 10 times")]);
    }
    Some(Choices::from(0, more.iter().map(told)))
}

fn is_amount(word: &str) -> bool {
    decimal(word.trim_start_matches(['+', '-'])).is_some()
}

fn is_measure(word: &str, known: &Known) -> bool {
    Vital::typed(word).is_some() || known.measures.contains_key(word)
}

fn without_mark(day: Suggestion) -> Suggestion {
    Suggestion { text: day.text.trim_start_matches('@').to_owned(), ..day }
}

fn first_words(known: &Known) -> impl Iterator<Item = Suggestion> {
    let more = [("note", "note An idea"), ("currency", "currency eur, your main currency")];
    let is_measured = |name: &str| known.measures.get(name).is_some_and(|measure| measure.latest.is_some());
    let is_command = |name: &str| RECIPES.iter().any(|recipe| recipe.word == name);
    let commands = every_command().suggestions.into_iter();
    commands
        .filter(move |command| !is_measured(&command.text))
        .chain(
            measures(known).filter(move |measure| is_measured(&measure.text) || !is_command(&measure.text)),
        )
        .chain(more.map(|(word, about)| suggestion(word, about)))
}

fn measures(known: &Known) -> impl Iterator<Item = Suggestion> {
    let built_in = VITALS.iter().filter(|vital| vital.words.contains(&vital.name));
    let own = known.measures.keys().filter(|name| Vital::named(name).is_none() && !is_from_the_watch(name));
    built_in.map(|vital| (vital.name, vital.unit)).chain(own.map(|name| (name.as_str(), ""))).map(
        |(name, usual)| {
            let measure = known.measures.get(name);
            let unit = measure.and_then(|measure| measure.unit.as_deref()).unwrap_or(usual);
            let about = match measure.and_then(|measure| measure.latest) {
                Some(latest) => format!("last time {}", vital::told(name, latest, unit)),
                None => format!("in {unit}"),
            };
            suggestion(name, about.trim())
        },
    )
}

fn accounts(known: &Known) -> impl Iterator<Item = Suggestion> {
    known.accounts.iter().map(|account| suggestion(&account.name, about_account(account)))
}

fn marked_accounts(before: &[&str], known: &Known) -> impl Iterator<Item = Suggestion> {
    let used: Vec<String> = before
        .iter()
        .filter_map(|word| known.account(word.strip_prefix('@')?))
        .map(|account| account.name.clone())
        .collect();
    known
        .accounts
        .iter()
        .filter(move |account| !used.contains(&account.name))
        .map(|account| suggestion(format!("@{}", account.name), about_account(account)))
}

fn about_account(account: &KnownAccount) -> String {
    format!("{}, {} {}", account.title, trimmed(account.balance), account.currency)
}

fn categories(known: &Known, mark: &str) -> impl Iterator<Item = Suggestion> {
    let mut used: Vec<(&String, usize)> =
        known.categories.iter().map(|(name, times)| (name, *times)).collect();
    used.sort_by_key(|(_, times)| std::cmp::Reverse(*times));
    used.into_iter().map(move |(name, times)| {
        let about = match times {
            0 => "in your budget".to_owned(),
            1 => "used once".to_owned(),
            times => format!("used {times} times"),
        };
        suggestion(format!("{mark}{name}"), about)
    })
}

fn goal_tags(known: &Known) -> impl Iterator<Item = Suggestion> {
    known.goals.iter().filter_map(|goal| {
        let title = slug(&goal.title);
        let mut parts = title.split('-').filter(|part| part.chars().count() > 2);
        let tag = parts.find(|part| known.goal(part) == Some(goal) && !known.tags.contains_key(*part))?;
        Some(suggestion(format!("#{tag}"), format!("for {}", goal.title)))
    })
}

fn task_tags(known: &Known) -> impl Iterator<Item = Suggestion> {
    let mut used: Vec<(&String, usize)> = known.tags.iter().map(|(name, times)| (name, *times)).collect();
    used.sort_by_key(|(_, times)| std::cmp::Reverse(*times));
    used.into_iter().map(|(name, times)| {
        let about = if times == 1 { "on one task".to_owned() } else { format!("on {times} tasks") };
        suggestion(format!("#{name}"), about)
    })
}

fn places(known: &Known) -> impl Iterator<Item = Suggestion> {
    let active = || known.lists.iter().filter(|list| list.is_active());
    let lists = active().map(|list| {
        let about = match list.open {
            0 => format!("{}, nothing open", list.title),
            open => format!("{}, {open} open", list.title),
        };
        suggestion(format!("~{}", slug(&list.title)), about)
    });
    let sections = active().flat_map(|list| {
        list.sections.iter().map(move |section| {
            let text = format!("~{}/{}", slug(&list.title), slug(section));
            suggestion(text, format!("{} / {section}", list.title))
        })
    });
    lists.chain(sections)
}

fn priorities() -> impl Iterator<Item = Suggestion> {
    let name = |priority: Priority| priority.name();
    Priority::ALL.into_iter().map(name).map(|name| suggestion(format!("!{name}"), format!("{name} priority")))
}

pub fn complete_day(typed: &str, today: Date) -> Completion {
    let typed = typed.to_lowercase();
    let intended = on_us_layout(&typed);
    let fits = |day: &Suggestion| {
        (day.text.starts_with(&typed) || day.text.starts_with(&intended)) && day.text != typed
    };
    Completion {
        start: 0,
        suggestions: days(today).map(without_mark).filter(fits).take(MOST_SHOWN).collect(),
    }
}

fn days(today: Date) -> impl Iterator<Item = Suggestion> {
    (0..=7).filter_map(move |ahead| {
        let day = today.checked_add(ahead.days()).ok()?;
        let name = match ahead {
            0 => "today".to_owned(),
            1 => "tomorrow".to_owned(),
            _ => day.strftime("%a").to_string().to_lowercase(),
        };
        Some(suggestion(format!("@{name}"), day.strftime("%A, %-d %B").to_string()))
    })
}

fn days_before(today: Date) -> impl Iterator<Item = Suggestion> {
    (0..=7).filter_map(move |back| {
        let day = today.checked_sub(back.days()).ok()?;
        let name = match back {
            0 => "today".to_owned(),
            1 => "yesterday".to_owned(),
            _ => day.strftime("%a").to_string().to_lowercase(),
        };
        Some(suggestion(format!("@{name}"), day.strftime("%A, %-d %B").to_string()))
    })
}

fn last_days(typed: &str, today: Date) -> Vec<Suggestion> {
    let Some((first, _)) = typed.trim_start_matches('@').split_once("..") else { return Vec::new() };
    let Some(start) = day_from_text(first, today) else { return Vec::new() };
    let told = |last: Date| {
        let name = |day: Date| day.strftime("%a %-d %b").to_string();
        format!("{} to {}, {} days", name(start), name(last), days_between(start, last) + 1)
    };
    let mut offered: Vec<Suggestion> = (1..=6)
        .filter_map(|further| {
            let last = start.checked_add(further.days()).ok()?;
            let name = last.strftime("%a").to_string().to_lowercase();
            Some(suggestion(format!("@{first}..{name}"), told(last)))
        })
        .collect();
    if let Some((_, last)) = several_days(typed.trim_start_matches('@'), today)
        && !offered.iter().any(|known| known.text.eq_ignore_ascii_case(typed))
    {
        offered.push(suggestion(typed, told(last)));
    }
    offered
}

fn periods(before: &[&str]) -> Vec<Suggestion> {
    let is_chosen = before.iter().any(|word| PERIODS.iter().any(|(period, _)| period == word));
    let periods = PERIODS.iter().filter(|_| !is_chosen);
    periods.map(|(word, about)| suggestion(*word, *about)).collect()
}

fn currencies(typed: &str, known: &Known) -> Choices {
    let mut used = vec![known.currency.as_str()];
    for account in &known.accounts {
        if !used.contains(&account.currency.as_str()) {
            used.push(&account.currency);
        }
    }
    let others = CURRENCIES.iter().copied().filter(|code| typed.len() > 1 && !used.contains(code));
    let about = |code: &str| {
        let holder = known.accounts.iter().find(|account| account.currency == code);
        match holder {
            _ if code == known.currency => "your main currency".to_owned(),
            Some(account) => format!("currency of {}", account.title),
            None => "currency".to_owned(),
        }
    };
    let mut codes: Vec<&str> = used.iter().copied().chain(others).collect();
    if let Some(finished) = codes.iter().copied().find(|code| code.eq_ignore_ascii_case(typed)) {
        codes = vec![finished];
    }
    Choices::from(0, codes.into_iter().map(|code| suggestion(code.to_lowercase(), about(code))))
}

fn phrases(input: &str, known: &Known) -> Vec<Suggestion> {
    let typed = input.to_lowercase();
    if typed.chars().count() < LEAST_FOR_FIRST_WORD {
        return Vec::new();
    }
    let mut found: Vec<_> =
        known.spending.iter().filter(|(text, _)| text.starts_with(&typed) && **text != typed).collect();
    found.sort_by_key(|(_, used)| std::cmp::Reverse(used.times));
    let about = |category: &Option<String>| match category {
        Some(category) => format!("paid before, {category}"),
        None => "paid before".to_owned(),
    };
    found.into_iter().map(|(_, used)| suggestion(&used.text, about(&used.category))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::capture::{CaptureKind, parse};
    use crate::{Change, Snapshot, Store, demo};
    use jiff::civil::date;
    use serde_json::Value;

    const SUNDAY: Date = date(2026, 12, 27);

    fn known() -> Known {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        demo::fill(&mut store, SUNDAY).unwrap();
        Snapshot::of(&store, SUNDAY, SUNDAY).known
    }

    fn offered(input: &str) -> Vec<String> {
        let texts = complete(input, SUNDAY, &known()).suggestions.into_iter();
        texts.map(|suggestion| suggestion.text).collect()
    }

    #[test]
    fn two_letters_offer_the_commands_and_measures_that_start_with_them() {
        assert_eq!(offered("we"), ["weight"]);
        assert_eq!(offered("bo"), ["book", "body-fat"]);
        assert_eq!(offered("BU"), ["budget"]);
        assert_eq!(offered("w"), Vec::<String>::new());
        assert_eq!(offered(""), Vec::<String>::new());
    }

    #[test]
    fn a_finished_word_is_not_offered_again() {
        assert_eq!(offered("weight"), Vec::<String>::new());
        assert_eq!(offered("weight 82.4 "), Vec::<String>::new());
    }

    #[test]
    fn an_english_word_typed_on_the_russian_layout_is_understood() {
        assert_eq!(offered("цу"), ["weight"]);
        assert_eq!(offered("Позвонить Юле ещь"), ["tomorrow"]);
        assert_eq!(offered("Coffee 4 usd №ащ"), ["#food"]);
        let completion = complete("Позвонить Юле ещь", SUNDAY, &known());
        assert_eq!(completion.apply("Позвонить Юле ещь", 0).unwrap(), "Позвонить Юле tomorrow ");
    }

    #[test]
    fn russian_tasks_are_left_alone() {
        for task in
            ["По", "Позвонить", "Купить хлеб", "Забрать посылку", "Оплатить счёт", "Врач", "Сходить в зал"]
        {
            assert_eq!(offered(task), Vec::<String>::new(), "{task}");
        }
    }

    #[test]
    fn commands_offer_what_can_follow_them() {
        assert!(offered("target ").contains(&"weight".to_owned()));
        assert_eq!(offered("balance ba"), ["bank"]);
        assert!(offered("budget ").contains(&"food".to_owned()));
        assert_eq!(offered("budget food 400 "), ["usd", "eur"]);
        assert_eq!(offered("bill Gym 30 usd "), ["monthly", "weekly", "yearly"]);
        assert_eq!(offered("bill Gym 30 usd monthly @tom"), ["@tomorrow"]);
    }

    #[test]
    fn a_transfer_offers_each_account_once() {
        assert!(offered("transfer 500 ").contains(&"@cash".to_owned()));
        let second = offered("transfer 500 @cash ");
        assert!(!second.contains(&"@cash".to_owned()) && second.contains(&"@savings".to_owned()));
    }

    #[test]
    fn marks_offer_days_accounts_goals_and_categories_where_they_make_sense() {
        assert_eq!(offered("Call Anna @"), ["@today", "@tomorrow", "@tue", "@wed", "@thu", "@fri"]);
        assert_eq!(offered("Write the page #la"), ["#launch"]);
        assert_eq!(offered("coffee 4 usd #ea"), ["#eating-out"]);
        assert_eq!(offered("coffee 4 usd @ca"), ["@cash", "@car-loan"]);
        assert_eq!(offered("coffee 4 usd #")[0], "#food", "the most used category comes first");
    }

    #[test]
    fn lists_sections_tags_and_priorities_are_offered_on_both_layouts() {
        assert_eq!(offered("Write it ~wo"), ["~work", "~work/website", "~work/clients"]);
        assert_eq!(offered("Write it ~work/w"), ["~work/website"]);
        assert_eq!(offered("Write it Ёцщкл/сд"), ["~work/clients"]);
        assert_eq!(offered("Write it !h"), ["!high"]);
        assert_eq!(offered("Write it #ca"), ["#calls"]);
        assert_eq!(offered("Write it @som"), ["@someday"]);
        assert_eq!(offered("~ho"), ["~home"]);
    }

    #[test]
    fn repeating_and_reminders_are_offered_step_by_step() {
        assert_eq!(offered("Water it eve")[..2], ["every day", "every weekday"]);
        assert_eq!(offered("Water it every 3 "), ["days", "weeks", "months", "years"]);
        assert_eq!(offered("Water it every 3 days "), ["after finishing", "until", "10 times"]);
        assert_eq!(offered("Pay it every month on "), ["1", "5", "15", "last day", "last fri"]);
        assert_eq!(offered("Train every 2 weeks on t"), ["tue", "thu"]);
        assert_eq!(offered("Call Olga remind 1"), ["10m", "1h", "1d"]);
        assert_eq!(offered("Remind Olga about "), Vec::<String>::new());
        assert_eq!(offered("Read every p"), Vec::<String>::new());
        assert_eq!(offered("weight every "), Vec::<String>::new());
    }

    fn task_from(line: &str) -> (String, String) {
        let capture = parse(line, SUNDAY, &known()).unwrap();
        let Some(Change::Set { fields, .. }) = capture.changes.into_iter().next_back() else {
            unreachable!()
        };
        let text = |name: &str| fields.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        (text("text"), text("repeat"))
    }

    #[test]
    fn repeating_and_reminders_are_offered_on_the_russian_layout() {
        assert_eq!(offered("Полить цветы уму")[0], "every day");
        let typed = "Полить цветы умукн 3 вф";
        let line = complete(typed, SUNDAY, &known()).apply(typed, 0).unwrap();
        assert_eq!(line, "Полить цветы every 3 days ");
        assert_eq!(task_from(&line), ("Полить цветы".to_owned(), "every 3 days".to_owned()));
        let typed = "Позвонить Юле куьштв 1";
        let line = complete(typed, SUNDAY, &known()).apply(typed, 0).unwrap();
        assert_eq!(line, "Позвонить Юле remind 10m ");
    }

    #[test]
    fn every_offered_rule_is_understood_when_accepted() {
        let known = known();
        let starts =
            ["Do it every ", "Do it every 2 weeks ", "Do it every month on ", "Do it every week on "];
        for start in starts {
            for index in 0..offered(start).len() {
                let line = complete(start, SUNDAY, &known).apply(start, index).unwrap();
                if line.ends_with("until ") {
                    continue;
                }
                let (text, rule) = task_from(&line);
                assert_eq!(text, "Do it", "{line}");
                assert!(!rule.is_empty(), "{line}");
            }
        }
    }

    #[test]
    fn money_typed_before_comes_back_whole() {
        assert_eq!(offered("din"), ["Dinner out"]);
        assert_eq!(offered("dinner o"), ["Dinner out"]);
        assert_eq!(complete("dinner o", SUNDAY, &known()).apply("dinner o", 0).unwrap(), "Dinner out ");
        assert_eq!(offered("Buy 2 t"), Vec::<String>::new());
    }

    #[test]
    fn a_whole_line_can_be_written_with_suggestions_only() {
        let known = known();
        let accept = |input: &str| complete(input, SUNDAY, &known).apply(input, 0).unwrap();
        let line = accept("Call Anna @tom");
        assert_eq!(parse(&line, SUNDAY, &known).unwrap().when, Some(date(2026, 12, 28)));
        let line = accept(&format!("{}4 u", accept("dinner o")));
        let line = accept(&format!("{line}#ea"));
        assert_eq!(line, "Dinner out 4 usd #eating-out ");
        assert_eq!(parse(&line, SUNDAY, &known).unwrap().kind, CaptureKind::Expense);
    }

    #[test]
    fn a_measure_or_a_target_never_offers_a_currency() {
        assert_eq!(offered("target weight 80 u"), Vec::<String>::new());
        assert_eq!(offered("weight 80 e"), Vec::<String>::new());
    }

    #[test]
    fn a_finished_currency_is_offered_nothing_longer() {
        assert_eq!(offered("coffee 4 usd"), Vec::<String>::new());
        assert_eq!(offered("coffee 4 гыв"), ["usd"]);
        assert!(offered("coffee 4 us").contains(&"usdt".to_owned()));
    }

    #[test]
    fn a_whole_line_typed_on_the_russian_layout_is_offered_in_english() {
        assert_eq!(offered("цушпре"), ["weight"]);
        assert_eq!(offered("цушпре 82ю4"), ["weight 82.4"]);
        assert_eq!(offered("ифдфтсу ифтл 1200 гыв"), ["balance bank 1200 usd"]);
        assert_eq!(offered("ищщл Дюна"), ["book Дюна"]);
        assert_eq!(offered("ишдд Аренда 800 гыв ьщтердн \"01-05"), ["bill Аренда 800 usd monthly @01-05"]);
        assert_eq!(offered("coffee 4 гыв")[0], "usd");
        assert_eq!(offered("вшттук щ"), ["Dinner out"]);
        assert_eq!(offered("book Дюна"), Vec::<String>::new());
    }

    #[test]
    fn every_offered_tag_and_account_is_understood_when_accepted() {
        let known = known();
        for tag in goal_tags(&known) {
            let capture = parse(&format!("Do it {}", tag.text), SUNDAY, &known).unwrap();
            assert!(capture.summary.contains(&tag.about), "{}", tag.text);
        }
        for account in accounts(&known) {
            let capture = parse(&format!("balance {} 100", account.text), SUNDAY, &known).unwrap();
            assert_eq!(capture.kind, CaptureKind::Balance);
            assert_eq!(capture.changes.len(), 1, "{} would be a new account", account.text);
        }
    }

    #[test]
    fn a_focus_record_is_offered_lengths_open_tasks_and_days_that_have_passed() {
        assert_eq!(offered("fo"), ["focus"]);
        assert_eq!(offered("focus ")[..2], ["25m", "45m"]);
        assert_eq!(offered("focus 45m pri"), ["Finish the pricing page", "Order the test prints"]);
        assert_eq!(offered("focus 45m finish the pr"), ["Finish the pricing page"]);
        assert_eq!(offered("focus 9:00-9:45 тгв"), [""; 0]);
        assert_eq!(offered("focus 45m зкшс"), ["Finish the pricing page"], "typed on the Russian layout");
        assert_eq!(offered("focus 45m Read 20 pages @y"), ["@yesterday"]);
        assert_eq!(offered("focus 45m Read 20 pages @")[..3], ["@today", "@yesterday", "@fri"]);
        assert_eq!(offered("ащсгы 45ь"), ["focus 45m"]);
        let input = "focus 1h 30m boo";
        let line = complete(input, SUNDAY, &known()).apply(input, 0);
        assert_eq!(line.as_deref(), Some("focus 1h 30m Book the dentist "));
    }

    #[test]
    fn progress_is_offered_the_names_of_habits_and_days_that_have_passed() {
        let water = KnownHabit {
            reference: "h1".to_owned(),
            title: "Water".to_owned(),
            daily: Some(DailyAmount::new(8.0, "glasses", None)),
        };
        let train = KnownHabit { reference: "h2".to_owned(), title: "Train".to_owned(), daily: None };
        let mut known = Known::default();
        known.habits = vec![water, train];
        let offered = |input: &str| {
            let completion = complete(input, SUNDAY, &known);
            completion.suggestions.into_iter().map(|one| (one.text, one.about)).collect::<Vec<_>>()
        };
        let pair = |text: &str, about: &str| (text.to_owned(), about.to_owned());
        assert_eq!(offered("did "), [pair("Water", "8 glasses"), pair("Train", "habit")]);
        assert_eq!(offered("did wa"), [pair("Water", "8 glasses")]);
        assert_eq!(offered("did цф"), [pair("Water", "8 glasses")], "typed on the Russian layout");
        assert_eq!(offered("did Water 3 @y")[0].0, "@yesterday");
    }

    #[test]
    fn every_command_is_listed_with_an_example() {
        let listed = every_command().suggestions;
        assert!(listed.len() > 10 && listed.iter().all(|command| command.about.starts_with(&command.text)));
    }
}
