use jiff::civil::Date;
use life_core::event::{Fields, Value};
use life_core::money::capitalized;
use life_core::schema::{self, Field, FieldType};
use life_core::text::length_text;
use life_core::{Change, Store};

const TITLES: &[&str] = &["text", "title", "name", "category"];
const SPEAK_FOR_THEMSELVES: &[&str] =
    &["day", "category", "type", "time", "month", "value", "unit", "minutes", "tags"];
const EXPECTED_AT_FIRST: &[(&str, &str)] =
    &[("state", "open"), ("state", "active"), ("state", "want"), ("top", "false")];

pub fn describe(change: &Change, store: &Store) -> String {
    let kind = change.kind();
    let reference = change.reference().unwrap_or_default();
    let known = store.record(kind, &reference).map(|record| &record.fields);
    match (change, known) {
        (Change::Drop { .. }, Some(fields)) => {
            format!("Remove {}", with_details(kind, fields, store, false))
        }
        (Change::Drop { .. }, None) => format!("Remove {kind} {reference}"),
        (Change::Set { fields, .. }, None) => {
            format!("New {}", with_details(kind, fields, store, true))
        }
        (Change::Set { fields, .. }, Some(known)) => {
            let edits: Vec<String> = fields
                .iter()
                .filter(|(name, value)| known.get(*name).unwrap_or(&Value::Null) != *value)
                .map(|(name, value)| edit(kind, name, known.get(name), value, store))
                .collect();
            let edits = if edits.is_empty() { "stays as it is".to_owned() } else { edits.join(", ") };
            format!("{} {}: {edits}", capitalized(&noun(kind, known)), title(kind, known, store))
        }
    }
}

fn edit(kind: &str, name: &str, before: Option<&Value>, after: &Value, store: &Store) -> String {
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
    let own_type = fields.get("type").and_then(Value::as_str);
    match (kind, own_type) {
        ("entry" | "transaction" | "item", Some(own_type)) => own_type.to_owned(),
        ("account", Some(own_type)) => format!("{own_type} account"),
        _ => kind.to_owned(),
    }
}

fn title(kind: &str, fields: &Fields, store: &Store) -> String {
    let named = TITLES.iter().find_map(|name| fields.get(*name)?.as_str());
    let referred = || {
        let own = schema::kind(kind)?.fields.iter().find(|field| field.required)?;
        Some(shown(Some(own), fields.get(own.name)?, store))
    };
    named.map(str::to_owned).or_else(referred).unwrap_or_default()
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
            || field.name == "currency"
            || (field.name == "type" && noun(kind, fields).contains(&text));
        if text.is_empty() || is_expected || is_said {
            continue;
        }
        let currency = fields.get("currency").and_then(Value::as_str);
        details.push(match (field.name, currency) {
            ("amount", Some(currency)) => format!("{text} {currency}"),
            (name, _) if SPEAK_FOR_THEMSELVES.contains(&name) => text,
            (name, _) => format!("{} {text}", name.replace('_', " ")),
        });
    }
    let noun = noun(kind, fields);
    if details.is_empty() {
        format!("{noun}: {title}")
    } else {
        format!("{noun}: {title}, {}", details.join(", "))
    }
}

fn field(kind: &str, name: &str) -> Option<&'static Field> {
    schema::kind(kind)?.fields.iter().find(|field| field.name == name)
}

fn shown(field: Option<&Field>, value: &Value, store: &Store) -> String {
    let text = match value {
        Value::Null => return String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => return flag.to_string(),
        Value::Array(names) => {
            let names = names.iter().filter_map(Value::as_str);
            return match field.map(|field| field.field_type) {
                Some(FieldType::Slugs) => names.map(|name| format!("#{name}")).collect::<Vec<_>>().join(" "),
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
        Some(FieldType::Day) => {
            text.parse().map_or(text, |day: Date| day.strftime("%a %-d %b %Y").to_string())
        }
        Some(FieldType::LongText) => text.split_whitespace().collect::<Vec<_>>().join(" "),
        Some(FieldType::RefTo(kind)) => store
            .record(kind, &text)
            .and_then(|record| TITLES.iter().find_map(|name| record.fields.get(*name)?.as_str()))
            .map_or(text, str::to_owned),
        _ => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use life_core::{Author, demo, fields};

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
        assert_eq!(store.next_undo().map(|(by, _)| by), Some(Author::Me));
    }
}
