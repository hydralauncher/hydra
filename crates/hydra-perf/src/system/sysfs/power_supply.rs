use std::path::{Path, PathBuf};

use super::super::Battery;
use super::attr;

pub fn discover(root: &Path) -> Vec<PathBuf> {
    attr::numbered(root, "BAT")
}

pub fn read(battery: &Path) -> Option<Battery> {
    let value = |file: &str| {
        // Some drivers sign the current and power of a discharging battery.
        attr::number::<i64>(&battery.join(file)).map(i64::unsigned_abs)
    };
    let percent = value("capacity")?.min(100) as f32;
    let status = |wanted: &str| {
        attr::with_text(&battery.join("status"), |status| {
            (status == wanted).then_some(())
        })
        .is_some()
    };
    // Microwatts. Zero is what a full or idle battery, and some firmware, give.
    let power = value("power_now")
        .or_else(|| Some(value("current_now")?.saturating_mul(value("voltage_now")?) / 1_000_000))
        .filter(|power| *power > 0);
    let minutes = |left: u64, rate: u64| u32::try_from(left.saturating_mul(60) / rate).ok();
    let minutes_left = status("Discharging")
        .then(|| match value("energy_now") {
            Some(energy) => minutes(energy, power?),
            None => minutes(
                value("charge_now")?,
                value("current_now").filter(|current| *current > 0)?,
            ),
        })
        .flatten();
    Some(Battery {
        percent,
        charging: status("Charging"),
        watts: power.map(|microwatts| microwatts as f32 / 1_000_000.0),
        minutes_left,
    })
}

#[cfg(test)]
mod tests {
    use super::super::fixture::Tree;
    use super::*;

    fn battery(files: &[(&str, &str)]) -> Option<Battery> {
        let tree = Tree::new();
        for (file, text) in files {
            tree.write(&format!("BAT1/{file}"), text);
        }
        read(&discover(tree.root()).pop()?)
    }

    #[test]
    fn works_out_the_time_left_from_energy() {
        let read = battery(&[
            ("capacity", "55\n"),
            ("status", "Discharging\n"),
            ("power_now", "10000000\n"),
            ("energy_now", "25000000\n"),
        ]);
        let expected = Battery {
            percent: 55.0,
            charging: false,
            watts: Some(10.0),
            minutes_left: Some(150),
        };
        assert_eq!(read, Some(expected));
    }

    #[test]
    fn works_out_watts_and_time_from_current_and_charge() {
        let read = battery(&[
            ("capacity", "40\n"),
            ("status", "Discharging\n"),
            ("current_now", "-2000000\n"),
            ("voltage_now", "7500000\n"),
            ("charge_now", "3000000\n"),
        ])
        .expect("a battery");
        assert_eq!(read.watts, Some(15.0));
        assert_eq!(read.minutes_left, Some(90));
    }

    #[test]
    fn a_full_battery_has_no_watts_or_time() {
        let read = battery(&[
            ("capacity", "100\n"),
            ("status", "Full\n"),
            ("power_now", "0\n"),
        ])
        .expect("a battery");
        assert_eq!((read.watts, read.minutes_left), (None, None));
    }

    #[test]
    fn needs_a_capacity() {
        assert_eq!(battery(&[("status", "Charging\n")]), None);
    }
}
