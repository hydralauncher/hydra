//! The names of the processor and the graphics card, as short as they stay clear.

const DROPPED: [&str; 4] = ["CPU", "Processor", "(R)", "(TM)"];

/// `Intel(R) Core(TM) i7-11700K CPU @ 3.60GHz` to `Intel Core i7-11700K`,
/// `AMD Ryzen 7 7800X3D 8-Core Processor` to `AMD Ryzen 7 7800X3D`.
pub fn processor(brand: &str) -> Option<String> {
    let brand = brand.split(" @ ").next().unwrap_or(brand);
    let brand = brand.split(" with ").next().unwrap_or(brand);
    let mut cleaned = brand.to_string();
    for mark in ["(R)", "(r)", "(TM)", "(tm)"] {
        cleaned = cleaned.replace(mark, " ");
    }
    let mut words: Vec<&str> = cleaned
        .split_whitespace()
        .filter(|word| !DROPPED.contains(word) && !word.ends_with("-Core"))
        .collect();
    // `11th Gen Intel Core`: the model number already says the generation.
    if words.get(1) == Some(&"Gen") {
        words.drain(..2);
    }
    (!words.is_empty()).then(|| words.join(" "))
}

/// The name `pci.ids` gives a graphics card, with a short vendor in front:
/// `AMD Radeon RX 6800 XT`. The marketing name is the part in brackets.
#[cfg(any(target_os = "linux", test))]
pub fn graphics(ids: &str, vendor: u16, device: u16) -> Option<String> {
    let (vendor_id, device_id) = (format!("{vendor:04x}"), format!("{device:04x}"));
    let mut lines = ids.lines().skip_while(|line| {
        line.starts_with(['\t', '#']) || line.split_whitespace().next() != Some(&vendor_id)
    });
    lines.next()?;
    let name = lines
        .take_while(|line| line.starts_with(['\t', '#']) || line.is_empty())
        .filter(|line| !line.starts_with("\t\t"))
        .find_map(|line| line.strip_prefix('\t')?.strip_prefix(device_id.as_str()))?
        .trim();
    let name = match (name.rfind('['), name.rfind(']')) {
        (Some(open), Some(close)) if open < close => &name[open + 1..close],
        _ => name,
    };
    let maker = match vendor {
        0x1002 => "AMD",
        0x10de => "NVIDIA",
        0x8086 => "Intel",
        _ => "",
    };
    Some(if maker.is_empty() || name.starts_with(maker) {
        name.to_string()
    } else {
        format!("{maker} {name}")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn processors_lose_their_marks_and_clock() {
        assert_eq!(
            processor("Intel(R) Core(TM) i7-11700K CPU @ 3.60GHz").as_deref(),
            Some("Intel Core i7-11700K")
        );
        assert_eq!(
            processor("11th Gen Intel(R) Core(TM) i7-11700K @ 3.60GHz").as_deref(),
            Some("Intel Core i7-11700K")
        );
        assert_eq!(
            processor("AMD Ryzen 7 7800X3D 8-Core Processor").as_deref(),
            Some("AMD Ryzen 7 7800X3D")
        );
        assert_eq!(
            processor("AMD Ryzen 7 5700U with Radeon Graphics").as_deref(),
            Some("AMD Ryzen 7 5700U")
        );
        assert_eq!(processor("  "), None);
    }

    const IDS: &str = "# comment\n1002  Advanced Micro Devices, Inc. [AMD/ATI]\n\t163f  VanGogh [AMD Custom GPU 0405]\n\t73bf  Navi 21 [Radeon RX 6800/6800 XT / 6900 XT]\n\t\t1002 0e3a  Reference\n10de  NVIDIA Corporation\n\t2484  GA104 [GeForce RTX 3070]\n\t73bf  Not this one\n";

    #[test]
    fn graphics_take_the_marketing_name_of_their_own_vendor() {
        assert_eq!(
            graphics(IDS, 0x1002, 0x73bf).as_deref(),
            Some("AMD Radeon RX 6800/6800 XT / 6900 XT")
        );
        assert_eq!(
            graphics(IDS, 0x1002, 0x163f).as_deref(),
            Some("AMD Custom GPU 0405")
        );
        assert_eq!(
            graphics(IDS, 0x10de, 0x2484).as_deref(),
            Some("NVIDIA GeForce RTX 3070")
        );
        assert_eq!(graphics(IDS, 0x1002, 0x2484), None);
        assert_eq!(graphics(IDS, 0x8086, 0x0001), None);
    }
}
