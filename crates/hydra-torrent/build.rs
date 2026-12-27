//! Links the prebuilt libtorrent bridge (bridge/prebuilt, rebuilt by
//! bridge/prebuilt.ps1) and copies its shared library next to the binaries.
use std::path::PathBuf;

fn main() {
    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let prebuilt = manifest.join("bridge/prebuilt");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let (lib_dir, shared) = match target_os.as_str() {
        "windows" => (
            prebuilt.join("x64-windows-static/lib"),
            prebuilt.join("x64-windows-static/bin/hydra_torrent_bridge.dll"),
        ),
        "linux" => (
            prebuilt.join("x64-linux/lib"),
            prebuilt.join("x64-linux/lib/libhydra_torrent_bridge.so"),
        ),
        "macos" => (
            prebuilt.join("arm64-osx/lib"),
            prebuilt.join("arm64-osx/lib/libhydra_torrent_bridge.dylib"),
        ),
        other => panic!("no prebuilt torrent bridge for {other}"),
    };
    println!("cargo:rustc-link-search=native={}", lib_dir.display());
    println!("cargo:rerun-if-changed={}", shared.display());
    if target_os == "linux" {
        println!("cargo:rustc-link-arg=-Wl,-rpath,$ORIGIN");
    } else if target_os == "macos" {
        println!("cargo:rustc-link-arg=-Wl,-rpath,@executable_path");
    }
    // target/<profile>: the parent of OUT_DIR's `build` folder, in both
    // layouts (target/<profile>/build/<pkg>-<hash>/out and
    // target/<profile>/build/<pkg>/<hash>/out).
    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let build_dir = out
        .ancestors()
        .find(|dir| dir.file_name().is_some_and(|name| name == "build"));
    if let Some(profile_dir) = build_dir.and_then(|dir| dir.parent()) {
        let name = shared.file_name().unwrap();
        for dir in [profile_dir.to_path_buf(), profile_dir.join("deps")] {
            let _ = std::fs::copy(&shared, dir.join(name));
        }
    }
}
