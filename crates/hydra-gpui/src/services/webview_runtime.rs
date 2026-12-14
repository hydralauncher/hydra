//! The Microsoft Edge WebView2 Runtime, which every webview on Windows needs:
//! the sign-in and account window, the Steam and Epic connections, the
//! Hydra Cloud page and the file host pages. Windows 11 ships it; Windows 10
//! LTSC and stripped-down Windows builds may not have it, and without it
//! every webview fails with `0x80070002`.
//!
//! At startup, when it's missing, Microsoft's Evergreen bootstrapper is
//! downloaded, checked (an Authenticode signature by Microsoft) and run with
//! `/silent /install`. Run without admin rights, it installs the runtime for
//! the current user, so no UAC prompt shows. The automatic install runs once
//! per app version, so a PC that blocks it doesn't download it at every
//! start; a page the user opens while the runtime is still missing tries
//! again. A page the user opens during an install waits for it
//! ([`when_ready`]) and opens once it's done: the runtime works without a
//! restart.
//!
//! `HYDRA_DEV_WEBVIEW2_MISSING=1` acts as if the runtime were missing until
//! an install succeeds, and runs the install even in a test run (the
//! bootstrapper leaves an installed runtime as it is).

use std::cell::RefCell;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui::App;
use hydra_analytics::{Event, RuntimeInstallFailure, RuntimeInstallTrigger};
use hydra_db::keys;

use crate::app::{self, tr};
use crate::components::{modal, toast};

/// Microsoft's Evergreen bootstrapper (about 2 MB; it downloads the runtime
/// itself). The failure dialog's Download button opens the same link.
const BOOTSTRAPPER_URL: &str = "https://go.microsoft.com/fwlink/p/?LinkId=2124703";
/// The bootstrapper's signer.
const SIGNER: &str = "Microsoft Corporation";
/// How long the bootstrapper download may take.
const DOWNLOAD_TIMEOUT: Duration = Duration::from_secs(2 * 60);
/// How long the install may take (the bootstrapper downloads about 150 MB).
const INSTALL_TIMEOUT: Duration = Duration::from_secs(15 * 60);
/// The automatic install waits this long after the start, out of its way.
const STARTUP_DELAY: Duration = Duration::from_secs(5);
/// How long the "installing" toast stays.
const INSTALLING_TOAST_MS: u64 = 8000;
/// How often the bootstrapper is checked for its exit.
const EXIT_POLL: Duration = Duration::from_millis(500);
/// How often a finished install checks that the UI thread is up.
const UI_POLL: Duration = Duration::from_millis(200);

/// The error a webview gets while the runtime is missing.
pub const MISSING: &str = "the WebView2 runtime is missing";

const DEV_MISSING: &str = "HYDRA_DEV_WEBVIEW2_MISSING";

/// An install is running.
static INSTALLING: Mutex<bool> = Mutex::new(false);
/// The runtime was found (it doesn't go away while the app runs).
static FOUND: AtomicBool = AtomicBool::new(false);
/// The failures analytics heard of in this run, each once (a missing
/// runtime fails every hidden Steam read).
static REPORTED: Mutex<Vec<(&'static str, Option<u32>, bool)>> = Mutex::new(Vec::new());
/// `HYDRA_DEV_WEBVIEW2_MISSING`: an install succeeded in this run.
static DEV_INSTALLED: AtomicBool = AtomicBool::new(false);
/// An install ran in this run (the startup one then doesn't).
static ATTEMPTED: AtomicBool = AtomicBool::new(false);

/// What a waiting page does once the install ends (`true`: the runtime is
/// there).
type Then = Box<dyn FnOnce(bool, &mut App)>;

/// A page the user opened, waiting for the install.
struct Waiter {
    key: Option<&'static str>,
    then: Then,
}

thread_local! {
    static WAITING: RefCell<Vec<Waiter>> = const { RefCell::new(Vec::new()) };
}

fn dev_missing() -> bool {
    std::env::var_os(DEV_MISSING).is_some_and(|v| !v.is_empty() && v != "0")
}

/// The runtime is installed (a registry read and a version string).
pub fn installed() -> bool {
    if dev_missing() && !DEV_INSTALLED.load(Ordering::Relaxed) {
        return false;
    }
    if FOUND.load(Ordering::Relaxed) {
        return true;
    }
    let found = matches!(wry::webview_version(), Ok(version) if !version.is_empty());
    FOUND.store(found, Ordering::Relaxed);
    found
}

fn installing() -> bool {
    INSTALLING.lock().map(|i| *i).unwrap_or(false)
}

/// At startup: when the runtime is missing and this version hasn't tried
/// yet, install it in the background.
pub fn start() {
    let spawned = std::thread::Builder::new()
        .name("webview2-check".into())
        .spawn(|| {
            std::thread::sleep(STARTUP_DELAY);
            if installed() || ATTEMPTED.load(Ordering::Relaxed) {
                return;
            }
            log::warn!("WebView2: the runtime is missing");
            let db = app::db();
            let version = hydra_core::config::app_version();
            if db.get::<String>(keys::WEBVIEW2_AUTO_INSTALL).as_deref() == Some(version) {
                log::info!("WebView2: version {version} already tried to install it");
                return;
            }
            if let Err(error) = db.put(keys::WEBVIEW2_AUTO_INSTALL, &version) {
                log::warn!("WebView2: storing the install attempt: {error}");
            }
            begin(RuntimeInstallTrigger::Startup);
        });
    if let Err(error) = spawned {
        log::error!("WebView2: the startup check didn't start: {error}");
    }
}

/// Runs `then` once a webview can be built: now when the runtime is there,
/// else after an install. `user`: the user opened the page, so a missing
/// runtime is installed now, with a toast while it runs and a dialog if it
/// fails. A page in the background never waits (its caller has a deadline
/// of its own): it gets `false` while the runtime is missing. A later call
/// with the same `key` replaces a waiting one (several presses open one
/// window).
pub fn when_ready(
    key: Option<&'static str>,
    user: bool,
    cx: &mut App,
    then: impl FnOnce(bool, &mut App) + 'static,
) {
    if !user {
        return then(installed(), cx);
    }
    let running = installing();
    if !running && installed() {
        return then(true, cx);
    }
    WAITING.with(|w| {
        let mut w = w.borrow_mut();
        if let Some(key) = key {
            w.retain(|waiter| waiter.key != Some(key));
        }
        w.push(Waiter {
            key,
            then: Box::new(then),
        });
    });
    show_installing(cx);
    if !running {
        begin(RuntimeInstallTrigger::User);
    }
}

/// Starts an install on a thread of its own, unless one is running.
fn begin(trigger: RuntimeInstallTrigger) {
    {
        let Ok(mut running) = INSTALLING.lock() else {
            return;
        };
        if *running {
            return;
        }
        *running = true;
    }
    ATTEMPTED.store(true, Ordering::Relaxed);
    let spawned = std::thread::Builder::new()
        .name("webview2-install".into())
        .spawn(move || {
            let started = Instant::now();
            let result = match install() {
                // the bootstrapper ran: the runtime being there decides, not
                // its exit code (it exited with 0x80040C28 on a PC that
                // already had a per-machine runtime)
                ran @ (Ok(()) | Err(Failure::Exit(_))) => {
                    if dev_missing() {
                        DEV_INSTALLED.store(true, Ordering::Relaxed);
                    }
                    match ran {
                        _ if installed() => Ok(()),
                        Ok(()) => Err(Failure::StillMissing),
                        failed => failed,
                    }
                }
                failed => failed,
            };
            match result {
                Ok(()) => log::info!("WebView2: installed the runtime"),
                Err(failure) => log::warn!("WebView2: the install failed: {failure:?}"),
            }
            if let Some(failure) = match result {
                Ok(()) => Some(None),
                Err(failure) => failure.reported().map(Some),
            } {
                hydra_analytics::track(Event::WebviewRuntimeInstall {
                    trigger,
                    failure,
                    seconds: started.elapsed().as_secs().min(u64::from(u32::MAX)) as u32,
                });
            }
            // the waiting pages are on the UI thread, up once the app runs
            while !crate::ui_thread::ready() {
                std::thread::sleep(UI_POLL);
            }
            let ok = result.is_ok();
            crate::ui_thread::invoke(move |cx| finished(ok, cx));
        });
    if let Err(error) = spawned {
        log::error!("WebView2: the install didn't start: {error}");
        if let Ok(mut running) = INSTALLING.lock() {
            *running = false;
        }
        crate::ui_thread::invoke(|cx| finished(false, cx));
    }
}

/// The install ended: the waiting pages open (or hear it failed).
fn finished(ok: bool, cx: &mut App) {
    if let Ok(mut running) = INSTALLING.lock() {
        *running = false;
    }
    let waiters = WAITING.with(|w| std::mem::take(&mut *w.borrow_mut()));
    if !waiters.is_empty() {
        close_installing(cx);
        if !ok {
            show_failed(cx);
        }
    }
    for waiter in waiters {
        (waiter.then)(ok, cx);
    }
}

#[derive(Clone, Copy, Debug)]
enum Failure {
    /// A test run (nothing external starts).
    Blocked,
    Download,
    Signature,
    Launch,
    Exit(i32),
    Timeout,
    /// The bootstrapper ended well but the runtime still isn't there.
    StillMissing,
}

impl Failure {
    /// What analytics hears (a test run reports nothing).
    fn reported(self) -> Option<RuntimeInstallFailure> {
        Some(match self {
            Failure::Blocked => return None,
            Failure::Download => RuntimeInstallFailure::Download,
            Failure::Signature => RuntimeInstallFailure::Signature,
            Failure::Launch => RuntimeInstallFailure::Launch,
            Failure::Exit(code) => RuntimeInstallFailure::Exit(code),
            Failure::Timeout => RuntimeInstallFailure::Timeout,
            Failure::StillMissing => RuntimeInstallFailure::StillMissing,
        })
    }
}

/// Downloads the bootstrapper, checks its signature and runs it silently.
fn install() -> Result<(), Failure> {
    if !dev_missing() && hydra_core::test_mode::block("WebView2 runtime install") {
        return Err(Failure::Blocked);
    }
    let dir = std::env::temp_dir().join("hydra-webview2");
    let path = dir.join("MicrosoftEdgeWebview2Setup.exe");
    log::info!("WebView2: downloading the bootstrapper");
    download(&path).map_err(|error| {
        log::warn!("WebView2: downloading the bootstrapper: {error}");
        Failure::Download
    })?;
    let result = run_checked(&path);
    let _ = std::fs::remove_file(&path);
    result
}

fn download(path: &Path) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let bytes = reqwest::blocking::Client::builder()
        .user_agent(concat!("Hydra/", env!("CARGO_PKG_VERSION")))
        .timeout(DOWNLOAD_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?
        .get(BOOTSTRAPPER_URL)
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.bytes())
        .map_err(|e| e.to_string())?;
    std::fs::write(path, &bytes).map_err(|e| e.to_string())
}

/// Checks the file's signature and runs it, held open the whole time so
/// nothing can change it between the check and the run.
fn run_checked(path: &Path) -> Result<(), Failure> {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::Storage::FileSystem::FILE_SHARE_READ;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // others may read it (the run does), never write or delete it
    let _held = std::fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ)
        .open(path)
        .map_err(|error| {
            log::warn!("WebView2: opening the bootstrapper: {error}");
            Failure::Download
        })?;
    if !signature::signed_by(path, SIGNER) {
        log::error!("WebView2: the bootstrapper isn't signed by {SIGNER}");
        return Err(Failure::Signature);
    }
    // the dev switch asks for the run even in a test run
    let mut command = if dev_missing() {
        std::process::Command::new(path)
    } else {
        hydra_core::process::command(path)
    };
    command
        .args(["/silent", "/install"])
        .creation_flags(CREATE_NO_WINDOW);
    log::info!("WebView2: running the bootstrapper");
    let mut child = command.spawn().map_err(|error| {
        log::warn!("WebView2: running the bootstrapper: {error}");
        Failure::Launch
    })?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                return match status.code() {
                    Some(0) => Ok(()),
                    Some(code) => Err(Failure::Exit(code)),
                    None => Err(Failure::Exit(-1)),
                };
            }
            Ok(None) if started.elapsed() > INSTALL_TIMEOUT => {
                let _ = child.kill();
                return Err(Failure::Timeout);
            }
            Ok(None) => std::thread::sleep(EXIT_POLL),
            Err(error) => {
                log::warn!("WebView2: waiting for the bootstrapper: {error}");
                return Err(Failure::Launch);
            }
        }
    }
}

/// While the runtime installs: the page opens once it's done.
fn show_installing(cx: &mut App) {
    let title = tr("app.webview2_installing");
    let message = tr("app.webview2_installing_message");
    if crate::big_picture::root().is_some() {
        crate::big_picture::components::toast::show_warning(
            title.to_string(),
            hydra_bp_data::toast::ToastOptions {
                message: Some(message.to_string()),
                duration: Some(INSTALLING_TOAST_MS),
                ..Default::default()
            },
            cx,
        );
        return;
    }
    toast::show(
        toast::Kind::Warning,
        title,
        Some(message),
        INSTALLING_TOAST_MS,
        cx,
    );
}

/// The "installing" toast goes once the install ends.
fn close_installing(cx: &mut App) {
    let title = tr("app.webview2_installing");
    if crate::big_picture::root().is_some() {
        crate::big_picture::components::toast::close_titled(title.to_string(), cx);
    }
    toast::close_titled(&title, cx);
}

/// The install failed: Download opens Microsoft's installer in the browser.
fn show_failed(cx: &mut App) {
    let title = tr("app.webview2_install_failed");
    let message = tr("app.webview2_install_failed_message");
    if crate::big_picture::root().is_some() {
        crate::big_picture::components::toast::show_error(
            title.to_string(),
            hydra_bp_data::toast::ToastOptions {
                message: Some(message.to_string()),
                action: Some(hydra_bp_data::toast::ToastAction {
                    label: tr("app.webview2_download").to_string(),
                    on_click: crate::big_picture::nav::Handler::new(|_, _| {
                        crate::services::checkout::open_external(BOOTSTRAPPER_URL)
                    }),
                }),
                ..Default::default()
            },
            cx,
        );
        return;
    }
    modal::confirm(
        modal::Confirm::new(
            title,
            message,
            tr("app.webview2_download"),
            tr("app.webview2_close"),
            false,
            |_, _| crate::services::checkout::open_external(BOOTSTRAPPER_URL),
        ),
        cx,
    );
}

/// A webview couldn't be built: analytics hears where and its HRESULT, once
/// per run for each. Returns the HRESULT, for the error message.
pub fn report_failure(surface: &'static str, error: &str) -> Option<u32> {
    let code = hresult(error);
    let missing = error == MISSING;
    let first = REPORTED.lock().is_ok_and(|mut reported| {
        let key = (surface, code, missing);
        !reported.contains(&key) && {
            reported.push(key);
            true
        }
    });
    if first {
        hydra_analytics::track(Event::WebviewFailed {
            surface,
            hresult: code,
            missing,
        });
    }
    code
}

/// The HRESULT in a wry error (`... code: HRESULT(0x80070002), ...`).
pub fn hresult(error: &str) -> Option<u32> {
    let start = error.find("HRESULT(0x")? + "HRESULT(0x".len();
    let hex: String = error[start..]
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    u32::from_str_radix(&hex, 16).ok()
}

mod signature {
    use std::os::windows::ffi::OsStrExt;
    use std::path::Path;

    use windows_sys::Win32::Security::Cryptography::{
        CERT_NAME_SIMPLE_DISPLAY_TYPE, CertGetNameStringW,
    };
    use windows_sys::Win32::Security::WinTrust::{
        WINTRUST_ACTION_GENERIC_VERIFY_V2, WINTRUST_DATA, WINTRUST_FILE_INFO, WTD_CHOICE_FILE,
        WTD_REVOKE_NONE, WTD_STATEACTION_CLOSE, WTD_STATEACTION_VERIFY, WTD_UI_NONE,
        WTHelperGetProvSignerFromChain, WTHelperProvDataFromStateData, WinVerifyTrust,
    };

    /// The file has a valid Authenticode signature, chained to a trusted
    /// root, and its signing certificate is `signer`'s.
    pub(super) fn signed_by(path: &Path, signer: &str) -> bool {
        let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
        let mut file = WINTRUST_FILE_INFO {
            cbStruct: size_of::<WINTRUST_FILE_INFO>() as u32,
            pcwszFilePath: wide.as_ptr(),
            hFile: std::ptr::null_mut(),
            pgKnownSubject: std::ptr::null_mut(),
        };
        let mut data = WINTRUST_DATA {
            cbStruct: size_of::<WINTRUST_DATA>() as u32,
            dwUIChoice: WTD_UI_NONE,
            fdwRevocationChecks: WTD_REVOKE_NONE,
            dwUnionChoice: WTD_CHOICE_FILE,
            dwStateAction: WTD_STATEACTION_VERIFY,
            ..Default::default()
        };
        data.Anonymous.pFile = &mut file;
        let mut action = WINTRUST_ACTION_GENERIC_VERIFY_V2;
        // SAFETY: `data` points at `file`, which points at `wide`; all three
        // outlive both calls. The close call frees the state the verify
        // call left in `data`.
        let trusted = unsafe {
            WinVerifyTrust(
                std::ptr::null_mut(),
                &mut action,
                (&mut data as *mut WINTRUST_DATA).cast(),
            )
        } == 0;
        // SAFETY: the state data is valid until the close call below.
        let name = trusted.then(|| unsafe { signer_name(&data) }).flatten();
        data.dwStateAction = WTD_STATEACTION_CLOSE;
        // SAFETY: as above.
        unsafe {
            WinVerifyTrust(
                std::ptr::null_mut(),
                &mut action,
                (&mut data as *mut WINTRUST_DATA).cast(),
            );
        }
        if trusted && name.as_deref() != Some(signer) {
            log::error!("WebView2: the bootstrapper's signer is {name:?}");
        }
        trusted && name.as_deref() == Some(signer)
    }

    /// The signing certificate's subject name.
    ///
    /// # Safety
    /// `data` holds the state of a successful verify call, not yet closed.
    unsafe fn signer_name(data: &WINTRUST_DATA) -> Option<String> {
        // SAFETY: the caller's state data; each pointer is checked before use.
        unsafe {
            let provider = WTHelperProvDataFromStateData(data.hWVTStateData);
            if provider.is_null() {
                return None;
            }
            let signer = WTHelperGetProvSignerFromChain(provider, 0, 0, 0);
            if signer.is_null() || (*signer).csCertChain == 0 || (*signer).pasCertChain.is_null() {
                return None;
            }
            // the chain's first certificate is the one that signed
            let cert = (*(*signer).pasCertChain).pCert;
            if cert.is_null() {
                return None;
            }
            let mut name = [0u16; 256];
            let len = CertGetNameStringW(
                cert,
                CERT_NAME_SIMPLE_DISPLAY_TYPE,
                0,
                std::ptr::null(),
                name.as_mut_ptr(),
                name.len() as u32,
            ) as usize;
            // the length counts the terminating NUL
            (len > 1).then(|| String::from_utf16_lossy(&name[..len - 1]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_hresult_of_a_wry_error() {
        let error = r#"WebView2 error: WindowsError(Error { code: HRESULT(0x80070002), message: "The system cannot find the file specified." })"#;
        assert_eq!(hresult(error), Some(0x8007_0002));
        assert_eq!(hresult(MISSING), None);
        assert_eq!(hresult("HRESULT(0x)"), None);
    }

    #[test]
    fn a_test_run_reports_nothing() {
        assert!(Failure::Blocked.reported().is_none());
        assert!(matches!(
            Failure::Exit(5).reported(),
            Some(RuntimeInstallFailure::Exit(5))
        ));
    }
}
