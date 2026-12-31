//! The hoster scripts for the settings: what the app has, the user's changes,
//! and the calls that load scripts, on the downloads' runtime.

use std::sync::Arc;

use gpui::App;
use hydra_core::hosters::PREFERENCE;
use hydra_core::repacks::{self, Downloader};
use hydra_downloads::hosters::scripts::Scripts;
pub use hydra_downloads::hosters::scripts::{AddError, Entry, Found, Manifest, new_hosts};
use serde_json::{Map, Value, json};

use super::{downloads, features, prefs};
use crate::ui_thread;

/// How many links of one hoster are checked for a download option.
const MOST_CHECKED: usize = 10;

fn scripts() -> Option<Arc<Scripts>> {
    downloads::manager().map(|manager| manager.hoster_scripts().clone())
}

/// The user's scripts and Hydra's, without those a feature flag turns off.
pub fn entries() -> Vec<Entry> {
    scripts()
        .map(|scripts| scripts.entries())
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| features::downloader_offered(entry.downloader))
        .collect()
}

/// Asks each hoster of `downloaders` whether its links in `repack` still work.
/// `done` runs once per hoster returned, with the links it could tell.
pub fn check(
    repack: &Value,
    downloaders: impl IntoIterator<Item = Downloader>,
    done: impl Fn(Downloader, Vec<(String, bool)>, &mut App) + Clone + Send + 'static,
) -> Vec<Downloader> {
    let (Some(manager), Some(repack)) = (downloads::manager(), repack.as_object()) else {
        return Vec::new();
    };
    let mut checking = Vec::new();
    for downloader in downloaders {
        let mut urls = repacks::online_uris(repack, downloader);
        urls.truncate(MOST_CHECKED);
        if urls.is_empty() || !manager.hoster_scripts().has(downloader) {
            continue;
        }
        checking.push(downloader);
        let (manager, done) = (manager.clone(), done.clone());
        ui_thread::spawn(
            "hosters-check",
            move || {
                let scripts = manager.hoster_scripts();
                manager.runtime().block_on(scripts.check(downloader, &urls))
            },
            move |results, cx| done(downloader, results, cx),
        );
    }
    checking
}

pub fn is_on(entry: &Entry) -> bool {
    !hydra_core::hosters::is_off(entry.downloader)
}

fn stored() -> Map<String, Value> {
    match prefs::get().remove(PREFERENCE) {
        Some(Value::Object(hosters)) => hosters,
        _ => Map::new(),
    }
}

/// Whether the change is in the database.
fn store(hosters: Map<String, Value>, cx: &mut App) -> bool {
    let patch = Map::from_iter([(PREFERENCE.to_string(), json!(hosters))]);
    prefs::update(patch, cx);
    if let Some(scripts) = scripts() {
        scripts.preferences_changed();
    }
    stored() == hosters
}

/// The hoster's own object in `hosters`, made when it has none.
fn hoster<'a>(hosters: &'a mut Map<String, Value>, key: &str) -> &'a mut Map<String, Value> {
    let value = hosters.entry(key).or_insert_with(|| json!({}));
    if !value.is_object() {
        *value = json!({});
    }
    value.as_object_mut().expect("an object")
}

pub fn set_on(key: &str, on: bool, cx: &mut App) {
    let mut hosters = stored();
    hoster(&mut hosters, key).insert("enabled".into(), json!(on));
    store(hosters, cx);
}

/// What the user typed for one of the script's settings.
pub fn setting(key: &str, name: &str) -> String {
    stored()
        .get(key)
        .and_then(|hoster| hoster.get("settings")?.get(name)?.as_str())
        .unwrap_or_default()
        .to_string()
}

/// Saves a setting; an empty one is removed. Whether it worked.
pub fn set_setting(key: &str, name: &str, text: &str, cx: &mut App) -> bool {
    let mut hosters = stored();
    let settings = hoster(hoster(&mut hosters, key), "settings");
    match text.is_empty() {
        true => settings.remove(name),
        false => settings.insert(name.into(), json!(text)),
    };
    store(hosters, cx)
}

/// Loads the new versions of every script.
pub fn update(done: impl FnOnce(bool, &mut App) + Send + 'static) {
    let manager = downloads::manager();
    ui_thread::spawn(
        "hosters-update",
        move || {
            let manager = manager?;
            let scripts = manager.hoster_scripts();
            manager.runtime().block_on(scripts.update()).ok()
        },
        |updated, cx| done(updated.is_some(), cx),
    );
}

/// Reads the script at `url` without adding it.
pub fn find(url: String, done: impl FnOnce(Result<Found, AddError>, &mut App) + Send + 'static) {
    let manager = downloads::manager();
    ui_thread::spawn(
        "hosters-find",
        move || {
            let manager = manager.ok_or(AddError::Unreachable)?;
            let scripts = manager.hoster_scripts();
            manager.runtime().block_on(scripts.find(&url))
        },
        done,
    );
}

pub fn add(found: &Found) -> Result<(), AddError> {
    scripts().ok_or(AddError::Unreachable)?.add(found)
}

/// Removes a script the user added and what the user set for it.
pub fn remove(key: &str, cx: &mut App) -> bool {
    // The preferences first: a token must not outlive its hoster unseen.
    let mut hosters = stored();
    if hosters.remove(key).is_some() && !store(hosters, cx) {
        return false;
    }
    scripts().is_some_and(|scripts| match scripts.remove(key) {
        Ok(()) => true,
        Err(error) => {
            log::warn!("Failed to remove a hoster: {error}");
            false
        }
    })
}

/// Takes the `reviewed` update that wants more hosts, or keeps the version in
/// use.
pub fn answer_update(key: &str, reviewed: &Manifest, accept: bool) -> bool {
    scripts().is_some_and(
        |scripts| match scripts.answer_update(key, reviewed, accept) {
            Ok(()) => true,
            Err(error) => {
                log::warn!("Failed to update a hoster: {error}");
                false
            }
        },
    )
}
