use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::ops::Deref;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde_json::Value;

use crate::library::Obj;

const SHARED_TEXT_MAX_LENGTH: usize = 24;
const PARSED_ON_READ: &str = "images";

#[derive(Default)]
pub struct Cell {
    value: OnceLock<Value>,
    json: Option<Box<str>>,
}

impl Cell {
    fn parsed_on_read(value: &Value) -> Option<Self> {
        Some(Self {
            value: OnceLock::new(),
            json: Some(serde_json::to_string(value).ok()?.into()),
        })
    }
}

impl Deref for Cell {
    type Target = Value;

    fn deref(&self) -> &Value {
        self.value.get_or_init(|| {
            self.json
                .as_deref()
                .and_then(|json| serde_json::from_str(json).ok())
                .unwrap_or_default()
        })
    }
}

impl From<Value> for Cell {
    fn from(value: Value) -> Self {
        Self {
            value: value.into(),
            json: None,
        }
    }
}

impl PartialEq for Cell {
    fn eq(&self, other: &Self) -> bool {
        (self.json.is_some() && self.json == other.json) || **self == **other
    }
}

#[derive(Default)]
struct Shape {
    keys: Box<[Box<str>]>,
    positions: HashMap<Box<str>, u32>,
}

impl Shape {
    fn position(&self, key: &str) -> Option<usize> {
        self.positions.get(key).map(|position| *position as usize)
    }

    fn of<'a>(keys: impl Iterator<Item = &'a str> + Clone) -> Arc<Self> {
        static KNOWN: OnceLock<Mutex<HashMap<u64, Vec<Arc<Shape>>>>> = OnceLock::new();
        let mut hasher = DefaultHasher::new();
        for key in keys.clone() {
            key.hash(&mut hasher);
        }
        let mut known = KNOWN
            .get_or_init(Mutex::default)
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let hash = hasher.finish();
        let same = known.get(&hash).and_then(|shapes| {
            shapes
                .iter()
                .find(|shape| shape.keys.iter().map(|key| &**key).eq(keys.clone()))
        });
        if let Some(shape) = same {
            return shape.clone();
        }
        known.retain(|_, shapes| {
            shapes.retain(|shape| Arc::strong_count(shape) > 1);
            !shapes.is_empty()
        });
        let keys: Box<[Box<str>]> = keys.map(Box::from).collect();
        let positions = keys
            .iter()
            .enumerate()
            .map(|(position, key)| (key.clone(), position as u32))
            .collect();
        let shape = Arc::new(Self { keys, positions });
        known.entry(hash).or_default().push(shape.clone());
        shape
    }
}

#[derive(Default)]
struct Fields {
    shape: Arc<Shape>,
    values: Box<[Arc<Cell>]>,
    object: OnceLock<Box<Obj>>,
}

#[derive(Clone, Default)]
pub struct Row(Arc<Fields>);

impl Row {
    fn new<'a>(
        keys: impl Iterator<Item = &'a str> + Clone,
        values: impl Iterator<Item = Arc<Cell>>,
    ) -> Self {
        Self(Arc::new(Fields {
            shape: Shape::of(keys),
            values: values.collect(),
            object: OnceLock::new(),
        }))
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.shared(key).map(|value| &***value)
    }

    pub fn contains_key(&self, key: &str) -> bool {
        self.0.shape.position(key).is_some()
    }

    pub fn shared(&self, key: &str) -> Option<&Arc<Cell>> {
        self.0.values.get(self.0.shape.position(key)?)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.0
            .shape
            .keys
            .iter()
            .zip(&self.0.values)
            .map(|(key, value)| (&**key, &***value))
    }

    pub fn to_object(&self) -> Obj {
        let mut object = Obj::with_capacity(self.0.values.len());
        object.extend(
            self.iter()
                .map(|(key, value)| (key.to_string(), value.clone())),
        );
        object
    }

    pub fn is_same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    pub fn address(&self) -> usize {
        Arc::as_ptr(&self.0) as usize
    }

    pub fn edit(&self) -> RowEdit<'_> {
        RowEdit {
            fields: self
                .0
                .shape
                .keys
                .iter()
                .map(|key| &**key)
                .zip(self.0.values.iter().cloned())
                .collect(),
        }
    }

    pub fn set(&mut self, key: &str, value: Value) {
        let value = Arc::new(Cell::from(value));
        let next = match self.0.shape.position(key) {
            Some(position) => {
                let mut values = self.0.values.clone();
                values[position] = value;
                Self(Arc::new(Fields {
                    shape: self.0.shape.clone(),
                    values,
                    object: OnceLock::new(),
                }))
            }
            None => {
                let mut edit = self.edit();
                edit.set(key, value);
                edit.finish()
            }
        };
        *self = next;
    }

    pub fn from_object(object: Obj, sharing: &mut Sharing) -> Self {
        let shape = Shape::of(object.keys().map(String::as_str));
        let values = object
            .into_iter()
            .map(|(key, value)| match value {
                Value::Object(fields) if key == PARSED_ON_READ && !fields.is_empty() => {
                    sharing.parsed_on_read(Value::Object(fields))
                }
                value => sharing.shared(value),
            })
            .collect();
        Self(Arc::new(Fields {
            shape,
            values,
            object: OnceLock::new(),
        }))
    }
}

impl Deref for Row {
    type Target = Obj;

    fn deref(&self) -> &Obj {
        self.0.object.get_or_init(|| Box::new(self.to_object()))
    }
}

impl From<Obj> for Row {
    fn from(object: Obj) -> Self {
        Self::from_object(object, &mut Sharing::default())
    }
}

impl PartialEq for Row {
    fn eq(&self, other: &Self) -> bool {
        if self.is_same(other) {
            return true;
        }
        if Arc::ptr_eq(&self.0.shape, &other.0.shape) {
            return self.0.values == other.0.values;
        }
        self.0.values.len() == other.0.values.len()
            && self
                .iter()
                .all(|(key, value)| other.get(key) == Some(value))
    }
}

impl fmt::Debug for Row {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_map().entries(self.iter()).finish()
    }
}

pub struct RowEdit<'a> {
    fields: Vec<(&'a str, Arc<Cell>)>,
}

impl<'a> RowEdit<'a> {
    fn position(&self, key: &str) -> Option<usize> {
        self.fields.iter().position(|(known, _)| *known == key)
    }

    pub fn set(&mut self, key: &'a str, value: Arc<Cell>) {
        match self.position(key) {
            Some(position) => self.fields[position].1 = value,
            None => self.fields.push((key, value)),
        }
    }

    pub fn set_opt(&mut self, key: &'a str, value: Option<Arc<Cell>>) {
        match value {
            Some(value) => self.set(key, value),
            None => {
                if let Some(position) = self.position(key) {
                    self.fields.swap_remove(position);
                }
            }
        }
    }

    pub fn finish(self) -> Row {
        Row::new(
            self.fields.iter().map(|(key, _)| *key),
            self.fields.iter().map(|(_, value)| value.clone()),
        )
    }
}

#[derive(Default)]
pub struct Sharing {
    known: HashMap<Value, Arc<Cell>>,
}

impl Sharing {
    fn is_shareable(value: &Value) -> bool {
        match value {
            Value::Null | Value::Bool(_) => true,
            Value::Number(number) => {
                !number.is_f64() || number.as_f64().is_some_and(|number| number.to_bits() == 0)
            }
            Value::String(text) => text.len() <= SHARED_TEXT_MAX_LENGTH,
            Value::Array(items) => items
                .iter()
                .all(|item| !item.is_array() && Self::is_shareable(item)),
            Value::Object(fields) => fields.is_empty(),
        }
    }

    fn parsed_on_read(&mut self, value: Value) -> Arc<Cell> {
        match Cell::parsed_on_read(&value) {
            Some(cell) => Arc::new(cell),
            None => self.shared(value),
        }
    }

    pub fn shared(&mut self, mut value: Value) -> Arc<Cell> {
        if !Self::is_shareable(&value) {
            trim(&mut value);
            return Arc::new(value.into());
        }
        if let Some(known) = self.known.get(&value) {
            return known.clone();
        }
        trim(&mut value);
        let shared = Arc::new(Cell::from(value.clone()));
        self.known.insert(value, shared.clone());
        shared
    }
}

fn trim(value: &mut Value) {
    match value {
        Value::Array(items) => {
            items.shrink_to_fit();
            items.iter_mut().for_each(trim);
        }
        Value::Object(fields) => fields.values_mut().for_each(trim),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn object(value: Value) -> Obj {
        match value {
            Value::Object(object) => object,
            _ => unreachable!(),
        }
    }

    fn sample() -> Obj {
        object(json!({
            "title": "A game with a title longer than what is shared",
            "shop": "steam",
            "objectId": "10",
            "isDeleted": false,
            "remoteId": null,
            "playTimeInMilliseconds": 12.5,
            "zero": -0.0,
            "wholeFloat": 1.0,
            "whole": 1,
            "tags": ["a", "b"],
            "nested": {"b": [1, {"c": null}], "a": {}},
            "images": {"https://a/1.png": {"avif": ["x", 64]}, "0": {}},
        }))
    }

    fn json_of(object: &Obj) -> String {
        serde_json::to_string(object).unwrap()
    }

    #[test]
    fn a_row_is_its_object() {
        let object = sample();
        let row = Row::from(object.clone());
        assert_eq!(json_of(&row.to_object()), json_of(&object));
        assert_eq!(json_of(&row), json_of(&object));
        for (key, value) in &object {
            assert_eq!(row.get(key), Some(value));
            assert!(row.contains_key(key));
        }
        assert_eq!(row.get("missing"), None);
        assert!(!row.contains_key("missing"));
        assert_eq!(row.iter().count(), object.len());
    }

    #[test]
    fn edits_match_the_map() {
        let mut object = sample();
        let mut row = Row::from(object.clone());
        for (key, value) in [
            ("shop", json!("epic")),
            ("added", json!([1])),
            ("title", Value::Null),
            ("images", json!({})),
        ] {
            row.set(key, value.clone());
            object.insert(key.to_string(), value);
            assert_eq!(json_of(&row), json_of(&object));
        }
        let mut edit = row.edit();
        for key in ["shop", "added", "missing"] {
            edit.set_opt(key, None);
            object.remove(key);
        }
        edit.set_opt("later", Some(Arc::new(json!(true).into())));
        object.insert("later".into(), json!(true));
        assert_eq!(json_of(&edit.finish()), json_of(&object));
    }

    #[test]
    fn rows_are_equal_when_their_objects_are() {
        let mut sharing = Sharing::default();
        let first = Row::from_object(sample(), &mut sharing);
        let same = Row::from(sample());
        assert_eq!(first, same);
        let mut reversed = Obj::new();
        for (key, value) in sample().into_iter().collect::<Vec<_>>().into_iter().rev() {
            reversed.insert(key, value);
        }
        assert_eq!(first, Row::from(reversed));
        for (key, value) in [
            ("isDeleted", json!(true)),
            ("wholeFloat", json!(1)),
            (
                "images",
                json!({"https://a/1.png": {"avif": ["x", 65]}, "0": {}}),
            ),
            ("extra", Value::Null),
        ] {
            let mut changed = sample();
            changed.insert(key.to_string(), value);
            assert_ne!(first, Row::from(changed), "{key}");
        }
        let mut fewer = sample();
        fewer.remove("shop");
        fewer.insert("other".into(), json!("steam"));
        assert_ne!(first, Row::from(fewer));
    }

    #[test]
    fn a_change_leaves_the_other_copies() {
        let first = Row::from(sample());
        let mut second = first.clone();
        assert!(second.is_same(&first));
        assert_eq!(first.address(), second.address());
        second.set("shop", json!("epic"));
        assert_eq!(first.get("shop"), Some(&json!("steam")));
        assert_eq!(second.get("shop"), Some(&json!("epic")));
        assert!(!second.is_same(&first));
    }

    #[test]
    fn small_values_are_shared_and_kept_apart_by_type() {
        let mut sharing = Sharing::default();
        let text = sharing.shared(json!("steam"));
        assert!(Arc::ptr_eq(&text, &sharing.shared(json!("steam"))));
        let kinds = [
            json!(1),
            json!(1.0),
            json!("1"),
            json!([1]),
            json!(-0.0),
            json!(0),
        ];
        for value in &kinds {
            assert_eq!(sharing.shared(value.clone()).to_string(), value.to_string());
        }
    }
}
