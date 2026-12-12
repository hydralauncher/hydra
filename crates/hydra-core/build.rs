// Build-time configuration: values come from the environment or from the
// repository's `.env` (never committed), and the app version from the
// workspace's `[workspace.metadata.hydra]`.

use std::path::Path;

const KEYS: &[&str] = &[
    "MAIN_VITE_API_URL",
    "MAIN_VITE_AUTH_URL",
    "MAIN_VITE_CHECKOUT_URL",
    // analytics; without both, nothing is sent
    "HYDRA_POSTHOG_TOKEN",
    "HYDRA_ANALYTICS_CONFIG_URL",
];

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dotenv = root.join(".env");
    println!("cargo:rerun-if-changed={}", dotenv.display());
    let file = std::fs::read_to_string(&dotenv).unwrap_or_default();
    for key in KEYS {
        println!("cargo:rerun-if-env-changed={key}");
        let value = std::env::var(key).ok().or_else(|| {
            file.lines().find_map(|line| {
                let (k, v) = line.split_once('=')?;
                (k.trim() == *key)
                    .then(|| v.trim().trim_matches('"').trim_matches('\'').to_string())
            })
        });
        println!(
            "cargo:rustc-env=HYDRA_BUILD_{key}={}",
            value.unwrap_or_default()
        );
    }

    let manifest = root.join("Cargo.toml");
    println!("cargo:rerun-if-changed={}", manifest.display());
    let version = std::fs::read_to_string(&manifest)
        .ok()
        .and_then(|text| app_version(&text))
        .unwrap_or_else(|| "0.0.0".into());
    println!("cargo:rustc-env=HYDRA_APP_VERSION={version}");
}

/// `version` under `[workspace.metadata.hydra]` in the workspace manifest.
fn app_version(manifest: &str) -> Option<String> {
    let mut in_table = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            in_table = line == "[workspace.metadata.hydra]";
        } else if in_table
            && let Some((key, value)) = line.split_once('=')
            && key.trim() == "version"
        {
            return Some(value.trim().trim_matches('"').to_string());
        }
    }
    None
}
