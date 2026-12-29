use super::{Capture, CaptureKind, Context, Known, Part, strip_prefix_ignoring_case};
use crate::event::Change;
use crate::fields;
use crate::layout::on_us_layout;
use crate::project::{DECISION, FACT};
use crate::schema::slug;
use crate::tasks::List;

const KEPT_NOTES: [&str; 2] = [DECISION, FACT];
const MOST_PLACES_TOLD: usize = 5;

pub(super) enum Read {
    Note(Box<Capture>),
    Refused(String),
    SomethingElse,
}

#[derive(Clone)]
struct Place<'a> {
    list: &'a List,
    section: Option<&'a str>,
}

impl<'a> Place<'a> {
    fn named(typed: &str, known: &'a Known) -> Result<Self, String> {
        let (name, section) = typed.split_once('/').map_or((typed, ""), |(name, section)| (name, section));
        let named = || known.lists.iter().filter(|list| list.is_named(name));
        let Some(list) = named().find(|list| list.is_active()).or_else(|| named().next()) else {
            let every = known.lists.iter().filter(|list| list.is_active()).flat_map(Self::inside);
            return Err(format!("There is no list \"{name}\". {}", nearest(typed, every.collect())));
        };
        if slug(section).is_empty() {
            return Ok(Self { list, section: None });
        }
        let Some(section) = list.section(section) else {
            let told = nearest(typed, Self::inside(list).collect());
            return Err(format!("There is no section \"{section}\" in {}. {told}", list.title));
        };
        Ok(Self { list, section: Some(section) })
    }

    fn of_target(context: Context<'a>, is_kept: bool) -> Option<Self> {
        let target = context.target.filter(|target| target.is_about_projects || is_kept)?;
        let list = context.known.lists.iter().find(|list| Some(&list.reference) == target.list.as_ref())?;
        Some(Self { list, section: target.section.as_deref() })
    }

    fn inside(list: &'a List) -> impl Iterator<Item = Self> {
        let sections = list.sections.iter().map(|section| Some(section.as_str()));
        std::iter::once(None).chain(sections).map(move |section| Self { list, section })
    }

    fn typed(&self) -> String {
        let list = slug(&self.list.title);
        self.section.map_or_else(|| format!("~{list}"), |section| format!("~{list}/{}", slug(section)))
    }

    fn told(&self) -> String {
        let title = &self.list.title;
        self.section.map_or_else(|| format!("in {title}"), |section| format!("in {title} / {section}"))
    }
}

fn nearest(typed: &str, places: Vec<Place<'_>>) -> String {
    let typed = typed.to_lowercase();
    let far = |place: &Place<'_>| {
        let name = place.typed().split_off(1);
        let is_begun = typed.chars().count() > 1 && name.starts_with(&typed);
        let length = name.chars().count().max(typed.chars().count());
        let typos = typos_between(&typed, &name);
        (is_begun || typos <= (length / 3).max(1)).then_some((!is_begun, typos))
    };
    let near = places.iter().filter_map(|place| Some((far(place)?, place))).min_by_key(|(far, _)| *far);
    if let Some((_, place)) = near {
        return format!("The nearest is {}", place.typed());
    }
    use_one_of(&places)
}

fn use_one_of(places: &[Place<'_>]) -> String {
    if places.is_empty() {
        return "There is none yet, project Website makes one".to_owned();
    }
    let names: Vec<String> = places.iter().take(MOST_PLACES_TOLD).map(Place::typed).collect();
    format!("Use one of {}", names.join(", "))
}

fn typos_between(one: &str, other: &str) -> usize {
    let (one, other): (Vec<char>, Vec<char>) = (one.chars().collect(), other.chars().collect());
    let mut rows: Vec<Vec<usize>> = vec![(0..=other.len()).collect()];
    for (at, letter) in one.iter().enumerate() {
        let mut row = vec![at + 1];
        for (beside, wanted) in other.iter().enumerate() {
            let changed = rows[at][beside] + usize::from(letter != wanted);
            let mut least = changed.min(rows[at][beside + 1] + 1).min(row[beside] + 1);
            let is_swapped = at > 0 && beside > 0 && one[at - 1] == *wanted && other[beside - 1] == *letter;
            if is_swapped {
                least = least.min(rows[at - 1][beside - 1] + 1);
            }
            row.push(least);
        }
        rows.push(row);
    }
    rows[one.len()][other.len()]
}

fn kept_word(input: &str) -> Option<(&'static str, &str)> {
    let input = input.trim_start();
    KEPT_NOTES.into_iter().find_map(|kept| {
        let end = input.char_indices().nth(kept.len() + 1).map_or(input.len(), |(at, _)| at);
        let (typed, rest) = input.split_at(end);
        let typed = on_us_layout(typed).to_lowercase();
        (typed.strip_suffix(':') == Some(kept)).then(|| (kept, rest.trim()))
    })
}

fn typed_note(input: &str) -> Option<&str> {
    ["- ", "– ", "note "].iter().find_map(|prefix| strip_prefix_ignoring_case(input, prefix))
}

fn keeps(word: &str) -> bool {
    word.starts_with('#') && KEPT_NOTES.contains(&slug(word).as_str())
}

fn is_a_name(word: &str) -> bool {
    word.strip_prefix('~').is_some_and(|name| name.starts_with(char::is_alphabetic))
}

pub fn starts_a_kept_note(input: &str) -> bool {
    kept_word(input).is_some()
}

pub fn kept_word_without_a_colon(input: &str) -> Option<&'static str> {
    let (word, _) = input.trim_start().split_once(char::is_whitespace)?;
    let word = on_us_layout(word).to_lowercase();
    KEPT_NOTES.into_iter().find(|kept| word == *kept)
}

pub fn kept_note_without_a_list(input: &str, known: &Known) -> Option<String> {
    let words = || input.split_whitespace();
    let is_named = |word: &str| {
        word.strip_prefix('~').is_some_and(|name| is_a_name(word) || Place::named(name, known).is_ok())
    };
    typed_note(input.trim())?;
    (words().any(keeps) && !words().any(is_named))
        .then(|| format!("No project is named, so none got this. {}", every_list(known)))
}

fn every_list(known: &Known) -> String {
    let lists = known.lists.iter().filter(|list| list.is_active());
    use_one_of(&lists.map(|list| Place { list, section: None }).collect::<Vec<_>>())
}

pub(super) fn read(input: &str, context: Context<'_>) -> Read {
    let kept = kept_word(input);
    let Some(typed) = kept.map(|(_, rest)| rest).or_else(|| typed_note(input)) else {
        return Read::SomethingElse;
    };
    let words: Vec<&str> = typed.split(' ').collect();
    let is_kept = kept.is_some() || words.iter().any(|word| keeps(word));
    let mut named = None;
    for (at, word) in words.iter().enumerate() {
        let Some(name) = word.strip_prefix('~').filter(|name| !name.is_empty()) else { continue };
        match Place::named(name, context.known) {
            Ok(place) => named = named.or(Some((at, place))),
            Err(reason) if is_kept && is_a_name(word) => return Read::Refused(reason),
            Err(_) => {}
        }
    }
    let is_tag = |word: &str| word.starts_with('#') && !slug(word).is_empty();
    let is_read = |at: usize| named.as_ref().is_some_and(|(place, _)| *place == at) || is_tag(words[at]);
    let is_empty = typed.is_empty() || (0..words.len()).all(is_read);
    let place = named.as_ref().map(|(_, place)| place.clone());
    let place = place.or_else(|| Place::of_target(context, kept.is_some()));
    if let Some((kept, _)) = kept {
        if is_empty {
            return Read::Refused(format!("Write the {kept} after {kept}: in the same line"));
        }
        if place.is_none() {
            return Read::Refused(format!("No project is named. {}", every_list(context.known)));
        }
    }
    let day = context.planned;
    let mut fields = fields! { "type": "note", "state": "open", "day": day };
    let mut parts = Vec::new();
    let mut text = typed.to_owned();
    if let Some(place) = place.filter(|_| !is_empty) {
        let mut tags: Vec<String> = kept.iter().map(|(tag, _)| (*tag).to_owned()).collect();
        for tag in words.iter().filter(|word| is_tag(word)).map(|word| slug(word)) {
            if !tags.contains(&tag) {
                tags.push(tag);
            }
        }
        text = (0..words.len()).filter(|at| !is_read(*at)).map(|at| words[at]).collect::<Vec<_>>().join(" ");
        fields.extend(fields! { "list": place.list.reference });
        if let Some(section) = place.section {
            fields.extend(fields! { "section": section });
        }
        parts.push(Part::new(place.told()));
        if !tags.is_empty() {
            parts.push(Part::new(tags.iter().map(|tag| format!("#{tag}")).collect::<Vec<_>>().join(" ")));
            fields.extend(fields! { "tags": tags });
        }
    }
    let told = std::iter::once(text.as_str()).chain(parts.iter().map(|part| part.text.as_str()));
    let summary = told.collect::<Vec<_>>().join(", ");
    fields.extend(fields! { "text": text });
    let change = Change::create("entry", fields);
    Read::Note(Box::new(Capture::one(CaptureKind::Note, summary, Some(day), change).with_parts(parts)))
}
