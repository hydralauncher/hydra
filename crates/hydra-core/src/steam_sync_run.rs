//! One Steam sync run, and the one-game sync of the game page and of a game's
//! exit (its payload and its publish).
//!
//! The run is blocking (call it on a worker thread). What needs the
//! browser profile (the store page token, the Community session) and the
//! network comes in through [`SteamAccess`]; the Hydra API through
//! [`HydraCalls`], so a dry run can print the writes instead of sending them;
//! the local library through [`RunHooks`].

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::integrations::{SteamPhase, SteamSync, is_steam_reconnect_required};
use crate::steam_store_rpc::{self as rpc, StoreRequest};
use crate::steam_sync::{
    self as steam, CommunityLogin, SourceAchievement, SourceGame, SteamError, SteamStoreSession,
};

pub const INTEGRATION_ENDPOINT: &str = "/profile/integrations/steam";
const GAME_ENDPOINT: &str = "/profile/integrations/steam/games";
const ACHIEVEMENT_FETCH_CONCURRENCY: usize = 8;

/// The Hydra API calls a run makes.
pub trait HydraCalls: Sync {
    fn get(&self, path: &str) -> Result<Value, SteamError>;
    /// `body` Null sends no body.
    fn post(&self, path: &str, body: &Value) -> Result<Value, SteamError>;
    fn put(&self, path: &str, body: &Value) -> Result<Value, SteamError>;
    fn delete(&self, path: &str) -> Result<Value, SteamError>;
}

/// The Community session the scraping uses.
#[derive(Clone, Debug)]
pub struct CommunitySession {
    pub login: CommunityLogin,
    /// `name=value; …` of the non-empty steamcommunity.com cookies
    pub cookie_header: String,
    pub time_zone_offset_seconds: i64,
}

/// One Community page fetched with the session cookies.
#[derive(Clone, Debug)]
pub struct CommunityPage {
    pub status: u16,
    pub body: String,
    /// The final URL after redirects.
    pub url: String,
    pub retry_after_seconds: Option<u64>,
}

/// Steam, through the app's `persist:steam` browser profile.
pub trait SteamAccess: Sync {
    /// The store session (its Web API token): the hidden store page.
    fn store_session(&self) -> Result<SteamStoreSession, SteamError>;
    /// The Community session: the hidden Community page and its cookies.
    fn community_session(&self) -> Result<CommunitySession, SteamError>;
    /// A Steam Web API call: the parsed body; errors carry Steam's status.
    fn web_api_get(
        &self,
        session: &SteamStoreSession,
        request: &StoreRequest,
    ) -> Result<Value, SteamError>;
    /// A Community page with the session cookies (every status answers).
    fn community_get(
        &self,
        url: &str,
        session: &CommunitySession,
    ) -> Result<CommunityPage, SteamError>;
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Finished {
    Ok { status: Value },
    Failed { message: String },
}

/// Progress: (processed, total).
pub type Progress<'a> = &'a (dyn Fn(usize, usize) + Sync);

/// What the run does to the app around it.
pub struct RunHooks<'a> {
    /// Sets the sync state. `only_if_running`: the achievements loop's
    /// progress, which stops once the state left "running".
    pub set_state: &'a (dyn Fn(SteamSync, bool) + Sync),
    /// The run ended (called once per run).
    pub finished: &'a (dyn Fn(Finished) + Sync),
    /// The cancel button was pressed.
    pub aborted: &'a (dyn Fn() -> bool + Sync),
    /// Stores the running sync's id, or clears it.
    pub persist_run_id: &'a (dyn Fn(Option<&str>) + Sync),
    /// Stores a game's achievement counts: (Steam app id, total, unlocked).
    pub achievement_counts: &'a (dyn Fn(&str, u64, u64) + Sync),
    /// Merges the account library into the local one (with progress).
    pub merge: &'a (dyn Fn(Progress<'_>) + Sync),
    /// Links the imported games' executables (with progress); returns how
    /// many it linked.
    pub link_executables: &'a (dyn Fn(Progress<'_>) -> usize + Sync),
    /// The Steam sync log.
    pub log: &'a (dyn Fn(&str) + Sync),
}

struct Run<'a> {
    hydra: &'a dyn HydraCalls,
    steam: &'a dyn SteamAccess,
    hooks: &'a RunHooks<'a>,
    finished_sent: AtomicBool,
}

impl Run<'_> {
    fn log(&self, message: &str) {
        (self.hooks.log)(message);
    }

    fn check_abort(&self) -> Result<(), SteamError> {
        if (self.hooks.aborted)() {
            Err(SteamError::Aborted)
        } else {
            Ok(())
        }
    }

    /// A request made with the run's signal: a cancel during it aborts.
    fn signalled<T>(&self, result: Result<T, SteamError>) -> Result<T, SteamError> {
        self.check_abort()?;
        result
    }

    fn running(&self, sync_run_id: &str, phase: SteamPhase, found: u64, processed: u64) {
        (self.hooks.set_state)(
            SteamSync::Running {
                sync_run_id: sync_run_id.to_string(),
                phase,
                games_found: found,
                games_processed: processed,
            },
            false,
        );
    }

    fn finish(&self, payload: Finished) {
        if !self.finished_sent.swap(true, Ordering::SeqCst) {
            (self.hooks.finished)(payload);
        }
    }

    /// 429/420 and 502 wait and retry; the wait ends early on cancel.
    fn with_retry<T>(
        &self,
        label: &str,
        mut call: impl FnMut() -> Result<T, SteamError>,
    ) -> Result<T, SteamError> {
        let mut failed_attempt = 0;
        loop {
            self.check_abort()?;
            match call() {
                Ok(value) => return Ok(value),
                Err(error) => {
                    failed_attempt += 1;
                    if !steam::should_retry(&error, failed_attempt) {
                        return Err(error);
                    }
                    let delay = steam::retry_delay_ms(&error, failed_attempt);
                    self.log(&format!(
                        "{label} retry {failed_attempt} after HTTP {}, waiting {delay}ms",
                        error
                            .http_status()
                            .map_or("null".to_string(), |s| s.to_string())
                    ));
                    let until = Instant::now() + Duration::from_millis(delay);
                    while Instant::now() < until {
                        self.check_abort()?;
                        std::thread::sleep(Duration::from_millis(50).min(until - Instant::now()));
                    }
                }
            }
        }
    }

    /// Creates the run on the API; a 409 resumes the PENDING run.
    fn create_or_resume_run(&self) -> Result<String, SteamError> {
        self.log(&format!("POST {INTEGRATION_ENDPOINT}/sync"));
        match self.signalled(
            self.hydra
                .post(&format!("{INTEGRATION_ENDPOINT}/sync"), &Value::Null),
        ) {
            Ok(response) => {
                let id = response
                    .get("syncRunId")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string();
                self.log(&format!("Created sync run {id}"));
                Ok(id)
            }
            Err(error) if steam::is_conflict(&error) => {
                self.log("POST /sync returned 409, reading latestSyncRun");
                let status = self.signalled(self.hydra.get(INTEGRATION_ENDPOINT))?;
                let connected = status.get("connected") == Some(&Value::Bool(true));
                let run = status.get("latestSyncRun");
                let run_status = run.and_then(|r| r.get("status")).and_then(Value::as_str);
                let run_id = run
                    .and_then(|r| r.get("id"))
                    .and_then(Value::as_str)
                    .filter(|id| !id.is_empty());
                if connected
                    && run_status == Some("PENDING")
                    && let Some(id) = run_id
                {
                    self.log(&format!("Resuming PENDING run {id}"));
                    return Ok(id.to_string());
                }
                if connected && run_status == Some("RUNNING") {
                    self.log(&format!(
                        "Another Steam sync is RUNNING {}",
                        run_id.unwrap_or_default()
                    ));
                    return Err(SteamError::InProgress);
                }
                self.log(&format!("409 without a resumable PENDING run {status}"));
                Err(error)
            }
            Err(error) => Err(error),
        }
    }

    /// Deletes a pending run on the API.
    fn cancel_pending_run(&self, sync_run_id: &str) {
        if sync_run_id.is_empty() {
            return;
        }
        self.log(&format!("DELETE pending run {sync_run_id}"));
        match self
            .hydra
            .delete(&format!("{INTEGRATION_ENDPOINT}/sync/{sync_run_id}"))
        {
            Ok(_) => self.log(&format!("Pending run cancelled {sync_run_id}")),
            Err(error) => self.log(&format!(
                "Failed to cancel pending run {sync_run_id} {error}"
            )),
        }
    }

    /// The Store session, which must belong to the linked account.
    fn resolve_steam_session(&self) -> Result<SteamStoreSession, SteamError> {
        let status = self.signalled(self.hydra.get(INTEGRATION_ENDPOINT))?;
        if status.get("connected") != Some(&Value::Bool(true)) {
            return Err(SteamError::SessionRequired);
        }
        let store_session = self.signalled(self.steam.store_session())?;
        let linked = status
            .get("steamId64")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if store_session.steam_id64 != linked {
            self.log(&format!(
                "Steam Store session does not match linked SteamID64 {} {linked}",
                store_session.steam_id64
            ));
            return Err(SteamError::AccountMismatch);
        }
        Ok(store_session)
    }

    fn web_api(
        &self,
        session: &SteamStoreSession,
        request: StoreRequest,
    ) -> Result<Value, SteamError> {
        self.signalled(self.steam.web_api_get(session, &request))
    }

    /// Playtime and last play times; empty when Steam doesn't answer.
    fn last_played_map(
        &self,
        store_session: &SteamStoreSession,
    ) -> Result<steam::PlaytimeMap, SteamError> {
        self.log("GET Steam ClientGetLastPlayedTimes");
        match self.with_retry("last played times", || {
            self.web_api(store_session, rpc::last_played_request())
        }) {
            Ok(payload) => Ok(steam::parse_last_played_times(&payload)),
            Err(error) if error.is_abort() => Err(error),
            Err(error) => {
                self.log(&format!("Steam last played times unavailable {error}"));
                Ok(Vec::new())
            }
        }
    }

    /// The owned games plus the family's shared games, with the longest
    /// playtime each source reports.
    fn merge_family_library(
        &self,
        owned: &[SourceGame],
        store_session: &SteamStoreSession,
    ) -> Result<Vec<SourceGame>, SteamError> {
        let mut sources = vec![self.last_played_map(store_session)?];
        let mut family = Vec::new();
        let result: Result<(), SteamError> = (|| {
            self.log("GET Steam GetFamilyGroupForUser");
            let group = self.with_retry("family group", || {
                self.web_api(store_session, rpc::family_group_request(store_session)?)
            })?;
            if let Some(family_group_id) = steam::parse_family_group_id(&group) {
                self.log("GET Steam GetSharedLibraryApps");
                let shared = self.with_retry("family library", || {
                    self.web_api(
                        store_session,
                        rpc::shared_library_request(&family_group_id)?,
                    )
                })?;
                family = steam::parse_shared_library_apps(&shared);
                sources.push(steam::playtime_from_shared_apps(&family));
                self.log("GET Steam GetPlaytimeSummary");
                match self.with_retry("family playtime", || {
                    self.web_api(
                        store_session,
                        rpc::family_playtime_request(&family_group_id)?,
                    )
                }) {
                    Ok(payload) => sources.push(steam::parse_family_playtime(
                        &payload,
                        &store_session.steam_id64,
                    )),
                    Err(error) if error.is_abort() => return Err(error),
                    Err(error) => self.log(&format!("Steam family playtime unavailable {error}")),
                }
            } else {
                self.log("Steam family group not found");
            }
            Ok(())
        })();
        if let Err(error) = result {
            if error.is_abort()
                || matches!(error, SteamError::SessionRequired)
                || matches!(error.http_status(), Some(401 | 429))
            {
                return Err(error);
            }
            self.log(&format!("Steam family library unavailable {error}"));
            return Err(SteamError::Other("steam-sync-failed".into()));
        }
        let playtime = steam::merge_playtime_maps(&sources);
        let games = steam::merge_owned_and_family_games(owned, &family, &playtime);
        self.log(&format!(
            "Family library games found {} merged total {} with playtime {}",
            family.len(),
            games.len(),
            steam::count_playtime_entries(&playtime)
        ));
        Ok(games)
    }

    /// Owned and family games, demos and tests left out.
    fn fetch_library(
        &self,
        store_session: &SteamStoreSession,
    ) -> Result<Vec<SourceGame>, SteamError> {
        self.log("GET Steam GetOwnedGames");
        let result: Result<Vec<SourceGame>, SteamError> = (|| {
            let response = self.with_retry("library", || {
                self.web_api(
                    store_session,
                    rpc::owned_games_request(store_session, None)?,
                )
            })?;
            if !(response.is_object() || response.is_array() || response.is_null()) {
                self.log("Unexpected Steam library payload");
            }
            if steam::is_private_profile_payload(&response) {
                return Err(SteamError::PrivateProfile);
            }
            let owned = steam::parse_source_library(&response);
            let merged = self.merge_family_library(&owned, store_session)?;
            let games: Vec<SourceGame> = merged
                .iter()
                .filter(|g| !steam::is_skipped_library_title(&g.name))
                .cloned()
                .collect();
            self.log(&format!(
                "Library games found {} skipped titles {}",
                games.len(),
                merged.len() - games.len()
            ));
            Ok(games)
        })();
        result.map_err(|error| match &error {
            SteamError::Http { status: 401, .. } => SteamError::SessionRequired,
            _ if steam::is_source_library_fatal(&error)
                || matches!(error, SteamError::PrivateProfile) =>
            {
                self.log("Steam library is private");
                SteamError::PrivateProfile
            }
            _ => error,
        })
    }

    /// A game's achievements from its Community stats page (XML, else the
    /// HTML page mapped to the schema).
    fn community_achievements(
        &self,
        store_session: &SteamStoreSession,
        session: &CommunitySession,
        steam_app_id: &str,
        load_schema: &dyn Fn() -> Result<Value, SteamError>,
    ) -> Result<Value, SteamError> {
        let read_page = |url: &str| -> Result<(String, String), SteamError> {
            let page = self.signalled(self.steam.community_get(url, session))?;
            if !(200..300).contains(&page.status) {
                return Err(SteamError::Http {
                    status: page.status,
                    body: Value::String(page.body),
                    retry_after_seconds: page.retry_after_seconds,
                });
            }
            if steam::is_community_login_url(&page.url) {
                return Err(SteamError::SessionRequired);
            }
            let final_url = if page.url.is_empty() {
                url.to_string()
            } else {
                page.url
            };
            Ok((page.body, final_url))
        };
        let xml_body = {
            let (body, url) = read_page(&steam::stats_xml_url(
                &store_session.steam_id64,
                steam_app_id,
            ))?;
            if steam::is_playerstats_xml(&body) {
                body
            } else {
                match steam::stats_xml_url_for_page(&url) {
                    Some(redirected) if redirected != url => read_page(&redirected)?.0,
                    _ => body,
                }
            }
        };
        if steam::is_playerstats_xml(&xml_body) && !steam::is_private_stats_xml(&xml_body) {
            return Ok(steam::parse_achievements_xml(&xml_body));
        }
        let now = chrono::Utc::now().timestamp_millis();
        let map_unlocks = |html: &str| -> Result<Option<Value>, SteamError> {
            let unlocks =
                steam::parse_achievement_html(html, session.time_zone_offset_seconds, now);
            if unlocks.is_empty() {
                return Ok(None);
            }
            let schema = steam::parse_achievement_schema(&load_schema()?);
            Ok(Some(steam::map_html_to_playerstats(&unlocks, &schema)))
        };
        let (profile_html, _) = read_page(&steam::stats_html_url(
            &store_session.steam_id64,
            steam_app_id,
        ))?;
        if let Some(found) = map_unlocks(&profile_html)? {
            return Ok(found);
        }
        let (owner_html, _) = read_page(&steam::owner_stats_html_url(steam_app_id))?;
        if let Some(found) = map_unlocks(&owner_html)? {
            return Ok(found);
        }
        Ok(json!({ "playerstats": { "achievements": [] } }))
    }

    /// The games' achievements, eight games at a time. A game's failure skips
    /// it unless it is fatal; rate limits and a gone run skip the rest.
    fn fetch_achievements(
        &self,
        store_session: &SteamStoreSession,
        session: &CommunitySession,
        games: &[SourceGame],
        track_progress: bool,
        sync_run_id: &str,
    ) -> Result<HashMap<String, Option<Vec<SourceAchievement>>>, SteamError> {
        let results: Mutex<HashMap<String, Option<Vec<SourceAchievement>>>> =
            Mutex::new(HashMap::new());
        let next = AtomicUsize::new(0);
        let processed = AtomicUsize::new(0);
        let rate_limited = AtomicBool::new(false);
        let run_gone = AtomicBool::new(false);
        let fatal: Mutex<Option<SteamError>> = Mutex::new(None);
        let total = games.len();
        let workers = ACHIEVEMENT_FETCH_CONCURRENCY.min(total);
        let one = |index: usize, game: &SourceGame| -> Result<(), SteamError> {
            let set = |value: Option<Vec<SourceAchievement>>| {
                results
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(game.steam_app_id.clone(), value);
            };
            let outcome: Result<(), SteamError> = (|| {
                self.check_abort()?;
                if rate_limited.load(Ordering::SeqCst) || run_gone.load(Ordering::SeqCst) {
                    self.log(&format!(
                        "Skipping achievements for {} {} (HTTP {})",
                        game.steam_app_id,
                        game.name,
                        if run_gone.load(Ordering::SeqCst) {
                            "409"
                        } else {
                            "429"
                        }
                    ));
                    set(None);
                    return Ok(());
                }
                let scrape = steam::should_fetch_community_achievements(game.play_time_in_seconds);
                self.log(&format!(
                    "GET Steam achievements {}/{} {} {} {}",
                    index + 1,
                    total,
                    game.steam_app_id,
                    game.name,
                    if scrape { "community" } else { "schema only" }
                ));
                let schema: Mutex<Option<Value>> = Mutex::new(None);
                let load_schema = || -> Result<Value, SteamError> {
                    let payload = self.web_api(
                        store_session,
                        rpc::achievements_request(&game.steam_app_id)?,
                    )?;
                    *schema.lock().unwrap_or_else(|e| e.into_inner()) = Some(payload.clone());
                    Ok(payload)
                };
                let response = if scrape {
                    self.with_retry(&format!("achievements {}", game.steam_app_id), || {
                        self.community_achievements(
                            store_session,
                            session,
                            &game.steam_app_id,
                            &load_schema,
                        )
                    })?
                } else {
                    json!({ "achievements": [] })
                };
                if schema.lock().unwrap_or_else(|e| e.into_inner()).is_none()
                    && let Err(error) = load_schema()
                {
                    self.log(&format!(
                        "Schema unavailable for {} {} {error}",
                        game.steam_app_id, game.name
                    ));
                }
                let achievements = steam::parse_source_achievements(&response);
                let catalogue = schema
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .as_ref()
                    .map(|payload| steam::catalogue_from_schema(&game.steam_app_id, payload))
                    .unwrap_or_default();
                let schema_count = if catalogue.is_empty() {
                    achievements.len()
                } else {
                    catalogue.len()
                };
                // Steam's unlocks merged with what the memory store has
                let store = crate::achievement_store::memory();
                let current = store.get("steam", &game.steam_app_id);
                let unlocked_achievements = crate::achievement_store::merge_unlocked_lists(
                    &crate::achievement_store::steam_unlocks_to_local(&achievements),
                    current.as_ref().map_or(&[][..], |c| c.unlocked.as_slice()),
                );
                let unlocked = unlocked_achievements.len();
                self.log(&format!(
                    "Achievements for {} {}: {unlocked} unlocked / {schema_count}",
                    game.steam_app_id, game.name
                ));
                // Only the memory store keeps them (the game page asks the API
                // every time).
                store.set(
                    "steam",
                    &game.steam_app_id,
                    crate::achievement_store::with_steam_catalogue(
                        current,
                        catalogue,
                        unlocked_achievements,
                    ),
                );
                (self.hooks.achievement_counts)(
                    &game.steam_app_id,
                    schema_count as u64,
                    unlocked as u64,
                );
                set(Some(achievements));
                Ok(())
            })();
            let result = match outcome {
                Ok(()) => Ok(()),
                Err(error) if error.is_abort() => Err(error),
                Err(SteamError::SessionRequired) => {
                    // A login page for one game; the session was checked first.
                    self.log(&format!(
                        "Skipping achievements for {} {} (login page)",
                        game.steam_app_id, game.name
                    ));
                    set(None);
                    Ok(())
                }
                Err(error) => {
                    let status = error.http_status();
                    let detail = format!(
                        "HTTP {}{}",
                        status.map_or("null".to_string(), |s| s.to_string()),
                        match &error {
                            SteamError::Http { body, .. } if !body.is_null() => format!(
                                ", {}",
                                body.as_str()
                                    .map(|s| s.chars().take(200).collect::<String>())
                                    .unwrap_or_else(|| body.to_string())
                            ),
                            SteamError::Hydra {
                                message: Some(m), ..
                            } => format!(", {m}"),
                            _ => String::new(),
                        }
                    );
                    if status == Some(401) {
                        Err(SteamError::SessionRequired)
                    } else if steam::is_achievement_skippable(&error) {
                        self.log(&format!(
                            "Skipping achievements for {} {} ({detail})",
                            game.steam_app_id, game.name
                        ));
                        set(None);
                        if steam::is_rate_limit_status(status) {
                            rate_limited.store(true, Ordering::SeqCst);
                            if track_progress {
                                (self.hooks.set_state)(SteamSync::default(), false);
                                self.finish(Finished::Failed {
                                    message: "profile/steam-rate-limited".into(),
                                });
                            }
                        }
                        if status == Some(409) {
                            run_gone.store(true, Ordering::SeqCst);
                        }
                        Ok(())
                    } else {
                        self.log(&format!(
                            "Failed achievements for {} {} ({detail})",
                            game.steam_app_id, game.name
                        ));
                        Err(error)
                    }
                }
            };
            let done = processed.fetch_add(1, Ordering::SeqCst) + 1;
            if track_progress {
                (self.hooks.set_state)(
                    SteamSync::Running {
                        sync_run_id: sync_run_id.to_string(),
                        phase: SteamPhase::Achievements,
                        games_found: total as u64,
                        games_processed: done as u64,
                    },
                    true,
                );
            }
            result
        };
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    loop {
                        if fatal.lock().unwrap_or_else(|e| e.into_inner()).is_some() {
                            return;
                        }
                        if (self.hooks.aborted)() {
                            fatal
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .get_or_insert(SteamError::Aborted);
                            return;
                        }
                        let index = next.fetch_add(1, Ordering::SeqCst);
                        if index >= total {
                            return;
                        }
                        if let Err(error) = one(index, &games[index]) {
                            fatal
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .get_or_insert(error);
                            return;
                        }
                    }
                });
            }
        });
        if let Some(error) = fatal.into_inner().unwrap_or_else(|e| e.into_inner()) {
            return Err(error);
        }
        if run_gone.load(Ordering::SeqCst) {
            return Err(SteamError::RunNotPending);
        }
        if rate_limited.load(Ordering::SeqCst) {
            return Err(SteamError::RateLimited);
        }
        Ok(results.into_inner().unwrap_or_else(|e| e.into_inner()))
    }

    /// Staged chunks and a commit, or the legacy endpoint on APIs without
    /// chunks (404).
    fn publish_snapshot(&self, sync_run_id: &str, snapshot: &Value) -> Result<(), SteamError> {
        self.check_abort()?;
        let chunks = steam::chunk_snapshot(snapshot);
        let total = chunks.len() as u64 + 1;
        let set_publish = |uploaded: u64| {
            self.running(sync_run_id, SteamPhase::Publishing, total, uploaded);
        };
        set_publish(0);
        self.log(&format!(
            "PUT snapshot chunks {} chunks, {} games, {} unlocked achievements",
            chunks.len(),
            snapshot["games"].as_array().map_or(0, Vec::len),
            steam::snapshot_unlocked_count(snapshot)
        ));
        let staged: Result<(), SteamError> = (|| {
            for (index, chunk) in chunks.iter().enumerate() {
                self.check_abort()?;
                self.signalled(self.hydra.put(
                    &format!("{INTEGRATION_ENDPOINT}/sync/{sync_run_id}/snapshot/chunks/{index}"),
                    chunk,
                ))?;
                set_publish(index as u64 + 1);
            }
            self.check_abort()?;
            self.signalled(self.hydra.post(
                &format!("{INTEGRATION_ENDPOINT}/sync/{sync_run_id}/snapshot/commit"),
                &Value::Null,
            ))?;
            set_publish(total);
            Ok(())
        })();
        if let Err(error) = staged {
            if error.http_status() != Some(404) {
                return Err(error);
            }
            let (legacy, uploads) = steam::legacy_snapshot_fallback(snapshot);
            self.log(&format!(
                "Chunked snapshot endpoint unavailable; using legacy snapshot endpoint {{ deferredAchievementGames: {} }}",
                uploads.len()
            ));
            self.check_abort()?;
            self.signalled(self.hydra.put(
                &format!("{INTEGRATION_ENDPOINT}/sync/{sync_run_id}/snapshot"),
                &legacy,
            ))?;
            for (steam_app_id, game_chunks) in uploads {
                for chunk in game_chunks {
                    self.check_abort()?;
                    self.signalled(self.hydra.put(
                        &format!(
                            "{INTEGRATION_ENDPOINT}/games/{}",
                            crate::library_sync::encode_component(&steam_app_id)
                        ),
                        &chunk,
                    ))?;
                }
            }
        }
        self.log("Snapshot published");
        Ok(())
    }

    fn run(&self) {
        let mut sync_run_id = String::new();
        let mut published = false;
        self.log("Steam sync started");
        let result: Result<Value, SteamError> = (|| {
            sync_run_id = self.create_or_resume_run()?;
            self.check_abort()?;
            (self.hooks.persist_run_id)(Some(&sync_run_id));
            self.running(&sync_run_id, SteamPhase::Library, 0, 0);
            let store_session = self.resolve_steam_session()?;
            self.check_abort()?;
            let community = self.signalled(self.steam.community_session())?;
            match &community.login {
                CommunityLogin::LoggedOut => return Err(SteamError::SessionRequired),
                CommunityLogin::LoggedIn(id) if *id != store_session.steam_id64 => {
                    self.log(&format!(
                        "Steam Community session does not match linked SteamID64 {id} {}",
                        store_session.steam_id64
                    ));
                    return Err(SteamError::AccountMismatch);
                }
                _ => {}
            }
            let games = self.fetch_library(&store_session)?;
            self.check_abort()?;
            self.running(
                &sync_run_id,
                SteamPhase::Achievements,
                games.len() as u64,
                0,
            );
            let achievements =
                self.fetch_achievements(&store_session, &community, &games, true, &sync_run_id)?;
            self.check_abort()?;
            let snapshot = steam::build_snapshot(&games, &achievements);
            self.publish_snapshot(&sync_run_id, &snapshot)?;
            published = true;
            self.log("Merging remote games into local library");
            self.running(&sync_run_id, SteamPhase::Merging, 0, 0);
            let id = sync_run_id.clone();
            (self.hooks.merge)(&|processed, total| {
                if !(self.hooks.aborted)() {
                    self.running(&id, SteamPhase::Merging, total as u64, processed as u64);
                }
            });
            self.log("Remote games merged");
            self.running(&sync_run_id, SteamPhase::Executables, 0, 0);
            let linked = (self.hooks.link_executables)(&|processed, total| {
                if !(self.hooks.aborted)() {
                    self.running(&id, SteamPhase::Executables, total as u64, processed as u64);
                }
            });
            self.log(&format!(
                "Library merge finished {{ linkedExecutableCount: {linked} }}"
            ));
            self.running(&sync_run_id, SteamPhase::Finishing, 0, 0);
            let status = self.hydra.get(INTEGRATION_ENDPOINT)?;
            let account = status.get("connected") == Some(&Value::Bool(true))
                || status.get("snapshotPreserved") == Some(&Value::Bool(true));
            self.log(&format!(
                "Steam sync succeeded {{ lastSyncedAt: {}, latestSyncRun: {} }}",
                if account {
                    status.get("lastSyncedAt").cloned().unwrap_or(Value::Null)
                } else {
                    Value::Null
                },
                if account {
                    status.get("latestSyncRun").cloned().unwrap_or(Value::Null)
                } else {
                    Value::Null
                }
            ));
            Ok(status)
        })();
        match result {
            Ok(status) => {
                (self.hooks.persist_run_id)(None);
                (self.hooks.set_state)(SteamSync::default(), false);
                self.finish(Finished::Ok { status });
            }
            Err(SteamError::Aborted) => {
                self.log(&format!(
                    "Steam sync aborted {}",
                    if sync_run_id.is_empty() {
                        "(no run id)"
                    } else {
                        &sync_run_id
                    }
                ));
                if !published {
                    self.cancel_pending_run(&sync_run_id);
                }
                (self.hooks.persist_run_id)(None);
                (self.hooks.set_state)(SteamSync::default(), false);
                self.finish(Finished::Failed {
                    message: "steam-sync-aborted".into(),
                });
            }
            Err(SteamError::InProgress) => {
                self.log("Steam sync already running on the server");
                (self.hooks.set_state)(SteamSync::default(), false);
                self.finish(Finished::Failed {
                    message: SteamError::InProgress.message(),
                });
            }
            Err(error) => {
                let message = steam::sync_failure_message(&error);
                self.log(&format!("Steam sync failed {message}"));
                (self.hooks.set_state)(
                    SteamSync::Idle {
                        requires_reconnect: is_steam_reconnect_required(Some(message.as_str())),
                    },
                    false,
                );
                self.finish(Finished::Failed { message });
                if !published && error != SteamError::RunNotPending {
                    self.cancel_pending_run(&sync_run_id);
                }
                (self.hooks.persist_run_id)(None);
                let linked = (self.hooks.link_executables)(&|_, _| {});
                self.log(&format!(
                    "Installed Steam games linked after the failed sync {{ linkedExecutableCount: {linked} }}"
                ));
            }
        }
    }
}

/// Creates (or resumes) the run, reads Steam, publishes the snapshot, merges
/// the account library, finishes. Every outcome ends in exactly one
/// `finished` call and an idle state.
pub fn run(hydra: &dyn HydraCalls, steam: &dyn SteamAccess, hooks: &RunHooks<'_>) {
    Run {
        hydra,
        steam,
        hooks,
        finished_sent: AtomicBool::new(false),
    }
    .run();
}

/// One game's playtime and achievements (the game page and game exit
/// syncs).
pub fn collect_game_sync_payload(
    hydra: &dyn HydraCalls,
    steam_access: &dyn SteamAccess,
    hooks: &RunHooks<'_>,
    steam_app_id: &str,
) -> Result<Value, SteamError> {
    let run = Run {
        hydra,
        steam: steam_access,
        hooks,
        finished_sent: AtomicBool::new(true),
    };
    let store_session = run.resolve_steam_session()?;
    run.check_abort()?;
    let owned_payload = run.with_retry(&format!("game {steam_app_id}"), || {
        run.web_api(
            &store_session,
            rpc::owned_games_request(&store_session, Some(steam_app_id))?,
        )
    })?;
    let owned: Vec<SourceGame> = steam::parse_source_library(&owned_payload)
        .into_iter()
        .filter(|g| g.steam_app_id == steam_app_id)
        .collect();
    let mut sources = vec![run.last_played_map(&store_session)?];
    let mut family = Vec::new();
    if owned.is_empty() {
        // A family game the account doesn't own.
        let group = run.with_retry("family group", || {
            run.web_api(&store_session, rpc::family_group_request(&store_session)?)
        })?;
        if let Some(group_id) = steam::parse_family_group_id(&group) {
            let shared = run.with_retry(&format!("family game {steam_app_id}"), || {
                run.web_api(&store_session, rpc::shared_library_request(&group_id)?)
            })?;
            family = steam::parse_shared_library_apps(&shared)
                .into_iter()
                .filter(|g| g.steam_app_id == steam_app_id)
                .collect();
            sources.push(steam::playtime_from_shared_apps(&family));
            match run.with_retry(&format!("family playtime {steam_app_id}"), || {
                run.web_api(&store_session, rpc::family_playtime_request(&group_id)?)
            }) {
                Ok(payload) => sources.push(steam::parse_family_playtime(
                    &payload,
                    &store_session.steam_id64,
                )),
                Err(error) if error.is_abort() => return Err(error),
                Err(error) => run.log(&format!("Steam family playtime unavailable {error}")),
            }
        }
    }
    let playtime = steam::merge_playtime_maps(&sources);
    let game = steam::merge_owned_and_family_games(&owned, &family, &playtime)
        .into_iter()
        .find(|g| g.steam_app_id == steam_app_id)
        .ok_or_else(|| SteamError::Other(format!("steam-game-not-found:{steam_app_id}")))?;
    let mut achievements: Option<Value> = None;
    let attempt: Result<(), SteamError> = (|| {
        let session = run.signalled(steam_access.community_session())?;
        match &session.login {
            CommunityLogin::LoggedIn(id) if *id != store_session.steam_id64 => {
                run.log(&format!(
                    "Skipping Steam achievements for {steam_app_id}: Community session belongs to another account"
                ));
            }
            CommunityLogin::LoggedOut => {}
            _ => {
                let by_app = run.fetch_achievements(
                    &store_session,
                    &session,
                    std::slice::from_ref(&game),
                    false,
                    "",
                )?;
                let snapshot = steam::build_snapshot(std::slice::from_ref(&game), &by_app);
                achievements = snapshot["games"][0].get("achievements").cloned();
            }
        }
        Ok(())
    })();
    match attempt {
        Err(error) if error.is_abort() => return Err(error),
        Err(error) => run.log(&format!(
            "Steam achievements unavailable for {steam_app_id} {error}"
        )),
        Ok(()) => {}
    }
    let mut payload = json!({
        "playTimeInSeconds": game.play_time_in_seconds,
        "lastPlayedAt": game.last_played_at,
    });
    if let Some(achievements) = achievements {
        payload["achievements"] = achievements;
    }
    Ok(payload)
}

/// Publishes one game: the chunks, then the account's row for that game
/// (merged by the caller with `library_sync::merge_imported_profile_game`).
pub fn publish_game(
    hydra: &dyn HydraCalls,
    steam_app_id: &str,
    payload: &Value,
) -> Result<Option<Value>, SteamError> {
    let encoded = crate::library_sync::encode_component(steam_app_id);
    for chunk in steam::chunk_game_sync_payload(payload) {
        hydra.put(&format!("{GAME_ENDPOINT}/{encoded}"), &chunk)?;
    }
    let remote = hydra.get(&format!("/profile/games/steam/{encoded}"))?;
    let matches = remote.get("shop").and_then(Value::as_str) == Some("steam")
        && remote.get("objectId").and_then(Value::as_str) == Some(steam_app_id);
    Ok(matches.then_some(remote))
}
