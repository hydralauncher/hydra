//! Where the windows draw (Windows): on the GPU, or on the CPU through WARP.
//! The `renderingMode` preference is read once at startup, before the GPU
//! library creates its devices, so a change applies after a restart.
//!
//! Automatic (the default) draws on the GPU unless it is an AMD GPU on AMD's
//! legacy driver (Radeon HD 5000 to R9 Fury, the APUs up to Stoney Ridge),
//! which draws Hydra's text and pictures wrong (hydralauncher/hydra#3273).

use serde_json::Value;

/// The preference: "auto" (or unset), "gpu" or "software".
pub const PREF: &str = "renderingMode";

pub const AUTO: &str = "auto";
pub const GPU: &str = "gpu";
pub const SOFTWARE: &str = "software";

/// The mode `PREF` holds, "auto" when unset or unknown.
pub fn mode(stored: Option<&Value>) -> &'static str {
    match stored.and_then(Value::as_str) {
        Some(GPU) => GPU,
        Some(SOFTWARE) => SOFTWARE,
        _ => AUTO,
    }
}

/// Hands the stored mode to the GPU library. Call before the application
/// starts.
pub fn apply_at_startup(prefs: &Value) {
    #[cfg(windows)]
    {
        use gpui_windows::RenderingMode;
        let chosen = mode(prefs.get(PREF));
        gpui_windows::set_rendering_mode(match chosen {
            GPU => RenderingMode::Hardware,
            SOFTWARE => RenderingMode::Software,
            _ => RenderingMode::Auto,
        });
        if chosen != AUTO {
            log::info!("Rendering mode: {chosen}");
        }
    }
    #[cfg(not(windows))]
    let _ = prefs;
}

/// The GPU Automatic passed over for the CPU (an AMD GPU on AMD's legacy
/// driver), by name.
pub fn skipped_legacy_gpu() -> Option<String> {
    #[cfg(windows)]
    {
        gpui_windows::skipped_legacy_gpu()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn unset_and_unknown_modes_are_automatic() {
        assert_eq!(mode(None), AUTO);
        assert_eq!(mode(Some(&Value::Null)), AUTO);
        assert_eq!(mode(Some(&json!("vulkan"))), AUTO);
        assert_eq!(mode(Some(&json!(true))), AUTO);
        // the startup read: no preferences stored yet
        assert_eq!(mode(Value::Null.get(PREF)), AUTO);
    }

    #[test]
    fn stored_modes_are_read() {
        assert_eq!(mode(Some(&json!(GPU))), GPU);
        assert_eq!(mode(Some(&json!(SOFTWARE))), SOFTWARE);
        assert_eq!(mode(Some(&json!(AUTO))), AUTO);
        assert_eq!(mode(json!({ PREF: SOFTWARE }).get(PREF)), SOFTWARE);
    }
}
