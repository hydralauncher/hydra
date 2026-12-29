use std::fs;
use std::path::{Path, PathBuf};

use super::attr;

const CPU_CHIPS: [&str; 3] = ["k10temp", "zenpower", "coretemp"];
/// Best first. `Tctl` can carry a fan-control offset that `Tdie` does not.
const CPU_LABELS: [&str; 3] = ["Package id 0", "Tdie", "Tctl"];
const GPU_LABELS: [&str; 1] = ["edge"];
/// The most inputs of one kind a chip is searched for.
const MAX_INPUTS: u32 = 32;

pub struct Chip {
    name: String,
    temperature: Option<PathBuf>,
    fans: Vec<PathBuf>,
    power: Option<PathBuf>,
}

impl Chip {
    pub fn open(directory: &Path) -> Option<Self> {
        let name = fs::read_to_string(directory.join("name")).ok()?;
        let name = name.trim().to_owned();
        Some(Self {
            temperature: temperature_input(directory, &name),
            fans: (1..=MAX_INPUTS)
                .map(|index| directory.join(format!("fan{index}_input")))
                .filter(|path| path.exists())
                .collect(),
            power: ["power1_average", "power1_input"]
                .iter()
                .map(|file| directory.join(file))
                .find(|path| path.exists()),
            name,
        })
    }

    /// Degrees Celsius.
    pub fn temperature(&self) -> Option<f32> {
        let millidegrees: i32 = attr::number(self.temperature.as_deref()?)?;
        Some(millidegrees as f32 / 1000.0)
    }

    pub fn cpu_temperature(&self) -> Option<f32> {
        CPU_CHIPS
            .contains(&self.name.as_str())
            .then(|| self.temperature())
            .flatten()
    }

    pub fn fan_rpm(&self) -> Option<u32> {
        self.fans.iter().filter_map(|fan| attr::number(fan)).max()
    }

    /// Watts.
    pub fn power(&self) -> Option<f32> {
        let microwatts: u64 = attr::number(self.power.as_deref()?)?;
        Some(microwatts as f32 / 1_000_000.0)
    }
}

pub fn discover(root: &Path) -> Vec<Chip> {
    attr::numbered(root, "hwmon")
        .iter()
        .filter_map(|directory| Chip::open(directory))
        .collect()
}

fn temperature_input(directory: &Path, name: &str) -> Option<PathBuf> {
    let labels: &[&str] = if CPU_CHIPS.contains(&name) {
        &CPU_LABELS
    } else {
        &GPU_LABELS
    };
    let inputs: Vec<(String, PathBuf)> = (1..=MAX_INPUTS)
        .filter_map(|index| {
            let input = directory.join(format!("temp{index}_input"));
            let label = fs::read_to_string(directory.join(format!("temp{index}_label")));
            input
                .exists()
                .then(|| (label.unwrap_or_default().trim().to_owned(), input))
        })
        .collect();
    let labelled = labels
        .iter()
        .find_map(|wanted| inputs.iter().find(|(label, _)| label == wanted));
    // coretemp without a package sensor has only single cores, which are not it.
    let first = inputs.first().filter(|_| name != "coretemp");
    labelled.or(first).map(|(_, input)| input.clone())
}

#[cfg(test)]
mod tests {
    use super::super::fixture::Tree;
    use super::*;

    #[test]
    fn takes_the_package_sensor_of_a_cpu_chip() {
        let tree = Tree::new();
        tree.write("chip/name", "coretemp\n");
        tree.write("chip/temp1_label", "Core 0\n");
        tree.write("chip/temp1_input", "41000\n");
        tree.write("chip/temp2_label", "Package id 0\n");
        tree.write("chip/temp2_input", "52500\n");
        let chip = Chip::open(&tree.root().join("chip")).expect("a chip");
        assert_eq!(chip.cpu_temperature(), Some(52.5));
        assert_eq!(chip.fan_rpm(), None);
        assert_eq!(chip.power(), None);
    }

    #[test]
    fn another_chips_temperature_is_not_the_cpus() {
        let tree = Tree::new();
        tree.write("chip/name", "nvme\n");
        tree.write("chip/temp1_input", "38000\n");
        let chip = Chip::open(&tree.root().join("chip")).expect("a chip");
        assert_eq!(chip.cpu_temperature(), None);
    }

    #[test]
    fn an_unreadable_value_is_unknown() {
        let tree = Tree::new();
        tree.write("chip/name", "k10temp\n");
        tree.write("chip/temp1_input", "\n");
        let chip = Chip::open(&tree.root().join("chip")).expect("a chip");
        assert_eq!(chip.cpu_temperature(), None);
    }
}
