use super::{EntryLine, LineKind, count};
use jiff::civil::Date;
use life_core::Snapshot;
use life_core::calendar::{Plan, PlanKind};
use life_core::today::Entry;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DayMarks {
    pub day: Date,
    pub events: i32,
    pub tasks: i32,
    pub dues: i32,
    pub expected_dues: i32,
    pub done: i32,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DueLine {
    pub kind: LineKind,
    pub text: String,
    pub is_expected: bool,
    pub bill: Option<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DayPage {
    pub day: Date,
    pub golden: Option<String>,
    pub dues: Vec<DueLine>,
    pub entries: Vec<EntryLine>,
}

impl DayMarks {
    pub(super) fn of(day: Date, plans: &[Plan]) -> Self {
        let with = |matches: &dyn Fn(&Plan) -> bool| count(plans.iter().filter(|plan| matches(plan)).count());
        let is_due = |plan: &Plan| matches!(plan.kind, PlanKind::Bill | PlanKind::Deadline);
        Self {
            day,
            events: with(&|plan| !plan.done && plan.kind == PlanKind::Event),
            tasks: with(&|plan| !plan.done && plan.kind == PlanKind::Task),
            dues: with(&|plan| is_due(plan) && !plan.expected),
            expected_dues: with(&|plan| is_due(plan) && plan.expected),
            done: with(&|plan| plan.done),
        }
    }
}

impl DayPage {
    pub(crate) fn of(day: Date, entries: &[Entry], golden: Option<String>, data: &Snapshot) -> Self {
        let dues = data.calendar.due_on(day).map(|plan| DueLine {
            kind: if plan.kind == PlanKind::Bill { LineKind::Bill } else { LineKind::Deadline },
            text: plan.text.clone(),
            is_expected: plan.expected,
            bill: (plan.kind == PlanKind::Bill && !plan.expected).then(|| plan.reference.clone()),
        });
        Self {
            day,
            golden,
            dues: dues.collect(),
            entries: entries.iter().map(|entry| EntryLine::of(entry, data)).collect(),
        }
    }
}
