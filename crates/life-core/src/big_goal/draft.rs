use super::{Plan, SIGNS, Tied, by_from_text, unclear_day};
use crate::capture::{Capture, Known, Target, parse_into};
use crate::error::{Error, Result};
use crate::event::Change;
use crate::location::replace_file;
use crate::schema::slug;
use crate::snapshot::Snapshot;
use crate::text::one_line;
use jiff::ToSpan;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::Path;

const FILE: &str = "new-big-goal.json";
pub const NO_DAY: &str = "not sure";
pub const DAY_OFFERS: [&str; 4] = ["1 year", "3 years", "5 years", "Not sure"];
const YEARS: [i64; 3] = [1, 3, 5];
const NEEDS_A_STEP: &str = "Say what you will do first, like: Visit the harbour";

pub fn text_of_offer(offer: usize, today: Date) -> String {
    let last_day = |years: &i64| today.saturating_add(years.years()).last_of_month();
    let day = YEARS.get(offer).map(last_day);
    day.map_or_else(|| NO_DAY.to_owned(), |day| day.strftime("%b %Y").to_string())
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Question {
    #[default]
    What,
    ByWhen,
    DoneWhen,
    Why,
    InTheWay,
    FirstStep,
}

impl Question {
    pub const ALL: [Self; 6] =
        [Self::What, Self::ByWhen, Self::DoneWhen, Self::Why, Self::InTheWay, Self::FirstStep];

    pub fn before(self, asked: &[Self]) -> Option<Self> {
        asked.iter().copied().rev().find(|other| *other < self)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub at: Question,
    pub reached: Question,
    pub sign: Option<String>,
    pub tied: Option<String>,
    answers: BTreeMap<Question, String>,
}

impl Draft {
    pub fn kept_in(folder: &Path) -> Self {
        let text = std::fs::read_to_string(folder.join(FILE)).unwrap_or_default();
        let mut draft: Self = serde_json::from_str(&text).unwrap_or_default();
        draft.sign = draft.sign.filter(|sign| SIGNS.contains(&sign.as_str()));
        draft
    }

    pub fn keep_in(&self, folder: &Path) -> Result<()> {
        if !self.has_a_name() {
            return Self::forget_in(folder);
        }
        std::fs::create_dir_all(folder).map_err(Error::io(folder))?;
        replace_file(folder, FILE, &serde_json::to_string_pretty(self).map_err(Error::Encode)?)
    }

    pub fn forget_in(folder: &Path) -> Result<()> {
        let path = folder.join(FILE);
        match std::fs::remove_file(&path) {
            Err(error) if error.kind() != ErrorKind::NotFound => Err(Error::io(&path)(error)),
            _ => Ok(()),
        }
    }

    pub fn answer_to(&self, question: Question) -> &str {
        self.answers.get(&question).map_or("", String::as_str)
    }

    pub fn answer(&mut self, question: Question, text: &str) {
        if text.trim().is_empty() {
            self.answers.remove(&question);
        } else {
            self.answers.insert(question, text.to_owned());
        }
    }

    pub fn has_a_name(&self) -> bool {
        !slug(self.answer_to(Question::What)).is_empty()
    }

    pub fn is_said_by_the_name(&self, question: Question, today: Date) -> bool {
        let plan = Plan::read(self.answer_to(Question::What), today);
        match question {
            Question::ByWhen => plan.by.is_some(),
            Question::DoneWhen => plan.aim.is_some(),
            _ => false,
        }
    }

    pub fn goes_on(&mut self, asked: &[Question], today: Date) -> bool {
        let is_open = |question: &Question| {
            *question > self.at
                && (!self.answer_to(*question).is_empty() || !self.is_said_by_the_name(*question, today))
        };
        let next = asked.iter().copied().find(is_open);
        if let Some(next) = next {
            self.go_to(next);
        }
        next.is_some()
    }

    pub fn go_to(&mut self, question: Question) {
        self.at = question;
        self.reached = self.reached.max(question);
    }

    pub fn unclear_day(&self, today: Date) -> Option<String> {
        unclear_day(self.answer_to(Question::ByWhen).trim(), today).filter(|_| !self.has_no_day())
    }

    fn has_no_day(&self) -> bool {
        self.answer_to(Question::ByWhen).trim().eq_ignore_ascii_case(NO_DAY)
    }

    pub fn name(&self) -> Option<&str> {
        self.has_a_name().then(|| self.answer_to(Question::What).trim())
    }

    fn first_step(&self, known: &Known, today: Date) -> Option<Capture> {
        let list = match self.tied.as_deref().and_then(Tied::read) {
            Some(Tied::List(list)) => Some(list.to_owned()),
            _ => None,
        };
        let target = Target { list, is_a_step: true, keeps_its_place: true, ..Target::default() };
        parse_into(self.answer_to(Question::FirstStep), &target, today, known)
    }

    pub fn unclear_step(&self, known: &Known, today: Date) -> Option<String> {
        let is_typed = !self.answer_to(Question::FirstStep).is_empty();
        (is_typed && self.first_step(known, today).is_none()).then(|| NEEDS_A_STEP.to_owned())
    }

    pub fn plan(&self, known: &Known, today: Date) -> Plan {
        let told = |question| Some(one_line(self.answer_to(question))).filter(|text| !text.is_empty());
        let mut plan = Plan::read(self.answer_to(Question::What), today);
        if let Some(done_when) = told(Question::DoneWhen) {
            plan.finish_line(&done_when);
        }
        plan.by = match self.has_no_day() {
            true => None,
            false => by_from_text(self.answer_to(Question::ByWhen).trim(), today).or(plan.by),
        };
        plan.why = told(Question::Why);
        plan.obstacle = told(Question::InTheWay);
        plan.chosen_sign.clone_from(&self.sign);
        plan.take_the_only_account(known);
        plan
    }

    pub fn changes(&self, now: &Snapshot) -> Option<Vec<Change>> {
        let today = now.today.day;
        let steps = match self.answer_to(Question::FirstStep) {
            "" => Vec::new(),
            _ => self.first_step(&now.known, today)?.changes,
        };
        self.plan(&now.known, today).changes(now, self.tied.as_deref().and_then(Tied::read), steps)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 30);

    fn draft(answers: &[(Question, &str)]) -> Draft {
        let mut draft = Draft::default();
        answers.iter().for_each(|(question, text)| draft.answer(*question, text));
        draft
    }

    #[test]
    fn req_birth_002_what_the_name_says_is_not_asked_again_but_is_shown_on_the_way_back() {
        let mut said = draft(&[(Question::What, "Save 60000 usd by 2030")]);
        assert!(said.goes_on(&Question::ALL, TODAY));
        assert_eq!(said.at, Question::Why);
        assert_eq!(said.at.before(&Question::ALL), Some(Question::DoneWhen));

        let mut plain = draft(&[(Question::What, "Open a bakery")]);
        let mut asked = vec![plain.at];
        while plain.goes_on(&Question::ALL, TODAY) {
            asked.push(plain.at);
        }
        assert_eq!(asked, Question::ALL);
    }

    #[test]
    fn a_shorter_way_asks_only_its_own_questions() {
        let short = [Question::What, Question::Why];
        let mut plain = draft(&[(Question::What, "Open a bakery")]);
        assert!(plain.goes_on(&short, TODAY));
        assert_eq!((plain.at, plain.at.before(&short)), (Question::Why, Some(Question::What)));
        assert!(!plain.goes_on(&short, TODAY));
    }

    #[test]
    fn every_offered_day_is_understood_and_lies_ahead() {
        for offer in 0..DAY_OFFERS.len() {
            let mut offered = draft(&[(Question::What, "Open a bakery")]);
            offered.answer(Question::ByWhen, &text_of_offer(offer, TODAY));
            assert_eq!(offered.unclear_day(TODAY), None);
            let by = offered.plan(&Known::default(), TODAY).by;
            assert_eq!(by.is_none(), offer == DAY_OFFERS.len() - 1);
            assert!(by.is_none_or(|day| day > TODAY.saturating_add(11.months())));
        }
    }

    #[test]
    fn req_birth_003_the_draft_is_kept_beside_the_data_until_it_has_no_name() {
        let folder = tempfile::tempdir().unwrap();
        let state = folder.path().join("state");
        let mut kept = draft(&[(Question::What, "Open a bakery"), (Question::Why, "Мой запах утра")]);
        kept.go_to(Question::InTheWay);
        kept.sign = Some("crown".to_owned());
        kept.keep_in(&state).unwrap();
        assert_eq!(Draft::kept_in(&state), kept);

        kept.answer(Question::What, "  ");
        kept.keep_in(&state).unwrap();
        assert_eq!(Draft::kept_in(&state), Draft::default());
        assert!(!state.join(FILE).exists());
        Draft::forget_in(&state).unwrap();
    }

    #[test]
    fn req_birth_004_a_broken_or_newer_draft_never_stops_the_program() {
        let folder = tempfile::tempdir().unwrap();
        for (written, sign) in [("{", None), (r#"{"sign":"balloon","moon":1}"#, None)] {
            std::fs::write(folder.path().join(FILE), written).unwrap();
            assert_eq!(Draft::kept_in(folder.path()).sign, sign, "{written}");
        }
    }
}
