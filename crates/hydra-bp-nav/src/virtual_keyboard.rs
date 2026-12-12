//! The virtual keyboard's model: the two key layouts on the 11-column grid,
//! the key ids, the shortcut labels and the wrap-around navigation
//! overrides.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use crate::{FocusDirection, FocusOverrideTarget, FocusOverrides};

pub const VIRTUAL_KEYBOARD_LAYER_ID: &str = "big-picture-virtual-keyboard-layer";
pub const VIRTUAL_KEYBOARD_REGION_ID: &str = "big-picture-virtual-keyboard";
pub const VIRTUAL_KEYBOARD_MAX_WIDTH: f64 = 1200.0;
pub const VIRTUAL_KEYBOARD_HORIZONTAL_GUTTER: f64 = 64.0;
pub const VIRTUAL_KEYBOARD_FALLBACK_DOCK_HEIGHT: f64 = 480.0;
pub const VIRTUAL_KEYBOARD_SETTLE_DELAY_MS: u64 = 250;
pub const VIRTUAL_KEYBOARD_FIRST_KEY_ID: &str = "big-picture-virtual-keyboard-key-1";
pub const VIRTUAL_KEYBOARD_BACKSPACE_KEY_ID: &str = "big-picture-virtual-keyboard-key-backspace";
pub const VIRTUAL_KEYBOARD_ENTER_KEY_ID: &str = "big-picture-virtual-keyboard-key-enter";
pub const VIRTUAL_KEYBOARD_TOGGLE_LAYER_KEY_ID: &str =
    "big-picture-virtual-keyboard-key-toggle-layer";
pub const VIRTUAL_KEYBOARD_COLUMNS: u32 = 11;
pub const VIRTUAL_KEYBOARD_AVOIDANCE_MARGIN: f64 = 24.0;

/// What a key does.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyKind {
    Character(String),
    Shift,
    ToggleLayer,
    Backspace,
    Space,
    Clear,
    Enter,
    CursorLeft,
    CursorRight,
}

/// The two key layouts: letters and symbols.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Layer {
    Alphabetic,
    Symbols,
}

/// A key and its place on the grid.
#[derive(Clone, Debug, PartialEq)]
pub struct LayoutKey {
    pub kind: KeyKind,
    pub label: String,
    pub row: u32,
    pub column: u32,
    pub column_span: u32,
    pub row_span: u32,
}

/// A key's centre on the grid, in columns and rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyPosition {
    pub center_column: f64,
    pub center_row: f64,
}

fn key(kind: KeyKind, label: &str, row: u32, column: u32) -> LayoutKey {
    LayoutKey {
        kind,
        label: label.to_string(),
        row,
        column,
        column_span: 1,
        row_span: 1,
    }
}

fn characters(values: &[&str], row: u32, first_column: u32) -> Vec<LayoutKey> {
    values
        .iter()
        .enumerate()
        .map(|(index, value)| {
            key(
                KeyKind::Character(value.to_string()),
                value,
                row,
                first_column + index as u32,
            )
        })
        .collect()
}

fn split(s: &str) -> Vec<&str> {
    s.char_indices()
        .map(|(i, c)| &s[i..i + c.len_utf8()])
        .collect()
}

/// The keys of a layout.
pub fn layout(layer: Layer) -> Vec<LayoutKey> {
    let mut keys = characters(&split("1234567890"), 1, 1);
    keys.push(key(KeyKind::Backspace, "⌫", 1, 11));
    let (row2, row3, row4, row4_first, toggle_label) = match layer {
        Layer::Alphabetic => (
            split("qwertyuiop"),
            split("asdfghjkl/"),
            split("zxcvbnm,."),
            2,
            "123#",
        ),
        Layer::Symbols => (
            split("@#$%&*()-+"),
            vec!["!", "?", ":", ";", "'", "\"", "/", "\\", "_", "="],
            vec!["[", "]", "{", "}", "<", ">", ",", ".", "|", "~"],
            1,
            "ABC",
        ),
    };
    keys.extend(characters(&row2, 2, 1));
    keys.push(key(KeyKind::Clear, "Clear", 2, 11));
    keys.extend(characters(&row3, 3, 1));
    let mut enter = key(KeyKind::Enter, "Enter", 3, 11);
    enter.row_span = 2;
    keys.push(enter);
    if layer == Layer::Alphabetic {
        keys.push(key(KeyKind::Shift, "Shift", 4, 1));
    }
    keys.extend(characters(&row4, 4, row4_first));
    let mut toggle = key(KeyKind::ToggleLayer, toggle_label, 5, 1);
    toggle.column_span = 2;
    keys.push(toggle);
    let mut space = key(KeyKind::Space, "Space", 5, 3);
    space.column_span = 7;
    keys.push(space);
    keys.push(key(KeyKind::CursorLeft, "←", 5, 10));
    keys.push(key(KeyKind::CursorRight, "→", 5, 11));
    keys
}

/// The focus id of a key.
pub fn key_id(kind: &KeyKind) -> String {
    let suffix = match kind {
        KeyKind::Character(value) => value.as_str(),
        KeyKind::ToggleLayer => return VIRTUAL_KEYBOARD_TOGGLE_LAYER_KEY_ID.to_string(),
        KeyKind::Shift => "shift",
        KeyKind::Backspace => "backspace",
        KeyKind::Space => "space",
        KeyKind::Clear => "clear",
        KeyKind::Enter => "enter",
        KeyKind::CursorLeft => "cursor-left",
        KeyKind::CursorRight => "cursor-right",
    };
    format!("big-picture-virtual-keyboard-key-{suffix}")
}

/// The centre of a key on the grid.
pub fn key_position(key: &LayoutKey) -> KeyPosition {
    KeyPosition {
        center_column: key.column as f64 + (key.column_span as f64 - 1.0) / 2.0,
        center_row: key.row as f64 + (key.row_span as f64 - 1.0) / 2.0,
    }
}

/// The label of the gamepad button that triggers the key, if any.
pub fn shortcut_label(kind: &KeyKind, layer: Layer) -> Option<&'static str> {
    match kind {
        KeyKind::Backspace => Some("X"),
        KeyKind::Space => Some("Y"),
        KeyKind::Shift if layer == Layer::Alphabetic => Some("L3"),
        KeyKind::ToggleLayer => Some("R3"),
        KeyKind::Enter => Some("RT"),
        KeyKind::CursorLeft => Some("LB"),
        KeyKind::CursorRight => Some("RB"),
        _ => None,
    }
}

/// The key whose focus id is `focus_id`.
pub fn find_by_id<'a>(layout: &'a [LayoutKey], focus_id: Option<&str>) -> Option<&'a LayoutKey> {
    let focus_id = focus_id?;
    layout.iter().find(|key| key_id(&key.kind) == focus_id)
}

/// The key whose centre is closest to `position`; the first key wins a
/// tie.
pub fn closest_by_position(layout: &[LayoutKey], position: KeyPosition) -> Option<&LayoutKey> {
    let distance = |key: &LayoutKey| {
        let p = key_position(key);
        (p.center_column - position.center_column).powi(2)
            + (p.center_row - position.center_row).powi(2)
    };
    layout
        .iter()
        .fold(None, |closest: Option<&LayoutKey>, key| match closest {
            None => Some(key),
            Some(closest) if distance(key) < distance(closest) => Some(key),
            Some(closest) => Some(closest),
        })
}

/// The wrap-around navigation overrides: each row's first key wraps left
/// to its last and back, each column's top wraps up to its bottom and back;
/// a key spanning several rows or columns keeps the candidate whose row or
/// column is closest to its center.
pub fn navigation_overrides(layout: &[LayoutKey]) -> HashMap<String, FocusOverrides> {
    struct Entry<'a> {
        key: &'a LayoutKey,
        id: String,
        position: KeyPosition,
        rows: Vec<u32>,
        columns: Vec<u32>,
    }
    let entries: Vec<Entry> = layout
        .iter()
        .map(|key| Entry {
            key,
            id: key_id(&key.kind),
            position: key_position(key),
            rows: (key.row..key.row + key.row_span).collect(),
            columns: (key.column..key.column + key.column_span).collect(),
        })
        .collect();
    // insertion-ordered candidates: id -> direction -> (score, target)
    let mut order: Vec<String> = Vec::new();
    let mut candidates: HashMap<String, BTreeMap<u8, (f64, FocusDirection, String)>> =
        HashMap::new();
    let mut set = |source: &str, direction: FocusDirection, target: &str, score: f64| {
        if source == target {
            return;
        }
        let slot = direction as u8;
        let entry = candidates.entry(source.to_string()).or_insert_with(|| {
            order.push(source.to_string());
            BTreeMap::new()
        });
        if let Some((current, _, _)) = entry.get(&slot)
            && *current <= score
        {
            return;
        }
        entry.insert(slot, (score, direction, target.to_string()));
    };
    let rows: BTreeSet<u32> = entries.iter().flat_map(|e| e.rows.clone()).collect();
    let columns: BTreeSet<u32> = entries.iter().flat_map(|e| e.columns.clone()).collect();
    for row in rows {
        let mut row_entries: Vec<&Entry> =
            entries.iter().filter(|e| e.rows.contains(&row)).collect();
        row_entries.sort_by(|a, b| {
            a.key.column.cmp(&b.key.column).then(
                a.position
                    .center_column
                    .total_cmp(&b.position.center_column),
            )
        });
        if let (Some(first), Some(last)) = (row_entries.first(), row_entries.last()) {
            set(
                &first.id,
                FocusDirection::Left,
                &last.id,
                (row as f64 - first.position.center_row).abs(),
            );
            set(
                &last.id,
                FocusDirection::Right,
                &first.id,
                (row as f64 - last.position.center_row).abs(),
            );
        }
    }
    for column in columns {
        let mut column_entries: Vec<&Entry> = entries
            .iter()
            .filter(|e| e.columns.contains(&column))
            .collect();
        column_entries.sort_by(|a, b| {
            a.key
                .row
                .cmp(&b.key.row)
                .then(a.position.center_row.total_cmp(&b.position.center_row))
        });
        if let (Some(first), Some(last)) = (column_entries.first(), column_entries.last()) {
            set(
                &first.id,
                FocusDirection::Up,
                &last.id,
                (column as f64 - first.position.center_column).abs(),
            );
            set(
                &last.id,
                FocusDirection::Down,
                &first.id,
                (column as f64 - last.position.center_column).abs(),
            );
        }
    }
    candidates
        .into_iter()
        .map(|(id, directions)| {
            let mut overrides = FocusOverrides::new();
            for (_, (_, direction, target)) in directions {
                overrides.set(direction, Some(FocusOverrideTarget::item(target)));
            }
            (id, overrides)
        })
        .collect()
}
