mod adapters;
mod battery;
mod cores;
mod gpu_engine;

use super::{Reading, Wanted};

pub struct Probe {
    gpu: Option<gpu_engine::GpuEngines>,
    adapters: adapters::Adapters,
    performance_flags: Vec<bool>,
}

impl Probe {
    pub fn new() -> Self {
        Self {
            gpu: gpu_engine::GpuEngines::open(),
            adapters: adapters::Adapters::list(),
            performance_flags: cores::performance_flags(),
        }
    }

    pub fn performance_flags(&self) -> &[bool] {
        &self.performance_flags
    }

    // Temperatures, fan and power stay unknown: Windows has no reliable unprivileged source.
    pub fn read(&mut self, _wanted: Wanted, reading: &mut Reading) {
        reading.gpu_load = self.gpu.as_mut().and_then(gpu_engine::GpuEngines::load);
        let busiest = self.gpu.as_ref().and_then(gpu_engine::GpuEngines::busiest);
        reading.gpu_name = self.adapters.name(busiest);
        if let Some((adapter, total)) = self.adapters.memory(busiest) {
            let used = self.gpu.as_mut().and_then(|gpu| gpu.memory_used(adapter));
            reading.gpu_memory_used = used;
            reading.gpu_memory_total = used.map(|_| total);
        }
        reading.battery = battery::read();
    }
}
