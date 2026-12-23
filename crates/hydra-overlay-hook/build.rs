use std::env;

const DELAYED: [&str; 2] = ["d3d11.dll", "d3d12.dll"];

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target = |name: &str| env::var(name).unwrap_or_default();
    if target("CARGO_CFG_TARGET_ARCH") != "x86" || target("CARGO_CFG_TARGET_ENV") != "msvc" {
        return;
    }
    for library in DELAYED {
        println!("cargo:rustc-cdylib-link-arg=/DELAYLOAD:{library}");
    }
    println!("cargo:rustc-cdylib-link-arg=delayimp.lib");
}
