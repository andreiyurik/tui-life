use super::today::care_for_goal;
use super::{Care, count};
use life_core::Snapshot;
use life_core::big_goal::{
    BigGoal, CHEER, CLIMBER, DayOfVictory, Form, Next, SHAPES, SIGNS, Slope, State, TENT, Way, by_told,
    name_of_sign, outline_of_sign, picture_of_sign, ring,
};
use life_core::goal::GoalNow;
use life_core::money::capitalized;
use life_core::text::value_text;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct GoalsPage {
    pub big: Vec<BigGoalLine>,
    pub peaks: Vec<Peak>,
    pub have_northern_lights: bool,
    pub small: Vec<GoalLine>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Peak {
    pub reference: String,
    pub title: String,
    pub sign: String,
    pub hue: i32,
    pub shape: String,
    pub why: Option<String>,
    pub when: String,
    pub sums: String,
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
    pub at_the_top: Option<String>,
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
    pub outline: Vec<Spot>,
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
    pub title: String,
    pub current: String,
    pub target: String,
    pub progress: f64,
    pub care: Care,
}

impl GoalLine {
    fn of(goal: &GoalNow) -> Self {
        Self {
            title: goal.title.clone(),
            current: value_text(goal.current, ""),
            target: value_text(goal.target, &goal.unit),
            progress: goal.progress,
            care: care_for_goal(goal),
        }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Drawings {
    pub signs: Vec<SignPicture>,
    pub mountains: Vec<MountainForm>,
    pub climber: Vec<Vec<String>>,
    pub cheer: Vec<Vec<String>>,
    pub burst: Vec<Spot>,
    pub tent: Vec<String>,
}

fn rows_of(picture: &str) -> Vec<String> {
    picture.split('/').map(str::to_owned).collect()
}

fn sparks(points: Vec<(f32, f32)>) -> Vec<Spot> {
    points.into_iter().map(|(x, down)| Spot { x, height: -down }).collect()
}

impl SignPicture {
    fn of(name: &str) -> Self {
        Self {
            name: name.to_owned(),
            spoken: name_of_sign(name),
            rows: rows_of(picture_of_sign(name)),
            outline: sparks(outline_of_sign(name)),
        }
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

const BURST: [(usize, f32); 3] = [(34, 1.0), (24, 0.7), (12, 0.38)];

#[uniffi::export]
pub fn drawings() -> Drawings {
    Drawings {
        signs: SIGNS.into_iter().map(SignPicture::of).collect(),
        mountains: SHAPES.into_iter().map(MountainForm::of).collect(),
        climber: CLIMBER.map(rows_of).into(),
        cheer: CHEER.map(rows_of).into(),
        burst: BURST.into_iter().flat_map(|(count, radius)| sparks(ring(count, radius))).collect(),
        tent: rows_of(TENT),
    }
}

impl GoalsPage {
    pub(super) fn of(data: &Snapshot) -> Self {
        Self {
            big: data.big_goals.ahead().into_iter().map(|goal| BigGoalLine::of(goal, data)).collect(),
            peaks: data.big_goals.reached().into_iter().map(Peak::of).collect(),
            have_northern_lights: data.big_goals.have_northern_lights(),
            small: data.today.goals.iter().map(GoalLine::of).collect(),
        }
    }
}

impl Peak {
    fn of(goal: &BigGoal) -> Self {
        let DayOfVictory { title, why, when, sums } = goal.day_of_victory();
        Self {
            reference: goal.reference.clone(),
            title,
            sign: goal.sign.clone(),
            hue: count(goal.hue),
            shape: goal.shape.clone(),
            why: Some(why).filter(|why| !why.is_empty()),
            when,
            sums,
        }
    }
}

fn told_at_the_top(goal: &BigGoal) -> Option<String> {
    let told = match goal.way {
        Way::Milestones if goal.milestones.len() == 1 => "The milestone is passed. Is this the top?",
        Way::Milestones => "Every milestone is passed. Is this the top?",
        _ => "The top is reached",
    };
    goal.is_at_its_target().then(|| told.to_owned())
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
            at_the_top: told_at_the_top(goal),
            step: step.map(|step| StepLine { reference: step.reference, text: step.text }),
            without_a_step: capitalized(&match waits {
                Some(waits) => waits,
                None if is_quiet => goal.told_state(),
                None => "no next step".to_owned(),
            }),
            by: goal.by_told(),
            why: goal.why.clone(),
            number: goal.number_told().filter(|_| goal.measure.is_some()),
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
