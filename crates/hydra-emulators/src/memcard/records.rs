//! The saves a card scan stored (the `ps1MemoryCardSaves` /
//! `ps2MemoryCardSaves` sublevels, keyed `<cardFilePath>::<folderName>`).

use hydra_db::{Db, keys};
use serde::{Deserialize, Serialize};

use super::Console;

/// A stored save. For PS1, `folder_name` holds the save identifier and
/// `file_count` the block count.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveRecord {
    pub card_file_path: String,
    pub card_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    pub folder_name: String,
    #[serde(default)]
    pub sku: Option<String>,
    #[serde(default)]
    pub object_id: Option<String>,
    #[serde(default)]
    pub shop: Option<String>,
    #[serde(default)]
    pub title: Option<String>,
    #[serde(default)]
    pub icon_url: Option<String>,
    #[serde(default)]
    pub library_image_url: Option<String>,
    #[serde(default)]
    pub library_hero_image_url: Option<String>,
    #[serde(default)]
    pub logo_image_url: Option<String>,
    #[serde(default)]
    pub file_count: u32,
    #[serde(default)]
    pub size_bytes: f64,
    #[serde(default)]
    pub created_at: f64,
    #[serde(default)]
    pub modified_at: f64,
    #[serde(default)]
    pub detected_at: f64,
}

impl SaveRecord {
    pub fn key(&self) -> String {
        record_key(&self.card_file_path, &self.folder_name)
    }

    /// The title, else the folder name.
    pub fn display_title(&self) -> &str {
        self.title.as_deref().unwrap_or(&self.folder_name)
    }
}

/// A save's key in its sublevel.
pub fn record_key(card_file_path: &str, folder_name: &str) -> String {
    format!("{card_file_path}::{folder_name}")
}

pub fn sublevel(console: Console) -> &'static str {
    match console {
        Console::Ps1 => keys::PS1_MEMORY_CARD_SAVES,
        Console::Ps2 => keys::PS2_MEMORY_CARD_SAVES,
    }
}

/// The listing's sort order (case-insensitive first, like ICU's root
/// collation for the ASCII names cards carry).
fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase()
        .cmp(&b.to_lowercase())
        .then_with(|| b.cmp(a))
}

/// By card label, then by title.
pub fn list(db: &Db, console: Console) -> Vec<SaveRecord> {
    let mut records: Vec<SaveRecord> = db.values(sublevel(console)).unwrap_or_default();
    records.sort_by(|a, b| {
        locale_cmp(&a.card_label, &b.card_label)
            .then_with(|| locale_cmp(a.display_title(), b.display_title()))
    });
    records
}

pub fn get(
    db: &Db,
    console: Console,
    card_file_path: &str,
    folder_name: &str,
) -> Option<SaveRecord> {
    db.get_in(sublevel(console), &record_key(card_file_path, folder_name))
}

/// Hydra's list only; the card is untouched.
pub fn forget_save(db: &Db, console: Console, card_file_path: &str, folder_name: &str) {
    let _ = db.delete_in(sublevel(console), &record_key(card_file_path, folder_name));
}

/// Every save of one card.
pub fn forget_card(db: &Db, console: Console, card_file_path: &str) {
    let entries: Vec<(String, SaveRecord)> = db.entries(sublevel(console)).unwrap_or_default();
    for (key, record) in entries {
        if record.card_file_path == card_file_path {
            let _ = db.delete_in(sublevel(console), &key);
        }
    }
}
