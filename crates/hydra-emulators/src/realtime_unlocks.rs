//! Realtime RetroAchievements unlocks while an emulator runs.
//!
//! An unlock the emulator logs is announced at once from the cached
//! catalogue (when the emulator is signed in as the linked account), then
//! confirmed against RetroAchievements: the sync is retried after 0, 1.5,
//! 1.5, 3, 4 and 5 seconds until the unlock shows up; a confirmed unlock
//! refreshes the game's list and is announced if the cache couldn't.

use std::collections::HashSet;
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use hydra_core::achievement_store;
use hydra_core::achievement_watcher::{
    UnlockNotice, notification_info, other_icons, unlock_percentages,
};
use hydra_core::achievements::Achievement;
use hydra_core::api::HydraApi;
use hydra_db::Db;
use serde_json::{Value, json};

use crate::achievement_log::Unlock;
use crate::ra_sync::{Status, SyncResult};
use crate::session::{self, Event};

pub const CONFIRMATION_DELAYS_MS: [u64; 6] = [0, 1_500, 1_500, 3_000, 4_000, 5_000];

pub fn key(name: &str) -> String {
    name.to_uppercase()
}

fn definition_name(definition: &Value) -> &str {
    definition
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// The catalogue's achievements unlocked before or announced this session.
pub fn count_session_unlocks(
    catalogue: &[Value],
    unlocked_names: &[String],
    notified: &HashSet<String>,
) -> usize {
    let unlocked: HashSet<String> = unlocked_names.iter().map(|n| key(n)).collect();
    catalogue
        .iter()
        .filter(|a| {
            let k = key(definition_name(a));
            unlocked.contains(&k) || notified.contains(&k)
        })
        .count()
}

/// The detected unlocks the catalogue knows that weren't unlocked or
/// announced yet, once each.
pub fn select_optimistic_unlocks<'a>(
    detected: &[Unlock],
    catalogue: &'a [Value],
    unlocked_names: &[String],
    notified: &HashSet<String>,
) -> Vec<&'a Value> {
    let unlocked: HashSet<String> = unlocked_names.iter().map(|n| key(n)).collect();
    let mut selected: Vec<(String, &Value)> = Vec::new();
    for unlock in detected {
        let k = key(&unlock.id);
        let Some(definition) = catalogue.iter().find(|a| key(definition_name(a)) == k) else {
            continue;
        };
        if unlocked.contains(&k) || notified.contains(&k) {
            continue;
        }
        match selected.iter_mut().find(|(key, _)| *key == k) {
            Some(entry) => entry.1 = definition,
            None => selected.push((k, definition)),
        }
    }
    selected.into_iter().map(|(_, d)| d).collect()
}

/// Called with (confirmed, achievements).
pub type OnConfirmed<'a> = Box<dyn Fn(&[Achievement], &[Achievement]) + 'a>;

/// Confirms detected unlocks with RetroAchievements, one batch at a time.
pub struct Confirmer<'a> {
    pub sync: Box<dyn Fn() -> SyncResult + 'a>,
    pub wait: Box<dyn Fn(u64) + 'a>,
    pub on_confirmed: OnConfirmed<'a>,
    pub delays_ms: Vec<u64>,
    confirmed: HashSet<String>,
}

impl<'a> Confirmer<'a> {
    pub fn new(
        sync: Box<dyn Fn() -> SyncResult + 'a>,
        wait: Box<dyn Fn(u64) + 'a>,
        on_confirmed: OnConfirmed<'a>,
    ) -> Self {
        Confirmer {
            sync,
            wait,
            on_confirmed,
            delays_ms: CONFIRMATION_DELAYS_MS.to_vec(),
            confirmed: HashSet::new(),
        }
    }

    /// One attempt: false stops the attempts (no credentials, no mapping).
    fn attempt(&mut self, pending: &mut HashSet<String>, delay: u64) -> bool {
        if delay > 0 {
            (self.wait)(delay);
        }
        let result = (self.sync)();
        match result.status {
            Status::MissingCredentials | Status::NoMapping => return false,
            Status::Success => {}
            _ => return true,
        }
        let mut confirmed: Vec<Achievement> = result
            .achievements
            .iter()
            .filter(|a| a.unlocked && pending.contains(&key(&a.name)))
            .cloned()
            .collect();
        confirmed.sort_by_key(|a| a.unlock_time.unwrap_or(0));
        if confirmed.is_empty() {
            return true;
        }
        for achievement in &confirmed {
            let k = key(&achievement.name);
            pending.remove(&k);
            self.confirmed.insert(k);
        }
        (self.on_confirmed)(&confirmed, &result.achievements);
        true
    }

    /// The batch's unconfirmed unlocks, attempt after attempt.
    pub fn confirm(&mut self, detected: &[Unlock]) {
        let mut pending: HashSet<String> = detected
            .iter()
            .map(|a| key(&a.id))
            .filter(|k| !self.confirmed.contains(k))
            .collect();
        let delays = self.delays_ms.clone();
        for delay in delays {
            if pending.is_empty() || !self.attempt(&mut pending, delay) {
                return;
            }
        }
    }
}

/// The game a session's realtime unlocks are for.
#[derive(Clone)]
pub struct Game {
    pub db: Arc<Db>,
    pub api: Arc<HydraApi>,
    pub shop: String,
    pub object_id: String,
    pub title: String,
    pub icon_url: Option<String>,
    /// The emulator, for [`crate::ra_credentials::signed_in_username`].
    pub system: String,
    pub executable_path: String,
}

impl Game {
    fn sync(&self) -> SyncResult {
        crate::ra_sync::sync(
            &self.api,
            &self.db,
            &crate::ra_sync::client(),
            &self.shop,
            &self.object_id,
            None,
        )
    }
}

struct Shared {
    game: Game,
    notified: Mutex<HashSet<String>>,
    account_match: OnceLock<bool>,
}

impl Shared {
    /// True unless the emulator is signed in as someone else than the linked
    /// account (worked out once).
    fn emulator_on_hydra_account(&self) -> bool {
        *self.account_match.get_or_init(|| {
            let emulator = crate::ra_credentials::signed_in_username(
                &self.game.system,
                Some(&self.game.executable_path),
            );
            let account = crate::ra_credentials::load_account(&self.game.db);
            match (emulator, account) {
                (Some(emulator), Some(account)) => {
                    emulator.to_lowercase() == account.username.to_lowercase()
                }
                _ => true,
            }
        })
    }

    fn publish(
        &self,
        definitions: &[&Value],
        completes: bool,
        unlocked: usize,
        total: usize,
        other_icons: Vec<String>,
    ) {
        session::emit(Event::AchievementsUnlocked(UnlockNotice {
            game_title: self.game.title.clone(),
            game_icon: self.game.icon_url.clone(),
            achievements: notification_info(definitions, completes),
            unlocked_count: unlocked,
            total_count: total,
            shop: self.game.shop.clone(),
            object_id: self.game.object_id.clone(),
            unlock_percentages: unlock_percentages(definitions),
            other_icons,
        }));
    }

    /// The detected unlocks announced from the cached catalogue.
    fn notify_from_cache(&self, detected: &[Unlock]) {
        let memory = achievement_store::memory();
        let Some(cached) = memory.get(&self.game.shop, &self.game.object_id) else {
            return;
        };
        if cached.definitions.is_empty() {
            return;
        }
        if !self.emulator_on_hydra_account() {
            log::info!(
                target: "achievements",
                "Skipped instant RetroAchievements unlocks for a different emulator account ({})",
                self.game.object_id
            );
            return;
        }
        let unlocked_names: Vec<String> = cached.unlocked.iter().map(|u| u.name.clone()).collect();
        let (selected, unlocked) = {
            let mut notified = self.notified.lock().unwrap_or_else(|e| e.into_inner());
            let selected: Vec<&Value> = select_optimistic_unlocks(
                detected,
                &cached.definitions,
                &unlocked_names,
                &notified,
            );
            for definition in &selected {
                notified.insert(key(definition_name(definition)));
            }
            let unlocked = count_session_unlocks(&cached.definitions, &unlocked_names, &notified);
            (selected, unlocked)
        };
        if selected.is_empty() {
            return;
        }
        log::info!(
            target: "achievements",
            "Notified detected RetroAchievements unlocks ({}): {:?}",
            self.game.object_id,
            selected.iter().map(|d| definition_name(d)).collect::<Vec<_>>()
        );
        let total = cached.definitions.len();
        let completes = unlocked >= total;
        let others = if completes {
            other_icons(&cached.definitions, selected.last().copied())
        } else {
            Vec::new()
        };
        self.publish(&selected, completes, unlocked, total, others);
    }

    /// On confirmation: the game's list refreshed; the unlocks the cache
    /// didn't announce are announced now.
    fn on_confirmed(&self, confirmed: &[Achievement], achievements: &[Achievement]) {
        log::info!(
            target: "achievements",
            "Confirmed realtime RetroAchievements unlocks ({}): {:?}",
            self.game.object_id,
            confirmed.iter().map(|a| a.name.as_str()).collect::<Vec<_>>()
        );
        session::emit(Event::AchievementsUpdated {
            shop: self.game.shop.clone(),
            object_id: self.game.object_id.clone(),
            achievements: achievements.to_vec(),
        });
        let unnotified: Vec<&Achievement> = {
            let mut notified = self.notified.lock().unwrap_or_else(|e| e.into_inner());
            let unnotified: Vec<&Achievement> = confirmed
                .iter()
                .filter(|a| !notified.contains(&key(&a.name)))
                .collect();
            for a in &unnotified {
                notified.insert(key(&a.name));
            }
            unnotified
        };
        if unnotified.is_empty() {
            return;
        }
        let definitions: Vec<Value> = unnotified.iter().map(|a| as_definition(a)).collect();
        let refs: Vec<&Value> = definitions.iter().collect();
        let unlocked = achievements.iter().filter(|a| a.unlocked).count();
        let completes = achievements.iter().all(|a| a.unlocked);
        let others = if completes {
            let all: Vec<Value> = achievements.iter().map(as_definition).collect();
            other_icons(&all, refs.last().copied())
        } else {
            Vec::new()
        };
        self.publish(&refs, completes, unlocked, achievements.len(), others);
    }
}

/// An achievement as the catalogue entry the notification reads.
fn as_definition(achievement: &Achievement) -> Value {
    json!({
        "name": achievement.name,
        "displayName": achievement.display_name,
        "description": achievement.description,
        "icon": achievement.icon,
        "hidden": achievement.hidden,
        "points": achievement.points,
        "globalUnlockPercentage": achievement.global_unlock_percentage,
    })
}

/// One per emulator session.
pub struct RealtimeUnlocks {
    shared: Arc<Shared>,
    queue: Mutex<Option<mpsc::Sender<Vec<Unlock>>>>,
}

impl RealtimeUnlocks {
    pub fn new(game: Game) -> Self {
        RealtimeUnlocks {
            shared: Arc::new(Shared {
                game,
                notified: Mutex::new(HashSet::new()),
                account_match: OnceLock::new(),
            }),
            queue: Mutex::new(None),
        }
    }

    /// The catalogue and progress loaded before the first unlock.
    pub fn prime(&self) {
        let shared = self.shared.clone();
        std::thread::spawn(move || {
            shared.game.sync();
        });
    }

    /// Announce from the cache now (beside the souvenir capture), then confirm
    /// after the batches before it.
    pub fn enqueue(&self, detected: Vec<Unlock>) {
        let shared = self.shared.clone();
        let sender = {
            let mut queue = self.queue.lock().unwrap_or_else(|e| e.into_inner());
            queue
                .get_or_insert_with(|| spawn_confirmer(self.shared.clone()))
                .clone()
        };
        std::thread::spawn(move || {
            shared.notify_from_cache(&detected);
            let _ = sender.send(detected);
        });
    }
}

/// The confirmer's queue: it ends once the session's watcher is gone and
/// the batches sent before are confirmed.
fn spawn_confirmer(shared: Arc<Shared>) -> mpsc::Sender<Vec<Unlock>> {
    let (sender, receiver) = mpsc::channel::<Vec<Unlock>>();
    std::thread::Builder::new()
        .name("ra-unlock-confirmer".into())
        .spawn(move || {
            let sync_shared = shared.clone();
            let confirm_shared = shared.clone();
            let mut confirmer = Confirmer::new(
                Box::new(move || sync_shared.game.sync()),
                Box::new(|ms| std::thread::sleep(Duration::from_millis(ms))),
                Box::new(move |confirmed, all| confirm_shared.on_confirmed(confirmed, all)),
            );
            while let Ok(detected) = receiver.recv() {
                confirmer.confirm(&detected);
            }
        })
        .expect("confirmer thread");
    sender
}
