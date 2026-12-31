mod adapters;
mod battery;
mod cores;
mod gpu_engine;

use super::{Reading, Wanted};

pub struct Probe {
    gpu: Option<gpu_engine::GpuEngines>,
    adapters: adapters::Adapters,
    performance_flags: Vec<bool>,
    /// The card last found in use, kept while the game idles.
    held: Option<u64>,
}

impl Probe {
    pub fn new() -> Self {
        Self {
            gpu: gpu_engine::GpuEngines::open(),
            adapters: adapters::Adapters::list(),
            performance_flags: cores::performance_flags(),
            held: None,
        }
    }

    pub fn performance_flags(&self) -> &[bool] {
        &self.performance_flags
    }

    // Temperatures, fan and power stay unknown: Windows has no reliable unprivileged source.
    pub fn read(&mut self, wanted: Wanted, reading: &mut Reading) {
        let sampled = self
            .gpu
            .as_mut()
            .is_some_and(|gpu| gpu.sample(wanted.process));
        let adapter = self
            .gpu
            .as_ref()
            .filter(|_| sampled)
            .and_then(gpu_engine::GpuEngines::adapter)
            .or(self.held)
            .or_else(|| self.adapters.largest());
        self.held = adapter;
        if sampled {
            let gpu = self.gpu.as_ref();
            reading.gpu_load = gpu
                .and_then(|gpu| gpu.load(adapter))
                .or(adapter.map(|_| 0.0));
        }
        reading.gpu_name = self.adapters.name(adapter);
        if let Some((adapter, total)) = self.adapters.memory(adapter) {
            let used = self.gpu.as_mut().and_then(|gpu| gpu.memory_used(adapter));
            reading.gpu_memory_used = used;
            reading.gpu_memory_total = used.map(|_| total);
        }
        reading.battery = battery::read();
    }
}
