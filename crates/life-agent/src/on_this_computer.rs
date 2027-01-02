use crate::desk::PersonAtTheDesk;
use crate::preferences::Preferences;
use jiff::Zoned;
use life_core::location::{Location, state_folder};
use life_tools::errands::shelf::Shelf;
use life_tools::tools::Tools;
use std::env;
use std::path::PathBuf;

pub const DESK_VARIABLE: &str = "LIFE_DESK";
pub const SAID_AT_VARIABLE: &str = "LIFE_SAID_AT";
pub const CAUTION_VARIABLE: &str = "LIFE_ASK_ALWAYS";

pub fn requests_of_phones() -> Shelf {
    Shelf::in_folder(state_folder().join("assistant").join("requests"))
}

pub trait OnThisComputer: Sized {
    fn from_environment() -> life_core::Result<Self>;
    fn from_variables(variables: &[(String, String)]) -> Result<Self, String>;
    fn for_apps() -> Self;
    fn for_an_app(self, settings: PathBuf) -> Self;
    fn with_desk(self, socket: PathBuf) -> Self;
}

impl OnThisComputer for Tools {
    fn from_environment() -> life_core::Result<Self> {
        let tools = Self::at(Location::from_environment()?);
        Ok(opened(
            tools,
            env::var_os(DESK_VARIABLE).map(PathBuf::from),
            env::var_os(CAUTION_VARIABLE).is_some(),
            env::var(SAID_AT_VARIABLE).ok().as_deref(),
        ))
    }

    fn from_variables(variables: &[(String, String)]) -> Result<Self, String> {
        let find = |wanted: &str| variables.iter().find(|(name, _)| name == wanted).map(|(_, value)| value);
        let location = match (find("LIFE_DIR"), find("LIFE_DEVICE")) {
            (Some(root), Some(device)) => Location { root: root.into(), device: device.clone() },
            _ => Location::from_environment().map_err(|error| error.to_string())?,
        };
        let desk = find(DESK_VARIABLE).map(PathBuf::from);
        Ok(opened(
            Self::at(location),
            desk,
            find(CAUTION_VARIABLE).is_some(),
            find(SAID_AT_VARIABLE).map(String::as_str),
        ))
    }

    fn for_apps() -> Self {
        let location = Location::from_environment().map_err(|error| error.to_string());
        Self::of(location).for_an_app(state_folder())
    }

    fn for_an_app(self, settings: PathBuf) -> Self {
        self.only_in_a_folder_that_exists()
            .asking_always_when(move || Preferences::load(&settings).asks_always)
    }

    fn with_desk(self, socket: PathBuf) -> Self {
        self.beside(PersonAtTheDesk { socket })
    }
}

fn opened(tools: Tools, desk: Option<PathBuf>, asks_always: bool, said_at: Option<&str>) -> Tools {
    let tools = match desk {
        Some(socket) => tools.with_desk(socket),
        None => tools,
    };
    let tools = match said_at.and_then(|said_at| said_at.parse::<Zoned>().ok()) {
        Some(said_at) => tools.with_clock(move || said_at.clone()),
        None => tools,
    };
    if asks_always { tools.asking_always() } else { tools }
}
