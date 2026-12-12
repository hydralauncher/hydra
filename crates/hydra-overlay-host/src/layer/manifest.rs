use std::path::Path;

use hydra_overlay_protocol::{ENV_DISABLE, ENV_ENABLE};
use serde_json::{Value, json};

pub(crate) const FILE: &str = "hydra_overlay.json";

pub(crate) fn render(library: &Path, ids: &[String]) -> String {
    let layer = |name: String, key: &str, value: &str, disable: &str| {
        json!({
            "name": name,
            "type": "GLOBAL",
            "library_path": library.to_string_lossy(),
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
    let manifest = json!({"file_format_version": "1.1.2", "layers": layers});
    format!("{manifest:#}\n")
}
