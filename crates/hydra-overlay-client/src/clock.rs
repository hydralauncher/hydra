#[cfg(unix)]
const MILLIS_PER_SECOND: u64 = 1000;
#[cfg(unix)]
const NANOS_PER_MILLI: u64 = 1_000_000;

/// Microseconds on a monotonic clock that wraps: only for the distance
/// between two presents.
pub fn now_us() -> u32 {
    static ORIGIN: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    ORIGIN
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_micros() as u32
}

#[cfg(windows)]
pub fn now_ms() -> u32 {
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() as u32 }
}

#[cfg(unix)]
pub fn now_ms() -> u32 {
    let mut now = std::mem::MaybeUninit::<libc::timespec>::uninit();
    unsafe {
        libc::clock_gettime(libc::CLOCK_MONOTONIC, now.as_mut_ptr());
        let now = now.assume_init();
        (now.tv_sec as u64 * MILLIS_PER_SECOND + now.tv_nsec as u64 / NANOS_PER_MILLI) as u32
    }
}
