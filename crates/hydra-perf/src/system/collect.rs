use sysinfo::System;

use super::cores::leading_performance_cores;
use super::{Reading, Wanted, names, platform};

pub struct Collector {
    /// `None` where `sysinfo` cannot run at all.
    system: Option<System>,
    probe: platform::Probe,
    primed: bool,
    cpu_name: Option<String>,
}

impl Collector {
    pub fn new() -> Self {
        Self {
            system: System::new()
                .inspect_err(|error| log::warn!("no CPU or memory readings: {error}"))
                .ok(),
            probe: platform::Probe::new(),
            primed: false,
            cpu_name: None,
        }
    }

    pub fn read(&mut self, wanted: Wanted) -> Reading {
        let mut reading = Reading::default();
        if let Some(system) = &mut self.system {
            let flags = self.probe.performance_flags();
            // CPU usage is a difference between two refreshes: the first has none.
            system.refresh_cpu_usage();
            if std::mem::replace(&mut self.primed, true) {
                read_cpu(system, flags, wanted, &mut reading);
            }
            read_memory(system, &mut reading);
            if self.cpu_name.is_none() {
                self.cpu_name = system
                    .cpus()
                    .first()
                    .and_then(|cpu| names::processor(cpu.brand()));
            }
        }
        reading.cpu_name.clone_from(&self.cpu_name);
        self.probe.read(wanted, &mut reading);
        reading
    }
}

fn read_cpu(system: &System, flags: &[bool], wanted: Wanted, reading: &mut Reading) {
    if system.cpus().is_empty() {
        return;
    }
    reading.cpu_load = percent(system.global_cpu_usage());
    if !wanted.cores {
        return;
    }
    // All or nothing: a gap would shift every later core out of its place.
    reading.cores = system
        .cpus()
        .iter()
        .map(|cpu| percent(cpu.usage()))
        .collect::<Option<Vec<_>>>()
        .unwrap_or_default();
    reading.performance_cores = leading_performance_cores(flags, reading.cores.len());
}

fn read_memory(system: &mut System, reading: &mut Reading) {
    system.refresh_memory();
    let total = system.total_memory();
    if total > 0 {
        reading.memory_total = Some(total);
        reading.memory_used = Some(system.used_memory()).filter(|used| *used > 0);
    }
    if system.total_swap() > 0 {
        reading.swap_used = Some(system.used_swap());
    }
}

fn percent(value: f32) -> Option<f32> {
    value.is_finite().then(|| value.clamp(0.0, 100.0))
}
