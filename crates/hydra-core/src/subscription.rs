//! The stored user's Hydra Cloud subscription, for the features that need it
//! (emulation saves, souvenirs).

use hydra_db::{Db, keys};
use serde_json::Value;

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or_default()
}

/// `user.subscription.expiresAt` is in the future.
pub fn is_active(user: &Value) -> bool {
    user.get("subscription")
        .and_then(|s| s.get("expiresAt"))
        .and_then(Value::as_str)
        .and_then(crate::library::parse_iso_millis)
        .is_some_and(|expires| expires > now_ms())
}

/// The stored user's subscription is active (`expiresAt` in the future): the
/// cached `userDetails` in localStorage, else the `user` LevelDB key.
pub fn has_active_subscription(db: &Db) -> bool {
    db.get_in::<String>(keys::LOCAL_STORAGE, "userDetails")
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .or_else(|| db.get::<Value>(keys::USER))
        .is_some_and(|user| is_active(&user))
}
