//! Linux's `/sys`. Everything is found once, under a root the tests replace,
//! and only its values are read again each time.

mod attr;
mod cpu;
mod drm;
#[cfg(test)]
mod fixture;
mod hwmon;
mod power_supply;
mod rapl;

use std::path::Path;

use super::gpu::{GpuSample, busier};
use super::{Reading, Wanted};

pub struct Sysfs {
    chips: Vec<hwmon::Chip>,
    gpus: Vec<drm::Gpu>,
    rapl: Option<rapl::Rapl>,
    batteries: Vec<std::path::PathBuf>,
    performance_flags: Vec<bool>,
}

impl Sysfs {
    pub fn discover(root: &Path) -> Self {
        Self {
            chips: hwmon::discover(&root.join("class/hwmon")),
            gpus: drm::discover(&root.join("class/drm")),
            rapl: rapl::Rapl::open(&root.join("class/powercap/intel-rapl:0")),
            batteries: power_supply::discover(&root.join("class/power_supply")),
            performance_flags: cpu::performance_flags(&root.join("devices")),
        }
    }

    pub fn performance_flags(&self) -> &[bool] {
        &self.performance_flags
    }

    /// The card whose load sysfs gives, or else the first one with a name.
    pub fn gpu_name(&self) -> Option<String> {
        let named = |gpu: &drm::Gpu| gpu.name();
        self.gpus
            .iter()
            .filter(|gpu| gpu.has_load())
            .find_map(named)
            .or_else(|| self.gpus.iter().find_map(named))
    }

    /// `others` are GPUs that sysfs cannot describe.
    pub fn read(
        &mut self,
        wanted: Wanted,
        others: impl Iterator<Item = GpuSample>,
        reading: &mut Reading,
    ) {
        reading.cpu_temperature = self.chips.iter().find_map(hwmon::Chip::cpu_temperature);
        if wanted.fan {
            reading.fan_rpm = self.chips.iter().filter_map(hwmon::Chip::fan_rpm).max();
        }
        match &mut self.rapl {
            Some(rapl) if wanted.power => reading.cpu_power = rapl.watts(),
            Some(rapl) => rapl.forget(),
            None => {}
        }
        let gpu = self
            .gpus
            .iter()
            .map(|gpu| gpu.sample(wanted.power))
            .chain(others)
            .fold(GpuSample::default(), busier);
        reading.gpu_load = gpu.load;
        reading.gpu_temperature = gpu.temperature;
        reading.gpu_power = gpu.power;
        reading.battery = self
            .batteries
            .iter()
            .find_map(|battery| power_supply::read(battery));
    }
}

#[cfg(test)]
mod tests {
    use std::iter;

    use super::fixture::Tree;
    use super::*;

    #[test]
    fn a_machine_with_nothing_gives_nothing() {
        let tree = Tree::new();
        let mut reading = Reading::default();
        let wanted = Wanted {
            cores: true,
            power: true,
            fan: true,
        };
        let mut sysfs = Sysfs::discover(tree.root());
        sysfs.read(wanted, iter::empty(), &mut reading);
        assert_eq!(reading, Reading::default());
        assert!(sysfs.performance_flags().is_empty());
    }

    #[test]
    fn skips_the_fan_unless_it_is_wanted() {
        let tree = Tree::new();
        tree.write("class/hwmon/hwmon0/name", "nct6775\n");
        tree.write("class/hwmon/hwmon0/fan1_input", "900\n");
        tree.write("class/hwmon/hwmon0/fan2_input", "1400\n");
        let mut sysfs = Sysfs::discover(tree.root());
        let mut reading = Reading::default();
        sysfs.read(Wanted::default(), iter::empty(), &mut reading);
        assert_eq!(reading.fan_rpm, None);
        let wanted = Wanted {
            fan: true,
            ..Wanted::default()
        };
        sysfs.read(wanted, iter::empty(), &mut reading);
        assert_eq!(reading.fan_rpm, Some(1400));
    }
}
