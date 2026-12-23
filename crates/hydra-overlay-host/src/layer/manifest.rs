use std::path::Path;

use hydra_overlay_protocol::{ENV_DISABLE, ENV_ENABLE};
use serde_json::{Value, json};

use crate::staging::{VULKAN_LIBRARY, VULKAN_LIBRARY_X86};

pub(crate) struct Flavor {
    pub(crate) file: &'static str,
    pub(crate) library: &'static str,
    suffix: &'static str,
    arch: &'static str,
}

pub(crate) const X64: Flavor = Flavor {
    file: "hydra_overlay.json",
    library: VULKAN_LIBRARY,
    suffix: "",
    arch: "64",
};
pub(crate) const X86: Flavor = Flavor {
    file: "hydra_overlay32.json",
    library: VULKAN_LIBRARY_X86,
    suffix: "_x86",
    arch: "32",
};
pub(crate) const FILES: [&str; 2] = [X64.file, X86.file];

pub(crate) fn render(flavor: &Flavor, library: &Path, ids: &[String]) -> String {
    let layer = |name: String, key: &str, value: &str, disable: &str| {
        json!({
            "name": format!("{name}{}", flavor.suffix),
            "type": "GLOBAL",
            "library_path": library.to_string_lossy(),
            "library_arch": flavor.arch,
            "api_version": "1.4.0",
            "implementation_version": "1",
            "description": "Hydra in-game overlay",
            "functions": { "vkNegotiateLoaderLayerInterfaceVersion": "vkNegotiateLoaderLayerInterfaceVersion" },
            "enable_environment": { (key): value },
            "disable_environment": { (disable): "1" }
        })
    };
    let mut layers: Vec<Value> = vec![layer(
        "VK_LAYER_HYDRA_overlay_direct".into(),
        ENV_ENABLE,
        "1",
        ENV_DISABLE,
    )];
    layers.extend(
        ids.iter()
            .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
            .map(|id| {
                layer(
                    format!("VK_LAYER_HYDRA_overlay_steam_{id}"),
                    "SteamAppId",
                    id,
                    ENV_ENABLE,
                )
            }),
    );
    let manifest = json!({"file_format_version": "1.2.1", "layers": layers});
    format!("{manifest:#}\n")
}
