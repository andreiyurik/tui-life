use jiff::civil::Date;
use life_core::countdown::Anchor;
use life_core::event::{Fields, Value};
use life_core::fields;
use life_core::habit::one_of;
use life_core::matrix::{INBOX_NAME, Matrix, Near, Quarter};
use life_core::money::{capitalized, exact_text, parse_amount};
use life_core::need::counted;
use life_core::occurrence::series_and_day;
use life_core::own_filter::Conditions;
use life_core::remind::{Reminder, moment_from_text, reminders_told};
use life_core::repeat::Repeat;
use life_core::schema::{self, Field, FieldType};
use life_core::tasks::Tasks;
use life_core::text::length_text;
use life_core::{Change, Store};
use rust_decimal::Decimal;
use std::collections::BTreeMap;

const TITLES: &[&str] = &["text", "title", "name", "category", "path"];
const SPEAK_FOR_THEMSELVES: &[&str] =
    &["day", "category", "type", "time", "month", "value", "unit", "minutes", "tags", "repeat"];
const LETTERS_BEFORE_AN_AMOUNT: usize = 60;
const PLACE_BY_HAND: &str = "order";
const EXPECTED_AT_FIRST: &[(&str, &str)] =
    &[("state", "open"), ("state", "active"), ("state", "want"), ("top", "false")];

pub fn describe(change: &Change, store: &Store) -> String {
    let kind = change.kind();
    let reference = change.reference().unwrap_or_default();
    let known = store.record(kind, &reference).map(|record| &record.fields);
    let one_date = series_and_day(&reference).filter(|_| kind == "entry" && known.is_none());
    if let (Some((series, day)), Change::Set { fields, .. }) = (one_date, change)
        && let Some(series) = store.record(kind, series)
    {
        let mut planned = series.fields.clone();
        planned.extend(fields! { "day": day });
        let name = format!("{} {}", noun(kind, &planned), title(kind, &planned, store));
        return format!(
            "{} on {}: {}",
            capitalized(&name),
            day_text(day),
            edits(kind, &planned, fields, store)
        );
    }
    if kind == "filter" {
        return filter(change, known, store);
    }
    match (change, known) {
        (Change::Drop { .. }, Some(fields)) => {
            format!("Remove {}", with_details(kind, fields, store, false))
        }
        (Change::Drop { .. }, None) => format!("Remove {kind} {reference}"),
        (Change::Set { fields, .. }, None) if kind == "matrix" => {
            format!("New rule for a {}", with_details(kind, fields, store, true))
        }
        (Change::Set { fields, .. }, None) => {
            format!("New {}", with_details(kind, fields, store, true))
        }
        (Change::Set { fields, .. }, Some(known)) => {
            let edits = edits(kind, known, fields, store);
            let (noun, title) = (capitalized(&noun(kind, known)), title(kind, known, store));
            match is_long(&title) {
                true => format!("{noun}: {edits}, in {title}"),
                false => format!("{noun} {title}: {edits}"),
            }
        }
    }
}

fn is_long(text: &str) -> bool {
    text.chars().count() > LETTERS_BEFORE_AN_AMOUNT
}

fn short_ones_first(mut parts: Vec<String>) -> Vec<String> {
    parts.sort_by_key(|part| is_long(part));
    parts
}

fn many(count: usize, noun: &str) -> String {
    let noun = match noun {
        "focus time" => "focus record",
        "field of the matrix" => "matrix rule",
        noun => noun,
    };
    match noun.strip_suffix('y').filter(|stem| !stem.ends_with(['a', 'e', 'o', 'u'])) {
        Some(stem) if count != 1 => format!("{count} {stem}ies"),
        _ => counted(count as i64, noun),
    }
}

fn amount_of(fields: &Fields) -> Option<(String, Decimal)> {
    let amount = match fields.get("amount")? {
        Value::String(text) => parse_amount(text)?,
        Value::Number(number) => parse_amount(&number.to_string())?,
        _ => return None,
    };
    Some((fields.get("currency")?.as_str()?.to_owned(), amount))
}

#[derive(Default)]
struct Alike {
    count: usize,
    amounts: BTreeMap<String, Decimal>,
    amounts_after: BTreeMap<String, Decimal>,
}

fn told_amounts(amounts: &BTreeMap<String, Decimal>) -> String {
    let told = amounts.iter().map(|(currency, amount)| format!("{} {currency}", exact_text(*amount)));
    told.collect::<Vec<_>>().join(" and ")
}

pub fn sum_of(changes: &[Change], store: &Store) -> String {
    let mut groups: BTreeMap<(&str, String), Alike> = BTreeMap::new();
    for change in changes {
        let known = change.reference().and_then(|own| store.record(change.kind(), &own));
        let known = known.map(|record| &record.fields);
        let (does, fields) = match (change, known) {
            (Change::Drop { .. }, known) => ("remove", known),
            (Change::Set { fields, .. }, None) => ("new", Some(fields)),
            (Change::Set { .. }, known) => ("change", known),
        };
        let noun = fields.map_or_else(|| change.kind().to_owned(), |fields| noun(change.kind(), fields));
        let alike = groups.entry((does, noun)).or_default();
        alike.count += 1;
        if let Some((currency, amount)) = fields.and_then(amount_of) {
            *alike.amounts.entry(currency).or_default() += amount;
        }
        if let (Change::Set { fields, .. }, Some(known)) = (change, known) {
            let mut after = known.clone();
            after.extend(fields.clone());
            if let Some((currency, amount)) = amount_of(&after) {
                *alike.amounts_after.entry(currency).or_default() += amount;
            }
        }
    }
    let told = groups.iter().map(|((does, noun), alike)| {
        let (before, after) = (told_amounts(&alike.amounts), told_amounts(&alike.amounts_after));
        let amounts = match (before.is_empty(), after.is_empty() || after == before) {
            (true, true) => String::new(),
            (false, true) => format!(", {before}"),
            (_, false) => format!(", {before} → {after}"),
        };
        format!("{does}: {}{amounts}", many(alike.count, noun))
    });
    capitalized(&told.collect::<Vec<_>>().join(" · "))
}

fn filter(change: &Change, known: Option<&Fields>, store: &Store) -> String {
    let tasks = Tasks::of(store, &[]);
    let asks = |fields: &Fields| Conditions::read(fields).unwrap_or_default().told(&tasks);
    let title = |fields: &Fields| title("filter", fields, store);
    let is_told_apart = |name: &str| matches!(name, "title" | "color" | "order");
    match (change, known) {
        (Change::Drop { reference, .. }, None) => format!("Remove filter {reference}"),
        (Change::Drop { .. }, Some(known)) => format!("Remove filter: {}, {}", title(known), asks(known)),
        (Change::Set { fields, .. }, None) => format!("New filter: {}, {}", title(fields), asks(fields)),
        (Change::Set { fields, .. }, Some(known)) => {
            let mut wanted = known.clone();
            wanted.extend(fields.clone());
            wanted.retain(|_, value| !value.is_null());
            let (before, after) = (asks(known), asks(&wanted));
            let others = fields.iter().filter(|(name, _)| is_told_apart(name));
            let others: Fields = others.map(|(name, value)| (name.clone(), value.clone())).collect();
            let told = match (before == after, others.is_empty()) {
                (true, _) => edits("filter", known, &others, store),
                (false, true) => format!("{before} → {after}"),
                (false, false) => format!("{}, {before} → {after}", edits("filter", known, &others, store)),
            };
            format!("Filter {}: {told}", title(known))
        }
    }
}

fn edits(kind: &str, known: &Fields, wanted: &Fields, store: &Store) -> String {
    let edits: Vec<String> = wanted
        .iter()
        .filter(|(name, value)| known.get(*name).unwrap_or(&Value::Null) != *value)
        .map(|(name, value)| {
            let edit = edit(kind, name, known.get(name), value, store);
            match known.get("currency").and_then(Value::as_str) {
                Some(currency) if name == "amount" && !wanted.contains_key("currency") => {
                    format!("{edit} {currency}")
                }
                _ => edit,
            }
        })
        .collect();
    let edits = short_ones_first(edits);
    if edits.is_empty() { "stays as it is".to_owned() } else { edits.join(", ") }
}

fn day_text(day: Date) -> String {
    day.strftime("%a %-d %b %Y").to_string()
}

fn edit(kind: &str, name: &str, before: Option<&Value>, after: &Value, store: &Store) -> String {
    if name == PLACE_BY_HAND {
        let among = match kind {
            "list" => "the lists",
            "filter" => "the filters",
            "habit" => "the habits",
            _ => "its list",
        };
        return format!("another place in {among}");
    }
    let field = field(kind, name);
    let shown = |value: &Value| match shown(field, value, store) {
        text if text.is_empty() => "nothing".to_owned(),
        text => text,
    };
    let name = name.replace('_', " ");
    match before.filter(|before| !before.is_null()) {
        Some(before) => format!("{name} {} → {}", shown(before), shown(after)),
        None => format!("{name} {}", shown(after)),
    }
}

fn noun(kind: &str, fields: &Fields) -> String {
    match (kind, own_type(fields)) {
        ("entry" | "transaction" | "item", Some(own_type)) => own_type.to_owned(),
        ("account", Some(own_type)) => format!("{own_type} account"),
        ("countdown", Some(own_type @ ("birthday" | "anniversary"))) => own_type.to_owned(),
        ("focus", _) => "focus time".to_owned(),
        ("matrix", _) => "field of the matrix".to_owned(),
        ("big_goal", _) => "big goal".to_owned(),
        ("tie", _) => "way to a big goal".to_owned(),
        ("tracked", _) => "choice for Health".to_owned(),
        _ => kind.to_owned(),
    }
}

fn title(kind: &str, fields: &Fields, store: &Store) -> String {
    let named = TITLES.iter().find_map(|name| fields.get(*name)?.as_str());
    let referred = || {
        let own = schema::kind(kind)?.fields.iter().find(|field| field.required)?;
        Some(shown(Some(own), fields.get(own.name)?, store))
    };
    let focused = || {
        let on = |name: &str| Some(shown(field(kind, name), fields.get(name)?, store));
        ["entry", "habit", "note"].into_iter().find_map(on).unwrap_or_else(|| "no task".to_owned())
    };
    let place = || Quarter::named(fields.get("place")?.as_str()?);
    if kind == "matrix"
        && let Some(quarter) = place()
    {
        return Matrix::of(store).rule(quarter).title.clone();
    }
    if kind == "focus" { focused() } else { named.map(str::to_owned).or_else(referred).unwrap_or_default() }
}

fn with_details(kind: &str, fields: &Fields, store: &Store, is_new: bool) -> String {
    let title = title(kind, fields, store);
    let known = schema::kind(kind).map_or(&[][..], |kind| kind.fields);
    let mut details = Vec::new();
    for field in known {
        let Some(value) = fields.get(field.name) else { continue };
        let text = shown(Some(field), value, store);
        let is_expected =
            is_new && EXPECTED_AT_FIRST.iter().any(|(name, usual)| *name == field.name && *usual == text);
        let is_said = text == title
            || ["place", PLACE_BY_HAND].contains(&field.name)
            || (field.name == "currency" && fields.contains_key("amount"))
            || (field.name == "type" && (noun(kind, fields).contains(&text) || kind == "countdown"))
            || (field.name == "unit" && kind == "habit");
        if text.is_empty() || is_expected || is_said {
            continue;
        }
        let currency = fields.get("currency").and_then(Value::as_str);
        details.push(match (field.name, currency) {
            ("amount", _) if kind == "portion" => amount_of_a_habit(fields, &text, store),
            ("of", _) if kind == "portion" => continue,
            ("amount", _) if kind == "habit" => {
                let unit = fields.get("unit").and_then(Value::as_str).unwrap_or_default();
                format!("{} a day", format!("{text} {unit}").trim_end())
            }
            ("day", _) if kind == "countdown" && own_type(fields) == Some("since") => format!("since {text}"),
            ("pinned", _) if text == "true" => "pinned".to_owned(),
            ("pinned", _) => continue,
            ("amount", Some(currency)) => format!("{text} {currency}"),
            ("round", _) if text == "true" => "a whole round".to_owned(),
            ("round", _) => continue,
            (name, _) if SPEAK_FOR_THEMSELVES.contains(&name) => text,
            (name, _) => format!("{} {text}", name.replace('_', " ")),
        });
    }
    let noun = noun(kind, fields);
    let details = short_ones_first(details).join(", ");
    match details.is_empty() {
        true => format!("{noun}: {title}"),
        false if is_long(&title) => format!("{noun}: {details}, {title}"),
        false => format!("{noun}: {title}, {details}"),
    }
}

fn own_type(fields: &Fields) -> Option<&str> {
    fields.get("type").and_then(Value::as_str)
}

fn amount_of_a_habit(fields: &Fields, amount: &str, store: &Store) -> String {
    let habit =
        fields.get("habit").and_then(Value::as_str).and_then(|habit| store.once_known("habit", habit));
    let unit = habit.and_then(|habit| habit.fields.get("unit")?.as_str()).unwrap_or_default();
    let count = fields.get("amount").and_then(Value::as_f64).unwrap_or_default();
    let unit = if count == 1.0 { one_of(unit) } else { unit };
    format!("{amount} {unit}").trim_end().to_owned()
}

fn field(kind: &str, name: &str) -> Option<&'static Field> {
    schema::kind(kind)?.fields.iter().find(|field| field.name == name)
}

fn shown(field: Option<&Field>, value: &Value, store: &Store) -> String {
    let text = match value {
        Value::Null => return String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => return flag.to_string(),
        Value::Array(names) if names.is_empty() && field.is_some_and(|field| field.name == "priorities") => {
            return "any".to_owned();
        }
        Value::Array(numbers) if field.is_some_and(|field| field.field_type == FieldType::Numbers) => {
            let told = numbers.iter().filter_map(Value::as_f64).map(life_core::capture::trimmed);
            return told.collect::<Vec<_>>().join(", ");
        }
        Value::Array(names) => {
            let names = names.iter().filter_map(Value::as_str);
            return match field.map(|field| field.field_type) {
                Some(FieldType::Slugs) if field.is_some_and(|field| field.name == "lists") => names
                    .map(|list| match list {
                        INBOX_NAME => "Inbox".to_owned(),
                        list => named(store, "list", list).unwrap_or_else(|| list.to_owned()),
                    })
                    .collect::<Vec<_>>()
                    .join(", "),
                Some(FieldType::Slugs) => names.map(|name| format!("#{name}")).collect::<Vec<_>>().join(" "),
                Some(FieldType::Reminders) => {
                    reminders_told(&names.filter_map(Reminder::parse).collect::<Vec<_>>())
                }
                _ => names.collect::<Vec<_>>().join(", "),
            };
        }
        Value::Number(number) if field.is_some_and(|field| field.field_type == FieldType::Minutes) => {
            let minutes = number.as_u64().and_then(|minutes| u32::try_from(minutes).ok());
            return minutes.map_or_else(|| number.to_string(), length_text);
        }
        Value::Number(number) => {
            return number.as_f64().map_or_else(|| number.to_string(), life_core::capture::trimmed);
        }
        other => other.to_string(),
    };
    match field.map(|field| field.field_type) {
        Some(FieldType::Day) => text.parse().map_or(text, day_text),
        Some(FieldType::DayOrMonthAndDay) => match (text.parse(), Anchor::parse(&text)) {
            (Ok(day), _) => day_text(day),
            (_, Some(anchor)) => anchor.first().strftime("%-d %B").to_string(),
            _ => text,
        },
        Some(FieldType::Repeat) => Repeat::parse(&text).map_or(text, |repeat| repeat.told()),
        Some(FieldType::Moment) => moment_from_text(&text)
            .map_or(text, |moment| moment.strftime("until %a %-d %b %H:%M").to_string()),
        Some(FieldType::LongText) => text.split_whitespace().collect::<Vec<_>>().join(" "),
        Some(FieldType::RefTo(kind)) => named(store, kind, &text).unwrap_or(text),
        Some(FieldType::Nearness) => Near::parse(&text).map_or(text, Near::told),
        _ => text,
    }
}

fn named(store: &Store, kind: &str, reference: &str) -> Option<String> {
    let record = store.once_known(kind, reference)?;
    TITLES.iter().find_map(|name| record.fields.get(*name)?.as_str()).map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use life_core::{Author, demo};

    fn store() -> (tempfile::TempDir, Store) {
        let folder = tempfile::tempdir().unwrap();
        let mut store = Store::open(folder.path(), "desktop").unwrap();
        demo::fill(&mut store, date(2026, 12, 27)).unwrap();
        (folder, store)
    }

    fn reference(store: &Store, kind: &str, title: &str) -> String {
        let holds = |record: &&life_core::store::Record| {
            TITLES.iter().any(|name| record.fields.get(*name).and_then(Value::as_str) == Some(title))
        };
        store.records(kind).find(holds).unwrap().reference.clone()
    }

    #[test]
    fn a_new_place_and_a_new_state_of_a_list_are_told_in_words() {
        let (_folder, store) = store();
        for (change, told) in [
            (
                Change::set("entry", "pricing-page", fields! { "order": "0jq5k" }),
                "Task Finish the pricing page: another place in its list",
            ),
            (
                Change::set("list", "work", fields! { "order": "0jq5k" }),
                "List Work: another place in the lists",
            ),
            (
                Change::set("list", "work", fields! { "sections": ["Website"], "state": "archived" }),
                "List Work: sections Website, Clients → Website, state active → archived",
            ),
            (Change::set("list", "work", fields! { "title": "Day job" }), "List Work: title Work → Day job"),
        ] {
            assert_eq!(describe(&change, &store), told);
        }
    }

    #[test]
    fn a_move_of_a_project_is_told_with_its_name_and_reason() {
        let (_folder, mut store) = store();
        let project = fields! { "list": "home", "state": "active" };
        store.commit(Author::Me, vec![Change::set("project", "home", project)]).unwrap();
        let wait = fields! {
            "state": "waiting", "waiting_for": "the photos from Olga", "ask_on": "2027-01-08",
        };
        assert_eq!(
            describe(&Change::set("project", "home", wait), &store),
            "Project Home: state active → waiting, waiting for the photos from Olga, ask on Fri 8 Jan 2027"
        );
    }

    #[test]
    fn a_new_record_is_told_with_everything_that_will_be_saved() {
        let (_folder, store) = store();
        let coffee = Change::create(
            "transaction",
            fields! {
                "type": "expense", "text": "Coffee", "amount": "4", "currency": "USD", "day": "2026-12-27",
                "category": "food", "account": "bank",
            },
        );
        assert_eq!(
            describe(&coffee, &store),
            "New expense: Coffee, 4 USD, Sun 27 Dec 2026, food, account Main bank"
        );
        let task = Change::create(
            "entry",
            fields! { "type": "task", "text": "Call Anna", "state": "open", "day": "2026-12-28" },
        );
        assert_eq!(describe(&task, &store), "New task: Call Anna, Mon 28 Dec 2026");
        let long = Change::create(
            "entry",
            fields! {
                "type": "task", "text": "Write", "state": "open", "list": "work", "section": "Website",
                "tags": ["calls", "deep-work"], "priority": "high", "minutes": 90, "details": "One\nTwo",
            },
        );
        assert_eq!(
            describe(&long, &store),
            "New task: Write, 1 h 30 min, priority high, list Work, section Website, #calls #deep-work, details One Two"
        );
    }

    #[test]
    fn an_edit_shows_the_old_and_the_new_value() {
        let (_folder, store) = store();
        let goal = reference(&store, "goal", "Launch the product");
        let change = Change::set("goal", &goal, fields! { "target": 10, "plan": Value::Null });
        let told = describe(&change, &store);
        assert!(told.starts_with("Goal Launch the product: target 8 → 10, plan If it is 9:00"), "{told}");
        assert!(told.ends_with("→ nothing"), "{told}");
    }

    #[test]
    fn repeats_and_reminders_are_told_in_plain_words() {
        let (_folder, mut store) = store();
        let fields = fields! {
            "type": "event", "text": "Yoga", "state": "open", "day": "2027-01-01", "time": "19:00",
            "repeat": "every 2 weeks on fri", "remind": ["10m", "1d"],
        };
        let yoga = Change::set("entry", "yoga", fields);
        assert_eq!(
            describe(&yoga, &store),
            "New event: Yoga, Fri 1 Jan 2027, 19:00, every 2 weeks on Friday, remind 10 min before and 1 day before"
        );
        store.commit(Author::Me, vec![yoga]).unwrap();
        for (reference, fields, told) in [
            (
                "yoga/2027-01-15",
                fields! { "day": "2027-01-16", "time": "20:00" },
                "Event Yoga on Fri 15 Jan 2027: day Fri 15 Jan 2027 → Sat 16 Jan 2027, time 19:00 → 20:00",
            ),
            (
                "yoga/2027-01-29",
                fields! { "state": "dropped" },
                "Event Yoga on Fri 29 Jan 2027: state open → dropped",
            ),
            (
                "yoga",
                fields! { "repeat": "every fri", "snooze": "2027-01-01T18:55" },
                "Event Yoga: repeat every 2 weeks on Friday → every Friday, snooze until Fri 1 Jan 18:55",
            ),
        ] {
            assert_eq!(describe(&Change::set("entry", reference, fields), &store), told);
        }
    }

    #[test]
    fn focus_time_is_told_with_the_name_of_its_task() {
        let (_folder, mut store) = store();
        let fields = fields! {
            "day": "2026-12-27", "time": "09:00", "minutes": 45, "entry": "pricing-page", "round": true,
        };
        let record = Change::set("focus", "one", fields);
        assert_eq!(
            describe(&record, &store),
            "New focus time: Finish the pricing page, Sun 27 Dec 2026, 45 min, 09:00, a whole round"
        );
        store.commit(Author::Me, vec![record]).unwrap();
        let longer = Change::set("focus", "one", fields! { "minutes": 60 });
        assert_eq!(describe(&longer, &store), "Focus time Finish the pricing page: minutes 45 min → 1 h");
        let free = Change::create("focus", fields! { "day": "2026-12-27", "minutes": 20 });
        assert_eq!(describe(&free, &store), "New focus time: no task, Sun 27 Dec 2026, 20 min");
        let water = fields! { "day": "2026-12-27", "minutes": 20, "entry": "water-plants/2026-12-31" };
        assert!(describe(&Change::create("focus", water), &store).contains("Water the plants"));
    }

    #[test]
    fn a_rule_of_the_matrix_is_told_as_a_rule() {
        let (_folder, mut store) = store();
        let fields = fields! {
            "place": "important", "date": "later than 7 days", "priorities": ["high", "top"],
            "lists": ["work", "inbox"],
        };
        let rule = Change::create("matrix", fields);
        assert_eq!(
            describe(&rule, &store),
            "New rule for a field of the matrix: Important, not urgent, priorities high, top, \
             date not within 7 days, lists Work, Inbox"
        );
        store.commit(Author::Me, vec![rule]).unwrap();
        let change =
            fields! { "title": "Plan it", "date": "within 1 day", "priorities": Vec::<String>::new() };
        assert_eq!(
            describe(&Change::set("matrix", "important", change), &store),
            "Field of the matrix Important, not urgent: title Plan it, \
             date not within 7 days → within 1 day, priorities high, top → any"
        );
    }

    #[test]
    fn habits_with_amounts_and_countdowns_are_told_in_plain_words() {
        let (_folder, mut store) = store();
        let habit = fields! {
            "title": "Tea", "per_week": 5, "since": "2026-12-27", "state": "active", "amount": 3, "unit": "cups",
            "part_of_day": "morning", "remind": ["09:00", "15:00"],
        };
        let habit = Change::set("habit", "tea", habit);
        assert_eq!(
            describe(&habit, &store),
            "New habit: Tea, per week 5, since Sun 27 Dec 2026, 3 cups a day, part of day morning, remind 09:00, 15:00"
        );
        store.commit(Author::Me, vec![habit]).unwrap();
        let portion = |amount: f64| {
            Change::create(
                "portion",
                fields! { "habit": "tea", "day": "2026-12-27", "amount": amount, "of": 3 },
            )
        };
        let countdown = |kind: &str, title: &str, day: &str, more: Fields| {
            let mut fields = fields! { "title": title, "type": kind, "day": day, "state": "active" };
            fields.extend(more);
            Change::create("countdown", fields)
        };
        let pinned = fields! { "pinned": true, "show": "7 days before" };
        for (change, told) in [
            (portion(1.0), "New portion: Tea, Sun 27 Dec 2026, 1 cup"),
            (portion(1.5), "New portion: Tea, Sun 27 Dec 2026, 1.5 cups"),
            (Change::set("habit", "tea", fields! { "order": "m" }), "Habit Tea: another place in the habits"),
            (Change::set("habit", "tea", fields! { "amount": 4 }), "Habit Tea: amount 3 → 4"),
            (
                countdown("birthday", "Anna", "1996-04-03", Fields::new()),
                "New birthday: Anna, Wed 3 Apr 1996",
            ),
            (countdown("birthday", "Lea", "02-29", Fields::new()), "New birthday: Lea, 29 February"),
            (
                countdown("since", "Quit smoking", "2026-02-20", Fields::new()),
                "New countdown: Quit smoking, since Fri 20 Feb 2026",
            ),
            (
                countdown("day", "Trip to Lisbon", "2027-05-12", pinned),
                "New countdown: Trip to Lisbon, Wed 12 May 2027, show 7 days before, pinned",
            ),
        ] {
            assert_eq!(describe(&change, &store), told);
        }
    }

    #[test]
    fn a_filter_is_told_as_what_it_asks_for() {
        let (_folder, mut store) = store();
        let fields = fields! {
            "title": "Calls", "lists": ["work", "inbox"], "folders": ["House"], "tags": ["calls"],
            "priorities": ["high", "top"], "dates": ["late", "next 3 days"], "words": "bank", "repeats": false,
        };
        let calls = Change::set("filter", "calls", fields);
        assert_eq!(
            describe(&calls, &store),
            "New filter: Calls, in Work, Inbox or the folder House; #calls; high priority or the top task; \
             late or in the next 3 days; \"bank\" in the title; does not repeat"
        );
        store.commit(Author::Me, vec![calls]).unwrap();
        store
            .commit(
                Author::Me,
                vec![Change::set("filter", "tea", fields! { "title": "Tea", "words": "tea" })],
            )
            .unwrap();
        for (change, told) in [
            (
                Change::set(
                    "filter",
                    "tea",
                    fields! { "words": Value::Null, "tags": ["tea", "home"], "title": "Hot" },
                ),
                "Filter Tea: title Tea → Hot, \"tea\" in the title → #tea or #home",
            ),
            (Change::set("filter", "tea", fields! { "color": "red" }), "Filter Tea: color red"),
            (
                Change::set("filter", "tea", fields! { "order": "0jq5k" }),
                "Filter Tea: another place in the filters",
            ),
            (Change::set("filter", "tea", fields! { "words": "tea" }), "Filter Tea: stays as it is"),
            (Change::drop("filter", "tea"), "Remove filter: Tea, \"tea\" in the title"),
        ] {
            assert_eq!(describe(&change, &store), told);
        }
    }

    #[test]
    fn a_last_day_is_told_with_its_name() {
        let (_folder, mut store) = store();
        let fields = fields! {
            "type": "task", "text": "Trip", "state": "open", "day": "2027-01-05", "last_day": "2027-01-09",
        };
        let trip = Change::set("entry", "trip", fields);
        assert_eq!(describe(&trip, &store), "New task: Trip, Tue 5 Jan 2027, last day Sat 9 Jan 2027");
        store.commit(Author::Me, vec![trip]).unwrap();
        let longer = Change::set("entry", "trip", fields! { "last_day": "2027-01-10" });
        assert_eq!(describe(&longer, &store), "Task Trip: last day Sat 9 Jan 2027 → Sun 10 Jan 2027");
    }

    #[test]
    fn amounts_stand_before_a_long_title() {
        let (_folder, mut store) = store();
        let title = "Paper for the printer ".repeat(12);
        let expense = |amount: &str| {
            fields! { "type": "expense", "text": title.trim(), "amount": amount, "currency": "USD", "day": "2026-12-27" }
        };
        let told = describe(&Change::create("transaction", expense("900")), &store);
        assert!(told.starts_with("New expense: 900 USD, "), "{told}");
        store.commit(Author::Me, vec![Change::set("transaction", "paper", expense("9"))]).unwrap();
        let more = fields! { "amount": "900", "text": format!("{} again", title.trim()) };
        let told = describe(&Change::set("transaction", "paper", more), &store);
        assert!(told.starts_with("Expense: amount 9 → 900 USD, "), "{told}");
        assert!(
            describe(&Change::drop("transaction", "paper"), &store).starts_with("Remove expense: 9 USD, ")
        );
    }

    #[test]
    fn the_currency_of_a_new_account_is_told() {
        let (_folder, store) = store();
        let account = fields! { "name": "yen", "type": "cash", "currency": "JPY", "state": "open" };
        let told = describe(&Change::set("account", "yen", account), &store);
        assert!(told.contains("JPY"), "{told}");
    }

    #[test]
    fn a_removal_names_the_record_and_not_its_reference() {
        let (_folder, store) = store();
        let rent = reference(&store, "transaction", "Rent");
        let told = describe(&Change::drop("transaction", rent), &store);
        assert!(told.starts_with("Remove expense: Rent, 850 USD, "), "{told}");
    }

    #[test]
    fn every_record_of_the_example_can_be_described() {
        let (_folder, store) = store();
        for kind in schema::KINDS {
            for record in store.records(kind.name) {
                let told = describe(&Change::drop(kind.name, &record.reference), &store);
                assert!(!told.contains(": ,") && !told.ends_with(": "), "{told}");
            }
        }
        assert!(store.next_undo().is_none());
    }
}
