use crate::event::Fields;
use crate::store::{Record, Store};
use crate::vital::Gathered;
use jiff::ToSpan;
use jiff::civil::Date;
use serde::Deserialize;
use std::collections::BTreeMap;

pub type Point = (Date, f64);

const PACE_WINDOW_DAYS: i64 = 28;
const PACE_NEEDS_DAYS: i64 = 10;
const PACE_NEEDS_POINTS: usize = 3;
const LEAST_DIFFERENCE: f64 = 0.005;
const FURTHEST_FORECAST_DAYS: f64 = 3650.0;

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct Measure {
    name: String,
    day: Date,
    value: f64,
    unit: Option<String>,
    #[serde(default)]
    readings: Vec<f64>,
}

impl Measure {
    fn true_readings(&mut self) -> Vec<f64> {
        let readings = std::mem::take(&mut self.readings);
        let gathered = Gathered::by(&self.name, self.unit.as_deref().unwrap_or_default());
        let are_true = readings.len() > 1 && (gathered.of(&readings) - self.value).abs() < LEAST_DIFFERENCE;
        if are_true { readings } else { Vec::new() }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Series {
    pub unit: Option<String>,
    pub values: BTreeMap<Date, f64>,
    pub readings: BTreeMap<Date, Vec<f64>>,
}

impl Series {
    pub fn until(&self, day: Date) -> impl DoubleEndedIterator<Item = Point> {
        self.values.range(..=day).map(|(day, value)| (*day, *value))
    }

    pub fn latest(&self, day: Date) -> Option<Point> {
        self.until(day).next_back()
    }

    pub fn readings_on(&self, day: Date) -> Vec<f64> {
        let single = || self.values.get(&day).map(|value| vec![*value]);
        self.readings.get(&day).cloned().or_else(single).unwrap_or_default()
    }
}

pub fn readings_in(fields: &Fields) -> Vec<f64> {
    let known = fields.iter().filter(|(_, value)| !value.is_null());
    let known: Fields = known.map(|(name, value)| (name.clone(), value.clone())).collect();
    let Ok(mut measure) = Measure::deserialize(&known) else { return Vec::new() };
    match measure.true_readings() {
        readings if readings.is_empty() => vec![measure.value],
        readings => readings,
    }
}

pub fn measures(store: &Store) -> BTreeMap<String, Series> {
    let mut measures: BTreeMap<String, Series> = BTreeMap::new();
    let mut records: Vec<&Record> = store.records("measure").collect();
    records.sort_by(|left, right| left.changed.cmp(&right.changed));
    for mut measure in records.into_iter().filter_map(Record::read::<Measure>) {
        let readings = measure.true_readings();
        let series = measures.entry(measure.name).or_default();
        if !readings.is_empty() {
            series.readings.insert(measure.day, readings);
        }
        series.values.insert(measure.day, measure.value);
        series.unit = measure.unit.or_else(|| series.unit.take());
    }
    measures
}

pub fn days_between(from: Date, to: Date) -> i64 {
    from.until(to).map_or(0, |span| i64::from(span.get_days()))
}

pub fn per_week(points: &[Point], today: Date) -> Option<f64> {
    let since = today.saturating_sub(PACE_WINDOW_DAYS.days());
    let recent: Vec<(f64, f64)> = points
        .iter()
        .filter(|(day, _)| *day >= since && *day <= today)
        .map(|(day, value)| (days_between(since, *day) as f64, *value))
        .collect();
    let spread = recent.last()?.0 - recent.first()?.0;
    if recent.len() >= PACE_NEEDS_POINTS && spread >= PACE_NEEDS_DAYS as f64 {
        return Some(slope(&recent) * 7.0);
    }
    average_per_week(points, today)
}

pub fn average_per_week(points: &[Point], today: Date) -> Option<f64> {
    let ((first, start), (_, current)) = (points.first()?, points.last()?);
    let days = days_between(*first, today);
    (days >= PACE_NEEDS_DAYS).then(|| (current - start) / days as f64 * 7.0)
}

fn slope(points: &[(f64, f64)]) -> f64 {
    let count = points.len() as f64;
    let (sum_x, sum_y) = points.iter().fold((0.0, 0.0), |(x, y), point| (x + point.0, y + point.1));
    let (mean_x, mean_y) = (sum_x / count, sum_y / count);
    let (up, down) = points.iter().fold((0.0, 0.0), |(up, down), (x, y)| {
        (up + (x - mean_x) * (y - mean_y), down + (x - mean_x).powi(2))
    });
    up / down
}

pub fn reaches_on(current: f64, target: f64, per_week: f64, today: Date) -> Option<Date> {
    let days = (target - current) / per_week * 7.0;
    (days.is_finite() && days > 0.0 && days <= FURTHEST_FORECAST_DAYS)
        .then(|| today.saturating_add((days.ceil() as i64).days()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    const TODAY: Date = date(2026, 12, 27);

    fn falling(step: usize, loss_per_day: f64) -> Vec<Point> {
        (0..=56)
            .rev()
            .step_by(step)
            .map(|back: i64| (TODAY.saturating_sub(back.days()), 80.0 + back as f64 * loss_per_day))
            .collect()
    }

    #[test]
    fn the_pace_follows_the_last_four_weeks() {
        let pace = per_week(&falling(4, 0.1), TODAY).unwrap();
        assert!((pace + 0.7).abs() < 1e-9, "{pace}");
        let mut slowed = falling(4, 0.1);
        for (day, value) in &mut slowed {
            if *day >= TODAY.saturating_sub(28.days()) {
                *value = 82.8;
            }
        }
        assert!(per_week(&slowed, TODAY).unwrap().abs() < 1e-9);
    }

    #[test]
    fn too_little_data_gives_no_pace() {
        assert_eq!(per_week(&[], TODAY), None);
        assert_eq!(per_week(&[(TODAY, 80.0)], TODAY), None);
        assert_eq!(per_week(&[(TODAY.saturating_sub(2.days()), 81.0), (TODAY, 80.0)], TODAY), None);
    }

    #[test]
    fn a_forecast_exists_only_when_moving_toward_the_target() {
        assert_eq!(reaches_on(80.0, 78.0, -0.7, TODAY), Some(date(2027, 1, 16)));
        assert_eq!(reaches_on(80.0, 78.0, 0.7, TODAY), None);
        assert_eq!(reaches_on(80.0, 78.0, 0.0, TODAY), None);
        assert_eq!(reaches_on(80.0, 78.0, -0.000_1, TODAY), None);
    }
}
