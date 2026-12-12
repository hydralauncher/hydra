//! A string-keyed map that iterates in insertion order. `set` on an existing
//! key keeps its position; `remove` followed by `set` moves the key to the
//! end.

use std::collections::HashMap;

#[derive(Debug, Clone)]
pub(crate) struct OrderedMap<V> {
    entries: Vec<Option<(String, V)>>,
    index: HashMap<String, usize>,
}

impl<V> Default for OrderedMap<V> {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            index: HashMap::new(),
        }
    }
}

impl<V> OrderedMap<V> {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn len(&self) -> usize {
        self.index.len()
    }

    pub(crate) fn contains_key(&self, key: &str) -> bool {
        self.index.contains_key(key)
    }

    pub(crate) fn get(&self, key: &str) -> Option<&V> {
        let slot = *self.index.get(key)?;
        self.entries[slot].as_ref().map(|(_, value)| value)
    }

    /// Inserts at the end, or replaces the value in place when the key exists.
    pub(crate) fn set(&mut self, key: &str, value: V) {
        if let Some(&slot) = self.index.get(key) {
            self.entries[slot] = Some((key.to_string(), value));
            return;
        }

        self.index.insert(key.to_string(), self.entries.len());
        self.entries.push(Some((key.to_string(), value)));
    }

    /// Removes the key; setting it again puts it at the end.
    pub(crate) fn remove(&mut self, key: &str) -> Option<V> {
        let slot = self.index.remove(key)?;
        let removed = self.entries[slot].take().map(|(_, value)| value);

        if self.entries.len() > 32 && self.index.len() * 2 < self.entries.len() {
            self.compact();
        }

        removed
    }

    fn compact(&mut self) {
        self.entries.retain(Option::is_some);
        self.index.clear();

        for (slot, entry) in self.entries.iter().enumerate() {
            if let Some((key, _)) = entry {
                self.index.insert(key.clone(), slot);
            }
        }
    }

    pub(crate) fn iter(&self) -> impl Iterator<Item = (&str, &V)> {
        self.entries
            .iter()
            .filter_map(|entry| entry.as_ref().map(|(key, value)| (key.as_str(), value)))
    }

    pub(crate) fn keys(&self) -> impl Iterator<Item = &str> {
        self.iter().map(|(key, _)| key)
    }

    pub(crate) fn values(&self) -> impl Iterator<Item = &V> {
        self.iter().map(|(_, value)| value)
    }
}
