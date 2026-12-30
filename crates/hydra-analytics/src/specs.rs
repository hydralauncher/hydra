//! What the PC is. The only text in an event that is not from a list in the
//! code: it comes from the hardware and the OS, and is cut to plain characters.

use serde_json::{Map, Value, json};

const MAX_CHARS: usize = 80;
const BYTES_PER_GB: f64 = (1u32 << 30) as f64;

/// Read once, on the background thread.
#[derive(Clone, Debug, Default)]
pub struct PcSpecs {
    /// `11 (26300)`, `Ubuntu 24.04`.
    pub os_version: Option<String>,
    /// The processor's name.
    pub cpu: Option<String>,
    /// The handheld's maker and model (`Valve Galileo`).
    pub device: Option<String>,
    pub memory_bytes: u64,
}

/// What the main window is drawn with and on, known once it exists.
#[derive(Clone, Debug, Default)]
pub struct WindowSpecs {
    pub gpu: String,
    pub gpu_driver: String,
    /// The screen, in its own pixels.
    pub screen: Option<(u32, u32)>,
}

impl PcSpecs {
    pub(crate) fn properties(&self) -> Map<String, Value> {
        let mut map = Map::new();
        let os = match std::env::consts::OS {
            "windows" => "Windows",
            "linux" => "Linux",
            "macos" => "Mac OS X",
            _ => "other",
        };
        map.insert("$os".into(), json!(os));
        text(&mut map, "$os_version", self.os_version.as_deref());
        text(&mut map, "cpu", self.cpu.as_deref());
        text(&mut map, "device", self.device.as_deref());
        if let Ok(threads) = std::thread::available_parallelism() {
            map.insert("cpu_threads".into(), json!(threads.get()));
        }
        if self.memory_bytes > 0 {
            let gb = (self.memory_bytes as f64 / BYTES_PER_GB).round() as u64;
            map.insert("memory_gb".into(), json!(gb));
        }
        map
    }
}

impl WindowSpecs {
    pub(crate) fn add_to(&self, map: &mut Map<String, Value>) {
        text(map, "gpu", Some(&self.gpu));
        text(map, "gpu_driver", Some(&self.gpu_driver));
        if let Some((width, height)) = self.screen {
            map.insert("screen_width".into(), json!(width));
            map.insert("screen_height".into(), json!(height));
        }
    }
}

fn text(map: &mut Map<String, Value>, name: &str, value: Option<&str>) {
    if let Some(value) = value.and_then(clean) {
        map.insert(name.into(), json!(value));
    }
}

/// Letters, digits, spaces and `()@.,_+-/`, at most [`MAX_CHARS`].
fn clean(value: &str) -> Option<String> {
    let kept: String = value
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| c.is_ascii_alphanumeric() || " ()@.,_+-/".contains(*c))
        .collect();
    let words: Vec<&str> = kept.split(' ').filter(|w| !w.is_empty()).collect();
    let short: String = words.join(" ").chars().take(MAX_CHARS).collect();
    (!short.is_empty()).then_some(short)
}
