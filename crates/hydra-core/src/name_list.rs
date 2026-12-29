use std::fmt;
use std::ops::Index;

use serde::de::{Deserializer, SeqAccess, Visitor};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Default)]
pub struct NameList {
    text: String,
    ends: Vec<u32>,
}

impl NameList {
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        (0..self.len()).map(|index| &self[index])
    }

    pub fn to_vec(&self) -> Vec<String> {
        self.iter().map(str::to_string).collect()
    }

    pub fn push(&mut self, name: &str) {
        self.text.push_str(name);
        self.ends.push(self.text.len() as u32);
    }

    pub fn shrunk(mut self) -> Self {
        self.text.shrink_to_fit();
        self.ends.shrink_to_fit();
        self
    }
}

impl Index<usize> for NameList {
    type Output = str;

    fn index(&self, index: usize) -> &str {
        let start = index
            .checked_sub(1)
            .map_or(0, |previous| self.ends[previous]);
        &self.text[start as usize..self.ends[index] as usize]
    }
}

impl<'a> FromIterator<&'a str> for NameList {
    fn from_iter<I: IntoIterator<Item = &'a str>>(names: I) -> Self {
        let mut list = Self::default();
        for name in names {
            list.push(name);
        }
        list.shrunk()
    }
}

impl Serialize for NameList {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_seq(self.iter())
    }
}

impl<'de> Deserialize<'de> for NameList {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct NamesVisitor;

        impl<'de> Visitor<'de> for NamesVisitor {
            type Value = NameList;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a list of names")
            }

            fn visit_seq<A: SeqAccess<'de>>(self, mut names: A) -> Result<NameList, A::Error> {
                let mut list = NameList::default();
                while let Some(name) = names.next_element::<Value>()? {
                    if let Value::String(name) = name {
                        list.push(&name);
                    }
                }
                Ok(list.shrunk())
            }
        }

        deserializer.deserialize_seq(NamesVisitor)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedNames {
    #[serde(default)]
    pub names: NameList,
    #[serde(default)]
    pub updated_at: Value,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_keep_their_order_and_text() {
        let names = ["Zoë & Co", "", "id", "上海", "id"];
        let list: NameList = names.into_iter().collect();
        assert_eq!(list.len(), names.len());
        assert_eq!(list.to_vec(), names);
        assert_eq!(&list[3], "上海");
        let json = serde_json::to_string(&list).unwrap();
        assert_eq!(json, serde_json::to_string(&names).unwrap());
        let read: NameList = serde_json::from_str(r#"["a\n", 1, null, "b"]"#).unwrap();
        assert_eq!(read.to_vec(), ["a\n", "b"]);
        assert_eq!(NameList::default().iter().count(), 0);

        let stored = serde_json::json!({ "names": names, "updatedAt": 5 });
        let cached: CachedNames = serde_json::from_value(stored.clone()).unwrap();
        assert_eq!(cached.updated_at.as_i64(), Some(5));
        assert_eq!(serde_json::to_value(&cached).unwrap(), stored);
    }
}
