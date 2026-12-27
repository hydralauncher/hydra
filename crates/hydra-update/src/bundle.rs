//! macOS: the app bundle an update replaces, and what is checked before one
//! takes its place.
//!
//! The feed's signature and the download's sha512 are checked on every
//! platform. A bundle also has to pass the system's own check of its code
//! signature, nested libraries included, and satisfy the *designated
//! requirement* of the app it replaces: signed by the same developer, under
//! the same identifier. That is what keeps the user's privacy permissions
//! and lets the app start without a Gatekeeper prompt. A copy signed ad hoc
//! (a local build) has no developer to compare, so there only the signature
//! itself and the identifier are checked.

use std::path::{Path, PathBuf};

use core_foundation::base::{CFType, OSStatus, TCFType};
use core_foundation::dictionary::{CFDictionary, CFDictionaryRef};
use core_foundation::number::CFNumber;
use core_foundation::string::{CFString, CFStringRef};
use core_foundation::url::{CFURL, CFURLRef};

use crate::{Target, manifest};

type SecStaticCodeRef = core_foundation::base::CFTypeRef;
type SecRequirementRef = core_foundation::base::CFTypeRef;

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecCodeInfoIdentifier: CFStringRef;
    static kSecCodeInfoFlags: CFStringRef;
    static kSecCodeInfoPList: CFStringRef;

    fn SecStaticCodeCreateWithPath(
        path: CFURLRef,
        flags: u32,
        code: *mut SecStaticCodeRef,
    ) -> OSStatus;
    fn SecStaticCodeCheckValidity(
        code: SecStaticCodeRef,
        flags: u32,
        requirement: SecRequirementRef,
    ) -> OSStatus;
    fn SecRequirementCreateWithString(
        text: CFStringRef,
        flags: u32,
        requirement: *mut SecRequirementRef,
    ) -> OSStatus;
    fn SecCodeCopyDesignatedRequirement(
        code: SecStaticCodeRef,
        flags: u32,
        requirement: *mut SecRequirementRef,
    ) -> OSStatus;
    fn SecCodeCopySigningInformation(
        code: SecStaticCodeRef,
        flags: u32,
        information: *mut CFDictionaryRef,
    ) -> OSStatus;
    fn SecCopyErrorMessageString(
        status: OSStatus,
        reserved: *const std::ffi::c_void,
    ) -> CFStringRef;
}

// Security/SecStaticCode.h and SecCode.h
const CHECK_ALL_ARCHITECTURES: u32 = 1 << 0;
const CHECK_NESTED_CODE: u32 = 1 << 3;
const STRICT_VALIDATE: u32 = 1 << 4;
const SIGNING_INFORMATION: u32 = 1 << 1;
/// kSecCodeSignatureAdhoc
const SIGNATURE_ADHOC: i64 = 1 << 1;

fn check(status: OSStatus) -> Result<(), String> {
    if status == 0 {
        return Ok(());
    }
    // SAFETY: the returned string, when there is one, is ours to release.
    let message = unsafe {
        let text = SecCopyErrorMessageString(status, std::ptr::null());
        (!text.is_null()).then(|| CFString::wrap_under_create_rule(text).to_string())
    };
    Err(match message {
        Some(message) => format!("{message} ({status})"),
        None => format!("error {status}"),
    })
}

/// Code on disk, as the Security framework sees it.
struct Code(CFType);

impl Code {
    fn open(path: &Path) -> Result<Code, String> {
        let url = CFURL::from_path(path, true).ok_or_else(|| format!("{}", path.display()))?;
        let mut code = std::ptr::null();
        // SAFETY: on success `code` is an object we own.
        unsafe {
            check(SecStaticCodeCreateWithPath(
                url.as_concrete_TypeRef(),
                0,
                &mut code,
            ))?;
            Ok(Code(CFType::wrap_under_create_rule(code)))
        }
    }

    fn information(&self) -> Result<CFDictionary<CFString, CFType>, String> {
        let mut information = std::ptr::null();
        // SAFETY: on success `information` is a dictionary we own.
        unsafe {
            check(SecCodeCopySigningInformation(
                self.0.as_CFTypeRef(),
                SIGNING_INFORMATION,
                &mut information,
            ))?;
            Ok(CFDictionary::wrap_under_create_rule(information))
        }
    }

    fn designated_requirement(&self) -> Result<CFType, String> {
        let mut requirement = std::ptr::null();
        // SAFETY: on success `requirement` is an object we own.
        unsafe {
            check(SecCodeCopyDesignatedRequirement(
                self.0.as_CFTypeRef(),
                0,
                &mut requirement,
            ))?;
            Ok(CFType::wrap_under_create_rule(requirement))
        }
    }

    /// The whole bundle: every architecture, nested library and resource.
    fn check_validity(&self, requirement: Option<&CFType>) -> Result<(), String> {
        // SAFETY: a null requirement means none.
        check(unsafe {
            SecStaticCodeCheckValidity(
                self.0.as_CFTypeRef(),
                CHECK_ALL_ARCHITECTURES | CHECK_NESTED_CODE | STRICT_VALIDATE,
                requirement.map_or(std::ptr::null(), |r| r.as_CFTypeRef()),
            )
        })
    }
}

/// What a bundle says about itself, from its signature.
#[derive(Debug, Default, PartialEq, Eq)]
struct Identity {
    /// None when it isn't signed.
    identifier: Option<String>,
    /// Signed with a certificate (not ad hoc).
    certified: bool,
    version: Option<String>,
    minimum_system: Option<String>,
}

fn identity(code: &Code) -> Result<Identity, String> {
    let information = code.information()?;
    let key = |key: CFStringRef| {
        // SAFETY: the framework's constant strings live forever.
        information.find(unsafe { CFString::wrap_under_get_rule(key) })
    };
    // SAFETY: reading the framework's constants.
    let (identifier, flags, plist) = unsafe {
        (
            key(kSecCodeInfoIdentifier),
            key(kSecCodeInfoFlags),
            key(kSecCodeInfoPList),
        )
    };
    let identifier = identifier
        .and_then(|v| v.downcast::<CFString>())
        .map(|v| v.to_string());
    let adhoc = flags
        .and_then(|v| v.downcast::<CFNumber>())
        .and_then(|v| v.to_i64())
        .is_some_and(|flags| flags & SIGNATURE_ADHOC != 0);
    let plist = plist.and_then(|v| v.downcast::<CFDictionary>());
    let value = |name: &str| {
        let name = CFString::new(name);
        let value = plist.as_ref()?.find(name.as_CFTypeRef())?;
        // SAFETY: a property list holds CoreFoundation objects.
        unsafe { CFType::wrap_under_get_rule(*value) }
            .downcast::<CFString>()
            .map(|v| v.to_string())
    };
    Ok(Identity {
        certified: identifier.is_some() && !adhoc,
        version: value("CFBundleShortVersionString"),
        minimum_system: value("LSMinimumSystemVersion"),
        identifier,
    })
}

/// The running macOS version (`26.1`).
pub fn system_version() -> Option<String> {
    let mut buffer = [0u8; 64];
    let mut length = buffer.len();
    // SAFETY: the length is the buffer's; the name is a C string.
    let status = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    if status != 0 {
        return None;
    }
    let text = std::ffi::CStr::from_bytes_until_nul(&buffer).ok()?;
    text.to_str().ok().map(str::to_string)
}

/// `system` is at least `minimum` (dotted numbers; a missing part is 0).
pub fn runs_on(minimum: &str, system: &str) -> bool {
    let parts = |text: &str| -> [u64; 3] {
        let mut parts = text.trim().split('.').map(|p| p.parse().unwrap_or(0));
        std::array::from_fn(|_| parts.next().unwrap_or(0))
    };
    parts(system) >= parts(minimum)
}

/// Whether the bundle `new` may replace `installed`: see the module's
/// documentation. `version` is the release it was downloaded as.
pub fn verify(new: &Path, installed: &Path, version: &str) -> Result<(), String> {
    let refuse = |reason: String| format!("the update was refused: {reason}");
    let current = Code::open(installed).map_err(|e| format!("{}: {e}", installed.display()))?;
    let current_identity = identity(&current)?;
    let code = Code::open(new).map_err(refuse)?;
    // without a valid signature nothing else the bundle says can be trusted
    code.check_validity(None)
        .map_err(|e| refuse(format!("its code signature isn't valid: {e}")))?;
    if current_identity.certified {
        code.check_validity(Some(&current.designated_requirement()?))
            .map_err(|e| refuse(format!("it isn't signed by this app's developer: {e}")))?;
    }
    let update = identity(&code).map_err(refuse)?;
    if update.identifier != current_identity.identifier {
        return Err(refuse(format!(
            "it is {:?}, this app is {:?}",
            update.identifier.unwrap_or_default(),
            current_identity.identifier.unwrap_or_default()
        )));
    }
    let same_version = update
        .version
        .as_deref()
        .and_then(manifest::version)
        .is_some_and(|v| Some(v) == manifest::version(version));
    if !same_version {
        return Err(refuse(format!(
            "it holds version {:?}, not {version}",
            update.version.unwrap_or_default()
        )));
    }
    if let (Some(minimum), Some(system)) = (update.minimum_system, system_version())
        && !runs_on(&minimum, &system)
    {
        return Err(refuse(format!(
            "it needs macOS {minimum}, this is macOS {system}"
        )));
    }
    Ok(())
}

/// Code that isn't Hydra itself (its Wine): the signature has to be valid,
/// and by the developer `team` when one is given.
pub fn verify_code(path: &Path, team: Option<&str>) -> Result<(), String> {
    let refuse = |e: String| format!("{}: its code signature isn't valid: {e}", path.display());
    let code = Code::open(path).map_err(refuse)?;
    let Some(team) = team else {
        return code.check_validity(None).map_err(refuse);
    };
    if team.is_empty() || !team.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err(format!("{team:?} is not a developer team"));
    }
    let text = CFString::new(&format!(
        "anchor apple generic and certificate leaf[subject.OU] = \"{team}\""
    ));
    let mut requirement = std::ptr::null();
    // SAFETY: on success `requirement` is an object we own.
    let requirement = unsafe {
        check(SecRequirementCreateWithString(
            text.as_concrete_TypeRef(),
            0,
            &mut requirement,
        ))?;
        CFType::wrap_under_create_rule(requirement)
    };
    code.check_validity(Some(&requirement)).map_err(refuse)
}

/// Whether this user may change `path`, asked without touching it: a file
/// put in the bundle would break its signature while it is there.
fn may_write(path: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt;
    std::ffi::CString::new(path.as_os_str().as_bytes())
        // SAFETY: the path is a C string that outlives the call.
        .is_ok_and(|path| unsafe { libc::access(path.as_ptr(), libc::W_OK) } == 0)
}

/// The bundle a program runs from: `Hydra.app` for
/// `Hydra.app/Contents/MacOS/hydra`.
pub fn enclosing(program: &Path) -> Option<&Path> {
    let macos = program.parent()?;
    let contents = macos.parent()?;
    let app = contents.parent()?;
    (macos.file_name()? == "MacOS"
        && contents.file_name()? == "Contents"
        && app.extension()?.eq_ignore_ascii_case("app"))
    .then_some(app)
}

/// Where the updates of the bundle `program` runs from go.
/// `HYDRA_UPDATE_INSTALL_DIR` points them at a fixture bundle in tests.
pub fn target(program: &Path) -> Target {
    let manual = |reason: &str| Target::Manual {
        reason: reason.into(),
    };
    let app = match std::env::var_os("HYDRA_UPDATE_INSTALL_DIR") {
        Some(dir) => PathBuf::from(dir),
        None => match enclosing(program) {
            Some(app) => app.to_path_buf(),
            None => return manual("not running from an app bundle"),
        },
    };
    let (Some(folder), Some(exe_name)) = (app.parent(), program.file_name()) else {
        return manual("no executable path");
    };
    // a quarantined app that was never moved runs from a read-only copy
    if app
        .components()
        .any(|c| c.as_os_str() == "AppTranslocation")
    {
        return manual("Hydra has to be moved to the Applications folder first");
    }
    let development = Code::open(&app)
        .and_then(|code| identity(&code))
        .ok()
        .and_then(|identity| identity.identifier)
        .is_none_or(|identifier| identifier.ends_with("-dev"));
    if development {
        return manual("development build");
    }
    // the bundle is swapped as a whole, so its folder has to be writable too
    if !crate::writable(folder) || !may_write(&app) {
        return manual("the install folder is read-only");
    }
    Target::Bundle {
        exe_name: exe_name.to_string_lossy().into_owned(),
        path: app,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::process::Command;

    pub(crate) const IDENTIFIER: &str = "gg.hydralauncher.update-test";

    pub(crate) struct Fixture<'a> {
        pub identifier: &'a str,
        pub version: &'a str,
        pub minimum_system: &'a str,
    }

    impl<'a> Fixture<'a> {
        pub(crate) fn new(version: &'a str) -> Self {
            Fixture {
                identifier: IDENTIFIER,
                version,
                minimum_system: "26.0",
            }
        }

        /// A signed (ad hoc) app whose program exits at once, holding a file
        /// named after its version.
        pub(crate) fn write(&self, app: &Path) {
            let contents = app.join("Contents");
            std::fs::create_dir_all(contents.join("MacOS")).unwrap();
            std::fs::create_dir_all(contents.join("Resources")).unwrap();
            std::fs::copy("/usr/bin/true", contents.join("MacOS/hydra")).unwrap();
            std::fs::write(contents.join("Resources/version.txt"), self.version).unwrap();
            let plist = format!(
                r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>CFBundleIdentifier</key><string>{}</string>
<key>CFBundleExecutable</key><string>hydra</string>
<key>CFBundlePackageType</key><string>APPL</string>
<key>CFBundleShortVersionString</key><string>{}</string>
<key>LSMinimumSystemVersion</key><string>{}</string>
</dict></plist>"#,
                self.identifier, self.version, self.minimum_system
            );
            std::fs::write(contents.join("Info.plist"), plist).unwrap();
            sign(app);
        }
    }

    pub(crate) fn sign(app: &Path) {
        let output = Command::new("/usr/bin/codesign")
            .args(["--force", "--sign", "-"])
            .arg(app)
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    /// A folder of its own, removed when the test ends.
    pub(crate) struct Folder(pub PathBuf);

    impl Folder {
        pub(crate) fn new(name: &str) -> Folder {
            let dir = std::env::temp_dir()
                .join(format!("hydra-update-test-{}-{name}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Folder(dir)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn apps(folder: &Folder, update: &Fixture) -> (PathBuf, PathBuf) {
        let installed = folder.0.join("Hydra.app");
        Fixture::new("1.0.0").write(&installed);
        let new = folder.0.join("New.app");
        update.write(&new);
        (new, installed)
    }

    #[test]
    fn a_signed_newer_bundle_is_accepted() {
        let folder = Folder::new("accepted");
        let (new, installed) = apps(&folder, &Fixture::new("1.1.0"));
        verify(&new, &installed, "1.1.0").unwrap();
    }

    #[test]
    fn a_changed_resource_is_refused() {
        let folder = Folder::new("resource");
        let (new, installed) = apps(&folder, &Fixture::new("1.1.0"));
        std::fs::write(new.join("Contents/Resources/version.txt"), "changed").unwrap();
        assert!(verify(&new, &installed, "1.1.0").is_err());
    }

    #[test]
    fn an_added_file_is_refused() {
        let folder = Folder::new("added");
        let (new, installed) = apps(&folder, &Fixture::new("1.1.0"));
        std::fs::write(new.join("Contents/Resources/extra"), "x").unwrap();
        assert!(verify(&new, &installed, "1.1.0").is_err());
    }

    #[test]
    fn an_unsigned_bundle_is_refused() {
        let folder = Folder::new("unsigned");
        let (new, installed) = apps(&folder, &Fixture::new("1.1.0"));
        std::fs::remove_dir_all(new.join("Contents/_CodeSignature")).unwrap();
        assert!(verify(&new, &installed, "1.1.0").is_err());
    }

    #[test]
    fn another_app_is_refused() {
        let folder = Folder::new("identifier");
        let (new, installed) = apps(
            &folder,
            &Fixture {
                identifier: "com.example.other",
                ..Fixture::new("1.1.0")
            },
        );
        let error = verify(&new, &installed, "1.1.0").unwrap_err();
        assert!(error.contains("com.example.other"), "{error}");
    }

    #[test]
    fn another_version_than_the_release_is_refused() {
        let folder = Folder::new("version");
        let (new, installed) = apps(&folder, &Fixture::new("0.9.0"));
        let error = verify(&new, &installed, "1.1.0").unwrap_err();
        assert!(error.contains("0.9.0"), "{error}");
    }

    #[test]
    fn a_bundle_for_a_newer_system_is_refused() {
        let folder = Folder::new("system");
        let (new, installed) = apps(
            &folder,
            &Fixture {
                minimum_system: "99.0",
                ..Fixture::new("1.1.0")
            },
        );
        let error = verify(&new, &installed, "1.1.0").unwrap_err();
        assert!(error.contains("99.0"), "{error}");
    }

    /// An app signed with a certificate only takes updates its designated
    /// requirement accepts. Apple's own app stands in for ours.
    #[test]
    fn a_certified_app_refuses_another_signer() {
        let installed = Path::new("/System/Applications/Calculator.app");
        let current = Code::open(installed).unwrap();
        let current_identity = identity(&current).unwrap();
        assert!(current_identity.certified);
        let version = current_identity.version.clone().unwrap();

        let folder = Folder::new("signer");
        let new = folder.0.join("New.app");
        Fixture {
            identifier: current_identity.identifier.as_deref().unwrap(),
            version: &version,
            minimum_system: "26.0",
        }
        .write(&new);
        let error = verify(&new, installed, &version).unwrap_err();
        assert!(error.contains("this app's developer"), "{error}");
        // the same signer is accepted
        let requirement = current.designated_requirement().unwrap();
        current.check_validity(Some(&requirement)).unwrap();
    }

    #[test]
    fn system_versions_compare_by_number() {
        assert!(runs_on("26.0", "26.0"));
        assert!(runs_on("26", "26.0.1"));
        assert!(runs_on("26.4", "26.10"));
        assert!(!runs_on("26.1", "26.0.9"));
        assert!(!runs_on("27.0", "26.9"));
        assert!(system_version().is_some_and(|v| runs_on("11.0", &v)));
    }

    #[test]
    fn the_bundle_around_a_program() {
        let app = |path| enclosing(Path::new(path));
        assert_eq!(
            app("/Applications/Hydra.app/Contents/MacOS/hydra"),
            Some(Path::new("/Applications/Hydra.app"))
        );
        assert_eq!(app("/src/target/release/hydra"), None);
        assert_eq!(app("/Hydra.app/Contents/Resources/hydra"), None);
    }

    #[test]
    fn a_translocated_app_updates_by_hand() {
        let program = "/private/var/folders/x/AppTranslocation/ID/d/Hydra.app/Contents/MacOS/hydra";
        assert!(!target(Path::new(program)).can_install());
    }

    #[test]
    fn a_development_bundle_updates_by_hand() {
        let folder = Folder::new("development");
        let app = folder.0.join("Hydra.app");
        Fixture {
            identifier: "gg.hydralauncher.hydra-dev",
            ..Fixture::new("1.0.0")
        }
        .write(&app);
        assert!(!target(&app.join("Contents/MacOS/hydra")).can_install());
    }

    #[test]
    fn an_installed_bundle_updates_itself() {
        let folder = Folder::new("installed");
        let app = folder.0.join("Hydra.app");
        Fixture::new("1.0.0").write(&app);
        assert_eq!(
            target(&app.join("Contents/MacOS/hydra")),
            Target::Bundle {
                path: app,
                exe_name: "hydra".into()
            }
        );
    }
}

/// A whole update: the release zip staged, installed, then kept or undone.
#[cfg(test)]
mod install_tests {
    use super::tests::{Fixture, Folder, sign};
    use super::*;
    use crate::{Release, apply, health, stage};

    struct Install {
        folder: Folder,
        app: PathBuf,
        updater: PathBuf,
        target: Target,
    }

    /// Staging only reads its version: the feed and the download are checked
    /// before it.
    fn release(version: &str) -> Release {
        Release {
            info: crate::manifest::UpdateInfo {
                version: version.into(),
                ..Default::default()
            },
            file: crate::manifest::FileInfo {
                url: String::new(),
                sha512: String::new(),
                size: None,
            },
            url: String::new(),
            file_name: "Hydra.zip".into(),
        }
    }

    /// `Hydra.app` 1.0.0 in a folder of its own.
    fn install(name: &str) -> Install {
        let folder = Folder::new(name);
        let app = folder.0.join("Applications/Hydra.app");
        Fixture::new("1.0.0").write(&app);
        Install {
            updater: folder.0.join("updater"),
            target: target(&app.join("Contents/MacOS/hydra")),
            app,
            folder,
        }
    }

    impl Install {
        /// The release zip of an app `change` was applied to after signing.
        fn zip(&self, version: &str, change: impl FnOnce(&Path)) -> PathBuf {
            let dir = self.folder.0.join(format!("release-{version}"));
            let app = dir.join("Hydra.app");
            Fixture::new(version).write(&app);
            change(&app);
            let zip = dir.join("Hydra.zip");
            let done = std::process::Command::new("/usr/bin/ditto")
                .args(["-c", "-k", "--norsrc", "--keepParent"])
                .args([&app, &zip])
                .status()
                .unwrap();
            assert!(done.success());
            zip
        }

        fn stage(&self, version: &str, zip: &Path) -> Result<stage::Staged, String> {
            stage::stage(&self.updater, &release(version), zip, &self.target)
        }

        fn update(&self, version: &str, from: &str) -> Result<apply::Applied, String> {
            let staged = self.stage(version, &self.zip(version, |_| {}))?;
            apply::apply(&self.updater, &staged, &self.target, true, from)
        }

        fn version(&self) -> String {
            // what is installed is always whole
            Code::open(&self.app).unwrap().check_validity(None).unwrap();
            std::fs::read_to_string(self.app.join("Contents/Resources/version.txt")).unwrap()
        }

        /// Everything beside the app.
        fn leftovers(&self) -> Vec<String> {
            let mut names: Vec<String> = std::fs::read_dir(self.app.parent().unwrap())
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .filter(|name| name != "Hydra.app")
                .collect();
            names.sort();
            names
        }
    }

    #[test]
    fn an_update_replaces_the_app_and_cleans_up() {
        let install = install("replace");
        let applied = install.update("1.1.0", "1.0.0").unwrap();
        assert_eq!(
            applied.relaunch,
            Some(install.app.join("Contents/MacOS/hydra"))
        );
        assert_eq!(install.version(), "1.1.0");
        // the old one waits until the new one proved itself
        assert_eq!(install.leftovers(), [".Hydra.app.hydra-old"]);
        assert_eq!(
            health::on_start(&install.updater, "1.1.0"),
            health::Start::Normal
        );
        assert!(apply::finish_previous(&install.updater, "1.1.0").is_some_and(|r| r.ok));
        health::confirm(&install.updater, "1.1.0");
        assert!(install.leftovers().is_empty());
        assert!(stage::read(&install.updater).is_none());
        assert_eq!(install.version(), "1.1.0");
    }

    #[test]
    fn an_update_that_never_starts_is_undone() {
        let install = install("undo");
        install.update("1.1.0", "1.0.0").unwrap();
        for _ in 0..health::MAX_UNCONFIRMED_STARTS {
            assert_eq!(
                health::on_start(&install.updater, "1.1.0"),
                health::Start::Normal
            );
        }
        health::on_start(&install.updater, "1.1.0");
        assert_eq!(install.version(), "1.0.0");
        assert_eq!(health::refused(&install.updater), ["1.1.0"]);
        apply::finish_previous(&install.updater, "1.0.0");
        assert!(install.leftovers().is_empty());
    }

    /// The process ends between the exchange and the record of it.
    #[test]
    fn undoing_twice_keeps_the_old_app() {
        let install = install("twice");
        install.update("1.1.0", "1.0.0").unwrap();
        let plan = health::Plan {
            restore: vec![(
                install.app.clone(),
                install.app.with_file_name(".Hydra.app.hydra-old"),
            )],
            ..Default::default()
        };
        health::undo(&plan).unwrap();
        assert_eq!(install.version(), "1.0.0");
        health::undo(&plan).unwrap();
        assert_eq!(install.version(), "1.0.0");
    }

    #[test]
    fn a_second_update_goes_back_to_the_first() {
        let install = install("second");
        install.update("1.1.0", "1.0.0").unwrap();
        install.update("1.2.0", "1.1.0").unwrap();
        assert_eq!(install.version(), "1.2.0");
        for _ in 0..=health::MAX_UNCONFIRMED_STARTS {
            health::on_start(&install.updater, "1.2.0");
        }
        assert_eq!(install.version(), "1.1.0");
    }

    #[test]
    fn a_tampered_download_is_not_staged() {
        let install = install("tampered");
        let zip = install.zip("1.1.0", |app| {
            std::fs::write(app.join("Contents/Resources/version.txt"), "evil").unwrap();
        });
        assert!(install.stage("1.1.0", &zip).is_err());
        assert!(stage::read(&install.updater).is_none());
        assert!(!install.updater.join("staged/1.1.0").exists());
        assert_eq!(install.version(), "1.0.0");
    }

    #[test]
    fn an_app_changed_after_staging_is_not_installed() {
        let install = install("staged");
        let zip = install.zip("1.1.0", |_| {});
        let staged = install.stage("1.1.0", &zip).unwrap();
        std::fs::write(staged.path.join("Contents/Resources/version.txt"), "evil").unwrap();
        assert!(apply::apply(&install.updater, &staged, &install.target, true, "1.0.0").is_err());
        assert_eq!(install.version(), "1.0.0");
        assert!(install.leftovers().is_empty());
    }

    #[test]
    fn a_zip_with_a_link_is_refused() {
        let install = install("link");
        let zip = install.zip("1.1.0", |app| {
            std::os::unix::fs::symlink("/etc", app.join("Contents/Resources/link")).unwrap();
            sign(app);
        });
        let error = install.stage("1.1.0", &zip).unwrap_err();
        assert!(error.contains("a link in the zip"), "{error}");
    }

    #[test]
    fn a_read_only_app_updates_by_hand() {
        use std::os::unix::fs::PermissionsExt;
        let install = install("read-only");
        let folder = install.app.parent().unwrap();
        let mode = |mode| std::fs::set_permissions(folder, PermissionsExt::from_mode(mode));
        mode(0o555).unwrap();
        let found = target(&install.app.join("Contents/MacOS/hydra"));
        mode(0o755).unwrap();
        assert!(!found.can_install());
    }
}
