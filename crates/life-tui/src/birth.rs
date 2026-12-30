use crate::range::Shown;
use crate::range::birth::{Growth, Newborn};
use crate::raster::{Drawing, Gallery, Size};
use crate::screen::Screen;
use crate::sign_picker::SignFor;
use crate::theme::Palette;
use jiff::civil::Date;
use jiff::{Span, ToSpan};
use life_core::Snapshot;
use life_core::big_goal::{BigGoal, Draft, NO_DAY, Plan, Question, SIGNS, Tied};
use life_core::today::Entry;
use std::rc::Rc;

pub const LONG: f32 = 2.2;
pub const CHANGES_IN: f32 = 0.45;
pub const CHOICES: [&str; 4] = ["1 year", "3 years", "5 years", "Not sure"];
const YEARS: [i64; 3] = [1, 3, 5];
const LETTERS_OF_A_WHOLE_NAME: f32 = 13.0;
const LETTERS_WITH_A_FLAG: usize = 2;
const MIST_AT_FIRST: f32 = 0.8;
const MIST_OVER_A_NAME: f32 = 0.62;
const MOST_OTHERS: usize = 4;
const LAMP_IS_LIT: f32 = 0.4;
const ARRIVES: f32 = 1.5;
const STEPS_UP: f32 = 1.7;
const TIME_OF_THE_STEP_UP: f32 = 0.35;
const TIME_OF_A_STRIDE: f32 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnBirth {
    GoOn,
    Back,
    SaveNow,
    Later,
    Question(Question),
    Choice(usize),
    Signs,
    ToTheMountains,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Look {
    pub rise: f32,
    pub mist: f32,
    pub day: f32,
    pub told: f32,
    pub why: f32,
    pub stone: f32,
    pub step: f32,
}

impl Look {
    pub fn toward(self, other: Self, share: f32) -> Self {
        let between = |from: f32, to: f32| from + (to - from) * share;
        Self {
            rise: between(self.rise, other.rise),
            mist: between(self.mist, other.mist),
            day: between(self.day, other.day),
            told: between(self.told, other.told),
            why: between(self.why, other.why),
            stone: between(self.stone, other.stone),
            step: between(self.step, other.step),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Born {
    pub reference: String,
    pub passed: f32,
}

pub struct Birth {
    pub draft: Draft,
    pub choice: Option<usize>,
    pub problem: Option<String>,
    pub look: Look,
    pub born: Option<Born>,
    pub plan: Plan,
    shape: String,
    hue: usize,
    others: Vec<Shown>,
    drawings: Gallery<Newborn>,
}

fn ease(share: f32) -> f32 {
    1.0 - (1.0 - share.clamp(0.0, 1.0)).powi(3)
}

fn last_day_in(years: Span, today: Date) -> Date {
    today.saturating_add(years).last_of_month()
}

pub fn text_of_choice(choice: usize, today: Date) -> String {
    let day = YEARS.get(choice).map(|years| last_day_in(years.years(), today));
    day.map(|day| day.strftime("%b %Y").to_string()).unwrap_or_else(|| NO_DAY.to_owned())
}

pub fn title_of_the_tied(draft: &Draft, data: &Snapshot) -> Option<String> {
    match Tied::read(draft.tied.as_deref()?)? {
        Tied::List(list) => data.tasks.list(list).map(|list| list.title.clone()),
        Tied::Goal(goal) => {
            let mut goals = data.today.goals.iter();
            goals.find(|own| own.reference == goal).map(|goal| goal.title.clone())
        }
    }
}

fn mist_after(reached: Question) -> f32 {
    match reached {
        Question::What => MIST_OVER_A_NAME,
        Question::ByWhen => 0.5,
        Question::DoneWhen => 0.38,
        Question::Why => 0.27,
        Question::InTheWay => 0.16,
        Question::FirstStep => 0.06,
    }
}

impl Birth {
    pub fn new(draft: Draft, data: &Snapshot) -> Self {
        let (shape, hue) = data.known.look_of_a_new_big_goal();
        let others = data.big_goals.ahead().into_iter().take(MOST_OTHERS).map(Shown::of).collect();
        let mut birth = Self {
            draft,
            choice: None,
            problem: None,
            look: Look::default(),
            born: None,
            plan: Plan::default(),
            shape: shape.to_owned(),
            hue,
            others,
            drawings: Gallery::default(),
        };
        birth.read(data);
        birth.look = birth.look_wanted();
        birth
    }

    pub fn read(&mut self, data: &Snapshot) {
        self.plan = self.draft.plan(&data.known, data.today.day);
    }

    pub fn tell_what_was_saved(&mut self, goal: &BigGoal, step: Option<&Entry>) {
        self.plan.title.clone_from(&goal.title);
        self.plan.by = goal.by;
        self.draft.answer(Question::FirstStep, step.map_or("", |step| &step.text));
        self.look = self.look_wanted();
    }

    pub fn told(&self) -> Option<String> {
        self.plan.told_aim().or_else(|| self.plan.done_when.clone())
    }

    fn name(&self) -> &str {
        self.draft.answer_to(Question::What).trim()
    }

    pub fn sign(&self) -> &str {
        match self.name().chars().count() {
            ..LETTERS_WITH_A_FLAG if self.draft.sign.is_none() => SIGNS[0],
            _ => self.plan.sign(),
        }
    }

    pub fn hue(&self) -> usize {
        self.hue
    }

    pub fn look_wanted(&self) -> Look {
        let is_there = |has: bool| f32::from(u8::from(has));
        let has = |question: Question| is_there(!self.draft.answer_to(question).is_empty());
        let letters = self.name().chars().count() as f32;
        let is_past_the_name = self.draft.at != Question::What;
        let rise = match is_past_the_name {
            true => 1.0,
            false => ease(letters / LETTERS_OF_A_WHOLE_NAME),
        };
        let hidden = mist_after(self.draft.reached);
        Look {
            rise,
            mist: MIST_AT_FIRST + (hidden - MIST_AT_FIRST) * rise,
            day: is_there(self.plan.by.is_some()),
            told: is_there(self.told().is_some()),
            why: has(Question::Why),
            stone: has(Question::InTheWay),
            step: has(Question::FirstStep),
        }
    }

    pub fn has_a_first_step(&self) -> bool {
        !self.draft.answer_to(Question::FirstStep).is_empty()
    }

    pub fn is_moving(&self) -> bool {
        self.born.as_ref().is_some_and(|born| born.passed < LONG)
    }

    fn growth(&self) -> Growth {
        let Look { rise, mist, stone, step, .. } = self.look;
        let growing = Growth { rise, mist, stone, step, walk: None, foot: 0 };
        let Some(Born { passed, .. }) = self.born else { return growing };
        let walk = match passed {
            ..STEPS_UP => (passed / ARRIVES).min(1.0),
            _ if self.has_a_first_step() => 1.0 + ((passed - STEPS_UP) / TIME_OF_THE_STEP_UP).min(1.0),
            _ => 1.0,
        };
        let is_walking = walk < 1.0;
        Growth {
            mist: mist * (1.0 - passed / LAMP_IS_LIT).max(0.0),
            walk: Some(walk),
            foot: if is_walking { (passed / TIME_OF_A_STRIDE) as usize % 2 } else { 0 },
            ..growing
        }
    }

    pub fn newborn(&self, paper: (Size, Palette, bool), sign: &str) -> Newborn {
        let goal = Shown::at_the_foot(&self.shape, self.hue, sign);
        Newborn::growing(paper, goal, self.others.clone(), self.growth())
    }

    pub fn drawing(&self, newborn: Newborn) -> Rc<Drawing> {
        self.drawings.get(newborn, Newborn::draw)
    }
}

impl Screen {
    pub fn hints_of_a_birth(&self) -> Option<Vec<(&'static str, &'static str)>> {
        if let Some(picker) = &self.sign_picker {
            let back = match picker.target {
                SignFor::NewGoal => "back",
                SignFor::Goal(_) | SignFor::Form(_) => "leave it",
            };
            return Some(vec![("h j k l", "move"), ("Enter", "take"), ("Esc", back)]);
        }
        let birth = self.birth.as_ref()?;
        if birth.born.is_some() {
            let step = if birth.has_a_first_step() { "another step" } else { "the first step" };
            return Some(vec![
                ("Enter", "to the mountains"),
                ("u", "undo"),
                ("o", step),
                ("A", "milestones"),
            ]);
        }
        let mut hints = match birth.draft.at {
            Question::What if birth.draft.has_a_name() => vec![("Down", "another sign")],
            Question::ByWhen => vec![("← →", "choose")],
            _ => Vec::new(),
        };
        hints.push(("Esc", "closes, the words stay here for the next time"));
        Some(hints)
    }
}
