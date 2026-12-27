//! Finding the Wine runtime: `HYDRA_MAC_WINE` for development, then the
//! copy Hydra downloaded (`managed`), then the one inside the app.

use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::managed::{self, Store};

/// A runtime folder to use, and `HYDRA_MAC_RENDERERS` for the renderers
/// (default: `renderers` beside the runtime).
pub const RUNTIME_VARIABLE: &str = "HYDRA_MAC_WINE";
pub const RENDERERS_VARIABLE: &str = "HYDRA_MAC_RENDERERS";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Override,
    Managed,
    Bundled,
}

/// In the engine's folder: `{"allowEnvironment": true}` lets the environment
/// choose the engine in a release build too.
const DEVELOPER_FILE: &str = "developer.json";

/// One of the variables that replace the engine. A release build only listens
/// to them when its user has said so in a file: whoever can set a variable
/// must not choose what Hydra runs.
pub(super) fn replacement(name: &str) -> Option<std::ffi::OsString> {
    let value = std::env::var_os(name).filter(|value| !value.is_empty())?;
    let folder = hydra_db::paths::native_user_data().map(|data| data_folder(&data));
    if cfg!(debug_assertions) || folder.is_some_and(|folder| allows_environment(&folder)) {
        return Some(value);
    }
    static TOLD: std::sync::Once = std::sync::Once::new();
    TOLD.call_once(|| {
        log::warn!("[mac_wine] {name} is ignored: mac-wine/{DEVELOPER_FILE} doesn't allow it");
    });
    None
}

fn allows_environment(folder: &Path) -> bool {
    std::fs::read(folder.join(DEVELOPER_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<serde_json::Value>(&bytes).ok())
        .is_some_and(|settings| settings["allowEnvironment"] == true)
}

/// The variables that replace the engine in this process, for the log.
pub fn replacements() -> Vec<&'static str> {
    [RUNTIME_VARIABLE, RENDERERS_VARIABLE, managed::PIN_VARIABLE]
        .into_iter()
        .filter(|name| replacement(name).is_some())
        .collect()
}

/// A Wine build, by its real path: the development build is a link that is
/// swapped while games run, and one launch must not mix two builds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Runtime {
    pub root: PathBuf,
    pub renderers: PathBuf,
    pub source: Source,
    /// Changes with every build (from its BUILDINFO).
    pub id: String,
    build_info: String,
}

/// `<userData>/mac-wine`: managed runtimes and Wine with renderers.
pub fn data_folder(user_data: &Path) -> PathBuf {
    user_data.join("mac-wine")
}

pub(crate) fn digest(parts: &[&[u8]]) -> String {
    let mut hasher = Sha256::new();
    for part in parts {
        hasher.update((part.len() as u64).to_le_bytes());
        hasher.update(part);
    }
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

pub(super) fn is_runtime(root: &Path) -> bool {
    ["bin/wine", "bin/wineserver", "lib/wine", "BUILDINFO"]
        .iter()
        .all(|entry| root.join(entry).exists())
}

impl Runtime {
    fn open(root: &Path, renderers: PathBuf, source: Source) -> Option<Runtime> {
        let root = root.canonicalize().ok().filter(|root| is_runtime(root))?;
        let build_info = std::fs::read_to_string(root.join("BUILDINFO")).ok()?;
        Some(Runtime {
            id: digest(&[build_info.as_bytes()]),
            root,
            renderers,
            source,
            build_info,
        })
    }

    pub(super) fn managed(folder: &Path) -> Option<Runtime> {
        Runtime::open(folder, folder.join("renderers"), Source::Managed)
    }

    pub fn current() -> Option<Runtime> {
        let bundled = std::env::current_exe()
            .ok()
            .and_then(|exe| Some(exe.canonicalize().ok()?.parent()?.join("../Resources")));
        find(
            replacement,
            || {
                let user_data = hydra_db::paths::native_user_data()?;
                Store::new(&user_data).runtime(&managed::pin()?)
            },
            bundled.as_deref(),
        )
    }

    pub(super) fn build_field(&self, name: &str) -> Option<&str> {
        self.build_info
            .lines()
            .find_map(|line| line.strip_prefix(name)?.strip_prefix('='))
    }

    /// 32-bit programs need memory below 4 GB, which macOS only gives to a
    /// Wine signed with Apple's entitlement and its provisioning profile.
    pub fn runs_32_bit(&self) -> bool {
        self.build_field("signing") == Some("profile")
            && self
                .build_field("pe_archs")
                .is_some_and(|archs| archs.split(',').any(|arch| arch == "i386"))
    }

    pub fn has_vulkan(&self) -> bool {
        self.root
            .join("lib/wine/aarch64-unix/winevulkan.so")
            .exists()
    }
}

fn find(
    variable: impl Fn(&str) -> Option<std::ffi::OsString>,
    managed: impl FnOnce() -> Option<Runtime>,
    bundled: Option<&Path>,
) -> Option<Runtime> {
    if let Some(root) = variable(RUNTIME_VARIABLE).map(PathBuf::from) {
        let renderers = variable(RENDERERS_VARIABLE)
            .map(PathBuf::from)
            .unwrap_or_else(|| root.with_file_name("renderers"));
        let runtime = Runtime::open(&root, renderers, Source::Override);
        if runtime.is_none() {
            log::error!(
                "[mac_wine] {RUNTIME_VARIABLE} is not a Wine runtime: {}",
                root.display()
            );
        }
        // a wrong override must not silently run something else
        return runtime;
    }
    managed().or_else(|| {
        let resources = bundled?;
        Runtime::open(
            &resources.join("wine"),
            resources.join("wine-renderers"),
            Source::Bundled,
        )
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) struct Folder(pub PathBuf);

    impl Folder {
        pub(crate) fn new() -> Folder {
            let path =
                std::env::temp_dir().join(format!("hydra-mac-wine-{}", uuid::Uuid::new_v4()));
            std::fs::create_dir_all(&path).unwrap();
            Folder(path.canonicalize().unwrap())
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    pub(crate) fn fake(root: &Path, build_info: &str) {
        for folder in ["bin", "lib/wine/aarch64-unix", "lib/wine/aarch64-windows"] {
            std::fs::create_dir_all(root.join(folder)).unwrap();
        }
        for file in ["bin/wine", "bin/wineserver"] {
            std::fs::write(root.join(file), "").unwrap();
        }
        std::fs::write(root.join("BUILDINFO"), build_info).unwrap();
    }

    pub(crate) fn open(root: &Path) -> Runtime {
        Runtime::open(root, root.with_file_name("renderers"), Source::Override).unwrap()
    }

    #[test]
    fn prefers_the_override_then_managed_then_bundled() {
        let folder = Folder::new();
        let (dev, managed, resources) = (
            folder.0.join("dev"),
            folder.0.join("managed"),
            folder.0.join("Resources"),
        );
        let found = |env: Option<&Path>| {
            find(
                |name| {
                    (name == RUNTIME_VARIABLE)
                        .then(|| env.map(Into::into))
                        .flatten()
                },
                || Runtime::managed(&managed),
                Some(&resources),
            )
            .map(|runtime| runtime.source)
        };
        assert_eq!(found(None), None);
        fake(&resources.join("wine"), "name=bundled");
        assert_eq!(found(None), Some(Source::Bundled));
        fake(&managed, "name=managed");
        assert_eq!(found(None), Some(Source::Managed));
        assert_eq!(found(Some(&dev)), None);
        fake(&dev, "name=dev");
        assert_eq!(found(Some(&dev)), Some(Source::Override));
    }

    #[test]
    fn only_a_file_of_the_user_lets_the_environment_choose() {
        let folder = Folder::new();
        assert!(!allows_environment(&folder.0));
        for (text, allowed) in [
            ("", false),
            ("{}", false),
            (r#"{"allowEnvironment": "true"}"#, false),
            (r#"{"allowEnvironment": true}"#, true),
        ] {
            std::fs::write(folder.0.join(DEVELOPER_FILE), text).unwrap();
            assert_eq!(allows_environment(&folder.0), allowed, "{text}");
        }
    }

    #[test]
    fn follows_the_link_once() {
        let folder = Folder::new();
        fake(&folder.0.join("a"), "built=1");
        fake(&folder.0.join("b"), "built=2");
        let link = folder.0.join("wine");
        std::os::unix::fs::symlink("a", &link).unwrap();
        let first = open(&link);
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink("b", &link).unwrap();
        let second = open(&link);
        assert_eq!(first.root, folder.0.join("a"));
        assert_eq!(second.root, folder.0.join("b"));
        assert_ne!(first.id, second.id);
    }

    #[test]
    fn runs_32_bit_only_with_the_entitlement() {
        let folder = Folder::new();
        let runs = |info: &str| {
            fake(&folder.0.join("w"), info);
            open(&folder.0.join("w")).runs_32_bit()
        };
        assert!(!runs("pe_archs=arm64ec,aarch64,i386\nsigning=adhoc\n"));
        assert!(runs("pe_archs=arm64ec,aarch64,i386\nsigning=profile\n"));
        assert!(!runs("pe_archs=arm64ec,aarch64\nsigning=profile\n"));
        assert!(!runs(""));
    }
}
