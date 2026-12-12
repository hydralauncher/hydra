//! The achievement merge for the emulator trophy watchers: the unlocks an
//! emulator saved or logged go through the app's achievement watcher
//! (`hydra_core::achievement_watcher::Watcher::merge_unlocks`), so
//! notifications, the profile sync and souvenirs follow the same path as
//! any other game. The app registers the watcher at startup
//! (`services::classics`).

use std::sync::OnceLock;

use hydra_core::achievement_store::StoredUnlock;
pub use hydra_core::achievement_watcher::MergeOptions;

/// (shop, object id, unlocks, publish the notification, options) -> new
/// unlocks.
pub type Merger = Box<
    dyn Fn(&str, &str, Vec<StoredUnlock>, bool, MergeOptions) -> Result<usize, String>
        + Send
        + Sync,
>;

static MERGER: OnceLock<Merger> = OnceLock::new();

/// Plugs in the app's achievement watcher.
pub fn set_merger(merger: Merger) {
    let _ = MERGER.set(merger);
}

/// Merges the unlocks through the app's achievement watcher; Err before
/// the app registered its watcher.
pub fn merge(
    shop: &str,
    object_id: &str,
    unlocks: Vec<StoredUnlock>,
    publish: bool,
    options: MergeOptions,
) -> Result<usize, String> {
    match MERGER.get() {
        Some(merger) => merger(shop, object_id, unlocks, publish, options),
        None => Err("the achievement watcher isn't running".into()),
    }
}
