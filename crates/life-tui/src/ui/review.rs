use super::{Typing, Ui};
use crate::days::DaysPart;
use crate::keys::Act;
use crate::mountains::OnBigGoal;
use crate::screen::{RowId, Screen};
use crate::weeks::{Life, OnReview, QUESTIONS, Steps};
use jiff::ToSpan;
use jiff::civil::Date;
use life_core::review::monday_of;

const LINES_A_STEP: i32 = 4;
const QUARTER: i64 = 13;

impl Ui {
    pub(super) fn is_on_review(&self) -> bool {
        self.0.screen.with(Screen::is_on_review)
    }

    pub(super) fn act_on_review(&self, act: Act) -> bool {
        if !self.is_on_review() {
            return false;
        }
        let (question, last) =
            self.0.screen.with(|screen| (screen.stop_of_review(), screen.stops_of_review() - 1));
        let asked = self.0.screen.with(|screen| screen.goal_asked_about().map(|goal| goal.reference.clone()));
        if let Some(goal) = &asked {
            match act {
                Act::Toggle => return self.answer_about(goal, Act::AddList),
                Act::AddList | Act::PickUp | Act::Drop | Act::Open => return self.answer_about(goal, act),
                Act::Edit | Act::EditAll => return self.answer_about(goal, Act::Open),
                _ => {}
            }
        }
        match act {
            Act::Down if question.is_some() => self.step_question(1),
            Act::Up if question.is_some() => self.step_question(-1),
            Act::Left | Act::Right | Act::Close if question.is_some() => self.leave_questions(),
            Act::Down | Act::Up | Act::Left | Act::Right => self.step_weeks(act),
            Act::First => self.go_to_week(self.0.screen.with(|screen| {
                let first = screen.data.weeks.written().next();
                first.unwrap_or(screen.data.review.week)
            })),
            Act::Last | Act::Today => {
                self.jump();
                self.go_to_week(self.today());
            }
            Act::NextPane if question == Some(last) => self.leave_questions(),
            Act::PreviousPane if question == Some(0) => self.leave_questions(),
            Act::NextPane => self.step_question(1),
            Act::PreviousPane if question.is_none() => self.choose_question(last),
            Act::PreviousPane => self.step_question(-1),
            Act::TakeBreak => self.choose_days_value(DaysPart::Born),
            Act::AddList => self.plan_the_answer(),
            Act::AddFilter => self.look_at_a_still_goal(),
            Act::MoveDown => self.scroll_the_week(LINES_A_STEP),
            Act::MoveUp => self.scroll_the_week(-LINES_A_STEP),
            _ => return false,
        }
        true
    }

    fn look_at_a_still_goal(&self) {
        if self.0.screen.with(|screen| screen.data.big_goals.still().is_empty()) {
            self.say("Every big goal moved lately");
            return;
        }
        if self.0.screen.with(|screen| screen.goals_asked_about().is_empty()) {
            self.go_to_week(self.today());
        }
        self.choose_question(QUESTIONS.len());
    }

    pub(super) fn answer_about(&self, goal: &str, act: Act) -> bool {
        let Some(goal) = self.0.screen.with(|screen| screen.big_goal(goal).cloned()) else { return false };
        match act {
            Act::AddList => self.start_a_big_step(&goal),
            Act::PickUp => self.wait_or_go_on(&goal),
            Act::Drop => self.let_big_goal_go(&goal),
            _ => self.do_on_big_goal(OnBigGoal::Look, &goal.reference),
        }
        true
    }

    fn step_weeks(&self, act: Act) {
        let (steps, week, born) = self
            .0
            .screen
            .with(|screen| (screen.review.steps.get(), screen.shown_week(), Life::of(&screen.data.weeks)));
        let forward: i64 = if matches!(act, Act::Down | Act::Right) { 1 } else { -1 };
        let is_down = matches!(act, Act::Down | Act::Up);
        let by_weeks = |weeks: i64| week.saturating_add((weeks * forward).weeks());
        let to = match (steps, is_down, born) {
            (Steps::DownTheYears, false, Some(life)) => match life.a_year_away(week, forward as i32) {
                same if same == week => by_weeks(1),
                other => other,
            },
            (Steps::AlongTheYear, true, _) => by_weeks(QUARTER),
            _ => by_weeks(1),
        };
        self.go_to_week(to);
    }

    pub(super) fn go_to_week(&self, day: Date) {
        let (first, last) = self.0.screen.with(|screen| (screen.first_week(), screen.data.weeks.running));
        let week = monday_of(day);
        self.select(Some(RowId::Review(week.clamp(first.min(last), last))));
        if week > last {
            self.say("That week is still ahead");
        } else if week < first {
            self.say(&first.strftime("The weeks here begin on %-d %B %Y").to_string());
        }
    }

    fn step_question(&self, by: isize) {
        let (now, stops) = self.0.screen.with(|screen| (screen.stop_of_review(), screen.stops_of_review()));
        match now {
            None => self.choose_question(self.asked_question()),
            Some(now) if by > 0 && now + 1 == stops => self.scroll_the_week(LINES_A_STEP),
            Some(now) => self.choose_question(now.saturating_add_signed(by)),
        }
    }

    fn choose_question(&self, question: usize) {
        self.0.screen.update(|screen| screen.review.question = Some(question));
        self.bring_question(question);
    }

    fn leave_questions(&self) {
        self.0.screen.update(|screen| screen.review.question = None);
    }

    pub(super) fn asked_question(&self) -> usize {
        self.0.screen.with(|screen| screen.question(&screen.shown_review()).unwrap_or(0))
    }

    fn scroll_the_week(&self, by: i32) {
        self.0.screen.update(|screen| {
            let lists = screen.review.lists.borrow().clone();
            lists.into_iter().for_each(|list| screen.turn_list(list, by));
        });
    }

    fn plan_the_answer(&self) {
        let (answer, last_day) =
            self.0.screen.with(|screen| (screen.answer_to_plan(), screen.shown_review().last_day));
        let Some(answer) = answer else {
            self.say("Write what matters next week first. Press Space");
            return;
        };
        let is_over = self.today() > last_day;
        let day = if is_over { "today" } else { "@mon" };
        self.open_capture(Typing::New, &format!("{answer} {day}"));
    }

    pub(super) fn do_on_review(&self, what: OnReview) {
        match what {
            OnReview::BirthDate => self.perform(Act::TakeBreak),
            OnReview::MakeTask => self.perform(Act::AddList),
            OnReview::Question(index) => {
                let was_chosen = self.0.screen.with(|screen| screen.review.question == Some(index));
                if was_chosen { self.write_answer(index) } else { self.choose_question(index) }
            }
            OnReview::Visit(page, id) => {
                let from = self.standing();
                match id {
                    Some(id) => self.show_on_goals(id),
                    None => self.go(page),
                }
                self.remember_where_from(from);
            }
        }
    }
}
