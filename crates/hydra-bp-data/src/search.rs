//! A list filtered by a lower-cased substring of some of its fields. The
//! term applies 100 ms after the last keystroke; that timer is the UI's
//! ([`SEARCH_DEBOUNCE_MS`]).

/// The debounce of the search term.
pub const SEARCH_DEBOUNCE_MS: u64 = 100;

/// Each item's searched fields, lower case, joined by a space (a field that
/// is not a string counts as "").
pub struct SearchIndex<T> {
    entries: Vec<(T, String)>,
}

impl<T: Clone> SearchIndex<T> {
    /// `fields` gives the item's searched fields in order (`None` for one
    /// that is not a string).
    pub fn new<'a, F>(items: &'a [T], fields: F) -> Self
    where
        F: Fn(&'a T) -> Vec<Option<&'a str>>,
    {
        let entries = items
            .iter()
            .map(|item| {
                let text = fields(item)
                    .into_iter()
                    .map(|field| field.map(str::to_lowercase).unwrap_or_default())
                    .collect::<Vec<_>>()
                    .join(" ");
                (item.clone(), text)
            })
            .collect();
        Self { entries }
    }

    /// Every item for an empty term, else those whose text contains the
    /// lower-cased term.
    pub fn filter(&self, search: &str) -> Vec<T> {
        if search.is_empty() {
            return self.entries.iter().map(|(item, _)| item.clone()).collect();
        }
        let needle = search.to_lowercase();
        self.entries
            .iter()
            .filter(|(_, text)| text.contains(&needle))
            .map(|(item, _)| item.clone())
            .collect()
    }
}
