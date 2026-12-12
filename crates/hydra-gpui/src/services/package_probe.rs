//! `HYDRA_DEV_PACKAGE_PROBE=1`: logs where the bundled tools resolve from the
//! running executable (Legendary and its managed runtime, the Epic
//! prerequisite runner, umu-run, 7-Zip), so a package can be
//! checked from the inside (tools/package/). Read-only: nothing runs.

use std::path::Path;

use hydra_epic::legendary;

fn found(path: &Path) -> &'static str {
    if path.exists() { "found" } else { "missing" }
}

pub fn log() {
    if !std::env::var_os("HYDRA_DEV_PACKAGE_PROBE").is_some_and(|v| !v.is_empty() && v != "0") {
        return;
    }
    let exe = std::env::current_exe();
    eprintln!("[package] exe: {exe:?}");
    eprintln!(
        "[package] legendary: {:?} availability={:?}",
        legendary::bundle_dir(),
        legendary::availability()
    );
    eprintln!(
        "[package] managed legendary: {:?}",
        legendary::managed_command().map(|c| c.binary)
    );
    #[cfg(target_os = "linux")]
    {
        eprintln!(
            "[package] python-runner: {:?}",
            legendary::linux_python_runner()
        );
        let runner = super::epic_linux::prerequisite_helper();
        eprintln!(
            "[package] prerequisite runner: {} ({})",
            runner.display(),
            found(&runner)
        );
        let umu = hydra_launch::umu::bundled_binary();
        eprintln!("[package] umu-run: {} ({})", umu.display(), found(&umu));
    }
    let seven_zip = hydra_archive::seven_zip::binary();
    eprintln!(
        "[package] 7-Zip: {} ({})",
        seven_zip.display(),
        found(&seven_zip)
    );
}
