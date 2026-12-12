#[cfg(unix)]
const MILLIS_PER_SECOND: u64 = 1000;
#[cfg(unix)]
const NANOS_PER_MILLI: u64 = 1_000_000;
#[cfg(unix)]
const FALLBACK_SCREEN: (u32, u32) = (1920, 1080);

#[cfg(windows)]
pub fn tick_ms() -> u32 {
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() as u32 }
}

#[cfg(unix)]
pub fn tick_ms() -> u32 {
    let mut now = std::mem::MaybeUninit::<libc::timespec>::uninit();
    unsafe {
        libc::clock_gettime(libc::CLOCK_MONOTONIC, now.as_mut_ptr());
        let now = now.assume_init();
        (now.tv_sec as u64 * MILLIS_PER_SECOND + now.tv_nsec as u64 / NANOS_PER_MILLI) as u32
    }
}

#[cfg(windows)]
pub(crate) fn screen_size() -> (u32, u32) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};
    let (width, height) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
    (width.max(1) as u32, height.max(1) as u32)
}

#[cfg(unix)]
pub(crate) fn screen_size() -> (u32, u32) {
    FALLBACK_SCREEN
}
