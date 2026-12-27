//! Embeds every icon under assets/icons (and every image under
//! assets/images) so new screens never need a hand-kept list, bakes in the
//! build-time analytics settings (`HYDRA_POSTHOG_TOKEN`,
//! `HYDRA_ANALYTICS_CONFIG_URL`), and compiles the Windows icon/version
//! resource.

use std::fmt::Write as _;
use std::path::Path;

include!("../../tools/build-support/dotenv.rs");

fn collect(dir: &Path, root: &Path, ext: &[&str], out: &mut Vec<(String, String)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut entries: Vec<_> = entries.flatten().collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, root, ext, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| ext.contains(&e))
        {
            let rel = path
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            let abs = path
                .canonicalize()
                .unwrap()
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            out.push((rel, abs.trim_start_matches("//?/").to_string()));
        }
    }
}

fn main() {
    // hydra-torrent copies libhydra_torrent_bridge.so (.dylib) next to the
    // binary; its own rpath link arg doesn't reach this crate's binary.
    match std::env::var("CARGO_CFG_TARGET_OS").as_deref() {
        Ok("linux") => println!("cargo:rustc-link-arg-bin=hydra=-Wl,-rpath,$ORIGIN"),
        // package-macos.sh points it at the bundle's Frameworks folder
        Ok("macos") => println!(
            "cargo:rustc-link-arg-bin=hydra=-Wl,-rpath,@executable_path,-headerpad_max_install_names"
        ),
        _ => {}
    }
    let manifest = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    let assets = Path::new(&manifest).join("assets");
    println!("cargo:rerun-if-changed=assets");
    let mut files = Vec::new();
    // two PNGs (the RetroAchievements logo, the notification ellipses)
    collect(&assets.join("icons"), &assets, &["svg", "png"], &mut files);
    collect(&assets.join("gifs"), &assets, &["gif"], &mut files);
    collect(
        &assets.join("images"),
        &assets,
        &["svg", "png", "gif", "webp"],
        &mut files,
    );
    let mut code = String::from("pub static EMBEDDED: &[(&str, &[u8])] = &[\n");
    for (rel, abs) in files {
        writeln!(code, "    ({rel:?}, include_bytes!({abs:?})),").unwrap();
    }
    code.push_str("];\n");
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("embedded.rs");
    std::fs::write(out, code).unwrap();
    // Analytics settings live in the app binary rather than `hydra-core`, so
    // builds with and without analytics (PRs vs `main` on CI) share cached
    // `hydra-core` and its downstream workspace crates.
    emit_build_env(
        Path::new(&manifest),
        &["HYDRA_POSTHOG_TOKEN", "HYDRA_ANALYTICS_CONFIG_URL"],
    );
    windows_resource(Path::new(&manifest));
}

/// Hydra's exe icon (resource 1, which GPUI loads for its windows and
/// the taskbar) and version info, on Windows targets.
fn windows_resource(manifest: &Path) {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let icon = manifest.join("resources").join("hydra.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    // the app's version (root `VERSION` file, as hydra-core shows it)
    let version_file = manifest.join("../../VERSION");
    println!("cargo:rerun-if-changed={}", version_file.display());
    let version = std::fs::read_to_string(&version_file)
        .ok()
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| std::env::var("CARGO_PKG_VERSION").unwrap());
    let mut parts: Vec<u16> = version
        .split(['.', '-'])
        .filter_map(|p| p.parse().ok())
        .collect();
    parts.resize(4, 0);
    let numeric = format!("{},{},{},{}", parts[0], parts[1], parts[2], parts[3]);
    // CompanyName and LegalCopyright name the publisher the exe is signed as
    // (tools/package/sign-windows.ps1), so the version info and the
    // signature agree (LBX-1723). The file is UTF-8, for the copyright sign.
    let rc = format!(
        r#"#pragma code_page(65001)
1 ICON "{icon}"
STRINGTABLE
BEGIN
  2 "Hydra"
END
1 VERSIONINFO
FILEVERSION {numeric}
PRODUCTVERSION {numeric}
FILEOS 0x40004
FILETYPE 0x1
BEGIN
  BLOCK "StringFileInfo"
  BEGIN
    BLOCK "040904B0"
    BEGIN
      VALUE "CompanyName", "HYDRA SOFTWARE LTDA"
      VALUE "FileDescription", "Hydra"
      VALUE "FileVersion", "{version}"
      VALUE "InternalName", "Hydra"
      VALUE "LegalCopyright", "Copyright © HYDRA SOFTWARE LTDA"
      VALUE "OriginalFilename", "Hydra Neo.exe"
      VALUE "ProductName", "Hydra"
      VALUE "ProductVersion", "{version}"
    END
  END
  BLOCK "VarFileInfo"
  BEGIN
    VALUE "Translation", 0x409, 1200
  END
END
"#,
        icon = icon.display().to_string().replace('\\', "/"),
    );
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap()).join("hydra.rc");
    std::fs::write(&out, rc).unwrap();
    embed_resource::compile(&out, embed_resource::NONE)
        .manifest_optional()
        .unwrap();
}
