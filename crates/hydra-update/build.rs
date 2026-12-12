// The release feed is build-time configuration, like hydra-core's API URLs:
// from the environment, else from the repository's `.env` (never committed).
// Empty means no feed: the updater stays off.

use std::path::Path;

const KEYS: &[&str] = &[
    // the folder holding latest.yml / latest-linux.yml and the release files
    "HYDRA_UPDATE_FEED_URL",
    // base64 Ed25519 public key; when set, every feed file must be signed
    "HYDRA_UPDATE_PUBLIC_KEY",
    // the page the "manual only" card opens (else derived from a GitHub feed)
    "HYDRA_UPDATE_RELEASES_URL",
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
}
