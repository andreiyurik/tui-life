#[cfg(target_os = "android")]
mod android;
mod assistant;
mod birth;
mod life;
mod link;
mod moment;
mod panel;
mod typing;

pub use assistant::*;
pub use birth::{Birth, BirthQuestion, Born, DayOffer};
pub use life::{Life, LifeError, Measured, Reminder, Said, StepBack};
pub use link::{Joined, Laptop, Link, LinkError, Met, is_a_code};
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
