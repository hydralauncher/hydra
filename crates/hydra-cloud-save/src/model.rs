//! The cloud save data shapes: snapshots, files, anchors, the overview, the
//! file browser's details, progress and results. They serialize with
//! camelCase keys, so values written to LevelDB or sent to the Hydra API
//! match the Electron app's byte for byte where it matters.

use serde::{Deserialize, Serialize};

/// `CloudSaveGameId`
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameId {
    pub shop: String,
    pub object_id: String,
}

impl GameId {
    pub fn new(shop: &str, object_id: &str) -> Self {
        GameId {
            shop: shop.to_string(),
            object_id: object_id.to_string(),
        }
    }

    /// The game's key in the games sublevel (`shop:objectId`).
    pub fn level_key(&self) -> String {
        format!("{}:{}", self.shop, self.object_id)
    }

    /// The JSON array `[shop, objectId]`, the per-game scope of the operation
    /// gate and coordinators.
    pub fn scope_key(&self) -> String {
        serde_json::to_string(&[&self.shop, &self.object_id]).unwrap_or_default()
    }
}

/// A snapshot variant (the optional fields are left out when absent).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotVariant {
    pub variant_id: String,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steam_id64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concrete_folder_id: Option<String>,
}

impl SnapshotVariant {
    pub fn same_as(&self, other: &SnapshotVariant) -> bool {
        if self.variant_id != other.variant_id || self.kind != other.kind {
            return false;
        }
        match self.kind.as_str() {
            "steam-account" => self.steam_id64 == other.steam_id64,
            "opaque-folder" => self.concrete_folder_id == other.concrete_folder_id,
            _ => true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StateMetadata {
    pub emulator_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub core_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host_platform: Option<String>,
}

/// A file's identity and its key.
pub trait FileIdentity {
    fn variant_id(&self) -> &str;
    fn raw_path(&self) -> &str;
    fn relative_path(&self) -> &str;

    /// The JSON array `[variantId, rawPath, relativePath]`.
    fn file_key(&self) -> String {
        file_key(self.variant_id(), self.raw_path(), self.relative_path())
    }
}

/// A borrowed file is its file (the disc identity checks take `&dyn
/// FileIdentity` lists).
impl<T: FileIdentity + ?Sized> FileIdentity for &T {
    fn variant_id(&self) -> &str {
        (**self).variant_id()
    }
    fn raw_path(&self) -> &str {
        (**self).raw_path()
    }
    fn relative_path(&self) -> &str {
        (**self).relative_path()
    }
}

pub fn file_key(variant_id: &str, raw_path: &str, relative_path: &str) -> String {
    serde_json::to_string(&[variant_id, raw_path, relative_path]).unwrap_or_default()
}

macro_rules! file_identity {
    ($($ty:ty),* $(,)?) => {$(
        impl FileIdentity for $ty {
            fn variant_id(&self) -> &str { &self.variant_id }
            fn raw_path(&self) -> &str { &self.raw_path }
            fn relative_path(&self) -> &str { &self.relative_path }
        }
    )*};
}

/// `SnapshotFile` (also `RestoreManifestFile`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotFile {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub hash: String,
    pub size_bytes: u64,
    pub last_modified_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_metadata: Option<StateMetadata>,
}

/// `RemoteSnapshotSummary`
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteSnapshotSummary {
    pub id: String,
    pub version: u64,
    pub created_at: String,
    pub updated_at: String,
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub aggregate_hash: String,
}

/// `RemoteGameSnapshot` (what a commit returns).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteGameSnapshot {
    pub id: String,
    pub version: u64,
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub aggregate_hash: String,
}

/// Either snapshot shape, for the restore paths that accept both.
#[derive(Clone, Debug, PartialEq)]
pub struct SnapshotRef {
    pub id: String,
    pub version: u64,
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub aggregate_hash: String,
}

impl From<&RemoteSnapshotSummary> for SnapshotRef {
    fn from(s: &RemoteSnapshotSummary) -> Self {
        SnapshotRef {
            id: s.id.clone(),
            version: s.version,
            file_count: s.file_count,
            total_size_bytes: s.total_size_bytes,
            aggregate_hash: s.aggregate_hash.clone(),
        }
    }
}

impl From<&RemoteGameSnapshot> for SnapshotRef {
    fn from(s: &RemoteGameSnapshot) -> Self {
        SnapshotRef {
            id: s.id.clone(),
            version: s.version,
            file_count: s.file_count,
            total_size_bytes: s.total_size_bytes,
            aggregate_hash: s.aggregate_hash.clone(),
        }
    }
}

/// The snapshot a restore manifest belongs to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ManifestSnapshot {
    pub id: String,
    pub version: u64,
    pub shop: String,
    pub object_id: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RestoreManifest {
    pub snapshot: ManifestSnapshot,
    pub custom_path_raw_paths: Vec<String>,
    pub variants: Vec<SnapshotVariant>,
    pub files: Vec<SnapshotFile>,
}

/// One entry of a sync anchor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnchorEntry {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub hash: String,
    pub size_bytes: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state_metadata: Option<StateMetadata>,
}

impl From<&SnapshotFile> for AnchorEntry {
    fn from(file: &SnapshotFile) -> Self {
        AnchorEntry {
            variant_id: file.variant_id.clone(),
            raw_path: file.raw_path.clone(),
            relative_path: file.relative_path.clone(),
            hash: file.hash.clone(),
            size_bytes: file.size_bytes,
            state_metadata: file.state_metadata.clone(),
        }
    }
}

/// A sync anchor (schema 4).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncAnchor {
    pub schema_version: u32,
    pub environment_id: String,
    pub base_snapshot_id: String,
    pub base_version: u64,
    pub base_aggregate_hash: String,
    pub entries: Vec<AnchorEntry>,
    pub unresolved_remote_entry_ids: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cloud_entries: Vec<AnchorEntry>,
    pub updated_at: String,
}

file_identity!(SnapshotFile, AnchorEntry);

/// `CloudSaveState`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CloudSaveState {
    Synced,
    Partial,
    LocalAhead,
    RemoteAhead,
    Conflict,
    Untracked,
}

impl CloudSaveState {
    pub fn as_str(self) -> &'static str {
        match self {
            CloudSaveState::Synced => "synced",
            CloudSaveState::Partial => "partial",
            CloudSaveState::LocalAhead => "local-ahead",
            CloudSaveState::RemoteAhead => "remote-ahead",
            CloudSaveState::Conflict => "conflict",
            CloudSaveState::Untracked => "untracked",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SyncAction {
    None,
    Upload,
    Restore,
    Merge,
    Conflict,
}

impl SyncAction {
    pub fn as_str(self) -> &'static str {
        match self {
            SyncAction::None => "none",
            SyncAction::Upload => "upload",
            SyncAction::Restore => "restore",
            SyncAction::Merge => "merge",
            SyncAction::Conflict => "conflict",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SyncTrigger {
    Manual,
    EnvironmentChanged,
    GamePageOpen,
    CustomPathRebind,
    PreLaunch,
    PostExit,
}

impl SyncTrigger {
    pub fn as_str(self) -> &'static str {
        match self {
            SyncTrigger::Manual => "manual",
            SyncTrigger::EnvironmentChanged => "environment-changed",
            SyncTrigger::GamePageOpen => "game-page-open",
            SyncTrigger::CustomPathRebind => "custom-path-rebind",
            SyncTrigger::PreLaunch => "pre-launch",
            SyncTrigger::PostExit => "post-exit",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ConflictResolution {
    KeepLocal,
    KeepRemote,
}

impl ConflictResolution {
    pub fn as_str(self) -> &'static str {
        match self {
            ConflictResolution::KeepLocal => "keep-local",
            ConflictResolution::KeepRemote => "keep-remote",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncResult {
    pub trigger: SyncTrigger,
    pub action: SyncAction,
    pub initial_state: CloudSaveState,
    pub final_state: CloudSaveState,
    #[serde(default)]
    pub remote_hash: Option<String>,
    #[serde(default)]
    pub environment_id: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProgressStage {
    Analyzing,
    Uploading,
    Restoring,
    Completed,
    Conflict,
}

impl ProgressStage {
    pub fn as_str(self) -> &'static str {
        match self {
            ProgressStage::Analyzing => "analyzing",
            ProgressStage::Uploading => "uploading",
            ProgressStage::Restoring => "restoring",
            ProgressStage::Completed => "completed",
            ProgressStage::Conflict => "conflict",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncProgress {
    pub game_id: GameId,
    pub stage: ProgressStage,
    pub processed_files: u64,
    pub total_files: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Coverage {
    pub candidate_id: String,
    pub rule_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variant_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub raw_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_path: Option<String>,
    pub selected_root: bool,
    pub authority: String,
    pub outcome: String,
    pub enumerated_completely: bool,
    pub warning_codes: Vec<String>,
}

/// The overview's `localSnapshotSummary`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSnapshotSummary {
    pub updated_at: Option<String>,
    pub total_size_bytes: u64,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Overview {
    pub state: CloudSaveState,
    pub has_changed: bool,
    pub active_remote_snapshot: Option<RemoteSnapshotSummary>,
    pub local_snapshot_summary: LocalSnapshotSummary,
    pub is_automatic_sync_enabled: bool,
    pub suggested_action: SyncAction,
    pub discovered_variant_count: u64,
    pub unresolved_remote_variant_count: u64,
    pub unconfigured_custom_path_count: u64,
    /// The save locations the user picked on this computer.
    pub custom_path_count: u64,
    pub warnings: Vec<Coverage>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomPath {
    pub raw_path: String,
    pub path: String,
    pub platform: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub store_user_id: Option<String>,
    /// "file" | "dir"
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UnresolvedCustomPath {
    pub raw_path: String,
    pub path_hint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    /// "recoverable" | "needs-confirmation" | "invalid"
    pub state: String,
    pub reason: String,
    pub registered: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomPathBindings {
    pub ready: Vec<CustomPath>,
    pub unresolved: Vec<UnresolvedCustomPath>,
}

/// A local or a remote file (`source` tells them apart).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V2File {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub size_bytes: u64,
    pub last_modified_at: Option<String>,
    pub user_label: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// "local" | "remote"
    pub source: String,
    /// Local files only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub absolute_path: Option<String>,
}

file_identity!(V2File);

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V2LocalSource {
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub files: Vec<V2File>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V2SnapshotSource {
    pub snapshot_id: String,
    pub version: u64,
    pub updated_at: String,
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub files: Vec<V2File>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ComparisonStatus {
    Unchanged,
    Modified,
    LocalOnly,
    RemoteOnly,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V2Comparison {
    pub variant_id: String,
    pub raw_path: String,
    pub relative_path: String,
    pub status: ComparisonStatus,
    pub local: Option<V2File>,
    pub remote: Option<V2File>,
}

file_identity!(V2Comparison);

/// One variant of the file details.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V2Variant {
    pub variant_id: String,
    pub user_label: String,
    pub file_count: u64,
    pub conflict_count: u64,
    pub active: bool,
    pub warning_codes: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDetails {
    pub state: CloudSaveState,
    pub local: V2LocalSource,
    pub active_snapshot: Option<V2SnapshotSource>,
    pub custom_paths: Vec<CustomPath>,
    pub unresolved_custom_paths: Vec<UnresolvedCustomPath>,
    pub comparisons: Vec<V2Comparison>,
    pub variants: Vec<V2Variant>,
    pub unresolved_remote_variant_count: u64,
    /// Emulator games: the save destinations the user must confirm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub emulator_destinations: Option<Vec<crate::emulator_destination::Destination>>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApprovalFile {
    pub name: String,
    pub relative_path: String,
    pub size_bytes: u64,
    pub last_modified_at: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomPathApproval {
    pub id: String,
    pub game_id: GameId,
    /// "pre-launch" | "manual-sync" | "custom-path-rebind"
    pub purpose: String,
    pub raw_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    pub suggested_path: Option<String>,
    pub selected_path: Option<String>,
    pub can_use_suggested_path: bool,
    pub file_count: u64,
    pub total_size_bytes: u64,
    pub files: Vec<ApprovalFile>,
    pub snapshot_id: Option<String>,
    pub snapshot_version: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AutomaticSyncStatus {
    Progress,
    Completed,
    Conflict,
    Cancelled,
    Failed,
}

/// An automatic sync's progress or outcome, sent to the UI.
#[derive(Clone, Debug, PartialEq)]
pub struct AutomaticSyncEvent {
    pub game_id: GameId,
    pub trigger: SyncTrigger,
    pub status: AutomaticSyncStatus,
    pub progress: Option<SyncProgress>,
    pub result: Option<SyncResult>,
    pub error_code: Option<String>,
}
