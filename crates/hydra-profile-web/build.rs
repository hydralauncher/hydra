use std::path::Path;

include!("../../tools/build-support/dotenv.rs");

fn main() {
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    emit_build_env(manifest, &["MAIN_VITE_API_URL"]);
}
