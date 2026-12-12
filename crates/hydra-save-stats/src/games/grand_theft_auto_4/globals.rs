//! IV's script globals: the checklists the mission scripts keep there.
//!
//! The Scripts block stores the main script's globals as dwords after the count at
//! 0x4E60; global `g_U<k>` of the decompiled scripts (GTAIVMissionScripts, Unlicense) is
//! the dword at 0x4E68 + 4k. An array global holds its length, then its elements. Every
//! list below is read only when its length matches the scripts, so a save with another
//! script layout (an episode, a mod) yields nothing rather than garbage.
//!
//! Checked on the corpus (GFWL, early CE and CE builds, all with 65,055 globals): the met
//! flags agree with stat 286 on every IV save, the delivered drug runs with stat 284 and the
//! delivered exports with stat 469 wherever they are non-zero, and the Most Wanted kills with
//! stat 360. The episodes' globals are laid out differently and are not read.

use serde::Serialize;

use crate::bytes::i32_le;

use super::tables::RANDOM_CHARACTERS;

/// IV's main script; the episodes have their own.
pub const IV_GLOBAL_COUNT: u32 = 65_055;
const COUNT_AT: usize = 0x4E60;
const FIRST_GLOBAL_AT: usize = 0x4E68;

/// The police database (`g_U2272` records used, `g_U2273` the array of 100).
const POLICE_RECORDS_USED: usize = 2272;
const POLICE_RECORDS: usize = 2273;
const POLICE_RECORD_CAPACITY: i32 = 100;
const POLICE_RECORDS_IN_IV: i32 = 55;
const POLICE_RECORD_DWORDS: usize = 58;
const RECORD_LAST_NAME: usize = 0;
const RECORD_FIRST_NAME: usize = 16;
const RECORD_KILLED: usize = 180;
const RECORD_MOST_WANTED: usize = 228;
const NAME_LEN: usize = 16;
const MOST_WANTED: usize = 30;

/// Jacob's drug runs: a 15-slot state array inside the mission table; the script uses 10.
const DRUG_RUNS: usize = 16_325;
const DRUG_RUN_SLOTS: i32 = 15;
const DRUG_RUNS_USED: usize = 10;

const RANDOM_CHARACTER_TABLE: usize = 34_048;
const RANDOM_CHARACTER_DWORDS: usize = 9;

const EXOTIC_EXPORTS: usize = 64_548;
const EXOTIC_EXPORT_SLOTS: i32 = 10;

struct Globals<'a> {
    body: &'a [u8],
}

impl Globals<'_> {
    fn get(&self, index: usize) -> Option<i32> {
        i32_le(
            self.body,
            index.checked_mul(4)?.checked_add(FIRST_GLOBAL_AT)?,
        )
    }

    fn bytes(&self, index: usize, len: usize) -> Option<&[u8]> {
        let at = index.checked_mul(4)?.checked_add(FIRST_GLOBAL_AT)?;
        self.body.get(at..at.checked_add(len)?)
    }

    /// The elements of an array global, or `None` when its length is not `expected`.
    fn array(&self, index: usize, expected: i32) -> Option<usize> {
        (self.get(index)? == expected).then_some(index + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DrugRunState {
    NotDone,
    Delivered,
    Failed,
    /// A value the script never writes.
    Unknown,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct DrugRun {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub id: u8,
    pub state: DrugRunState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ExportState {
    NotDelivered,
    Delivered,
    /// The car or bike was wrecked on the way (`R10_F_C_DEAD`).
    Destroyed,
    /// The job failed with the vehicle intact (`R10_F_C_LOST`).
    Lost,
    /// The player died or was arrested on the job.
    WastedOrBusted,
    Unknown,
}

/// One of Brucie's ten exotic exports. Which car each slot asks for is shuffled per
/// playthrough and kept outside the globals, so only the slot's state is known.
#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct ExoticExport {
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 10)))]
    pub slot: u8,
    pub state: ExportState,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct MostWantedTarget {
    /// The record's index in the police database.
    #[cfg_attr(feature = "schemas", schemars(range(max = 99)))]
    pub id: u8,
    /// The first and last name GXT keys without their `PD_` prefix (`LYLE`, `RIVAS`); the
    /// text table that spells them out is not in any public dump.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[A-Z0-9_]{1,13}$")))]
    pub first_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[A-Z0-9_]{1,13}$")))]
    pub last_name: Option<String>,
    pub killed: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct RandomCharacter {
    /// Script id minus 38.
    #[cfg_attr(feature = "schemas", schemars(range(max = 13)))]
    pub id: u8,
    #[cfg_attr(feature = "schemas", schemars(regex(pattern = r"^[a-z]{1,16}$")))]
    pub name: &'static str,
    /// Encounters the character has.
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub encounters: u8,
    pub met: bool,
    /// The script still lets the character appear.
    pub can_appear: bool,
    /// The encounter the character offers next (1-3), when started and not finished.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(range(min = 1, max = 3)))]
    pub next_encounter: Option<u8>,
    pub finished: bool,
}

#[derive(Debug, Serialize)]
#[cfg_attr(feature = "schemas", derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub struct Checklists {
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 14, max = 14)))]
    pub random_characters: Option<Vec<RandomCharacter>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 30, max = 30)))]
    pub most_wanted: Option<Vec<MostWantedTarget>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 10, max = 10)))]
    pub drug_runs: Option<Vec<DrugRun>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schemas", schemars(length(min = 10, max = 10)))]
    pub exotic_exports: Option<Vec<ExoticExport>>,
}

/// The checklists of an IV save; `None` for other script layouts.
pub fn checklists(scripts_body: &[u8]) -> Option<Checklists> {
    if i32_le(scripts_body, COUNT_AT)? != IV_GLOBAL_COUNT as i32 {
        return None;
    }
    let globals = Globals { body: scripts_body };
    Some(Checklists {
        random_characters: random_characters(&globals),
        most_wanted: most_wanted(&globals),
        drug_runs: drug_runs(&globals),
        exotic_exports: exotic_exports(&globals),
    })
}

fn random_characters(globals: &Globals) -> Option<Vec<RandomCharacter>> {
    let first = globals.array(RANDOM_CHARACTER_TABLE, RANDOM_CHARACTERS.len() as i32)?;
    RANDOM_CHARACTERS
        .iter()
        .enumerate()
        .map(|(id, &(name, encounters))| {
            let field = |dword: usize| globals.get(first + id * RANDOM_CHARACTER_DWORDS + dword);
            // Dword 7 is the encounter in play (99 once done); dword 8 is cleared on meeting.
            let stage = field(7)?;
            Some(RandomCharacter {
                id: id as u8,
                name,
                encounters,
                met: field(8)? == 0,
                can_appear: field(0)? != 0,
                next_encounter: u8::try_from(stage)
                    .ok()
                    .filter(|&stage| (1..=encounters).contains(&stage)),
                finished: stage == 99,
            })
        })
        .collect()
}

fn most_wanted(globals: &Globals) -> Option<Vec<MostWantedTarget>> {
    if globals.get(POLICE_RECORDS_USED)? != POLICE_RECORDS_IN_IV {
        return None;
    }
    let first = globals.array(POLICE_RECORDS, POLICE_RECORD_CAPACITY)?;
    let name = |record: usize, at: usize| -> Option<String> {
        let raw = globals.bytes(record + at / 4, NAME_LEN)?;
        let end = raw.iter().position(|&byte| byte == 0).unwrap_or(raw.len());
        let key = std::str::from_utf8(raw.get(..end)?)
            .ok()?
            .strip_prefix("PD_")?;
        let valid = !key.is_empty()
            && key
                .bytes()
                .all(|byte| byte.is_ascii_uppercase() || byte.is_ascii_digit() || byte == b'_');
        valid.then(|| key.to_owned())
    };
    let targets: Vec<MostWantedTarget> = (0..POLICE_RECORDS_IN_IV as usize)
        .filter_map(|id| {
            let record = first + id * POLICE_RECORD_DWORDS;
            (globals.get(record + RECORD_MOST_WANTED / 4)? == 1).then(|| MostWantedTarget {
                id: id as u8,
                first_name: name(record, RECORD_FIRST_NAME),
                last_name: name(record, RECORD_LAST_NAME),
                killed: globals
                    .get(record + RECORD_KILLED / 4)
                    .is_some_and(|value| value != 0),
            })
        })
        .collect();
    (targets.len() == MOST_WANTED).then_some(targets)
}

fn drug_runs(globals: &Globals) -> Option<Vec<DrugRun>> {
    let first = globals.array(DRUG_RUNS, DRUG_RUN_SLOTS)?;
    (0..DRUG_RUNS_USED)
        .map(|index| {
            let state = match globals.get(first + index)? {
                0 => DrugRunState::NotDone,
                1 => DrugRunState::Delivered,
                2 => DrugRunState::Failed,
                _ => DrugRunState::Unknown,
            };
            Some(DrugRun {
                id: index as u8 + 1,
                state,
            })
        })
        .collect()
}

fn exotic_exports(globals: &Globals) -> Option<Vec<ExoticExport>> {
    let first = globals.array(EXOTIC_EXPORTS, EXOTIC_EXPORT_SLOTS)?;
    (0..EXOTIC_EXPORT_SLOTS as usize)
        .map(|index| {
            let state = match globals.get(first + index)? {
                0 => ExportState::NotDelivered,
                2 => ExportState::Delivered,
                3 => ExportState::Destroyed,
                4 => ExportState::Lost,
                5 => ExportState::WastedOrBusted,
                _ => ExportState::Unknown,
            };
            Some(ExoticExport {
                slot: index as u8 + 1,
                state,
            })
        })
        .collect()
}
