use std::path::Path;

use super::attr;

/// A core is a slower kind when its top clock is this far below the fastest.
/// Favoured cores of one kind differ by less.
const SLOW_CORE_PERCENT: u64 = 80;
const MAX_CPU: usize = 4096;

/// One flag per online CPU, in order: whether it is a performance core. Empty
/// when the machine does not say.
pub fn performance_flags(devices: &Path) -> Vec<bool> {
    let online = cpu_list(&devices.join("system/cpu/online"));
    // Only hybrid Intel machines have this.
    let performance = cpu_list(&devices.join("cpu_core/cpus"));
    if !performance.is_empty() {
        return online.iter().map(|cpu| performance.contains(cpu)).collect();
    }
    let clocks: Option<Vec<u64>> = online
        .iter()
        .map(|cpu| {
            let file = format!("system/cpu/cpu{cpu}/cpufreq/cpuinfo_max_freq");
            attr::number(&devices.join(file))
        })
        .collect();
    let clocks = clocks.unwrap_or_default();
    let fastest = clocks.iter().copied().max().unwrap_or_default();
    clocks
        .iter()
        .map(|clock| clock.saturating_mul(100) >= fastest.saturating_mul(SLOW_CORE_PERCENT))
        .collect()
}

/// A kernel CPU list such as `0-7,16`.
fn cpu_list(path: &Path) -> Vec<usize> {
    let ranges = attr::with_text(path, |text| {
        text.split(',')
            .map(|range| {
                let (first, last) = range.split_once('-').unwrap_or((range, range));
                let first: usize = first.parse().ok()?;
                let last: usize = last.parse().ok()?;
                (last < MAX_CPU).then_some(first..=last)
            })
            .collect::<Option<Vec<_>>>()
    });
    ranges.into_iter().flatten().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::super::fixture::Tree;
    use super::*;

    fn clocks(clocks: &[u64]) -> Vec<bool> {
        let tree = Tree::new();
        tree.write("system/cpu/online", &format!("0-{}\n", clocks.len() - 1));
        for (cpu, clock) in clocks.iter().enumerate() {
            let file = format!("system/cpu/cpu{cpu}/cpufreq/cpuinfo_max_freq");
            tree.write(&file, &format!("{clock}\n"));
        }
        performance_flags(tree.root())
    }

    #[test]
    fn follows_intels_list_of_performance_cpus() {
        let tree = Tree::new();
        tree.write("system/cpu/online", "0,2,4-5\n");
        tree.write("cpu_core/cpus", "0-3\n");
        assert_eq!(performance_flags(tree.root()), [true, true, false, false]);
    }

    #[test]
    fn tells_slow_cores_from_favoured_ones() {
        assert_eq!(clocks(&[5_700_000, 5_400_000]), [true, true]);
        assert_eq!(clocks(&[5_100_000, 3_300_000]), [true, false]);
    }
}
