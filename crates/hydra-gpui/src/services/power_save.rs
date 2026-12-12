//! The power save blocker: checked every 20 s, while a download runs or a
//! game Hydra launched through a compatibility layer is running, the
//! display is kept awake; the quit resets it. The bookkeeping of
//! compatibility launches is `hydra_launch::power_save`.
//!
//! On Windows the blocker is a power request (display and system required),
//! on Linux the freedesktop ScreenSaver inhibition over the session bus
//! (held while the connection stays open). Requests run on one thread that
//! owns the blocker.

use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use gpui::App;

const SYNC_INTERVAL: Duration = Duration::from_secs(20);

enum Request {
    /// Started when either is true
    Sync {
        download_active: bool,
        compatibility_game_active: bool,
    },
    /// Quitting; the sender answers once it is stopped
    Reset(mpsc::Sender<()>),
}

static SENDER: OnceLock<Mutex<mpsc::Sender<Request>>> = OnceLock::new();

fn send(request: Request) -> bool {
    SENDER.get().is_some_and(|s| {
        s.lock()
            .unwrap_or_else(|e| e.into_inner())
            .send(request)
            .is_ok()
    })
}

/// The blocker thread and the 20 s sync.
pub fn init(cx: &mut App) {
    let (sender, receiver) = mpsc::channel();
    if std::thread::Builder::new()
        .name("power-save-blocker".into())
        .spawn(move || run(receiver))
        .is_err()
    {
        return;
    }
    let _ = SENDER.set(Mutex::new(sender));
    cx.spawn(async move |cx| {
        loop {
            cx.update(|_| sync());
            cx.background_executor().timer(SYNC_INTERVAL).await;
        }
    })
    .detach();
}

/// Start or stop the blocker for the running downloads and games.
fn sync() {
    let download_active = super::downloads::manager().is_some_and(|m| m.has_active_download());
    let running = super::games::running_keys();
    let compatibility_game_active = hydra_launch::power_save::has_running_compatibility_game(
        running.iter().map(String::as_str),
    );
    send(Request::Sync {
        download_active,
        compatibility_game_active,
    });
}

/// At quit: stopped, bounded at 2 s.
pub fn reset() {
    hydra_launch::power_save::clear();
    let (done, stopped) = mpsc::channel();
    if send(Request::Reset(done)) {
        let _ = stopped.recv_timeout(Duration::from_secs(2));
    }
}

fn run(receiver: mpsc::Receiver<Request>) {
    let mut blocker: Option<platform::Blocker> = None;
    for request in receiver {
        match request {
            Request::Sync {
                download_active,
                compatibility_game_active,
            } => {
                if download_active || compatibility_game_active {
                    if blocker.is_none() {
                        match platform::Blocker::start() {
                            Ok(started) => {
                                log::info!(
                                    "Power save blocker enabled (downloadActive {download_active}, compatibilityGameActive {compatibility_game_active})"
                                );
                                blocker = Some(started);
                            }
                            Err(error) => log::warn!("Power save blocker unavailable: {error}"),
                        }
                    }
                } else if let Some(stopped) = blocker.take() {
                    stopped.stop();
                    log::info!("Power save blocker disabled");
                }
            }
            Request::Reset(done) => {
                if let Some(stopped) = blocker.take() {
                    stopped.stop();
                    log::info!("Power save blocker disabled");
                }
                let _ = done.send(());
            }
        }
    }
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Power::{
        PowerClearRequest, PowerCreateRequest, PowerRequestDisplayRequired,
        PowerRequestSystemRequired, PowerSetRequest,
    };
    use windows_sys::Win32::System::Threading::{
        POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
    };

    /// POWER_REQUEST_CONTEXT_VERSION
    const POWER_REQUEST_CONTEXT_VERSION: u32 = 0;

    /// A power request with the display and the system required.
    pub struct Blocker(HANDLE);

    // the handle is only used from the blocker thread
    unsafe impl Send for Blocker {}

    impl Blocker {
        pub fn start() -> Result<Blocker, String> {
            let mut reason: Vec<u16> = "Hydra".encode_utf16().chain(Some(0)).collect();
            let context = REASON_CONTEXT {
                Version: POWER_REQUEST_CONTEXT_VERSION,
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 {
                    SimpleReasonString: reason.as_mut_ptr(),
                },
            };
            // SAFETY: the context and its string outlive the call
            let handle = unsafe { PowerCreateRequest(&context) };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                return Err(std::io::Error::last_os_error().to_string());
            }
            // SAFETY: a valid power request handle
            unsafe {
                if PowerSetRequest(handle, PowerRequestDisplayRequired) == 0 {
                    let error = std::io::Error::last_os_error().to_string();
                    CloseHandle(handle);
                    return Err(error);
                }
                PowerSetRequest(handle, PowerRequestSystemRequired);
            }
            Ok(Blocker(handle))
        }

        pub fn stop(self) {
            // SAFETY: the request made by `start`
            unsafe {
                PowerClearRequest(self.0, PowerRequestDisplayRequired);
                PowerClearRequest(self.0, PowerRequestSystemRequired);
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    /// org.freedesktop.ScreenSaver.Inhibit's cookie, on the connection that
    /// holds it (closing the connection releases it too).
    pub struct Blocker {
        connection: zbus::blocking::Connection,
        cookie: u32,
    }

    const NAME: &str = "org.freedesktop.ScreenSaver";
    const PATH: &str = "/org/freedesktop/ScreenSaver";

    impl Blocker {
        pub fn start() -> Result<Blocker, String> {
            let connection = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
            let reply = connection
                .call_method(
                    Some(NAME),
                    PATH,
                    Some(NAME),
                    "Inhibit",
                    &("Hydra", "Downloading or playing a game"),
                )
                .map_err(|e| e.to_string())?;
            let cookie: u32 = reply.body().deserialize().map_err(|e| e.to_string())?;
            Ok(Blocker { connection, cookie })
        }

        pub fn stop(self) {
            if let Err(error) = self.connection.call_method(
                Some(NAME),
                PATH,
                Some(NAME),
                "UnInhibit",
                &(self.cookie,),
            ) {
                log::warn!("Power save blocker: UnInhibit failed: {error}");
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    pub struct Blocker;

    impl Blocker {
        pub fn start() -> Result<Blocker, String> {
            Err("not supported on this platform".into())
        }

        pub fn stop(self) {}
    }
}
