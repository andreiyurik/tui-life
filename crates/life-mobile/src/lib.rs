mod life;
mod panel;
mod typing;

pub use life::{Life, LifeError, Measured, Reminder};
pub use panel::*;
pub use typing::*;

use jiff::civil::Date;

uniffi::setup_scaffolding!();

uniffi::custom_type!(Date, String, {
    remote,
    lower: |day| day.to_string(),
    try_lift: |text| Ok(text.parse()?),
});
