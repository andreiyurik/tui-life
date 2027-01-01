use crate::clock::Stamp;
use crate::schema;
use serde::{Deserialize, Deserializer, Serialize};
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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Origin {
    pub from: String,
    #[serde(skip_serializing_if = "is_false")]
    pub approved: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub said: Option<String>,
}

fn is_false(flag: &bool) -> bool {
    !flag
}

impl Origin {
    pub fn of(from: &str) -> Self {
        Self { from: from.to_owned(), ..Self::default() }
    }

    pub fn approved(self) -> Self {
        Self { approved: true, ..self }
    }

    pub fn answering(self, request: &str) -> Self {
        Self { request: Some(request.to_owned()), ..self }
    }

    pub fn said_in(self, said: Option<&str>) -> Self {
        Self { said: said.map(str::to_owned), ..self }
    }
}

fn readable_origin<'de, D: Deserializer<'de>>(given: D) -> Result<Option<Origin>, D::Error> {
    let unreadable = Origin { approved: true, ..Origin::default() };
    Ok(Option::<Value>::deserialize(given)?.map(|value| serde_json::from_value(value).unwrap_or(unreadable)))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub id: Stamp,
    pub by: Author,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub batch: Option<Stamp>,
    #[serde(default, skip_serializing_if = "Option::is_none", deserialize_with = "readable_origin")]
    pub origin: Option<Origin>,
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
