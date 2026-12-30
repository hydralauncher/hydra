//! "Share usage data" in Settings > General: the one switch for Hydra's usage
//! and error events, the desktop app's and the Decky plugin's.

use hydra_db::{Db, keys};
use serde_json::{Map, Value};

/// The preference. Missing means on.
pub const PREF: &str = "usageAnalytics";

pub fn enabled(prefs: &Map<String, Value>) -> bool {
    prefs.get(PREF).and_then(Value::as_bool) != Some(false)
}

/// The switch as `prefs`, read from `db`, has it. Preferences that are there
/// and can't be read may hold a switch that is off.
pub fn starts_on(db: &Db, prefs: &Value) -> bool {
    match prefs.as_object() {
        Some(prefs) => enabled(prefs),
        None => db.get_utf8(keys::USER_PREFERENCES).is_none(),
    }
}
