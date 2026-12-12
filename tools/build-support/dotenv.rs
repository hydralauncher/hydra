// Shared by build scripts that bake build-time config from the environment or
// the repository's `.env` (`include!`d, so it needs no build dependency).

fn emit_build_env(manifest: &std::path::Path, keys: &[&str]) {
    let helper = manifest.join("../../tools/build-support/dotenv.rs");
    println!("cargo:rerun-if-changed={}", helper.display());
    let dotenv = manifest.join("../../.env");
    println!("cargo:rerun-if-changed={}", dotenv.display());
    let file = std::fs::read_to_string(&dotenv).unwrap_or_default();
    for key in keys {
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
