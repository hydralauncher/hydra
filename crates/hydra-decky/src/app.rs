//! One command's view of the launcher: its database, its session and the
//! cloud save services' context.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use hydra_cloud_save::Ctx;
use hydra_cloud_save::model::GameId;
use hydra_core::api::{HydraApi, Options};
use hydra_db::{Db, keys};
use serde_json::{Value, json};

use crate::running;
use crate::state::State;
use crate::{Res, fail, usage};

/// How long a command waits for another command's (or a closing launcher's)
/// hold on the database.
const OPEN_ATTEMPTS: u32 = 40;
const OPEN_PAUSE: Duration = Duration::from_millis(250);

pub struct App {
    pub db: Arc<Db>,
    pub api: Arc<HydraApi>,
    pub user_data: PathBuf,
    pub state_dir: PathBuf,
    pub state: RefCell<State>,
}

/// The launcher's database and its user data folder. While another process
/// holds the database, it is tried `attempts` times.
pub fn open_database(attempts: u32) -> Res<(Arc<Db>, PathBuf)> {
    let Some(user_data) = hydra_db::paths::native_user_data() else {
        return fail("launcher_missing", "no home folder");
    };
    let name = hydra_db::paths::database_name(&hydra_core::config::api_url());
    let path = user_data.join(name);
    // Db::open creates a missing database: Hydra never ran here then.
    if !path.join("CURRENT").is_file() {
        return fail(
            "launcher_missing",
            format!("no Hydra data at {}", path.display()),
        );
    }
    let mut opened = Db::open(&path);
    for _ in 1..attempts {
        if opened.is_ok() {
            break;
        }
        std::thread::sleep(OPEN_PAUSE);
        opened = Db::open(&path);
    }
    match opened {
        Ok(db) => Ok((Arc::new(db), user_data)),
        Err(error) => fail("launcher_running", error.to_string()),
    }
}

impl App {
    pub fn open(state_dir: &Path) -> Res<App> {
        hydra_core::logger::init(&state_dir.join("logs"));
        hydra_store::init_tls();
        let (db, user_data) = open_database(OPEN_ATTEMPTS)?;
        let api = Arc::new(HydraApi::new(db.clone(), hydra_store::http_client()));
        usage::collect(&db, &api, state_dir);
        if !api.is_logged_in() {
            return fail("signed_out", "no Hydra session in the launcher's data");
        }
        Ok(App {
            db,
            api,
            user_data,
            state_dir: state_dir.to_path_buf(),
            state: RefCell::new(State::load(state_dir)),
        })
    }

    /// The cloud save services' context. A sync never touches a running
    /// game; whether one runs is checked each time (the context is made once
    /// per process, and a session can start or end after).
    pub fn cloud_ctx(&self) -> Arc<Ctx> {
        let db = self.db.clone();
        let state_dir = self.state_dir.clone();
        hydra_cloud_save::init(Ctx {
            db: self.db.clone(),
            api: self.api.clone(),
            user_data: self.user_data.clone(),
            temp_dir: std::env::temp_dir(),
            is_game_running: Box::new(move |game: &GameId| {
                running::is_running(&db, &state_dir, game)
            }),
            emit: Box::new(|_| {}),
        });
        hydra_cloud_save::ctx::ctx()
    }

    /// `GET /profile/me` into the stored user (the subscription the cloud
    /// saves check is read from it).
    pub fn refresh_user(&self) {
        let me = self.api.get(
            "/profile/me",
            &hydra_core::api::me_query(),
            Options::default(),
        );
        match me {
            Ok(me) if me.is_object() => {
                if let Err(error) = self.db.put(keys::USER, &me) {
                    log::error!("store user: {error}");
                }
            }
            Ok(_) => {}
            Err(error) => log::warn!("profile/me: {error:?}"),
        }
    }

    pub fn status(&self) -> Res<Value> {
        self.refresh_user();
        let user: Option<Value> = self.db.get(keys::USER);
        let text = |name: &str| {
            user.as_ref()
                .and_then(|u| u.get(name))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        let ctx = self.cloud_ctx();
        Ok(json!({
            "displayName": text("displayName"),
            "username": text("username"),
            "profileImageUrl": text("profileImageUrl"),
            "hasCloud": ctx.has_active_subscription(),
            "running": self.state.borrow().running(),
            "notCounting": self.state.borrow().not_counting(),
        }))
    }
}
