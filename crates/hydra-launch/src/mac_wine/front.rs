//! Hands the front over to a game. macOS gives it to nobody who asks for it
//! while another app has it, so a game that Hydra started would draw behind
//! Hydra's window, without the keyboard, until the user clicks in it.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use std::time::{Duration, Instant};

use super::{desktop, processes, steam};
use crate::processes as system_processes;

const LOOK: Duration = Duration::from_millis(250);
/// Later windows, such as the game's after its launcher's, can wait longer.
const LOOK_LATER: Duration = Duration::from_secs(1);
const SOON: Duration = Duration::from_secs(120);
/// How often it is checked whether the prefix still has programs.
const STILL_THERE: Duration = Duration::from_secs(5);

type HandOver = Box<dyn Fn(u32) + Send + Sync>;
static HAND_OVER: OnceLock<HandOver> = OnceLock::new();

/// How the app gives the front to a process. Called on any thread, and only
/// while this app is in front.
pub fn install(hand_over: impl Fn(u32) + Send + Sync + 'static) {
    let _ = HAND_OVER.set(Box::new(hand_over));
}

/// What to do about a process that shows a window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Next {
    /// macOS doesn't say who is in front.
    Wait,
    /// It has the front, or the user is in another app.
    Leave,
    HandOver,
}

/// Each process counts once: after that the user decides.
fn next(front: Option<u32>, hydra: u32) -> Next {
    match front {
        None => Next::Wait,
        Some(front) if front == hydra => Next::HandOver,
        Some(_) => Next::Leave,
    }
}

/// While this lives, a prefix without programs is one where they don't run yet.
pub(super) struct Starting(#[expect(dead_code, reason = "only its end counts")] Arc<()>);

/// Looks for the windows of a prefix's own programs until all have ended.
pub(super) fn watch(prefix: PathBuf) -> Starting {
    let starting = Arc::new(());
    let weak = Arc::downgrade(&starting);
    if HAND_OVER.get().is_some() {
        std::thread::spawn(move || look(&prefix, &weak));
    }
    Starting(starting)
}

fn look(prefix: &std::path::Path, starting: &Weak<()>) {
    let began = Instant::now();
    let mut checked = Instant::now();
    // not the game's, or dealt with
    let mut known: HashSet<u32> = HashSet::from([std::process::id()]);
    static WARNED: AtomicBool = AtomicBool::new(false);
    loop {
        let Some(windows) = desktop::windows() else {
            if !WARNED.swap(true, Ordering::Relaxed) {
                log::warn!("[mac_wine] macOS doesn't tell about windows");
            }
            return;
        };
        let new: HashSet<u32> = windows
            .iter()
            .filter(|window| window.on_screen && !known.contains(&window.pid))
            .map(|window| window.pid)
            .collect();
        let over = checked.elapsed() > STILL_THERE;
        if over || !new.is_empty() {
            checked = Instant::now();
            let programs = processes::in_prefix(&system_processes::list(), prefix);
            if programs.is_empty() && starting.strong_count() == 0 {
                return;
            }
            for pid in new {
                let game = programs
                    .iter()
                    .find(|p| p.pid == pid)
                    .filter(|p| !p.system && !steam::is_client(p));
                let Some(game) = game else {
                    known.insert(pid);
                    continue;
                };
                let next = next(desktop::front(), std::process::id());
                if next == Next::Wait {
                    continue;
                }
                known.insert(pid);
                let name = game.program.file_name().unwrap_or_default();
                log::info!(
                    "[mac_wine] the first window of {} (pid {pid}): {next:?}",
                    name.to_string_lossy()
                );
                if next == Next::HandOver
                    && let Some(hand_over) = HAND_OVER.get()
                {
                    hand_over(pid);
                }
            }
        }
        std::thread::sleep(if began.elapsed() < SOON {
            LOOK
        } else {
            LOOK_LATER
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_hydra_gives_its_front_away() {
        assert_eq!(next(Some(7), 7), Next::HandOver);
        assert_eq!(next(Some(8), 7), Next::Leave);
        assert_eq!(next(None, 7), Next::Wait);
    }
}
