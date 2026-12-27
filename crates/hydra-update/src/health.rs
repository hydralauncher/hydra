//! After an install, the old files stay until the new build proves it
//! starts: it runs for a minute, or quits cleanly. A build that dies
//! before either, [`MAX_UNCONFIRMED_STARTS`] times in a row, puts the old
//! files back and starts the old build, which never takes that version
//! again (`refused.json`).
//!
//! Files in the updater folder:
//! - `pending-health.json`: the install waiting for that proof, with what
//!   undoes it;
//! - `reports.json`: outcomes for hydra-api's `POST /neo/releases/health`,
//!   sent by the app and then dropped;
//! - `refused.json`: versions this install rolled back from;
//! - `install-id`: the random id the rollout buckets with. It never leaves
//!   the machine.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Starts the new build gets to confirm itself before the old one returns.
pub const MAX_UNCONFIRMED_STARTS: u32 = 3;

/// Reports kept while hydra-api can't be reached.
const MAX_QUEUED_REPORTS: usize = 20;

const BAD_SUFFIX: &str = ".hydra-bad";

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// (installed file, the old file it replaced, under its kept name)
    pub restore: Vec<(PathBuf, PathBuf)>,
    /// Files the install added.
    pub remove: Vec<PathBuf>,
    /// What to start after undoing it.
    pub relaunch: PathBuf,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct Pending {
    version: String,
    from: String,
    attempts: u32,
    plan: Plan,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Started,
    RolledBack,
    InstallFailed,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub version: String,
    pub from: String,
    pub outcome: Outcome,
}

fn pending_path(dir: &Path) -> PathBuf {
    dir.join("pending-health.json")
}

fn reports_path(dir: &Path) -> PathBuf {
    dir.join("reports.json")
}

fn refused_path(dir: &Path) -> PathBuf {
    dir.join("refused.json")
}

fn read_json<T: for<'de> Deserialize<'de>>(path: &Path) -> Option<T> {
    serde_json::from_slice(&std::fs::read(path).ok()?).ok()
}

/// Writes through a temporary file and a rename, so an interrupted write
/// never leaves half a record.
fn write_json<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    let bytes = serde_json::to_vec(value).map_err(|e| e.to_string())?;
    let mut temp = path.as_os_str().to_owned();
    temp.push(".tmp");
    let temp = PathBuf::from(temp);
    std::fs::write(&temp, bytes).map_err(|e| format!("{}: {e}", temp.display()))?;
    std::fs::rename(&temp, path).map_err(|e| {
        let _ = std::fs::remove_file(&temp);
        format!("{}: {e}", path.display())
    })
}

fn write_or_log<T: Serialize>(path: &Path, value: &T) {
    if let Err(e) = write_json(path, value) {
        log::error!("Auto-update: could not save {e}");
    }
}

/// This install's random id (created on first use).
pub fn install_id(dir: &Path) -> String {
    let path = dir.join("install-id");
    if let Ok(id) = std::fs::read_to_string(&path) {
        let id = id.trim();
        if id.len() == 32 && id.chars().all(|c| c.is_ascii_hexdigit()) {
            return id.to_string();
        }
    }
    let mut bytes = [0u8; 16];
    let _ = ring::rand::SecureRandom::fill(&ring::rand::SystemRandom::new(), &mut bytes);
    let id: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(&path, &id);
    id
}

pub fn refused(dir: &Path) -> Vec<String> {
    read_json(&refused_path(dir)).unwrap_or_default()
}

pub fn push_report(dir: &Path, report: Report) {
    let mut reports: Vec<Report> = read_json(&reports_path(dir)).unwrap_or_default();
    reports.push(report);
    write_or_log(&reports_path(dir), &reports);
}

pub fn take_reports(dir: &Path) -> Vec<Report> {
    let reports = read_json(&reports_path(dir)).unwrap_or_default();
    let _ = std::fs::remove_file(reports_path(dir));
    reports
}

/// Puts reports that couldn't be sent back in the queue.
pub fn requeue(dir: &Path, reports: Vec<Report>) {
    if reports.is_empty() {
        return;
    }
    let mut queued: Vec<Report> = read_json(&reports_path(dir)).unwrap_or_default();
    queued.extend(reports);
    queued.truncate(MAX_QUEUED_REPORTS);
    write_or_log(&reports_path(dir), &queued);
}

/// Called by the install: the new files are in, the old ones kept. An
/// error means the rollback couldn't be recorded (the caller undoes the
/// install).
pub fn arm(dir: &Path, version: &str, from: &str, plan: Plan) -> Result<(), String> {
    // an earlier install still waiting: this one replaces it for good
    discard(dir, &plan.restore);
    write_json(
        &pending_path(dir),
        &Pending {
            version: version.to_string(),
            from: from.to_string(),
            attempts: 0,
            plan,
        },
    )
}

/// Drops the old files of the waiting install (it's confirmed, or
/// replaced). Files still held are left for the next start. `keep`: what
/// the install replacing it kept, often under the same names.
fn discard(dir: &Path, keep: &[(PathBuf, PathBuf)]) {
    let Some(pending) = read_json::<Pending>(&pending_path(dir)) else {
        return;
    };
    let left: Vec<PathBuf> = pending
        .plan
        .restore
        .iter()
        .map(|(_, old)| old.clone())
        .filter(|old| !keep.iter().any(|(_, kept)| kept == old))
        .filter(|old| old.exists() && crate::apply::remove(old).is_err())
        .collect();
    crate::apply::leave_for_next_start(dir, left);
    let _ = std::fs::remove_file(pending_path(dir));
}

/// The new build is healthy: a minute of running, or a clean quit.
pub fn confirm(dir: &Path, current: &str) {
    let Some(pending) = read_json::<Pending>(&pending_path(dir)) else {
        return;
    };
    if crate::manifest::version(&pending.version) != crate::manifest::version(current) {
        return;
    }
    log::info!("Update {} confirmed", pending.version);
    discard(dir, &[]);
    push_report(
        dir,
        Report {
            version: pending.version,
            from: pending.from,
            outcome: Outcome::Started,
        },
    );
}

/// What [`on_start`] did.
#[derive(Debug, PartialEq, Eq)]
pub enum Start {
    Normal,
    /// The old build was put back and started: exit now.
    RolledBack,
}

fn bad_name(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(BAD_SUFFIX);
    let first = PathBuf::from(name);
    if !first.exists() || crate::apply::remove(&first).is_ok() {
        return first;
    }
    (1..100)
        .map(|n| {
            let mut name = path.as_os_str().to_owned();
            name.push(format!("{BAD_SUFFIX}-{n}"));
            PathBuf::from(name)
        })
        .find(|p| !p.exists())
        .unwrap_or(first)
}

/// Puts the old files back. Each step is skipped once done (an added file
/// gone, an old copy back under its name), so a rollback that stopped
/// halfway finishes on the next try. Returns the new files' new names, to
/// delete later.
pub fn undo(plan: &Plan) -> Result<Vec<PathBuf>, String> {
    let mut bad = Vec::new();
    for path in &plan.remove {
        if path.exists() {
            let to = bad_name(path);
            std::fs::rename(path, &to).map_err(|e| format!("{}: {e}", path.display()))?;
            bad.push(to);
        }
    }
    for (target, old) in &plan.restore {
        if !old.exists() {
            // already put back by an earlier try
            continue;
        }
        // a macOS app: exchanged in one step, so there is always one there
        #[cfg(target_os = "macos")]
        if target.is_dir() && crate::apply::exchange(old, target).is_ok() {
            // under its own name, or the next try would put it back
            let to = bad_name(target);
            bad.push(match std::fs::rename(old, &to) {
                Ok(()) => to,
                Err(_) => old.clone(),
            });
            continue;
        }
        if target.exists() {
            let to = bad_name(target);
            std::fs::rename(target, &to).map_err(|e| format!("{}: {e}", target.display()))?;
            bad.push(to);
        }
        std::fs::rename(old, target).map_err(|e| format!("{}: {e}", target.display()))?;
    }
    Ok(bad)
}

/// First thing in `main`, before any window: counts this start against the
/// waiting install, and rolls it back once it has failed too often.
pub fn on_start(dir: &Path, current: &str) -> Start {
    let Some(mut pending) = read_json::<Pending>(&pending_path(dir)) else {
        return Start::Normal;
    };
    if crate::manifest::version(&pending.version) != crate::manifest::version(current) {
        // the install didn't take (or was undone by hand): nothing to watch
        if crate::manifest::version(&pending.from) == crate::manifest::version(current) {
            let _ = std::fs::remove_file(pending_path(dir));
        }
        return Start::Normal;
    }
    pending.attempts += 1;
    if pending.attempts <= MAX_UNCONFIRMED_STARTS {
        write_or_log(&pending_path(dir), &pending);
        return Start::Normal;
    }
    log::error!(
        "Update {} didn't start {} times, going back to {}",
        pending.version,
        MAX_UNCONFIRMED_STARTS,
        pending.from
    );
    match undo(&pending.plan) {
        Ok(bad) => {
            crate::apply::leave_for_next_start(dir, bad);
            let _ = std::fs::remove_file(pending_path(dir));
            let mut refused = refused(dir);
            refused.push(pending.version.clone());
            write_or_log(&refused_path(dir), &refused);
            push_report(
                dir,
                Report {
                    version: pending.version.clone(),
                    from: pending.from.clone(),
                    outcome: Outcome::RolledBack,
                },
            );
            crate::stage::clear(dir);
            match crate::apply::relaunch(&pending.plan.relaunch, std::process::id()) {
                Ok(()) => Start::RolledBack,
                Err(e) => {
                    log::error!("Could not start {}: {e}", pending.plan.relaunch.display());
                    Start::Normal
                }
            }
        }
        Err(e) => {
            // the record stays (with its count past the limit): the next
            // start finishes the rollback
            log::error!(
                "Could not roll back {}, trying again next start: {e}",
                pending.version
            );
            write_or_log(&pending_path(dir), &pending);
            Start::Normal
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two updates in a row, the first never confirmed, keep their old file
    /// under the same name: it has to survive the second one.
    #[test]
    fn a_second_install_keeps_its_own_old_file() {
        let dir =
            std::env::temp_dir().join(format!("hydra-update-test-{}-arm", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (app, old) = (dir.join("Hydra.AppImage"), dir.join(".Hydra.hydra-old"));
        let plan = Plan {
            restore: vec![(app.clone(), old.clone())],
            remove: Vec::new(),
            relaunch: app.clone(),
        };

        std::fs::write(&app, "2").unwrap();
        std::fs::write(&old, "1").unwrap();
        arm(&dir, "2.0.0", "1.0.0", plan.clone()).unwrap();
        std::fs::write(&app, "3").unwrap();
        std::fs::write(&old, "2").unwrap();
        arm(&dir, "3.0.0", "2.0.0", plan.clone()).unwrap();

        assert_eq!(std::fs::read_to_string(&old).unwrap(), "2");
        undo(&plan).unwrap();
        assert_eq!(std::fs::read_to_string(&app).unwrap(), "2");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
