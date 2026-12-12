//! `CCLocalLevels.dat`: levels (`LLM_01`) and level lists (`LLM_03`) the
//! player made in the editor. Level strings (`k4`) are never copied out; only
//! their size is kept. Server ids of uploaded levels (`k1`) are left out too:
//! they lead straight to the player's account. Descriptions (`k3`), the
//! creator name (`k5`) and song lists are not read.

use serde::Serialize;

use super::codec::Dict;
use crate::SaveFile;

const MAX_LEVELS: usize = 5000;
const MAX_LISTS: usize = 1000;
const LENGTHS: [&str; 6] = ["tiny", "short", "medium", "long", "xl", "platformer"];
/// Verification time is stored in physics steps (gd-docs: 240 per second).
const STEPS_PER_SECOND: i64 = 240;

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct LocalLevels {
    #[cfg_attr(feature = "schemas", schemars(length(min = 1, max = 512)))]
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 8_640_000_000_000_000i64))
    )]
    pub file_modified_at_ms: Option<i64>,
    /// `LLM_02`: the game's binary version when the file was written.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub binary_version: Option<i64>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub level_count: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub verified_levels: u32,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub uploaded_levels: u32,
    /// Sum of `objectCount` over all levels.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub total_objects: i64,
    /// Sum of `editorSeconds` over all levels.
    #[cfg_attr(
        feature = "schemas",
        schemars(range(min = 0, max = 9007199254740991i64))
    )]
    pub total_editor_seconds: i64,
    #[cfg_attr(feature = "schemas", schemars(length(max = 5000)))]
    pub levels: Vec<CreatedLevel>,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub list_count: u32,
    #[cfg_attr(feature = "schemas", schemars(length(max = 1000)))]
    pub lists: Vec<CreatedList>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CreatedLevel {
    /// Position in the editor's list (`k_<n>` key).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub index: u32,
    /// `k2`, as the player typed it (the game caps names at 20 characters).
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: String,
    /// `k16`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub version: Option<i64>,
    /// `k46`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub revision: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(extend("enum" = ["tiny", "short", "medium", "long", "xl", "platformer"])))]
    pub length: Option<&'static str>,
    /// `k48`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub object_count: Option<i64>,
    /// `k4` size in bytes, as stored (compressed level string).
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub level_data_bytes: u64,
    /// `k14`.
    pub verified: bool,
    /// `k15`, or a server id (`k1`) is set.
    pub uploaded: bool,
    /// `k79`.
    pub unlisted: bool,
    /// `k43`.
    pub two_player: bool,
    /// `k64`: user coins placed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 3)))]
    pub coins: Option<i64>,
    /// `k8` official song index or `k45` custom song id.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub official_song: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub custom_song_id: Option<i64>,
    /// `k42`: id of the level this one was copied from.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub original_id: Option<i64>,
    /// `k66`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 10)))]
    pub requested_stars: Option<i64>,
    /// `k18`, `k36`, `k19`, `k20`: play-testing in normal and practice mode.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub attempts: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub jumps: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub normal_percent: i64,
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 100)))]
    pub practice_percent: i64,
    /// `k80`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub editor_seconds: i64,
    /// `k81`: editor time of the copies this level grew from.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub editor_seconds_copies: i64,
    /// `k95` converted from physics steps.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 2147483647)))]
    pub verification_seconds: Option<i64>,
    /// `k84`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub folder: Option<i64>,
    /// `k47`: edited outside the game's editor.
    pub modified_externally: bool,
    /// `k50`.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 1000)))]
    pub binary_version: Option<i64>,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct CreatedList {
    #[cfg_attr(feature = "schemas", schemars(length(max = 64)))]
    pub name: String,
    /// Ids in `k96`.
    #[cfg_attr(feature = "schemas", schemars(range(min = 0, max = 4294967295u64)))]
    pub level_count: u32,
    pub uploaded: bool,
}

pub fn read(file: &SaveFile, root: &Dict<'_>) -> Option<LocalLevels> {
    if !root.has("LLM_01") && !root.has("LLM_02") {
        return None;
    }
    let empty = Dict::default();
    let levels_dict = root.dict("LLM_01").unwrap_or(&empty);
    let mut result = LocalLevels {
        file: file.relative_path.clone(),
        file_modified_at_ms: file.modified_at_ms,
        binary_version: root.int("LLM_02"),
        level_count: 0,
        verified_levels: 0,
        uploaded_levels: 0,
        total_objects: 0,
        total_editor_seconds: 0,
        levels: Vec::new(),
        list_count: 0,
        lists: Vec::new(),
    };
    for (key, node) in levels_dict.items() {
        let Some(level) = node.as_dict() else {
            continue;
        };
        let index = std::str::from_utf8(key)
            .ok()
            .and_then(|key| key.strip_prefix("k_"))
            .and_then(|index| index.parse().ok())
            .unwrap_or(u32::MAX);
        let entry = created_level(index, level);
        result.level_count += 1;
        result.verified_levels += u32::from(entry.verified);
        result.uploaded_levels += u32::from(entry.uploaded);
        result.total_objects += entry.object_count.unwrap_or(0).max(0);
        result.total_editor_seconds += entry.editor_seconds.max(0);
        if result.levels.len() < MAX_LEVELS {
            result.levels.push(entry);
        }
    }
    result.levels.sort_by_key(|level| level.index);
    if let Some(lists) = root.dict("LLM_03") {
        for (_, node) in lists.items() {
            let Some(list) = node.as_dict() else {
                continue;
            };
            result.list_count += 1;
            if result.lists.len() < MAX_LISTS {
                result.lists.push(CreatedList {
                    name: name(list),
                    level_count: list.text("k96").map_or(0, |ids| {
                        ids.split(',').filter(|id| !id.is_empty()).count() as u32
                    }),
                    uploaded: list.flag("k15") || list.int("k1").is_some_and(|id| id > 0),
                });
            }
        }
    }
    Some(result)
}

fn name(level: &Dict<'_>) -> String {
    level
        .text("k2")
        .unwrap_or_default()
        .chars()
        .filter(|c| !c.is_control())
        .take(64)
        .collect()
}

fn created_level(index: u32, level: &Dict<'_>) -> CreatedLevel {
    CreatedLevel {
        index,
        name: name(level),
        version: level.int("k16"),
        revision: level.int("k46"),
        length: level
            .int("k23")
            .and_then(|value| usize::try_from(value).ok())
            .and_then(|value| LENGTHS.get(value).copied()),
        object_count: level.int("k48"),
        level_data_bytes: level.raw_len("k4").unwrap_or(0) as u64,
        verified: level.flag("k14"),
        uploaded: level.flag("k15") || level.int("k1").is_some_and(|id| id > 0),
        unlisted: level.flag("k79"),
        two_player: level.flag("k43"),
        coins: level.int("k64"),
        official_song: level.int("k8"),
        custom_song_id: level.int("k45").filter(|id| *id > 0),
        original_id: level.int("k42").filter(|id| *id > 0),
        requested_stars: level.int("k66"),
        attempts: level.int("k18").unwrap_or(0),
        jumps: level.int("k36").unwrap_or(0),
        normal_percent: level.int("k19").unwrap_or(0),
        practice_percent: level.int("k20").unwrap_or(0),
        editor_seconds: level.int("k80").unwrap_or(0),
        editor_seconds_copies: level.int("k81").unwrap_or(0),
        verification_seconds: level
            .int("k95")
            .filter(|steps| *steps > 0)
            .map(|steps| steps / STEPS_PER_SECOND),
        folder: level.int("k84").filter(|folder| *folder > 0),
        modified_externally: level.flag("k47"),
        binary_version: level.int("k50"),
    }
}
