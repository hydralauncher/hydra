use std::collections::HashMap;

use serde_json::value::RawValue;

use crate::log_payload;

pub type Row = Box<RawValue>;

pub enum Rows {
    List(Vec<Row>),
    Fields(HashMap<String, Row>),
    Null,
    Other,
}

impl Rows {
    pub fn parse(json: &str) -> Self {
        let parsed = match json.trim_start().as_bytes().first() {
            Some(b'[') => serde_json::from_str(json).map(Self::List),
            Some(b'{') => serde_json::from_str(json).map(Self::Fields),
            Some(b'n') | None => Ok(Self::Null),
            Some(_) => serde_json::from_str::<&RawValue>(json).map(|_| Self::Other),
        };
        parsed.unwrap_or(Self::Null)
    }

    pub fn summary(&self) -> Option<String> {
        match self {
            Self::List(items) => Some(log_payload::array_summary(items.len())),
            Self::Fields(fields) => Some(log_payload::object_summary(fields.len())),
            Self::Null | Self::Other => None,
        }
    }
}
