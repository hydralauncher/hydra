use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows_sys::Wdk::System::SystemInformation::{
    NtQuerySystemInformation, SystemProcessInformation,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, HANDLE, MAX_PATH, STATUS_INFO_LENGTH_MISMATCH, UNICODE_STRING,
};
use windows_sys::Win32::System::ProcessStatus::GetModuleFileNameExW;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows_sys::Win32::System::WindowsProgramming::SYSTEM_PROCESS_INFORMATION;

use crate::processes::ProcessInfo;

const FIRST_BUFFER_BYTES: u32 = 512 * 1024;
const BUFFER_MARGIN_BYTES: u32 = 64 * 1024;
const MAX_BUFFER_BYTES: u32 = 256 * 1024 * 1024;
const CREATE_TIME_OFFSET: usize = 24;
const UNREADABLE_RETRY: Duration = Duration::from_secs(60);
const STARTING: Duration = Duration::from_secs(60);
const FILETIME_UNITS_PER_SECOND: i64 = 10_000_000;
const UNIX_EPOCH_FILETIME: i64 = 116_444_736_000_000_000;
const SHORT_PATH_UNITS: usize = MAX_PATH as usize + 1;
const LONGEST_PATH_UNITS: usize = 32_768;
const IDLE_PROCESS_NAME: &str = "[System Process]";

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Id {
    pid: u32,
    parent_pid: u32,
    created: i64,
}

struct Process {
    id: Id,
    name: String,
    path: Option<String>,
    read_at: Instant,
}

impl Process {
    fn is_current(&self, now: Instant, started_before: i64) -> bool {
        self.path.as_deref().is_some_and(|path| !path.is_empty())
            || (self.id.created <= started_before
                && now.duration_since(self.read_at) < UNREADABLE_RETRY)
    }

    fn info(&self) -> ProcessInfo {
        ProcessInfo {
            pid: self.id.pid,
            parent_pid: (self.id.parent_pid != 0).then_some(self.id.parent_pid),
            name: self.name.clone(),
            exe: self.path.clone(),
            started_at: (self.id.created - UNIX_EPOCH_FILETIME).max(0) as u64
                / FILETIME_UNITS_PER_SECOND as u64,
            ..ProcessInfo::default()
        }
    }
}

#[derive(Default)]
struct State {
    buffer: Vec<u64>,
    processes: Vec<Process>,
    list: Arc<[ProcessInfo]>,
    taken: u64,
}

fn now_filetime() -> i64 {
    let since_epoch = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    UNIX_EPOCH_FILETIME + (since_epoch.as_nanos() / 100) as i64
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static TAKEN: Condvar = Condvar::new();

fn query(buffer: &mut Vec<u64>) -> bool {
    if buffer.is_empty() {
        *buffer = vec![0; FIRST_BUFFER_BYTES as usize / size_of::<u64>()];
    }
    loop {
        let bytes = size_of_val(buffer.as_slice()) as u32;
        let mut needed = 0;
        let status = unsafe {
            NtQuerySystemInformation(
                SystemProcessInformation,
                buffer.as_mut_ptr().cast(),
                bytes,
                &mut needed,
            )
        };
        if status >= 0 {
            return true;
        }
        if status != STATUS_INFO_LENGTH_MISMATCH || bytes >= MAX_BUFFER_BYTES {
            log::warn!("process list unavailable: {status:#x}");
            return false;
        }
        let larger = needed
            .max(bytes)
            .saturating_add(BUFFER_MARGIN_BYTES)
            .next_multiple_of(BUFFER_MARGIN_BYTES)
            .min(MAX_BUFFER_BYTES);
        *buffer = vec![0; larger as usize / size_of::<u64>()];
    }
}

fn text(value: &UNICODE_STRING) -> String {
    if value.Buffer.is_null() {
        return String::new();
    }
    let units = unsafe {
        std::slice::from_raw_parts(value.Buffer, usize::from(value.Length) / size_of::<u16>())
    };
    String::from_utf16_lossy(units)
}

fn entries(buffer: &[u64]) -> impl Iterator<Item = &SYSTEM_PROCESS_INFORMATION> {
    let bytes = size_of_val(buffer);
    let mut next = Some(0);
    std::iter::from_fn(move || {
        let offset: usize = next.take()?;
        if offset + size_of::<SYSTEM_PROCESS_INFORMATION>() > bytes {
            return None;
        }
        let entry = unsafe {
            &*buffer
                .as_ptr()
                .byte_add(offset)
                .cast::<SYSTEM_PROCESS_INFORMATION>()
        };
        if entry.NextEntryOffset != 0 {
            next = Some(offset + entry.NextEntryOffset as usize);
        }
        Some(entry)
    })
}

fn id_of(entry: &SYSTEM_PROCESS_INFORMATION) -> Id {
    Id {
        pid: entry.UniqueProcessId as usize as u32,
        parent_pid: entry.Reserved2 as usize as u32,
        created: entry.Reserved1[CREATE_TIME_OFFSET..]
            .first_chunk()
            .map_or(0, |bytes| i64::from_ne_bytes(*bytes)),
    }
}

fn open(pid: u32) -> Option<HANDLE> {
    [
        PROCESS_QUERY_INFORMATION | PROCESS_VM_READ,
        PROCESS_QUERY_LIMITED_INFORMATION,
    ]
    .into_iter()
    .map(|access| unsafe { OpenProcess(access, 0, pid) })
    .find(|handle| !handle.is_null())
}

fn read_executable(pid: u32) -> Option<String> {
    if pid == 0 {
        return None;
    }
    let handle = open(pid)?;
    let path = whole_path(|buffer| unsafe {
        GetModuleFileNameExW(
            handle,
            std::ptr::null_mut(),
            buffer.as_mut_ptr(),
            buffer.len() as u32,
        );
    });
    unsafe { CloseHandle(handle) };
    Some(path)
}

fn whole_path(read: impl Fn(&mut [u16])) -> String {
    let mut short = [0; SHORT_PATH_UNITS];
    read(&mut short);
    let path = until_null(&short);
    if path.len() + 1 < short.len() {
        return String::from_utf16_lossy(path);
    }
    let mut long = vec![0; LONGEST_PATH_UNITS];
    read(&mut long);
    String::from_utf16_lossy(until_null(&long))
}

fn until_null(units: &[u16]) -> &[u16] {
    let length = units.iter().position(|unit| *unit == 0);
    &units[..length.unwrap_or(units.len())]
}

impl State {
    fn refresh(&mut self) -> bool {
        if !query(&mut self.buffer) {
            return false;
        }
        let now = Instant::now();
        let started_before = now_filetime() - STARTING.as_secs() as i64 * FILETIME_UNITS_PER_SECOND;
        let ids = entries(&self.buffer).map(id_of);
        let mut is_changed = !ids.eq(self.processes.iter().map(|process| process.id));
        if is_changed {
            let mut known: HashMap<Id, Process> = self
                .processes
                .drain(..)
                .map(|process| (process.id, process))
                .collect();
            self.processes = entries(&self.buffer)
                .map(|entry| {
                    let id = id_of(entry);
                    known.remove(&id).unwrap_or_else(|| Process {
                        id,
                        name: if id.pid == 0 {
                            IDLE_PROCESS_NAME.to_string()
                        } else {
                            text(&entry.ImageName)
                        },
                        path: read_executable(id.pid),
                        read_at: now,
                    })
                })
                .collect();
        }
        for process in &mut self.processes {
            if process.read_at == now || process.is_current(now, started_before) {
                continue;
            }
            let path = read_executable(process.id.pid);
            is_changed |= path != process.path;
            process.path = path;
            process.read_at = now;
        }
        if is_changed {
            let mut list: Vec<ProcessInfo> = self.processes.iter().map(Process::info).collect();
            list.sort_by(|a, b| a.pid.cmp(&b.pid).then_with(|| a.name.cmp(&b.name)));
            self.list = list.into();
        }
        true
    }
}

pub fn shared_list() -> Arc<[ProcessInfo]> {
    let mut state = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let state = state.get_or_insert_default();
    if !state.refresh() {
        return Arc::default();
    }
    state.taken += 1;
    TAKEN.notify_all();
    state.list.clone()
}

pub fn next_shared_list(timeout: Duration) -> Arc<[ProcessInfo]> {
    let taken = |state: &Option<State>| state.as_ref().map(|state| state.taken);
    let state = STATE
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let before = taken(&state);
    let (state, wait) = TAKEN
        .wait_timeout_while(state, timeout, |state| taken(state) == before)
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    match &*state {
        Some(state) if !wait.timed_out() => state.list.clone(),
        _ => {
            drop(state);
            shared_list()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use crate::processes::{ProcessInfo, sysinfo_list};

    type Details = (Option<u32>, String, Option<String>, u64);

    fn by_pid(list: Vec<ProcessInfo>) -> HashMap<u32, Details> {
        list.into_iter()
            .map(|p| (p.pid, (p.parent_pid, p.name, p.exe, p.started_at)))
            .collect()
    }

    #[test]
    fn the_snapshot_agrees_with_sysinfo() {
        let before = by_pid(sysinfo_list());
        let mut first = by_pid(super::shared_list().to_vec());
        let mut cached = by_pid(super::shared_list().to_vec());
        let after = by_pid(sysinfo_list());
        let mut compared = 0;
        for (pid, expected) in before {
            if after.get(&pid) != Some(&expected) {
                continue;
            }
            // sysinfo has no start time for a process it can't open
            if expected.3 == 0 {
                first.entry(pid).and_modify(|details| details.3 = 0);
                cached.entry(pid).and_modify(|details| details.3 = 0);
            }
            assert_eq!(first.get(&pid), Some(&expected), "pid {pid}");
            assert_eq!(cached.get(&pid), Some(&expected), "pid {pid}");
            compared += 1;
        }
        assert!(compared > 10, "{compared}");
    }

    #[test]
    fn a_new_process_is_listed_with_its_path() {
        let before = super::shared_list();
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let during = super::shared_list();
        let found = by_pid(during.to_vec()).remove(&pid);
        child.kill().unwrap();
        child.wait().unwrap();
        drop(child);
        assert!(!std::sync::Arc::ptr_eq(&before, &during));
        let after = super::shared_list();
        assert!(!std::sync::Arc::ptr_eq(&during, &after));
        assert!(after.iter().all(|process| process.pid != pid));
        let (parent, name, exe, _) = found.unwrap();
        assert_eq!(parent, Some(std::process::id()));
        assert!(name.eq_ignore_ascii_case("ping.exe"));
        assert!(exe.unwrap().to_lowercase().ends_with("\\ping.exe"));
    }

    #[test]
    fn a_long_path_is_read_whole() {
        for length in [0, 3, 258, 259, 260, 261, 262, 5_000] {
            let path = "p".repeat(length);
            let read = super::whole_path(|buffer| {
                let copied = length.min(buffer.len() - 1);
                buffer[..copied].fill(u16::from(b'p'));
                buffer[copied] = 0;
            });
            assert_eq!(read, path, "{length}");
        }
    }

    #[test]
    fn the_next_list_is_a_new_one() {
        let timeout = std::time::Duration::from_secs(20);
        let waiting = std::thread::spawn(move || super::next_shared_list(timeout));
        let started = std::time::Instant::now();
        while !waiting.is_finished() {
            super::shared_list();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        assert!(started.elapsed() < timeout);
        assert!(!waiting.join().unwrap().is_empty());
        assert!(!super::next_shared_list(std::time::Duration::ZERO).is_empty());
    }

    #[test]
    #[ignore = "prints timings"]
    fn timings() {
        for (name, list) in [
            ("sysinfo", sysinfo_list as fn() -> Vec<ProcessInfo>),
            ("snapshot", || super::shared_list().to_vec()),
        ] {
            list();
            let started = std::time::Instant::now();
            for _ in 0..20 {
                list();
            }
            println!("{name}: {:?} each", started.elapsed() / 20);
        }
    }
}
