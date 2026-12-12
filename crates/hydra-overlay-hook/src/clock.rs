use windows::Win32::System::SystemInformation::GetTickCount64;

pub(crate) fn now_ms() -> u32 {
    unsafe { GetTickCount64() as u32 }
}
