use jiff::civil::Date;
use life_core::capture::{CaptureKind, Known, RECIPES, parse_for, recipe_for};
use life_core::complete::complete;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Suggested {
    pub line: String,
    pub shown: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Preview {
    pub kind: String,
    pub summary: String,
    pub day: Option<Date>,
}

#[derive(Clone, Debug, Default, PartialEq, uniffi::Record)]
pub struct Understanding {
    pub preview: Option<Preview>,
    pub hint: Option<String>,
    pub suggestions: Vec<Suggested>,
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

pub(crate) fn understand(text: &str, planned: Date, today: Date, known: &Known) -> Understanding {
    let completion = complete(text, today, known);
    let suggestions = completion.suggestions.iter().enumerate().filter_map(|(index, suggestion)| {
        Some(Suggested { line: completion.apply(text, index)?, shown: suggestion.text.clone() })
    });
    let suggestions = suggestions.collect();
    let recipe = recipe_for(text);
    let example = recipe.map(|recipe| format!("Try: {}", recipe.example));
    if is_unfinished_command(text) {
        return Understanding { preview: None, hint: example, suggestions };
    }
    let capture = parse_for(text, planned, today, known);
    let is_missed_command = capture.as_ref().is_none_or(|capture| capture.kind == CaptureKind::Task);
    Understanding {
        preview: capture.map(|capture| Preview {
            kind: capture.kind.name().to_owned(),
            summary: whole(&capture.summary).to_owned(),
            day: capture.when,
        }),
        hint: example.filter(|_| is_missed_command),
        suggestions,
    }
}
