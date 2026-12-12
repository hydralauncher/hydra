//! Themes as the Electron app keeps them: the `themes` sublevel, one JSON
//! `Theme` per id, at most one `isActive`.
//! A store theme's `code` is its CSS URL on hydrathemes.shop; a custom
//! theme's `code` is the CSS itself.

use std::path::{Path, PathBuf};

use hydra_db::{Batch, Db, keys};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The theme store.
pub const STORE_URL: &str = "https://hydrathemes.shop";

/// A theme record. Fields this build doesn't know are kept as they are.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Theme {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author_name: Option<String>,
    #[serde(default)]
    pub is_active: bool,
    #[serde(default)]
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub has_custom_sound: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub original_sound_path: Option<String>,
    #[serde(default)]
    pub created_at: Value,
    #[serde(default)]
    pub updated_at: Value,
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl Theme {
    /// Installed from the store (its code is the store's CSS URL).
    pub fn is_store(&self) -> bool {
        self.code.starts_with(STORE_URL)
    }

    /// `updatedAt` for sorting (ISO strings sort by time).
    pub fn updated_key(&self) -> String {
        match &self.updated_at {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    }
}

/// The time now, as a JSON date (ISO 8601 in UTC, with milliseconds).
pub fn now() -> Value {
    Value::String(chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true))
}

/// The store's CSS for a theme name.
pub fn store_css_url(name: &str) -> String {
    format!("{STORE_URL}/themes/{}/theme.css", name.to_lowercase())
}

/// Every theme, most recently updated first.
pub fn list(db: &Db) -> Vec<Theme> {
    let mut themes: Vec<Theme> = db.values(keys::THEMES).unwrap_or_default();
    themes.sort_by_key(|t| std::cmp::Reverse(t.updated_key()));
    themes
}

pub fn get(db: &Db, id: &str) -> Option<Theme> {
    db.get_in(keys::THEMES, id)
}

pub fn active(db: &Db) -> Option<Theme> {
    list(db).into_iter().find(|t| t.is_active)
}

pub fn put(db: &Db, theme: &Theme) -> hydra_db::Result<()> {
    db.put_in(keys::THEMES, &theme.id, theme)
}

pub fn delete(db: &Db, id: &str) -> hydra_db::Result<()> {
    db.delete_in(keys::THEMES, id)
}

/// Deletes every theme.
pub fn delete_all(db: &Db) -> hydra_db::Result<()> {
    let mut batch = Batch::default();
    for (id, _) in db.entries::<Value>(keys::THEMES)? {
        batch.delete_in(keys::THEMES, &id);
    }
    db.write(batch)
}

/// Makes `id` the only active theme.
pub fn activate(db: &Db, id: &str) -> hydra_db::Result<()> {
    let mut batch = Batch::default();
    for mut theme in list(db) {
        let should = theme.id == id;
        if theme.is_active != should {
            theme.is_active = should;
            theme.updated_at = now();
            batch.put_in(keys::THEMES, &theme.id.clone(), &theme)?;
        }
    }
    db.write(batch)
}

/// Deactivates `id`.
pub fn deactivate(db: &Db, id: &str) -> hydra_db::Result<()> {
    if let Some(mut theme) = get(db, id) {
        theme.is_active = false;
        theme.updated_at = now();
        put(db, &theme)?;
    }
    Ok(())
}

/// A new theme from the store (not yet active).
pub fn new_store_theme(name: &str, author_id: &str, author_name: &str) -> Theme {
    Theme {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_string(),
        author: Some(author_id.to_string()),
        author_name: Some(author_name.to_string()),
        is_active: false,
        code: store_css_url(name),
        has_custom_sound: None,
        original_sound_path: None,
        created_at: now(),
        updated_at: now(),
        extra: Map::new(),
    }
}

/// A new custom theme, with the starter CSS.
pub fn new_custom_theme(name: &str, author: Option<&str>, author_name: Option<&str>) -> Theme {
    Theme {
        id: uuid::Uuid::new_v4().to_string(),
        name: name.to_string(),
        author: author.map(str::to_string),
        author_name: author_name.map(str::to_string),
        is_active: false,
        code: DEFAULT_THEME_CODE.to_string(),
        has_custom_sound: None,
        original_sound_path: None,
        created_at: now(),
        updated_at: now(),
        extra: Map::new(),
    }
}

/// The starter CSS of a new custom theme.
pub const DEFAULT_THEME_CODE: &str = r#"/*
  Here you can edit CSS for your theme and apply it on Hydra.
  There are a few classes already in place, you can use them to style the launcher.

  If you want to learn more about how to run Hydra in dev mode (which will allow you to inspect the DOM and view the classes)
  or how to publish your theme in the theme store, you can check the docs:
  https://docs.hydralauncher.gg/themes.html

  Happy hacking!
*/

/* Header */
.header {}

/* Sidebar */
.sidebar {}

/* Main content */
.container__content {}

/* Toast */
.toast {}

/* Button */
.button {}
"#;

/// A theme name as a folder name, the way the Electron app names its theme
/// folders: lowercase letters, digits, `-` and `_`, whitespace as one `-`.
fn sanitize_folder_name(name: &str) -> String {
    let lower = name.to_lowercase();
    let kept: String = lower
        .chars()
        .filter(|c| {
            c.is_ascii_lowercase()
                || c.is_ascii_digit()
                || *c == '-'
                || *c == '_'
                || c.is_whitespace()
        })
        .collect();
    let mut out = String::new();
    let mut last_dash = false;
    for c in kept.chars() {
        let c = if c.is_whitespace() { '-' } else { c };
        if c == '-' {
            if !last_dash {
                out.push('-');
            }
            last_dash = true;
        } else {
            out.push(c);
            last_dash = false;
        }
    }
    out.trim_matches('-').to_string()
}

/// A theme's folder under `themes_root`: its folder name, else its id.
pub fn theme_dir(themes_root: &Path, theme: &Theme) -> PathBuf {
    let sanitized = sanitize_folder_name(&theme.name);
    if sanitized.is_empty() {
        themes_root.join(&theme.id)
    } else {
        themes_root.join(sanitized)
    }
}

pub const SOUND_FORMATS: [&str; 4] = ["wav", "mp3", "ogg", "m4a"];

/// The theme's achievement sound: `achievement.<ext>` in its folder, then
/// the legacy id folder, under each of `roots` (Hydra's data folder first,
/// then the Electron app's, where sounds imported before the switch are).
pub fn sound_path(roots: &[PathBuf], theme: &Theme) -> Option<PathBuf> {
    for root in roots {
        for dir in [theme_dir(root, theme), root.join(&theme.id)] {
            for format in SOUND_FORMATS {
                let path = dir.join(format!("achievement.{format}"));
                if path.is_file() {
                    return Some(path);
                }
            }
        }
    }
    None
}
