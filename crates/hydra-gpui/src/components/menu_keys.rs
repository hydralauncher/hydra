//! The menus' keyboard, shared by `components::dropdown` and the pages' own
//! menus (the library toolbar's Filters and sort menus).
//!
//! - The highlight is the focused item: the keyboard's or the pointer's
//!   (an item takes the highlight when the pointer moves over it and gives
//!   it up when the pointer leaves).
//! - With no item highlighted, ArrowDown / PageUp / Home go to the first
//!   item and ArrowUp / PageDown / End to the last.
//! - On an item, Up / Down move one (looping only when the menu loops:
//!   `components::dropdown` does, the library menus don't), Home / PageUp
//!   and End / PageDown jump to the ends.
//! - Enter / Space select the item; a Space while a typeahead search is
//!   running is part of the search.
//! - A printable key without Ctrl / Alt / Meta is typeahead (`next_match`
//!   over the items' text, cleared a second after the last key).
//! - Tab does nothing.

use std::time::Instant;

/// What a key did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuKey {
    /// The highlight moved (scroll it into view, redraw).
    Moved,
    /// Select this item (Enter / Space on the highlight).
    Pick(usize),
    /// Swallowed without a change (Tab, an unmatched search).
    Handled,
    /// Not a menu key: let it through.
    Unhandled,
}

#[derive(Default)]
pub struct MenuKeys {
    /// The highlighted (focused) item.
    pub highlight: Option<usize>,
    search: String,
    last: Option<Instant>,
}

impl MenuKeys {
    /// A menu opening: the first enabled item is highlighted when the
    /// keyboard opened it.
    pub fn open(&mut self, keyboard: bool, enabled: impl IntoIterator<Item = bool>) {
        self.search.clear();
        self.last = None;
        self.highlight = if keyboard {
            enabled.into_iter().position(|e| e)
        } else {
            None
        };
    }

    /// The pointer entered (`true`) or left item `index`.
    pub fn hover(&mut self, index: usize, hovered: bool) -> bool {
        if hovered {
            let changed = self.highlight != Some(index);
            self.highlight = Some(index);
            changed
        } else if self.highlight == Some(index) {
            self.highlight = None;
            true
        } else {
            false
        }
    }

    fn searching(&self, now: Instant) -> bool {
        !self.search.is_empty()
            && self
                .last
                .is_some_and(|l| now.duration_since(l).as_millis() <= 1000)
    }

    /// One key press (`key` as GPUI names it, `text` its character) with
    /// no Ctrl / Alt / Meta. `items` are the items' text and whether each is
    /// enabled, in order.
    pub fn key(
        &mut self,
        key: &str,
        text: Option<&str>,
        items: &[(&str, bool)],
        looping: bool,
    ) -> MenuKey {
        let now = Instant::now();
        let enabled: Vec<usize> = (0..items.len()).filter(|&i| items[i].1).collect();
        let at = self
            .highlight
            .and_then(|h| enabled.iter().position(|&i| i == h));
        let n = enabled.len();
        let next = match key {
            "down" => match at {
                Some(p) if p + 1 < n => enabled.get(p + 1).copied(),
                Some(p) if looping => enabled.get((p + 1) % n.max(1)).copied(),
                Some(p) => enabled.get(p).copied(),
                None => enabled.first().copied(),
            },
            "up" => match at {
                Some(p) if p > 0 => enabled.get(p - 1).copied(),
                Some(_) if looping => enabled.last().copied(),
                Some(p) => enabled.get(p).copied(),
                None => enabled.last().copied(),
            },
            "home" | "pageup" => enabled.first().copied(),
            "end" | "pagedown" => enabled.last().copied(),
            "enter" => {
                return match self
                    .highlight
                    .filter(|&h| items.get(h).is_some_and(|i| i.1))
                {
                    Some(h) => MenuKey::Pick(h),
                    None => MenuKey::Handled,
                };
            }
            "space" if !self.searching(now) => {
                return match self
                    .highlight
                    .filter(|&h| items.get(h).is_some_and(|i| i.1))
                {
                    Some(h) => MenuKey::Pick(h),
                    None => MenuKey::Handled,
                };
            }
            "tab" => return MenuKey::Handled,
            _ => {
                let ch = match (key, text) {
                    ("space", _) => " ",
                    (_, Some(t)) if t.chars().count() == 1 && !t.chars().all(char::is_control) => t,
                    _ => return MenuKey::Unhandled,
                };
                if !self.searching(now) {
                    self.search.clear();
                }
                self.last = Some(now);
                self.search.push_str(&ch.to_lowercase());
                match self.next_match(items, &enabled) {
                    Some(i) => Some(i),
                    None => return MenuKey::Handled,
                }
            }
        };
        match next {
            Some(i) if Some(i) != self.highlight => {
                self.highlight = Some(i);
                MenuKey::Moved
            }
            _ => MenuKey::Handled,
        }
    }

    /// From the current item on, the first whose text starts with the
    /// search; a search of one repeated letter cycles through the items it
    /// starts, and a one-letter search skips the current item.
    fn next_match(&self, items: &[(&str, bool)], enabled: &[usize]) -> Option<usize> {
        let chars: Vec<char> = self.search.chars().collect();
        let repeated = chars.len() > 1 && chars.iter().all(|c| *c == chars[0]);
        let needle = if repeated {
            chars[0].to_string()
        } else {
            self.search.clone()
        };
        let current = self.highlight.filter(|h| enabled.contains(h));
        let current_text = current.map(|h| items[h].0.to_lowercase());
        let start = current
            .and_then(|h| enabled.iter().position(|&i| i == h))
            .unwrap_or(0);
        let mut order: Vec<usize> = (0..enabled.len())
            .map(|k| enabled[(start + k) % enabled.len()])
            .collect();
        if needle.chars().count() == 1 {
            // the texts are compared: items with the same text as the
            // current one are skipped too
            order.retain(|&i| Some(items[i].0.to_lowercase()) != current_text);
        }
        order
            .into_iter()
            .find(|&i| items[i].0.to_lowercase().starts_with(&needle))
            .filter(|&i| Some(items[i].0.to_lowercase()) != current_text)
    }
}
