//! The souvenir writes' requests, shared by the profile page's viewer and
//! Big Picture's souvenir lightbox (use-souvenir-actions, the lightbox's
//! visibility, report and delete). Each runs on a worker and answers on the
//! UI thread.

use gpui::App;
use hydra_core::api::Options;
use serde_json::{Value, json};

/// POST /users/:owner/souvenirs/:id/like (the toggle).
pub(crate) fn like(
    owner: &str,
    id: &str,
    done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let path = format!(
        "/users/{}/souvenirs/{}/like",
        crate::nav::encode(owner),
        crate::nav::encode(id)
    );
    crate::ui_thread::spawn(
        "souvenir-like",
        move || {
            api.post(&path, &Value::Null, Options::default())
                .map(|_| ())
                .map_err(|e| e.to_string())
        },
        done,
    );
}

/// PATCH /profile/souvenirs/:id/visibility.
pub(crate) fn set_visibility(
    id: &str,
    visibility: &'static str,
    done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let path = format!("/profile/souvenirs/{}/visibility", crate::nav::encode(id));
    crate::ui_thread::spawn(
        "souvenir-visibility",
        move || {
            api.patch(
                &path,
                &json!({ "visibility": visibility }),
                Options::default(),
            )
            .map(|_| ())
            .map_err(|e| e.to_string())
        },
        done,
    );
}

/// POST /users/:owner/souvenirs/:id/report: the HTTP status (201
/// reported, 404 gone, 429 rate limited; 0 without an answer) and the
/// error.
pub(crate) fn report(
    owner: &str,
    id: &str,
    reason: String,
    description: Option<String>,
    done: impl FnOnce((u16, Option<String>), &mut App) + Send + 'static,
) {
    let api = crate::app::api();
    let path = format!(
        "/users/{}/souvenirs/{}/report",
        crate::nav::encode(owner),
        crate::nav::encode(id)
    );
    let mut body = json!({ "reason": reason });
    if let Some(description) = description {
        body["description"] = Value::from(description);
    }
    crate::ui_thread::spawn(
        "souvenir-report",
        move || match api.post(&path, &body, Options::default()) {
            Ok(_) => (201u16, None),
            Err(hydra_core::api::ApiError::Status { status, .. }) => (status, None),
            Err(error) => (0, Some(error.to_string())),
        },
        done,
    );
}

/// DELETE /profile/souvenirs/:id, then the local asset
/// (deleteLocalSouvenirAsset: its screenshot file and record).
pub(crate) fn delete(id: &str, done: impl FnOnce(Result<(), String>, &mut App) + Send + 'static) {
    let (api, db) = (crate::app::api(), crate::app::db());
    let path = format!("/profile/souvenirs/{}", crate::nav::encode(id));
    let delete_id = id.to_string();
    crate::ui_thread::spawn(
        "souvenir-delete",
        move || {
            let result = api
                .delete(&path, Options::default())
                .map(|_| ())
                .map_err(|e| e.to_string());
            if result.is_ok() {
                let sublevel = hydra_db::keys::LOCAL_SOUVENIR_ASSETS;
                if let Some(asset) = db.get_in::<Value>(sublevel, &delete_id) {
                    let removed = asset
                        .get("screenshotPath")
                        .and_then(Value::as_str)
                        .map(|p| match std::fs::remove_file(p) {
                            Err(e) if e.kind() != std::io::ErrorKind::NotFound => false,
                            _ => true,
                        })
                        .unwrap_or(true);
                    if removed {
                        let _ = db.delete_in(sublevel, &delete_id);
                    }
                }
            }
            result
        },
        done,
    );
}
