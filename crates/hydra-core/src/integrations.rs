//! Store integrations, the logic without UI: the Steam card's view state and
//! sync progress, when a Steam sync starts by itself, the Steam OpenID return
//! parsing, the imported-games cleanup rules, the Epic card's presentation
//! and the RetroAchievements connect errors.

use serde_json::{Map, Value};

type Obj = Map<String, Value>;

fn text<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

fn flag(value: &Value, key: &str) -> bool {
    value.get(key).and_then(Value::as_bool) == Some(true)
}

// ---- Steam --------------------------------------------------------------

/// GET /profile/integrations/steam
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SteamStatus {
    pub connected: bool,
    pub snapshot_preserved: bool,
    pub steam_id64: String,
    pub username: String,
    pub avatar_url: String,
    pub last_synced_at: Option<String>,
    /// latestSyncRun.status: PENDING | RUNNING | SUCCEEDED | FAILED
    pub latest_sync_run_status: Option<String>,
    pub latest_sync_run_id: Option<String>,
}

impl SteamStatus {
    pub fn parse(value: &Value) -> Self {
        let run = value.get("latestSyncRun").filter(|r| r.is_object());
        Self {
            connected: flag(value, "connected"),
            snapshot_preserved: flag(value, "snapshotPreserved"),
            steam_id64: text(value, "steamId64").unwrap_or_default().to_string(),
            username: text(value, "username").unwrap_or_default().to_string(),
            avatar_url: text(value, "avatarUrl").unwrap_or_default().to_string(),
            last_synced_at: text(value, "lastSyncedAt").map(str::to_string),
            latest_sync_run_status: run.and_then(|r| text(r, "status")).map(str::to_string),
            latest_sync_run_id: run.and_then(|r| text(r, "id")).map(str::to_string),
        }
    }

    /// The account fields the card shows (connected or a preserved snapshot).
    pub fn has_account(&self) -> bool {
        self.connected || self.snapshot_preserved
    }

    /// The latest sync run's status, when the card shows an account.
    pub fn latest_run_status(&self) -> Option<&str> {
        if self.has_account() {
            self.latest_sync_run_status.as_deref()
        } else {
            None
        }
    }
}

/// The phase of a running Steam sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteamPhase {
    Starting,
    Library,
    Achievements,
    Publishing,
    Merging,
    Executables,
    Finishing,
}

impl SteamPhase {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Library => "library",
            Self::Achievements => "achievements",
            Self::Publishing => "publishing",
            Self::Merging => "merging",
            Self::Executables => "executables",
            Self::Finishing => "finishing",
        }
    }
}

/// The local Steam sync.
#[derive(Clone, Debug, PartialEq)]
pub enum SteamSync {
    Idle {
        requires_reconnect: bool,
    },
    Running {
        sync_run_id: String,
        phase: SteamPhase,
        games_found: u64,
        games_processed: u64,
    },
    Cancelling {
        sync_run_id: String,
    },
}

impl Default for SteamSync {
    fn default() -> Self {
        Self::Idle {
            requires_reconnect: false,
        }
    }
}

impl SteamSync {
    pub fn is_syncing(&self) -> bool {
        !matches!(self, Self::Idle { .. })
    }
    pub fn requires_reconnect(&self) -> bool {
        matches!(
            self,
            Self::Idle {
                requires_reconnect: true
            }
        )
    }
}

/// What the Steam card shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SteamView {
    Disconnected,
    Connected,
    ReconnectRequired,
    SnapshotPreserved,
}

/// The Steam card's (view, status key, tone).
pub fn steam_presentation(
    status: &SteamStatus,
    sync: &SteamSync,
) -> (SteamView, &'static str, &'static str) {
    let view = if !status.connected {
        if status.snapshot_preserved {
            SteamView::SnapshotPreserved
        } else {
            SteamView::Disconnected
        }
    } else if sync.requires_reconnect() {
        SteamView::ReconnectRequired
    } else {
        SteamView::Connected
    };
    match view {
        SteamView::ReconnectRequired => (view, "steam_status_reconnect_required", "warning"),
        SteamView::Connected => (view, "steam_status_connected", "success"),
        SteamView::SnapshotPreserved => (view, "steam_status_snapshot_preserved", "warning"),
        SteamView::Disconnected => (view, "integration_status_not_connected", "neutral"),
    }
}

/// The Steam card's progress bar.
#[derive(Clone, Debug, PartialEq)]
pub struct SteamProgress {
    /// None: indeterminate
    pub percentage: Option<f64>,
    pub show_count: bool,
    pub label_key: &'static str,
}

pub fn steam_progress(sync: &SteamSync) -> Option<SteamProgress> {
    let (phase, found, processed) = match sync {
        SteamSync::Idle { .. } => return None,
        SteamSync::Cancelling { .. } => {
            return Some(SteamProgress {
                percentage: None,
                show_count: false,
                label_key: "steam_syncing",
            });
        }
        SteamSync::Running {
            phase,
            games_found,
            games_processed,
            ..
        } => (*phase, *games_found, *games_processed),
    };
    let label_key = match phase {
        SteamPhase::Publishing => "steam_sync_uploading",
        SteamPhase::Merging => "steam_sync_updating_library",
        SteamPhase::Executables => "steam_sync_scanning_games",
        SteamPhase::Finishing => "steam_sync_finishing",
        _ => "steam_syncing",
    };
    let range = match phase {
        SteamPhase::Achievements => Some((0.0, 60.0)),
        SteamPhase::Publishing => Some((60.0, 70.0)),
        SteamPhase::Merging => Some((70.0, 95.0)),
        SteamPhase::Executables => Some((95.0, 100.0)),
        SteamPhase::Finishing => Some((100.0, 100.0)),
        _ => None,
    };
    let known_total = found > 0;
    let Some((start, end)) = range.filter(|_| phase != SteamPhase::Achievements || known_total)
    else {
        return Some(SteamProgress {
            percentage: None,
            show_count: false,
            label_key,
        });
    };
    let fraction = if known_total {
        (processed as f64 / found as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    Some(SteamProgress {
        percentage: Some(start + (end - start) * fraction),
        show_count: known_total
            && matches!(
                phase,
                SteamPhase::Achievements | SteamPhase::Merging | SteamPhase::Executables
            ),
        label_key,
    })
}

/// Whether a Steam sync starts by itself: a pending run on the account, or
/// an account that never synced.
pub fn should_auto_start_steam_sync(
    connected: bool,
    last_synced_at: Option<&str>,
    latest_sync_run_status: Option<&str>,
    local_idle: bool,
    requires_reconnect: bool,
) -> bool {
    if !connected || !local_idle || requires_reconnect {
        return false;
    }
    match latest_sync_run_status {
        Some("PENDING") => true,
        Some("FAILED" | "RUNNING") => false,
        _ => last_synced_at.is_none(),
    }
}

/// The error means the Steam session must be connected again.
pub fn is_steam_reconnect_required(message: Option<&str>) -> bool {
    matches!(
        message,
        Some("steam-session-required" | "steam-account-mismatch")
    )
}

/// The settings key for a connect or disconnect error.
pub fn steam_error_key(message: Option<&str>, fallback: &'static str) -> &'static str {
    let lower = message.unwrap_or_default().to_lowercase();
    if [
        "last-authentication",
        "last_authentication",
        "last-auth",
        "last authentication",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        return "steam_last_auth_method";
    }
    if lower.contains("already-linked") {
        return "steam_account_already_linked";
    }
    fallback
}

/// The settings key for a sync error.
pub fn steam_sync_error_key(message: Option<&str>) -> &'static str {
    match message.unwrap_or_default() {
        "steam-sync-in-progress" => "steam_sync_in_progress",
        "steam-profile-private" | "profile/steam-profile-private" => "steam_error_private_profile",
        "steam-upstream-unavailable" | "profile/steam-upstream-unavailable" => {
            "steam_error_steam_unavailable"
        }
        "steam-rate-limited" | "profile/steam-rate-limited" => "steam_error_rate_limited",
        "steam-session-required" => "steam_error_session_required",
        "steam-account-mismatch" => "steam_error_account_mismatch",
        _ => "steam_sync_failed",
    }
}

/// How the Steam OpenID flow ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OpenIdReturn {
    Success,
    /// "already-linked" | "generic"
    Error(&'static str),
}

pub const STEAM_CONNECTED_DEEP_LINK: &str = "hydralauncher://steam-connected";

/// The window's navigation that ends the flow.
pub fn parse_steam_openid_return(href: &str) -> Option<OpenIdReturn> {
    let url = reqwest::Url::parse(href).ok()?;
    let param = |key: &str| {
        url.query_pairs()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.into_owned())
    };
    let error = param("error")
        .filter(|e| !e.is_empty())
        .or_else(|| param("oauth_error").filter(|e| !e.is_empty()));
    let is_deep_link = url.scheme() == "hydralauncher" && url.host_str() == Some("steam-connected");
    let search = url.query().map(|q| format!("?{q}")).unwrap_or_default();
    // The path and query keep their percent-encoding; only the error is decoded.
    let haystack = format!(
        "{} {} {}",
        url.path(),
        search,
        error.as_deref().unwrap_or_default()
    )
    .to_lowercase();
    if haystack.contains("already-linked") {
        return Some(OpenIdReturn::Error("already-linked"));
    }
    if error.is_some() && is_deep_link {
        return Some(OpenIdReturn::Error("generic"));
    }
    if is_deep_link || param("oauth_linked_provider").as_deref() == Some("steam") {
        return Some(OpenIdReturn::Success);
    }
    None
}

/// A JSON error page the API rendered instead of redirecting.
pub fn parse_steam_openid_error_body(body: &str) -> Option<OpenIdReturn> {
    let parsed: Value = serde_json::from_str(body).ok()?;
    let message = parsed.get("message")?.as_str()?;
    message
        .to_lowercase()
        .contains("already-linked")
        .then_some(OpenIdReturn::Error("already-linked"))
}

fn has_local_steam_install(game: &Obj) -> bool {
    game.get("executablePath")
        .and_then(Value::as_str)
        .is_some_and(|s| !s.is_empty())
        || game
            .get("installedSizeInBytes")
            .and_then(Value::as_f64)
            .is_some_and(|n| n != 0.0)
        || game
            .get("trackingExecutablePaths")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
}

fn number(game: &Obj, key: &str) -> f64 {
    game.get(key).and_then(Value::as_f64).unwrap_or(0.0)
}

fn obj_text<'a>(game: &'a Obj, key: &str) -> Option<&'a str> {
    game.get(key).and_then(Value::as_str)
}

fn obj_flag(game: &Obj, key: &str) -> bool {
    game.get(key).and_then(Value::as_bool) == Some(true)
}

/// Whether disconnecting Steam removes the game: a Steam game with no play
/// time in Hydra that came from the import (in `steam_only`, or with a
/// `steam` source and not installed).
pub fn should_remove_imported_steam_game(game: &Obj, steam_only: &[String]) -> bool {
    if obj_text(game, "shop") != Some("steam") || obj_flag(game, "isDeleted") {
        return false;
    }
    if number(game, "playTimeInMilliseconds") > 0.0 {
        return false;
    }
    let object_id = obj_text(game, "objectId").unwrap_or_default();
    if steam_only.iter().any(|id| id == object_id) {
        return true;
    }
    if has_local_steam_install(game) {
        return false;
    }
    obj_text(game, "source") == Some("steam")
}

/// The game carries data from the Steam import.
pub fn has_imported_steam_data(game: &Obj, steam_only: &[String]) -> bool {
    let object_id = obj_text(game, "objectId").unwrap_or_default();
    obj_text(game, "shop") == Some("steam")
        && (obj_flag(game, "hasActiveSteamImport")
            || number(game, "steamPlayTimeInMilliseconds") > 0.0
            || obj_text(game, "source") == Some("steam")
            || steam_only.iter().any(|id| id == object_id))
}

/// The fields to write to drop a game's Steam import data, and the
/// `lastTimePlayed` to restore if the remote merge doesn't confirm the row.
pub fn steam_imported_cleanup(game: &Obj) -> (Obj, Value) {
    let mut cleanup = Obj::new();
    cleanup.insert(
        "hasActiveSteamImport".into(),
        Value::Bool(obj_flag(game, "hasActiveSteamImport")),
    );
    cleanup.insert("steamPlayTimeInMilliseconds".into(), Value::from(0));
    cleanup.insert("lastTimePlayed".into(), Value::Null);
    let source = match game.get("source") {
        Some(Value::String(s)) if s == "steam" => Value::from("hydra"),
        Some(other) => other.clone(),
        None => Value::Null,
    };
    if !source.is_null() || game.contains_key("source") {
        cleanup.insert("source".into(), source);
    }
    let fallback = game.get("lastTimePlayed").cloned().unwrap_or(Value::Null);
    (cleanup, fallback)
}

/// The object ids of the games whose source is Steam.
pub fn collect_steam_only_object_ids(games: &[Value]) -> Vec<String> {
    games
        .iter()
        .filter(|g| text(g, "source") == Some("steam"))
        .filter_map(|g| text(g, "objectId").map(str::to_string))
        .collect()
}

// ---- Epic ---------------------------------------------------------------

/// The settings key for an Epic error code.
pub fn epic_error_key(error: &str) -> &'static str {
    match error {
        "hydra-auth-required" => "epic_error_hydra_auth",
        "unsupported-platform" | "unsupported-architecture" => "epic_error_platform",
        "legendary-missing" | "legendary-unavailable" => "epic_error_legendary",
        "epic-dry-run" => "epic_error_dry_run",
        "api-unavailable" => "epic_error_api",
        "network" => "epic_error_network",
        "invalid-account-data" => "epic_error_account_data",
        "account-in-use" => "epic_error_account_in_use",
        "different-account" => "epic_error_different_account",
        "stale-connection" => "epic_error_stale_connection",
        "invalid-response" => "epic_error_response",
        "persistence-failed" => "epic_error_persistence",
        "cleanup-failed" => "epic_error_cleanup",
        "oauth-client-mismatch" => "epic_error_client",
        "operation-cancelled" | "invalid-operation" => "epic_error_cancelled",
        "operation-in-progress" => "epic_error_in_progress",
        "timeout" => "epic_error_timeout",
        "sync-active" => "epic_sync_in_progress",
        "snapshot-invalid" => "epic_sync_invalid",
        "snapshot-too-large" => "epic_sync_too_large",
        "source-permission" => "epic_sync_permission",
        "rate-limit" => "epic_sync_rate_limit",
        "merge-failed" => "epic_sync_merge_pending",
        "session-expired" => "epic_reconnect_description",
        _ => "epic_error_auth",
    }
}

/// The Epic connection as the card sees it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EpicState {
    pub hydra_logged_in: bool,
    /// availability.available / availability.reason
    pub available: bool,
    pub availability_reason: Option<String>,
    /// connection.connected
    pub connected: bool,
    pub connection_id: String,
    pub display_name: String,
    pub last_synced_at: Option<String>,
    /// "confirmed" once the API answered
    pub confirmed: bool,
    /// "ready" | "expired" | "missing" | "unavailable"
    pub session_state: String,
    /// operation.status: "" | awaiting-login | authenticating | connecting | disconnecting
    pub operation: String,
    pub error: Option<String>,
    pub sign_in_dry_run: bool,
    pub legendary_dir: Option<String>,
}

impl EpicState {
    /// The connection from GET /profile/integrations/epic.
    pub fn apply_connection(&mut self, value: &Value) {
        self.connected = flag(value, "connected");
        self.connection_id = text(value, "connectionId").unwrap_or_default().to_string();
        self.display_name = text(value, "displayName").unwrap_or_default().to_string();
        self.last_synced_at = text(value, "lastSyncedAt").map(str::to_string);
        self.confirmed = true;
        self.error = None;
    }
}

/// What the Epic card shows and allows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EpicPresentation {
    pub status_key: &'static str,
    pub tone: &'static str,
    pub requires_reconnect: bool,
    pub can_authenticate: bool,
    pub can_disconnect: bool,
}

pub fn epic_presentation(state: Option<&EpicState>, hydra_logged_in: bool) -> EpicPresentation {
    let connected = state.is_some_and(|s| s.connected);
    let busy = state.is_some_and(|s| !s.operation.is_empty());
    let requires_reconnect = connected && state.is_some_and(|s| s.session_state != "ready");
    let can_authenticate = hydra_logged_in
        && state.is_some_and(|s| {
            (s.available || s.sign_in_dry_run) && s.error.as_deref() != Some("api-unavailable")
        })
        && !busy;
    if !hydra_logged_in || state.is_some_and(|s| !s.hydra_logged_in) {
        return EpicPresentation {
            status_key: "integration_status_not_connected",
            tone: "neutral",
            requires_reconnect: false,
            can_authenticate: false,
            can_disconnect: false,
        };
    }
    let base = |status_key, tone| EpicPresentation {
        status_key,
        tone,
        requires_reconnect,
        can_authenticate,
        can_disconnect: connected && !busy,
    };
    if let Some(operation) = state
        .map(|s| s.operation.as_str())
        .filter(|o| !o.is_empty())
    {
        let key = match operation {
            "awaiting-login" => "epic_status_awaiting_login",
            "disconnecting" => "epic_status_disconnecting",
            _ => "epic_status_connecting",
        };
        return base(key, "neutral");
    }
    if state.is_some_and(|s| !s.available && !s.sign_in_dry_run && !s.connected) {
        return base("epic_status_unavailable", "warning");
    }
    if state.is_none_or(|s| !s.confirmed) {
        return base(
            if connected {
                "epic_status_unconfirmed"
            } else {
                "epic_status_unknown"
            },
            "warning",
        );
    }
    if requires_reconnect {
        base("epic_status_reconnect_required", "warning")
    } else if connected {
        base("epic_status_connected", "success")
    } else {
        base("integration_status_not_connected", "neutral")
    }
}

// ---- RetroAchievements --------------------------------------------------

pub const RETRO_ACHIEVEMENTS_INTEGRATION_ENDPOINT: &str = "/profile/integrations/retroachievements";

/// GET /profile/integrations/retroachievements
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RaStatus {
    pub connected: bool,
    pub username: String,
    /// "active" | "invalid_credentials"
    pub account_status: String,
}

impl RaStatus {
    pub fn parse(value: &Value) -> Self {
        Self {
            connected: flag(value, "connected"),
            username: text(value, "username").unwrap_or_default().to_string(),
            account_status: text(value, "retroAchievementsAccountStatus")
                .unwrap_or_default()
                .to_string(),
        }
    }
    pub fn invalid(&self) -> bool {
        self.connected && self.account_status == "invalid_credentials"
    }
}

/// The field a connect error belongs to: "password", "webApiKey" or "form".
pub fn ra_error_field(message: Option<&str>) -> &'static str {
    match message {
        Some("profile/retroachievements-invalid-password") => "password",
        Some("profile/retroachievements-invalid-web-api-key") => "webApiKey",
        _ => "form",
    }
}

/// The settings key for the connection window's error.
pub fn ra_error_key(message: Option<&str>) -> &'static str {
    match message {
        Some("profile/retroachievements-invalid-password") => "retroachievements_invalid_password",
        Some("profile/retroachievements-invalid-web-api-key") => {
            "retroachievements_invalid_web_api_key"
        }
        Some("profile/retroachievements-missing-credentials") => {
            "retroachievements_missing_credentials"
        }
        _ => "retroachievements_connect_error",
    }
}
