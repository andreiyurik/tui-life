use super::{Typing, Ui};
use crate::days::DaysPart;
use crate::keys::Act;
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
        match act {
            Act::Down | Act::Up | Act::Left | Act::Right => self.step_weeks(act),
            Act::First => self.go_to_week(self.0.screen.with(|screen| {
                let first = screen.data.weeks.written().next();
                first.unwrap_or(screen.data.review.week)
            })),
            Act::Last | Act::Today => self.go_to_week(self.0.screen.with(|screen| screen.data.review.week)),
            Act::NextPane => self.step_question(1),
            Act::PreviousPane => self.step_question(QUESTIONS.len() - 1),
            Act::TakeBreak => self.choose_days_value(DaysPart::Born),
            Act::AddList => self.plan_the_answer(),
            Act::MoveDown => self.scroll_the_week(LINES_A_STEP),
            Act::MoveUp => self.scroll_the_week(-LINES_A_STEP),
            _ => return false,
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
        let (first, last) = self.0.screen.with(|screen| (screen.first_week(), screen.data.review.week));
        let week = monday_of(day);
        self.select(Some(RowId::Review(week.clamp(first.min(last), last))));
        if week > last {
            self.say("That week is still ahead");
        } else if week < first {
            self.say(&first.strftime("The weeks here begin on %-d %B %Y").to_string());
        }
    }

    fn step_question(&self, by: usize) {
        self.0.screen.update(|screen| {
            let now = screen.question(&screen.shown_review());
            screen.review.question = Some(now.map_or(0, |now| (now + by) % QUESTIONS.len()));
        });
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
            self.0.screen.with(|screen| (screen.answer_to_plan(), screen.data.review.last_day));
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
            OnReview::Question(index) if self.asked_question() == index => self.perform(Act::Toggle),
            OnReview::Question(index) => {
                self.0.screen.update(|screen| screen.review.question = Some(index));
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
