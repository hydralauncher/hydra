#[cfg(unix)]
const MILLIS_PER_SECOND: u64 = 1000;
#[cfg(unix)]
const NANOS_PER_MILLI: u64 = 1_000_000;

#[cfg(windows)]
pub(crate) fn now_ms() -> u32 {
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() as u32 }
}

#[cfg(unix)]
pub(crate) fn now_ms() -> u32 {
    let mut now = std::mem::MaybeUninit::<libc::timespec>::uninit();
    unsafe {
        libc::clock_gettime(libc::CLOCK_MONOTONIC, now.as_mut_ptr());
        let now = now.assume_init();
        (now.tv_sec as u64 * MILLIS_PER_SECOND + now.tv_nsec as u64 / NANOS_PER_MILLI) as u32
    }
}
