use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

use super::super::{Battery, power_status};

pub fn read() -> Option<Battery> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the call fills the struct it is given.
    if unsafe { GetSystemPowerStatus(&mut status) } == 0 {
        return None;
    }
    power_status::battery(
        status.ACLineStatus,
        status.BatteryFlag,
        status.BatteryLifePercent,
        status.BatteryLifeTime,
    )
}
