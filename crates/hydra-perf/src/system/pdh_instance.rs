/// The adapter a `GPU Engine` counter instance belongs to, from a name such as
/// `pid_4_luid_0x00000000_0x0000D1F2_phys_0_eng_0_engtype_3D`.
pub fn adapter_of(instance: &str) -> Option<u64> {
    let (_, luid) = instance.split_once("luid_")?;
    let mut parts = luid.split('_');
    let mut half = || u32::from_str_radix(parts.next()?.strip_prefix("0x")?, 16).ok();
    let high = half()?;
    let low = half()?;
    Some(u64::from(high) << 32 | u64::from(low))
}

/// The process a `GPU Engine` counter instance belongs to.
pub fn process_of(instance: &str) -> Option<u32> {
    let (process, _) = instance.strip_prefix("pid_")?.split_once('_')?;
    process.parse().ok()
}

/// The engine of its adapter a `GPU Engine` counter instance is about.
pub fn engine_of(instance: &str) -> Option<u32> {
    let (_, engine) = instance.split_once("_eng_")?;
    engine.split('_').next()?.parse().ok()
}

/// Per-process utilisation summed for each engine of each adapter. A card's
/// load is that of its busiest engine, as Task Manager shows it: a game may
/// draw on an engine other than the one named 3D.
#[derive(Default)]
pub struct AdapterLoads(Vec<(u64, u32, f64)>);

impl AdapterLoads {
    pub fn clear(&mut self) {
        self.0.clear();
    }

    pub fn add(&mut self, adapter: u64, engine: u32, load: f64) {
        let known = self
            .0
            .iter_mut()
            .find(|(known, part, _)| *known == adapter && *part == engine);
        match known {
            Some((_, _, sum)) => *sum += load,
            None => self.0.push((adapter, engine, load)),
        }
    }

    /// The adapter with the most load, unless none has `least`: an idle
    /// machine's busiest card is whichever one happens to draw the desktop.
    pub fn busiest_adapter(&self, least: f64) -> Option<u64> {
        self.0
            .iter()
            .copied()
            .reduce(|busiest, next| if next.2 > busiest.2 { next } else { busiest })
            .filter(|(_, _, sum)| *sum >= least)
            .map(|(adapter, _, _)| adapter)
    }

    /// The load of `adapter`, or of the busiest one.
    pub fn load(&self, adapter: Option<u64>) -> Option<f32> {
        let sum = self
            .0
            .iter()
            .filter(|(known, _, _)| adapter.is_none_or(|adapter| *known == adapter))
            .map(|(_, _, sum)| *sum)
            .reduce(f64::max);
        sum.map(|sum| sum.clamp(0.0, 100.0) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_adapter_from_an_instance_name() {
        let name = "pid_1234_luid_0x00000001_0x0000D1F2_phys_0_eng_0_engtype_3D";
        assert_eq!(adapter_of(name), Some(0x0000_0001_0000_D1F2));
        assert_eq!(adapter_of("pid_1234_phys_0"), None);
        assert_eq!(adapter_of("pid_1_luid_0x0_zz_phys_0"), None);
        assert_eq!(process_of(name), Some(1234));
        assert_eq!(engine_of(name), Some(0));
        assert_eq!(
            engine_of("pid_1_luid_0x0_0x1_phys_0_eng_12_engtype_copy"),
            Some(12)
        );
        assert_eq!(engine_of("pid_1_luid_0x0_0x1_phys_0"), None);
        assert_eq!(process_of("luid_0x0_0x1"), None);
    }

    #[test]
    fn takes_the_busiest_adapter_and_clamps_it() {
        let mut loads = AdapterLoads::default();
        assert_eq!(loads.load(None), None);
        loads.add(1, 0, 10.0);
        loads.add(2, 0, 30.0);
        loads.add(1, 0, 25.0);
        loads.add(1, 3, 20.0);
        assert_eq!(loads.load(None), Some(35.0));
        assert_eq!(loads.load(Some(2)), Some(30.0));
        assert_eq!(loads.load(Some(3)), None);
        assert_eq!(loads.busiest_adapter(0.0), Some(1));
        assert_eq!(loads.busiest_adapter(50.0), None);
        loads.add(2, 0, 90.0);
        assert_eq!(loads.load(None), Some(100.0));
        assert_eq!(loads.busiest_adapter(0.0), Some(2));
        loads.clear();
        assert_eq!(loads.load(None), None);
        assert_eq!(loads.busiest_adapter(0.0), None);
    }
}
