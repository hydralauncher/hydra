use std::path::{Path, PathBuf};

use super::super::gpu::GpuSample;
use super::{attr, hwmon};

pub struct Gpu {
    busy: Option<PathBuf>,
    chip: Option<hwmon::Chip>,
}

impl Gpu {
    pub fn sample(&self, power: bool) -> GpuSample {
        let chip = self.chip.as_ref();
        GpuSample {
            load: self
                .busy
                .as_deref()
                .and_then(attr::number::<u8>)
                .map(|busy| f32::from(busy.min(100))),
            temperature: chip.and_then(hwmon::Chip::temperature),
            power: chip.filter(|_| power).and_then(hwmon::Chip::power),
        }
    }
}

/// Connectors (`card0-eDP-1`) do not match: their suffix is not a number.
pub fn discover(root: &Path) -> Vec<Gpu> {
    attr::numbered(root, "card")
        .iter()
        .map(|card| {
            let device = card.join("device");
            let busy = device.join("gpu_busy_percent");
            Gpu {
                busy: busy.exists().then_some(busy),
                chip: hwmon::discover(&device.join("hwmon")).into_iter().next(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::fixture::Tree;
    use super::*;

    #[test]
    fn reads_a_card_and_its_own_sensors() {
        let tree = Tree::new();
        tree.write("card1/device/gpu_busy_percent", "64\n");
        tree.write("card1/device/hwmon/hwmon3/name", "amdgpu\n");
        tree.write("card1/device/hwmon/hwmon3/temp1_label", "edge\n");
        tree.write("card1/device/hwmon/hwmon3/temp1_input", "61000\n");
        tree.write("card1/device/hwmon/hwmon3/power1_average", "15500000\n");
        tree.write("card1-eDP-1/status", "connected\n");
        let gpus = discover(tree.root());
        assert_eq!(gpus.len(), 1);
        let expected = GpuSample {
            load: Some(64.0),
            temperature: Some(61.0),
            power: Some(15.5),
        };
        assert_eq!(gpus[0].sample(true), expected);
        assert_eq!(gpus[0].sample(false).power, None);
    }
}
