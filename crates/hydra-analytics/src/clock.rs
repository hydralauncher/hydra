//! Time that survives the system clock moving: durations come from the time
//! since boot (sleep included), and timestamps are that plus one offset, set
//! at the start and corrected when the settings server disagrees.

use std::sync::atomic::{AtomicI64, Ordering};

use chrono::{DateTime, SecondsFormat};

/// Wall time minus time since boot.
static OFFSET: AtomicI64 = AtomicI64::new(0);

pub const MINUTE: u64 = 60_000;
pub const HOUR: u64 = 60 * MINUTE;
pub const DAY: u64 = 24 * HOUR;

/// A clock this far from the server's is wrong.
const MAX_SKEW: u64 = 5 * MINUTE;

/// Milliseconds since boot.
#[cfg(windows)]
pub fn up_ms() -> u64 {
    // SAFETY: a plain Win32 call without arguments.
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
}

/// Milliseconds since boot (async-signal-safe).
#[cfg(unix)]
pub fn up_ms() -> u64 {
    // CLOCK_MONOTONIC stops while a Linux PC sleeps; macOS' equivalent of
    // BOOTTIME is its CLOCK_MONOTONIC
    #[cfg(target_os = "linux")]
    const CLOCK: libc::clockid_t = libc::CLOCK_BOOTTIME;
    #[cfg(not(target_os = "linux"))]
    const CLOCK: libc::clockid_t = libc::CLOCK_MONOTONIC;
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the call writes the timespec it is given.
    unsafe { libc::clock_gettime(CLOCK, &mut time) };
    time.tv_sec as u64 * 1000 + time.tv_nsec as u64 / 1_000_000
}

pub fn start() {
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    OFFSET.store(wall - up_ms() as i64, Ordering::Relaxed);
}

/// The settings response's `Date` header: the server's time, when this PC's
/// clock is off.
pub fn correct(date: &str) {
    let Ok(server) = DateTime::parse_from_rfc2822(date) else {
        return;
    };
    let (server, up) = (server.timestamp_millis(), up_ms());
    if server.abs_diff(wall(up)) > MAX_SKEW {
        OFFSET.store(server - up as i64, Ordering::Relaxed);
    }
}

/// The wall time (ms since 1970) at a time since boot.
pub fn wall(up_ms: u64) -> i64 {
    OFFSET.load(Ordering::Relaxed).wrapping_add(up_ms as i64)
}

/// The time since boot at a wall time, for [`wall`]. A time before this boot
/// wraps around, and [`wall`] gives it back all the same.
pub fn up_at(wall_ms: i64) -> u64 {
    wall_ms.wrapping_sub(OFFSET.load(Ordering::Relaxed)) as u64
}

/// Days since 1970 (UTC), for the daily caps.
pub fn today() -> i64 {
    wall(up_ms()).div_euclid(DAY as i64)
}

pub fn iso(wall_ms: i64) -> String {
    DateTime::from_timestamp_millis(wall_ms)
        .unwrap_or_default()
        .to_rfc3339_opts(SecondsFormat::Millis, true)
}
