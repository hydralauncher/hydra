//! The meaning of the fields of Windows' `SYSTEM_POWER_STATUS`.

use super::Battery;

const AC_OFFLINE: u8 = 0;
const FLAG_CHARGING: u8 = 8;
const FLAG_NO_BATTERY: u8 = 128;
const UNKNOWN_BYTE: u8 = 255;
const UNKNOWN_SECONDS: u32 = u32::MAX;

pub fn battery(ac_line: u8, flag: u8, percent: u8, seconds_left: u32) -> Option<Battery> {
    let known_flag = flag != UNKNOWN_BYTE;
    if (known_flag && flag & FLAG_NO_BATTERY != 0) || percent > 100 {
        return None;
    }
    let charging = known_flag && flag & FLAG_CHARGING != 0;
    let draining = ac_line == AC_OFFLINE && !charging;
    Some(Battery {
        percent: f32::from(percent),
        charging,
        watts: None,
        minutes_left: (draining && seconds_left != UNKNOWN_SECONDS).then_some(seconds_left / 60),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_a_draining_battery() {
        let read = battery(0, 1, 80, 5400).expect("a battery");
        assert_eq!((read.percent, read.charging), (80.0, false));
        assert_eq!(read.minutes_left, Some(90));
    }

    #[test]
    fn leaves_out_what_windows_does_not_know() {
        assert_eq!(battery(1, 128, 255, UNKNOWN_SECONDS), None);
        assert_eq!(battery(0, 255, 255, UNKNOWN_SECONDS), None);
        let charging = battery(1, 8, 50, 100).expect("a battery");
        assert!(charging.charging);
        assert_eq!(charging.minutes_left, None);
    }
}
