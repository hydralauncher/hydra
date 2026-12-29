mod nvml;

use std::path::Path;

use super::sysfs::Sysfs;
use super::{Reading, Wanted};

pub struct Probe {
    sysfs: Sysfs,
    nvml: Option<nvml::Nvml>,
    gpu_name: Option<String>,
}

impl Probe {
    pub fn new() -> Self {
        let sysfs = Sysfs::discover(Path::new("/sys"));
        let nvml = nvml::Nvml::load();
        let gpu_name = nvml
            .as_ref()
            .and_then(nvml::Nvml::name)
            .or_else(|| sysfs.gpu_name());
        Self {
            sysfs,
            nvml,
            gpu_name,
        }
    }

    pub fn performance_flags(&self) -> &[bool] {
        self.sysfs.performance_flags()
    }

    pub fn read(&mut self, wanted: Wanted, reading: &mut Reading) {
        let nvidia = self.nvml.iter().flat_map(|nvml| nvml.samples(wanted.power));
        self.sysfs.read(wanted, nvidia, reading);
        reading.gpu_name.clone_from(&self.gpu_name);
    }
}
