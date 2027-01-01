use crate::before_and_after::BeforeAndAfter;
use life_core::Change;
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Answer {
    Saved(Vec<String>),
    Refused(String),
    Failed(String),
}

pub trait Person: Send + Sync {
    fn request_wanted(&self) -> Result<Option<String>, String>;
    fn looked(&self, what: &str);
    fn saved(&self, said: &str, shown: &[BeforeAndAfter]);
    fn took_back(&self, said: &str, told: &str);
    fn ask(&self, said: &str, changes: Vec<Change>, shown: Vec<BeforeAndAfter>) -> Result<Answer, String>;
}
