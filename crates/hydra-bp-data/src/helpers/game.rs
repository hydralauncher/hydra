//! Achievement progress and the game routes.

/// The prefix of Big Picture's paths. The shell's router drops it
/// (`Route::parse`), so either form navigates.
pub const BASE_PATH: &str = "/big-picture";

/// "3/40" and 0.075, or nothing without achievements.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AchievementProgress {
    pub label: Option<String>,
    pub value: Option<f64>,
}

pub fn achievement_progress(
    achievement_count: Option<f64>,
    unlocked_achievement_count: Option<f64>,
) -> AchievementProgress {
    let total = achievement_count.unwrap_or(0.0);
    if total <= 0.0 {
        return AchievementProgress::default();
    }
    let unlocked = unlocked_achievement_count.unwrap_or(0.0);
    AchievementProgress {
        label: Some(format!("{}/{}", js_number(unlocked), js_number(total))),
        value: Some(unlocked / total),
    }
}

/// A count as text: a whole number without a fraction.
fn js_number(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e15 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

/// One value in application/x-www-form-urlencoded form.
fn form_encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// `/big-picture/game/steam/10?title=Half-Life`.
pub fn game_details_path(shop: &str, object_id: &str, title: Option<&str>) -> String {
    let query = title
        .filter(|t| !t.is_empty())
        .map(|t| format!("?title={}", form_encode(t)))
        .unwrap_or_default();
    format!("{BASE_PATH}/game/{shop}/{object_id}{query}")
}

pub fn game_achievements_path(shop: &str, object_id: &str) -> String {
    format!("{BASE_PATH}/game/{shop}/{object_id}/achievements")
}

/// "steam:10" by default.
pub fn game_identity_key(shop: &str, object_id: &str, separator: Option<&str>) -> String {
    format!("{shop}{}{object_id}", separator.unwrap_or(":"))
}
