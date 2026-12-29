//! Only what `sysinfo` reads.

use super::{Reading, Wanted};

pub struct Probe;

impl Probe {
    pub fn new() -> Self {
        Self
    }

    pub fn performance_flags(&self) -> &[bool] {
        &[]
    }

    pub fn read(&mut self, _wanted: Wanted, _reading: &mut Reading) {}
}
