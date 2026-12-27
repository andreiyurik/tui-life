use jiff::ToSpan;
use jiff::civil::Date;
use std::collections::BTreeSet;

const SMOOTHING_DAYS: f64 = 13.0;

pub fn done_in_week_ending(done: &BTreeSet<Date>, day: Date) -> usize {
    let first = day.saturating_sub(6.days());
    done.range(first..=day).count()
}

pub fn strength(done: &BTreeSet<Date>, since: Date, today: Date, per_week: f64) -> f64 {
    let per_day = (per_week / 7.0).clamp(1.0 / 7.0, 1.0);
    let keep = 0.5_f64.powf(per_day.sqrt() / SMOOTHING_DAYS);
    let first = done.first().copied().map_or(since, |day| day.min(since));
    let last = if done.contains(&today) { today } else { today.yesterday().unwrap_or(today) };
    first.series(1.day()).take_while(|day| *day <= last).fold(0.0, |score, day| {
        let met = (done_in_week_ending(done, day) as f64 / per_week).min(1.0);
        score * keep + met * (1.0 - keep)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const START: Date = date(2026, 9, 1);

    fn every(step: i64, days: i64) -> BTreeSet<Date> {
        (0..days).step_by(step as usize).map(|offset| START.saturating_add(offset.days())).collect()
    }

    #[test]
    fn strength_grows_with_repetition_and_stays_below_one() {
        let short = strength(&every(1, 14), START, date(2026, 9, 14), 7.0);
        let long = strength(&every(1, 90), START, date(2026, 11, 29), 7.0);
        assert!(short > 0.2 && short < long && long < 1.0, "{short} {long}");
    }

    #[test]
    fn one_missed_day_costs_little() {
        let mut done = every(1, 60);
        let before = strength(&done, START, date(2026, 10, 30), 7.0);
        done.remove(&date(2026, 10, 29));
        let after = strength(&done, START, date(2026, 10, 30), 7.0);
        assert!(before - after < 0.03, "{before} {after}");
    }

    #[test]
    fn a_habit_done_three_times_a_week_can_reach_full_strength() {
        let result = strength(&every(2, 300), START, START.saturating_add(299.days()), 3.0);
        assert!(result > 0.95, "{result}");
    }

    #[test]
    fn today_does_not_count_against_you_before_it_is_over() {
        let done = every(1, 30);
        let last_day = START.saturating_add(29.days());
        let next_morning = last_day.saturating_add(1.day());
        assert_eq!(strength(&done, START, last_day, 7.0), strength(&done, START, next_morning, 7.0));
    }
}
