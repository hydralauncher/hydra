//! Numbers about a running game that the system keeps anyway: the time and
//! memory of its processes, the Mac's processor load, swap, memory pressure
//! and heat. Nothing here stops, opens or reads into a process.

use std::collections::{HashMap, HashSet};
use std::ffi::{CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::super::processes::{self, WineProcess};
use super::super::steam;
use super::gpu;
use crate::processes::ProcessInfo;

#[derive(Default)]
#[repr(C)]
struct Timebase {
    numerator: u32,
    denominator: u32,
}

unsafe extern "C" {
    fn mach_timebase_info(base: *mut Timebase) -> c_int;
    fn notify_register_check(name: *const c_char, token: *mut c_int) -> u32;
    fn notify_get_state(token: c_int, state: *mut u64) -> u32;
}

/// What a process of the prefix is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Game,
    /// Another program in the prefix: a shop's launcher, a crash reporter.
    Launcher,
    Steam,
    /// Wine's own programs and its server.
    Wine,
}

pub const GROUPS: [Group; 4] = [Group::Game, Group::Launcher, Group::Steam, Group::Wine];

/// Totals of one process since it started.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub started: u64,
    pub cpu_ns: u64,
    /// What macOS counts as the process's memory (Activity Monitor's number).
    pub memory: u64,
    pub read: u64,
    pub written: u64,
    pub pages_in: u64,
}

fn nanoseconds(ticks: u64) -> u64 {
    static BASE: std::sync::OnceLock<(u64, u64)> = std::sync::OnceLock::new();
    let (numerator, denominator) = *BASE.get_or_init(|| {
        let mut base = Timebase::default();
        // SAFETY: fills the struct it gets.
        unsafe { mach_timebase_info(&mut base) };
        (
            u64::from(base.numerator.max(1)),
            u64::from(base.denominator.max(1)),
        )
    });
    (u128::from(ticks) * u128::from(numerator) / u128::from(denominator)) as u64
}

pub fn usage(pid: u32) -> Option<Usage> {
    // SAFETY: the kernel fills a struct of this version, which is all numbers.
    let info = unsafe {
        let mut info: libc::rusage_info_v4 = std::mem::zeroed();
        let buffer: *mut libc::rusage_info_v4 = &mut info;
        if libc::proc_pid_rusage(pid as c_int, libc::RUSAGE_INFO_V4, buffer.cast()) != 0 {
            return None;
        }
        info
    };
    Some(Usage {
        started: info.ri_proc_start_abstime,
        cpu_ns: nanoseconds(info.ri_user_time + info.ri_system_time),
        memory: info.ri_phys_footprint,
        read: info.ri_diskio_bytesread,
        written: info.ri_diskio_byteswritten,
        pages_in: info.ri_pageins,
    })
}

fn all_pids() -> HashSet<u32> {
    // SAFETY: the first call only counts, the second writes at most the
    // buffer's size.
    unsafe {
        let count = libc::proc_listallpids(std::ptr::null_mut(), 0);
        let mut pids = vec![0 as c_int; usize::try_from(count).unwrap_or(0) + 64];
        let size = (pids.len() * size_of::<c_int>()) as c_int;
        let found = libc::proc_listallpids(pids.as_mut_ptr().cast(), size);
        pids.truncate(usize::try_from(found).unwrap_or(0));
        pids.iter()
            .filter_map(|pid| u32::try_from(*pid).ok())
            .filter(|pid| *pid > 0)
            .collect()
    }
}

fn path_of(pid: u32) -> Option<String> {
    let mut buffer = vec![0_u8; 4096];
    // SAFETY: writes at most the buffer's size.
    let length = unsafe {
        libc::proc_pidpath(
            pid as c_int,
            buffer.as_mut_ptr().cast::<c_void>(),
            buffer.len() as u32,
        )
    };
    buffer.truncate(usize::try_from(length).ok().filter(|n| *n > 0)?);
    Some(String::from_utf8_lossy(&buffer).into_owned())
}

fn cwd_of(pid: u32) -> Option<String> {
    // SAFETY: the kernel fills the struct; its path ends with a zero.
    unsafe {
        let mut info: libc::proc_vnodepathinfo = std::mem::zeroed();
        let size = size_of::<libc::proc_vnodepathinfo>() as c_int;
        let pointer: *mut libc::proc_vnodepathinfo = &mut info;
        let written = libc::proc_pidinfo(
            pid as c_int,
            libc::PROC_PIDVNODEPATHINFO,
            0,
            pointer.cast(),
            size,
        );
        if written != size {
            return None;
        }
        let path = info.pvi_cdir.vip_path.as_ptr().cast::<c_char>();
        Some(
            std::ffi::CStr::from_ptr(path)
                .to_string_lossy()
                .into_owned(),
        )
    }
}

fn is_wine(path: &str) -> bool {
    path.rsplit('/')
        .next()
        .is_some_and(|name| name.starts_with("wine"))
}

fn describe(pid: u32, exe: String) -> ProcessInfo {
    let mut info = ProcessInfo {
        pid,
        name: exe.rsplit('/').next().unwrap_or_default().to_string(),
        exe: Some(exe),
        cwd: cwd_of(pid),
        ..ProcessInfo::default()
    };
    processes::inspect(&mut info);
    info
}

/// What tells the game's own processes from the others.
#[derive(Clone, Debug, Default)]
pub struct Game {
    pub prefix: PathBuf,
    pub programs: Vec<PathBuf>,
    /// None when more than the game is in its folder.
    pub folder: Option<PathBuf>,
}

/// A process of the prefix.
#[derive(Clone, Debug)]
pub struct Member {
    pub pid: u32,
    pub group: Group,
    /// The file name of its program.
    pub name: String,
    first: Usage,
    pub last: Usage,
    pub most_memory: u64,
}

impl Member {
    pub fn cpu_ns(&self) -> u64 {
        self.last.cpu_ns.saturating_sub(self.first.cpu_ns)
    }

    pub fn read(&self) -> u64 {
        self.last.read.saturating_sub(self.first.read)
    }
}

/// How often a new process of Wine's is looked at again: at first it still
/// has the loader's name instead of its program's.
const LOOKS: u32 = 5;

/// Follows the processes of one prefix. A look at the whole list only asks
/// for the numbers of processes; each new one is looked at once more.
#[derive(Default)]
pub struct Tracker {
    game: Game,
    /// The processes known so far, those of others as None.
    seen: HashMap<u32, Option<u32>>,
    pub members: HashMap<u32, Member>,
    pub ended: Vec<Member>,
}

/// Sums of a group since the last look.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub processes: u32,
    pub cpu_ns: u64,
    pub memory: u64,
    pub read: u64,
    pub written: u64,
    pub pages_in: u64,
}

impl Tracker {
    pub fn new(game: Game) -> Tracker {
        Tracker {
            game,
            ..Tracker::default()
        }
    }

    fn group(&self, info: &ProcessInfo) -> Option<Group> {
        let list = [info.clone()];
        if processes::server_of(&list, &self.game.prefix).is_some() {
            return Some(Group::Wine);
        }
        let found = processes::in_prefix(&list, &self.game.prefix);
        let process: &WineProcess = found.first()?;
        let programs = &self.game.programs;
        let folder = self.game.folder.as_deref();
        Some(if steam::is_client(process) {
            Group::Steam
        } else if !processes::of_game(&found, programs, folder, &[]).is_empty() {
            Group::Game
        } else if process.system {
            Group::Wine
        } else {
            Group::Launcher
        })
    }

    /// Looks for new processes, and at the numbers of the known ones.
    pub fn look(&mut self) -> HashMap<Group, Load> {
        let pids = all_pids();
        self.seen.retain(|pid, _| pids.contains(pid));
        for pid in pids {
            let looks = match self.seen.get(&pid) {
                None => 0,
                Some(Some(looks)) if *looks < LOOKS => *looks,
                Some(_) => continue,
            };
            let Some(path) = path_of(pid).filter(|path| is_wine(path)) else {
                self.seen.insert(pid, None);
                continue;
            };
            self.seen.insert(pid, Some(looks + 1));
            let info = describe(pid, path);
            let Some(group) = self.group(&info) else {
                continue;
            };
            let name = info
                .pe_executable_path
                .as_deref()
                .and_then(|path| path.rsplit(['/', '\\']).next())
                .unwrap_or(&info.name)
                .to_string();
            if let Some(member) = self.members.get_mut(&pid) {
                (member.group, member.name) = (group, name);
            } else if let Some(now) = usage(pid) {
                // all it did so far belongs to this run
                let first = Usage {
                    started: now.started,
                    ..Usage::default()
                };
                self.members.insert(
                    pid,
                    Member {
                        pid,
                        group,
                        name,
                        first,
                        last: first,
                        most_memory: 0,
                    },
                );
            }
        }
        self.measure()
    }

    fn measure(&mut self) -> HashMap<Group, Load> {
        let mut loads: HashMap<Group, Load> = HashMap::new();
        let mut gone = Vec::new();
        for (pid, member) in &mut self.members {
            let Some(now) = usage(*pid).filter(|now| now.started == member.first.started) else {
                gone.push(*pid);
                continue;
            };
            let load = loads.entry(member.group).or_default();
            load.processes += 1;
            load.memory += now.memory;
            load.cpu_ns += now.cpu_ns.saturating_sub(member.last.cpu_ns);
            load.read += now.read.saturating_sub(member.last.read);
            load.written += now.written.saturating_sub(member.last.written);
            load.pages_in += now.pages_in.saturating_sub(member.last.pages_in);
            member.last = now;
            member.most_memory = member.most_memory.max(now.memory);
        }
        for pid in gone {
            self.seen.remove(&pid);
            self.ended.extend(self.members.remove(&pid));
        }
        loads
    }

    /// Whether a program that isn't Wine's or Steam's runs.
    pub fn is_playing(&self) -> bool {
        self.members
            .values()
            .any(|m| matches!(m.group, Group::Game | Group::Launcher))
    }

    /// Whether the process belongs to this run.
    pub fn runs(&self, pid: u32) -> bool {
        self.members.values().any(|member| member.pid == pid)
    }

    /// Everything that ran, now or before.
    pub fn everyone(&self) -> impl Iterator<Item = &Member> {
        self.ended.iter().chain(self.members.values())
    }
}

fn sysctl<T: Default>(name: &str) -> Option<T> {
    let name = CString::new(name).ok()?;
    let mut value = T::default();
    let mut size = size_of::<T>();
    let pointer: *mut T = &mut value;
    // SAFETY: only used with numbers and structs of numbers; the kernel
    // writes at most `size` bytes.
    let result = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            pointer.cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    (result == 0 && size == size_of::<T>()).then_some(value)
}

pub fn sysctl_number(name: &str) -> Option<u64> {
    sysctl::<u64>(name).or_else(|| sysctl::<u32>(name).map(u64::from))
}

pub fn sysctl_text(name: &str) -> Option<String> {
    let name = CString::new(name).ok()?;
    let mut buffer = vec![0_u8; 256];
    let mut size = buffer.len();
    // SAFETY: writes at most `size` bytes.
    let result = unsafe {
        libc::sysctlbyname(
            name.as_ptr(),
            buffer.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
            0,
        )
    };
    buffer.truncate(size);
    let text = String::from_utf8_lossy(&buffer);
    let text = text.trim_end_matches('\0').trim().to_string();
    (result == 0 && !text.is_empty()).then_some(text)
}

#[derive(Default)]
#[repr(C)]
struct Swap {
    total: u64,
    available: u64,
    used: u64,
    page_size: u32,
    encrypted: u32,
}

/// The whole Mac at one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct System {
    /// The processor's work since the last look, of 100 for all of its cores.
    pub cpu_percent: Option<f64>,
    pub swap_used: Option<u64>,
    /// 1 normal, 2 warning, 4 critical.
    pub memory_pressure: Option<u64>,
    /// 0 nominal, 1 moderate, 2 heavy, 3 trapping, 4 sleeping.
    pub thermal: Option<u64>,
    /// How busy the GPU is, of 100.
    pub gpu_percent: Option<f64>,
    /// Memory that the GPU uses now, of all programs.
    pub gpu_memory: Option<u64>,
    /// Memory that holds compressed memory.
    pub compressed: Option<u64>,
    /// Bytes since the last look.
    pub swapped_in: Option<u64>,
    pub swapped_out: Option<u64>,
}

pub struct SystemMeter {
    ticks: Option<[u32; 4]>,
    pages: Option<Pages>,
    gpu: gpu::Gpu,
    thermal: Option<c_int>,
}

impl SystemMeter {
    pub fn new() -> SystemMeter {
        let mut token = 0;
        // SAFETY: a name that ends with a zero, and a place for the token.
        let status = unsafe {
            notify_register_check(
                c"com.apple.system.thermalpressurelevel".as_ptr(),
                &mut token,
            )
        };
        SystemMeter {
            ticks: cpu_ticks(),
            pages: pages(),
            gpu: gpu::Gpu::find(),
            thermal: (status == 0).then_some(token),
        }
    }

    pub fn look(&mut self) -> System {
        let ticks = cpu_ticks();
        let cpu_percent = self.ticks.zip(ticks).and_then(|(before, now)| {
            let passed: Vec<f64> = (0..4)
                .map(|i| f64::from(now[i].wrapping_sub(before[i])))
                .collect();
            let all: f64 = passed.iter().sum();
            // the third is the idle time
            (all > 0.0).then(|| 100.0 * (all - passed[2]) / all)
        });
        self.ticks = ticks;
        let thermal = self.thermal.and_then(|token| {
            let mut state = 0;
            // SAFETY: a token of this process, and a place for the number.
            (unsafe { notify_get_state(token, &mut state) } == 0).then_some(state)
        });
        let (before, pages) = (self.pages, pages());
        self.pages = pages;
        let since = |of: fn(&Pages) -> u64| {
            before
                .zip(pages)
                .map(|(before, now)| of(&now).saturating_sub(of(&before)))
        };
        let (gpu_percent, gpu_memory) = self.gpu.look();
        System {
            gpu_percent,
            gpu_memory,
            compressed: pages.map(|pages| pages.compressed),
            swapped_in: since(|pages| pages.swapped_in),
            swapped_out: since(|pages| pages.swapped_out),
            cpu_percent,
            swap_used: sysctl::<Swap>("vm.swapusage").map(|swap| swap.used),
            memory_pressure: sysctl_number("kern.memorystatus_vm_pressure_level"),
            thermal,
        }
    }
}

/// In bytes; the last two since the Mac started.
#[derive(Clone, Copy, Debug)]
struct Pages {
    compressed: u64,
    swapped_in: u64,
    swapped_out: u64,
}

fn pages() -> Option<Pages> {
    // SAFETY: the kernel fills at most the struct's size, which it is told.
    let (memory, size) = unsafe {
        let mut memory: libc::vm_statistics64 = std::mem::zeroed();
        let mut count = libc::HOST_VM_INFO64_COUNT;
        let pointer: *mut libc::vm_statistics64 = &mut memory;
        let result =
            libc::host_statistics64(host(), libc::HOST_VM_INFO64, pointer.cast(), &mut count);
        if result != 0 {
            return None;
        }
        (memory, libc::sysconf(libc::_SC_PAGESIZE))
    };
    let size = u64::try_from(size).ok()?;
    Some(Pages {
        compressed: u64::from(memory.compressor_page_count) * size,
        swapped_in: memory.swapins * size,
        swapped_out: memory.swapouts * size,
    })
}

fn host() -> libc::mach_port_t {
    static HOST: std::sync::OnceLock<libc::mach_port_t> = std::sync::OnceLock::new();
    #[allow(deprecated)]
    // SAFETY: gives this process's right to ask about the Mac.
    *HOST.get_or_init(|| unsafe { libc::mach_host_self() })
}

fn cpu_ticks() -> Option<[u32; 4]> {
    // SAFETY: asks for four numbers, and says that there is room for four.
    unsafe {
        let mut ticks = [0_u32; 4];
        let mut count = libc::HOST_CPU_LOAD_INFO_COUNT;
        let result = libc::host_statistics(
            host(),
            libc::HOST_CPU_LOAD_INFO,
            ticks.as_mut_ptr().cast(),
            &mut count,
        );
        (result == 0).then_some(ticks)
    }
}

/// Bytes free on the disk of a folder.
pub fn free_space(folder: &Path) -> Option<u64> {
    fs2::available_space(folder).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_numbers_of_a_process() {
        let me = std::process::id();
        let before = usage(me).unwrap();
        let mut sum = 0_u64;
        let started = std::time::Instant::now();
        while started.elapsed().as_millis() < 60 {
            sum = std::hint::black_box(sum.wrapping_add(1));
        }
        let after = usage(me).unwrap();
        let worked = after.cpu_ns - before.cpu_ns;
        // nanoseconds, and not the ticks of the clock (24 to a microsecond)
        assert!((20_000_000..5_000_000_000).contains(&worked), "{worked}");
        assert!(after.memory > 1 << 20);
        assert_eq!(before.started, after.started);
        assert_eq!(usage(u32::MAX >> 2), None);
    }

    #[test]
    fn reads_the_macs_numbers() {
        let mut meter = SystemMeter::new();
        // macOS counts the processor's time in steps, longer ones under load
        let mut system = System::default();
        for _ in 0..50 {
            std::thread::sleep(std::time::Duration::from_millis(120));
            system = meter.look();
            if system.cpu_percent.is_some() {
                break;
            }
        }
        assert!((0.0..=100.0).contains(&system.cpu_percent.unwrap()));
        assert!(system.swap_used.is_some());
        assert!([1, 2, 4].contains(&system.memory_pressure.unwrap()));
        assert!(system.thermal.unwrap() < 10);
        assert!(system.compressed.is_some() && system.swapped_in.is_some());
        assert!((0.0..=100.0).contains(&system.gpu_percent.unwrap()));
        assert!(system.gpu_memory.unwrap() > 0);
        assert!(sysctl_number("hw.memsize").unwrap() > 1 << 30);
        assert!(sysctl_text("hw.model").is_some());
        assert_eq!(sysctl_text("hw.no_such_name"), None);
    }

    #[test]
    fn knows_its_own_path_and_folder() {
        let me = std::process::id();
        assert!(all_pids().contains(&me));
        assert!(path_of(me).unwrap().contains("hydra_launch"));
        let here = std::env::current_dir().unwrap().canonicalize().unwrap();
        assert_eq!(cwd_of(me).unwrap(), here.to_string_lossy());
    }

    #[test]
    fn a_look_is_cheap() {
        let mut tracker = Tracker::new(Game::default());
        tracker.look();
        let before = usage(std::process::id()).unwrap().cpu_ns;
        for _ in 0..20 {
            tracker.look();
        }
        let each = (usage(std::process::id()).unwrap().cpu_ns - before) / 20;
        println!("a look costs {} us", each / 1000);
        assert!(tracker.members.is_empty());
    }
}
