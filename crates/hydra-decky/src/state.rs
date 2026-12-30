//! What must outlive one command: the running sessions, the launch guards of
//! `hydra-cloud-save` (it keeps them in memory, and here a session spans many
//! processes), each game's last known cloud save state, and each game's last
//! session (the files a custom game wrote in it are offered as its saves).
//!
//! Games are named by [`crate::game_ref::GameRef::key`].

use std::path::{Path, PathBuf};

use hydra_cloud_save::automatic::LaunchGuard;
use serde_json::{Map, Value, json};

pub struct State {
    path: PathBuf,
    root: Map<String, Value>,
}

impl State {
    pub fn load(dir: &Path) -> State {
        let path = dir.join("state.json");
        let root = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|value| match value {
                Value::Object(map) => Some(map),
                _ => None,
            })
            .unwrap_or_default();
        State { path, root }
    }

    /// Written to a sibling first, so a cut-off write leaves the old file.
    pub fn save(&self) {
        if let Some(dir) = self.path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let temporary = self.path.with_extension("json.tmp");
        let text = Value::Object(self.root.clone()).to_string();
        if std::fs::write(&temporary, text).is_ok() {
            let _ = std::fs::rename(&temporary, &self.path);
        }
    }

    fn section(&self, name: &str) -> Option<&Map<String, Value>> {
        self.root.get(name).and_then(Value::as_object)
    }

    fn section_mut(&mut self, name: &str) -> &mut Map<String, Value> {
        let entry = self
            .root
            .entry(name.to_string())
            .or_insert_with(|| json!({}));
        if !entry.is_object() {
            *entry = json!({});
        }
        entry.as_object_mut().expect("an object")
    }

    // ---- sessions

    /// The games with a running session.
    pub fn running(&self) -> Vec<String> {
        self.section("sessions")
            .map(|sessions| sessions.keys().cloned().collect())
            .unwrap_or_default()
    }

    /// The running games whose session adds no playtime.
    pub fn not_counting(&self) -> Vec<String> {
        self.section("sessions")
            .map(|sessions| {
                sessions
                    .iter()
                    .filter(|(_, session)| {
                        session.get("countsPlaytime").and_then(Value::as_bool) == Some(false)
                    })
                    .map(|(key, _)| key.clone())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn session(&self, key: &str) -> Option<&Value> {
        self.section("sessions")?.get(key)
    }

    /// `started_at` (ISO): when the game started, if before now (a custom
    /// game added while it runs). `facts`: what the usage data says of the
    /// session once it ends, while it is switched on.
    pub fn start_session(
        &mut self,
        key: &str,
        counts_playtime: bool,
        started_at: Option<String>,
        facts: Option<Value>,
    ) {
        let started_at = started_at.unwrap_or_else(hydra_core::library_actions::now_iso);
        let mut session = json!({
            "startedAt": started_at,
            "countsPlaytime": counts_playtime,
        });
        if let Some(facts) = facts {
            session["facts"] = facts;
        }
        self.section_mut("sessions")
            .insert(key.to_string(), session);
    }

    /// Adds to the time the running session was played, in its facts: the time
    /// since its start has the device's sleep in it. False without facts.
    pub fn add_played(&mut self, key: &str, delta: f64) -> bool {
        let session = self.section_mut("sessions").get_mut(key);
        let Some(facts) = session.and_then(|session| session.get_mut("facts")) else {
            return false;
        };
        let played = facts.get("playedMs").and_then(Value::as_f64);
        facts["playedMs"] = json!(played.unwrap_or(0.0) + delta);
        true
    }

    /// The usage data was switched off. False when no session has facts.
    pub fn forget_facts(&mut self) -> bool {
        let mut had = false;
        for session in self.section_mut("sessions").values_mut() {
            let facts = session.as_object_mut().and_then(|s| s.remove("facts"));
            had |= facts.is_some();
        }
        had
    }

    /// Ends the session, and keeps when it ran as the game's last session.
    pub fn end_session(&mut self, key: &str) -> Option<Value> {
        let session = self.section_mut("sessions").remove(key)?;
        let started_at = session.get("startedAt").cloned().unwrap_or(Value::Null);
        self.section_mut("lastSessions").insert(
            key.to_string(),
            json!({
                "startedAt": started_at,
                "endedAt": hydra_core::library_actions::now_iso(),
            }),
        );
        Some(session)
    }

    /// When the game's last session started and ended (ISO).
    pub fn last_session(&self, key: &str) -> Option<(String, String)> {
        let session = self.section("lastSessions")?.get(key)?;
        Some((
            session.get("startedAt")?.as_str()?.to_string(),
            session.get("endedAt")?.as_str()?.to_string(),
        ))
    }

    // ---- launch guards

    pub fn put_guard(&mut self, key: &str, guard: &LaunchGuard) {
        self.section_mut("guards").insert(
            key.to_string(),
            json!({
                "environmentId": guard.environment_id,
                "baseRemoteHash": guard.base_remote_hash,
                "uploadAllowed": guard.upload_allowed,
                "createdAt": guard.created_at,
            }),
        );
    }

    pub fn take_guard(&mut self, key: &str) -> Option<LaunchGuard> {
        let stored = self.section_mut("guards").remove(key)?;
        Some(LaunchGuard {
            environment_id: stored.get("environmentId")?.as_str()?.to_string(),
            base_remote_hash: stored
                .get("baseRemoteHash")
                .and_then(Value::as_str)
                .map(str::to_string),
            upload_allowed: stored.get("uploadAllowed")?.as_bool()?,
            created_at: stored
                .get("createdAt")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        })
    }

    // ---- cloud save states

    pub fn cloud(&self, key: &str) -> Option<&Value> {
        self.section("cloud")?.get(key)
    }

    /// How many games have a save in the cloud.
    pub fn saved_games(&self) -> u32 {
        let saved = self.section("cloud").map_or(0, |games| {
            games
                .values()
                .filter(|cloud| cloud.get("remoteUpdatedAt").is_some_and(Value::is_string))
                .count()
        });
        u32::try_from(saved).unwrap_or(u32::MAX)
    }

    pub fn put_cloud(&mut self, key: &str, cloud: &Value) {
        self.section_mut("cloud")
            .insert(key.to_string(), cloud.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_has_facts_only_while_they_are_wanted() {
        let mut state = State::load(Path::new("no such folder"));
        state.start_session("1", true, None, None);
        assert!(!state.add_played("1", 1000.0) && !state.forget_facts());
        assert_eq!(state.session("1").unwrap().as_object().unwrap().len(), 2);

        state.start_session("1", true, None, Some(json!({ "playedMs": 500.0 })));
        assert!(state.add_played("1", 1000.0));
        assert_eq!(state.session("1").unwrap()["facts"]["playedMs"], 1500.0);
        state.start_session("2", true, None, Some(json!({})));
        assert!(state.forget_facts() && !state.forget_facts());
        assert!(!state.add_played("1", 1000.0) && !state.add_played("2", 1000.0));
        assert_eq!(state.session("1").unwrap().as_object().unwrap().len(), 2);
    }
}
