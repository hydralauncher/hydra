mod nvml;

use std::path::Path;

use super::sysfs::Sysfs;
use super::{Reading, Wanted};

pub struct Probe {
    sysfs: Sysfs,
    nvml: Option<nvml::Nvml>,
}

impl Probe {
    pub fn new() -> Self {
        Self {
            sysfs: Sysfs::discover(Path::new("/sys")),
            nvml: nvml::Nvml::load(),
        }
    }

    pub fn performance_flags(&self) -> &[bool] {
        self.sysfs.performance_flags()
    }

    pub fn read(&mut self, wanted: Wanted, reading: &mut Reading) {
        let nvidia = self.nvml.iter().flat_map(|nvml| nvml.samples(wanted.power));
        self.sysfs.read(wanted, nvidia, reading);
    }
}
