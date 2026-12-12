//! Emulator saves in cloud saves v2: what every emulator provider shares.
//!
//! - Identity: the `<emulator>/...` raw paths, the default variant, the
//!   environment id and the restore rules.
//! - The provider interface. The providers themselves (RetroArch, RPCS3,
//!   shadPS4) need the emulators' configuration, so they live in
//!   `hydra-emulators` and [`register`] themselves at startup; a game whose
//!   provider isn't registered isn't synced (`eligibility::is_v2_supported`).
//!   The disc-based ones (RPCS3, shadPS4) also answer the generic disc
//!   identity path (`emulator_disc_identity`).
//! - Safe restore targets ([`is_safe_restore_target`]).
//! - The checks on an emulator restore plan, among them
//!   [`block_ambiguous_targets`].
//! - The RetroArch snapshot migration: older RetroArch snapshots
//!   (`<emulator>/retroarch/<platform>/<romHash>`) read as `retroarch-v2`.
//! - The atomic groups the merge keeps together.

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock, RwLock};

use serde::Serialize;
use serde_json::Value;

pub use crate::cloud_save::manifest::types::{CloudSaveRule, CloudSaveRuleCondition};
use crate::error::Result;
use crate::model::{
    file_key, AnchorEntry, Coverage, FileIdentity, RestoreManifest, SnapshotFile, SnapshotVariant,
    StateMetadata, SyncAnchor,
};
use crate::restore_plan::{PlanAction, RestorePlan};
use crate::util::sha256_hex;

pub const RAW_PATH_PREFIX: &str = "<emulator>/";

const RETROARCH_PLATFORMS: [&str; 6] = ["nes", "snes", "n64", "gb", "gbc", "gba"];

// ---- identity ----

pub fn environment_id(base: &str, provider_key: Option<&str>) -> String {
    sha256_hex(&serde_json::to_string(&(base, provider_key)).unwrap_or_default())
}

pub fn default_variant(shop: &str, object_id: &str) -> SnapshotVariant {
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Key<'a> {
        variant_id_version: u32,
        shop: &'a str,
        object_id: &'a str,
        kind: &'a str,
    }
    let key = Key {
        variant_id_version: 1,
        shop,
        object_id,
        kind: "default",
    };
    SnapshotVariant {
        variant_id: sha256_hex(&serde_json::to_string(&key).unwrap_or_default()),
        kind: "default".into(),
        steam_id64: None,
        concrete_folder_id: None,
    }
}

pub fn is_emulator_raw_path(raw_path: &str) -> bool {
    raw_path.starts_with(RAW_PATH_PREFIX)
}

pub fn rpcs3_save_raw_path(title_id: &str, profile_id: &str) -> String {
    format!("{RAW_PATH_PREFIX}rpcs3/{title_id}/{profile_id}")
}

/// RPCS3 keeps savestates per title in its config folder.
pub fn rpcs3_savestate_raw_path(title_id: &str) -> String {
    format!("{RAW_PATH_PREFIX}rpcs3-state/{title_id}")
}

pub fn rpcs3_gamedata_raw_path(title_id: &str) -> String {
    format!("{RAW_PATH_PREFIX}rpcs3-gamedata/{title_id}")
}

/// shadPS4 keeps saves per user and save folder id
/// (`<home>/<user>/savedata/<save title id>/<save>`).
pub fn shadps4_save_raw_path(save_title_id: &str, user_id: &str) -> String {
    format!("{RAW_PATH_PREFIX}shadps4/{save_title_id}/{user_id}")
}

pub fn retroarch_save_raw_path(platform: &str, rom_hash: &str) -> String {
    format!("{RAW_PATH_PREFIX}retroarch/{platform}/{rom_hash}")
}

pub fn retroarch_game_raw_path(platform: &str) -> String {
    format!("{RAW_PATH_PREFIX}retroarch-v2/{platform}")
}

fn retroarch_platform(value: &str) -> Option<&'static str> {
    RETROARCH_PLATFORMS.into_iter().find(|p| *p == value)
}

/// The platform of a RetroArch game raw path.
pub fn parse_retroarch_game_raw_path(raw_path: &str) -> Option<&'static str> {
    retroarch_platform(raw_path.strip_prefix("<emulator>/retroarch-v2/")?)
}

pub fn retroarch_state_relative_path(state_id: &str, image: bool) -> String {
    format!("states/{state_id}.{}", if image { "png" } else { "state" })
}

fn is_hex(value: &str, len: usize, upper: bool) -> bool {
    value.len() == len
        && value.bytes().all(|b| {
            b.is_ascii_digit()
                || if upper {
                    (b'A'..=b'F').contains(&b)
                } else {
                    (b'a'..=b'f').contains(&b)
                }
        })
}

/// (state id, image)
pub fn parse_retroarch_state_relative_path(relative_path: &str) -> Option<(&str, bool)> {
    let name = relative_path.strip_prefix("states/")?;
    let (id, ext) = name.split_once('.')?;
    let image = match ext {
        "state" => false,
        "png" => true,
        _ => return None,
    };
    is_hex(id, 64, false).then_some((id, image))
}

/// `[A-Z]{4}\d{5}`
pub fn is_rpcs3_title_id(value: &str) -> bool {
    let b = value.as_bytes();
    b.len() == 9
        && b[..4].iter().all(u8::is_ascii_uppercase)
        && b[4..].iter().all(u8::is_ascii_digit)
}

/// (title id, profile id)
pub fn parse_rpcs3_save_raw_path(raw_path: &str) -> Option<(&str, &str)> {
    let rest = raw_path.strip_prefix("<emulator>/rpcs3/")?;
    let (title, profile) = rest.split_once('/')?;
    (is_rpcs3_title_id(title) && profile.len() == 8 && profile.bytes().all(|b| b.is_ascii_digit()))
        .then_some((title, profile))
}

/// The title id.
pub fn parse_rpcs3_savestate_raw_path(raw_path: &str) -> Option<&str> {
    raw_path
        .strip_prefix("<emulator>/rpcs3-state/")
        .filter(|t| is_rpcs3_title_id(t))
}

/// The title id.
pub fn parse_rpcs3_gamedata_raw_path(raw_path: &str) -> Option<&str> {
    raw_path
        .strip_prefix("<emulator>/rpcs3-gamedata/")
        .filter(|t| is_rpcs3_title_id(t))
}

/// (save title id, user id), from
/// `^<emulator>/shadps4/([A-Z]{4}\d{5})/(\d{1,10})$`.
pub fn parse_shadps4_save_raw_path(raw_path: &str) -> Option<(&str, &str)> {
    let rest = raw_path.strip_prefix("<emulator>/shadps4/")?;
    let (title, user) = rest.split_once('/')?;
    (is_rpcs3_title_id(title)
        && (1..=10).contains(&user.len())
        && user.bytes().all(|b| b.is_ascii_digit()))
    .then_some((title, user))
}

/// (platform, ROM hash)
pub fn parse_retroarch_save_raw_path(raw_path: &str) -> Option<(&'static str, &str)> {
    let rest = raw_path.strip_prefix("<emulator>/retroarch/")?;
    let (platform, hash) = rest.split_once('/')?;
    Some((retroarch_platform(platform)?, hash)).filter(|(_, h)| is_hex(h, 8, true))
}

pub fn safe_relative_segments(value: &str) -> Option<Vec<&str>> {
    if value.is_empty() || value.contains('\\') || value.starts_with('/') {
        return None;
    }
    let segments: Vec<&str> = value.split('/').collect();
    segments
        .iter()
        .all(|s| !s.is_empty() && *s != "." && *s != ".." && !s.contains('\0') && !s.contains(':'))
        .then_some(segments)
}

pub fn restore_rule(raw_path: &str, preferred_path: &str, kind: &str) -> CloudSaveRule {
    CloudSaveRule {
        rule_id: rule_id(raw_path),
        kind: kind.into(),
        raw_path: raw_path.into(),
        source: "emulator".into(),
        tags: vec!["save".into()],
        when: Vec::new(),
        preferred_path: Some(preferred_path.into()),
    }
}

/// The SHA-256 of the JSON array `["emulator", raw_path]`.
pub fn rule_id(raw_path: &str) -> String {
    sha256_hex(&serde_json::to_string(&["emulator", raw_path]).unwrap_or_default())
}

/// The same key as [`FileIdentity::file_key`].
pub fn save_file_key(file: &impl FileIdentity) -> String {
    file.file_key()
}

// ---- providers ----

/// A file a provider found (always `confidence: "exact"`, the default user
/// segment).
#[derive(Clone, Debug, PartialEq)]
pub struct DiscoveredFile {
    pub variant_id: String,
    pub rule_id: String,
    pub raw_path: String,
    pub absolute_path: String,
    pub relative_path: String,
    pub environment_id: String,
    pub root_id: String,
    pub concrete_path: String,
    pub provenance: Vec<String>,
    pub state_metadata: Option<StateMetadata>,
    /// The concrete user segment (RPCS3 savedata: the profile folder); `None`
    /// is `"__default__"`.
    pub concrete_user_segment: Option<String>,
}

/// What a provider found: the files and the coverage.
#[derive(Clone, Debug, Default)]
pub struct Discovery {
    pub files: Vec<DiscoveredFile>,
    pub coverage: Vec<Coverage>,
    pub revision: String,
}

/// An emulator save provider, plus the provider-specific steps the services
/// run (the runtime check, the RetroArch sync layout, the RetroArch
/// migration's bindings).
pub trait Provider: Send + Sync {
    /// "retroarch" | "rpcs3" | "shadps4"
    fn kind(&self) -> &'static str;
    /// The emulator's executable (the path context's executable path).
    fn executable_path(&self) -> Option<String>;
    /// The emulator's part of the environment id.
    fn environment_key(&self, game: &Value) -> String;
    /// Finds the game's save files. `savedata_title_ids`: the disc-based
    /// emulators' titles the caller already resolved (`None`: the provider
    /// resolves them).
    fn discover(
        &self,
        game: &Value,
        environment_id: &str,
        variant_id: &str,
        remote_files: &[SnapshotFile],
        savedata_title_ids: Option<&[String]>,
    ) -> Discovery;
    /// The restore rules, keyed by [`save_file_key`].
    fn restore_rules(
        &self,
        game: &Value,
        files: &[SnapshotFile],
        savedata_title_ids: Option<&[String]>,
    ) -> HashMap<String, CloudSaveRule>;
    /// Called once a restore has applied `actions`.
    fn after_restore(&self, _game: &Value, _actions: &[PlanAction]) {}
    /// Whether a file is one of the game's own save files (custom paths only
    /// keep these).
    fn is_game_save_file(
        &self,
        game: &Value,
        savedata_title_ids: Option<&[String]>,
    ) -> Box<dyn Fn(&Path) -> bool + Send + Sync>;
    /// Manual files allowed beyond the save file filter (N64 Transfer Pak
    /// saves).
    fn is_extra_manual_file(&self, _game: &Value, _path: &Path) -> bool {
        false
    }
    /// The provider's part of the runtime check before a sync
    /// (`sync::assert_runtime_available`).
    fn assert_runtime_available(&self, game: &Value) -> Result<()>;
    /// Prepares the save layout before a sync or a conflict resolution.
    fn prepare_sync_layout(&self, _game: &Value) -> Result<()> {
        Ok(())
    }
    /// RetroArch: the raw path of the selected legacy battery file.
    fn selected_legacy_battery_raw_path(&self, _game: &Value) -> Option<String> {
        None
    }
    /// RetroArch: seeds the bindings from a legacy anchor.
    fn seed_from_legacy_anchor(
        &self,
        _game: &Value,
        _anchor: &SyncAnchor,
        _state_id_by_legacy_key: &HashMap<String, String>,
    ) {
    }
    /// RetroArch: whether the active ROM has a Transfer Pak companion
    /// (`None`: the locations didn't resolve).
    fn active_has_transfer_pak(&self, _game: &Value) -> Option<bool> {
        None
    }
    /// A disc-based emulator's disc identity check: every disc boots as a title
    /// the catalogue lists (else `cloud_save_<provider>_disc_*`), and what the
    /// snapshot files are checked against (`None`: no identity check).
    fn assert_disc_identity(
        &self,
        _game: &Value,
    ) -> Result<Option<crate::emulator_disc_identity::SaveIdentity>> {
        Ok(None)
    }
    /// A disc-based emulator's disc identity status.
    fn disc_identity_status(
        &self,
        _game: &Value,
    ) -> Option<crate::emulator_disc_identity::DiscIdentityStatus> {
        None
    }
    /// A disc-based emulator's savedata title ids.
    fn savedata_title_ids(&self, _game: &Value) -> Option<Vec<String>> {
        None
    }
    /// A disc-based emulator's save location (RPCS3's config root, shadPS4's
    /// data folder).
    fn save_location_status(&self) -> Option<crate::emulator_disc_identity::SaveLocationStatus> {
        None
    }
    /// The folder the emulator is configured to use for a raw path's saves or
    /// states.
    fn expected_destination(
        &self,
        _game: &Value,
        _raw_path: &str,
        _kind: &str,
        _relative_path: Option<&str>,
    ) -> Option<PathBuf> {
        None
    }
    /// RetroArch: sets the file names the emulator uses for the local and the
    /// cloud files.
    fn set_display_names(
        &self,
        _game: &Value,
        _local: &mut [crate::model::V2File],
        _remote: &mut [crate::model::V2File],
    ) {
    }
}

fn providers() -> &'static RwLock<HashMap<&'static str, Arc<dyn Provider>>> {
    static PROVIDERS: OnceLock<RwLock<HashMap<&'static str, Arc<dyn Provider>>>> = OnceLock::new();
    PROVIDERS.get_or_init(Default::default)
}

/// Makes a provider available (hydra-emulators at startup).
pub fn register(provider: Arc<dyn Provider>) {
    providers()
        .write()
        .unwrap_or_else(|e| e.into_inner())
        .insert(provider.kind(), provider);
}

/// The provider registered for an emulator kind.
pub fn provider(kind: &str) -> Option<Arc<dyn Provider>> {
    providers()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .get(kind)
        .cloned()
}

pub fn is_registered(kind: &str) -> bool {
    providers()
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .contains_key(kind)
}

fn game_field<'a>(game: &'a Value, key: &str) -> Option<&'a str> {
    game.get(key).and_then(Value::as_str)
}

/// The provider kind of a game record.
pub fn provider_kind(game: Option<&Value>) -> Option<&'static str> {
    let game = game?;
    crate::eligibility::emulator_provider(game_field(game, "shop")?, game_field(game, "platform"))
}

/// The registered provider of a game record.
pub fn provider_for(game: Option<&Value>) -> Option<Arc<dyn Provider>> {
    provider(provider_kind(game)?)
}

pub fn discover(
    provider: &dyn Provider,
    game: &Value,
    environment_id: &str,
    remote_files: &[SnapshotFile],
    savedata_title_ids: Option<&[String]>,
) -> (SnapshotVariant, Discovery) {
    let variant = default_variant(
        game_field(game, "shop").unwrap_or_default(),
        game_field(game, "objectId").unwrap_or_default(),
    );
    let discovery = provider.discover(
        game,
        environment_id,
        &variant.variant_id,
        remote_files,
        savedata_title_ids,
    );
    (variant, discovery)
}

pub fn restore_rules(
    game: Option<&Value>,
    files: &[SnapshotFile],
    savedata_title_ids: Option<&[String]>,
) -> HashMap<String, CloudSaveRule> {
    match (provider_for(game), game) {
        (Some(provider), Some(game)) if !files.is_empty() => {
            provider.restore_rules(game, files, savedata_title_ids)
        }
        _ => HashMap::new(),
    }
}

/// `root/segments...` stays inside `root` and nothing on the way is a link
/// (or can't be read).
pub fn is_safe_restore_target(root: &Path, segments: &[&str]) -> bool {
    let target = resolve(&segments.iter().fold(root.to_path_buf(), |p, s| p.join(s)));
    let resolved_root = resolve(root);
    if !target.starts_with(&resolved_root) || target == resolved_root {
        return false;
    }
    let mut current = root.to_path_buf();
    for segment in segments {
        current.push(segment);
        match std::fs::symlink_metadata(&current) {
            Ok(meta) if meta.file_type().is_symlink() => return false,
            Ok(_) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return false,
        }
    }
    true
}

pub fn finalize_restore(game: Option<&Value>, actions: &[PlanAction]) {
    if let (Some(provider), Some(game)) = (provider_for(game), game) {
        if !actions.is_empty() {
            provider.after_restore(game, actions);
        }
    }
}

/// A coverage record a provider reports for one of its roots.
pub fn root_coverage(
    raw_path: &str,
    variant_id: &str,
    complete: bool,
    partial_code: &str,
) -> Coverage {
    Coverage {
        candidate_id: sha256_hex(raw_path),
        rule_id: rule_id(raw_path),
        variant_id: Some(variant_id.into()),
        raw_path: Some(raw_path.into()),
        relative_path: None,
        selected_root: true,
        authority: "exact".into(),
        outcome: if complete { "scanned" } else { "partial" }.into(),
        enumerated_completely: complete,
        warning_codes: if complete {
            Vec::new()
        } else {
            vec![partial_code.into()]
        },
    }
}

// ---- restore plans ----

/// `path.resolve` without touching the disk: `.` and `..` folded.
pub fn resolve(path: &Path) -> PathBuf {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().unwrap_or_default().join(path)
    };
    let mut out = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::ParentDir => {
                out.pop();
            }
            Component::CurDir => {}
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// `fs.realpath` without Windows' `\\?\` prefix.
pub fn real_path(path: &Path) -> Option<PathBuf> {
    let canonical = std::fs::canonicalize(path).ok()?;
    #[cfg(windows)]
    {
        let text = canonical.to_string_lossy();
        if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
            return Some(PathBuf::from(format!(r"\\{rest}")));
        }
        if let Some(rest) = text.strip_prefix(r"\\?\") {
            return Some(PathBuf::from(rest));
        }
    }
    Some(canonical)
}

pub fn canonical_target_key(target: &Path, case_sensitive: bool) -> String {
    let mut existing = resolve(target);
    let mut missing: Vec<std::ffi::OsString> = Vec::new();
    while !existing.exists() {
        let Some(parent) = existing.parent().map(Path::to_path_buf) else {
            break;
        };
        if parent == existing {
            break;
        }
        if let Some(name) = existing.file_name() {
            missing.insert(0, name.to_os_string());
        }
        existing = parent;
    }
    let mut canonical = real_path(&existing).unwrap_or(existing);
    for name in missing {
        canonical.push(name);
    }
    let normalized = canonical.to_string_lossy().replace('\\', "/");
    if case_sensitive {
        normalized
    } else {
        normalized.to_lowercase()
    }
}

pub fn block_ambiguous_targets(plan: RestorePlan, case_sensitive: bool) -> RestorePlan {
    let keys: Vec<String> = plan
        .actions
        .iter()
        .map(|a| canonical_target_key(Path::new(&a.target_path), case_sensitive))
        .collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for key in &keys {
        *counts.entry(key.as_str()).or_default() += 1;
    }
    let mut out = RestorePlan {
        actions: Vec::new(),
        blocked: plan.blocked.clone(),
        deferred: plan.deferred.clone(),
    };
    for (action, key) in plan.actions.iter().zip(&keys) {
        if counts[key.as_str()] == 1 {
            out.actions.push(action.clone());
        } else {
            out.blocked
                .push((action.file.clone(), "blocked-target-ambiguous".into()));
        }
    }
    out
}

fn within(root: &Path, candidate: &Path) -> bool {
    candidate != root && candidate.starts_with(root)
}

fn restore_base_for_root(root: &Path, raw_path: &str) -> PathBuf {
    let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().into_owned());
    if let Some((_, profile)) = parse_rpcs3_save_raw_path(raw_path) {
        if name(root).as_deref() == Some("savedata")
            && root.parent().and_then(name).as_deref() == Some(profile)
        {
            if let Some(base) = root.parent().and_then(Path::parent) {
                return base.to_path_buf();
            }
        }
    }
    if parse_rpcs3_gamedata_raw_path(raw_path).is_some() && name(root).as_deref() == Some("game") {
        if let Some(base) = root.parent() {
            return base.to_path_buf();
        }
    }
    // `<home>/<user>/savedata/<save title id>`: the base is the home folder
    if let Some((title, user)) = parse_shadps4_save_raw_path(raw_path) {
        let savedata = root.parent();
        let user_root = savedata.and_then(Path::parent);
        if name(root).as_deref() == Some(title)
            && savedata.and_then(name).as_deref() == Some("savedata")
            && user_root.and_then(name).as_deref() == Some(user)
        {
            if let Some(home) = user_root.and_then(Path::parent) {
                return home.to_path_buf();
            }
        }
    }
    root.to_path_buf()
}

#[cfg(unix)]
fn device(meta: &std::fs::Metadata) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(meta.dev())
}

// No stable volume id on Windows: the canonical base check stands in.
#[cfg(not(unix))]
fn device(_meta: &std::fs::Metadata) -> Option<u64> {
    None
}

fn unicode_nfc(value: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    value.nfc().collect()
}

/// Inside its root, under a base that is a real folder on the same device,
/// no links on the way, the target a file if it exists.
fn target_path_is_safe(action: &PlanAction, home: &str, platform: &str) -> bool {
    let root_raw = Path::new(&action.restore_root_path);
    let target_raw = Path::new(&action.target_path);
    if !root_raw.is_absolute() || !target_raw.is_absolute() {
        return false;
    }
    let root = resolve(root_raw);
    let target = resolve(target_raw);
    if !within(&root, &target) {
        return false;
    }
    let home = resolve(Path::new(home));
    let is_home_target = root == home || within(&home, &root);
    let base = if is_home_target {
        home
    } else {
        restore_base_for_root(&root, &action.file.raw_path)
    };
    let Ok(base_meta) = std::fs::symlink_metadata(&base) else {
        return false;
    };
    if !base_meta.is_dir() || base_meta.file_type().is_symlink() {
        return false;
    }
    let Some(canonical) = real_path(&base) else {
        return false;
    };
    let canonical = unicode_nfc(&canonical.to_string_lossy());
    let configured = unicode_nfc(&base.to_string_lossy());
    let same = if platform == "linux" {
        canonical == configured
    } else {
        canonical.to_lowercase() == configured.to_lowercase()
    };
    if !same {
        return false;
    }
    let Ok(relative) = target.strip_prefix(&base) else {
        return false;
    };
    let base_device = device(&base_meta);
    let mut current = base.clone();
    let mut missing = false;
    for segment in relative.components() {
        current.push(segment.as_os_str());
        if missing {
            continue;
        }
        // Only a missing path (ENOENT) is missing; any other failure blocks
        // the restore.
        let meta = match std::fs::symlink_metadata(&current) {
            Ok(meta) => meta,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                missing = true;
                continue;
            }
            Err(_) => return false,
        };
        if meta.file_type().is_symlink() || device(&meta) != base_device {
            return false;
        }
        let ok = if current == target {
            meta.is_file()
        } else {
            meta.is_dir()
        };
        if !ok {
            return false;
        }
    }
    true
}

/// An emulator target that isn't safe is blocked
/// ("blocked-emulator-destination-unavailable").
pub fn filter_unsafe_targets(plan: RestorePlan, home: &str, platform: &str) -> RestorePlan {
    let mut out = RestorePlan {
        actions: Vec::new(),
        blocked: plan.blocked,
        deferred: plan.deferred,
    };
    for action in plan.actions {
        if !is_emulator_raw_path(&action.file.raw_path)
            || target_path_is_safe(&action, home, platform)
        {
            out.actions.push(action);
        } else {
            out.blocked.push((
                action.file,
                "blocked-emulator-destination-unavailable".into(),
            ));
        }
    }
    out
}

pub fn assert_plan_unchanged(before: &RestorePlan, after: &RestorePlan) -> Result<()> {
    fn signature(plan: &RestorePlan) -> String {
        let mut actions: Vec<(
            String,
            String,
            String,
            String,
            Option<(String, u64, String)>,
        )> = plan
            .actions
            .iter()
            .map(|a| {
                (
                    a.file.file_key(),
                    a.target_path.clone(),
                    a.restore_root_path.clone(),
                    a.action.clone(),
                    a.observed.clone(),
                )
            })
            .collect();
        actions.sort_by(|a, b| a.0.cmp(&b.0));
        let list = |items: &[(SnapshotFile, String)]| {
            let mut out: Vec<(String, String)> = items
                .iter()
                .map(|(f, r)| (f.file_key(), r.clone()))
                .collect();
            out.sort();
            out
        };
        serde_json::to_string(&(actions, list(&plan.blocked), list(&plan.deferred)))
            .unwrap_or_default()
    }
    if signature(before) != signature(after) {
        return Err("cloud_save_restore_destination_changed".into());
    }
    Ok(())
}

// ---- RetroArch snapshot migration ----

fn is_state_slot(relative_path: &str) -> bool {
    let Some(suffix) = relative_path.strip_prefix("state.state") else {
        return false;
    };
    suffix.is_empty() || suffix == ".auto" || suffix.bytes().all(|b| b.is_ascii_digit())
}

/// `/^state\.state(?:\d+|\.auto)?$/`
pub fn is_retroarch_state_name(relative_path: &str) -> bool {
    is_state_slot(relative_path)
}

/// `/^state\.state(?:\d+|\.auto)?(?:\.png)?$/`
pub fn is_retroarch_state_or_image_name(relative_path: &str) -> bool {
    is_state_slot(relative_path.strip_suffix(".png").unwrap_or(relative_path))
}

pub fn is_retroarch_battery_relative_path(relative_path: &str) -> bool {
    matches!(
        relative_path.strip_prefix("battery."),
        Some("srm" | "rtc" | "eep" | "sra" | "fla" | "mpk" | "sav")
    ) || relative_path == "transfer-pak.sav"
}

pub fn is_retroarch_archived_battery(file: &impl FileIdentity) -> bool {
    if parse_retroarch_game_raw_path(file.raw_path()).is_none() {
        return false;
    }
    let Some(name) = file.relative_path().strip_prefix("archive/battery/") else {
        return false;
    };
    let (hash, ext) = name.split_at(name.len().min(8));
    is_hex(hash, 8, true)
        && matches!(
            ext,
            ".srm" | ".rtc" | ".eep" | ".sra" | ".fla" | ".mpk" | ".sav" | ".transfer-pak.sav"
        )
}

pub fn legacy_state_id(shop: &str, object_id: &str, raw_path: &str, relative_path: &str) -> String {
    sha256_hex(
        &serde_json::to_string(&[
            "retroarch-legacy-state",
            shop,
            object_id,
            raw_path,
            relative_path,
        ])
        .unwrap_or_default(),
    )
}

pub fn remote_state_id(shop: &str, object_id: &str, file: &impl FileIdentity) -> Option<String> {
    if parse_retroarch_game_raw_path(file.raw_path()).is_some() {
        return parse_retroarch_state_relative_path(file.relative_path())
            .map(|(id, _)| id.to_string());
    }
    if parse_retroarch_save_raw_path(file.raw_path()).is_some()
        && is_retroarch_state_or_image_name(file.relative_path())
    {
        let relative = file.relative_path();
        return Some(legacy_state_id(
            shop,
            object_id,
            file.raw_path(),
            relative.strip_suffix(".png").unwrap_or(relative),
        ));
    }
    None
}

/// (raw path, relative path)
fn archived_battery_identity(raw_path: &str, relative_path: &str) -> Option<(String, String)> {
    let (platform, hash) = parse_retroarch_save_raw_path(raw_path)?;
    let suffix = if relative_path == "transfer-pak.sav" {
        ".transfer-pak.sav".to_string()
    } else {
        relative_path
            .strip_prefix("battery")
            .unwrap_or(relative_path)
            .to_string()
    };
    Some((
        retroarch_game_raw_path(platform),
        format!("archive/battery/{hash}{suffix}"),
    ))
}

/// The migrated identity and the state id the migration picked: the new
/// (raw path, relative path), or `None` when it isn't a legacy file.
fn migrate_identity(
    shop: &str,
    object_id: &str,
    variant_id: &str,
    raw_path: &str,
    relative_path: &str,
    selected_battery: Option<&str>,
    state_id_by_legacy_key: &HashMap<String, String>,
) -> Option<(String, String)> {
    let (platform, _) = parse_retroarch_save_raw_path(raw_path)?;
    if selected_battery.is_some_and(|s| s != raw_path)
        && is_retroarch_battery_relative_path(relative_path)
    {
        return archived_battery_identity(raw_path, relative_path);
    }
    let new_raw = retroarch_game_raw_path(platform);
    if !is_retroarch_state_or_image_name(relative_path) {
        return Some((new_raw, relative_path.to_string()));
    }
    let image = relative_path.ends_with(".png");
    let state = relative_path.strip_suffix(".png").unwrap_or(relative_path);
    let id = state_id_by_legacy_key
        .get(&file_key(variant_id, raw_path, state))
        .cloned()
        .unwrap_or_else(|| legacy_state_id(shop, object_id, raw_path, state));
    Some((new_raw, retroarch_state_relative_path(&id, image)))
}

/// The result of [`migrate_manifest`].
#[derive(Clone, Debug)]
pub struct Migration {
    pub manifest: RestoreManifest,
    /// The original file of each migrated entry id (downloads use it).
    pub source_by_entry_id: HashMap<String, SnapshotFile>,
    pub conflict_count: usize,
    pub state_id_by_legacy_key: HashMap<String, String>,
    pub selected_battery_raw_path: Option<String>,
    pub changed: bool,
}

pub fn migrate_manifest(
    shop: &str,
    object_id: &str,
    manifest: &RestoreManifest,
    selected_legacy_battery_raw_path: Option<&str>,
) -> Migration {
    let selected = selected_legacy_battery_raw_path
        .filter(|selected| {
            manifest.files.iter().any(|f| {
                f.raw_path == *selected && is_retroarch_battery_relative_path(&f.relative_path)
            })
        })
        .map(str::to_string);
    let mut sorted: Vec<&SnapshotFile> = manifest.files.iter().collect();
    sorted.sort_by_key(|f| f.file_key());
    let mut state_id_by_hash: HashMap<&str, String> = HashMap::new();
    let mut state_id_by_legacy_key: HashMap<String, String> = HashMap::new();
    for file in sorted {
        if parse_retroarch_save_raw_path(&file.raw_path).is_none()
            || !is_retroarch_state_name(&file.relative_path)
        {
            continue;
        }
        let id = state_id_by_hash
            .get(file.hash.as_str())
            .cloned()
            .unwrap_or_else(|| {
                legacy_state_id(shop, object_id, &file.raw_path, &file.relative_path)
            });
        state_id_by_hash.insert(&file.hash, id.clone());
        state_id_by_legacy_key.insert(file.file_key(), id);
    }
    let migrated: Vec<SnapshotFile> = manifest
        .files
        .iter()
        .map(|file| {
            match migrate_identity(
                shop,
                object_id,
                &file.variant_id,
                &file.raw_path,
                &file.relative_path,
                selected.as_deref(),
                &state_id_by_legacy_key,
            ) {
                Some((raw_path, relative_path)) => SnapshotFile {
                    raw_path,
                    relative_path,
                    ..file.clone()
                },
                None => file.clone(),
            }
        })
        .collect();
    // The first of each identity wins; different bytes (but a state's
    // picture) are conflicts.
    let mut index_by_key: HashMap<String, usize> = HashMap::new();
    let mut files: Vec<SnapshotFile> = Vec::new();
    let mut source_by_entry_id = HashMap::new();
    let mut conflict_count = 0;
    for (index, file) in migrated.iter().enumerate() {
        let key = file.file_key();
        match index_by_key.get(&key) {
            None => {
                index_by_key.insert(key.clone(), files.len());
                files.push(file.clone());
                source_by_entry_id.insert(key, manifest.files[index].clone());
            }
            Some(&known) => {
                let known = &files[known];
                if (known.hash != file.hash || known.size_bytes != file.size_bytes)
                    && !file.relative_path.ends_with(".png")
                {
                    conflict_count += 1;
                }
            }
        }
    }
    let changed = migrated
        .iter()
        .zip(&manifest.files)
        .any(|(m, o)| m.raw_path != o.raw_path || m.relative_path != o.relative_path);
    Migration {
        manifest: RestoreManifest {
            files,
            ..manifest.clone()
        },
        source_by_entry_id,
        conflict_count,
        state_id_by_legacy_key,
        selected_battery_raw_path: selected,
        changed,
    }
}

pub fn assert_restore_selection_unchanged(expected: &Migration, current: &Migration) -> Result<()> {
    if current.conflict_count > 0
        || expected.selected_battery_raw_path != current.selected_battery_raw_path
    {
        return Err("cloud_save_restore_destination_changed".into());
    }
    Ok(())
}

pub fn migrate_anchor(
    shop: &str,
    object_id: &str,
    anchor: Option<&SyncAnchor>,
    environment_id: &str,
    selected_legacy_battery_raw_path: Option<&str>,
    state_id_by_legacy_key: &HashMap<String, String>,
) -> Option<SyncAnchor> {
    let anchor = anchor?;
    let migrate = |variant: &str, raw: &str, relative: &str| -> (String, String) {
        migrate_identity(
            shop,
            object_id,
            variant,
            raw,
            relative,
            selected_legacy_battery_raw_path,
            state_id_by_legacy_key,
        )
        .unwrap_or_else(|| (raw.to_string(), relative.to_string()))
    };
    let mut entries: Vec<AnchorEntry> = Vec::new();
    let mut index_by_key: HashMap<String, usize> = HashMap::new();
    for entry in &anchor.entries {
        let (raw_path, relative_path) =
            migrate(&entry.variant_id, &entry.raw_path, &entry.relative_path);
        let migrated = AnchorEntry {
            raw_path,
            relative_path,
            ..entry.clone()
        };
        let key = migrated.file_key();
        match index_by_key.get(&key) {
            // new Map(entries): the last value wins, the first position stays.
            Some(&index) => entries[index] = migrated,
            None => {
                index_by_key.insert(key, entries.len());
                entries.push(migrated);
            }
        }
    }
    let unresolved = anchor
        .unresolved_remote_entry_ids
        .iter()
        .map(
            |id| match serde_json::from_str::<(String, String, String)>(id) {
                Ok((variant, raw, relative)) => {
                    let (raw, relative) = migrate(&variant, &raw, &relative);
                    file_key(&variant, &raw, &relative)
                }
                Err(_) => id.clone(),
            },
        )
        .collect();
    Some(SyncAnchor {
        environment_id: environment_id.to_string(),
        entries,
        unresolved_remote_entry_ids: unresolved,
        ..anchor.clone()
    })
}

/// The entry ids the analysis keeps without asking: RetroArch's legacy
/// extra battery files missing locally.
pub fn legacy_extra_battery_ids(files: &[SnapshotFile]) -> HashSet<String> {
    files
        .iter()
        .filter(|f| {
            parse_retroarch_save_raw_path(&f.raw_path).is_some()
                && matches!(
                    f.relative_path.strip_prefix("battery."),
                    Some("sav" | "eep" | "sra" | "fla" | "mpk")
                )
        })
        .map(|f| f.file_key())
        .collect()
}

// ---- merge groups ----

/// An RPCS3 slot or gamedata folder, or a shadPS4 save folder, goes as a
/// whole.
fn emulator_slot_key(variant_id: &str, raw_path: &str, relative_path: &str) -> Option<String> {
    if parse_rpcs3_save_raw_path(raw_path).is_none()
        && parse_rpcs3_gamedata_raw_path(raw_path).is_none()
        && parse_shadps4_save_raw_path(raw_path).is_none()
    {
        return None;
    }
    let mut parts = relative_path.split('/');
    let slot = parts.next().filter(|s| !s.is_empty())?;
    parts.next().filter(|s| !s.is_empty())?;
    serde_json::to_string(&[variant_id, raw_path, slot]).ok()
}

pub fn retroarch_group_key(
    variant_id: &str,
    raw_path: &str,
    relative_path: &str,
) -> Option<String> {
    parse_retroarch_game_raw_path(raw_path)?;
    if let Some((id, _)) = parse_retroarch_state_relative_path(relative_path) {
        return serde_json::to_string(&[variant_id, raw_path, "state", id]).ok();
    }
    if is_retroarch_battery_relative_path(relative_path) {
        return serde_json::to_string(&[variant_id, raw_path, "battery"]).ok();
    }
    None
}

/// The group of files that are restored or uploaded together.
pub fn atomic_group_key(variant_id: &str, raw_path: &str, relative_path: &str) -> Option<String> {
    emulator_slot_key(variant_id, raw_path, relative_path)
        .or_else(|| retroarch_group_key(variant_id, raw_path, relative_path))
}
