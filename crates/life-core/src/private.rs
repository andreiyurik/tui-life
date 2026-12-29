use crate::calendar::{Plan, PlanKind};
use crate::goal::GoalNow;
use crate::health::is_about_the_body;
use crate::need::{Need, NeedType};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Private {
    Money,
    Health,
}

impl Private {
    pub const ALL: [Self; 2] = [Self::Money, Self::Health];

    pub fn name(self) -> &'static str {
        match self {
            Self::Money => "money",
            Self::Health => "health",
        }
    }

    pub fn named(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|private| private.name().eq_ignore_ascii_case(word))
    }

    pub fn of_kind(kind: &str) -> Option<Self> {
        match kind {
            "transaction" | "balance" | "account" | "budget" | "bill" | "rate" => Some(Self::Money),
            "measure" | "target" | "tracked" => Some(Self::Health),
            _ => None,
        }
    }

    pub fn of_goal(goal: &GoalNow) -> Option<Self> {
        match goal {
            goal if goal.follows_money => Some(Self::Money),
            goal if is_about_the_body(&goal.measure, &goal.unit) => Some(Self::Health),
            _ => None,
        }
    }

    fn of_goal_named(reference: &str, goals: &[GoalNow]) -> Option<Self> {
        Self::of_goal(goals.iter().find(|goal| goal.reference == reference)?)
    }

    pub fn of_need(need: &Need, goals: &[GoalNow]) -> Option<Self> {
        match need.need_type {
            NeedType::Bill | NeedType::Balances | NeedType::Rate | NeedType::Budget => Some(Self::Money),
            NeedType::Tape | NeedType::Weigh => Some(Self::Health),
            NeedType::Deadline | NeedType::Behind => Self::of_goal_named(&need.about, goals),
            NeedType::Ask | NeedType::Review => None,
        }
    }

    pub fn of_plan(plan: &Plan, goals: &[GoalNow]) -> Option<Self> {
        match plan.kind {
            PlanKind::Bill => Some(Self::Money),
            PlanKind::Deadline => Self::of_goal_named(&plan.reference, goals),
            PlanKind::Countdown | PlanKind::Event | PlanKind::Task => None,
        }
    }
}
