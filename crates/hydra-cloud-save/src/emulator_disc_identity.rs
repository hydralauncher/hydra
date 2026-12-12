//! The generic path of the disc-based emulators (RPCS3, shadPS4). Their
//! games are discs, and a save may only go up or come down once every disc
//! boots as a title the catalogue lists for the game. Each check dispatches
//! to the game's registered provider (`emulator::Provider`); a game of
//! another emulator, or whose provider isn't registered, has no identity to
//! check.
//!
//! Also the two status types the panel shows ([`DiscIdentityStatus`],
//! [`SaveLocationStatus`]).

use std::sync::Arc;

use serde::Serialize;
use serde_json::Value;

use crate::error::Result;
use crate::model::{CustomPath, FileIdentity};

/// The state of a game's disc identity check.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiscIdentityStatus {
    /// ready | missing | unverified | mismatch | stale-sku | catalogue-unavailable
    pub status: &'static str,
    pub path: Option<String>,
    pub title_id: Option<String>,
}

impl DiscIdentityStatus {
    pub fn new(status: &'static str) -> Self {
        Self {
            status,
            path: None,
            title_id: None,
        }
    }
}

/// Where the emulator keeps its saves.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveLocationStatus {
    /// not-configured | missing | ambiguous | invalid-selection | ready
    pub status: &'static str,
    pub selected_root: Option<String>,
    pub resolved_root: Option<String>,
    pub candidates: Vec<String>,
}

type SnapshotCheck = dyn Fn(&[&dyn FileIdentity], &[CustomPath]) -> Result<()> + Send + Sync;

/// Once the discs are verified, the savedata title ids the game's saves use
/// and the check every snapshot file must pass.
#[derive(Clone)]
pub struct SaveIdentity {
    pub savedata_title_ids: Vec<String>,
    assert_snapshot_files: Arc<SnapshotCheck>,
}

impl std::fmt::Debug for SaveIdentity {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SaveIdentity")
            .field("savedata_title_ids", &self.savedata_title_ids)
            .finish_non_exhaustive()
    }
}

impl SaveIdentity {
    pub fn new(
        savedata_title_ids: Vec<String>,
        assert_snapshot_files: impl Fn(&[&dyn FileIdentity], &[CustomPath]) -> Result<()>
            + Send
            + Sync
            + 'static,
    ) -> Self {
        Self {
            savedata_title_ids,
            assert_snapshot_files: Arc::new(assert_snapshot_files),
        }
    }

    /// Every file belongs to the game (`cloud_save_<provider>_save_wrong_game`
    /// otherwise).
    pub fn assert_snapshot_files<F: FileIdentity>(
        &self,
        files: &[F],
        custom_paths: &[CustomPath],
    ) -> Result<()> {
        let files: Vec<&dyn FileIdentity> = files.iter().map(|f| f as &dyn FileIdentity).collect();
        (self.assert_snapshot_files)(&files, custom_paths)
    }
}

/// The registered provider of a disc-based emulator game.
fn disc_provider(game: &Value) -> Option<Arc<dyn crate::emulator::Provider>> {
    let shop = game.get("shop").and_then(Value::as_str)?;
    let platform = game.get("platform").and_then(Value::as_str);
    crate::emulator::provider(crate::eligibility::disc_provider(shop, platform)?)
}

/// The game's discs must boot as the catalogue's titles
/// (`cloud_save_<provider>_disc_*` otherwise); `None` for a game without a
/// disc-based emulator.
pub fn assert_disc_identity(game: Option<&Value>) -> Result<Option<SaveIdentity>> {
    match game.and_then(disc_provider) {
        Some(provider) => provider.assert_disc_identity(game.expect("checked")),
        None => Ok(None),
    }
}

pub fn disc_identity_status(game: &Value) -> Option<DiscIdentityStatus> {
    disc_provider(game)?.disc_identity_status(game)
}

pub fn savedata_title_ids(game: &Value) -> Option<Vec<String>> {
    disc_provider(game)?.savedata_title_ids(game)
}

/// A disc-based emulator's save layout may have moved since the context was
/// read.
pub fn requires_fresh_context(game: Option<&Value>) -> bool {
    game.is_some_and(|game| {
        let shop = game.get("shop").and_then(Value::as_str).unwrap_or_default();
        let platform = game.get("platform").and_then(Value::as_str);
        crate::eligibility::disc_provider(shop, platform).is_some()
    })
}

/// Whether a disc-based emulator game's disc identity is ready; true for any
/// other game ([`crate::automatic::can_run`]).
pub fn is_ready(game: &Value) -> bool {
    if !requires_fresh_context(Some(game)) {
        return true;
    }
    disc_identity_status(game).is_some_and(|s| s.status == "ready")
}

/// The disc-based emulator's save location (`None`: no provider
/// registered).
pub fn save_location_status(provider: &str) -> Option<SaveLocationStatus> {
    crate::emulator::provider(provider)?.save_location_status()
}
