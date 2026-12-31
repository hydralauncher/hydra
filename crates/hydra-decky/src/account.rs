//! The signed-in account, as the panel shows it: who it is, the totals of its
//! profile, and where its Hydra Cloud subscription stands.

use hydra_core::api::Options;
use hydra_core::checkout::{self, CheckoutOptions};
use hydra_core::{config, library_sync};
use hydra_db::keys;
use serde_json::{Value, json};

use crate::app::App;
use crate::{Res, fail};

/// The backend runs one command at a time: a running game's wait meanwhile.
const TOTALS_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(4);

/// The account, asked from the API; without a connection, what the launcher's
/// data has of it.
pub fn view(app: &App) -> Value {
    app.refresh_user();
    let user: Value = app.db.get(keys::USER).unwrap_or(Value::Null);
    let text = |name: &str| user.get(name).and_then(Value::as_str);
    let now = chrono::Utc::now().timestamp_millis();
    json!({
        "id": text("id"),
        "displayName": text("displayName"),
        "username": text("username"),
        "profileImageUrl": text("profileImageUrl"),
        "backgroundImageUrl": text("backgroundImageUrl"),
        "createdAt": text("createdAt"),
        "hasCloud": app.cloud_ctx().has_active_subscription(),
        "cloudEndsAt": cloud_end(&user),
        "cloudRenews": cloud_renews(&user, now),
    })
}

/// The account with its profile's totals, for the account page alone: nothing
/// else waits for them.
pub fn with_totals(app: &App) -> Value {
    let mut account = view(app);
    let totals = account["id"]
        .as_str()
        .map(|id| profile_totals(app, id))
        .unwrap_or_default();
    account["games"] = json!(totals.get("libraryCount"));
    account["playTimeInSeconds"] = json!(totals.pointer("/totalPlayTimeInSeconds/value"));
    account
}

/// The profile's own totals. The library's records would add up to less: they
/// hold no playtime of Steam's.
fn profile_totals(app: &App, id: &str) -> Value {
    let options = Options {
        needs_auth: true,
        timeout: Some(TOTALS_TIMEOUT),
    };
    app.api
        .get(&format!("/users/{id}/stats"), &[], options)
        .unwrap_or_else(|error| {
            log::warn!("profile totals: {error:?}");
            Value::Null
        })
}

/// When Hydra Cloud ends, ended, or is next paid: `None` for an account that
/// never had it.
fn cloud_end(user: &Value) -> Option<&str> {
    let expires = user.pointer("/subscription/expiresAt")?;
    library_sync::date_ms(expires)?;
    expires.as_str()
}

/// Whether the subscription pays itself again at its end (the launcher's
/// rule: still running, and its status active).
fn cloud_renews(user: &Value, now_ms: i64) -> bool {
    let Some(subscription) = user.get("subscription") else {
        return false;
    };
    let running = subscription
        .get("expiresAt")
        .and_then(library_sync::date_ms)
        .is_some_and(|end| end > now_ms);
    running && subscription.get("status").and_then(Value::as_str) == Some("active")
}

/// The checkout page, signed in as this account (the launcher's own button).
pub fn checkout(app: &App) -> Res<Value> {
    let auth: Value = app.db.get(keys::AUTH).unwrap_or(Value::Null);
    let Some(refresh_token) = auth.get("refreshToken").and_then(Value::as_str) else {
        return fail("signed_out", "no refresh token");
    };
    let body = json!({ "refreshToken": refresh_token });
    let answer = match app.api.post("/auth/payment", &body, Options::default()) {
        Ok(answer) => answer,
        Err(error) => return fail("offline", format!("{error:?}")),
    };
    let Some(token) = answer.get("accessToken").and_then(Value::as_str) else {
        return fail("checkout_failed", "no payment token");
    };
    let preferences: Value = app.db.get(keys::USER_PREFERENCES).unwrap_or(Value::Null);
    let usage_data = preferences.get("usageAnalytics").and_then(Value::as_bool) != Some(false);
    let base = config::checkout_url();
    match checkout::checkout_url(&base, &CheckoutOptions::default(), token, usage_data) {
        Some(url) => Ok(json!({ "url": url.as_str() })),
        None => fail("checkout_failed", format!("bad checkout address: {base:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_798_588_800_000; // 2026-12-30

    fn user(status: &str, expires: &str) -> Value {
        json!({ "subscription": { "status": status, "expiresAt": expires } })
    }

    #[test]
    fn cloud_ends() {
        let soon = "2027-01-05T00:00:00.000Z";
        let far = "2099-11-02T00:00:00.000Z";
        assert_eq!(cloud_end(&user("active", soon)), Some(soon));
        assert_eq!(cloud_end(&user("cancelled", far)), Some(far));
        assert_eq!(cloud_end(&json!({ "subscription": null })), None);
        assert_eq!(cloud_end(&Value::Null), None);
    }

    #[test]
    fn cloud_renewal() {
        let soon = "2027-01-05T00:00:00.000Z";
        assert!(cloud_renews(&user("active", soon), NOW));
        assert!(!cloud_renews(&user("cancelled", soon), NOW));
        assert!(!cloud_renews(
            &user("active", "2026-11-05T00:00:00.000Z"),
            NOW
        ));
        assert!(!cloud_renews(&json!({ "subscription": null }), NOW));
    }
}
