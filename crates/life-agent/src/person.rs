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
    fn looked(&self, what: &str);
    fn saved(&self, told: &[String]);
    fn ask(&self, changes: Vec<Change>, told: Vec<String>) -> Result<Answer, String>;
}
