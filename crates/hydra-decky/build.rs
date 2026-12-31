//! Bakes in the analytics settings, as hydra-gpui's build script does for the
//! app: both empty in a build that sends nothing.

include!("../../tools/build-support/dotenv.rs");

fn main() {
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    emit_build_env(
        std::path::Path::new(&manifest),
        &["HYDRA_POSTHOG_TOKEN", "HYDRA_ANALYTICS_CONFIG_URL"],
    );
}
