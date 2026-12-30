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

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// A subscription Hydra gave for good still has an end, decades away. An end
/// this far off is none.
const NO_END_MS: i64 = 10 * 365 * DAY_MS;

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
        "createdAt": text("createdAt"),
        "hasCloud": app.cloud_ctx().has_active_subscription(),
        "cloudEndsAt": cloud_end(&user, now),
        "cloudRenewsAt": cloud_renewal(&user, now),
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

/// When Hydra Cloud ends, or ended: `None` for an account that never had it,
/// or whose subscription renews by itself or has no real end.
fn cloud_end(user: &Value, now_ms: i64) -> Option<&str> {
    let subscription = user.get("subscription")?;
    let expires = subscription.get("expiresAt")?;
    let left = library_sync::date_ms(expires)? - now_ms;
    let renews = subscription.get("status").and_then(Value::as_str) == Some("active");
    if left > 0 && (renews || left > NO_END_MS) {
        return None;
    }
    expires.as_str()
}

/// When a subscription that renews by itself is next paid: `None` for any
/// other, and for an end too far off to be real.
fn cloud_renewal(user: &Value, now_ms: i64) -> Option<&str> {
    let subscription = user.get("subscription")?;
    let expires = subscription.get("expiresAt")?;
    let left = library_sync::date_ms(expires)? - now_ms;
    let renews = subscription.get("status").and_then(Value::as_str) == Some("active");
    if !renews || left <= 0 || left > NO_END_MS {
        return None;
    }
    expires.as_str()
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

    fn end(status: &str, expires: &str) -> Option<String> {
        let user = json!({ "subscription": { "status": status, "expiresAt": expires } });
        cloud_end(&user, NOW).map(str::to_string)
    }

    #[test]
    fn cloud_ends() {
        let soon = "2027-01-05T00:00:00.000Z";
        let past = "2026-11-05T00:00:00.000Z";
        assert_eq!(end("active", soon), None);
        assert_eq!(end("cancelled", soon).as_deref(), Some(soon));
        assert_eq!(end("active", past).as_deref(), Some(past));
        assert_eq!(end("cancelled", "2099-11-02T00:00:00.000Z"), None);
        assert_eq!(cloud_end(&json!({ "subscription": null }), NOW), None);
        assert_eq!(cloud_end(&Value::Null, NOW), None);
    }

    #[test]
    fn cloud_renews() {
        let renewal = |status: &str, expires: &str| {
            let user = json!({ "subscription": { "status": status, "expiresAt": expires } });
            cloud_renewal(&user, NOW).map(str::to_string)
        };
        let soon = "2027-01-05T00:00:00.000Z";
        assert_eq!(renewal("active", soon).as_deref(), Some(soon));
        assert_eq!(renewal("cancelled", soon), None);
        assert_eq!(renewal("active", "2026-11-05T00:00:00.000Z"), None);
        assert_eq!(renewal("active", "2099-11-02T00:00:00.000Z"), None);
        assert_eq!(cloud_renewal(&json!({ "subscription": null }), NOW), None);
    }
}
