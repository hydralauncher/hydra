use std::path::{Path, PathBuf};

use crate::staging::{
    GL_LIBRARY, GL_LIBRARY_X86, StagingError, fingerprint, io_error, place, prune, source_path,
    staging_root,
};

const FOLDER: &str = "hydra_overlay_gl";
const X64_PLATFORMS: [&str; 3] = ["x86_64", "haswell", "xeon_phi"];
const X86_PLATFORMS: [&str; 4] = ["i386", "i486", "i586", "i686"];
const LIST_SEPARATORS: [char; 3] = [':', ' ', '$'];

fn read(file_name: &str) -> Result<Vec<u8>, StagingError> {
    let source = source_path(file_name)?;
    std::fs::read(&source).map_err(io_error(&source))
}

fn install(folder: &Path, platforms: &[&str], bytes: &[u8]) -> Result<(), StagingError> {
    platforms
        .iter()
        .try_for_each(|platform| place(&folder.join(platform), GL_LIBRARY, bytes).map(|_| ()))
}

pub fn gl_preload() -> Result<PathBuf, StagingError> {
    let root = staging_root()?;
    if root.to_string_lossy().contains(LIST_SEPARATORS) {
        return Err(StagingError::UnlistablePath(root));
    }
    let x64 = read(GL_LIBRARY)?;
    let x86 = read(GL_LIBRARY_X86).unwrap_or_default();
    let name = format!(
        "{FOLDER}-{:08x}{:08x}",
        fingerprint(&x64),
        fingerprint(&x86)
    );
    let folder = root.join(&name);
    install(&folder, &X64_PLATFORMS, &x64)?;
    if !x86.is_empty() {
        install(&folder, &X86_PLATFORMS, &x86)?;
    }
    prune(&root, FOLDER, &name);
    Ok(folder.join("$PLATFORM").join(GL_LIBRARY))
}

pub fn gl_preload_for_steam() -> Result<PathBuf, StagingError> {
    let root = staging_root()?;
    if root.to_string_lossy().contains(LIST_SEPARATORS) || root.to_string_lossy().contains('\'') {
        return Err(StagingError::UnlistablePath(root));
    }
    let folder = root.join(FOLDER);
    let refresh = |platforms: &[&str], bytes: &[u8]| {
        for platform in platforms {
            let target = folder.join(platform).join(GL_LIBRARY);
            if std::fs::read(&target).is_ok_and(|staged| staged != bytes) {
                std::fs::remove_file(&target).map_err(io_error(&target))?;
            }
        }
        install(&folder, platforms, bytes)
    };
    refresh(&X64_PLATFORMS, &read(GL_LIBRARY)?)?;
    if let Ok(x86) = read(GL_LIBRARY_X86) {
        refresh(&X86_PLATFORMS, &x86)?;
    }
    Ok(folder.join("$PLATFORM").join(GL_LIBRARY))
}
