use super::{BigGoal, BigGoals, State, Way};
use crate::need::counted;
use crate::text::value_text;

const LIGHTS_FROM: usize = 5;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct DayOfVictory {
    pub title: String,
    pub why: String,
    pub when: String,
    pub sums: String,
}

pub fn time_told(days: i64) -> String {
    match days {
        ..=1 => "1 day".to_owned(),
        2..=60 => counted(days, "day"),
        61..=364 => counted(days * 12 / 365, "month"),
        _ => {
            let (years, months) = (counted(days / 365, "year"), days % 365 * 12 / 365);
            if months > 0 { format!("{years} {}", counted(months, "month")) } else { years }
        }
    }
}

impl BigGoal {
    pub fn day_of_victory(&self) -> DayOfVictory {
        let day = self.since.map(|day| format!("Reached on {}", day.strftime("%-d %B %Y")));
        let took = format!("after {}", time_told(self.days_it_took()));
        let hours = (self.minutes_in_all >= 60).then(|| counted(i64::from(self.minutes_in_all / 60), "hour"));
        let steps = (self.steps_done > 0).then(|| counted(self.steps_done as i64, "step"));
        let done = self.milestones_done();
        let reached = match (self.way, self.target) {
            (Way::Money | Way::Number, Some(target)) => {
                self.is_there_by_number().then(|| value_text(target, &self.unit))
            }
            _ => (done > 0).then(|| counted(done as i64, "milestone")),
        };
        DayOfVictory {
            title: self.title.clone(),
            why: self.why.clone().unwrap_or_default(),
            when: day.map(|day| format!("{day}, {took}")).unwrap_or(took),
            sums: [hours, steps, reached].into_iter().flatten().collect::<Vec<_>>().join("   "),
        }
    }
}

impl BigGoals {
    pub fn have_northern_lights(&self) -> bool {
        self.all.iter().filter(|goal| goal.state == State::Reached).count() >= LIGHTS_FROM
    }
}
