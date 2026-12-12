//! The checkout (POST /auth/payment, then the checkout in the browser) and
//! opening URLs with the OS. The Hydra Cloud modal is hydra_cloud.rs.

use hydra_core::api::Options;
pub use hydra_core::checkout::CheckoutOptions;
use hydra_db::keys;
use serde_json::{Value, json};

use crate::app;

/// POST /auth/payment, then the checkout in the browser.
pub fn open_checkout(options: CheckoutOptions) {
    let (db, api) = (app::db(), app::api());
    let refresh_token = db.get::<Value>(keys::AUTH).and_then(|a| {
        a.get("refreshToken")
            .and_then(Value::as_str)
            .map(str::to_string)
    });
    let Some(refresh_token) = refresh_token.filter(|t| !t.is_empty()) else {
        return;
    };
    let usage_data = super::analytics::enabled(&super::prefs::get());
    std::thread::spawn(move || {
        let token = api
            .post(
                "/auth/payment",
                &json!({ "refreshToken": refresh_token }),
                Options::default(),
            )
            .ok()
            .and_then(|v| {
                v.get("accessToken")
                    .and_then(Value::as_str)
                    .map(str::to_string)
            });
        let Some(token) = token else {
            log::error!("openCheckout: no payment token");
            return;
        };
        let base = hydra_core::config::checkout_url();
        match hydra_core::checkout::checkout_url(&base, &options, &token, usage_data) {
            Some(url) => {
                open_external(url.as_str());
                hydra_analytics::track(hydra_analytics::Event::CheckoutOpen);
            }
            None => log::error!("openCheckout: bad checkout URL {base:?}"),
        }
    });
}

/// Opens `url` with the OS and waits: Err when nothing could open it (no
/// handler for the scheme): ShellExecute's answer on Windows, the opener's
/// exit status elsewhere (an opener still running after 30 s counts as
/// opened). Blocks: call it from a worker.
pub fn open_external_checked(url: &str) -> Result<(), String> {
    if hydra_core::test_mode::block("open external URL") {
        let _ = url;
        return Ok(());
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt;
        use windows_sys::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        };
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let wide = |text: &str| -> Vec<u16> {
            std::ffi::OsStr::new(text)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        };
        let (verb, target) = (wide("open"), wide(url));
        // SAFETY: plain Win32 calls on owned, NUL-terminated buffers; COM is
        // uninitialized again when this call initialized it.
        let code = unsafe {
            let com = CoInitializeEx(
                std::ptr::null(),
                (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
            );
            let result = ShellExecuteW(
                std::ptr::null_mut(),
                verb.as_ptr(),
                target.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                SW_SHOWNORMAL,
            ) as isize;
            if com >= 0 {
                CoUninitialize();
            }
            result
        };
        // above 32 is success; SE_ERR_NOASSOC (31) is a missing handler
        if code > 32 {
            Ok(())
        } else {
            Err(format!("Failed to open: ShellExecute error {code}"))
        }
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        let mut child = hydra_core::process::command(opener)
            .arg(url)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("Failed to open: {e}"))?;
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => return Err(format!("Failed to open: {opener} {status}")),
                Ok(None) if std::time::Instant::now() < deadline => {
                    std::thread::sleep(std::time::Duration::from_millis(100))
                }
                Ok(None) => {
                    std::thread::spawn(move || child.wait());
                    return Ok(());
                }
                Err(error) => return Err(format!("Failed to open: {error}")),
            }
        }
    }
}

/// Opens `url` with the OS, without waiting. Not `cmd /C start`, which cuts
/// the URL at `&`.
pub fn open_external(url: &str) {
    if hydra_core::test_mode::block("open external URL") {
        let _ = url;
        return;
    }
    #[cfg(windows)]
    let _ = hydra_core::process::command("rundll32.exe")
        .args(["url.dll,FileProtocolHandler", url])
        .spawn();
    #[cfg(target_os = "macos")]
    let _ = hydra_core::process::command("open").arg(url).spawn();
    #[cfg(all(unix, not(target_os = "macos")))]
    let _ = hydra_core::process::command("xdg-open").arg(url).spawn();
}
