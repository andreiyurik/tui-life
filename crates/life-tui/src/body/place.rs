use life_core::health::{BODY_FAT, WEIGHT};
use life_core::tracked::{ENDURANCE, HRV, Own, Thing};
use life_core::vital::GARMIN;
use life_core::vital::{
    CARDIO, HBA1C, LDL, MUSCLE, PRESSURE, PRESSURE_LOWER, PRESSURE_UPPER, PULSE, SLEEP, SLEEP_END,
    SLEEP_START, STEPS, STRENGTH, VO2MAX, Vital, WAIST,
};
use std::collections::BTreeSet;
use std::sync::{LazyLock, Mutex, PoisonError};

static OWN: LazyLock<Mutex<BTreeSet<&'static OwnPlace>>> = LazyLock::new(Mutex::default);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OwnPlace {
    name: &'static str,
    title: &'static str,
    unit: &'static str,
    first_words: &'static str,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Place {
    Sleep,
    Endurance,
    Strength,
    Neck,
    Chest,
    Arm,
    Waist,
    Hips,
    Thigh,
    Pressure,
    Weight,
    BodyFat,
    Muscle,
    Pulse,
    Steps,
    Hrv,
    Garmin,
    Ldl,
    Hba1c,
    Own(&'static OwnPlace),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

impl Place {
    pub const ALL: [Self; 19] = [
        Self::Sleep,
        Self::Endurance,
        Self::Strength,
        Self::Neck,
        Self::Chest,
        Self::Arm,
        Self::Waist,
        Self::Hips,
        Self::Thigh,
        Self::Pressure,
        Self::Weight,
        Self::BodyFat,
        Self::Muscle,
        Self::Pulse,
        Self::Steps,
        Self::Hrv,
        Self::Garmin,
        Self::Ldl,
        Self::Hba1c,
    ];
    pub const IN_FRONT: [Self; 4] = [Self::Sleep, Self::Endurance, Self::Strength, Self::Waist];
    pub const ON_THE_TAPE: [Self; 6] =
        [Self::Neck, Self::Chest, Self::Arm, Self::Waist, Self::Hips, Self::Thigh];
    pub const PLATES: [Self; 3] = [Self::Pressure, Self::Weight, Self::BodyFat];

    pub fn name(self) -> &'static str {
        match self {
            Self::Sleep => SLEEP,
            Self::Endurance => ENDURANCE,
            Self::Strength => STRENGTH,
            Self::Neck => "neck",
            Self::Chest => "chest",
            Self::Arm => "arm",
            Self::Waist => WAIST,
            Self::Hips => "hips",
            Self::Thigh => "thigh",
            Self::Pressure => PRESSURE,
            Self::Weight => WEIGHT,
            Self::BodyFat => BODY_FAT,
            Self::Muscle => MUSCLE,
            Self::Pulse => PULSE,
            Self::Steps => STEPS,
            Self::Hrv => HRV,
            Self::Garmin => GARMIN,
            Self::Ldl => LDL,
            Self::Hba1c => HBA1C,
            Self::Own(own) => own.name,
        }
    }

    pub fn first_words(self) -> &'static str {
        match self {
            Self::Sleep => "sleep ",
            Self::Endurance => "cardio ",
            Self::Strength => "strength ",
            Self::Neck => "neck ",
            Self::Chest => "chest ",
            Self::Arm => "arm ",
            Self::Waist => "waist ",
            Self::Hips => "hips ",
            Self::Thigh => "thigh ",
            Self::Pressure => "pressure ",
            Self::Weight => "weight ",
            Self::BodyFat => "body-fat ",
            Self::Muscle => "muscle ",
            Self::Pulse => "pulse ",
            Self::Steps => "steps ",
            Self::Hrv | Self::Garmin => "",
            Self::Ldl => "ldl ",
            Self::Hba1c => "hba1c ",
            Self::Own(own) => own.first_words,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Garmin => "Garmin",
            Self::Own(own) => own.title,
            place => Thing::named(place.name()).map_or("", |thing| thing.title),
        }
    }

    pub fn short_title(self) -> &'static str {
        if self == Self::BodyFat { "Fat" } else { self.title() }
    }

    pub fn named(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|place| place.name() == name)
    }

    pub fn own(own: &Own) -> Self {
        let mut known = OWN.lock().unwrap_or_else(PoisonError::into_inner);
        let is_it =
            |place: &&&OwnPlace| place.name == own.name && place.title == own.title && place.unit == own.unit;
        if let Some(place) = known.iter().find(is_it) {
            return Self::Own(place);
        }
        let kept = |text: &str| -> &'static str { Box::leak(text.to_owned().into_boxed_str()) };
        let place: &'static OwnPlace = Box::leak(Box::new(OwnPlace {
            name: kept(&own.name),
            title: kept(&own.title),
            unit: kept(&own.unit),
            first_words: kept(&format!("{} ", own.name)),
        }));
        known.insert(place);
        Self::Own(place)
    }

    pub fn is_on_the_tape(self) -> bool {
        Self::ON_THE_TAPE.contains(&self)
    }

    pub fn is_a_plate(self) -> bool {
        Self::PLATES.contains(&self)
    }

    pub fn takes_a_value(self) -> bool {
        !matches!(self, Self::Hrv | Self::Garmin)
    }

    pub fn takes_a_target(self) -> bool {
        !matches!(
            self,
            Self::Sleep | Self::Endurance | Self::Strength | Self::Pressure | Self::Hrv | Self::Garmin
        ) && !matches!(self, Self::Ldl | Self::Hba1c)
    }

    pub fn is_one_number(self) -> bool {
        !matches!(self, Self::Sleep | Self::Endurance | Self::Strength | Self::Pressure)
    }

    pub fn groups_of_measures(self) -> Vec<Vec<&'static str>> {
        match self {
            Self::Sleep => vec![vec![SLEEP, SLEEP_START, SLEEP_END]],
            Self::Endurance => vec![vec![CARDIO], vec![VO2MAX]],
            Self::Pressure => vec![vec![PRESSURE_UPPER, PRESSURE_LOWER]],
            Self::Hrv | Self::Garmin => Vec::new(),
            place => vec![vec![place.name()]],
        }
    }

    pub fn usual_unit(self) -> &'static str {
        match self {
            Self::Endurance => "ml/kg/min",
            Self::Pressure => "mmHg",
            Self::Hrv => "ms",
            Self::Garmin => "",
            Self::Own(own) => own.unit,
            place => Vital::named(place.name()).map_or("", |vital| vital.unit),
        }
    }

    pub fn how_to_measure(self) -> &'static str {
        match self {
            Self::Neck => "Around the neck, just below the larynx",
            Self::Chest => "Around the fullest part, arms down",
            Self::Arm => "Around the middle of the upper arm, relaxed",
            Self::Waist => {
                "Halfway between the lowest rib and the hip bone, after breathing out. Measured at the navel before? Stay there"
            }
            Self::Hips => "Around the widest part",
            Self::Thigh => "Around the widest part of the leg",
            Self::Weight => "In the morning, before breakfast",
            Self::BodyFat => "From your scale, or worked out from the tape",
            Self::Sleep => "From going to bed to getting up, like 23:30-7:05, or only 7h",
            Self::Endurance => "Brisk minutes of today, like 30. Hard minutes count twice",
            Self::Strength => "Minutes of strength today, like 40",
            Self::Pressure => "Both numbers, like 124/79. Sit for 5 minutes first",
            Self::Muscle => "From your scale. Take the same line of it each time",
            Self::Pulse => "Beats in a minute, at rest",
            Self::Steps => "Steps of today",
            Self::Ldl | Self::Hba1c => "From the paper of your laboratory",
            Self::Hrv | Self::Garmin => "Comes from the watch",
            Self::Own(_) => "Measure it the same way each time",
        }
    }

    pub fn example(self) -> &'static str {
        match self {
            Self::Sleep => "23:30-7:05",
            Self::Endurance => "30",
            Self::Strength => "40",
            Self::Pressure => "124/79",
            _ => "",
        }
    }

    pub fn side(self) -> Side {
        match self {
            Self::Endurance | Self::Chest | Self::Waist | Self::Thigh | Self::Weight | Self::Pressure => {
                Side::Left
            }
            _ => Side::Right,
        }
    }

    pub(super) fn rank_in_lines(self) -> usize {
        const ORDER: [Place; 8] = [
            Place::Weight,
            Place::BodyFat,
            Place::Waist,
            Place::Sleep,
            Place::Endurance,
            Place::Strength,
            Place::Pressure,
            Place::Muscle,
        ];
        ORDER.iter().position(|place| *place == self).unwrap_or(ORDER.len())
    }

    pub fn height_on_body(self) -> Option<f32> {
        Some(match self {
            Self::Neck | Self::Sleep => 1.09,
            Self::Chest | Self::Endurance => 2.24,
            Self::Arm | Self::Strength => 2.42,
            Self::Waist => 2.85,
            Self::Hips => 3.62,
            Self::Thigh => 4.82,
            _ => return None,
        })
    }

    pub(super) fn of_trunk_at(y: f32) -> Option<Self> {
        Some(match y {
            _ if y < 0.98 => return None,
            _ if y < 1.36 => Self::Neck,
            _ if y < 2.45 => Self::Chest,
            _ if y < 3.25 => Self::Waist,
            _ if y < 3.95 => Self::Hips,
            _ if y < 5.60 => Self::Thigh,
            _ if y < 6.80 => return None,
            _ => Self::Weight,
        })
    }

    pub(super) fn of_front_at(y: f32) -> Option<Self> {
        Some(match y {
            _ if y < 1.36 => Self::Sleep,
            _ if y < 2.45 => Self::Endurance,
            _ if y < 3.25 => Self::Waist,
            _ if y < 6.80 => return None,
            _ => Self::Weight,
        })
    }
}
