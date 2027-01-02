use jiff::civil::Date;
use life_core::capture::{CaptureKind, Known, RECIPES, recipe_for};
use life_core::complete::complete;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Suggested {
    pub line: String,
    pub shown: String,
}

const KINDS_TO_BEGIN_WITH: [CaptureKind; 3] = [CaptureKind::Task, CaptureKind::Expense, CaptureKind::Measure];

#[uniffi::export]
pub fn first_lines() -> Vec<String> {
    let line = |kind: CaptureKind| RECIPES.iter().find(|recipe| recipe.makes == kind.name());
    KINDS_TO_BEGIN_WITH.into_iter().filter_map(line).map(|recipe| recipe.example.to_owned()).collect()
}

pub(crate) fn is_unfinished_command(text: &str) -> bool {
    text.split_whitespace().count() == 1 && recipe_for(text).is_some()
}

pub(crate) fn whole(summary: &str) -> &str {
    summary.trim_end_matches(", next")
}

pub(crate) fn suggestions(text: &str, today: Date, known: &Known) -> Vec<Suggested> {
    let completion = complete(text, today, known);
    let suggestions = completion.suggestions.iter().enumerate().filter_map(|(index, suggestion)| {
        Some(Suggested { line: completion.apply(text, index)?, shown: suggestion.text.clone() })
    });
    suggestions.collect()
}

pub(crate) fn example_for(text: &str, kind: Option<CaptureKind>) -> Option<String> {
    let is_missed_command = is_unfinished_command(text) || kind.is_none_or(|kind| kind == CaptureKind::Task);
    let recipe = recipe_for(text).filter(|_| is_missed_command)?;
    Some(format!("Try: {}", recipe.example))
}
