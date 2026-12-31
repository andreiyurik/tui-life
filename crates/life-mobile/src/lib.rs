mod birth;
mod life;
mod moment;
mod panel;
mod typing;

pub use birth::{Birth, BirthQuestion, Born, DayOffer};
pub use life::{Life, LifeError, Measured, Reminder, Said, StepBack};
pub use moment::*;
pub use panel::*;
pub use typing::*;

use jiff::civil::Date;

uniffi::setup_scaffolding!();

uniffi::custom_type!(Date, String, {
    remote,
    lower: |day| day.to_string(),
    try_lift: |text| Ok(text.parse()?),
});
