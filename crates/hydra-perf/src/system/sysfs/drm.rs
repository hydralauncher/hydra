use std::path::{Path, PathBuf};

use super::super::gpu::GpuSample;
use super::super::names;
use super::{attr, hwmon};

pub struct Gpu {
    busy: Option<PathBuf>,
    memory: Option<(PathBuf, PathBuf)>,
    chip: Option<hwmon::Chip>,
    name: Option<String>,
}

/// Where distributions keep the PCI ID database.
const PCI_IDS: [&str; 2] = ["/usr/share/hwdata/pci.ids", "/usr/share/misc/pci.ids"];

fn hex(path: &Path) -> Option<u16> {
    attr::with_text(path, |text| {
        u16::from_str_radix(text.strip_prefix("0x")?, 16).ok()
    })
}

impl Gpu {
    pub fn sample(&self, power: bool) -> GpuSample<'_> {
        let chip = self.chip.as_ref();
        GpuSample {
            name: self.name.as_deref(),
            load: self
                .busy
                .as_deref()
                .and_then(attr::number::<u8>)
                .map(|busy| f32::from(busy.min(100))),
            temperature: chip.and_then(hwmon::Chip::temperature),
            power: chip.filter(|_| power).and_then(hwmon::Chip::power),
            memory: self
                .memory
                .as_ref()
                .and_then(|(used, total)| Some((attr::number(used)?, attr::number(total)?))),
        }
    }
}

/// Connectors (`card0-eDP-1`) do not match: their suffix is not a number.
pub fn discover(root: &Path) -> Vec<Gpu> {
    let ids = PCI_IDS
        .iter()
        .find_map(|path| std::fs::read_to_string(path).ok())
        .unwrap_or_default();
    attr::numbered(root, "card")
        .iter()
        .map(|card| {
            let device = card.join("device");
            let busy = device.join("gpu_busy_percent");
            let used = device.join("mem_info_vram_used");
            let total = device.join("mem_info_vram_total");
            Gpu {
                busy: busy.exists().then_some(busy),
                memory: (used.exists() && total.exists()).then_some((used, total)),
                chip: hwmon::discover(&device.join("hwmon")).into_iter().next(),
                name: hex(&device.join("vendor"))
                    .zip(hex(&device.join("device")))
                    .and_then(|(vendor, device)| names::graphics(&ids, vendor, device)),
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
        tree.write("card1/device/mem_info_vram_used", "3221225472\n");
        tree.write("card1/device/mem_info_vram_total", "8589934592\n");
        tree.write("card1/device/hwmon/hwmon3/name", "amdgpu\n");
        tree.write("card1/device/hwmon/hwmon3/temp1_label", "edge\n");
        tree.write("card1/device/hwmon/hwmon3/temp1_input", "61000\n");
        tree.write("card1/device/hwmon/hwmon3/power1_average", "15500000\n");
        tree.write("card1-eDP-1/status", "connected\n");
        let gpus = discover(tree.root());
        assert_eq!(gpus.len(), 1);
        let expected = GpuSample {
            name: None,
            load: Some(64.0),
            temperature: Some(61.0),
            power: Some(15.5),
            memory: Some((3 << 30, 8 << 30)),
        };
        assert_eq!(gpus[0].sample(true), expected);
        assert_eq!(gpus[0].sample(false).power, None);
    }
}
