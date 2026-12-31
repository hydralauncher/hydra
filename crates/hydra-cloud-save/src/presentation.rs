//! What the hero widget, the cloud save panel and the file browser show for
//! a given overview, plus the emulator panel mode and the eligibility
//! helpers it needs (the provider kinds are `eligibility`'s). Pure
//! functions; the UI (hydra-gpui `cloud_save/ui.rs`) renders their results.

use crate::cloud_save::pipeline::SAVE_FILES_MISSING_WARNING;
use crate::model::{
    CloudSaveState, FileDetails, Overview, ProgressStage, SyncAction, SyncProgress,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Synced,
    Outdated,
    Conflict,
    Neutral,
}

impl Tone {
    pub fn as_str(self) -> &'static str {
        match self {
            Tone::Synced => "synced",
            Tone::Outdated => "outdated",
            Tone::Conflict => "conflict",
            Tone::Neutral => "neutral",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Cloud,
    CloudSlash,
    CloudX,
    Spinner,
    Upload,
    Restore,
    Synced,
    Warning,
}

impl Icon {
    pub fn as_str(self) -> &'static str {
        match self {
            Icon::Cloud => "cloud",
            Icon::CloudSlash => "cloud-slash",
            Icon::CloudX => "cloud-x",
            Icon::Spinner => "spinner",
            Icon::Upload => "upload",
            Icon::Restore => "restore",
            Icon::Synced => "synced",
            Icon::Warning => "warning",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Presentation {
    pub label_key: &'static str,
    pub icon: Icon,
    pub tone: Tone,
}

const fn presentation_of(label_key: &'static str, icon: Icon, tone: Tone) -> Presentation {
    Presentation {
        label_key,
        icon,
        tone,
    }
}

pub fn should_show_empty_snapshot(overview: Option<&Overview>) -> bool {
    overview.is_some_and(|o| o.active_remote_snapshot.is_none())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SnapshotPanelMode {
    Content,
    Skeleton,
    Hidden,
}

pub fn snapshot_panel_mode(
    overview: Option<&Overview>,
    is_loading: bool,
    is_syncing: bool,
    has_error: bool,
) -> SnapshotPanelMode {
    if overview.is_some() || is_syncing {
        return SnapshotPanelMode::Content;
    }
    if is_loading && !has_error {
        return SnapshotPanelMode::Skeleton;
    }
    SnapshotPanelMode::Hidden
}

pub fn can_open_file_browser(overview: Option<&Overview>) -> bool {
    overview.is_some()
}

pub fn has_data_to_delete(details: Option<&FileDetails>) -> bool {
    details.is_some_and(|d| {
        d.active_snapshot.is_some()
            || d.local.file_count > 0
            || !d.custom_paths.is_empty()
            || d.unresolved_custom_paths.iter().any(|p| p.registered)
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadLimitError {
    SnapshotTooLarge,
    TooManyFiles,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncErrorKind {
    SnapshotTooLarge,
    TooManyFiles,
    RestoreMetadata,
    Generic,
}

/// `message` is the error's message (or the error code string).
pub fn upload_limit_error(message: &str) -> Option<UploadLimitError> {
    if message.contains("cloud_save_snapshot_too_large") {
        return Some(UploadLimitError::SnapshotTooLarge);
    }
    if message.contains("cloud_save_too_many_files") {
        return Some(UploadLimitError::TooManyFiles);
    }
    None
}

pub fn sync_error_kind(message: &str) -> SyncErrorKind {
    match upload_limit_error(message) {
        Some(UploadLimitError::SnapshotTooLarge) => SyncErrorKind::SnapshotTooLarge,
        Some(UploadLimitError::TooManyFiles) => SyncErrorKind::TooManyFiles,
        None if message.contains("cloud_save_restore_metadata_failed") => {
            SyncErrorKind::RestoreMetadata
        }
        None => SyncErrorKind::Generic,
    }
}

/// The file count of an operation's progress (the
/// `cloud_save_v2_progress_file_count` arguments).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FileCount {
    pub count: u64,
    pub processed: u64,
    pub total: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OperationPresentation {
    pub label_key: String,
    pub file_count: Option<FileCount>,
}

/// The default fallback label of [`operation_presentation`].
pub const SYNCING_LABEL_KEY: &str = "cloud_save_v2_syncing";

pub fn operation_presentation(
    progress: Option<&SyncProgress>,
    fallback_label_key: &str,
) -> OperationPresentation {
    OperationPresentation {
        label_key: match progress {
            Some(p) => format!("cloud_save_v2_progress_{}", p.stage.as_str()),
            None => fallback_label_key.to_string(),
        },
        file_count: progress.filter(|p| p.total_files > 0).map(|p| FileCount {
            count: p.total_files,
            processed: p.processed_files,
            total: p.total_files,
        }),
    }
}

pub fn partial_description_key(overview: Option<&Overview>) -> Option<&'static str> {
    let overview = overview?;
    if overview.state != CloudSaveState::Partial || overview.unconfigured_custom_path_count > 0 {
        return None;
    }
    if overview.unresolved_remote_variant_count > 0 {
        return Some("cloud_save_v2_partial_unresolved_description");
    }
    if overview.warnings.iter().any(|warning| {
        warning
            .warning_codes
            .iter()
            .any(|code| code != SAVE_FILES_MISSING_WARNING)
    }) {
        return Some("cloud_save_v2_partial_scan_description");
    }
    Some("cloud_save_v2_partial_deferred_description")
}

/// Only settings and Steam emulator bookkeeping were found for a game with
/// save file rules: the panel suggests adding the save folder. It never
/// blocks a sync.
pub fn save_files_missing(overview: Option<&Overview>) -> bool {
    overview.is_some_and(|overview| {
        overview.warnings.iter().any(|warning| {
            warning
                .warning_codes
                .iter()
                .any(|code| code == SAVE_FILES_MISSING_WARNING)
        })
    })
}

/// "retroarch" | "rpcs3" | "shadps4"
pub fn emulator_provider(shop: &str, platform: Option<&str>) -> Option<&'static str> {
    crate::eligibility::emulator_provider(shop, platform)
}

pub fn can_select_custom_file(shop: &str, platform: Option<&str>) -> bool {
    emulator_provider(shop, platform).is_some()
}

pub fn is_v2_eligible(shop: &str, platform: Option<&str>, object_id: Option<&str>) -> bool {
    shop == "steam"
        || shop == "epic"
        || shop == "custom"
        || emulator_provider(shop, platform).is_some()
        || object_id
            .is_some_and(|id| crate::recompilation::parse_cloud_save_object_id(shop, id).is_some())
}

#[derive(Clone, Copy, Debug)]
pub struct GamePageSyncInput<'a> {
    pub overview: Option<&'a Overview>,
    pub shop: &'a str,
    pub platform: Option<&'a str>,
    pub object_id: Option<&'a str>,
    pub can_use_cloud_saves: bool,
    pub has_executable_path: bool,
    /// "checking" | "ready" | "missing" | "invalid" | "error"
    pub retroarch_executable_status: Option<&'a str>,
    pub is_game_running: bool,
    pub is_syncing: bool,
    pub is_in_flight: bool,
}

pub fn should_sync_on_game_page(input: GamePageSyncInput) -> bool {
    is_v2_eligible(input.shop, input.platform, input.object_id)
        && input.can_use_cloud_saves
        && input.has_executable_path
        && (emulator_provider(input.shop, input.platform) != Some("retroarch")
            || input.retroarch_executable_status == Some("ready"))
        && !input.is_game_running
        && !input.is_syncing
        && !input.is_in_flight
        && input
            .overview
            .map_or(0, |o| o.unconfigured_custom_path_count)
            == 0
        && input.overview.is_some_and(|o| o.is_automatic_sync_enabled)
}

#[derive(Clone, Copy, Debug)]
pub struct PresentationInput {
    pub can_use_cloud_saves: bool,
    pub has_executable_path: bool,
    pub is_checking: bool,
    pub is_syncing: bool,
    pub has_error: bool,
    pub has_unconfigured_custom_paths: bool,
    pub state: Option<CloudSaveState>,
    pub progress_stage: Option<ProgressStage>,
}

fn sync_progress_icon(stage: Option<ProgressStage>) -> Icon {
    match stage {
        Some(ProgressStage::Uploading) => Icon::Upload,
        Some(ProgressStage::Restoring) => Icon::Restore,
        _ => Icon::Spinner,
    }
}

pub fn presentation(input: PresentationInput) -> Presentation {
    if !input.can_use_cloud_saves || !input.has_executable_path {
        return presentation_of("cloud_save", Icon::CloudSlash, Tone::Neutral);
    }
    if input.is_syncing {
        return presentation_of(
            SYNCING_LABEL_KEY,
            sync_progress_icon(input.progress_stage),
            Tone::Neutral,
        );
    }
    if input.is_checking || (input.state.is_none() && !input.has_error) {
        return presentation_of("cloud_save_v2_checking", Icon::Spinner, Tone::Neutral);
    }
    if input.has_error {
        return presentation_of("cloud_save_v2_unavailable", Icon::CloudX, Tone::Neutral);
    }
    if input.has_unconfigured_custom_paths {
        return presentation_of(
            "cloud_save_v2_location_required",
            Icon::Warning,
            Tone::Outdated,
        );
    }
    match input.state {
        Some(CloudSaveState::Conflict) => {
            presentation_of("cloud_save_v2_conflict", Icon::Warning, Tone::Conflict)
        }
        Some(CloudSaveState::Partial) => {
            presentation_of("cloud_save_v2_partial", Icon::Warning, Tone::Outdated)
        }
        Some(CloudSaveState::LocalAhead | CloudSaveState::RemoteAhead) => {
            presentation_of("cloud_save_v2_outdated", Icon::Warning, Tone::Outdated)
        }
        Some(CloudSaveState::Synced) => {
            presentation_of("cloud_save_v2_synced", Icon::Synced, Tone::Synced)
        }
        Some(CloudSaveState::Untracked) | None => {
            presentation_of("cloud_save", Icon::Cloud, Tone::Neutral)
        }
    }
}

/// The icon of a `sync` panel action.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SyncIcon {
    Cloud,
    Upload,
    Restore,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelAction {
    Sync {
        label_key: &'static str,
        icon: SyncIcon,
    },
    /// `cloud_save_v2_view_files`, the details icon (folder open)
    Details,
    /// `cloud_save_v2_confirm_location`, the folder icon
    ConfirmLocation,
    /// `cloud_save_v2_check_again`, the refresh icon
    Verify,
    Conflict,
    None,
}

impl PanelAction {
    pub fn kind(self) -> &'static str {
        match self {
            PanelAction::Sync { .. } => "sync",
            PanelAction::Details => "details",
            PanelAction::ConfirmLocation => "confirm-location",
            PanelAction::Verify => "verify",
            PanelAction::Conflict => "conflict",
            PanelAction::None => "none",
        }
    }

    pub fn label_key(self) -> Option<&'static str> {
        match self {
            PanelAction::Sync { label_key, .. } => Some(label_key),
            PanelAction::Details => Some("cloud_save_v2_view_files"),
            PanelAction::ConfirmLocation => Some("cloud_save_v2_confirm_location"),
            PanelAction::Verify => Some("cloud_save_v2_check_again"),
            PanelAction::Conflict | PanelAction::None => None,
        }
    }
}

pub fn panel_action(
    state: Option<CloudSaveState>,
    suggested_action: Option<SyncAction>,
    has_unconfigured_custom_paths: bool,
) -> PanelAction {
    if has_unconfigured_custom_paths {
        return PanelAction::ConfirmLocation;
    }
    if state == Some(CloudSaveState::Conflict) || suggested_action == Some(SyncAction::Conflict) {
        return PanelAction::Conflict;
    }
    if state == Some(CloudSaveState::Partial) {
        return PanelAction::Details;
    }
    match suggested_action {
        Some(SyncAction::Merge) => {
            return PanelAction::Sync {
                label_key: "cloud_save_v2_sync_now",
                icon: SyncIcon::Cloud,
            };
        }
        Some(SyncAction::Upload) => {
            return PanelAction::Sync {
                label_key: "cloud_save_v2_sync_to_remote",
                icon: SyncIcon::Upload,
            };
        }
        Some(SyncAction::Restore) => {
            return PanelAction::Sync {
                label_key: "cloud_save_v2_sync_from_remote",
                icon: SyncIcon::Restore,
            };
        }
        _ => {}
    }
    if matches!(
        state,
        Some(CloudSaveState::Synced | CloudSaveState::Untracked)
    ) {
        return PanelAction::Verify;
    }
    PanelAction::None
}

// ---- the panel mode ----------------------------------------------------

/// What the panel shows below its notices (plus the "disc-identity"
/// override).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PanelMode {
    Content,
    Skeleton,
    Hidden,
    MissingExecutable,
    /// A disc-based emulator's save location needs setting up.
    EmulatorConfig,
    RetroArchConfig,
    /// A disc-based emulator's disc isn't the game's.
    DiscIdentity,
}

impl PanelMode {
    pub fn as_str(self) -> &'static str {
        match self {
            PanelMode::Content => "content",
            PanelMode::Skeleton => "skeleton",
            PanelMode::Hidden => "hidden",
            PanelMode::MissingExecutable => "missing-executable",
            PanelMode::EmulatorConfig => "emulator-config",
            PanelMode::RetroArchConfig => "retroarch-config",
            PanelMode::DiscIdentity => "disc-identity",
        }
    }
}

impl From<SnapshotPanelMode> for PanelMode {
    fn from(mode: SnapshotPanelMode) -> Self {
        match mode {
            SnapshotPanelMode::Content => PanelMode::Content,
            SnapshotPanelMode::Skeleton => PanelMode::Skeleton,
            SnapshotPanelMode::Hidden => PanelMode::Hidden,
        }
    }
}

/// The emulator section of the disc-based emulator's system in the
/// settings.
pub fn emulator_config_settings_url(provider: &str) -> Option<String> {
    crate::eligibility::disc_provider_system(provider)
        .map(|system| format!("/settings?tab=emulation&system={system}&section=emulator"))
}

/// `status` is a save location status, "checking" or "error".
fn needs_emulator_config(status: Option<&str>) -> bool {
    status.is_some_and(|s| s != "ready" && s != "checking")
}

pub fn emulator_config_warning_key(provider: Option<&str>, status: Option<&str>) -> Option<String> {
    match (provider, status) {
        (Some(provider), Some(status)) if needs_emulator_config(Some(status)) => {
            Some(format!("cloud_save_v2_{provider}_config_{status}"))
        }
        _ => None,
    }
}

/// `cloud_save_v2_${provider}_config_${suffix}` (the setup card's title and
/// its settings button: `required_title`, `open_settings`).
pub fn emulator_config_key(provider: &str, suffix: &str) -> String {
    format!("cloud_save_v2_{provider}_config_{suffix}")
}

pub fn disc_identity_key(provider: &str, suffix: &str) -> String {
    format!("cloud_save_v2_{provider}_identity_{suffix}")
}

/// `disc_status` is a disc identity status's `status`.
pub fn should_show_disc_identity_card(
    requires_disc: bool,
    disc_status: Option<&str>,
    remote_identity_error: bool,
    is_syncing: bool,
) -> bool {
    requires_disc
        && !is_syncing
        && (remote_identity_error || disc_status.is_some_and(|s| s != "ready" && s != "missing"))
}

/// A game without an emulator passes `None` for both statuses: the result is
/// the executable check or the snapshot mode.
pub fn panel_mode(
    has_media_path: bool,
    emulator_config_status: Option<&str>,
    snapshot_mode: SnapshotPanelMode,
    is_syncing: bool,
    retroarch_executable_status: Option<&str>,
) -> PanelMode {
    if is_syncing {
        return snapshot_mode.into();
    }
    if retroarch_executable_status == Some("checking") || emulator_config_status == Some("checking")
    {
        return PanelMode::Skeleton;
    }
    if retroarch_executable_status.is_some_and(|s| s != "ready") {
        return PanelMode::RetroArchConfig;
    }
    if needs_emulator_config(emulator_config_status) {
        return PanelMode::EmulatorConfig;
    }
    if !has_media_path {
        return PanelMode::MissingExecutable;
    }
    snapshot_mode.into()
}
