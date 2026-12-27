use crate::clock::Stamp;
use crate::schema;
use serde::{Deserialize, Serialize};
use serde_json::Map;
pub use serde_json::Value;
pub use serde_json::json;

pub type Fields = Map<String, Value>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Author {
    #[default]
    Me,
    Llm,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: Stamp,
    pub by: Author,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<Stamp>,
    #[serde(flatten)]
    pub action: Action,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Action {
    Set {
        kind: String,
        #[serde(rename = "ref")]
        reference: String,
        fields: Fields,
    },
    Drop {
        kind: String,
        #[serde(rename = "ref")]
        reference: String,
    },
    Undo {
        target: Stamp,
    },
}

impl Event {
    pub fn undo_key(&self) -> &Stamp {
        self.batch.as_ref().unwrap_or(&self.id)
    }

    pub fn is_undo(&self) -> bool {
        matches!(self.action, Action::Undo { .. })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase", deny_unknown_fields)]
pub enum Change {
    Set {
        kind: String,
        #[serde(rename = "ref", default, skip_serializing_if = "Option::is_none")]
        reference: Option<String>,
        fields: Fields,
    },
    Drop {
        kind: String,
        #[serde(rename = "ref")]
        reference: String,
    },
}

impl Change {
    pub fn create(kind: &str, fields: Fields) -> Self {
        Self::Set { kind: kind.to_owned(), reference: None, fields }
    }

    pub fn set(kind: &str, reference: impl Into<String>, fields: Fields) -> Self {
        Self::Set { kind: kind.to_owned(), reference: Some(reference.into()), fields }
    }

    pub fn drop(kind: &str, reference: impl Into<String>) -> Self {
        Self::Drop { kind: kind.to_owned(), reference: reference.into() }
    }

    pub fn from_json(value: Value) -> Result<Self, String> {
        let mut change = serde_json::from_value(value).map_err(|error| error.to_string())?;
        if let Self::Set { kind, fields, .. } = &mut change {
            schema::coerce(kind, fields);
        }
        Ok(change)
    }

    pub fn kind(&self) -> &str {
        match self {
            Self::Set { kind, .. } | Self::Drop { kind, .. } => kind,
        }
    }

    pub fn reference(&self) -> Option<String> {
        match self {
            Self::Set { kind, reference, fields } => {
                reference.clone().or_else(|| schema::fixed_reference(kind, fields))
            }
            Self::Drop { reference, .. } => Some(reference.clone()),
        }
    }
}

#[macro_export]
macro_rules! fields {
    ($($name:literal: $value:expr),* $(,)?) => {{
        #[allow(unused_mut)]
        let mut fields = $crate::event::Fields::new();
        $(fields.insert($name.to_owned(), $crate::event::json!($value));)*
        fields
    }};
}
