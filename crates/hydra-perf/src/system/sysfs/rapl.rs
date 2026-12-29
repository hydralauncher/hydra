use std::path::{Path, PathBuf};
use std::time::Instant;

use super::attr;

/// The CPU package's energy counter. Most kernels let only root read it.
pub struct Rapl {
    energy: PathBuf,
    /// Where the counter wraps back to zero, in microjoules.
    range: Option<u64>,
    previous: Option<(Instant, u64)>,
}

impl Rapl {
    pub fn open(zone: &Path) -> Option<Self> {
        attr::with_text(&zone.join("name"), |name| {
            name.starts_with("package").then_some(())
        })?;
        let energy = zone.join("energy_uj");
        attr::number::<u64>(&energy)?;
        Some(Self {
            range: attr::number(&zone.join("max_energy_range_uj")),
            energy,
            previous: None,
        })
    }

    /// Mean watts since the last call; `None` on the first.
    pub fn watts(&mut self) -> Option<f32> {
        let now = (Instant::now(), attr::number(&self.energy)?);
        let (then, before) = self.previous.replace(now)?;
        let spent = microjoules_spent(before, now.1, self.range)?;
        let seconds = now.0.duration_since(then).as_secs_f64();
        (seconds > 0.0).then(|| (spent as f64 / 1_000_000.0 / seconds) as f32)
    }

    pub fn forget(&mut self) {
        self.previous = None;
    }
}

fn microjoules_spent(before: u64, after: u64, range: Option<u64>) -> Option<u64> {
    after
        .checked_sub(before)
        .or_else(|| range?.checked_sub(before)?.checked_add(after))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wrapped_counter_still_counts() {
        assert_eq!(microjoules_spent(10, 30, None), Some(20));
        assert_eq!(microjoules_spent(90, 5, Some(100)), Some(15));
        assert_eq!(microjoules_spent(90, 5, None), None);
    }
}
