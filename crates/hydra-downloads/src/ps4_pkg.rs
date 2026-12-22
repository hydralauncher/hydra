//! The PS4 PKG step of extraction, as a hook: a finished PS4 download's
//! PKGs are extracted before the download counts as extracted (first thing
//! when an extraction completes), and a downloaded PKG file is that step
//! rather than an unsupported format. The app registers the PKG code
//! (hydra-emulators' `ps4_pkg::download`); without it nothing changes.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// What the step did with a download.
pub enum Outcome {
    /// Not a PS4 download, or nothing to extract.
    Nothing,
    /// Extracted; `folder_name` is the download's new folderName when it
    /// was the PKG itself.
    Extracted {
        folder_name: Option<String>,
        kept_pkgs: Vec<PathBuf>,
    },
    /// Cancelled with the download.
    Cancelled,
    /// The extraction failed; `keys_unavailable` reports the
    /// `pkg-keys-unavailable` reason.
    Failed {
        error: String,
        target: PathBuf,
        keys_unavailable: bool,
    },
}

pub trait Step: Send + Sync {
    /// `file` is a PKG and the game is a PS4 game.
    fn is_ps4_pkg_download(&self, game_id: &str, file: &Path) -> bool;
    /// Extracts the PKGs in `<download_path>/<folder_name>`; `progress` takes
    /// (value, force).
    fn extract(
        &self,
        game_id: &str,
        download_path: &Path,
        folder_name: &str,
        delete_pkg: bool,
        progress: &(dyn Fn(f64, bool) + Sync),
    ) -> Outcome;
    fn extracted_game_folder(&self, pkg: &Path) -> Option<PathBuf>;
    /// Stops the PKG extraction of `game_id`.
    fn cancel(&self, game_id: &str);
}

static STEP: OnceLock<Box<dyn Step>> = OnceLock::new();

/// The app's PKG step, once at startup.
pub fn register(step: Box<dyn Step>) {
    let _ = STEP.set(step);
}

pub(crate) fn step() -> Option<&'static dyn Step> {
    STEP.get().map(Box::as_ref)
}

/// Cancelling or removing a download stops its PKG workers instead of
/// letting them write the game in the background.
pub fn cancel(game_id: &str) {
    if let Some(step) = step() {
        step.cancel(game_id);
    }
}
