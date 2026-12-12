//! RetroArch's cloud saves v2 provider: a classics game's battery saves
//! and save states, found where RetroArch's configuration (with its core,
//! folder and game overrides) puts them for each of the game's ROMs.
//! States are known by a stable id (the bindings), so a state keeps its
//! identity when its slot or ROM changes.
//!
//! [`materialize_local_saves`]: before a launch or a sync, the saves of the
//! game's other ROMs move to the active ROM's names (one battery wins, the
//! others are archived).

pub mod bindings;
pub mod layout;
pub mod safe_move;

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use hydra_cloud_save::emulator::CloudSaveRule;
use hydra_cloud_save::emulator::{self, DiscoveredFile, Discovery, Provider};
use hydra_cloud_save::error::{Error, Result};
use hydra_cloud_save::model::{Coverage, SnapshotFile, StateMetadata, SyncAnchor};
use hydra_cloud_save::util::sha256_hex;
use hydra_db::{Db, keys};
use serde_json::Value;

use crate::{known, paths, retroarch, retroarch_import};
use bindings::{BatteryCandidate, BatteryFile, BindingRecord, ObservedState, StateBinding};
use layout::{Kind, RomSaveLocation, SaveConfig, SaveLayout};

const STATE_SLOT_SEARCH_LIMIT: usize = 100_000;

pub struct RetroArchSaves {
    db: Arc<Db>,
    /// The app's data folder (the save history lives there).
    user_data: PathBuf,
}

/// `RetroArchSaves::locations_for_game`'s result.
pub struct Locations {
    pub locations: Vec<RomSaveLocation>,
    pub active: RomSaveLocation,
    pub unresolved: bool,
    pub platform: &'static str,
    pub config_path: PathBuf,
}

fn game_str<'a>(game: &'a Value, key: &str) -> Option<&'a str> {
    game.get(key).and_then(Value::as_str)
}

pub fn platform_of(game: &Value) -> Option<&'static str> {
    if game_str(game, "shop") != Some("launchbox") {
        return None;
    }
    known::platform_to_retroarch_platform(game_str(game, "platform"))
}

/// The platform's ROM extensions (no dots).
fn rom_extensions(platform: &str) -> HashSet<String> {
    known::platform_rom_extensions(platform)
        .iter()
        .chain(known::RETROARCH_ARCHIVE_EXTENSIONS.iter())
        .map(|e| e.trim_start_matches('.').to_string())
        .collect()
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn core_display_name(platform: &str) -> &'static str {
    let core = known::platform_to_core(platform).unwrap_or_default();
    known::RETROARCH_CORES
        .iter()
        .find(|c| c.name == core)
        .map_or("", |c| c.display_name)
}

fn read_config(path: &Path) -> Option<(String, SaveConfig)> {
    let content = fs::read_to_string(path).ok()?;
    let values = layout::parse_config(&content);
    Some((content, values))
}

fn rom_paths(game: &Value) -> Vec<PathBuf> {
    hydra_cloud_save::eligibility::retroarch_rom_paths(game)
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

fn all_disc_paths(game: &Value) -> Vec<PathBuf> {
    game.get("discs")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|d| d.get("path").and_then(Value::as_str))
        .map(PathBuf::from)
        .collect()
}

fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

fn resolved(path: &Path) -> String {
    path_string(&emulator::resolve(path))
}

fn iso_mtime(meta: &fs::Metadata) -> String {
    meta.modified()
        .ok()
        .map(|t| {
            chrono::DateTime::<chrono::Utc>::from(t)
                .format("%Y-%m-%dT%H:%M:%S%.3fZ")
                .to_string()
        })
        .unwrap_or_default()
}

fn signature(files: &[BatteryFile]) -> String {
    let mut pairs: Vec<(String, String)> = files
        .iter()
        .map(|f| (f.relative_path.clone(), f.hash.clone()))
        .collect();
    // the pairs sort by their "a,b" text
    pairs.sort_by_key(|(a, b)| format!("{a},{b}"));
    sha256_hex(&serde_json::to_string(&pairs).unwrap_or_default())
}

impl RetroArchSaves {
    pub fn new(db: Arc<Db>, user_data: PathBuf) -> Self {
        RetroArchSaves { db, user_data }
    }

    fn config_path(&self) -> Option<PathBuf> {
        let config = retroarch::get_config(&self.db);
        let executable = config.executable()?;
        paths::find_existing(&paths::retroarch_config_candidates(executable))
    }

    /// The core's, the content folder's and the game's override files on
    /// top of retroarch.cfg.
    fn merge_overrides(
        &self,
        config_path: &Path,
        values: &SaveConfig,
        rom_path: &Path,
        core_name: &str,
    ) -> Result<SaveConfig> {
        if !layout::should_load_overrides(values) {
            return Ok(values.clone());
        }
        let directory =
            layout::override_directory(values, config_path, &paths::home()).join(core_name);
        let folder = rom_path
            .parent()
            .and_then(Path::file_name)
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut effective = values.clone();
        for candidate in [
            directory.join(format!("{core_name}.cfg")),
            directory.join(format!("{folder}.cfg")),
            directory.join(format!("{}.cfg", layout::stem(rom_path))),
        ] {
            match fs::read_to_string(&candidate) {
                Ok(content) => effective.extend(layout::parse_config(&content)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(Error::new(e.to_string())),
            }
        }
        Ok(effective)
    }

    fn configured_layout(
        &self,
        rom_path: &Path,
        platform: &str,
        config_path: &Path,
        base: &SaveConfig,
    ) -> Result<SaveLayout> {
        let core_name = core_display_name(platform);
        let values = self.merge_overrides(config_path, base, rom_path, core_name)?;
        let home = paths::home();
        Ok(SaveLayout {
            rom_path: rom_path.to_path_buf(),
            save_directory: layout::save_directory(
                &values,
                config_path,
                &home,
                rom_path,
                core_name,
                Kind::Save,
            ),
            state_directory: layout::save_directory(
                &values,
                config_path,
                &home,
                rom_path,
                core_name,
                Kind::State,
            ),
        })
    }

    /// The selected ROM, if it is a plain file with one of the platform's
    /// extensions.
    pub fn selected_rom(&self, game: &Value) -> Option<PathBuf> {
        let platform = platform_of(game)?;
        let selected = PathBuf::from(hydra_cloud_save::eligibility::selected_retroarch_rom_path(
            game,
        )?);
        if !rom_extensions(platform).contains(&extension(&selected)) {
            return None;
        }
        layout::is_plain_file(&selected).then_some(selected)
    }

    /// Stems another library game's ROMs share with this game's, when their
    /// saves could land on the same files.
    fn conflicting_stems(
        &self,
        game: &Value,
        known: Option<(&Path, &SaveConfig)>,
    ) -> HashSet<String> {
        let mut conflicts = HashSet::new();
        let Some(platform) = platform_of(game) else {
            return conflicts;
        };
        let own_discs = all_disc_paths(game);
        let own_stems: HashSet<String> = own_discs.iter().map(|p| layout::save_stem(p)).collect();
        if own_stems.is_empty() {
            return conflicts;
        }
        let loaded;
        let (config_path, base) = match known {
            Some((path, base)) => (Some(path.to_path_buf()), Some(base.clone())),
            None => {
                loaded = self.config_path();
                let base = loaded.as_deref().and_then(read_config).map(|(_, v)| v);
                (loaded.clone(), base)
            }
        };
        let layout_for = |rom: &Path, platform: &str| -> Option<SaveLayout> {
            match (&config_path, &base) {
                (Some(config_path), Some(base)) => self
                    .configured_layout(rom, platform, config_path, base)
                    .ok(),
                _ => None,
            }
        };
        let mut own_layouts: HashMap<PathBuf, Option<SaveLayout>> = HashMap::new();
        let object_id = game_str(game, "objectId");
        let others = self.db.values::<Value>(keys::GAMES).unwrap_or_default();
        for other in &others {
            let Some(other_platform) = platform_of(other) else {
                continue;
            };
            if game_str(other, "objectId") == object_id
                || other.get("isDeleted").and_then(Value::as_bool) == Some(true)
            {
                continue;
            }
            let allowed = rom_extensions(other_platform);
            for disc in all_disc_paths(other) {
                let stem = layout::save_stem(&disc);
                if !own_stems.contains(&stem)
                    || !allowed.contains(&extension(&disc))
                    || !layout::is_plain_file(&disc)
                {
                    continue;
                }
                let other_layout = layout_for(&disc, other_platform);
                for own in &own_discs {
                    if layout::save_stem(own) != stem {
                        continue;
                    }
                    let own_layout = own_layouts
                        .entry(own.clone())
                        .or_insert_with(|| layout_for(own, platform))
                        .clone();
                    let overlap = match (&own_layout, &other_layout) {
                        (Some(own), Some(other)) => layout::locations_overlap(own, other),
                        _ => true,
                    };
                    if overlap {
                        conflicts.insert(stem.clone());
                        break;
                    }
                }
            }
        }
        conflicts
    }

    pub fn locations_for_game(&self, game: &Value) -> Result<Locations> {
        let platform = platform_of(game).ok_or("cloud_save_retroarch_platform_unknown")?;
        let config = retroarch::get_config(&self.db);
        // RetroArch's executable must be set
        let executable = config
            .executable()
            .ok_or("cloud_save_retroarch_not_configured")?;
        if !Path::new(executable).exists() {
            return Err("cloud_save_retroarch_executable_missing".into());
        }
        let config_path = paths::find_existing(&paths::retroarch_config_candidates(executable))
            .ok_or("cloud_save_retroarch_config_unresolved")?;
        let core = known::platform_to_core(platform).unwrap_or_default();
        let installed = config
            .cores
            .get(core)
            .is_some_and(|c| c.installed && c.path.as_deref().is_some_and(|p| !p.is_empty()));
        if !installed {
            return Err("cloud_save_retroarch_core_unavailable".into());
        }
        let (_, base) =
            read_config(&config_path).ok_or("cloud_save_retroarch_config_unresolved")?;
        let allowed = rom_extensions(platform);
        let active_path = self
            .selected_rom(game)
            .ok_or("cloud_save_retroarch_rom_missing")?;
        let mut locations = Vec::new();
        let mut unresolved = false;
        for rom_path in rom_paths(game) {
            if !allowed.contains(&extension(&rom_path)) || !layout::is_plain_file(&rom_path) {
                unresolved = true;
                continue;
            }
            let Ok(save_layout) = self.configured_layout(&rom_path, platform, &config_path, &base)
            else {
                unresolved = true;
                continue;
            };
            if save_layout.save_directory.is_none() && save_layout.state_directory.is_none() {
                unresolved = true;
                continue;
            }
            if save_layout.save_directory.is_none() || save_layout.state_directory.is_none() {
                unresolved = true;
            }
            let file_name = rom_path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let has_transfer_pak = platform == "n64"
                && layout::is_plain_file(
                    &rom_path
                        .parent()
                        .unwrap_or(Path::new(""))
                        .join(format!("{file_name}.gb")),
                );
            locations.push(RomSaveLocation {
                raw_path: emulator::retroarch_game_raw_path(platform),
                stem: layout::stem(&rom_path),
                rom_path,
                save_directory: save_layout.save_directory,
                state_directory: save_layout.state_directory,
                has_transfer_pak,
            });
        }
        if locations.is_empty() {
            unresolved = true;
        }
        let conflicting = self.conflicting_stems(game, Some((&config_path, &base)));
        if !conflicting.is_empty() {
            unresolved = true;
        }
        if !locations.iter().any(|l| l.rom_path == active_path) {
            return Err("cloud_save_retroarch_rom_missing".into());
        }
        let safe: Vec<RomSaveLocation> = locations
            .into_iter()
            .filter(|l| !conflicting.contains(&layout::save_stem(&l.rom_path)))
            .collect();
        let active = safe
            .iter()
            .find(|l| l.rom_path == active_path)
            .cloned()
            .ok_or("cloud_save_retroarch_rom_missing")?;
        Ok(Locations {
            locations: safe,
            active,
            unresolved,
            platform,
            config_path,
        })
    }

    /// The active location first, then the others.
    fn ordered(locations: &Locations) -> Vec<&RomSaveLocation> {
        std::iter::once(&locations.active)
            .chain(
                locations
                    .locations
                    .iter()
                    .filter(|l| l.rom_path != locations.active.rom_path),
            )
            .collect()
    }

    /// The provider's discovery (without the record's game typing).
    fn discover_files(
        &self,
        game: &Value,
        environment_id: &str,
        variant_id: &str,
        remote_files: &[SnapshotFile],
    ) -> Discovery {
        let mut result = Discovery {
            revision: "retroarch-v2".into(),
            ..Default::default()
        };
        let locations = match self.locations_for_game(game) {
            Ok(l) => l,
            Err(_) => {
                result
                    .coverage
                    .push(unresolved_coverage("retroarch-rom-unresolved"));
                return result;
            }
        };
        let platform = locations.platform;
        let metadata = StateMetadata {
            emulator_id: "retroarch".into(),
            core_id: known::platform_to_core(platform).map(str::to_string),
            version: None,
            host_platform: None,
        };
        let mut complete = !locations.unresolved;
        let mut seen: HashSet<PathBuf> = HashSet::new();
        // (location, file, directory, relative path, hash)
        let mut accepted: Vec<(&RomSaveLocation, PathBuf, PathBuf, String, String)> = Vec::new();
        let mut observed: Vec<ObservedState> = Vec::new();
        for location in Self::ordered(&locations) {
            let (targets, location_complete) = layout::discover_targets(location, platform);
            complete &= location_complete;
            for target in targets {
                if !seen.insert(target.file_path.clone()) {
                    continue;
                }
                let Ok(meta) = fs::symlink_metadata(&target.file_path) else {
                    continue;
                };
                if !meta.is_file()
                    || meta.file_type().is_symlink()
                    || !layout::is_safe_file_target(&target.directory, &target.file_path)
                {
                    complete = false;
                    continue;
                }
                let Ok(hash) = safe_move::hash_file(&target.file_path) else {
                    complete = false;
                    continue;
                };
                if let Some(slot) = target.relative_path.strip_prefix("state") {
                    if layout::is_state_suffix(slot) {
                        observed.push(ObservedState {
                            path: path_string(&target.file_path),
                            slot: slot.to_string(),
                            hash: hash.clone(),
                        });
                    }
                }
                accepted.push((
                    location,
                    target.file_path,
                    target.directory,
                    target.relative_path,
                    hash,
                ));
            }
        }
        let current = bindings::load(&self.db, game).unwrap_or_default();
        let next = bindings::reconcile(game, &current, &observed, remote_files);
        let _ = bindings::save(
            &self.db,
            game,
            &BindingRecord {
                active_rom_path: Some(path_string(&locations.active.rom_path)),
                ..next.clone()
            },
        );
        let binding_by_path: HashMap<&str, &StateBinding> =
            next.states.iter().map(|b| (b.path.as_str(), b)).collect();
        let mut seen_files: HashMap<String, String> = HashMap::new();
        for (location, file_path, directory, relative, hash) in accepted {
            let state_slot = relative
                .strip_prefix("state")
                .filter(|s| layout::is_state_suffix(s))
                .is_some();
            let relative_path = if state_slot {
                match binding_by_path.get(resolved(&file_path).as_str()) {
                    Some(binding) => emulator::retroarch_state_relative_path(&binding.id, false),
                    None => {
                        complete = false;
                        continue;
                    }
                }
            } else if emulator::is_retroarch_state_or_image_name(&relative)
                && relative.ends_with(".png")
            {
                let state_path = file_path
                    .to_string_lossy()
                    .strip_suffix(".png")
                    .map(PathBuf::from)
                    .unwrap_or_default();
                match binding_by_path.get(resolved(&state_path).as_str()) {
                    Some(binding) => emulator::retroarch_state_relative_path(&binding.id, true),
                    None => {
                        complete = false;
                        continue;
                    }
                }
            } else {
                relative
            };
            let identity = format!("{}:{relative_path}", location.raw_path);
            if let Some(previous) = seen_files.get(&identity) {
                if *previous != hash {
                    complete = false;
                }
                continue;
            }
            seen_files.insert(identity, hash);
            let directory_text = path_string(&directory);
            result.files.push(DiscoveredFile {
                variant_id: variant_id.to_string(),
                rule_id: emulator::rule_id(&location.raw_path),
                raw_path: location.raw_path.clone(),
                absolute_path: path_string(&file_path),
                relative_path,
                environment_id: environment_id.to_string(),
                root_id: sha256_hex(
                    &serde_json::to_string(&[environment_id, directory_text.as_str()])
                        .unwrap_or_default(),
                ),
                concrete_path: directory_text,
                provenance: vec!["emulator:retroarch".into()],
                state_metadata: state_slot.then(|| metadata.clone()),
                concrete_user_segment: None,
            });
        }
        result.coverage.push(emulator::root_coverage(
            &emulator::retroarch_game_raw_path(platform),
            variant_id,
            complete,
            "retroarch-location-partial",
        ));
        result
    }

    /// The restore rules: battery files go to the active ROM's names; a
    /// state keeps its slot when it is free there, else takes the next free
    /// one.
    fn rules(&self, game: &Value, files: &[SnapshotFile]) -> HashMap<String, CloudSaveRule> {
        let mut rules = HashMap::new();
        let Ok(locations) = self.locations_for_game(game) else {
            return rules;
        };
        let active = &locations.active;
        let shop = game_str(game, "shop").unwrap_or_default();
        let object_id = game_str(game, "objectId").unwrap_or_default();
        let Ok(mut record) = bindings::load(&self.db, game) else {
            return rules;
        };
        let state_directory = active.state_directory.clone();
        let mut used: HashSet<String> = HashSet::new();
        let in_active = |binding: &StateBinding| {
            state_directory.as_ref().is_some_and(|dir| {
                let path = Path::new(&binding.path);
                path.parent() == Some(dir.as_path())
                    && path.file_name().map(|n| n.to_string_lossy().into_owned())
                        == Some(format!("{}{}", active.stem, binding.slot))
            })
        };
        if let Some(dir) = &state_directory {
            for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let state = name.strip_suffix(".png").unwrap_or(&name);
                if let Some(suffix) = state.strip_prefix(active.stem.as_str()) {
                    if layout::is_state_suffix(suffix) {
                        used.insert(suffix.to_string());
                    }
                }
            }
        }
        for binding in &record.states {
            if in_active(binding) {
                used.insert(binding.slot.clone());
            }
        }
        let next_free = |used: &mut HashSet<String>| -> Option<String> {
            (0..STATE_SLOT_SEARCH_LIMIT)
                .map(|n| {
                    if n == 0 {
                        ".state".to_string()
                    } else {
                        format!(".state{n}")
                    }
                })
                .find(|slot| used.insert(slot.clone()))
        };
        // the last file per id, at the id's first position
        let mut state_files: Vec<(String, &SnapshotFile)> = Vec::new();
        for file in files.iter().filter(|f| !f.relative_path.ends_with(".png")) {
            if let Some(id) = emulator::remote_state_id(shop, object_id, file) {
                match state_files.iter_mut().find(|(known, _)| *known == id) {
                    Some(entry) => entry.1 = file,
                    None => state_files.push((id, file)),
                }
            }
        }
        let mut state_targets: HashMap<String, PathBuf> = HashMap::new();
        for (id, file) in &state_files {
            let Some(dir) = &state_directory else {
                continue;
            };
            let known = record.states.iter().find(|b| &b.id == id).cloned();
            let current = known
                .as_ref()
                .filter(|b| in_active(b))
                .map(|b| PathBuf::from(&b.path));
            let slot = match (&current, &known) {
                (Some(_), Some(known)) => known.slot.clone(),
                (None, Some(known))
                    if layout::is_state_suffix(&known.slot) && !used.contains(&known.slot) =>
                {
                    known.slot.clone()
                }
                _ => match next_free(&mut used) {
                    Some(slot) => slot,
                    None => return HashMap::new(),
                },
            };
            used.insert(slot.clone());
            let target = current
                .clone()
                .unwrap_or_else(|| dir.join(format!("{}{slot}", active.stem)));
            state_targets.insert(id.clone(), target.clone());
            if current.is_none() {
                record.states.push(StateBinding {
                    id: id.clone(),
                    path: path_string(&target),
                    slot,
                    hash: file.hash.clone(),
                });
            }
        }
        let _ = bindings::save(&self.db, game, &record);
        for file in files {
            if emulator::parse_retroarch_game_raw_path(&file.raw_path).is_none()
                && emulator::parse_retroarch_save_raw_path(&file.raw_path).is_none()
            {
                continue;
            }
            let target = match emulator::remote_state_id(shop, object_id, file) {
                Some(id) => match (state_targets.get(&id), &state_directory) {
                    (Some(target), Some(dir)) => {
                        let mut path = target.clone().into_os_string();
                        if file.relative_path.ends_with(".png") {
                            path.push(".png");
                        }
                        Some((dir.clone(), PathBuf::from(path)))
                    }
                    _ => None,
                },
                None => layout::target_for_file(active, &file.relative_path)
                    .map(|t| (t.directory, t.file_path)),
            };
            let Some((directory, file_path)) = target else {
                continue;
            };
            if !layout::is_safe_file_target(&directory, &file_path) {
                continue;
            }
            rules.insert(
                emulator::save_file_key(file),
                emulator::restore_rule(&file.raw_path, &path_string(&file_path), "file"),
            );
        }
        rules
    }

    /// States an older snapshot knew by slot keep the id the migration gives
    /// them.
    fn seed(&self, game: &Value, anchor: &SyncAnchor, state_ids: &HashMap<String, String>) {
        if state_ids.is_empty() {
            return;
        }
        let Ok(locations) = self.locations_for_game(game) else {
            return;
        };
        let Ok(mut record) = bindings::load(&self.db, game) else {
            return;
        };
        let shop = game_str(game, "shop").unwrap_or_default();
        let object_id = game_str(game, "objectId").unwrap_or_default();
        let mut bound: HashSet<String> = record
            .states
            .iter()
            .map(|s| resolved(Path::new(&s.path)))
            .collect();
        let mut changed = false;
        for location in &locations.locations {
            let Some(rom_hash) =
                retroarch_import::hash_rom_file(&location.rom_path, locations.platform, None)
            else {
                continue;
            };
            for entry in &anchor.entries {
                let Some((platform, hash)) =
                    emulator::parse_retroarch_save_raw_path(&entry.raw_path)
                else {
                    continue;
                };
                if platform != locations.platform
                    || hash != rom_hash
                    || !emulator::is_retroarch_state_name(&entry.relative_path)
                {
                    continue;
                }
                let Some(target) = layout::target_for_file(location, &entry.relative_path) else {
                    continue;
                };
                let target_path = resolved(&target.file_path);
                if bound.contains(&target_path)
                    || !layout::is_safe_file_target(&target.directory, &target.file_path)
                    || !layout::is_plain_file(&target.file_path)
                {
                    continue;
                }
                let Ok(file_hash) = safe_move::hash_file(&target.file_path) else {
                    continue;
                };
                let id = state_ids
                    .get(&emulator::save_file_key(entry))
                    .cloned()
                    .unwrap_or_else(|| {
                        emulator::legacy_state_id(
                            shop,
                            object_id,
                            &entry.raw_path,
                            &entry.relative_path,
                        )
                    });
                record.states.push(StateBinding {
                    id,
                    path: target_path.clone(),
                    slot: entry.relative_path["state".len()..].to_string(),
                    hash: file_hash,
                });
                bound.insert(target_path);
                changed = true;
            }
        }
        if changed {
            let _ = bindings::save(&self.db, game, &record);
        }
    }

    fn history_root(&self, game: &Value) -> Result<PathBuf> {
        if !self.user_data.is_absolute() {
            return Err("cloud_save_retroarch_archive_unavailable".into());
        }
        let key = serde_json::to_string(&[
            game_str(game, "shop").unwrap_or_default(),
            game_str(game, "objectId").unwrap_or_default(),
        ])
        .unwrap_or_default();
        Ok(self
            .user_data
            .join("retroarch-save-history")
            .join(sha256_hex(&key)))
    }

    fn archive_duplicate(&self, game: &Value, file: &Path) -> Result<()> {
        let name = file
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let target = self
            .history_root(game)?
            .join(format!("{}-{name}", uuid::Uuid::new_v4()));
        safe_move::move_verified(file, &target)
    }

    /// Each ROM's battery files that exist, plus the ones captured before a
    /// ROM change, without repeats.
    pub fn local_battery_candidates(&self, game: &Value) -> Result<Vec<BatteryCandidate>> {
        let locations = self.locations_for_game(game)?;
        let auxiliary: Vec<String> = layout::battery_suffixes(locations.platform)
            .iter()
            .chain(layout::LEGACY_EXTRA_SUFFIXES.iter())
            .map(|s| format!("battery{s}"))
            .chain(std::iter::once("transfer-pak.sav".to_string()))
            .collect();
        let mut candidates = Vec::new();
        for location in Self::ordered(&locations) {
            let mut files = Vec::new();
            for relative in &auxiliary {
                let Some(target) = layout::target_for_file(location, relative) else {
                    continue;
                };
                let Ok(meta) = fs::symlink_metadata(&target.file_path) else {
                    continue;
                };
                if !meta.is_file()
                    || meta.file_type().is_symlink()
                    || !layout::is_safe_file_target(&target.directory, &target.file_path)
                {
                    continue;
                }
                files.push(BatteryFile {
                    relative_path: relative.clone(),
                    path: path_string(&target.file_path),
                    hash: safe_move::hash_file(&target.file_path)?,
                    last_modified_at: iso_mtime(&meta),
                });
            }
            if !files.is_empty() {
                candidates.push(BatteryCandidate {
                    rom_path: path_string(&location.rom_path),
                    signature: signature(&files),
                    files,
                });
            }
        }
        let record = bindings::load(&self.db, game)?;
        for stored in record.battery_sources.unwrap_or_default() {
            let mut files = Vec::new();
            for file in &stored.files {
                let path = Path::new(&file.path);
                let Ok(meta) = fs::symlink_metadata(path) else {
                    continue;
                };
                if !meta.is_file()
                    || meta.file_type().is_symlink()
                    || !layout::is_safe_file_target(path.parent().unwrap_or(Path::new("")), path)
                {
                    continue;
                }
                if safe_move::hash_file(path).ok().as_deref() != Some(file.hash.as_str()) {
                    continue;
                }
                files.push(BatteryFile {
                    last_modified_at: iso_mtime(&meta),
                    ..file.clone()
                });
            }
            if !files.is_empty() {
                candidates.push(BatteryCandidate {
                    rom_path: stored.rom_path,
                    signature: signature(&files),
                    files,
                });
            }
        }
        // the same set of paths once
        let mut seen = HashSet::new();
        candidates.retain(|c| {
            let mut paths: Vec<&str> = c.files.iter().map(|f| f.path.as_str()).collect();
            paths.sort();
            seen.insert(serde_json::to_string(&paths).unwrap_or_default())
        });
        Ok(candidates)
    }

    /// Remembers the current ROM's saves before the selection changes.
    pub fn capture_before_rom_change(&self, game: &Value) -> Result<()> {
        self.discover_files(game, "retroarch-rom-change", &variant_key(game), &[]);
        let sources = self.local_battery_candidates(game)?;
        let record = bindings::load(&self.db, game)?;
        bindings::save(
            &self.db,
            game,
            &BindingRecord {
                battery_sources: Some(sources),
                ..record
            },
        )
    }

    pub fn select_local_battery(
        &self,
        game: &Value,
        rom_path: &str,
        signature: &str,
    ) -> Result<()> {
        let candidates = self.local_battery_candidates(game)?;
        if !candidates
            .iter()
            .any(|c| c.rom_path == rom_path && c.signature == signature)
        {
            return Err("cloud_save_retroarch_battery_selection_stale".into());
        }
        let record = bindings::load(&self.db, game)?;
        bindings::save(
            &self.db,
            game,
            &BindingRecord {
                selected_battery_signature: Some(signature.to_string()),
                ..record
            },
        )
    }

    /// The other ROMs' states move to the active ROM's free slots (duplicates
    /// archived), and one battery set is put in place for the active ROM: the
    /// one the user picked, else the active ROM's own, else the first. Two
    /// different batteries with no pick stop with
    /// `cloud_save_retroarch_battery_local_conflict`.
    pub fn materialize_local_saves(&self, game: &Value) -> Result<()> {
        let locations = self.locations_for_game(game)?;
        // It moves the player's own save files: never in a dry run.
        if hydra_core::dry_run::skip_cloud_save(&format!(
            "RetroArch save materialization for {}",
            locations.active.rom_path.display()
        )) {
            return Ok(());
        }
        let active = locations.active.clone();
        let candidates = self.local_battery_candidates(game)?;
        let before = bindings::load(&self.db, game)?;
        let signatures: HashSet<&str> = candidates.iter().map(|c| c.signature.as_str()).collect();
        if signatures.len() > 1
            && !candidates
                .iter()
                .any(|c| Some(&c.signature) == before.selected_battery_signature.as_ref())
        {
            return Err("cloud_save_retroarch_battery_local_conflict".into());
        }
        self.discover_files(game, "retroarch-materialize", &variant_key(game), &[]);
        let mut record = bindings::load(&self.db, game)?;
        let state_directory = active
            .state_directory
            .clone()
            .ok_or("cloud_save_retroarch_config_unresolved")?;
        let in_active = |binding: &StateBinding| {
            let path = Path::new(&binding.path);
            path.parent() == Some(state_directory.as_path())
                && path.file_name().map(|n| n.to_string_lossy().into_owned())
                    == Some(format!("{}{}", active.stem, binding.slot))
        };
        let mut active_paths: HashSet<PathBuf> = HashSet::new();
        for entry in fs::read_dir(&state_directory)
            .into_iter()
            .flatten()
            .flatten()
        {
            let name = entry.file_name().to_string_lossy().into_owned();
            let state = name.strip_suffix(".png").unwrap_or(&name).to_string();
            active_paths.insert(state_directory.join(state));
        }
        for binding in &record.states {
            if in_active(binding) {
                active_paths.insert(PathBuf::from(&binding.path));
            }
        }
        for index in 0..record.states.len() {
            let binding = record.states[index].clone();
            let source = PathBuf::from(&binding.path);
            if !layout::is_plain_file(&source) || in_active(&binding) {
                continue;
            }
            let source_image = PathBuf::from(format!("{}.png", binding.path));
            let existing = record
                .states
                .iter()
                .enumerate()
                .find(|(other, b)| {
                    *other != index
                        && b.id == binding.id
                        && active_paths.contains(Path::new(&b.path))
                })
                .map(|(_, b)| b.clone());
            if let Some(existing) = existing.filter(|e| layout::is_plain_file(Path::new(&e.path))) {
                if safe_move::hash_file(Path::new(&existing.path))?
                    == safe_move::hash_file(&source)?
                {
                    let image_exists = layout::is_plain_file(&source_image);
                    if image_exists {
                        let active_image = PathBuf::from(format!("{}.png", existing.path));
                        match fs::symlink_metadata(&active_image) {
                            Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => {
                                return Err("cloud_save_retroarch_unsafe_image".into());
                            }
                            Ok(_) => {}
                            Err(_) => safe_move::copy_verified(&source_image, &active_image)?,
                        }
                    }
                    self.archive_duplicate(game, &source)?;
                    if layout::exists_no_follow(&source_image) {
                        self.archive_duplicate(game, &source_image)?;
                    }
                    record.states[index].path = existing.path;
                    record.states[index].slot = existing.slot;
                    continue;
                }
            }
            let taken = |target: &Path, active_paths: &HashSet<PathBuf>| {
                active_paths.contains(target)
                    || layout::exists_no_follow(target)
                    || layout::exists_no_follow(Path::new(&format!(
                        "{}.png",
                        target.to_string_lossy()
                    )))
            };
            let mut slot = binding.slot.clone();
            let mut target = state_directory.join(format!("{}{slot}", active.stem));
            if taken(&target, &active_paths) {
                let free = (0..STATE_SLOT_SEARCH_LIMIT)
                    .map(|n| {
                        if n == 0 {
                            ".state".to_string()
                        } else {
                            format!(".state{n}")
                        }
                    })
                    .find(|s| {
                        !taken(
                            &state_directory.join(format!("{}{s}", active.stem)),
                            &active_paths,
                        )
                    })
                    .ok_or("cloud_save_retroarch_state_slots_exhausted")?;
                slot = free;
                target = state_directory.join(format!("{}{slot}", active.stem));
            }
            let image_exists = match fs::symlink_metadata(&source_image) {
                Ok(meta) if !meta.is_file() || meta.file_type().is_symlink() => {
                    return Err("cloud_save_retroarch_unsafe_image".into());
                }
                Ok(_) => true,
                Err(_) => false,
            };
            if !layout::is_safe_file_target(&state_directory, &target) {
                return Err("cloud_save_retroarch_target_occupied".into());
            }
            let target_image = PathBuf::from(format!("{}.png", target.to_string_lossy()));
            if image_exists {
                safe_move::copy_verified(&source_image, &target_image)?;
            }
            safe_move::move_verified(&source, &target)?;
            if image_exists {
                if safe_move::hash_file(&source_image)? != safe_move::hash_file(&target_image)? {
                    return Err("cloud_save_retroarch_source_changed".into());
                }
                fs::remove_file(&source_image).map_err(|e| Error::new(e.to_string()))?;
            }
            record.states[index].path = path_string(&target);
            record.states[index].slot = slot;
            active_paths.insert(target);
        }
        let mut seen = HashSet::new();
        let states: Vec<StateBinding> = record
            .states
            .iter()
            .filter(|s| seen.insert((s.id.clone(), s.path.clone())))
            .cloned()
            .collect();
        let final_record = BindingRecord {
            active_rom_path: Some(path_string(&active.rom_path)),
            selected_battery_signature: None,
            battery_sources: Some(candidates.clone()),
            states,
            ..record
        };
        let db = self.db.clone();
        let mut commit = || bindings::save(&db, game, &final_record);
        if candidates.is_empty() {
            return commit();
        }
        let winner = candidates
            .iter()
            .find(|c| Some(&c.signature) == before.selected_battery_signature.as_ref())
            .or_else(|| {
                candidates
                    .iter()
                    .find(|c| c.rom_path == path_string(&active.rom_path))
            })
            .unwrap_or(&candidates[0]);
        let winner_paths: HashSet<&str> = winner.files.iter().map(|f| f.path.as_str()).collect();
        let mut archive_files = Vec::new();
        let mut clear = Vec::new();
        for candidate in &candidates {
            if std::ptr::eq(candidate, winner) {
                continue;
            }
            for file in &candidate.files {
                if winner_paths.contains(file.path.as_str()) {
                    continue;
                }
                let Some(target) = layout::target_for_file(&active, &file.relative_path) else {
                    continue;
                };
                archive_files.push(safe_move::BatteryFile {
                    path: PathBuf::from(&file.path),
                    hash: file.hash.clone(),
                });
                if Path::new(&file.path) == target.file_path {
                    clear.push(PathBuf::from(&file.path));
                }
            }
        }
        let mut replacements = Vec::new();
        for file in &winner.files {
            let Some(target) = layout::target_for_file(&active, &file.relative_path) else {
                continue;
            };
            if !layout::is_safe_file_target(&target.directory, &target.file_path) {
                return Err("cloud_save_retroarch_target_occupied".into());
            }
            replacements.push(safe_move::Replacement {
                source: PathBuf::from(&file.path),
                target: target.file_path,
                hash: file.hash.clone(),
            });
        }
        let failures = safe_move::replace_battery_files(
            &replacements,
            &archive_files,
            &clear,
            &self.history_root(game)?,
            &mut commit,
        )?;
        if !failures.is_empty() {
            log::warn!(
                "[Cloud Save] RetroArch battery installed with pending cleanup: {failures:?}"
            );
        }
        Ok(())
    }
}

/// The variant the ROM-change and materialize discoveries pass (the hash
/// of the JSON array `[shop, objectId]`).
fn variant_key(game: &Value) -> String {
    sha256_hex(
        &serde_json::to_string(&[
            game_str(game, "shop").unwrap_or_default(),
            game_str(game, "objectId").unwrap_or_default(),
        ])
        .unwrap_or_default(),
    )
}

fn unresolved_coverage(reason: &str) -> Coverage {
    Coverage {
        candidate_id: sha256_hex(reason),
        rule_id: sha256_hex("emulator:retroarch"),
        variant_id: None,
        raw_path: Some("<emulator>/retroarch/unresolved".into()),
        relative_path: None,
        selected_root: false,
        authority: "inferred".into(),
        outcome: "unresolved".into(),
        enumerated_completely: false,
        warning_codes: vec![reason.into()],
    }
}

impl Provider for RetroArchSaves {
    fn kind(&self) -> &'static str {
        "retroarch"
    }

    fn executable_path(&self) -> Option<String> {
        retroarch::get_config(&self.db)
            .executable()
            .map(str::to_string)
    }

    /// The save environment's key: the platform, core and config file (path
    /// and contents).
    fn environment_key(&self, game: &Value) -> String {
        let Some(platform) = platform_of(game) else {
            return "retroarch-platform-unresolved".into();
        };
        let Some(config_path) = self.config_path() else {
            return "retroarch-config-unresolved".into();
        };
        let Some((content, _)) = read_config(&config_path) else {
            return "retroarch-save-config-unresolved".into();
        };
        serde_json::to_string(&[
            "retroarch-v2",
            platform,
            known::platform_to_core(platform).unwrap_or_default(),
            &resolved(&config_path),
            &sha256_hex(&content),
        ])
        .unwrap_or_default()
    }

    fn discover(
        &self,
        game: &Value,
        environment_id: &str,
        variant_id: &str,
        remote_files: &[SnapshotFile],
        _savedata_title_ids: Option<&[String]>,
    ) -> Discovery {
        self.discover_files(game, environment_id, variant_id, remote_files)
    }

    fn restore_rules(
        &self,
        game: &Value,
        files: &[SnapshotFile],
        _savedata_title_ids: Option<&[String]>,
    ) -> HashMap<String, CloudSaveRule> {
        self.rules(game, files)
    }

    fn is_game_save_file(
        &self,
        game: &Value,
        _savedata_title_ids: Option<&[String]>,
    ) -> Box<dyn Fn(&Path) -> bool + Send + Sync> {
        let Some(platform) = platform_of(game) else {
            return Box::new(|_| false);
        };
        let extensions = rom_extensions(platform);
        let conflicts = self.conflicting_stems(game, None);
        let candidates: Vec<PathBuf> = all_disc_paths(game)
            .into_iter()
            .filter(|rom| {
                extensions.contains(&extension(rom)) && !conflicts.contains(&layout::save_stem(rom))
            })
            .collect();
        Box::new(layout::game_save_file_filter(
            candidates,
            platform.to_string(),
        ))
    }

    /// A plain `.sav` file of an N64 game: a Transfer Pak save added by hand.
    fn is_extra_manual_file(&self, game: &Value, path: &Path) -> bool {
        if platform_of(game) != Some("n64") || extension(path) != "sav" {
            return false;
        }
        let extensions = rom_extensions("n64");
        all_disc_paths(game)
            .iter()
            .any(|d| extensions.contains(&extension(d)))
            && layout::is_plain_file(path)
    }

    fn assert_runtime_available(&self, game: &Value) -> Result<()> {
        if self.selected_rom(game).is_none() {
            return Err("cloud_save_retroarch_rom_missing".into());
        }
        Ok(())
    }

    fn prepare_sync_layout(&self, game: &Value) -> Result<()> {
        self.materialize_local_saves(game)
    }

    fn selected_legacy_battery_raw_path(&self, game: &Value) -> Option<String> {
        bindings::load(&self.db, game)
            .ok()
            .and_then(|r| r.selected_legacy_battery_raw_path)
    }

    fn seed_from_legacy_anchor(
        &self,
        game: &Value,
        anchor: &SyncAnchor,
        state_id_by_legacy_key: &HashMap<String, String>,
    ) {
        self.seed(game, anchor, state_id_by_legacy_key);
    }

    fn active_has_transfer_pak(&self, game: &Value) -> Option<bool> {
        self.locations_for_game(game)
            .ok()
            .map(|l| l.active.has_transfer_pak)
    }

    /// The save or state folder of the one ROM whose raw path this is.
    fn expected_destination(
        &self,
        game: &Value,
        raw_path: &str,
        kind: &str,
        _relative_path: Option<&str>,
    ) -> Option<PathBuf> {
        emulator::parse_retroarch_save_raw_path(raw_path)?;
        let locations = self.locations_for_game(game).ok()?.locations;
        let matching: Vec<&RomSaveLocation> = locations
            .iter()
            .filter(|l| l.raw_path == raw_path)
            .collect();
        let [location] = matching.as_slice() else {
            return None;
        };
        if kind == "save" {
            location.save_directory.clone()
        } else {
            location.state_directory.clone()
        }
    }

    /// Local files show their own names, cloud files the names they get for
    /// the active ROM (a state its bound slot's).
    fn set_display_names(
        &self,
        game: &Value,
        local: &mut [hydra_cloud_save::model::V2File],
        remote: &mut [hydra_cloud_save::model::V2File],
    ) {
        let is_retroarch = |raw: &str| {
            emulator::parse_retroarch_game_raw_path(raw).is_some()
                || emulator::parse_retroarch_save_raw_path(raw).is_some()
        };
        let base_name = |path: &str| {
            let path = path.replace('\\', "/");
            path.rsplit('/').next().unwrap_or_default().to_string()
        };
        for file in local.iter_mut() {
            if let (true, Some(absolute)) = (is_retroarch(&file.raw_path), &file.absolute_path) {
                file.display_name = Some(base_name(absolute));
            }
        }
        let Some(active) = self.locations_for_game(game).ok().map(|l| l.active) else {
            return;
        };
        let states = bindings::load(&self.db, game)
            .map(|r| r.states)
            .unwrap_or_default();
        for file in remote.iter_mut() {
            if !is_retroarch(&file.raw_path) {
                continue;
            }
            let state = emulator::parse_retroarch_game_raw_path(&file.raw_path)
                .and_then(|_| emulator::parse_retroarch_state_relative_path(&file.relative_path));
            if let Some((state_id, image)) = state {
                let bound = states.iter().find(|b| b.id == state_id).filter(|b| {
                    let path = Path::new(&b.path);
                    active
                        .state_directory
                        .as_deref()
                        .is_some_and(|dir| path.parent() == Some(dir))
                        && path.file_name().map(|n| n.to_string_lossy().into_owned())
                            == Some(format!("{}{}", active.stem, b.slot))
                });
                if let Some(binding) = bound {
                    file.display_name = Some(format!(
                        "{}{}",
                        base_name(&binding.path),
                        if image { ".png" } else { "" }
                    ));
                }
                continue;
            }
            if let Some(target) = layout::target_for_file(&active, &file.relative_path) {
                file.display_name = Some(base_name(&target.file_path.to_string_lossy()));
            }
        }
    }
}

/// `legacy_battery_candidates`' entries: the battery files an older
/// snapshot keeps for one ROM hash.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyBatteryCandidate {
    pub raw_path: String,
    pub files: Vec<LegacyBatteryFile>,
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LegacyBatteryFile {
    pub relative_path: String,
    pub hash: String,
    pub last_modified_at: String,
}

fn retroarch_game(
    ctx: &hydra_cloud_save::Ctx,
    game: &hydra_cloud_save::model::GameId,
) -> Result<Value> {
    ctx.game(game)
        .filter(|g| emulator::provider_kind(Some(g)) == Some("retroarch"))
        .ok_or_else(|| Error::new("cloud_save_retroarch_game_required"))
}

/// The active snapshot's legacy battery files, per raw path (in the
/// manifest's order).
pub fn legacy_battery_candidates(
    ctx: &hydra_cloud_save::Ctx,
    game: &hydra_cloud_save::model::GameId,
) -> Result<Vec<LegacyBatteryCandidate>> {
    retroarch_game(ctx, game)?;
    let Some(active) = hydra_cloud_save::remote::list_snapshots(ctx, game)?
        .into_iter()
        .next()
    else {
        return Ok(Vec::new());
    };
    let manifest = hydra_cloud_save::remote::restore_manifest(
        ctx,
        &hydra_cloud_save::model::SnapshotRef::from(&active),
    )?;
    let mut out: Vec<LegacyBatteryCandidate> = Vec::new();
    for file in &manifest.files {
        if emulator::parse_retroarch_save_raw_path(&file.raw_path).is_none()
            || !emulator::is_retroarch_battery_relative_path(&file.relative_path)
        {
            continue;
        }
        let entry = LegacyBatteryFile {
            relative_path: file.relative_path.clone(),
            hash: file.hash.clone(),
            last_modified_at: file.last_modified_at.clone(),
        };
        match out.iter_mut().find(|c| c.raw_path == file.raw_path) {
            Some(candidate) => candidate.files.push(entry),
            None => out.push(LegacyBatteryCandidate {
                raw_path: file.raw_path.clone(),
                files: vec![entry],
            }),
        }
    }
    Ok(out)
}

pub fn select_legacy_battery(
    ctx: &hydra_cloud_save::Ctx,
    game: &hydra_cloud_save::model::GameId,
    raw_path: &str,
) -> Result<()> {
    if ctx.game_running(game) {
        return Err(Error::new("cloud_save_game_running"));
    }
    if !legacy_battery_candidates(ctx, game)?
        .iter()
        .any(|c| c.raw_path == raw_path)
    {
        return Err(Error::new("cloud_save_retroarch_battery_selection_stale"));
    }
    let record = retroarch_game(ctx, game)?;
    let current = bindings::load(&ctx.db, &record)?;
    bindings::save(
        &ctx.db,
        &record,
        &BindingRecord {
            selected_legacy_battery_raw_path: Some(raw_path.to_string()),
            ..current
        },
    )
}

/// The local battery candidates of a library game.
pub fn local_battery_candidates_for(
    ctx: &hydra_cloud_save::Ctx,
    game: &hydra_cloud_save::model::GameId,
) -> Result<Vec<BatteryCandidate>> {
    let record = retroarch_game(ctx, game)?;
    provider()
        .ok_or_else(|| Error::new("cloud_save_retroarch_game_required"))?
        .local_battery_candidates(&record)
}

/// Picks the local battery of a library game.
pub fn select_local_battery_for(
    ctx: &hydra_cloud_save::Ctx,
    game: &hydra_cloud_save::model::GameId,
    rom_path: &str,
    signature: &str,
) -> Result<()> {
    if ctx.game_running(game) {
        return Err(Error::new("cloud_save_game_running"));
    }
    let record = retroarch_game(ctx, game)?;
    provider()
        .ok_or_else(|| Error::new("cloud_save_retroarch_game_required"))?
        .select_local_battery(&record, rom_path, signature)
}

static PROVIDER: std::sync::OnceLock<Arc<RetroArchSaves>> = std::sync::OnceLock::new();

/// Registers the RetroArch provider with cloud saves v2.
pub fn register(db: Arc<Db>, user_data: PathBuf) -> Arc<RetroArchSaves> {
    let provider = PROVIDER
        .get_or_init(|| Arc::new(RetroArchSaves::new(db, user_data)))
        .clone();
    emulator::register(provider.clone());
    provider
}

/// The registered provider (the launch and the ROM change use it directly).
pub fn provider() -> Option<Arc<RetroArchSaves>> {
    PROVIDER.get().cloned()
}
