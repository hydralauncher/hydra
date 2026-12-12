//! The network and sleep, for the downloads and the realtime socket: going
//! offline or online, switching networks, and the system's suspend and
//! resume.
//!
//! The network comes from the OS's address change notifications (Windows
//! NotifyAddrChange, a Linux netlink route socket, else a 5 s poll). After a
//! burst of changes settles (1 s), the usable addresses (not loopback, not
//! link-local) are compared with the last ones: none left is offline, some
//! back is online, other addresses while online is a switch to another
//! network; each is reported to the download manager's
//! `on_network_status_changed`, and coming online triggers the souvenir
//! worker. Sleep: Windows' suspend/resume notification, logind's
//! PrepareForSleep on Linux; suspend pauses the Epic playtime reports,
//! resume resumes them, reconnects the realtime socket now and reports the
//! network as back.

use std::net::IpAddr;
use std::sync::mpsc;
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

/// A burst of address changes settles before the addresses are read.
const SETTLE: Duration = Duration::from_secs(1);

static CHANGES: OnceLock<Mutex<mpsc::Sender<()>>> = OnceLock::new();

fn changed() {
    if let Some(sender) = CHANGES.get() {
        let _ = sender.lock().unwrap_or_else(|e| e.into_inner()).send(());
    }
}

/// The usable addresses, sorted.
fn usable_addresses() -> Vec<String> {
    let running = running_links();
    let mut addresses: Vec<String> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter(|iface| !iface.is_loopback())
        .filter(|iface| usable(&iface.ip()))
        .filter(|iface| running.as_ref().is_none_or(|r| r.contains(&iface.name)))
        .map(|iface| format!("{}={}", iface.name, iface.ip()))
        .collect();
    addresses.sort();
    addresses.dedup();
    addresses
}

/// The interfaces that are up and running (IFF_UP | IFF_RUNNING): unix
/// keeps the addresses of a link that went down. Windows drops a
/// disconnected adapter's DHCP addresses itself (None: no filter).
#[cfg(unix)]
fn running_links() -> Option<std::collections::HashSet<String>> {
    let mut links = std::collections::HashSet::new();
    let mut list: *mut libc::ifaddrs = std::ptr::null_mut();
    // SAFETY: getifaddrs fills a list freed below; names are C strings
    unsafe {
        if libc::getifaddrs(&mut list) != 0 {
            return None;
        }
        let mut entry = list;
        while !entry.is_null() {
            let flags = (*entry).ifa_flags;
            let wanted = (libc::IFF_UP | libc::IFF_RUNNING) as libc::c_uint;
            if flags & wanted == wanted && !(*entry).ifa_name.is_null() {
                let name = std::ffi::CStr::from_ptr((*entry).ifa_name);
                links.insert(name.to_string_lossy().into_owned());
            }
            entry = (*entry).ifa_next;
        }
        libc::freeifaddrs(list);
    }
    Some(links)
}

#[cfg(not(unix))]
fn running_links() -> Option<std::collections::HashSet<String>> {
    None
}

fn usable(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => !v4.is_loopback() && !v4.is_link_local() && !v4.is_unspecified(),
        IpAddr::V6(v6) => {
            !v6.is_loopback() && !v6.is_unspecified() && (v6.segments()[0] & 0xffc0) != 0xfe80
        }
    }
}

/// What a new address list means against the last one.
#[derive(Debug, PartialEq)]
enum Change {
    None,
    /// The status to report (a switch to another network reports online)
    Status {
        online: bool,
    },
}

fn compare(previous: &[String], current: &[String]) -> Change {
    let (was, is) = (!previous.is_empty(), !current.is_empty());
    if was != is {
        return Change::Status { online: is };
    }
    if is && previous != current {
        // still online, another network
        return Change::Status { online: true };
    }
    Change::None
}

/// The new status, to the downloads (and the souvenir worker when online).
fn report(online: bool) {
    log::info!("[network] status changed: online {online}");
    if let Some(manager) = super::downloads::manager() {
        manager.on_network_status_changed(online);
    }
    if online {
        hydra_core::souvenir_worker::trigger();
    }
}

/// The system is suspending.
fn on_suspend() {
    log::info!("[network] system suspending");
    super::epic_launch::suspend_playtime();
}

/// The system resumed.
fn on_resume() {
    log::info!("[network] system resumed");
    super::epic_launch::resume_playtime();
    super::realtime::reconnect_now();
    if let Some(manager) = super::downloads::manager() {
        manager.on_network_status_changed(true);
    }
}

/// Start watching.
pub fn init() {
    let (sender, receiver) = mpsc::channel();
    if CHANGES.set(Mutex::new(sender)).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("network-watch".into())
        .spawn(move || {
            let mut last = usable_addresses();
            while receiver.recv().is_ok() {
                while receiver.recv_timeout(SETTLE).is_ok() {}
                let current = usable_addresses();
                if let Change::Status { online } = compare(&last, &current) {
                    report(online);
                }
                last = current;
            }
        });
    if spawned.is_err() {
        return;
    }
    platform::watch_addresses();
    platform::watch_power();
}

#[cfg(windows)]
mod platform {
    use std::ffi::c_void;

    use windows_sys::Win32::NetworkManagement::IpHelper::NotifyAddrChange;
    use windows_sys::Win32::System::Power::{
        DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, PowerRegisterSuspendResumeNotification,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DEVICE_NOTIFY_CALLBACK, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND,
    };

    /// NotifyAddrChange without an OVERLAPPED blocks until an IPv4 address
    /// changes; IPv6 changes come with the interface's IPv4 ones.
    pub fn watch_addresses() {
        let _ = std::thread::Builder::new()
            .name("network-addr-change".into())
            .spawn(|| {
                loop {
                    // SAFETY: both arguments null: the synchronous form
                    let result =
                        unsafe { NotifyAddrChange(std::ptr::null_mut(), std::ptr::null()) };
                    if result != 0 {
                        log::warn!("[network] NotifyAddrChange failed ({result}); polling instead");
                        super::poll();
                        return;
                    }
                    super::changed();
                }
            });
    }

    unsafe extern "system" fn on_power(
        _context: *const c_void,
        kind: u32,
        _setting: *const c_void,
    ) -> u32 {
        match kind {
            PBT_APMSUSPEND => super::on_suspend(),
            PBT_APMRESUMEAUTOMATIC => {
                // off the system's callback thread
                let _ = std::thread::Builder::new()
                    .name("power-resume".into())
                    .spawn(super::on_resume);
            }
            _ => {}
        }
        0
    }

    /// The suspend/resume notification (PBT_APMSUSPEND,
    /// PBT_APMRESUMEAUTOMATIC).
    pub fn watch_power() {
        let parameters = Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS {
            Callback: Some(on_power),
            Context: std::ptr::null_mut(),
        }));
        let mut registration: *mut c_void = std::ptr::null_mut();
        // SAFETY: the parameters live for the whole process
        let result = unsafe {
            PowerRegisterSuspendResumeNotification(
                DEVICE_NOTIFY_CALLBACK,
                (parameters as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS).cast(),
                &mut registration,
            )
        };
        if result != 0 {
            log::warn!("[network] suspend/resume notifications unavailable ({result})");
        }
    }
}

#[cfg(target_os = "linux")]
mod platform {
    /// A NETLINK_ROUTE socket subscribed to link and address changes.
    pub fn watch_addresses() {
        let _ = std::thread::Builder::new()
            .name("network-netlink".into())
            .spawn(|| {
                // SAFETY: plain socket calls; the buffer outlives every recv
                unsafe {
                    let fd = libc::socket(
                        libc::AF_NETLINK,
                        libc::SOCK_RAW | libc::SOCK_CLOEXEC,
                        libc::NETLINK_ROUTE,
                    );
                    if fd < 0 {
                        log::warn!("[network] netlink unavailable; polling instead");
                        super::poll();
                        return;
                    }
                    let mut address: libc::sockaddr_nl = std::mem::zeroed();
                    address.nl_family = libc::AF_NETLINK as libc::sa_family_t;
                    address.nl_groups = (libc::RTMGRP_LINK
                        | libc::RTMGRP_IPV4_IFADDR
                        | libc::RTMGRP_IPV6_IFADDR) as u32;
                    if libc::bind(
                        fd,
                        (&address as *const libc::sockaddr_nl).cast(),
                        std::mem::size_of::<libc::sockaddr_nl>() as libc::socklen_t,
                    ) < 0
                    {
                        libc::close(fd);
                        log::warn!("[network] netlink bind failed; polling instead");
                        super::poll();
                        return;
                    }
                    let mut buffer = vec![0u8; 16 * 1024];
                    loop {
                        let read = libc::recv(fd, buffer.as_mut_ptr().cast(), buffer.len(), 0);
                        if read < 0 {
                            if std::io::Error::last_os_error().kind()
                                == std::io::ErrorKind::Interrupted
                            {
                                continue;
                            }
                            libc::close(fd);
                            super::poll();
                            return;
                        }
                        super::changed();
                    }
                }
            });
    }

    /// logind's PrepareForSleep(true) before a suspend, (false) after it.
    pub fn watch_power() {
        let _ = std::thread::Builder::new()
            .name("power-logind".into())
            .spawn(|| {
                if let Err(error) = listen() {
                    log::warn!("[network] logind sleep signals unavailable: {error}");
                }
            });
    }

    fn listen() -> zbus::Result<()> {
        let connection = zbus::blocking::Connection::system()?;
        let rule = zbus::MatchRule::builder()
            .msg_type(zbus::message::Type::Signal)
            .sender("org.freedesktop.login1")?
            .interface("org.freedesktop.login1.Manager")?
            .member("PrepareForSleep")?
            .build();
        let messages = zbus::blocking::MessageIterator::for_match_rule(rule, &connection, None)?;
        for message in messages {
            let Ok(message) = message else { continue };
            match message.body().deserialize::<bool>() {
                Ok(true) => super::on_suspend(),
                Ok(false) => super::on_resume(),
                Err(_) => {}
            }
        }
        Ok(())
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    pub fn watch_addresses() {
        let _ = std::thread::Builder::new()
            .name("network-poll".into())
            .spawn(super::poll);
    }

    pub fn watch_power() {}
}

/// The fallback: look at the addresses every 5 s.
#[allow(dead_code)]
fn poll() {
    loop {
        std::thread::sleep(Duration::from_secs(5));
        changed();
    }
}
