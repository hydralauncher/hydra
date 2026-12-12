//! Game constants the save does not carry itself.

/// XP from each level to the next (`level_xp[]` in the game's `def/economy_data_xp.sii`, game
/// 1.62; the same 30 steps in TS-SE-Tool and truck-save-editor). Past the last step every level
/// costs the last step again, so there is no level cap.
pub const LEVEL_STEPS: [u64; 30] = [
    200, 500, 700, 900, 1000, 1100, 1300, 1600, 1700, 2100, 2300, 2600, 2700, 2900, 3000, 3100,
    3400, 3700, 4000, 4300, 4600, 4700, 4900, 5200, 5700, 5900, 6000, 6200, 6600, 6800,
];

// The schema's level cap, 631628, is `level(u32::MAX)`: `experience_points` is a u32.

/// The level some XP reaches, and the XP earned into it.
pub fn level(experience: u64) -> (u32, u64) {
    let mut remaining = experience;
    for (index, step) in LEVEL_STEPS.iter().enumerate() {
        if remaining < *step {
            return (index as u32, remaining);
        }
        remaining -= step;
    }
    let last = LEVEL_STEPS[LEVEL_STEPS.len() - 1];
    let beyond = u32::try_from(remaining / last).unwrap_or(u32::MAX);
    (
        (LEVEL_STEPS.len() as u32).saturating_add(beyond),
        remaining % last,
    )
}

/// Offence kinds in the order of `police_offence_log.offence_total_counts[]` and of a detailed
/// entry's `type`: the SCS telemetry SDK's `fine.offence` values in its order
/// (truck-save-editor `wrapped/src/summary.rs`, MIT). The corpus agrees on index 5:
/// `red_light_fine_count` equals it in 274 of 298 saves.
pub const OFFENCES: [&str; 14] = [
    "crash",
    "avoid_sleeping",
    "wrong_way",
    "speeding_camera",
    "no_lights",
    "red_signal",
    "speeding",
    "avoid_weighing",
    "illegal_trailer",
    "avoid_inspection",
    "illegal_border_crossing",
    "hard_shoulder_violation",
    "damaged_vehicle_usage",
    "generic",
];

pub fn offence(index: usize) -> &'static str {
    OFFENCES.get(index).copied().unwrap_or("unknown")
}

/// Garage `status`: 0 not owned, 2 small (3 slots), 3 large (5 slots), 6 tiny (1 slot)
/// (TS-SE-Tool `Garages.cs`, Apache-2.0; slot counts checked on the corpus).
pub fn garage_size(status: u64) -> &'static str {
    match status {
        6 => "tiny",
        2 => "small",
        3 => "large",
        _ => "unknown",
    }
}

/// Delivery log `params[18]` (truck-save-editor `save/src/statistics.rs`, MIT, plus the
/// Special Transport kind seen in the corpus).
pub fn job_kind(token: &str) -> &'static str {
    match token {
        "quick" => "quick_job",
        "compn" => "freight_market",
        "on_compn" => "external_contract",
        "freerm" => "free_roam",
        "spec_oversize" => "special_transport",
        _ => "other",
    }
}

/// Save folder names the game uses for its own slots; numbered folders are the player's.
pub fn save_kind(slot: &str) -> &'static str {
    if !slot.is_empty() && slot.bytes().all(|byte| byte.is_ascii_digit()) {
        return "manual";
    }
    let base = slot.trim_end_matches(|c: char| c.is_ascii_digit() || c == '_');
    match base {
        "autosave" => "autosave",
        "autosave_drive" => "autosave_drive",
        "autosave_job" => "autosave_job",
        "multiplayer_backup" => "multiplayer_backup",
        "quicksave" => "quicksave",
        _ => "other",
    }
}
