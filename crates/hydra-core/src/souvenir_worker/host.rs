//! The worker's real [`Host`]: the Hydra API, the presigned upload, the
//! stored user and the files; and the dry run.
//!
//! `HYDRA_SOUVENIR_DRY_RUN=1` (also on with `HYDRA_LIBRARY_SYNC_DRY_RUN` and
//! the dev mock): the upload reservation, the picture's PUT and the
//! achievements' PUT are answered here and logged, never sent. The answers
//! are what the API gives a successful upload: a reservation with an upload
//! URL, then `{ shop, objectId, achievements, souvenirs: [{ clientId, id }] }`
//! with the sent achievements and a `dry-run-<clientId>` souvenir id.
//! `HYDRA_SOUVENIR_DRY_RUN=<error code>` answers the reservation with a 400
//! carrying that code instead (for example
//! `subscription/active-subscription-required` pauses the queue,
//! `achievements/souvenir-not-found` stops a record,
//! `achievements/souvenir-limit-reached` sends the achievements alone).

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use hydra_db::{Db, keys};
use serde_json::{Value, json};

use super::{Event, Host, SouvenirError};
use crate::api::{ApiError, HydraApi, Options};
use crate::dry_run;

/// How long the achievements' PUT may take.
const SYNC_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);

/// What the app does with the worker's news.
pub trait Hooks: Send + Sync {
    /// Hands the worker's status and results to the UI.
    fn publish(&self, event: Event);
    /// Merges the answer into the achievements in memory and refreshes the
    /// pages showing the game.
    fn synced(&self, response: &Value, generation: Option<u64>);
}

pub struct ApiHost {
    db: Arc<Db>,
    api: Arc<HydraApi>,
    http: reqwest::blocking::Client,
    hooks: Box<dyn Hooks>,
    generation: Mutex<Option<u64>>,
}

impl ApiHost {
    pub fn new(
        db: Arc<Db>,
        api: Arc<HydraApi>,
        http: reqwest::blocking::Client,
        hooks: Box<dyn Hooks>,
    ) -> Self {
        ApiHost {
            db,
            api,
            http,
            hooks,
            generation: Mutex::new(None),
        }
    }

    /// The stored user: `userDetails` in the local storage, else the `user` key.
    fn user(&self) -> Option<Value> {
        self.db
            .get_in::<String>(keys::LOCAL_STORAGE, "userDetails")
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
            .or_else(|| self.db.get::<Value>(keys::USER))
    }
}

fn user_id(user: &Value) -> Option<String> {
    user.get("id")
        .and_then(Value::as_str)
        .filter(|id| !id.is_empty())
        .map(str::to_string)
}

fn subscription_expiry(user: &Value) -> Option<i64> {
    user.get("subscription")
        .and_then(|s| s.get("expiresAt"))
        .and_then(Value::as_str)
        .and_then(crate::library::parse_iso_millis)
        .filter(|at| *at > 0)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

/// A missing file is a missing screenshot; any other error keeps its text.
fn io_error(error: &std::io::Error) -> SouvenirError {
    if error.kind() == std::io::ErrorKind::NotFound {
        return SouvenirError::MissingScreenshot;
    }
    SouvenirError::Other(error.to_string())
}

/// The dry run's answer to the achievements' PUT.
pub fn dry_run_sync_answer(game_key: &str, body: &Value) -> Value {
    let (shop, object_id) = game_key.split_once(':').unwrap_or((game_key, ""));
    let achievements = body.get("achievements").cloned().unwrap_or(json!([]));
    let mut answer = json!({ "shop": shop, "objectId": object_id, "achievements": achievements });
    if let Some(souvenirs) = body.get("souvenirs").and_then(Value::as_array) {
        answer["souvenirs"] = souvenirs
            .iter()
            .filter_map(|s| s.get("clientId").and_then(Value::as_str))
            .map(|id| json!({ "clientId": id, "id": format!("dry-run-{id}") }))
            .collect();
    }
    answer
}

impl Host for ApiHost {
    fn now(&self) -> i64 {
        now_ms()
    }

    fn sleep(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    fn owner(&self) -> Option<String> {
        if !self.api.is_logged_in() {
            return None;
        }
        self.user().as_ref().and_then(user_id)
    }

    fn is_session_of(&self, owner: &str) -> bool {
        self.api
            .auth_context()
            .is_some_and(|context| context.user_id == owner)
    }

    fn subscription_expires_at(&self, owner: &str) -> Option<i64> {
        let user = self.user()?;
        (user_id(&user).as_deref() == Some(owner))
            .then(|| subscription_expiry(&user))
            .flatten()
    }

    fn refresh_user(&self) -> Option<(String, bool)> {
        let user = self
            .api
            .get("/profile/me", &crate::api::me_query(), Options::default())
            .map_err(|e| log::error!(target: "achievements", "souvenir retry: profile/me: {e}"))
            .ok()?;
        let active = subscription_expiry(&user).is_some_and(|at| at > now_ms());
        Some((user_id(&user)?, active))
    }

    fn game(&self, game_key: &str) -> Option<Value> {
        self.db.get_in(keys::GAMES, game_key)
    }

    fn catalogue(&self, game_key: &str) -> Option<Vec<Value>> {
        let (shop, object_id) = game_key.split_once(':')?;
        crate::achievement_store::game_achievement_data(
            &self.api,
            &self.db,
            crate::achievement_store::memory(),
            shop,
            object_id,
            false,
        )
        .map_err(|e| log::error!(target: "achievements", "souvenir catalogue {game_key}: {e}"))
        .ok()
    }

    fn read_screenshot(&self, path: &str) -> Result<Vec<u8>, SouvenirError> {
        std::fs::read(path).map_err(|e| io_error(&e))
    }

    fn remove_file(&self, path: &str) -> std::io::Result<()> {
        match std::fs::remove_file(path) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
            other => other,
        }
    }

    fn modified(&self, path: &str) -> Option<SystemTime> {
        std::fs::metadata(path).and_then(|m| m.modified()).ok()
    }

    fn authorize(&self, body: &Value) -> Result<Value, SouvenirError> {
        if dry_run::souvenirs() {
            let client_id = body
                .get("clientId")
                .and_then(Value::as_str)
                .unwrap_or_default();
            log::info!(
                target: "achievements",
                "[souvenir dry run] POST /presigned-urls/achievement-image {body}"
            );
            if let Some(code) = dry_run::souvenir_failure() {
                return Err(SouvenirError::Http(ApiError::Status {
                    status: 400,
                    body: Some(json!({ "code": code, "message": code })),
                }));
            }
            return Ok(json!({
                "imageKey": format!("dry-run/{client_id}"),
                "presignedUrl": format!("dry-run://achievement-image/{client_id}"),
                "status": "pending",
                "expiresAt": null,
            }));
        }
        self.api
            .post(
                "/presigned-urls/achievement-image",
                body,
                Options::default(),
            )
            .map_err(SouvenirError::from)
    }

    fn upload(&self, url: &str, image: Vec<u8>) -> Result<(), SouvenirError> {
        if dry_run::souvenirs() || url.starts_with("dry-run://") {
            log::info!(
                target: "achievements",
                "[souvenir dry run] skipped the upload of {} bytes",
                image.len()
            );
            return Ok(());
        }
        let response = self
            .http
            .put(url)
            .header("Content-Type", "image/jpeg")
            .body(image)
            .send()
            .map_err(|e| SouvenirError::Http(ApiError::Network(e.without_url().to_string())))?;
        let status = response.status().as_u16();
        if (200..300).contains(&status) {
            return Ok(());
        }
        let body = response
            .text()
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok());
        Err(SouvenirError::Http(ApiError::Status { status, body }))
    }

    fn synchronize(&self, game_key: &str, body: &Value) -> Result<Value, SouvenirError> {
        if dry_run::souvenirs() {
            log::info!(
                target: "achievements",
                "[souvenir dry run] PUT /profile/games/achievements {body}"
            );
            return Ok(dry_run_sync_answer(game_key, body));
        }
        // one achievement PUT at a time
        let _request = crate::achievement_watcher::request_lock();
        if let Some((shop, object_id)) = game_key.split_once(':')
            && let Ok(mut generation) = self.generation.lock()
        {
            *generation =
                Some(crate::achievement_store::memory().reset_generation(shop, object_id));
        }
        self.api
            .put(
                "/profile/games/achievements",
                body,
                Options {
                    needs_auth: true,
                    timeout: Some(SYNC_REQUEST_TIMEOUT),
                },
            )
            .map_err(SouvenirError::from)
    }

    fn synced(&self, response: &Value) {
        let generation = self.generation.lock().ok().and_then(|mut g| g.take());
        self.hooks.synced(response, generation);
    }

    fn publish(&self, event: Event) {
        self.hooks.publish(event);
    }
}
