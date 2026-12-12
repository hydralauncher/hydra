//! Emulator save destinations: the bindings, their store, the emulator half
//! of the file browser's details, and selecting or removing a destination.
//!
//! When a cloud snapshot holds emulator saves Hydra can't restore on its own
//! (no safe automatic target), the file browser asks the user to confirm the
//! folder the emulator is configured to use. The confirmation is a binding
//! per user, game, machine, raw path and kind (save or state) that records
//! the folder's identity (canonical path, device and inode), so a moved or
//! replaced folder no longer counts as bound.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::analyze::{self, AnalyzeOptions};
use crate::ctx::Ctx;
use crate::emulator::{
    parse_retroarch_save_raw_path, parse_rpcs3_gamedata_raw_path, parse_rpcs3_save_raw_path,
    parse_rpcs3_savestate_raw_path, parse_shadps4_save_raw_path, real_path, resolve,
};
use crate::error::{fail, Result};
use crate::merge::Direction;
use crate::model::{FileIdentity, GameId, SnapshotFile};

/// The destination kinds.
pub const SAVE: &str = "save";
pub const STATE: &str = "state";

/// `/^state\.state(?:\d+|\.auto)?(?:\.png)?$/`
fn is_legacy_state_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("state.state") else {
        return false;
    };
    let rest = rest.strip_suffix(".png").unwrap_or(rest);
    rest.is_empty() || rest == ".auto" || rest.bytes().all(|b| b.is_ascii_digit())
}

pub fn kind_for_file(raw_path: &str, relative_path: &str) -> Option<&'static str> {
    if parse_retroarch_save_raw_path(raw_path).is_some() {
        if is_legacy_state_name(relative_path) {
            return Some(STATE);
        }
        let battery = relative_path.strip_prefix("battery.").is_some_and(|ext| {
            matches!(ext, "srm" | "rtc" | "eep" | "sra" | "fla" | "mpk" | "sav")
        });
        return battery.then_some(SAVE);
    }
    if parse_rpcs3_savestate_raw_path(raw_path).is_some() {
        return Some(STATE);
    }
    if parse_rpcs3_save_raw_path(raw_path).is_some()
        || parse_rpcs3_gamedata_raw_path(raw_path).is_some()
        || parse_shadps4_save_raw_path(raw_path).is_some()
    {
        return Some(SAVE);
    }
    None
}

/// One entry of the file details' `emulatorDestinations`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Destination {
    pub raw_path: String,
    /// save | state
    pub kind: String,
    pub path_hint: Option<String>,
    pub selected_path: Option<String>,
    pub file_count: u64,
    /// pending | bound | unavailable
    pub status: String,
}

/// One group of [`group`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub raw_path: String,
    pub kind: &'static str,
    pub relative_path: String,
    pub file_count: u64,
    pub needs_destination: bool,
}

/// The remote files per (raw path, kind); a group needs a destination when
/// one of its files waits to be restored without a safe automatic target.
pub fn group(
    files: &[SnapshotFile],
    pending: &HashSet<String>,
    automatic: &HashSet<String>,
) -> Vec<Group> {
    let mut order: Vec<(String, &'static str)> = Vec::new();
    let mut groups: BTreeMap<(String, &'static str), Group> = BTreeMap::new();
    for file in files {
        let Some(kind) = kind_for_file(&file.raw_path, &file.relative_path) else {
            continue;
        };
        let key = (file.raw_path.clone(), kind);
        let group = groups.entry(key.clone()).or_insert_with(|| {
            order.push(key.clone());
            Group {
                raw_path: file.raw_path.clone(),
                kind,
                relative_path: file.relative_path.clone(),
                file_count: 0,
                needs_destination: false,
            }
        });
        group.file_count += 1;
        let id = file.file_key();
        group.needs_destination |= pending.contains(&id) && !automatic.contains(&id);
    }
    order
        .into_iter()
        .filter_map(|key| groups.remove(&key))
        .collect()
}

/// The device and inode (Windows: the volume serial number and the file
/// index).
pub fn device_and_inode(path: &Path) -> Option<(u64, u64)> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = std::fs::symlink_metadata(path).ok()?;
        Some((meta.dev(), meta.ino()))
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::Storage::FileSystem::{
            CreateFileW, GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE,
            FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
        };
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        // SAFETY: a null-terminated path; the handle is closed below.
        unsafe {
            let handle = CreateFileW(
                wide.as_ptr(),
                0,
                FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
                std::ptr::null_mut(),
            );
            if handle == INVALID_HANDLE_VALUE {
                return None;
            }
            let mut info: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
            let ok = GetFileInformationByHandle(handle, &mut info) != 0;
            CloseHandle(handle);
            ok.then(|| {
                (
                    info.dwVolumeSerialNumber as u64,
                    ((info.nFileIndexHigh as u64) << 32) | info.nFileIndexLow as u64,
                )
            })
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = path;
        None
    }
}

/// An absolute, real folder (no link).
pub fn is_safe_existing(root: &Path) -> bool {
    root.is_absolute()
        && std::fs::symlink_metadata(root).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink())
        && real_path(root).is_some()
}

pub fn is_same_existing(selected: &Path, configured: &Path) -> bool {
    if !is_safe_existing(selected) || !is_safe_existing(configured) {
        return false;
    }
    real_path(selected) == real_path(configured)
        && device_and_inode(selected).is_some()
        && device_and_inode(selected) == device_and_inode(configured)
}

/// The stored binding (`cloud-save-emulator-destinations`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Binding {
    pub path: String,
    pub canonical_path: String,
    pub device: u64,
    pub inode: u64,
    pub sample_relative_path: String,
}

pub fn is_current_binding(
    binding: &Binding,
    configured_root: Option<&str>,
    restore_root: &str,
) -> bool {
    let Some(configured) = configured_root else {
        return false;
    };
    if configured != binding.path
        || resolve(Path::new(restore_root)) != Path::new(configured)
        || !is_safe_existing(Path::new(configured))
    {
        return false;
    }
    real_path(Path::new(configured)).as_deref() == Some(Path::new(&binding.canonical_path))
        && device_and_inode(Path::new(configured)) == Some((binding.device, binding.inode))
}

fn binding_key(ctx: &Ctx, game: &Value, raw_path: &str, kind: &str) -> Result<String> {
    let user = ctx
        .user_id()
        .map_err(|_| crate::Error::new("cloud_save_user_required"))?;
    let field = |k| game.get(k).and_then(Value::as_str).unwrap_or_default();
    Ok(serde_json::to_string(&[
        user.as_str(),
        field("shop"),
        field("objectId"),
        crate::util::hostname().unwrap_or_default().as_str(),
        raw_path,
        kind,
    ])
    .unwrap_or_default())
}

fn binding_record(ctx: &Ctx, game: &Value, raw_path: &str, kind: &str) -> Option<Binding> {
    let key = binding_key(ctx, game, raw_path, kind).ok()?;
    let binding: Binding = ctx
        .db
        .get_in(hydra_db::keys::CLOUD_SAVE_EMULATOR_DESTINATIONS, &key)?;
    (Path::new(&binding.path).is_absolute() && Path::new(&binding.canonical_path).is_absolute())
        .then_some(binding)
}

pub fn binding_path(ctx: &Ctx, game: &Value, raw_path: &str, kind: &str) -> Option<String> {
    binding_record(ctx, game, raw_path, kind).map(|b| b.path)
}

/// The folder the emulator is configured to use for these files (the
/// provider's).
pub fn expected(
    game: &Value,
    raw_path: &str,
    kind: &str,
    relative_path: Option<&str>,
) -> Option<PathBuf> {
    let provider = crate::emulator::provider_for(Some(game))?;
    provider
        .expected_destination(game, raw_path, kind, relative_path)
        .map(|p| resolve(&p))
}

pub fn register(
    ctx: &Ctx,
    game: &Value,
    raw_path: &str,
    kind: &str,
    selected: &Path,
    relative_path: Option<&str>,
) -> Result<()> {
    if kind != SAVE && kind != STATE {
        return fail("cloud_save_emulator_destination_invalid");
    }
    let Some(expected) = expected(game, raw_path, kind, relative_path) else {
        return fail("cloud_save_emulator_destination_config_unavailable");
    };
    if !is_same_existing(selected, &expected) {
        return fail("cloud_save_emulator_destination_config_mismatch");
    }
    let (device, inode) = device_and_inode(&expected)
        .ok_or_else(|| crate::Error::new("cloud_save_emulator_destination_config_mismatch"))?;
    let binding = Binding {
        path: expected.to_string_lossy().into_owned(),
        canonical_path: real_path(&expected)
            .unwrap_or_else(|| expected.clone())
            .to_string_lossy()
            .into_owned(),
        device,
        inode,
        sample_relative_path: relative_path.unwrap_or_default().to_string(),
    };
    let key = binding_key(ctx, game, raw_path, kind)?;
    Ok(ctx.db.put_in(
        hydra_db::keys::CLOUD_SAVE_EMULATOR_DESTINATIONS,
        &key,
        &binding,
    )?)
}

pub fn remove(ctx: &Ctx, game: &Value, raw_path: &str, kind: &str) -> Result<()> {
    let key = binding_key(ctx, game, raw_path, kind)?;
    Ok(ctx
        .db
        .delete_in(hydra_db::keys::CLOUD_SAVE_EMULATOR_DESTINATIONS, &key)?)
}

pub fn is_verified(
    ctx: &Ctx,
    game: &Value,
    raw_path: &str,
    kind: &str,
    relative_path: &str,
    restore_root: &str,
) -> bool {
    if kind_for_file(raw_path, relative_path) != Some(kind) {
        return false;
    }
    binding_record(ctx, game, raw_path, kind)
        .is_some_and(|b| is_current_binding(&b, Some(restore_root), restore_root))
}

/// The file details' `emulatorDestinations`: the groups that need a
/// destination, with the configured folder and the binding.
pub fn for_details(
    ctx: &Ctx,
    game: &Value,
    remote_files: &[SnapshotFile],
    pending: &HashSet<String>,
    automatic: &HashSet<String>,
) -> Vec<Destination> {
    group(remote_files, pending, automatic)
        .into_iter()
        .filter(|g| g.needs_destination)
        .map(|g| {
            let selected = binding_path(ctx, game, &g.raw_path, g.kind);
            let hint = expected(game, &g.raw_path, g.kind, Some(&g.relative_path));
            let available = hint.as_deref().is_some_and(is_safe_existing);
            let hint_text = hint.map(|h| h.to_string_lossy().into_owned());
            let verified = available
                && selected.is_some()
                && is_verified(
                    ctx,
                    game,
                    &g.raw_path,
                    g.kind,
                    &g.relative_path,
                    hint_text.as_deref().unwrap_or_default(),
                );
            Destination {
                raw_path: g.raw_path,
                kind: g.kind.to_string(),
                path_hint: hint_text,
                selected_path: selected,
                file_count: g.file_count,
                status: if verified {
                    "bound"
                } else if available {
                    "pending"
                } else {
                    "unavailable"
                }
                .into(),
            }
        })
        .collect()
}

fn assert_idle(ctx: &Ctx, game: &GameId) -> Result<()> {
    if ctx.game_running(game) || crate::sync::is_sync_active(game) {
        return fail("cloud_save_emulator_destination_busy");
    }
    if crate::sync::is_deletion_active(game) {
        return fail("cloud_save_delete_active");
    }
    Ok(())
}

/// The checks before the folder picker opens.
pub fn assert_can_select(ctx: &Ctx, game: &GameId, kind: &str) -> Result<()> {
    ctx.assert_subscription()?;
    if kind != SAVE && kind != STATE {
        return fail("cloud_save_emulator_destination_invalid");
    }
    assert_idle(ctx, game)
}

/// After the user picked `selected`: the active snapshot must hold such
/// files, and the folder must be the one the emulator is configured with.
pub fn select(ctx: &Ctx, game: &GameId, raw_path: &str, kind: &str, selected: &Path) -> Result<()> {
    assert_idle(ctx, game)?;
    let analysis = analyze::analyze(
        ctx,
        game,
        None,
        Direction::Bidirectional,
        AnalyzeOptions::default(),
    )?;
    let record = analysis.context.game.clone();
    let matching = analysis.remote_manifest.as_ref().and_then(|m| {
        m.files.iter().find(|f| {
            f.raw_path == raw_path && kind_for_file(&f.raw_path, &f.relative_path) == Some(kind)
        })
    });
    let (Some(record), Some(file)) = (record, matching) else {
        return fail("cloud_save_emulator_destination_invalid");
    };
    if crate::emulator::provider_for(Some(&record)).is_none() {
        return fail("cloud_save_emulator_destination_invalid");
    }
    register(
        ctx,
        &record,
        raw_path,
        kind,
        selected,
        Some(&file.relative_path),
    )
}

pub fn remove_for_game(ctx: &Ctx, game: &GameId, raw_path: &str, kind: &str) -> Result<()> {
    ctx.assert_subscription()?;
    if kind != SAVE && kind != STATE {
        return fail("cloud_save_emulator_destination_invalid");
    }
    assert_idle(ctx, game)?;
    let record = crate::context::game_context(ctx, game, None)?.game;
    match record {
        Some(record) if crate::emulator::provider_for(Some(&record)).is_some() => {
            remove(ctx, &record, raw_path, kind)
        }
        _ => fail("cloud_save_emulator_destination_invalid"),
    }
}
