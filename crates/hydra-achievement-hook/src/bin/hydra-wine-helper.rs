#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {}

#[cfg(windows)]
fn main() {
    std::process::exit(helper::run());
}

#[cfg(windows)]
mod helper {
    use std::collections::HashSet;
    use std::ffi::c_void;
    use std::io::Write;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
    use windows::Win32::System::Diagnostics::Debug::WriteProcessMemory;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::Environment::GetCommandLineW;
    use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAllocEx};
    use windows::Win32::System::Threading::{
        CREATE_NO_WINDOW, CreateProcessW, CreateRemoteThread, GetExitCodeProcess, GetProcessId,
        LPTHREAD_START_ROUTINE, OpenProcess, PROCESS_CREATE_THREAD, PROCESS_CREATION_FLAGS,
        PROCESS_INFORMATION, PROCESS_NAME_WIN32, PROCESS_QUERY_INFORMATION,
        PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_OPERATION, PROCESS_VM_READ, PROCESS_VM_WRITE,
        QueryFullProcessImageNameW, STARTUPINFOW, TerminateProcess, WaitForSingleObject,
    };
    use windows::core::{PCWSTR, PWSTR, s, w};

    const GAME_VARIABLE: &str = "HYDRA_HELPER_GAME";
    const HOOK_VARIABLE: &str = "HYDRA_HELPER_HOOK";
    const TARGETS_VARIABLE: &str = "HYDRA_HELPER_TARGETS";
    const SERVER_VARIABLE: &str = "HYDRA_HELPER_SERVER";
    const ROOT_VARIABLE: &str = "HYDRA_HELPER_ROOT";
    const WINE_DRIVE: &str = "/drive_c/";
    const IMAGE_PATH_UNITS: usize = 1024;
    const POLL: Duration = Duration::from_secs(1);
    const SETTLE: Duration = Duration::from_secs(2);
    const INJECT_DELAY: Duration = Duration::from_secs(5);
    const LAUNCHER_GRACE: Duration = Duration::from_secs(90);
    const SERVER_START_DELAY: Duration = Duration::from_millis(300);
    const LOAD_TIMEOUT_MS: u32 = 30_000;

    struct Process {
        handle: HANDLE,
    }

    impl Drop for Process {
        fn drop(&mut self) {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }

    struct Scope {
        roots: Vec<String>,
        family: HashSet<u32>,
    }

    impl Scope {
        fn adopt(&mut self, processes: &[(u32, u32, String)]) {
            loop {
                let before = self.family.len();
                for (pid, parent, _) in processes {
                    if self.family.contains(parent) {
                        self.family.insert(*pid);
                    }
                }
                if self.family.len() == before {
                    break;
                }
            }
        }

        fn owns(&self, pid: u32) -> bool {
            self.family.contains(&pid)
                || (!self.roots.is_empty()
                    && image_path(pid).is_some_and(|path| {
                        self.roots
                            .iter()
                            .any(|root| path == *root || path.starts_with(&format!("{root}\\")))
                    }))
        }
    }

    fn root_forms(path: &str) -> Vec<String> {
        let mut forms = vec![folded(&windows_path(path))];
        let lowered = path.to_ascii_lowercase();
        if let Some(at) = lowered.find(WINE_DRIVE) {
            forms.push(folded(&format!("C:\\{}", &path[at + WINE_DRIVE.len()..])));
        }
        forms
    }

    fn folded(path: &str) -> String {
        path.replace('/', "\\")
            .to_ascii_lowercase()
            .trim_end_matches('\\')
            .to_string()
    }

    fn image_path(pid: u32) -> Option<String> {
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }.ok()?;
        let process = Process { handle: process };
        let mut buffer = vec![0u16; IMAGE_PATH_UNITS];
        let mut length = buffer.len() as u32;
        unsafe {
            QueryFullProcessImageNameW(
                process.handle,
                PROCESS_NAME_WIN32,
                PWSTR(buffer.as_mut_ptr()),
                &mut length,
            )
        }
        .ok()?;
        Some(folded(&String::from_utf16_lossy(
            &buffer[..length as usize],
        )))
    }

    impl Process {
        fn running(&self) -> bool {
            let state = unsafe { WaitForSingleObject(self.handle, 0) };
            state != WAIT_OBJECT_0
        }

        fn exit_code(&self) -> i32 {
            let mut code = 0u32;
            unsafe {
                let _ = GetExitCodeProcess(self.handle, &mut code);
            }
            code as i32
        }
    }

    pub(super) fn run() -> i32 {
        let Some(game) = std::env::var(GAME_VARIABLE)
            .ok()
            .map(|path| windows_path(&path))
        else {
            log("No game to start");
            return 1;
        };
        let hook = std::env::var(HOOK_VARIABLE)
            .ok()
            .map(|path| windows_path(&path));
        let targets: Vec<String> = std::env::var(TARGETS_VARIABLE)
            .unwrap_or_default()
            .split(',')
            .map(|name| name.trim().to_ascii_lowercase())
            .filter(|name| !name.is_empty())
            .collect();
        let server = std::env::var(SERVER_VARIABLE)
            .ok()
            .map(|path| windows_path(&path))
            .and_then(|path| start(&path, "", CREATE_NO_WINDOW));
        if server.is_some() {
            log("Started the UniverseLAN server");
            std::thread::sleep(SERVER_START_DELAY);
        }
        let Some(child) = start(&game, &forwarded_arguments(), PROCESS_CREATION_FLAGS(0)) else {
            log(&format!("Could not start {game}"));
            stop(server);
            return 1;
        };
        log(&format!("Started {game}"));
        let mut scope = Scope {
            roots: std::env::var(ROOT_VARIABLE)
                .map(|path| root_forms(&path))
                .unwrap_or_default(),
            family: HashSet::from([unsafe { GetProcessId(child.handle) }]),
        };
        let hooking = hook.as_ref().filter(|_| !targets.is_empty());
        let started = Instant::now();
        let mut child_ended: Option<Instant> = None;
        let mut seen: HashSet<u32> = HashSet::new();
        let mut ever_seen = false;
        loop {
            let running = match hooking {
                Some(library) => watch_targets(library, &targets, &mut scope, &mut seen),
                None => 0,
            };
            ever_seen |= running > 0;
            if child_ended.is_none() && !child.running() {
                child_ended = Some(Instant::now());
            }
            if let Some(ended) = child_ended {
                let waiting_for_launcher =
                    hooking.is_some() && !ever_seen && ended.elapsed() < LAUNCHER_GRACE;
                if running == 0 && !waiting_for_launcher {
                    break;
                }
            }
            if started.elapsed() < SETTLE {
                std::thread::sleep(SETTLE - started.elapsed());
            } else {
                std::thread::sleep(POLL);
            }
        }
        let code = child.exit_code();
        stop(server);
        code
    }

    fn stop(server: Option<Process>) {
        if let Some(server) = server {
            unsafe {
                let _ = TerminateProcess(server.handle, 0);
            }
            log("Stopped the UniverseLAN server");
        }
    }

    fn windows_path(path: &str) -> String {
        if path.starts_with('/') {
            format!("Z:{}", path.replace('/', "\\"))
        } else {
            path.to_string()
        }
    }

    fn forwarded_arguments() -> String {
        let line = unsafe { GetCommandLineW().to_string() }.unwrap_or_default();
        let rest = match line.strip_prefix('"') {
            Some(quoted) => quoted.find('"').map(|end| &quoted[end + 1..]).unwrap_or(""),
            None => line.find(' ').map(|end| &line[end..]).unwrap_or(""),
        };
        rest.trim_start().to_string()
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    fn start(executable: &str, arguments: &str, flags: PROCESS_CREATION_FLAGS) -> Option<Process> {
        let folder = Path::new(executable)
            .parent()
            .map(|folder| folder.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut line = wide(&if arguments.is_empty() {
            format!("\"{executable}\"")
        } else {
            format!("\"{executable}\" {arguments}")
        });
        let application = wide(executable);
        let folder = wide(&folder);
        let startup = STARTUPINFOW {
            cb: std::mem::size_of::<STARTUPINFOW>() as u32,
            ..Default::default()
        };
        let mut information = PROCESS_INFORMATION::default();
        let created = unsafe {
            CreateProcessW(
                PCWSTR(application.as_ptr()),
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                flags,
                None,
                PCWSTR(folder.as_ptr()),
                &startup,
                &mut information,
            )
        };
        if created.is_err() {
            return None;
        }
        unsafe {
            let _ = CloseHandle(information.hThread);
        }
        Some(Process {
            handle: information.hProcess,
        })
    }

    fn watch_targets(
        library: &str,
        targets: &[String],
        scope: &mut Scope,
        seen: &mut HashSet<u32>,
    ) -> usize {
        let processes = processes();
        scope.adopt(&processes);
        let running: Vec<u32> = processes
            .iter()
            .filter(|(_, _, name)| targets.contains(name))
            .map(|(pid, _, _)| *pid)
            .filter(|pid| scope.owns(*pid))
            .collect();
        seen.retain(|pid| running.contains(pid));
        for pid in &running {
            if seen.insert(*pid) {
                std::thread::sleep(INJECT_DELAY);
                match inject(*pid, library) {
                    Ok(()) => log(&format!("Loaded the achievement hook into {pid}")),
                    Err(error) => log(&format!(
                        "Could not load the achievement hook into {pid}: {error}"
                    )),
                }
            }
        }
        running.len()
    }

    fn processes() -> Vec<(u32, u32, String)> {
        let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut more = unsafe { Process32FirstW(snapshot, &mut entry) }.is_ok();
        while more {
            let length = entry
                .szExeFile
                .iter()
                .position(|unit| *unit == 0)
                .unwrap_or(entry.szExeFile.len());
            let name = String::from_utf16_lossy(&entry.szExeFile[..length]).to_ascii_lowercase();
            found.push((entry.th32ProcessID, entry.th32ParentProcessID, name));
            more = unsafe { Process32NextW(snapshot, &mut entry) }.is_ok();
        }
        unsafe {
            let _ = CloseHandle(snapshot);
        }
        found
    }

    fn inject(pid: u32, library: &str) -> Result<(), String> {
        let access = PROCESS_CREATE_THREAD
            | PROCESS_QUERY_INFORMATION
            | PROCESS_VM_OPERATION
            | PROCESS_VM_READ
            | PROCESS_VM_WRITE;
        let process = unsafe { OpenProcess(access, false, pid) }.map_err(|e| e.to_string())?;
        let process = Process { handle: process };
        let path = wide(library);
        let bytes = path.len() * 2;
        let remote = unsafe {
            VirtualAllocEx(
                process.handle,
                None,
                bytes,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            )
        };
        if remote.is_null() {
            return Err("no memory for the library path".into());
        }
        unsafe {
            WriteProcessMemory(
                process.handle,
                remote,
                path.as_ptr().cast::<c_void>(),
                bytes,
                None,
            )
        }
        .map_err(|e| e.to_string())?;
        let kernel = unsafe { GetModuleHandleW(w!("kernel32.dll")) }.map_err(|e| e.to_string())?;
        let load = unsafe { GetProcAddress(kernel, s!("LoadLibraryW")) }
            .ok_or("LoadLibraryW not found")?;
        let routine: LPTHREAD_START_ROUTINE = Some(unsafe {
            std::mem::transmute::<
                unsafe extern "system" fn() -> isize,
                unsafe extern "system" fn(*mut c_void) -> u32,
            >(load)
        });
        let thread =
            unsafe { CreateRemoteThread(process.handle, None, 0, routine, Some(remote), 0, None) }
                .map_err(|e| e.to_string())?;
        unsafe {
            WaitForSingleObject(thread, LOAD_TIMEOUT_MS);
            let _ = CloseHandle(thread);
        }
        Ok(())
    }

    const MAX_LOG_BYTES: u64 = 512 * 1024;
    const LOG_FILE: &str = "achievement-hook-helper.txt";
    const OLD_LOG_FILE: &str = "achievement-hook-helper.old.txt";

    fn logs_folder() -> Option<PathBuf> {
        let folder = match std::env::var("HYDRA_HOOK_LOGS")
            .ok()
            .filter(|named| !named.trim().is_empty())
        {
            Some(named) => PathBuf::from(windows_path(named.trim())),
            None => std::env::var_os("HYDRA_USER_DATA")
                .map(PathBuf::from)
                .or_else(|| {
                    std::env::var_os("APPDATA")
                        .map(|folder| PathBuf::from(folder).join("hydralauncher-native"))
                })?
                .join("logs"),
        };
        std::fs::create_dir_all(&folder).ok()?;
        Some(folder)
    }

    fn log(message: &str) {
        let Some(folder) = logs_folder() else {
            return;
        };
        let path = folder.join(LOG_FILE);
        if std::fs::metadata(&path).is_ok_and(|meta| meta.len() > MAX_LOG_BYTES) {
            let _ = std::fs::rename(&path, folder.join(OLD_LOG_FILE));
        }
        let seconds = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs())
            .unwrap_or(0);
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "[{seconds}] {message}");
        }
    }
}
