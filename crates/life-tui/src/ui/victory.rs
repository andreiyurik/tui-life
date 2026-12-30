use super::Ui;
use crate::keys::{Act, SHORTCUTS};
use crate::mountains::{LAMP_IS_LIT_AFTER, Lit};
use crate::pages::goals::time_told;
use crate::range::victory::{LONG, Showing, Told, Victory};
use crate::range::{Shown, Standing};
use crate::screen::{RowId, Screen, counted};
use life_core::big_goal::{BigGoal, State, Way};
use life_core::series::days_between;
use life_core::text::value_text;
use opentui::input::Shortcut;
use opentui::prelude::*;
use std::time::Duration;

const FRAMES: u32 = 20;
const FRAMES_FAR_AWAY: u32 = 12;
const NEWS_LASTS: i64 = 14;
const MOST_BESIDE: usize = 3;

fn time_of_a_frame() -> Duration {
    let is_far_away = std::env::var_os("SSH_CONNECTION").is_some();
    Duration::from_secs(1) / if is_far_away { FRAMES_FAR_AWAY } else { FRAMES }
}

fn told_of(goal: &BigGoal) -> Told {
    let day = goal.since.map(|day| format!("Reached on {}", day.strftime("%-d %B %Y")));
    let took = format!("after {}", time_told(goal.days_it_took()));
    let hours = (goal.minutes_in_all >= 60).then(|| counted(goal.minutes_in_all as usize / 60, "hour"));
    let steps = (goal.steps_done > 0).then(|| counted(goal.steps_done, "step"));
    let done = goal.milestones_done();
    let reached = match (goal.way, goal.target) {
        (Way::Money | Way::Number, Some(target)) => {
            goal.is_there_by_number().then(|| value_text(target, &goal.unit))
        }
        _ => (done > 0).then(|| counted(done, "milestone")),
    };
    Told {
        title: goal.title.clone(),
        why: goal.why.clone().unwrap_or_default(),
        when: day.map(|day| format!("{day}, {took}")).unwrap_or(took),
        sums: [hours, steps, reached].into_iter().flatten().collect::<Vec<_>>().join("   "),
    }
}

fn leaves_everything_as_it_is(key: &KeyEvent) -> bool {
    let act = SHORTCUTS
        .iter()
        .find(|one| one.keys.iter().filter_map(|own| Shortcut::parse(own)).any(|own| key.matches(own)))
        .map(|one| one.act);
    act.is_some_and(|act| match act {
        Act::MoveDown | Act::MoveUp | Act::Longer | Act::Shorter | Act::Close => false,
        Act::Undo | Act::Go(_) | Act::StopTimer | Act::NextView | Act::Help | Act::Quit => true,
        act => act.is_a_step(),
    })
}

fn told_news(title: &str) -> String {
    format!("{title} is reached. Enter to see")
}

impl Ui {
    pub(super) fn moves_calmly(&self) -> bool {
        self.0.screen.with(|screen| screen.tasks.views.is_calm())
    }

    pub(super) fn animate_until(&self, end: f32, mut show: impl FnMut(&mut Screen, f32) -> bool + 'static) {
        let (screen, frame) = (self.0.screen.clone(), time_of_a_frame());
        let (mut passed, mut shown) = (Duration::ZERO, Duration::ZERO);
        self.0.app.animate(move |_, step| {
            passed += step;
            let is_over = passed.as_secs_f32() >= end;
            if passed - shown < frame && !is_over {
                return true;
            }
            shown = passed;
            let time = passed.as_secs_f32().min(end);
            screen.update(|screen| show(screen, time)) && !is_over
        });
    }

    pub(super) fn celebrate(&self, goal: &str) {
        let goal = self.0.screen.with(|screen| screen.big_goal(goal).cloned());
        if let Some(goal) = goal {
            self.say(&format!("Reached: {}. Press u to undo", goal.title));
            self.show_victory(&goal);
        }
    }

    pub(super) fn show_victory(&self, goal: &BigGoal) {
        self.0.screen.update(|screen| screen.tasks.views.celebrate(&goal.reference, true));
        self.remember_views();
        let others = self.0.screen.with(|screen| {
            let others = screen.data.big_goals.all.iter().filter(|other| other.reference != goal.reference);
            others.filter(|other| other.state != State::Dropped).take(MOST_BESIDE).map(Shown::of).collect()
        });
        let shown = Shown { standing: Standing::Reached, share: 1.0, ..Shown::of(goal) };
        let victory = Victory { goal: shown, others, told: told_of(goal) };
        let is_calm = self.moves_calmly();
        let number = self.0.screen.update(|screen| {
            screen.mountains.shows += 1;
            let passed = if is_calm { LONG } else { 0.0 };
            screen.mountains.victory = Some(Showing { victory, passed, film: Default::default() });
            screen.mountains.shows
        });
        if is_calm {
            return;
        }
        self.animate_until(LONG, move |screen, time| {
            let is_this_one = screen.mountains.shows == number;
            match &mut screen.mountains.victory {
                Some(showing) if is_this_one => {
                    showing.passed = time;
                    true
                }
                _ => false,
            }
        });
    }

    pub(super) fn is_celebrating(&self) -> bool {
        self.0.screen.with(|screen| screen.mountains.victory.is_some())
    }

    pub(super) fn end_victory(&self) {
        if self.is_celebrating() {
            self.0.screen.update(|screen| screen.mountains.victory = None);
        }
    }

    pub(super) fn end_victory_with(&self, key: &KeyEvent) -> bool {
        if !self.is_celebrating() {
            return false;
        }
        self.end_victory();
        let is_enter = key.matches("enter");
        if is_enter {
            self.go(crate::page::Page::Goals);
            self.show_goals_view(life_core::views::GoalsView::Mountains);
            self.show_peaks(true);
        }
        is_enter || !leaves_everything_as_it_is(key)
    }

    pub(super) fn light_the_lamp(&self, before: &BigGoal) {
        if self.moves_calmly() {
            return;
        }
        let goal = before.reference.clone();
        let share_before = before.share.unwrap_or_default() as f32;
        let lit = Lit { goal: goal.clone(), share_before, passed: 0.0 };
        self.0.screen.update(|screen| screen.mountains.lit = Some(lit));
        self.animate_until(LAMP_IS_LIT_AFTER, move |screen, time| {
            let Some(lit) = screen.mountains.lit.as_mut().filter(|lit| lit.goal == goal) else {
                return false;
            };
            lit.passed = time;
            if time >= LAMP_IS_LIT_AFTER {
                screen.mountains.lit = None;
            }
            true
        });
    }

    pub(super) fn greet(&self, goal: &str) {
        let told = self.0.screen.with(|screen| {
            let goal = screen.big_goal(goal)?;
            Some(match goal.is_still() {
                true => format!("The tent is warm. {} waits for you", goal.title),
                false if goal.steps_done > 0 => {
                    format!("{} up so far, one at a time", counted(goal.steps_done, "step"))
                }
                false => "Hello from below. The first step is the one that counts".to_owned(),
            })
        });
        self.say(&told.unwrap_or_default());
    }

    pub(super) fn forget_the_victory(&self, goal: &str) {
        self.0.screen.update(|screen| screen.tasks.views.celebrate(goal, false));
        self.remember_views();
    }

    pub(super) fn tell_what_was_reached_elsewhere(&self) {
        let today = self.today();
        let news = self.0.screen.with(|screen| {
            let is_news = |goal: &&&BigGoal| {
                let is_new = goal.since.is_some_and(|day| days_between(day, today) <= NEWS_LASTS);
                is_new && !screen.tasks.views.has_celebrated(&goal.reference)
            };
            let reached = screen.data.big_goals.reached();
            let goal = reached.iter().find(is_news)?;
            screen.is_on_mountains().then(|| (goal.reference.clone(), goal.title.clone()))
        });
        if let Some((goal, title)) = news {
            self.0.screen.update(|screen| screen.mountains.news = Some(goal));
            self.say(&told_news(&title));
        }
    }

    pub(super) fn see_the_news(&self) -> bool {
        let goal = self.0.screen.with(|screen| {
            let told = screen.message.as_ref().map(|message| message.text.as_str());
            let goal = screen.big_goal(screen.mountains.news.as_deref()?)?;
            Some(goal).filter(|goal| told == Some(told_news(&goal.title).as_str())).cloned()
        });
        self.0.screen.update(|screen| screen.mountains.news = None);
        if let Some(goal) = &goal {
            self.select(Some(RowId::BigGoal(goal.reference.clone())));
            self.show_victory(goal);
        }
        goal.is_some()
    }
}
