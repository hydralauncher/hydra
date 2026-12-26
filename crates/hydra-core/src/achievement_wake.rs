use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Mutex;

pub const EVENT_NAME: &str = r"Local\HydraNeoAchievementWake";

static RUNNING: Mutex<Option<HashSet<String>>> = Mutex::new(None);

pub fn set_running(keys: HashSet<String>) {
    *RUNNING.lock().unwrap_or_else(|e| e.into_inner()) = Some(keys);
}

pub fn is_running(key: &str) -> bool {
    RUNNING
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|keys| keys.contains(key))
}

pub fn is_any_running() -> bool {
    RUNNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .is_some_and(|keys| !keys.is_empty())
}

#[cfg(any(windows, target_os = "linux"))]
pub fn running_keys() -> HashSet<String> {
    RUNNING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .clone()
        .unwrap_or_default()
}

pub enum Wake {
    Timeout,
    Signaled,
    FolderChanged,
}

#[cfg(windows)]
mod platform {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
    use windows_sys::Win32::Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
        FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    };
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForMultipleObjects};

    use super::{EVENT_NAME, Wake};

    const MAX_FOLDERS: usize = 62;
    const SETTLE: Duration = Duration::from_millis(100);

    pub struct Waiter {
        event: HANDLE,
        folders: Vec<(PathBuf, HANDLE)>,
    }

    unsafe impl Send for Waiter {}

    impl Default for Waiter {
        fn default() -> Waiter {
            Waiter::new()
        }
    }

    impl Waiter {
        pub fn new() -> Waiter {
            let name: Vec<u16> = EVENT_NAME.encode_utf16().chain(Some(0)).collect();
            let event = unsafe { CreateEventW(std::ptr::null(), 0, 0, name.as_ptr()) };
            Waiter {
                event,
                folders: Vec::new(),
            }
        }

        pub fn watch_folders(&mut self, wanted: &[PathBuf]) {
            let wanted: Vec<&PathBuf> = wanted.iter().take(MAX_FOLDERS).collect();
            self.folders.retain(|(path, handle)| {
                let keep = wanted.contains(&path);
                if !keep {
                    unsafe { FindCloseChangeNotification(*handle) };
                }
                keep
            });
            for path in wanted {
                if self.folders.iter().any(|(known, _)| known == path) {
                    continue;
                }
                if let Some(handle) = open(path) {
                    self.folders.push((path.clone(), handle));
                }
            }
        }

        pub fn wait(&mut self, timeout: Duration) -> Wake {
            let mut handles: Vec<HANDLE> = Vec::with_capacity(self.folders.len() + 1);
            if !self.event.is_null() {
                handles.push(self.event);
            }
            handles.extend(self.folders.iter().map(|(_, handle)| *handle));
            if handles.is_empty() {
                std::thread::sleep(timeout);
                return Wake::Timeout;
            }
            let milliseconds = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX);
            let result = unsafe {
                WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, milliseconds)
            };
            if result == WAIT_TIMEOUT {
                return Wake::Timeout;
            }
            let index = result as usize;
            if index >= handles.len() {
                std::thread::sleep(timeout);
                return Wake::Timeout;
            }
            if handles[index] == self.event {
                return Wake::Signaled;
            }
            std::thread::sleep(SETTLE);
            self.rearm();
            Wake::FolderChanged
        }

        fn rearm(&mut self) {
            for (_, handle) in &self.folders {
                loop {
                    let signaled =
                        unsafe { WaitForMultipleObjects(1, handle, 0, 0) } != WAIT_TIMEOUT;
                    if !signaled || unsafe { FindNextChangeNotification(*handle) } == 0 {
                        break;
                    }
                }
            }
        }
    }

    impl Drop for Waiter {
        fn drop(&mut self) {
            for (_, handle) in self.folders.drain(..) {
                unsafe { FindCloseChangeNotification(handle) };
            }
            if !self.event.is_null() {
                unsafe { CloseHandle(self.event) };
            }
        }
    }

    fn open(path: &Path) -> Option<HANDLE> {
        let wide: Vec<u16> = path
            .as_os_str()
            .to_string_lossy()
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let handle = unsafe {
            FindFirstChangeNotificationW(
                wide.as_ptr(),
                0,
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_SIZE,
            )
        };
        (handle != INVALID_HANDLE_VALUE && !handle.is_null()).then_some(handle)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::os::fd::AsRawFd;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use inotify::{Inotify, WatchDescriptor, WatchMask};

    use super::Wake;

    const SETTLE: Duration = Duration::from_millis(100);

    pub struct Waiter {
        inotify: Option<Inotify>,
        folders: Vec<(PathBuf, WatchDescriptor)>,
        buffer: Vec<u8>,
    }

    impl Default for Waiter {
        fn default() -> Waiter {
            Waiter::new()
        }
    }

    impl Waiter {
        pub fn new() -> Waiter {
            Waiter {
                inotify: Inotify::init().ok(),
                folders: Vec::new(),
                buffer: vec![0; 4096],
            }
        }

        pub fn watch_folders(&mut self, wanted: &[PathBuf]) {
            let Some(inotify) = &mut self.inotify else {
                return;
            };
            let mut watches = inotify.watches();
            self.folders.retain(|(path, descriptor)| {
                let keep = wanted.contains(path);
                if !keep {
                    let _ = watches.remove(descriptor.clone());
                }
                keep
            });
            let mask = WatchMask::CLOSE_WRITE
                | WatchMask::MOVED_TO
                | WatchMask::CREATE
                | WatchMask::DELETE;
            for path in wanted {
                if self.folders.iter().any(|(known, _)| known == path) {
                    continue;
                }
                if let Ok(descriptor) = watches.add(path, mask) {
                    self.folders.push((path.clone(), descriptor));
                }
            }
        }

        pub fn wait(&mut self, timeout: Duration) -> Wake {
            let Some(inotify) = &mut self.inotify else {
                std::thread::sleep(timeout);
                return Wake::Timeout;
            };
            if self.folders.is_empty() {
                std::thread::sleep(timeout);
                return Wake::Timeout;
            }
            let started = Instant::now();
            let mut poll = libc::pollfd {
                fd: inotify.as_raw_fd(),
                events: libc::POLLIN,
                revents: 0,
            };
            let milliseconds = i32::try_from(timeout.as_millis()).unwrap_or(i32::MAX);
            let ready = unsafe { libc::poll(&mut poll, 1, milliseconds) };
            if ready < 0 {
                std::thread::sleep(timeout.saturating_sub(started.elapsed()));
                return Wake::Timeout;
            }
            if ready == 0 {
                return Wake::Timeout;
            }
            std::thread::sleep(SETTLE);
            while inotify
                .read_events(&mut self.buffer)
                .is_ok_and(|mut events| events.next().is_some())
            {}
            Wake::FolderChanged
        }
    }
}

#[cfg(not(any(windows, target_os = "linux")))]
mod platform {
    use std::path::PathBuf;
    use std::time::Duration;

    use super::Wake;

    pub struct Waiter;

    impl Default for Waiter {
        fn default() -> Waiter {
            Waiter::new()
        }
    }

    impl Waiter {
        pub fn new() -> Waiter {
            Waiter
        }

        pub fn watch_folders(&mut self, _wanted: &[PathBuf]) {}

        pub fn wait(&mut self, timeout: Duration) -> Wake {
            std::thread::sleep(timeout);
            Wake::Timeout
        }
    }
}

pub use platform::Waiter;

pub fn folders_of(paths: impl IntoIterator<Item = PathBuf>) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    for path in paths {
        let Some(folder) = path.parent().map(PathBuf::from) else {
            continue;
        };
        if folder.is_dir() && !folders.contains(&folder) {
            folders.push(folder);
        }
    }
    folders
}
