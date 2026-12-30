use jiff::civil::Date;
use life_core::Snapshot;
use life_core::big_goal::{DAY_OFFERS, Draft, Question, by_told, text_of_offer};

pub(crate) const ASKED: [Question; 4] =
    [Question::What, Question::ByWhen, Question::Why, Question::FirstStep];

#[derive(Clone, Copy, Debug, PartialEq, uniffi::Enum)]
pub enum BirthQuestion {
    What,
    ByWhen,
    Why,
    FirstStep,
}

impl From<BirthQuestion> for Question {
    fn from(question: BirthQuestion) -> Self {
        match question {
            BirthQuestion::What => Self::What,
            BirthQuestion::ByWhen => Self::ByWhen,
            BirthQuestion::Why => Self::Why,
            BirthQuestion::FirstStep => Self::FirstStep,
        }
    }
}

impl From<Question> for BirthQuestion {
    fn from(question: Question) -> Self {
        match question {
            Question::What => Self::What,
            Question::ByWhen | Question::DoneWhen => Self::ByWhen,
            Question::Why | Question::InTheWay => Self::Why,
            Question::FirstStep => Self::FirstStep,
        }
    }
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct DayOffer {
    pub title: String,
    pub answer: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Birth {
    pub at: BirthQuestion,
    pub number: i32,
    pub questions: i32,
    pub has_a_name: bool,
    pub what: String,
    pub by_when: String,
    pub why: String,
    pub first_step: String,
    pub day_offers: Vec<DayOffer>,
    pub title: String,
    pub by: Option<String>,
    pub sign: String,
    pub hue: i32,
    pub shape: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Born {
    pub goal: String,
    pub said: String,
}

impl Birth {
    pub(crate) fn of(draft: &Draft, data: &Snapshot) -> Self {
        let today: Date = data.today.day;
        let plan = draft.plan(&data.known, today);
        let (shape, hue) = data.known.look_of_a_new_big_goal();
        let answer = |question| draft.answer_to(question).to_owned();
        let offer = |(at, title): (usize, &str)| DayOffer {
            title: title.to_owned(),
            answer: text_of_offer(at, today),
        };
        Self {
            at: draft.at.into(),
            number: ASKED.iter().position(|asked| *asked == draft.at).unwrap_or_default() as i32,
            questions: ASKED.len() as i32,
            has_a_name: draft.has_a_name(),
            what: answer(Question::What),
            by_when: answer(Question::ByWhen),
            why: answer(Question::Why),
            first_step: answer(Question::FirstStep),
            day_offers: DAY_OFFERS.into_iter().enumerate().map(offer).collect(),
            title: plan.title.clone(),
            by: plan.by.map(by_told),
            sign: plan.sign().to_owned(),
            hue: hue as i32,
            shape: shape.to_owned(),
        }
    }
}
