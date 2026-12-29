use crate::event::Change;
use crate::fields;
use crate::store::{Record, Store};
use crate::vital::{
    BODY_FAT, CARDIO, GARMIN, HBA1C, HEIGHT, LDL, MUSCLE, PRESSURE, PRESSURE_LOWER, PRESSURE_UPPER, PULSE,
    SLEEP, STEPS, STRENGTH, VO2MAX, Vital, WAIST, WATCH_HRV, WATCH_MODERATE, WATCH_PULSE, WATCH_SLEEP,
    WATCH_STEPS, WATCH_STRENGTH, WATCH_VIGOROUS, WATCH_VO2MAX, WEIGHT, is_from_the_watch, title_of,
};
use serde::Deserialize;
use std::collections::BTreeMap;

pub const TRACKED: &str = "tracked";
pub const ENDURANCE: &str = "endurance";
pub const HRV: &str = "hrv";
const SHOWN: &str = "shown";
const HIDDEN: &str = "hidden";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Recommended,
    Shape,
    Blood,
    More,
    Own,
}

impl Group {
    pub const ALL: [Self; 5] = [Self::Recommended, Self::Shape, Self::Blood, Self::More, Self::Own];

    pub fn title(self) -> &'static str {
        match self {
            Self::Recommended => "Recommended",
            Self::Shape => "Body shape",
            Self::Blood => "Blood",
            Self::More => "More",
            Self::Own => "Your own",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thing {
    pub name: &'static str,
    pub title: &'static str,
    pub group: Group,
    pub is_usual: bool,
    pub measures: &'static [&'static str],
    pub about: &'static str,
}

const fn thing(
    name: &'static str,
    title: &'static str,
    group: Group,
    is_usual: bool,
    measures: &'static [&'static str],
    about: &'static str,
) -> Thing {
    Thing { name, title, group, is_usual, measures, about }
}

pub const THINGS: &[Thing] = &[
    thing(WAIST, "Waist", Group::Recommended, true, &[WAIST], "Tells more about the risk than weight alone"),
    thing(
        ENDURANCE,
        "Endurance",
        Group::Recommended,
        true,
        &[VO2MAX, CARDIO, WATCH_VO2MAX, WATCH_MODERATE, WATCH_VIGOROUS],
        "People with better endurance live longer",
    ),
    thing(
        STRENGTH,
        "Strength",
        Group::Recommended,
        true,
        &[STRENGTH, WATCH_STRENGTH],
        "Two days a week add to brisk minutes",
    ),
    thing(
        SLEEP,
        "Sleep",
        Group::Recommended,
        true,
        &[SLEEP, WATCH_SLEEP],
        "The same hours matter, not only how long",
    ),
    thing(
        PRESSURE,
        "Pressure",
        Group::Recommended,
        true,
        &[PRESSURE_UPPER, PRESSURE_LOWER],
        "High pressure mostly has no signs. Only a cuff shows it",
    ),
    thing(WEIGHT, "Weight", Group::Recommended, true, &[WEIGHT], "One day says little. Look at the weeks"),
    thing(BODY_FAT, "Body fat", Group::More, true, &[BODY_FAT], "From a scale, or worked out from the tape"),
    thing(MUSCLE, "Muscle", Group::More, false, &[MUSCLE], "From a scale: look at the direction"),
    thing("chest", "Chest", Group::Shape, false, &["chest"], "For looks and training"),
    thing("arm", "Arm", Group::Shape, false, &["arm"], "For looks and training"),
    thing("hips", "Hips", Group::Shape, false, &["hips"], "For looks, and for fat from the tape"),
    thing("thigh", "Thigh", Group::Shape, false, &["thigh"], "For looks and training"),
    thing("neck", "Neck", Group::Shape, false, &["neck"], "Only for body fat from the tape"),
    thing(LDL, "LDL", Group::Blood, true, &[LDL], "Your doctor says when to test"),
    thing(HBA1C, "HbA1c", Group::Blood, false, &[HBA1C], "Your doctor says when to test"),
    thing(PULSE, "Pulse", Group::More, false, &[PULSE, WATCH_PULSE], "At rest, compared with your usual"),
    thing(STEPS, "Steps", Group::More, false, &[STEPS, WATCH_STEPS], "From a watch, or typed"),
    thing(HRV, "HRV", Group::More, false, &[WATCH_HRV], "From a watch. Compare it only with yourself"),
];

impl Thing {
    pub fn named(name: &str) -> Option<&'static Self> {
        THINGS.iter().find(|thing| thing.name == name)
    }

    pub fn of_measure(measure: &str) -> Option<&'static Self> {
        THINGS.iter().find(|thing| thing.measures.contains(&measure))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Own {
    pub name: String,
    pub title: String,
    pub unit: String,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
struct TrackedRecord {
    state: String,
    title: Option<String>,
    unit: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracked {
    chosen: BTreeMap<String, TrackedRecord>,
}

impl Tracked {
    pub fn of(store: &Store) -> Self {
        let records = store.records(TRACKED);
        let chosen =
            records.filter_map(|record: &Record| Some((record.reference.clone(), record.read()?))).collect();
        Self { chosen }
    }

    pub fn is_shown(&self, name: &str, has_values: bool) -> bool {
        match self.chosen.get(name) {
            Some(record) => record.state == SHOWN,
            None => has_values || Thing::named(name).is_some_and(|thing| thing.is_usual),
        }
    }

    pub fn is_hidden(&self, name: &str) -> bool {
        self.chosen.get(name).is_some_and(|record| record.state == HIDDEN)
    }

    pub fn is_chosen(&self, name: &str) -> bool {
        self.chosen.get(name).is_some_and(|record| record.state == SHOWN)
    }

    pub fn own(&self) -> Vec<Own> {
        let own = self.chosen.iter().filter(|(name, _)| {
            Thing::named(name).is_none()
                && Vital::named(name).is_none()
                && !is_from_the_watch(name)
                && *name != GARMIN
        });
        own.map(|(name, record)| Own {
            name: name.clone(),
            title: record.title.clone().unwrap_or_else(|| title_of(name)),
            unit: record.unit.clone().unwrap_or_default(),
        })
        .collect()
    }
}

pub fn title_of_thing(name: &str) -> String {
    Thing::named(name).map_or_else(|| title_of(name), |thing| thing.title.to_owned())
}

pub fn is_a_place_name(name: &str) -> bool {
    Thing::named(name).is_some() || name == HEIGHT
}

pub fn shown(name: &str, is_shown: bool) -> Change {
    Change::set(TRACKED, name, fields! { "name": name, "state": if is_shown { SHOWN } else { HIDDEN } })
}

pub fn own(name: &str, title: &str, unit: &str) -> Change {
    let mut fields = fields! { "name": name, "state": SHOWN, "title": title };
    if !unit.is_empty() {
        fields.extend(fields! { "unit": unit });
    }
    Change::set(TRACKED, name, fields)
}
