#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuSample<'a> {
    pub name: Option<&'a str>,
    pub load: Option<f32>,
    pub temperature: Option<f32>,
    pub power: Option<f32>,
    /// Bytes of its own memory used, and how many it has.
    pub memory: Option<(u64, u64)>,
}

/// Keeps the busier of two GPUs: a known load beats an unknown one, and
/// between unknown loads the one that reports anything at all.
pub fn busier<'a>(first: GpuSample<'a>, second: GpuSample<'a>) -> GpuSample<'a> {
    let reports = |gpu: &GpuSample| gpu.temperature.is_some() || gpu.power.is_some();
    let second_wins = match (first.load, second.load) {
        (Some(a), Some(b)) => b > a,
        (None, Some(_)) => true,
        (Some(_), None) => false,
        (None, None) => !reports(&first) && reports(&second),
    };
    if second_wins { second } else { first }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gpu(name: &str, load: Option<f32>, temperature: f32) -> GpuSample<'_> {
        GpuSample {
            name: Some(name),
            load,
            temperature: Some(temperature),
            power: None,
            memory: None,
        }
    }

    #[test]
    fn picks_the_busiest_gpu_with_all_its_figures() {
        let picked = [
            gpu("integrated", Some(3.0), 40.0),
            gpu("discrete", Some(97.0), 70.0),
            gpu("silent", None, 90.0),
        ]
        .into_iter()
        .fold(GpuSample::default(), busier);
        assert_eq!(picked, gpu("discrete", Some(97.0), 70.0));
    }

    #[test]
    fn a_gpu_without_load_still_reports_its_temperature() {
        let picked = busier(GpuSample::default(), gpu("only", None, 55.0));
        assert_eq!(picked, gpu("only", None, 55.0));
    }
}
