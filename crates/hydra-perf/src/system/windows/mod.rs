mod battery;
mod cores;
mod gpu_engine;

use super::{Reading, Wanted};

pub struct Probe {
    gpu: Option<gpu_engine::GpuEngines>,
    performance_flags: Vec<bool>,
}

impl Probe {
    pub fn new() -> Self {
        Self {
            gpu: gpu_engine::GpuEngines::open(),
            performance_flags: cores::performance_flags(),
        }
    }

    pub fn performance_flags(&self) -> &[bool] {
        &self.performance_flags
    }

    // Temperatures, fan and power stay unknown: Windows has no reliable unprivileged source.
    pub fn read(&mut self, _wanted: Wanted, reading: &mut Reading) {
        reading.gpu_load = self.gpu.as_mut().and_then(gpu_engine::GpuEngines::load);
        reading.battery = battery::read();
    }
}
