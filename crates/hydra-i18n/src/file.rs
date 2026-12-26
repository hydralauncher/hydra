use std::borrow::Cow;
use std::collections::HashMap;
use std::fmt;

use serde::de::{Deserialize, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};

pub(crate) type Text = Cow<'static, str>;
pub(crate) type Strings = HashMap<Text, Text>;

pub(crate) enum Node {
    Text(Text),
    Fields(Vec<(Text, Node)>),
    Other,
}

impl Node {
    pub(crate) fn parse(json: &'static str) -> Self {
        serde_json::from_str(json).unwrap_or(Self::Other)
    }

    pub(crate) fn fields(self) -> Vec<(Text, Node)> {
        match self {
            Self::Fields(fields) => fields,
            _ => Vec::new(),
        }
    }

    pub(crate) fn texts(self) -> impl Iterator<Item = (Text, Text)> {
        self.fields()
            .into_iter()
            .filter_map(|(key, node)| match node {
                Self::Text(text) => Some((key, text)),
                _ => None,
            })
    }
}

struct Key(Text);

impl Deserialize<'static> for Key {
    fn deserialize<D: Deserializer<'static>>(deserializer: D) -> Result<Self, D::Error> {
        match Node::deserialize(deserializer)? {
            Node::Text(text) => Ok(Self(text)),
            _ => Err(serde::de::Error::custom("expected a string")),
        }
    }
}

impl Deserialize<'static> for Node {
    fn deserialize<D: Deserializer<'static>>(deserializer: D) -> Result<Self, D::Error> {
        struct NodeVisitor;

        impl Visitor<'static> for NodeVisitor {
            type Value = Node;

            fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
                formatter.write_str("a JSON value")
            }

            fn visit_borrowed_str<E>(self, text: &'static str) -> Result<Node, E> {
                Ok(Node::Text(Cow::Borrowed(text)))
            }

            fn visit_str<E>(self, text: &str) -> Result<Node, E> {
                Ok(Node::Text(Cow::Owned(text.to_string())))
            }

            fn visit_map<A: MapAccess<'static>>(self, mut map: A) -> Result<Node, A::Error> {
                let mut fields = Vec::new();
                while let Some((Key(key), node)) = map.next_entry()? {
                    fields.push((key, node));
                }
                Ok(Node::Fields(fields))
            }

            fn visit_seq<A: SeqAccess<'static>>(self, mut items: A) -> Result<Node, A::Error> {
                while items.next_element::<IgnoredAny>()?.is_some() {}
                Ok(Node::Other)
            }

            fn visit_bool<E>(self, _: bool) -> Result<Node, E> {
                Ok(Node::Other)
            }

            fn visit_i64<E>(self, _: i64) -> Result<Node, E> {
                Ok(Node::Other)
            }

            fn visit_u64<E>(self, _: u64) -> Result<Node, E> {
                Ok(Node::Other)
            }

            fn visit_f64<E>(self, _: f64) -> Result<Node, E> {
                Ok(Node::Other)
            }

            fn visit_unit<E>(self) -> Result<Node, E> {
                Ok(Node::Other)
            }
        }

        deserializer.deserialize_any(NodeVisitor)
    }
}
