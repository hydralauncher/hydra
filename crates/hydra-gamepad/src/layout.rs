//! Which table turns a controller's raw buttons and axes into Big Picture's
//! buttons, picked from the controller's id and the platform.
//!
//! The layout's name is only ever shown by the diagnostics overlay.

use std::sync::OnceLock;

use regex::Regex;

use crate::types::{Axis, Button};

/// Which half of an axis reads as a button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AxisButtonDirection {
    Negative,
    Positive,
}

/// The platform a layout table is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Windows,
    Mac,
    Unknown,
}

impl Platform {
    /// This build's platform.
    pub fn current() -> Self {
        if cfg!(target_os = "linux") {
            Platform::Linux
        } else if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(target_os = "windows") {
            Platform::Windows
        } else {
            Platform::Unknown
        }
    }
}

/// Where one of Big Picture's buttons or axes comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mapping {
    /// A raw button.
    Button { index: usize, button: Button },
    /// A raw axis.
    Axis {
        index: usize,
        axis: Axis,
        invert: bool,
    },
    /// Half of an axis read as a button (a hat).
    AxisButton {
        axis: usize,
        direction: AxisButtonDirection,
        button: Button,
        threshold: Option<f64>,
    },
    /// A whole axis read as an analog button.
    AxisTrigger {
        axis: usize,
        button: Button,
        min: Option<f64>,
        max: Option<f64>,
        threshold: Option<f64>,
    },
}

/// A table of mappings and the controller ids it is for.
#[derive(Debug)]
pub struct Layout {
    pub name: &'static str,
    pub mappings: Vec<Mapping>,
    id_patterns: Vec<Regex>,
    platforms: Option<&'static [Platform]>,
}

impl Layout {
    fn available_for(&self, platform: Platform) -> bool {
        self.platforms.is_none_or(|list| list.contains(&platform))
    }

    fn matches(&self, id: &str) -> bool {
        self.id_patterns.iter().any(|pattern| pattern.is_match(id))
    }
}

const fn button(index: usize, button: Button) -> Mapping {
    Mapping::Button { index, button }
}

const fn axis(index: usize, axis: Axis) -> Mapping {
    Mapping::Axis {
        index,
        axis,
        invert: false,
    }
}

const fn axis_button(axis: usize, direction: AxisButtonDirection, button: Button) -> Mapping {
    Mapping::AxisButton {
        axis,
        direction,
        button,
        threshold: None,
    }
}

const fn axis_trigger(axis: usize, button: Button) -> Mapping {
    Mapping::AxisTrigger {
        axis,
        button,
        min: None,
        max: None,
        threshold: None,
    }
}

use AxisButtonDirection::{Negative, Positive};

fn standard_mappings() -> Vec<Mapping> {
    vec![
        button(0, Button::A),
        button(1, Button::B),
        button(2, Button::X),
        button(3, Button::Y),
        button(4, Button::LeftBumper),
        button(5, Button::RightBumper),
        button(6, Button::LeftTrigger),
        button(7, Button::RightTrigger),
        button(8, Button::Back),
        button(9, Button::Start),
        button(10, Button::LeftStickPress),
        button(11, Button::RightStickPress),
        button(12, Button::DpadUp),
        button(13, Button::DpadDown),
        button(14, Button::DpadLeft),
        button(15, Button::DpadRight),
        button(16, Button::Home),
        axis(0, Axis::LeftStickX),
        axis(1, Axis::LeftStickY),
        axis(2, Axis::RightStickX),
        axis(3, Axis::RightStickY),
    ]
}

fn playstation_mappings() -> Vec<Mapping> {
    let mut mappings = standard_mappings();
    mappings.push(button(17, Button::Trackpad));
    mappings
}

fn linux_xinput_mappings() -> Vec<Mapping> {
    vec![
        button(0, Button::A),
        button(1, Button::B),
        button(2, Button::X),
        button(3, Button::Y),
        button(4, Button::LeftBumper),
        button(5, Button::RightBumper),
        axis_trigger(2, Button::LeftTrigger),
        axis_trigger(5, Button::RightTrigger),
        button(6, Button::Back),
        button(7, Button::Start),
        button(8, Button::Home),
        button(9, Button::LeftStickPress),
        button(10, Button::RightStickPress),
        axis_button(7, Negative, Button::DpadUp),
        axis_button(7, Positive, Button::DpadDown),
        axis_button(6, Negative, Button::DpadLeft),
        axis_button(6, Positive, Button::DpadRight),
        axis(0, Axis::LeftStickX),
        axis(1, Axis::LeftStickY),
        axis(3, Axis::RightStickX),
        axis(4, Axis::RightStickY),
    ]
}

fn linux_ibuffalo_mappings() -> Vec<Mapping> {
    vec![
        button(1, Button::A),
        button(0, Button::B),
        button(3, Button::X),
        button(2, Button::Y),
        button(4, Button::LeftTrigger),
        button(5, Button::RightTrigger),
        button(6, Button::Back),
        button(7, Button::Start),
        axis_button(1, Negative, Button::DpadUp),
        axis_button(1, Positive, Button::DpadDown),
        axis_button(0, Negative, Button::DpadLeft),
        axis_button(0, Positive, Button::DpadRight),
    ]
}

fn linux_xgear_mappings() -> Vec<Mapping> {
    vec![
        button(2, Button::A),
        button(1, Button::B),
        button(3, Button::X),
        button(0, Button::Y),
        button(6, Button::LeftBumper),
        button(7, Button::RightBumper),
        button(4, Button::LeftTrigger),
        button(5, Button::RightTrigger),
        axis_button(5, Negative, Button::DpadUp),
        axis_button(5, Positive, Button::DpadDown),
        axis_button(4, Negative, Button::DpadLeft),
        axis_button(4, Positive, Button::DpadRight),
        axis(0, Axis::LeftStickX),
        axis(1, Axis::LeftStickY),
        axis(3, Axis::RightStickX),
        axis(2, Axis::RightStickY),
    ]
}

/// The standard table, then the hat and a second set of stick axes. The
/// later entries win where they name the same button or axis: every mapping
/// is applied in order on each poll.
fn linux_dragonrise_mappings() -> Vec<Mapping> {
    let mut mappings = standard_mappings();
    mappings.extend([
        axis_button(6, Negative, Button::DpadUp),
        axis_button(6, Positive, Button::DpadDown),
        axis_button(5, Negative, Button::DpadLeft),
        axis_button(5, Positive, Button::DpadRight),
        axis(0, Axis::LeftStickX),
        axis(1, Axis::LeftStickY),
        axis(3, Axis::RightStickX),
        axis(4, Axis::RightStickY),
    ]);
    mappings
}

fn patterns(sources: &[&str]) -> Vec<Regex> {
    sources
        .iter()
        .map(|source| Regex::new(&format!("(?i){source}")).expect("a layout id pattern"))
        .collect()
}

const LINUX_ONLY: Option<&'static [Platform]> = Some(&[Platform::Linux]);

/// Every layout, in match order (the first match wins).
pub fn gamepad_layouts() -> &'static [Layout] {
    static LAYOUTS: OnceLock<Vec<Layout>> = OnceLock::new();
    LAYOUTS.get_or_init(|| {
        vec![
            Layout {
                name: "Linux XInput Controller",
                platforms: LINUX_ONLY,
                id_patterns: patterns(&[
                    r"xinput",
                    r"x[-\s]?box",
                    r"xbox",
                    r"xbox 360",
                    r"Vendor:\s*045e\s+Product:\s*(028e|028f|0719)",
                    r"Vendor:\s*046d\s+Product:\s*(c21d|c21e|c21f)",
                    r"Vendor:\s*3537\s+Product:\s*100b",
                ]),
                mappings: linux_xinput_mappings(),
            },
            Layout {
                name: "Linux DragonRise Generic USB",
                platforms: LINUX_ONLY,
                id_patterns: patterns(&[r"Vendor:\s*0079\s+Product:\s*0006"]),
                mappings: linux_dragonrise_mappings(),
            },
            Layout {
                name: "Linux iBuffalo Classic",
                platforms: LINUX_ONLY,
                id_patterns: patterns(&[r"Vendor:\s*0583\s+Product:\s*2060"]),
                mappings: linux_ibuffalo_mappings(),
            },
            Layout {
                name: "Linux XGEAR PS2 Controller",
                platforms: LINUX_ONLY,
                id_patterns: patterns(&[r"Vendor:\s*0e8f\s+Product:\s*0003"]),
                mappings: linux_xgear_mappings(),
            },
            Layout {
                name: "Linux 8BitDo Ultimate Wireless Controller",
                platforms: LINUX_ONLY,
                id_patterns: patterns(&[r"Vendor:\s*2dc8\s+Product:\s*3106"]),
                mappings: standard_mappings(),
            },
            Layout {
                name: "Standard Gamepad",
                platforms: None,
                id_patterns: Vec::new(),
                mappings: standard_mappings(),
            },
            Layout {
                name: "Linux Standard Gamepad",
                platforms: LINUX_ONLY,
                id_patterns: Vec::new(),
                mappings: linux_xinput_mappings(),
            },
            Layout {
                name: "Xbox Controller",
                platforms: None,
                id_patterns: patterns(&[r"xbox", r"xinput", r"microsoft", r"xbox 360"]),
                mappings: standard_mappings(),
            },
            Layout {
                name: "PlayStation Controller",
                platforms: None,
                id_patterns: patterns(&[
                    r"playstation",
                    r"dualshock",
                    r"dualsense",
                    r"sony",
                    r"054c",
                    r"09cc",
                    r"0ce6",
                ]),
                mappings: playstation_mappings(),
            },
            Layout {
                name: "Nintendo Switch Pro Controller",
                platforms: None,
                id_patterns: patterns(&[r"switch", r"pro controller", r"057e", r"2009"]),
                mappings: standard_mappings(),
            },
        ]
    })
}

fn layout_named(name: &str) -> &'static Layout {
    gamepad_layouts()
        .iter()
        .find(|layout| layout.name == name)
        .expect("a built-in layout")
}

/// The first layout of this platform with an id
/// pattern that matches; otherwise "Linux Standard Gamepad" on Linux and
/// "Standard Gamepad" elsewhere.
pub fn gamepad_layout(id: &str, platform: Platform) -> &'static Layout {
    for layout in gamepad_layouts() {
        if layout.available_for(platform) && layout.matches(id) {
            return layout;
        }
    }
    if platform == Platform::Linux {
        return layout_named("Linux Standard Gamepad");
    }
    layout_named("Standard Gamepad")
}
