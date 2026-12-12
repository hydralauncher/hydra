//! The Big Picture navigation history: the stack of visited pages behind
//! the back action.

/// One visited page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NavigationHistoryEntry {
    /// The router's key for the location.
    pub key: String,
    pub pathname: String,
    pub title: String,
}

/// How the router reached the current location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavigationType {
    Push,
    Pop,
    Replace,
}

/// The `/big-picture` route prefix, for pathnames that carry it (see
/// [`NavigationHistoryStore::apply_location`]).
pub const DESKTOP_BASE_PATH: &str = "/big-picture";

/// The history stack. Mutating methods return whether the stack
/// changed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NavigationHistoryStore {
    stack: Vec<NavigationHistoryEntry>,
}

impl NavigationHistoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// The entries, oldest first.
    pub fn stack(&self) -> &[NavigationHistoryEntry] {
        &self.stack
    }

    /// The last entry of the stack.
    pub fn top(&self) -> Option<&NavigationHistoryEntry> {
        self.stack.last()
    }

    /// The back action navigates back only when the stack holds more than
    /// one entry.
    pub fn can_go_back(&self) -> bool {
        self.stack.len() > 1
    }

    /// Appends the entry unless the top entry has the same key.
    pub fn push(&mut self, entry: NavigationHistoryEntry) -> bool {
        if self.stack.last().is_some_and(|last| last.key == entry.key) {
            return false;
        }

        self.stack.push(entry);
        true
    }

    /// Removes the top entry.
    pub fn pop(&mut self) -> bool {
        self.stack.pop().is_some()
    }

    /// Replaces the top entry, or pushes onto an empty stack.
    pub fn replace_top(&mut self, entry: NavigationHistoryEntry) -> bool {
        self.stack.pop();
        self.stack.push(entry);
        true
    }

    /// Sets the title of the top entry.
    pub fn set_top_title(&mut self, title: &str) -> bool {
        let Some(top) = self.stack.last_mut() else {
            return false;
        };

        if top.title == title {
            return false;
        }

        top.title = title.to_string();
        true
    }

    /// Run on every location change: records the location according to the
    /// navigation type. `base_path` is removed from the pathname before the
    /// title is derived from it ([`DESKTOP_BASE_PATH`] for pathnames that
    /// carry that prefix, `""` otherwise). Returns whether the stack
    /// changed.
    pub fn apply_location(
        &mut self,
        key: &str,
        pathname: &str,
        navigation_type: NavigationType,
        base_path: &str,
    ) -> bool {
        let entry = NavigationHistoryEntry {
            key: key.to_string(),
            pathname: pathname.to_string(),
            title: get_default_page_title(pathname, base_path),
        };

        if self.stack.last().is_some_and(|top| top.key == entry.key) {
            return false;
        }

        if self.stack.is_empty() {
            return self.push(entry);
        }

        match navigation_type {
            NavigationType::Pop => {
                if let Some(index) = self.stack.iter().position(|e| e.key == entry.key) {
                    let pop_count = self.stack.len() - 1 - index;
                    let mut changed = false;

                    for _ in 0..pop_count {
                        changed |= self.pop();
                    }

                    changed
                } else {
                    self.replace_top(entry)
                }
            }
            NavigationType::Replace => self.replace_top(entry),
            NavigationType::Push => self.push(entry),
        }
    }
}

fn capitalize(word: &str) -> String {
    let mut chars = word.chars();

    match chars.next() {
        Some(first) => {
            let mut capitalized: String = first.to_uppercase().collect();
            capitalized.push_str(&chars.as_str().to_lowercase());
            capitalized
        }
        None => String::new(),
    }
}

/// The default title of a page, from its pathname. The titles are
/// untranslated English strings.
pub fn get_default_page_title(pathname: &str, base_path: &str) -> String {
    let relative = if base_path.is_empty() {
        pathname.to_string()
    } else {
        // Only the first occurrence.
        pathname.replacen(base_path, "", 1)
    };
    let segments: Vec<&str> = relative
        .split('/')
        .filter(|segment| !segment.is_empty())
        .collect();

    if segments.is_empty() {
        return "Home".to_string();
    }

    if segments[0] == "game" {
        if segments.get(3) == Some(&"achievements") {
            return "Achievements".to_string();
        }

        return "Game Details".to_string();
    }

    capitalize(segments[0])
}
