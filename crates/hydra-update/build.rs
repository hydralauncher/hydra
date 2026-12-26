// The release feed is build-time configuration, like hydra-core's API URLs:
// from the environment, else from the repository's `.env` (never committed).
// Empty means no feed: the updater stays off.

use std::path::Path;

include!("../../tools/build-support/dotenv.rs");

const KEYS: &[&str] = &[
    // the folder holding latest.yml / latest-linux.yml and the release files
    "HYDRA_UPDATE_FEED_URL",
    // base64 Ed25519 public key; when set, every feed file must be signed
    "HYDRA_UPDATE_PUBLIC_KEY",
    // the page the "manual only" card opens (else derived from a GitHub feed)
    "HYDRA_UPDATE_RELEASES_URL",
    "HYDRA_UPDATE_RELEASES_FEED",
];

fn main() {
    emit_build_env(Path::new(env!("CARGO_MANIFEST_DIR")), KEYS);
}
