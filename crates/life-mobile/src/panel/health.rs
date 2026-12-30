use super::{Point, points};
use jiff::civil::Date;
use life_core::Snapshot;
use life_core::capture::{TAPE_MEASURES, trimmed};
use life_core::health::{Health, MeasureNow, WEIGHT, believable_range};
use life_core::money::capitalized;
use life_core::text::{signed, value_text};
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct HealthPage {
    pub measures: Vec<MeasureLine>,
    pub fields: Vec<MeasureField>,
    pub body_fat_is_calculated: bool,
    pub body_fat_needs: Vec<String>,
    pub weigh_due: Option<Date>,
    pub tape_due: Option<Date>,
    pub facts: Vec<Fact>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct Fact {
    pub title: String,
    pub value: String,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MeasureLine {
    pub name: String,
    pub title: String,
    pub value: String,
    pub change: Option<String>,
    pub is_better: Option<bool>,
    pub target: Option<String>,
    pub target_value: Option<f64>,
    pub is_on_target: bool,
    pub reaches_on: Option<Date>,
    pub per_week: Option<String>,
    pub day: Date,
    pub points: Vec<Point>,
    pub to_go: Option<String>,
    pub is_moving_well: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, uniffi::Record)]
pub struct MeasureField {
    pub name: String,
    pub title: String,
    pub unit: String,
    pub last: Option<String>,
    pub last_value: Option<f64>,
    pub least: f64,
    pub most: f64,
}

const ANY_NUMBER: (f64, f64) = (0.0, 1000.0);

fn facts(health: &Health) -> Vec<Fact> {
    let is_a_length_or_weight = |name: &str| name == WEIGHT || TAPE_MEASURES.contains(&name);
    let others = health.measures.iter().filter(|one| one.shown && !is_a_length_or_weight(&one.name));
    let fact = |name: &str, title: &str| Fact {
        title: title.to_owned(),
        value: health.wellbeing.told(name, health).value,
    };
    others.map(|one| fact(&one.name, &one.title)).filter(|fact| !fact.value.is_empty()).collect()
}

impl HealthPage {
    pub(super) fn of(data: &Snapshot) -> Self {
        let health = &data.health;
        let known: BTreeMap<&str, &MeasureNow> = health
            .weight
            .iter()
            .chain(&health.tape)
            .map(|measure| (measure.name.as_str(), measure))
            .collect();
        let field = |name: &str, usual: &str| {
            let measure = known.get(name);
            let unit = measure.map_or(usual, |measure| measure.unit.as_str());
            let (least, most) = believable_range(name, unit).unwrap_or(ANY_NUMBER);
            MeasureField {
                least,
                most,
                last_value: measure.map(|measure| measure.value),
                name: name.to_owned(),
                title: capitalized(name),
                unit: unit.to_owned(),
                last: measure.map(|measure| trimmed(measure.value)),
            }
        };
        let measures = health.weight.iter().chain(&health.body_fat).chain(&health.tape);
        Self {
            measures: measures.map(MeasureLine::of).collect(),
            fields: std::iter::once(field("weight", "kg"))
                .chain(TAPE_MEASURES.iter().map(|name| field(name, "cm")))
                .collect(),
            body_fat_is_calculated: health.body_fat_is_calculated,
            body_fat_needs: health.body_fat_needs.iter().map(|need| (*need).to_owned()).collect(),
            weigh_due: health.weigh_due,
            tape_due: health.tape_due,
            facts: facts(health),
        }
    }
}

impl MeasureLine {
    fn of(measure: &MeasureNow) -> Self {
        let change = measure.since_last.filter(|change| *change != 0.0);
        Self {
            name: measure.name.clone(),
            title: capitalized(&measure.name),
            value: value_text(measure.value, &measure.unit),
            change: change.map(signed),
            is_better: change.and_then(|change| measure.moves_toward_target(change)),
            target: measure.target.map(|target| value_text(target, &measure.unit)),
            target_value: measure.target,
            is_on_target: measure.target.is_some_and(|target| target == measure.value),
            reaches_on: measure.reaches_on,
            per_week: measure.per_week.map(signed),
            day: measure.day,
            points: points(&measure.points),
            to_go: measure
                .left_to_target(measure.value)
                .filter(|left| *left > 0.0)
                .map(|left| format!("{} to go", trimmed((left * 10.0).round() / 10.0))),
            is_moving_well: measure.per_week.and_then(|pace| measure.moves_toward_target(pace)),
        }
    }
}
