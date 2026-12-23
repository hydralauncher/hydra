use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Debug, thiserror::Error)]
pub enum StagingError {
    #[error("the overlay library is missing: {0}")]
    LibraryMissing(PathBuf),
    #[cfg(unix)]
    #[error("{0} cannot be written in a preload list")]
    UnlistablePath(PathBuf),
    #[error("the local data folder is unknown")]
    NoDataFolder,
    #[error("could not stage {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
}

#[cfg(windows)]
pub const HOOK_LIBRARY: &str = "hydra_overlay_hook.dll";
#[cfg(windows)]
pub const HOOK_LIBRARY_X86: &str = "hydra_overlay_hook32.dll";
#[cfg(windows)]
pub const VULKAN_LIBRARY: &str = "hydra_overlay_vulkan.dll";
#[cfg(windows)]
pub const VULKAN_LIBRARY_X86: &str = "hydra_overlay_vulkan32.dll";
#[cfg(unix)]
pub const VULKAN_LIBRARY: &str = "libhydra_overlay_vulkan.so";
#[cfg(unix)]
pub(crate) const GL_LIBRARY: &str = "libhydra_overlay_gl.so";
#[cfg(unix)]
pub(crate) const GL_LIBRARY_X86: &str = "libhydra_overlay_gl32.so";
#[cfg(unix)]
pub const VULKAN_LIBRARY_X86: &str = "libhydra_overlay_vulkan32.so";

static WRITES: AtomicU32 = AtomicU32::new(0);

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

pub fn source_path(file_name: &str) -> Result<PathBuf, StagingError> {
    let path = std::env::current_exe()
        .ok()
        .and_then(|executable| executable.parent().map(|folder| folder.join(file_name)))
        .unwrap_or_else(|| PathBuf::from(file_name));
    if path.is_file() {
        Ok(path)
    } else {
        Err(StagingError::LibraryMissing(path))
    }
}

pub fn stage(file_name: &str) -> Result<PathBuf, StagingError> {
    stage_file(&source_path(file_name)?)
}

pub fn stage_file(source: &Path) -> Result<PathBuf, StagingError> {
    let file_name = source
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .ok_or_else(|| StagingError::LibraryMissing(source.to_path_buf()))?;
    let file_name = file_name.as_str();
    let bytes = fs::read(source).map_err(io_error(source))?;
    let stem = Path::new(file_name)
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let folder = format!("{stem}-{:08x}", fingerprint(&bytes));
    let root = staging_root()?;
    let directory = root.join(&folder);
    let target = place(&directory, file_name, &bytes)?;
    prune(&root, &stem, &folder);
    Ok(target)
}

pub(crate) fn place(
    directory: &Path,
    file_name: &str,
    bytes: &[u8],
) -> Result<PathBuf, StagingError> {
    let target = directory.join(file_name);
    let staged = fs::metadata(&target).is_ok_and(|meta| meta.len() == bytes.len() as u64);
    if !staged {
        fs::create_dir_all(directory).map_err(io_error(directory))?;
        let partial = directory.join(format!(
            "{file_name}.{}-{}.partial",
            std::process::id(),
            WRITES.fetch_add(1, Ordering::Relaxed)
        ));
        fs::write(&partial, bytes).map_err(io_error(&partial))?;
        fs::rename(&partial, &target).map_err(io_error(&target))?;
    }
    Ok(target)
}

pub(crate) fn data_home() -> Result<PathBuf, StagingError> {
    #[cfg(windows)]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .ok_or(StagingError::NoDataFolder)
    }
    #[cfg(unix)]
    {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| {
                std::env::var_os("HOME")
                    .map(|home| PathBuf::from(home).join(".local").join("share"))
            })
            .ok_or(StagingError::NoDataFolder)
    }
}

pub(crate) fn staging_root() -> Result<PathBuf, StagingError> {
    Ok(data_home()?.join("hydra-neo").join("overlay"))
}

pub(crate) fn prune(root: &Path, stem: &str, current: &str) {
    let Ok(entries) = fs::read_dir(root) else {
        return;
    };
    let prefix = format!("{stem}-");
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with(&prefix) && name != current {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

pub(crate) fn fingerprint(bytes: &[u8]) -> u32 {
    let mut hash = FNV_OFFSET;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    (hash ^ (hash >> 32)) as u32
}

pub(crate) fn io_error(path: &Path) -> impl FnOnce(std::io::Error) -> StagingError {
    let path = path.to_path_buf();
    move |source| StagingError::Io { path, source }
}
