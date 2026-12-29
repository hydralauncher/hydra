#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GpuSample {
    pub load: Option<f32>,
    pub temperature: Option<f32>,
    pub power: Option<f32>,
}

/// Keeps the busier of two GPUs: a known load beats an unknown one, and
/// between unknown loads the one that reports anything at all.
pub fn busier(first: GpuSample, second: GpuSample) -> GpuSample {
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

    fn gpu(load: Option<f32>, temperature: f32) -> GpuSample {
        GpuSample {
            load,
            temperature: Some(temperature),
            power: None,
        }
    }

    #[test]
    fn picks_the_busiest_gpu_with_all_its_figures() {
        let picked = [gpu(Some(3.0), 40.0), gpu(Some(97.0), 70.0), gpu(None, 90.0)]
            .into_iter()
            .fold(GpuSample::default(), busier);
        assert_eq!(picked, gpu(Some(97.0), 70.0));
    }

    #[test]
    fn a_gpu_without_load_still_reports_its_temperature() {
        let picked = busier(GpuSample::default(), gpu(None, 55.0));
        assert_eq!(picked, gpu(None, 55.0));
    }
}
