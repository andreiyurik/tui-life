use super::today::care_for_goal;
use super::{Care, count};
use life_core::Snapshot;
use life_core::big_goal::{
    BigGoal, CLIMBER, Form, Next, SHAPES, SIGNS, Slope, State, TENT, by_told, name_of_sign, picture_of_sign,
};
use life_core::goal::GoalNow;
use life_core::text::value_text;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GoalsPage {
    pub big: Vec<BigGoalLine>,
    pub small: Vec<GoalLine>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct BigGoalLine {
    pub reference: String,
    pub title: String,
    pub sign: String,
    pub hue: i32,
    pub shape: String,
    pub share: f64,
    pub is_waiting: bool,
    pub is_still: bool,
    pub state: String,
    pub step: Option<StepLine>,
    pub without_a_step: String,
    pub by: Option<String>,
    pub why: Option<String>,
    pub number: Option<String>,
    pub milestones: Vec<MilestoneLine>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct StepLine {
    pub reference: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MilestoneLine {
    pub reference: String,
    pub title: String,
    pub by: Option<String>,
    pub is_done: bool,
    pub is_passed_by_itself: bool,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct SignPicture {
    pub name: String,
    pub spoken: String,
    pub rows: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Spot {
    pub x: f32,
    pub height: f32,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct SlopeLine {
    pub outline: Vec<Spot>,
    pub edge: Vec<Spot>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MountainForm {
    pub shape: String,
    pub summit: f32,
    pub has_snow: bool,
    pub slopes: Vec<SlopeLine>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GoalLine {
    pub reference: String,
    pub title: String,
    pub current: String,
    pub target: String,
    pub progress: f64,
    pub expected: f64,
    pub is_on_track: bool,
    pub is_reached: bool,
    pub days_left: i64,
    pub care: Care,
}

impl GoalLine {
    pub(super) fn of(goal: &GoalNow) -> Self {
        Self {
            reference: goal.reference.clone(),
            title: goal.title.clone(),
            current: value_text(goal.current, ""),
            target: value_text(goal.target, &goal.unit),
            progress: goal.progress,
            expected: goal.expected,
            is_on_track: goal.on_track(),
            is_reached: goal.is_reached(),
            days_left: goal.days_left,
            care: care_for_goal(goal),
        }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Drawings {
    pub signs: Vec<SignPicture>,
    pub mountains: Vec<MountainForm>,
    pub climber: Vec<String>,
    pub tent: Vec<String>,
}

fn rows_of(picture: &str) -> Vec<String> {
    picture.split('/').map(str::to_owned).collect()
}

impl SignPicture {
    fn of(name: &str) -> Self {
        Self { name: name.to_owned(), spoken: name_of_sign(name), rows: rows_of(picture_of_sign(name)) }
    }
}

impl MountainForm {
    fn of(shape: &str) -> Self {
        let form = Form::of(shape);
        let spots =
            |points: Vec<(f32, f32)>| points.into_iter().map(|(x, height)| Spot { x, height }).collect();
        let slope = |slope: Slope| SlopeLine { outline: spots(slope.outline), edge: spots(slope.edge) };
        Self {
            shape: shape.to_owned(),
            summit: form.summit(),
            has_snow: form == Form::Fuji,
            slopes: form.slopes().into_iter().map(slope).collect(),
        }
    }
}

#[uniffi::export]
pub fn drawings() -> Drawings {
    Drawings {
        signs: SIGNS.into_iter().map(SignPicture::of).collect(),
        mountains: SHAPES.into_iter().map(MountainForm::of).collect(),
        climber: rows_of(CLIMBER[0]),
        tent: rows_of(TENT),
    }
}

impl GoalsPage {
    pub(super) fn of(data: &Snapshot) -> Self {
        Self {
            big: data.big_goals.ahead().into_iter().map(|goal| BigGoalLine::of(goal, data)).collect(),
            small: data.today.goals.iter().map(GoalLine::of).collect(),
        }
    }
}

impl BigGoalLine {
    fn of(goal: &BigGoal, data: &Snapshot) -> Self {
        let step = match &goal.next {
            Next::Step { entry, .. } => data.entry(entry),
            _ => None,
        };
        let waits = match &goal.next {
            Next::Waits { waiting_for: Some(what), .. } => Some(format!("waits for {what}")),
            Next::Waits { ask_on: Some(day), .. } => Some(day.strftime("waits until %-d %b").to_string()),
            Next::Waits { .. } => Some("waits".to_owned()),
            _ => None,
        };
        let is_quiet = goal.state == State::Waiting || goal.is_still();
        Self {
            reference: goal.reference.clone(),
            title: goal.title.clone(),
            sign: goal.sign.clone(),
            hue: count(goal.hue),
            shape: goal.shape.clone(),
            share: goal.share.unwrap_or_default(),
            is_waiting: goal.state == State::Waiting,
            is_still: goal.is_still(),
            state: goal.told_state(),
            step: step.map(|step| StepLine { reference: step.reference, text: step.text }),
            without_a_step: match waits {
                Some(waits) => waits,
                None if is_quiet => goal.told_state(),
                None => "no next step".to_owned(),
            },
            by: goal.by_told(),
            why: goal.why.clone(),
            number: goal.number_told(),
            milestones: goal
                .milestones
                .iter()
                .map(|milestone| MilestoneLine {
                    reference: milestone.reference.clone(),
                    title: milestone.title.clone(),
                    by: milestone.by.map(by_told),
                    is_done: milestone.is_done,
                    is_passed_by_itself: milestone.is_passed_by_itself,
                })
                .collect(),
        }
    }
}
