//! Startup helpers: the fatal-error message, the panic hook, the Linux GPU
//! check and the CA certificates for FFmpeg's OpenSSL.

use std::path::PathBuf;

static LOGS: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();

/// Where this run logs (`<userData>/logs`), for the fatal message. Also
/// marks the start time for the Wayland fallback.
pub fn set_logs(path: PathBuf) {
    let _ = LOGS.set(path);
    let _ = STARTED.set(std::time::Instant::now());
}

/// A message the user sees even without a terminal, then the log.
pub fn fatal(message: &str) {
    eprintln!("fatal: {message}");
    let logs = LOGS.get().cloned();
    let text = format!(
        "{message}\n\nLog: {}",
        logs.map(|p| p.display().to_string()).unwrap_or_default()
    );
    let title = "Hydra";
    #[cfg(windows)]
    {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW};
        let wide = |s: &str| s.encode_utf16().chain(Some(0)).collect::<Vec<u16>>();
        let (text, title) = (wide(&text), wide(title));
        // SAFETY: null-terminated UTF-16 strings that outlive the call.
        unsafe {
            MessageBoxW(
                std::ptr::null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            );
        }
    }
    #[cfg(unix)]
    {
        let tries: [(&str, Vec<String>); 3] = [
            (
                "zenity",
                vec![
                    "--error".into(),
                    format!("--title={title}"),
                    format!("--text={text}"),
                ],
            ),
            (
                "kdialog",
                vec![
                    "--title".into(),
                    title.into(),
                    "--error".into(),
                    text.clone(),
                ],
            ),
            ("xmessage", vec!["-center".into(), text.clone()]),
        ];
        for (program, args) in tries {
            let shown = hydra_core::process::command(program)
                .args(&args)
                .env_remove("LD_LIBRARY_PATH")
                .status()
                .is_ok_and(|s| s.success() || s.code() == Some(1));
            if shown {
                break;
            }
        }
    }
}

/// Panics on the UI thread become a message instead of a silent exit.
pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        default(info);
        if std::thread::current().name() == Some("main") {
            let message = info
                .payload()
                .downcast_ref::<&str>()
                .map(|s| s.to_string())
                .or_else(|| info.payload().downcast_ref::<String>().cloned())
                .unwrap_or_default();
            // A Wayland compositor GPUI can't use (no seat, missing protocols):
            // run once more on X11 (XWayland) when there is a DISPLAY. The
            // child is waited for: inside an AppImage the mount lives only
            // as long as this process.
            // Also any panic inside GPUI's Wayland client in the first
            // seconds (a RefCell borrowed twice while outputs are announced).
            #[cfg(target_os = "linux")]
            let wayland_startup = info
                .location()
                .is_some_and(|l| l.file().contains("/wayland/"))
                && STARTED
                    .get()
                    .is_none_or(|t| t.elapsed() < std::time::Duration::from_secs(20));
            #[cfg(target_os = "linux")]
            if (message.contains("Wayland") || wayland_startup)
                && std::env::var_os("WAYLAND_DISPLAY").is_some()
                && std::env::var_os("DISPLAY").is_some()
                && std::env::var_os("HYDRA_X11_RETRY").is_none()
                && let Ok(exe) = std::env::current_exe()
            {
                eprintln!("wayland: {message}; trying X11 (XWayland) instead");
                let status = hydra_core::process::command(exe)
                    .args(std::env::args_os().skip(1))
                    .env_remove("WAYLAND_DISPLAY")
                    .env("HYDRA_X11_RETRY", "1")
                    .status();
                std::process::exit(status.ok().and_then(|s| s.code()).unwrap_or(1));
            }
            // a page panicked after the app was up: the app again, on the
            // error screen, instead of the dialog
            if crate::services::quit::exiting() {
                log::logger().flush();
                return;
            }
            if crate::services::error_screen::on_ui_panic(info, &message) {
                log::logger().flush();
                std::process::exit(101);
            }
            let gpu = message.to_ascii_lowercase();
            let hint = if gpu.contains("vulkan")
                || gpu.contains("adapter")
                || gpu.contains("wgpu")
                || gpu.contains("surface")
            {
                "\n\nHydra draws with the GPU (Vulkan, or OpenGL ES on Linux). Make sure the graphics drivers are installed; on Linux install the Mesa Vulkan drivers (mesa-vulkan-drivers / vulkan-radeon / vulkan-intel) or your vendor's driver."
            } else {
                ""
            };
            fatal(&format!(
                "Hydra stopped: {message}{}{hint}",
                info.location()
                    .map(|l| format!(" ({}:{})", l.file(), l.line()))
                    .unwrap_or_default()
            ));
        }
    }));
}

/// Linux: GPUI draws through wgpu; say so plainly when the Vulkan loader is
/// missing instead of failing somewhere inside the renderer.
#[cfg(target_os = "linux")]
pub fn check_gpu() -> Result<(), String> {
    // SAFETY: dlopen/dlclose of the system Vulkan loader, nothing called.
    let found = unsafe {
        let handle = libc::dlopen(
            c"libvulkan.so.1".as_ptr(),
            libc::RTLD_NOW | libc::RTLD_LOCAL,
        );
        if !handle.is_null() {
            libc::dlclose(handle);
        }
        !handle.is_null()
    };
    if found {
        eprintln!("gpu: Vulkan loader found");
    } else {
        // wgpu falls back to OpenGL ES (EGL); if that fails too, the panic
        // hook shows the driver hint.
        eprintln!(
            "gpu: Vulkan loader (libvulkan.so.1) not found, trying OpenGL ES; for the best \
             results install it (libvulkan1 / vulkan-loader / vulkan-icd-loader) and a Vulkan driver"
        );
    }
    Ok(())
}

#[cfg(not(target_os = "linux"))]
pub fn check_gpu() -> Result<(), String> {
    Ok(())
}

/// Linux: OpenSSL inside the bundled FFmpeg looks for CA certificates where
/// the build machine keeps them; point it at this system's bundle.
pub fn prepare_ca_certificates() {
    #[cfg(unix)]
    {
        if std::env::var_os("SSL_CERT_FILE").is_some() {
            return;
        }
        let candidates = [
            "/etc/ssl/certs/ca-certificates.crt",
            "/etc/pki/tls/certs/ca-bundle.crt",
            "/etc/ssl/ca-bundle.pem",
            "/etc/ssl/cert.pem",
            "/etc/pki/ca-trust/extracted/pem/tls-ca-bundle.pem",
        ];
        if let Some(found) = candidates
            .iter()
            .find(|c| std::path::Path::new(c).is_file())
        {
            // SAFETY: called on the main thread before any other thread starts.
            unsafe {
                std::env::set_var("SSL_CERT_FILE", found);
            }
        }
    }
}
