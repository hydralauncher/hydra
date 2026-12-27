//! The power save blocker: checked every 20 s, while a download runs or a
//! game Hydra launched through a compatibility layer is running, the
//! display is kept awake; the quit resets it. The bookkeeping of
//! compatibility launches is `hydra_launch::power_save`.
//!
//! On Windows the blocker is a power request (display and system required),
//! on Linux the freedesktop ScreenSaver inhibition over the session bus
//! (held while the connection stays open). On macOS it is a power assertion:
//! the display and the system for a game, only the system for a download. The
//! system drops it when Hydra ends, a crash included; `pmset -g assertions`
//! lists it. Requests run on one thread that owns the blocker.

use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use gpui::App;

const SYNC_INTERVAL: Duration = Duration::from_secs(20);

/// What is kept awake.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Awake {
    /// The display may turn off (macOS)
    System,
    SystemAndDisplay,
}

fn wanted(download_active: bool, compatibility_game_active: bool) -> Option<Awake> {
    if compatibility_game_active || (download_active && !cfg!(target_os = "macos")) {
        Some(Awake::SystemAndDisplay)
    } else {
        download_active.then_some(Awake::System)
    }
}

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
    let mut keeper = Keeper::<platform::Blocker>::default();
    for request in receiver {
        match request {
            Request::Sync {
                download_active,
                compatibility_game_active,
            } => keeper.keep(wanted(download_active, compatibility_game_active)),
            Request::Reset(done) => {
                keeper.keep(None);
                let _ = done.send(());
            }
        }
    }
}

trait Block: Sized {
    fn start(awake: Awake) -> Result<Self, String>;
    fn stop(self);
}

/// The blocker that is held, if any.
struct Keeper<B> {
    held: Option<(Awake, B)>,
    /// The last start failed: tried again every sync, logged once.
    failed: bool,
}

impl<B> Default for Keeper<B> {
    fn default() -> Self {
        Keeper {
            held: None,
            failed: false,
        }
    }
}

impl<B: Block> Keeper<B> {
    fn keep(&mut self, wanted: Option<Awake>) {
        if self.held.as_ref().map(|(awake, _)| *awake) == wanted {
            return;
        }
        let Some(awake) = wanted else {
            if let Some((_, blocker)) = self.held.take() {
                blocker.stop();
                log::info!("Power save blocker disabled");
            }
            return;
        };
        match B::start(awake) {
            Ok(blocker) => {
                log::info!("Power save blocker enabled ({awake:?})");
                self.failed = false;
                // the one before ends only now: nothing sleeps in between
                if let Some((_, before)) = self.held.replace((awake, blocker)) {
                    before.stop();
                }
            }
            Err(error) => {
                if !std::mem::replace(&mut self.failed, true) {
                    log::warn!("Power save blocker unavailable: {error}");
                }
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

    impl super::Block for Blocker {
        fn start(_awake: super::Awake) -> Result<Blocker, String> {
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

        fn stop(self) {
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

    impl super::Block for Blocker {
        fn start(_awake: super::Awake) -> Result<Blocker, String> {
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

        fn stop(self) {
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

#[cfg(target_os = "macos")]
mod platform {
    use core_foundation::base::TCFType;
    use core_foundation::string::{CFString, CFStringRef};

    use super::Awake;

    #[link(name = "IOKit", kind = "framework")]
    unsafe extern "C" {
        fn IOPMAssertionCreateWithName(
            kind: CFStringRef,
            level: u32,
            name: CFStringRef,
            id: *mut u32,
        ) -> i32;
        fn IOPMAssertionRelease(id: u32) -> i32;
    }

    /// kIOPMAssertionLevelOn
    const LEVEL_ON: u32 = 255;

    /// A power assertion's id.
    pub struct Blocker(u32);

    impl super::Block for Blocker {
        fn start(awake: Awake) -> Result<Blocker, String> {
            // without the display's sleep the system doesn't sleep either
            let (kind, name) = match awake {
                Awake::System => ("PreventUserIdleSystemSleep", "Hydra is downloading"),
                Awake::SystemAndDisplay => {
                    ("PreventUserIdleDisplaySleep", "Hydra is running a game")
                }
            };
            let (kind, name) = (CFString::new(kind), CFString::new(name));
            let mut id = 0;
            // SAFETY: both strings and the id outlive the call
            let result = unsafe {
                IOPMAssertionCreateWithName(
                    kind.as_concrete_TypeRef(),
                    LEVEL_ON,
                    name.as_concrete_TypeRef(),
                    &mut id,
                )
            };
            if result == 0 {
                Ok(Blocker(id))
            } else {
                Err(format!("IOPMAssertionCreateWithName: {result:#x}"))
            }
        }

        fn stop(self) {
            // SAFETY: the assertion made by `start`
            let result = unsafe { IOPMAssertionRelease(self.0) };
            if result != 0 {
                log::warn!("Power save blocker: IOPMAssertionRelease: {result:#x}");
            }
        }
    }
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
mod platform {
    pub struct Blocker;

    impl super::Block for Blocker {
        fn start(_awake: super::Awake) -> Result<Blocker, String> {
            Err("not supported on this platform".into())
        }

        fn stop(self) {}
    }
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use super::*;

    thread_local! {
        static EVENTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static BROKEN: Cell<bool> = const { Cell::new(false) };
    }

    struct Fake(Awake);

    impl Block for Fake {
        fn start(awake: Awake) -> Result<Fake, String> {
            EVENTS.with(|e| e.borrow_mut().push(format!("start {awake:?}")));
            if BROKEN.get() {
                return Err("broken".into());
            }
            Ok(Fake(awake))
        }

        fn stop(self) {
            EVENTS.with(|e| e.borrow_mut().push(format!("stop {:?}", self.0)));
        }
    }

    fn events() -> Vec<String> {
        EVENTS.take()
    }

    #[test]
    fn a_download_lets_only_a_macs_display_sleep() {
        let download = if cfg!(target_os = "macos") {
            Awake::System
        } else {
            Awake::SystemAndDisplay
        };
        assert_eq!(wanted(false, false), None);
        assert_eq!(wanted(true, false), Some(download));
        assert_eq!(wanted(false, true), Some(Awake::SystemAndDisplay));
        assert_eq!(wanted(true, true), Some(Awake::SystemAndDisplay));
    }

    #[test]
    fn holds_one_blocker_without_a_gap() {
        let mut keeper = Keeper::<Fake>::default();
        keeper.keep(None);
        keeper.keep(Some(Awake::System));
        keeper.keep(Some(Awake::System));
        assert_eq!(events(), ["start System"]);
        // a game starts during the download, and ends before it
        keeper.keep(Some(Awake::SystemAndDisplay));
        assert_eq!(events(), ["start SystemAndDisplay", "stop System"]);
        keeper.keep(Some(Awake::System));
        assert_eq!(events(), ["start System", "stop SystemAndDisplay"]);
        keeper.keep(None);
        keeper.keep(None);
        assert_eq!(events(), ["stop System"]);
    }

    #[test]
    fn a_failure_keeps_what_is_held_and_is_tried_again() {
        let mut keeper = Keeper::<Fake>::default();
        keeper.keep(Some(Awake::System));
        BROKEN.set(true);
        keeper.keep(Some(Awake::SystemAndDisplay));
        assert!(keeper.failed);
        keeper.keep(Some(Awake::SystemAndDisplay));
        BROKEN.set(false);
        keeper.keep(Some(Awake::SystemAndDisplay));
        assert!(!keeper.failed);
        let start = "start SystemAndDisplay";
        assert_eq!(
            events(),
            ["start System", start, start, start, "stop System"]
        );
    }

    #[cfg(target_os = "macos")]
    mod mac {
        use std::process::{Command, Stdio};
        use std::time::Instant;

        use super::*;

        const HOLD: &str = "HYDRA_TEST_HOLD_AWAKE";

        /// The kinds of assertions the system lists for a process.
        fn listed(pid: u32) -> Vec<&'static str> {
            let output = Command::new("/usr/bin/pmset")
                .args(["-g", "assertions"])
                .output()
                .unwrap();
            let text = String::from_utf8_lossy(&output.stdout).into_owned();
            let own: Vec<&str> = text
                .lines()
                .filter(|line| line.trim_start().starts_with(&format!("pid {pid}(")))
                .collect();
            ["PreventUserIdleSystemSleep", "PreventUserIdleDisplaySleep"]
                .into_iter()
                .filter(|kind| own.iter().any(|line| line.contains(kind)))
                .collect()
        }

        fn wait_for(pid: u32, kinds: &[&str]) {
            let deadline = Instant::now() + Duration::from_secs(20);
            while listed(pid) != kinds {
                assert!(Instant::now() < deadline, "{:?}", listed(pid));
                std::thread::sleep(Duration::from_millis(50));
            }
        }

        #[test]
        fn the_system_knows_what_is_held() {
            let pid = std::process::id();
            let mut keeper = Keeper::<platform::Blocker>::default();
            keeper.keep(wanted(true, false));
            wait_for(pid, &["PreventUserIdleSystemSleep"]);
            keeper.keep(wanted(true, true));
            wait_for(pid, &["PreventUserIdleDisplaySleep"]);
            keeper.keep(None);
            wait_for(pid, &[]);
        }

        /// The process that `a_crash_lets_the_mac_sleep` kills.
        #[test]
        fn holds_until_killed() {
            if std::env::var_os(HOLD).is_none() {
                return;
            }
            let mut keeper = Keeper::<platform::Blocker>::default();
            keeper.keep(wanted(false, true));
            std::thread::sleep(Duration::from_secs(60));
        }

        #[test]
        fn a_crash_lets_the_mac_sleep() {
            let test = "services::power_save::tests::mac::holds_until_killed";
            let mut child = Command::new(std::env::current_exe().unwrap())
                .args(["--exact", test])
                .env(HOLD, "1")
                .stdout(Stdio::null())
                .spawn()
                .unwrap();
            wait_for(child.id(), &["PreventUserIdleDisplaySleep"]);
            child.kill().unwrap();
            child.wait().unwrap();
            wait_for(child.id(), &[]);
        }
    }
}
