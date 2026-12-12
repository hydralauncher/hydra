//! Achievement and stat files that Steam emulators write next to the saves.
//!
//! RUNE (`Documents/Steam/RUNE/3768760`): `achievements.ini` has one section
//! per achievement (`Achieved`, `CurProgress`, `MaxProgress`, `UnlockTime` in
//! Unix seconds) plus a `[SteamAchievements]` index; `stats.ini` has
//! `[UserStats]` with `ApiName=value`.
//!
//! Goldberg / GSE (`AppData/Roaming/GSE Saves/3768760`): `achievements.json`
//! maps each API name to `{ "earned": bool, "earned_time": seconds }`, and
//! `stats/<api name lower-cased>` holds one 4-byte little-endian value (int32,
//! or float32 for float stats).

use crate::SaveFile;

use super::document::{Achievement, EmulatorFiles, EmulatorKind, GameStats};
use super::tables::{Stat, achievement_name, achievement_number, stat_by_name};
use super::{MAX_MS, set_stat};

const MAX_TEXT_BYTES: u64 = 256 * 1024;
const MAX_ACHIEVEMENTS: usize = 64;
/// Unix seconds before 2000 or after 2100 are not real unlock times.
const MIN_UNLOCK_SECONDS: i64 = 946_684_800;

pub fn read(files: &[SaveFile]) -> Vec<EmulatorFiles> {
    let mut rune = Collected::new(EmulatorKind::Rune);
    let mut goldberg = Collected::new(EmulatorKind::Goldberg);
    for file in files {
        let name = file.file_name().to_ascii_lowercase();
        let dir = file.parent_dir().to_ascii_lowercase();
        match (dir.as_str(), name.as_str()) {
            ("", "achievements.ini") => rune.achievements_ini(file),
            ("", "stats.ini") => rune.stats_ini(file),
            ("", "achievements.json") => goldberg.achievements_json(file),
            ("stats", _) => goldberg.stat_file(file, &name),
            _ => {}
        }
    }
    [rune, goldberg]
        .into_iter()
        .filter_map(Collected::finish)
        .collect()
}

struct Collected {
    kind: EmulatorKind,
    files: Vec<String>,
    achievements: Vec<Achievement>,
    stats: GameStats,
    has_stats: bool,
}

impl Collected {
    fn new(kind: EmulatorKind) -> Self {
        Self {
            kind,
            files: Vec::new(),
            achievements: Vec::new(),
            stats: GameStats::default(),
            has_stats: false,
        }
    }

    fn finish(mut self) -> Option<EmulatorFiles> {
        let unlocked = self.achievements.iter().filter(|a| a.unlocked).count();
        // An empty `Count=0` list and all-zero stats say nothing.
        let any_stat = self.has_stats && any_nonzero(&self.stats);
        if unlocked == 0 && !any_stat {
            return None;
        }
        self.achievements.sort_by_key(|a| a.number);
        self.achievements.dedup_by_key(|a| a.number);
        self.files.sort();
        self.files.dedup();
        self.files.truncate(8);
        Some(EmulatorFiles {
            kind: self.kind,
            files: self.files,
            achievements_unlocked: unlocked as u32,
            achievements: self.achievements,
            stats: self.has_stats.then_some(self.stats),
        })
    }

    fn push_achievement(&mut self, key: &str, unlocked: bool, seconds: Option<i64>) {
        let Some(number) = achievement_number(key) else {
            return;
        };
        if self.achievements.len() >= MAX_ACHIEVEMENTS || number >= MAX_ACHIEVEMENTS as u8 {
            return;
        }
        let unlocked_at_ms = seconds
            .filter(|seconds| unlocked && *seconds >= MIN_UNLOCK_SECONDS)
            .and_then(|seconds| seconds.checked_mul(1000))
            .filter(|ms| *ms <= MAX_MS);
        self.achievements.push(Achievement {
            number,
            name: achievement_name(number).map(str::to_owned),
            unlocked,
            confirmed_by_server: None,
            progress: None,
            unlocked_at_ms,
        });
    }

    fn achievements_ini(&mut self, file: &SaveFile) {
        let Some(text) = read_text(file) else {
            return;
        };
        self.files.push(file.relative_path.clone());
        let mut section: Option<String> = None;
        let (mut achieved, mut time) = (false, None);
        for line in text.lines().map(str::trim).chain(std::iter::once("[]")) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                if let Some(key) = section.take() {
                    self.push_achievement(&key, achieved, time);
                }
                section = Some(name.to_owned());
                (achieved, time) = (false, None);
                continue;
            }
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            match key.trim() {
                "Achieved" => achieved = value.trim() == "1",
                "UnlockTime" => time = value.trim().parse().ok(),
                _ => {}
            }
        }
    }

    fn stats_ini(&mut self, file: &SaveFile) {
        let Some(text) = read_text(file) else {
            return;
        };
        self.files.push(file.relative_path.clone());
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let (Some(stat), Ok(value)) = (stat_by_name(key.trim()), value.trim().parse::<f64>())
            else {
                continue;
            };
            self.has_stats = true;
            set_stat(&mut self.stats, stat, value);
        }
    }

    fn achievements_json(&mut self, file: &SaveFile) {
        let Some(text) = read_text(file) else {
            return;
        };
        let Ok(serde_json::Value::Object(map)) = serde_json::from_str::<serde_json::Value>(&text)
        else {
            return;
        };
        self.files.push(file.relative_path.clone());
        for (key, value) in map.iter().take(MAX_ACHIEVEMENTS) {
            let unlocked = value
                .get("earned")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            let time = value.get("earned_time").and_then(serde_json::Value::as_i64);
            self.push_achievement(key, unlocked, time);
        }
    }

    fn stat_file(&mut self, file: &SaveFile, name: &str) {
        let Some(stat) = stat_by_name(name) else {
            return;
        };
        let Ok(bytes) = file.read_prefix(8) else {
            return;
        };
        let Ok(raw) = <[u8; 4]>::try_from(bytes.as_slice()) else {
            return;
        };
        let value = match stat {
            Stat::TacSimSplitTime(_) => f64::from(f32::from_le_bytes(raw)),
            _ => f64::from(i32::from_le_bytes(raw)),
        };
        if self.files.len() < 8 {
            self.files.push(file.relative_path.clone());
        }
        self.has_stats = true;
        set_stat(&mut self.stats, stat, value);
    }
}

/// Emulators write every stat at 0 before the game sets any.
fn any_nonzero(stats: &GameStats) -> bool {
    fn walk(value: &serde_json::Value) -> bool {
        match value {
            serde_json::Value::Number(number) => number.as_f64() != Some(0.0),
            serde_json::Value::Array(items) => items.iter().any(walk),
            serde_json::Value::Object(map) => map.values().any(walk),
            _ => false,
        }
    }
    serde_json::to_value(stats).is_ok_and(|value| walk(&value))
}

fn read_text(file: &SaveFile) -> Option<String> {
    let bytes = file.read_prefix(MAX_TEXT_BYTES).ok()?;
    let bytes = crate::bytes::strip_bom(&bytes);
    Some(String::from_utf8_lossy(bytes).into_owned())
}
