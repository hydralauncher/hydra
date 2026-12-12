//! What the services need from the app: the database, the Hydra API, the user
//! data folder, whether a game is running, and where to send events.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use hydra_core::api::HydraApi;
use hydra_db::{keys, Db};
use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::{AutomaticSyncEvent, GameId};

/// Events the services send to the UI.
#[derive(Clone, Debug)]
pub enum Event {
    /// An automatic sync's progress or outcome.
    AutomaticSync(AutomaticSyncEvent),
    /// A game's automatic sync mode changed.
    AutomaticSyncModeChanged { game_id: GameId, mode: &'static str },
    /// The library changed (an executable path was cleared).
    LibraryChanged,
}

pub struct Ctx {
    pub db: Arc<Db>,
    pub api: Arc<HydraApi>,
    /// Hydra's data folder.
    pub user_data: PathBuf,
    /// The temp folder.
    pub temp_dir: PathBuf,
    pub is_game_running: Box<dyn Fn(&GameId) -> bool + Send + Sync>,
    pub emit: Box<dyn Fn(Event) + Send + Sync>,
}

static CTX: OnceLock<Arc<Ctx>> = OnceLock::new();

pub fn init(ctx: Ctx) {
    let _ = CTX.set(Arc::new(ctx));
}

/// The app's context (panics before [`init`]).
pub fn ctx() -> Arc<Ctx> {
    CTX.get().cloned().expect("hydra_cloud_save::init")
}

pub fn try_ctx() -> Option<Arc<Ctx>> {
    CTX.get().cloned()
}

impl Ctx {
    pub fn user(&self) -> Option<Value> {
        self.db.get::<Value>(keys::USER)
    }

    /// The signed-in user's id (every per-user key starts with it).
    pub fn user_id(&self) -> Result<String> {
        self.user()
            .and_then(|u| u.get("id").and_then(Value::as_str).map(str::to_string))
            .filter(|id| !id.is_empty())
            .ok_or_else(|| Error::new("Cloud save sync requires a signed-in user"))
    }

    pub fn is_logged_in(&self) -> bool {
        self.api.is_logged_in()
    }

    /// Whether the subscription's `expiresAt` is in the future.
    pub fn has_active_subscription(&self) -> bool {
        let expires = self
            .user()
            .and_then(|u| u.pointer("/subscription/expiresAt").cloned())
            .and_then(|v| v.as_str().map(str::to_string));
        expires
            .and_then(|e| crate::contract::parse_date_ms(&e))
            .is_some_and(|ms| ms > chrono::Utc::now().timestamp_millis())
    }

    pub fn assert_subscription(&self) -> Result<()> {
        if !self.is_logged_in() {
            return Err(Error::new("user not logged in"));
        }
        if !self.has_active_subscription() {
            return Err(Error::new("user does not have hydra cloud subscription"));
        }
        Ok(())
    }

    pub fn can_access(&self) -> bool {
        self.is_logged_in() && self.has_active_subscription()
    }

    /// The game's record in the games sublevel.
    pub fn game(&self, game: &GameId) -> Option<Value> {
        self.db.get_in::<Value>(keys::GAMES, &game.level_key())
    }

    /// The library's record, else an installed recompilation port's own record
    /// ([`crate::recompilation::cloud_save_game`]).
    pub fn cloud_save_game(&self, game: &GameId) -> Option<Value> {
        self.game(game)
            .or_else(|| crate::recompilation::cloud_save_game(self, game))
    }

    pub fn put_game(&self, game: &GameId, value: &Value) -> Result<()> {
        Ok(self.db.put_in(keys::GAMES, &game.level_key(), value)?)
    }

    pub fn game_running(&self, game: &GameId) -> bool {
        (self.is_game_running)(game)
    }
}

/// A string field of a game record (`game.executablePath` etc.), empty as None.
pub fn game_str<'a>(game: Option<&'a Value>, key: &str) -> Option<&'a str> {
    game.and_then(|g| g.get(key))
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
}
